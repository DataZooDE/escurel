//! Cloud gateway pairing & outbound relay (`escurel gateway pair | link | status | unpair`).
//!
//! Reuses `escurel-link-adapter`, `escurel-offline-drop`, and `datazoo-link-node` directly
//! with zero protocol reimplementation:
//! - `pair`: normalizes `escurel-pair://v2?...`, claims pairing via `PairingClient`, displays
//!   the 6-digit SAS code, waits for local + Console confirmation, persists `enrollment.json`
//!   (`0600`) and generates an RFC 9180 HPKE keypair bound to `(node_id, enrollment_gen)`.
//! - `link`: maintains an outbound WSS relay forwarding `/w/{ws}/mcp`, SSE hints, and chunked
//!   ingest to the local `escurel-server`, propagating verified assertion identity headers
//!   (`x-escurel-gateway-subject`, `x-escurel-gateway-tenant`, `x-escurel-gateway-groups`) so
//!   team workspaces enforce two-person approval (`self_review`). Automatically runs
//!   `OfflineDropDrainer` (revocation-first barrier + HPKE decrypt + idempotent ingest +
//!   owner-signed receipt) on connect and wake.
//! - `status`: reports enrollment metadata, HPKE key descriptor, pending SAS (if any), and
//!   whether the relay daemon is currently running.
//! - `unpair`: stops any running relay process and wipes enrollment/key material (`0600` files)
//!   without touching local knowledge base files.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, BufRead as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use async_trait::async_trait;
use base64::Engine as _;
use clap::{Args, Subcommand, ValueEnum};
use datazoo_link_core::{
    LocalSigner, b64url_encode, es256_sign, is_valid_workspace_id, sha256_hex,
};
use datazoo_link_node::{
    CloudEnrollment, DEFAULT_MAX_REPLAY_ENTRIES, EnrollmentStore, FileEnrollmentStore,
    FileReplayLedger, HyperlessHttpClient, PairingClaimRequest, PairingClient, PairingClientConfig,
    ProxyConfig, RelayEvent, RelayLinkClient, RelayLinkConfig, TrustDecision,
};
use escurel_link_adapter::{
    ApprovalMode, AuditRecord, AuditSink, ChunkedIngestService, DrainOutcome, DropCommitOutcome,
    DropCommitSink, DropGatewayClient, EscurelLinkDispatcher, EscurelPolicyConfig,
    EscurelTrustPolicy, EventHintSource, FileIngestStore, McpBackend, McpForwardRequest,
    McpForwardResponse, NackReason, OfflineDropDrainer, OwnerReceipt, PendingDropSummary,
    RevocationDelta, RevocationStore, SenderDeviceRecord, SenderKeyDirectory, SseHint,
    WorkspaceAclChecker, default_read_only_tools, normalize_escurel_pairing_uri,
};
use escurel_local::{create_dir_0700, write_secret_0600};
use escurel_offline_drop::{DropAad, DropInnerPayload, HpkeKeypair};
use p256::ecdsa::VerifyingKey;
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue};
use reqwest::redirect::Policy;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

use crate::local;

const GATEWAY_SUBDIR: &str = "gateway";
const ENROLLMENT_FILE: &str = "enrollment.json";
const REPLAY_FILE: &str = "replay.json";
const CONFIG_FILE: &str = "config.json";
const HPKE_KEY_FILE: &str = "hpke_key.json";
const PENDING_FILE: &str = "pending.json";
const LINK_PID_FILE: &str = "link.pid";
const INGEST_SUBDIR: &str = "ingest";
const DROPS_SUBDIR: &str = "drops";
const REVOCATIONS_FILE: &str = "revocations.json";
const DROP_LEDGER_FILE: &str = "drop_ledger.json";
const MAX_LOCAL_RESPONSE_BYTES: usize = 16 * 1024 * 1024;
const ALLOWED_LINK_CHANNELS: &[&str] = &["mcp", "events", "ingest", "drop"];

pub const GATEWAY_SUBJECT_HEADER: &str = "x-escurel-gateway-subject";
pub const GATEWAY_TENANT_HEADER: &str = "x-escurel-gateway-tenant";
pub const GATEWAY_GROUPS_HEADER: &str = "x-escurel-gateway-groups";

#[derive(Subcommand, Debug)]
pub enum GatewayCmd {
    /// Pair this desktop node with an `escurel-gateway` using an `escurel-pair://v2?...` URI.
    Pair(PairArgs),
    /// Maintain the outbound WSS relay link and drain offline HPKE drops into local `escurel-server`.
    Link(LinkArgs),
    /// Show current cloud gateway pairing, HPKE key descriptor, and relay status.
    Status,
    /// Stop the relay link and wipe local gateway enrollment keys (keeps your notes untouched).
    Unpair,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CliApprovalMode {
    SoloConfirm,
    TeamFourEyes,
}

impl From<CliApprovalMode> for ApprovalMode {
    fn from(m: CliApprovalMode) -> Self {
        match m {
            CliApprovalMode::SoloConfirm => ApprovalMode::SoloConfirm,
            CliApprovalMode::TeamFourEyes => ApprovalMode::TeamFourEyes,
        }
    }
}

#[derive(Args, Debug)]
pub struct PairArgs {
    /// Pairing URI (`escurel-pair://v2?...` or `epl-pair://v2?...`) from the gateway Console.
    pub uri: String,
    /// Friendly hostname shown in the gateway Console.
    #[arg(long)]
    pub host: Option<String>,
    /// Workspace names permitted through this relay (repeatable; defaults to configured default).
    #[arg(long = "workspace")]
    pub workspaces: Vec<String>,
    /// Local approval policy (`solo-confirm` or `team-four-eyes`). Never overridden by gateway.
    #[arg(long, value_enum, default_value_t = CliApprovalMode::SoloConfirm)]
    pub approval_mode: CliApprovalMode,
    /// Optional custom PEM CA bundle for self-hosted gateways (never disables TLS verification).
    #[arg(long)]
    pub ca_bundle: Option<PathBuf>,
    /// Optional outbound HTTP CONNECT proxy URL.
    #[arg(long)]
    pub proxy: Option<String>,
    /// Skip interactive confirmation prompt (for scripted or pre-verified SAS pairing).
    #[arg(long)]
    pub yes: bool,
    /// Wait until this flag file exists before calling `confirm_local` (used by Desktop UI).
    #[arg(long)]
    pub confirm_flag: Option<PathBuf>,
    /// Maximum seconds to wait for local + Console confirmation.
    #[arg(long, default_value_t = 180)]
    pub timeout_secs: u64,
    /// Allow plain `http://`/`ws://` on loopback hosts ONLY (testing).
    #[arg(long, hide = true)]
    pub allow_insecure_loopback: bool,
}

#[derive(Args, Debug)]
pub struct LinkArgs {
    /// Optional custom PEM CA bundle for self-hosted gateways (never disables TLS verification).
    #[arg(long)]
    pub ca_bundle: Option<PathBuf>,
    /// Optional outbound HTTP CONNECT proxy URL.
    #[arg(long)]
    pub proxy: Option<String>,
    /// Override allowed workspaces for this link session (repeatable).
    #[arg(long = "workspace")]
    pub workspaces: Vec<String>,
    /// Run a single offline-drop drain cycle (revocation-first barrier) and exit.
    #[arg(long)]
    pub drain_only: bool,
    /// Stop cleanly when this flag file appears.
    #[arg(long)]
    pub stop_flag: Option<PathBuf>,
    /// Trigger wake / offline-drop drain whenever this file's contents change.
    #[arg(long)]
    pub wake_flag: Option<PathBuf>,
    /// Allow plain `http://`/`ws://` on loopback hosts ONLY (testing).
    #[arg(long, hide = true)]
    pub allow_insecure_loopback: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct GatewayConfigFile {
    allowed_workspaces: Vec<String>,
    approval_mode: CliApprovalMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ca_bundle_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    proxy_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hpke_enc_kid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hpke_public_key_b64url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hpke_alg: Option<String>,
    #[serde(default)]
    allow_insecure_loopback: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_connected_unix: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_drain_unix: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PendingSasFile {
    pairing_id: String,
    gateway_origin: String,
    tenant_id: String,
    org_name: String,
    admin_display: String,
    sas: String,
    trust_root_thumbprint: String,
    mutual_hmac_verified: bool,
    created_unix: i64,
}

struct GatewayPaths {
    root: PathBuf,
}

impl GatewayPaths {
    fn new(data_dir: &Path) -> Self {
        Self {
            root: data_dir.join(GATEWAY_SUBDIR),
        }
    }
    fn enrollment(&self) -> PathBuf {
        self.root.join(ENROLLMENT_FILE)
    }
    fn replay(&self) -> PathBuf {
        self.root.join(REPLAY_FILE)
    }
    fn config(&self) -> PathBuf {
        self.root.join(CONFIG_FILE)
    }
    fn hpke_key(&self) -> PathBuf {
        self.root.join(HPKE_KEY_FILE)
    }
    fn pending(&self) -> PathBuf {
        self.root.join(PENDING_FILE)
    }
    fn link_pid(&self) -> PathBuf {
        self.root.join(LINK_PID_FILE)
    }
    fn ingest_dir(&self) -> PathBuf {
        self.root.join(INGEST_SUBDIR)
    }
    fn drops_dir(&self) -> PathBuf {
        self.root.join(DROPS_SUBDIR)
    }
    fn revocations(&self) -> PathBuf {
        self.drops_dir().join(REVOCATIONS_FILE)
    }
    fn drop_ledger(&self) -> PathBuf {
        self.drops_dir().join(DROP_LEDGER_FILE)
    }
}

fn now_unix_s() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn write_json_0600<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(parent) = path.parent() {
        create_dir_0700(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    let body = serde_json::to_string_pretty(value)?;
    write_secret_0600(path, &body).with_context(|| format!("write {}", path.display()))?;
    Ok(())
}

fn read_json_opt<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<Option<T>> {
    if !path.exists() {
        return Ok(None);
    }
    let raw = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    let val = serde_json::from_str(&raw).with_context(|| format!("parse {}", path.display()))?;
    Ok(Some(val))
}

fn default_host_label() -> String {
    std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "escurel-desktop".to_owned())
}

fn resolve_local_server_url(cli_server: Option<&str>, cfg: Option<&local::LocalConfig>) -> String {
    if let Some(s) = cli_server.map(str::trim).filter(|s| !s.is_empty()) {
        return s.trim_end_matches('/').to_owned();
    }
    let listen = cfg
        .and_then(|c| c.server.listen_http.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("127.0.0.1:8080");
    if listen.starts_with("http://") || listen.starts_with("https://") {
        listen.trim_end_matches('/').to_owned()
    } else {
        format!("http://{listen}")
    }
}

fn resolve_workspaces(
    explicit: &[String],
    cli_workspace: Option<&str>,
    cfg: Option<&local::LocalConfig>,
) -> Result<Vec<String>> {
    let mut out = BTreeSet::new();
    for ws in explicit {
        let trimmed = ws.trim();
        if !is_valid_workspace_id(trimmed) {
            bail!("invalid workspace name: {trimmed:?}");
        }
        out.insert(trimmed.to_owned());
    }
    if out.is_empty() {
        if let Some(ws) = cli_workspace.map(str::trim).filter(|s| !s.is_empty()) {
            if !is_valid_workspace_id(ws) {
                bail!("invalid workspace name: {ws:?}");
            }
            out.insert(ws.to_owned());
        } else if let Some(c) = cfg {
            for name in c.workspaces.keys() {
                if is_valid_workspace_id(name) {
                    out.insert(name.clone());
                }
            }
        }
    }
    if out.is_empty() {
        out.insert("personal".to_owned());
    }
    Ok(out.into_iter().collect())
}

fn parse_proxy(raw: Option<&str>) -> Result<Option<ProxyConfig>> {
    let Some(s) = raw
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "direct")
    else {
        return Ok(None);
    };
    ProxyConfig::parse(s)
        .map(Some)
        .map_err(|e| anyhow::anyhow!("invalid proxy URL: {e}"))
}

fn build_reqwest_client(ca_bundle: Option<&Path>, timeout: Duration) -> Result<reqwest::Client> {
    let mut builder = reqwest::Client::builder()
        .redirect(Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .timeout(timeout);
    if let Some(ca_path) = ca_bundle {
        let pem = std::fs::read(ca_path)
            .with_context(|| format!("read CA bundle {}", ca_path.display()))?;
        let certs = reqwest::Certificate::from_pem_bundle(&pem)
            .with_context(|| format!("parse CA bundle {}", ca_path.display()))?;
        if certs.is_empty() {
            bail!("CA bundle {} contained no certificates", ca_path.display());
        }
        for cert in certs {
            builder = builder.add_root_certificate(cert);
        }
    }
    builder.build().context("build HTTP client")
}

/// Exact canonical message verified by `escurel-gateway` `canonical_node_auth_message`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn canonical_node_auth_message(
    method: &str,
    path: &str,
    query: &str,
    tenant_id: &str,
    node_id: &str,
    enrollment_gen: u64,
    ts_s: i64,
    nonce: &str,
    body_sha256: &str,
) -> String {
    format!(
        "escurel-node-auth/1\n{method}\n{path}\n{query}\n{tenant_id}\n{node_id}\n{enrollment_gen}\n{ts_s}\n{nonce}\n{body_sha256}"
    )
}

fn build_local_mcp_headers(
    local_token: Option<&str>,
    authz: &TrustDecision,
    tenant_id: &str,
    src_headers: &BTreeMap<String, String>,
) -> Result<HeaderMap> {
    let mut out = HeaderMap::new();
    if let Some(tok) = local_token.map(str::trim).filter(|s| !s.is_empty()) {
        let val = HeaderValue::from_str(&format!("Bearer {tok}"))
            .context("local bearer token invalid header value")?;
        out.insert(AUTHORIZATION, val);
    }
    // Forward only safe MCP protocol headers — never caller Authorization or x-escurel-gateway-*.
    for (k, v) in src_headers {
        let lower = k.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "mcp-session-id" | "mcp-protocol-version" | "content-type" | "accept"
        ) && let (Ok(name), Ok(val)) = (
            HeaderName::from_bytes(lower.as_bytes()),
            HeaderValue::from_str(v),
        ) {
            out.insert(name, val);
        }
    }
    if !out.contains_key(CONTENT_TYPE) {
        out.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    }
    if !authz.effective_subject.is_empty() {
        out.insert(
            HeaderName::from_static(GATEWAY_SUBJECT_HEADER),
            HeaderValue::from_str(&authz.effective_subject)
                .context("gateway subject invalid header value")?,
        );
        out.insert(
            HeaderName::from_static(GATEWAY_TENANT_HEADER),
            HeaderValue::from_str(tenant_id).context("gateway tenant invalid header value")?,
        );
        let safe_groups: Vec<&str> = authz
            .roles
            .iter()
            .map(String::as_str)
            .filter(|r| {
                !r.is_empty()
                    && !r.starts_with("escurel:")
                    && !matches!(*r, "admin" | "owner" | "public" | "anonymous")
            })
            .collect();
        if !safe_groups.is_empty() {
            let joined = safe_groups.join(",");
            if let Ok(val) = HeaderValue::from_str(&joined) {
                out.insert(HeaderName::from_static(GATEWAY_GROUPS_HEADER), val);
            }
        }
    }
    Ok(out)
}

fn load_or_create_hpke_keypair(
    paths: &GatewayPaths,
    node_id: &str,
    enrollment_gen: u64,
) -> Result<HpkeKeypair> {
    let key_path = paths.hpke_key();
    if key_path.exists()
        && let Ok(kp) = HpkeKeypair::load_0600(&key_path)
        && kp.node_id() == node_id
        && kp.enrollment_gen() == enrollment_gen
    {
        return Ok(kp);
    }
    let kp = HpkeKeypair::generate(node_id, enrollment_gen)
        .map_err(|e| anyhow::anyhow!("generate HPKE keypair: {e}"))?;
    kp.save_0600(&key_path)
        .map_err(|e| anyhow::anyhow!("save HPKE keypair {}: {e}", key_path.display()))?;
    Ok(kp)
}

fn pid_is_alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        // Signal 0 checks existence without delivering a signal.
        Path::new(&format!("/proc/{pid}")).exists()
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        false
    }
}

fn stop_running_link(pid_file: &Path) -> bool {
    let Ok(raw) = std::fs::read_to_string(pid_file) else {
        return false;
    };
    let Ok(pid) = raw.trim().parse::<u32>() else {
        let _ = std::fs::remove_file(pid_file);
        return false;
    };
    if !pid_is_alive(pid) {
        let _ = std::fs::remove_file(pid_file);
        return false;
    }
    #[cfg(unix)]
    {
        let _ = std::process::Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .status();
        for _ in 0..20 {
            if !pid_is_alive(pid) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    let _ = std::fs::remove_file(pid_file);
    true
}

struct PidFileGuard {
    path: PathBuf,
}

impl PidFileGuard {
    fn acquire(path: PathBuf) -> Result<Self> {
        let _ = write_secret_0600(&path, &std::process::id().to_string());
        Ok(Self { path })
    }
}

impl Drop for PidFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

struct LocalAclChecker {
    allowed: BTreeSet<String>,
}

impl WorkspaceAclChecker for LocalAclChecker {
    fn can_read(&self, subject: &str, _device_id: &str, workspace: &str) -> bool {
        !subject.is_empty() && self.allowed.contains(workspace)
    }

    fn can_write(&self, subject: &str, _device_id: &str, workspace: &str) -> bool {
        !subject.is_empty() && self.allowed.contains(workspace)
    }
}

struct LocalMcpBackend {
    client: reqwest::Client,
    local_server_url: String,
    local_token: Option<String>,
    tenant_id: String,
}

#[async_trait]
impl McpBackend for LocalMcpBackend {
    async fn forward(
        &self,
        req: McpForwardRequest,
        authz: &TrustDecision,
    ) -> std::result::Result<McpForwardResponse, (u16, String)> {
        let url = format!("{}/w/{}/mcp", self.local_server_url, req.workspace);
        let headers = build_local_mcp_headers(
            self.local_token.as_deref(),
            authz,
            &self.tenant_id,
            &req.headers,
        )
        .map_err(|e| (500, e.to_string()))?;

        let builder = match req.method.as_str() {
            "POST" => self.client.post(&url).headers(headers).body(req.body),
            "DELETE" => self.client.delete(&url).headers(headers),
            _ => return Err((405, "EPL-AUTH-METHOD-DENIED".to_owned())),
        };
        let resp = builder
            .send()
            .await
            .map_err(|e| (502, format!("local escurel-server unreachable: {e}")))?;
        let status = resp.status().as_u16();
        let mut resp_headers = BTreeMap::new();
        for (k, v) in resp.headers() {
            let lower = k.as_str().to_ascii_lowercase();
            if matches!(
                lower.as_str(),
                "content-type" | "mcp-session-id" | "mcp-protocol-version"
            ) && let Ok(s) = v.to_str()
            {
                resp_headers.insert(lower, s.to_owned());
            }
        }
        let body = resp
            .bytes()
            .await
            .map_err(|e| (502, format!("failed reading local MCP response: {e}")))?;
        if body.len() > MAX_LOCAL_RESPONSE_BYTES {
            return Err((502, "local MCP response exceeds size cap".to_owned()));
        }
        Ok(McpForwardResponse {
            status,
            headers: resp_headers,
            body: body.to_vec(),
        })
    }
}

struct NoopEventHintSource;

#[async_trait]
impl EventHintSource for NoopEventHintSource {
    async fn subscribe(
        &self,
        _workspace: &str,
        _authz: &TrustDecision,
    ) -> std::result::Result<mpsc::Receiver<SseHint>, (u16, String)> {
        let (_tx, rx) = mpsc::channel(16);
        Ok(rx)
    }
}

struct StderrAuditSink;

impl AuditSink for StderrAuditSink {
    fn record(&self, rec: AuditRecord) {
        let line = serde_json::json!({
            "event": "gateway_mcp_audit",
            "ts": now_unix_s(),
            "workspace": rec.workspace,
            "subject": rec.subject,
            "tool": rec.tool,
            "status": rec.status,
            "audited_valid_tool": rec.audited_valid_tool,
        });
        let _ = writeln!(io::stderr(), "{line}");
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct PersistedRevocations {
    seq: u64,
    devices: BTreeSet<String>,
    subs: BTreeSet<String>,
}

struct FileRevocationStore {
    path: PathBuf,
    inner: Mutex<PersistedRevocations>,
}

impl FileRevocationStore {
    fn open(path: PathBuf) -> Result<Self> {
        let data = read_json_opt::<PersistedRevocations>(&path)?.unwrap_or_default();
        Ok(Self {
            path,
            inner: Mutex::new(data),
        })
    }
}

impl RevocationStore for FileRevocationStore {
    fn current_seq(&self) -> u64 {
        self.inner.lock().map(|g| g.seq).unwrap_or(0)
    }

    fn apply_delta(&self, delta: &RevocationDelta) -> escurel_link_adapter::Result<()> {
        let mut g = self.inner.lock().map_err(|_| {
            escurel_link_adapter::AdapterError::StorageError("revocation lock poisoned".to_owned())
        })?;
        if delta.revocation_seq < g.seq {
            return Err(escurel_link_adapter::AdapterError::RevocationSyncFailed(
                format!(
                    "revocation_seq rollback rejected ({} < {})",
                    delta.revocation_seq, g.seq
                ),
            ));
        }
        g.seq = delta.revocation_seq;
        for d in &delta.revoked_device_ids {
            g.devices.insert(d.clone());
        }
        for s in &delta.revoked_subs {
            g.subs.insert(s.clone());
        }
        write_json_0600(&self.path, &*g).map_err(|e| {
            escurel_link_adapter::AdapterError::StorageError(format!(
                "persist revocations failed: {e}"
            ))
        })?;
        Ok(())
    }

    fn is_revoked(&self, device_id: &str, sub: &str) -> bool {
        self.inner
            .lock()
            .map(|g| g.devices.contains(device_id) || g.subs.contains(sub))
            .unwrap_or(true)
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct DropLedgerState {
    revisions: BTreeMap<String, u64>,
    pending_acks: BTreeMap<String, (String, OwnerReceipt)>,
    committed: BTreeMap<String, (String, OwnerReceipt)>,
}

struct FileDropCommitSink {
    path: PathBuf,
    inner: Mutex<DropLedgerState>,
    client: reqwest::Client,
    local_server_url: String,
    local_token: Option<String>,
    tenant_id: String,
}

impl FileDropCommitSink {
    fn open(
        path: PathBuf,
        client: reqwest::Client,
        local_server_url: String,
        local_token: Option<String>,
        tenant_id: String,
    ) -> Result<Self> {
        let state = read_json_opt::<DropLedgerState>(&path)?.unwrap_or_default();
        Ok(Self {
            path,
            inner: Mutex::new(state),
            client,
            local_server_url,
            local_token,
            tenant_id,
        })
    }

    fn pending_key(drop_id: &str, ct_sha: &str) -> String {
        format!("{drop_id}:{ct_sha}")
    }

    fn commit_key(workspace: &str, event_id: &str) -> String {
        format!("{workspace}:{event_id}")
    }

    fn persist_locked(&self, st: &DropLedgerState) -> escurel_link_adapter::Result<()> {
        write_json_0600(&self.path, st).map_err(|e| {
            escurel_link_adapter::AdapterError::StorageError(format!(
                "persist drop ledger failed: {e}"
            ))
        })
    }
}

impl DropCommitSink for FileDropCommitSink {
    fn get_pending_ack(
        &self,
        drop_id: &str,
        ciphertext_sha256: &str,
    ) -> escurel_link_adapter::Result<Option<(String, OwnerReceipt)>> {
        let g = self.inner.lock().map_err(|_| {
            escurel_link_adapter::AdapterError::StorageError("drop ledger poisoned".to_owned())
        })?;
        Ok(g.pending_acks
            .get(&Self::pending_key(drop_id, ciphertext_sha256))
            .cloned())
    }

    fn record_pending_ack(
        &self,
        drop_id: &str,
        ciphertext_sha256: &str,
        event_id: &str,
        receipt: &OwnerReceipt,
    ) -> escurel_link_adapter::Result<()> {
        let mut g = self.inner.lock().map_err(|_| {
            escurel_link_adapter::AdapterError::StorageError("drop ledger poisoned".to_owned())
        })?;
        g.pending_acks.insert(
            Self::pending_key(drop_id, ciphertext_sha256),
            (event_id.to_owned(), receipt.clone()),
        );
        self.persist_locked(&g)
    }

    fn clear_pending_ack(
        &self,
        drop_id: &str,
        ciphertext_sha256: &str,
    ) -> escurel_link_adapter::Result<()> {
        let mut g = self.inner.lock().map_err(|_| {
            escurel_link_adapter::AdapterError::StorageError("drop ledger poisoned".to_owned())
        })?;
        g.pending_acks
            .remove(&Self::pending_key(drop_id, ciphertext_sha256));
        self.persist_locked(&g)
    }

    fn get_committed(
        &self,
        workspace: &str,
        event_id: &str,
    ) -> escurel_link_adapter::Result<Option<(String, OwnerReceipt)>> {
        let g = self.inner.lock().map_err(|_| {
            escurel_link_adapter::AdapterError::StorageError("drop ledger poisoned".to_owned())
        })?;
        Ok(g.committed
            .get(&Self::commit_key(workspace, event_id))
            .cloned())
    }

    fn next_revision(&self, workspace: &str) -> escurel_link_adapter::Result<u64> {
        let mut g = self.inner.lock().map_err(|_| {
            escurel_link_adapter::AdapterError::StorageError("drop ledger poisoned".to_owned())
        })?;
        let next = g
            .revisions
            .get(workspace)
            .copied()
            .unwrap_or(0)
            .saturating_add(1);
        g.revisions.insert(workspace.to_owned(), next);
        self.persist_locked(&g)?;
        Ok(next)
    }

    fn commit_drop_atomic(
        &self,
        drop_id: &str,
        ciphertext_sha256: &str,
        _aad: &DropAad,
        inner: &DropInnerPayload,
        content: &[u8],
        receipt: &OwnerReceipt,
    ) -> escurel_link_adapter::Result<DropCommitOutcome> {
        let ck = Self::commit_key(&inner.workspace, &inner.event_id);
        {
            let g = self.inner.lock().map_err(|_| {
                escurel_link_adapter::AdapterError::StorageError("drop ledger poisoned".to_owned())
            })?;
            if let Some((existing_sha, existing_receipt)) = g.committed.get(&ck) {
                if existing_sha == &inner.content_sha256 {
                    return Ok(DropCommitOutcome::AlreadyCommitted(
                        existing_receipt.clone(),
                    ));
                }
                return Ok(DropCommitOutcome::Conflict);
            }
        }

        // Ingest decrypted bytes idempotently into local escurel-server with verified sender identity.
        let url = format!(
            "{}/w/{}/ingest/upload",
            self.local_server_url, inner.workspace
        );
        let b64 = base64::engine::general_purpose::STANDARD.encode(content);
        let payload = serde_json::json!({
            "bytes_b64": b64,
            "filename": inner.filename,
            "mime": inner.mime,
            "event_id": inner.event_id,
            "label_skill": inner.label_skill,
        });
        let authz = TrustDecision {
            allowed: true,
            paired_subject: format!("paired:{}", inner.sender_sub),
            effective_subject: inner.sender_sub.clone(),
            roles: vec!["device".to_owned()],
            is_admin: false,
            ..Default::default()
        };
        let headers = build_local_mcp_headers(
            self.local_token.as_deref(),
            &authz,
            &self.tenant_id,
            &BTreeMap::new(),
        )
        .map_err(|e| escurel_link_adapter::AdapterError::StorageError(e.to_string()))?;

        let client = self.client.clone();
        let resp_res = tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current().block_on(async move {
                client
                    .post(&url)
                    .headers(headers)
                    .json(&payload)
                    .send()
                    .await
            })
        })
        .map_err(|e| {
            escurel_link_adapter::AdapterError::StorageError(format!(
                "local ingest upload failed: {e}"
            ))
        })?;
        if !resp_res.status().is_success() {
            let status = resp_res.status();
            return Err(escurel_link_adapter::AdapterError::StorageError(format!(
                "local ingest upload returned HTTP {status}"
            )));
        }

        let mut g = self.inner.lock().map_err(|_| {
            escurel_link_adapter::AdapterError::StorageError("drop ledger poisoned".to_owned())
        })?;
        g.committed
            .insert(ck, (inner.content_sha256.clone(), receipt.clone()));
        g.pending_acks.insert(
            Self::pending_key(drop_id, ciphertext_sha256),
            (inner.event_id.clone(), receipt.clone()),
        );
        self.persist_locked(&g)?;
        Ok(DropCommitOutcome::Committed(receipt.clone()))
    }
}

struct ConfiguredSenderDirectory {
    devices: BTreeMap<String, SenderDeviceRecord>,
}

impl SenderKeyDirectory for ConfiguredSenderDirectory {
    fn lookup_device(&self, _tenant: &str, device_id: &str) -> Option<SenderDeviceRecord> {
        self.devices.get(device_id).cloned()
    }
}

struct GatewayDropClient {
    client: reqwest::Client,
    gateway_origin: String,
    tenant_id: String,
    node_id: String,
    enrollment_gen: u64,
    privkey_pem: String,
}

impl GatewayDropClient {
    fn sign_headers(
        &self,
        method: &str,
        path: &str,
        query: &str,
        body: &[u8],
    ) -> escurel_link_adapter::Result<HeaderMap> {
        let ts = now_unix_s();
        let nonce = format!("{}-{}", ts, hex::encode(rand::random::<[u8; 8]>()));
        let body_sha = sha256_hex(body);
        let msg = canonical_node_auth_message(
            method,
            path,
            query,
            &self.tenant_id,
            &self.node_id,
            self.enrollment_gen,
            ts,
            &nonce,
            &body_sha,
        );
        let sk = datazoo_link_core::ec_private_from_pem(&self.privkey_pem).map_err(|e| {
            escurel_link_adapter::AdapterError::CryptoError(format!("load node key: {e}"))
        })?;
        let sig = es256_sign(&sk, msg.as_bytes());
        let mut h = HeaderMap::new();
        h.insert(
            "x-escurel-tenant",
            HeaderValue::from_str(&self.tenant_id).unwrap(),
        );
        h.insert(
            "x-escurel-node",
            HeaderValue::from_str(&self.node_id).unwrap(),
        );
        h.insert(
            "x-escurel-gen",
            HeaderValue::from_str(&self.enrollment_gen.to_string()).unwrap(),
        );
        h.insert(
            "x-escurel-ts",
            HeaderValue::from_str(&ts.to_string()).unwrap(),
        );
        h.insert("x-escurel-nonce", HeaderValue::from_str(&nonce).unwrap());
        h.insert(
            "x-escurel-sig",
            HeaderValue::from_str(&b64url_encode(&sig)).unwrap(),
        );
        Ok(h)
    }

    async fn get_bytes(&self, path: &str, query: &str) -> escurel_link_adapter::Result<Vec<u8>> {
        let headers = self.sign_headers("GET", path, query, b"")?;
        let url = if query.is_empty() {
            format!("{}{path}", self.gateway_origin)
        } else {
            format!("{}{path}?{query}", self.gateway_origin)
        };
        let resp = self
            .client
            .get(&url)
            .headers(headers)
            .send()
            .await
            .map_err(|e| escurel_link_adapter::AdapterError::StorageError(e.to_string()))?;
        if !resp.status().is_success() {
            let st = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(escurel_link_adapter::AdapterError::StorageError(format!(
                "GET {path} returned {st}: {txt}"
            )));
        }
        resp.bytes()
            .await
            .map(|b| b.to_vec())
            .map_err(|e| escurel_link_adapter::AdapterError::StorageError(e.to_string()))
    }

    async fn post_json(
        &self,
        path: &str,
        body: &serde_json::Value,
    ) -> escurel_link_adapter::Result<()> {
        let raw = serde_json::to_vec(body)
            .map_err(|e| escurel_link_adapter::AdapterError::StorageError(e.to_string()))?;
        let mut headers = self.sign_headers("POST", path, "", &raw)?;
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        let url = format!("{}{path}", self.gateway_origin);
        let resp = self
            .client
            .post(&url)
            .headers(headers)
            .body(raw)
            .send()
            .await
            .map_err(|e| escurel_link_adapter::AdapterError::StorageError(e.to_string()))?;
        if !resp.status().is_success() {
            let st = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(escurel_link_adapter::AdapterError::StorageError(format!(
                "POST {path} returned {st}: {txt}"
            )));
        }
        Ok(())
    }
}

#[async_trait]
impl DropGatewayClient for GatewayDropClient {
    async fn sync_revocations(
        &self,
        since_seq: u64,
    ) -> escurel_link_adapter::Result<RevocationDelta> {
        let query = format!("since_seq={since_seq}");
        let bytes = self.get_bytes("/node/revocations", &query).await?;
        let val: serde_json::Value = serde_json::from_slice(&bytes)
            .map_err(|e| escurel_link_adapter::AdapterError::StorageError(e.to_string()))?;
        let seq = val
            .get("revocation_seq")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        let devices = val
            .get("revoked_device_ids")
            .or_else(|| val.get("revoked_devices"))
            .and_then(serde_json::Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let subs = val
            .get("revoked_subs")
            .and_then(serde_json::Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        Ok(RevocationDelta {
            revocation_seq: seq,
            revoked_device_ids: devices,
            revoked_subs: subs,
        })
    }

    async fn list_drops(&self) -> escurel_link_adapter::Result<Vec<PendingDropSummary>> {
        let bytes = self.get_bytes("/node/drop/list", "limit=50").await?;
        let val: serde_json::Value = serde_json::from_slice(&bytes)
            .map_err(|e| escurel_link_adapter::AdapterError::StorageError(e.to_string()))?;
        let Some(arr) = val.get("drops").and_then(serde_json::Value::as_array) else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        for item in arr {
            let Some(drop_id) = item.get("drop_id").and_then(serde_json::Value::as_str) else {
                continue;
            };
            let Some(env_val) = item.get("envelope") else {
                continue;
            };
            let envelope = serde_json::from_value(env_val.clone()).map_err(|e| {
                escurel_link_adapter::AdapterError::InvalidRequest(format!("bad envelope: {e}"))
            })?;
            out.push(PendingDropSummary {
                drop_id: drop_id.to_owned(),
                envelope,
            });
        }
        Ok(out)
    }

    async fn fetch_part(
        &self,
        drop_id: &str,
        part_index: u32,
    ) -> escurel_link_adapter::Result<Vec<u8>> {
        let path = format!("/node/drop/{drop_id}/part/{part_index}");
        self.get_bytes(&path, "").await
    }

    async fn ack_drop(
        &self,
        drop_id: &str,
        event_id: &str,
        receipt: &OwnerReceipt,
    ) -> escurel_link_adapter::Result<()> {
        let path = format!("/node/drop/{drop_id}/ack");
        let body = serde_json::json!({
            "event_id": event_id,
            "signed_receipt": receipt,
        });
        self.post_json(&path, &body).await
    }

    async fn nack_drop(
        &self,
        drop_id: &str,
        event_id: &str,
        reason: NackReason,
    ) -> escurel_link_adapter::Result<()> {
        let path = format!("/node/drop/{drop_id}/nack");
        let body = serde_json::json!({
            "event_id": event_id,
            "reason": reason.as_str(),
        });
        self.post_json(&path, &body).await
    }
}

fn load_sender_keys(data_dir: &Path, owner_sub: &str) -> ConfiguredSenderDirectory {
    let mut devices = BTreeMap::new();
    let dir_path = data_dir.join(GATEWAY_SUBDIR).join("sender_devices.json");
    if let Ok(Some(val)) = read_json_opt::<serde_json::Value>(&dir_path)
        && let Some(arr) = val.as_array()
    {
        for entry in arr {
            let Some(dev_id) = entry.get("device_id").and_then(serde_json::Value::as_str) else {
                continue;
            };
            let Some(pk_b64) = entry
                .get("public_key_sec1_b64")
                .and_then(serde_json::Value::as_str)
            else {
                continue;
            };
            let sub = entry
                .get("owner_sub")
                .and_then(serde_json::Value::as_str)
                .unwrap_or(owner_sub);
            if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(pk_b64)
                && let Ok(vk) = VerifyingKey::from_sec1_bytes(&bytes)
            {
                devices.insert(
                    dev_id.to_owned(),
                    SenderDeviceRecord {
                        verifying_key: vk,
                        owner_sub: sub.to_owned(),
                    },
                );
            }
        }
    }
    ConfiguredSenderDirectory { devices }
}

async fn run_drain_once(
    drainer: &OfflineDropDrainer,
    cfg_path: &Path,
) -> Result<escurel_link_adapter::DrainSummary> {
    let summary = drainer
        .drain_once(now_unix_s())
        .await
        .map_err(|e| anyhow::anyhow!("offline drop drain failed: {e}"))?;
    if let Ok(Some(mut gw_cfg)) = read_json_opt::<GatewayConfigFile>(cfg_path) {
        gw_cfg.last_drain_unix = Some(now_unix_s());
        let _ = write_json_0600(cfg_path, &gw_cfg);
    }
    let acked = summary
        .outcomes
        .iter()
        .filter(|o| matches!(o, DrainOutcome::Acked { .. }))
        .count();
    let nacked = summary
        .outcomes
        .iter()
        .filter(|o| matches!(o, DrainOutcome::Nacked { .. }))
        .count();
    let log = serde_json::json!({
        "event": "offline_drop_drain",
        "revocation_seq": summary.revocation_seq,
        "total": summary.outcomes.len(),
        "acked": acked,
        "nacked": nacked,
    });
    let _ = writeln!(io::stderr(), "{log}");
    Ok(summary)
}

pub async fn cmd_gateway(
    cmd: GatewayCmd,
    cli_server: Option<&str>,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
    json_output: bool,
) -> Result<()> {
    let cfg_path = local::resolve_config_path(cli_config).ok();
    let cfg = cfg_path
        .as_deref()
        .filter(|p| p.exists())
        .and_then(|p| local::load_config(p).ok());
    let data_dir = local::resolve_data_dir(cfg.as_ref())?;
    let paths = GatewayPaths::new(&data_dir);

    match cmd {
        GatewayCmd::Pair(args) => {
            cmd_pair(args, cli_workspace, cfg.as_ref(), &paths, json_output).await
        }
        GatewayCmd::Link(args) => {
            cmd_link(
                args,
                cli_server,
                cli_workspace,
                cfg.as_ref(),
                &data_dir,
                &paths,
            )
            .await
        }
        GatewayCmd::Status => cmd_status(&paths, json_output),
        GatewayCmd::Unpair => cmd_unpair(&paths, json_output),
    }
}

async fn cmd_pair(
    args: PairArgs,
    cli_workspace: Option<&str>,
    cfg: Option<&local::LocalConfig>,
    paths: &GatewayPaths,
    json_output: bool,
) -> Result<()> {
    let normalized = normalize_escurel_pairing_uri(&args.uri)
        .map_err(|e| anyhow::anyhow!("invalid pairing URI: {e}"))?;
    let workspaces = resolve_workspaces(&args.workspaces, cli_workspace, cfg)?;
    create_dir_0700(&paths.root)?;

    let proxy = parse_proxy(args.proxy.as_deref())?;
    let http = Arc::new(HyperlessHttpClient::new(
        proxy,
        args.allow_insecure_loopback,
    ));
    let store = Arc::new(FileEnrollmentStore::new(
        paths.enrollment(),
        args.allow_insecure_loopback,
    ));
    let replay = Arc::new(
        FileReplayLedger::new(paths.replay(), DEFAULT_MAX_REPLAY_ENTRIES, None)
            .map_err(|e| anyhow::anyhow!("open replay ledger: {e}"))?,
    );
    let client = PairingClient::new(
        http,
        store,
        replay,
        None,
        None,
        PairingClientConfig {
            allow_insecure_transport: args.allow_insecure_loopback,
            ..Default::default()
        },
    );

    let host = args.host.unwrap_or_else(default_host_label);
    let req = PairingClaimRequest {
        pairing_string: normalized,
        host,
        sap_sid: "ESC".to_owned(),
        sap_client: "001".to_owned(),
        outpost_version: env!("CARGO_PKG_VERSION").to_owned(),
        ca_bundle_path: args.ca_bundle.clone(),
        timeout_ms: 15_000,
        ..Default::default()
    };

    let pending = client
        .claim(&req)
        .await
        .map_err(|e| anyhow::anyhow!("pairing claim failed: {e}"))?;

    let sas_file = PendingSasFile {
        pairing_id: pending.pairing_id.clone(),
        gateway_origin: pending.gateway_origin.clone(),
        tenant_id: pending.tenant_id.clone(),
        org_name: pending.org_name.clone(),
        admin_display: pending.admin_display.clone(),
        sas: pending.sas.clone(),
        trust_root_thumbprint: pending.trust_root_thumbprint.clone(),
        mutual_hmac_verified: pending.mutual_hmac_verified,
        created_unix: now_unix_s(),
    };
    write_json_0600(&paths.pending(), &sas_file)?;

    if json_output || args.confirm_flag.is_some() {
        println!(
            "{}",
            serde_json::json!({
                "event": "sas_ready",
                "pairing_id": pending.pairing_id,
                "gateway_origin": pending.gateway_origin,
                "tenant_id": pending.tenant_id,
                "org_name": pending.org_name,
                "admin_display": pending.admin_display,
                "sas": pending.sas,
                "trust_root_thumbprint": pending.trust_root_thumbprint,
            })
        );
        let _ = io::stdout().flush();
    } else {
        println!("Gateway: {}", pending.gateway_origin);
        println!("Organization: {} ({})", pending.org_name, pending.tenant_id);
        println!("SAS verification code: {}", pending.sas);
        println!("Confirm that this exact 6-digit code matches the gateway Console.");
    }

    let deadline = tokio::time::Instant::now() + Duration::from_secs(args.timeout_secs);
    if let Some(ref flag_path) = args.confirm_flag {
        while !flag_path.exists() {
            if tokio::time::Instant::now() >= deadline {
                let _ = std::fs::remove_file(paths.pending());
                bail!("timed out waiting for SAS confirmation flag");
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let _ = std::fs::remove_file(flag_path);
    } else if !args.yes {
        print!("Does the 6-digit code match your Console? [y/N]: ");
        io::stdout().flush()?;
        let mut line = String::new();
        io::stdin().lock().read_line(&mut line)?;
        if !matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
            let _ = std::fs::remove_file(paths.pending());
            bail!("pairing cancelled by user");
        }
    }

    client
        .confirm_local(&pending.pairing_id, &pending.sas)
        .map_err(|e| anyhow::anyhow!("local SAS confirmation failed: {e}"))?;

    let enrollment = loop {
        let remaining_ms = deadline
            .saturating_duration_since(tokio::time::Instant::now())
            .as_millis() as u64;
        if remaining_ms == 0 {
            let _ = std::fs::remove_file(paths.pending());
            bail!("timed out waiting for admin confirmation in the gateway Console");
        }
        match client.collect(remaining_ms.min(5_000)).await {
            Ok(enr) => break enr,
            Err(e) => {
                let msg = e.to_string();
                if msg.contains("pending")
                    || msg.contains("not yet")
                    || msg.contains("timeout")
                    || msg.contains("409")
                    || msg.contains("202")
                {
                    tokio::time::sleep(Duration::from_millis(1_000)).await;
                    continue;
                }
                let _ = std::fs::remove_file(paths.pending());
                bail!("pairing collect failed: {e}");
            }
        }
    };

    let _ = std::fs::remove_file(paths.pending());
    let hpke =
        load_or_create_hpke_keypair(paths, &enrollment.outpost_id, enrollment.enrollment_gen)?;
    let desc = hpke.public_descriptor();
    let gw_cfg = GatewayConfigFile {
        allowed_workspaces: workspaces.clone(),
        approval_mode: args.approval_mode,
        ca_bundle_path: args.ca_bundle.map(|p| p.display().to_string()),
        proxy_url: args.proxy,
        hpke_enc_kid: Some(desc.enc_kid.clone()),
        hpke_public_key_b64url: Some(desc.public_key_b64url.clone()),
        hpke_alg: Some(desc.alg.clone()),
        allow_insecure_loopback: args.allow_insecure_loopback,
        last_connected_unix: None,
        last_drain_unix: None,
    };
    write_json_0600(&paths.config(), &gw_cfg)?;

    let out = serde_json::json!({
        "event": "paired",
        "gateway_origin": enrollment.gateway_origin,
        "link_url": enrollment.link_url,
        "tenant_id": enrollment.tenant_id,
        "node_id": enrollment.outpost_id,
        "enrollment_gen": enrollment.enrollment_gen,
        "workspaces": workspaces,
        "hpke_enc_kid": desc.enc_kid,
        "hpke_public_key_b64url": desc.public_key_b64url,
    });
    if json_output || args.confirm_flag.is_some() {
        println!("{}", serde_json::to_string(&out)?);
    } else {
        println!("Paired successfully!");
        println!("  Node ID:    {}", enrollment.outpost_id);
        println!("  Tenant:     {}", enrollment.tenant_id);
        println!("  Workspaces: {}", workspaces.join(", "));
        println!("  HPKE kid:   {}", desc.enc_kid);
        println!("Run `escurel gateway link` to connect the outbound relay.");
    }
    Ok(())
}

async fn cmd_link(
    args: LinkArgs,
    cli_server: Option<&str>,
    cli_workspace: Option<&str>,
    cfg: Option<&local::LocalConfig>,
    data_dir: &Path,
    paths: &GatewayPaths,
) -> Result<()> {
    let allow_insecure = args.allow_insecure_loopback;
    let enr_store = Arc::new(FileEnrollmentStore::new(paths.enrollment(), allow_insecure));
    let Some(enrollment): Option<CloudEnrollment> = enr_store
        .load()
        .map_err(|e| anyhow::anyhow!("load enrollment: {e}"))?
    else {
        bail!("not paired with any escurel-gateway; run `escurel gateway pair <uri>` first");
    };
    let gw_cfg =
        read_json_opt::<GatewayConfigFile>(&paths.config())?.unwrap_or(GatewayConfigFile {
            allowed_workspaces: vec!["personal".to_owned()],
            approval_mode: CliApprovalMode::SoloConfirm,
            ca_bundle_path: None,
            proxy_url: None,
            hpke_enc_kid: None,
            hpke_public_key_b64url: None,
            hpke_alg: None,
            allow_insecure_loopback: allow_insecure,
            last_connected_unix: None,
            last_drain_unix: None,
        });
    let effective_insecure = allow_insecure || gw_cfg.allow_insecure_loopback;
    let ca_bundle = args
        .ca_bundle
        .or_else(|| gw_cfg.ca_bundle_path.as_deref().map(PathBuf::from));
    let proxy = parse_proxy(args.proxy.as_deref().or(gw_cfg.proxy_url.as_deref()))?;
    let workspaces = if args.workspaces.is_empty() && cli_workspace.is_none() {
        gw_cfg.allowed_workspaces.clone()
    } else {
        resolve_workspaces(&args.workspaces, cli_workspace, cfg)?
    };
    let allowed_ws: BTreeSet<String> = workspaces.iter().cloned().collect();
    let local_server_url = resolve_local_server_url(cli_server, cfg);
    let local_token = local::read_local_token(cfg, data_dir);

    let signer = Arc::new(
        LocalSigner::from_pem(&enrollment.outpost_privkey_pem)
            .map_err(|e| anyhow::anyhow!("load node signing key: {e}"))?,
    );
    let hpke = Arc::new(load_or_create_hpke_keypair(
        paths,
        &enrollment.outpost_id,
        enrollment.enrollment_gen,
    )?);

    let reqwest_client = build_reqwest_client(ca_bundle.as_deref(), Duration::from_secs(60))?;
    let local_client = build_reqwest_client(None, Duration::from_secs(60))?;
    let acl = Arc::new(LocalAclChecker {
        allowed: allowed_ws.clone(),
    });
    let rev_store = Arc::new(FileRevocationStore::open(paths.revocations())?);
    let commit_sink = Arc::new(FileDropCommitSink::open(
        paths.drop_ledger(),
        local_client.clone(),
        local_server_url.clone(),
        local_token.clone(),
        enrollment.tenant_id.clone(),
    )?);
    let gw_drop_client = Arc::new(GatewayDropClient {
        client: reqwest_client,
        gateway_origin: enrollment.gateway_origin.clone(),
        tenant_id: enrollment.tenant_id.clone(),
        node_id: enrollment.outpost_id.clone(),
        enrollment_gen: enrollment.enrollment_gen,
        privkey_pem: enrollment.outpost_privkey_pem.clone(),
    });
    let sender_keys = Arc::new(load_sender_keys(data_dir, &enrollment.owner_sub));
    let drainer = Arc::new(OfflineDropDrainer::new(
        enrollment.tenant_id.clone(),
        enrollment.outpost_id.clone(),
        hpke,
        signer.clone(),
        gw_drop_client,
        rev_store,
        sender_keys,
        acl.clone(),
        commit_sink,
        escurel_link_adapter::DEFAULT_MAX_OFFLINE_AGE_SEC,
    ));

    if args.drain_only {
        let summary = run_drain_once(&drainer, &paths.config()).await?;
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "revocation_seq": summary.revocation_seq,
                "outcomes_count": summary.outcomes.len(),
            }))?
        );
        return Ok(());
    }

    let _pid_guard = PidFileGuard::acquire(paths.link_pid())?;
    let ingest_store = Arc::new(
        FileIngestStore::new(paths.ingest_dir())
            .map_err(|e| anyhow::anyhow!("open ingest store: {e}"))?,
    );
    let ingest = Arc::new(ChunkedIngestService::new(
        enrollment.outpost_id.clone(),
        signer,
        ingest_store,
    ));
    let dispatcher = Arc::new(EscurelLinkDispatcher::new(
        Arc::new(LocalMcpBackend {
            client: local_client,
            local_server_url,
            local_token,
            tenant_id: enrollment.tenant_id.clone(),
        }),
        Arc::new(NoopEventHintSource),
        ingest,
        Arc::new(StderrAuditSink),
    ));
    let policy = Arc::new(EscurelTrustPolicy::new(EscurelPolicyConfig {
        approval_mode: gw_cfg.approval_mode.into(),
        allowed_workspaces: allowed_ws,
        acl_checker: acl,
        trust_bundle: Some(enrollment.trust_bundle.clone()),
        read_only_tools: default_read_only_tools(),
    }));
    let replay = Arc::new(
        FileReplayLedger::new(paths.replay(), DEFAULT_MAX_REPLAY_ENTRIES, None)
            .map_err(|e| anyhow::anyhow!("open replay ledger: {e}"))?,
    );

    let cfg_path_for_ev = paths.config();
    let drainer_for_ev = drainer.clone();
    let rt_handle = tokio::runtime::Handle::current();
    let link_cfg = RelayLinkConfig {
        link_url: enrollment.link_url.clone(),
        allow_insecure_transport: effective_insecure,
        outpost_version: env!("CARGO_PKG_VERSION").to_owned(),
        allowed_channels: ALLOWED_LINK_CHANNELS
            .iter()
            .map(|s| (*s).to_owned())
            .collect(),
        ca_bundle_path: ca_bundle,
        proxy,
        on_event: Some(Arc::new(move |ev| match ev {
            RelayEvent::Ready {
                session_id,
                bundle_version,
            } => {
                if let Ok(Some(mut c)) = read_json_opt::<GatewayConfigFile>(&cfg_path_for_ev) {
                    c.last_connected_unix = Some(now_unix_s());
                    let _ = write_json_0600(&cfg_path_for_ev, &c);
                }
                let _ = writeln!(
                    io::stderr(),
                    "{}",
                    serde_json::json!({
                        "event": "ready",
                        "session_id": session_id,
                        "bundle_version": bundle_version,
                    })
                );
                let d = drainer_for_ev.clone();
                let cp = cfg_path_for_ev.clone();
                rt_handle.spawn(async move {
                    let _ = run_drain_once(&d, &cp).await;
                });
            }
            RelayEvent::WakeTriggerProcessed => {
                let d = drainer_for_ev.clone();
                let cp = cfg_path_for_ev.clone();
                rt_handle.spawn(async move {
                    let _ = run_drain_once(&d, &cp).await;
                });
            }
            RelayEvent::Disconnected { reason } => {
                let _ = writeln!(
                    io::stderr(),
                    "{}",
                    serde_json::json!({ "event": "disconnected", "reason": reason })
                );
            }
            RelayEvent::ClockSkewDetected { message } => {
                let _ = writeln!(
                    io::stderr(),
                    "{}",
                    serde_json::json!({ "event": "clock_skew", "message": message })
                );
            }
            RelayEvent::TrustUpdated { bundle_version } => {
                let _ = writeln!(
                    io::stderr(),
                    "{}",
                    serde_json::json!({ "event": "trust_updated", "bundle_version": bundle_version })
                );
            }
            RelayEvent::StateChanged(_) => {}
        })),
        ..Default::default()
    };

    let client = Arc::new(RelayLinkClient::new(
        enr_store, replay, None, dispatcher, policy, link_cfg, None,
    ));
    let wake_handle = client.wake_handle();
    let stop_client = client.clone();
    let stop_flag = args.stop_flag.clone();
    let wake_flag = args.wake_flag.clone();

    tokio::spawn(async move {
        let mut last_wake = String::new();
        let mut interval = tokio::time::interval(Duration::from_millis(200));
        loop {
            interval.tick().await;
            if let Some(ref sf) = stop_flag
                && sf.exists()
            {
                let _ = std::fs::remove_file(sf);
                stop_client.request_stop();
                break;
            }
            if let Some(ref wf) = wake_flag
                && let Ok(content) = std::fs::read_to_string(wf)
                && !content.is_empty()
                && content != last_wake
            {
                last_wake = content;
                wake_handle.notify_wake_or_network_change();
            }
        }
    });

    let sig_client = client.clone();
    tokio::spawn(async move {
        let _ = tokio::signal::ctrl_c().await;
        sig_client.request_stop();
    });

    client.run().await;
    Ok(())
}

fn cmd_status(paths: &GatewayPaths, json_output: bool) -> Result<()> {
    let enr_store = FileEnrollmentStore::new(paths.enrollment(), true);
    let enrollment = enr_store.load().ok().flatten();
    let gw_cfg = read_json_opt::<GatewayConfigFile>(&paths.config())
        .ok()
        .flatten();
    let pending = read_json_opt::<PendingSasFile>(&paths.pending())
        .ok()
        .flatten();
    let link_pid = std::fs::read_to_string(paths.link_pid())
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .filter(|pid| pid_is_alive(*pid));

    let value = serde_json::json!({
        "paired": enrollment.is_some(),
        "link_running": link_pid.is_some(),
        "link_pid": link_pid,
        "gateway_origin": enrollment.as_ref().map(|e| e.gateway_origin.as_str()),
        "link_url": enrollment.as_ref().map(|e| e.link_url.as_str()),
        "tenant_id": enrollment.as_ref().map(|e| e.tenant_id.as_str()),
        "node_id": enrollment.as_ref().map(|e| e.outpost_id.as_str()),
        "enrollment_gen": enrollment.as_ref().map(|e| e.enrollment_gen),
        "workspaces": gw_cfg.as_ref().map(|c| c.allowed_workspaces.clone()).unwrap_or_default(),
        "approval_mode": gw_cfg.as_ref().map(|c| c.approval_mode),
        "hpke_enc_kid": gw_cfg.as_ref().and_then(|c| c.hpke_enc_kid.as_deref()),
        "hpke_public_key_b64url": gw_cfg.as_ref().and_then(|c| c.hpke_public_key_b64url.as_deref()),
        "last_connected_unix": gw_cfg.as_ref().and_then(|c| c.last_connected_unix),
        "last_drain_unix": gw_cfg.as_ref().and_then(|c| c.last_drain_unix),
        "pending_sas": pending.map(|p| serde_json::json!({
            "pairing_id": p.pairing_id,
            "sas": p.sas,
            "gateway_origin": p.gateway_origin,
            "org_name": p.org_name,
        })),
    });

    if json_output {
        println!("{}", serde_json::to_string_pretty(&value)?);
    } else if let Some(ref enr) = enrollment {
        println!("Cloud Gateway: paired");
        println!("  Origin:  {}", enr.gateway_origin);
        println!("  Node ID: {}", enr.outpost_id);
        println!("  Tenant:  {}", enr.tenant_id);
        println!(
            "  Relay:   {}",
            if link_pid.is_some() {
                "connected/running"
            } else {
                "stopped"
            }
        );
    } else {
        println!("Cloud Gateway: not paired");
    }
    Ok(())
}

fn cmd_unpair(paths: &GatewayPaths, json_output: bool) -> Result<()> {
    let stopped = stop_running_link(&paths.link_pid());
    for file in [
        paths.enrollment(),
        paths.config(),
        paths.replay(),
        paths.hpke_key(),
        paths.pending(),
        paths.link_pid(),
    ] {
        let _ = std::fs::remove_file(file);
    }
    let _ = std::fs::remove_dir_all(paths.drops_dir());
    let _ = std::fs::remove_dir_all(paths.ingest_dir());
    let out = serde_json::json!({
        "unpaired": true,
        "stopped_link": stopped,
    });
    if json_output {
        println!("{}", serde_json::to_string_pretty(&out)?);
    } else {
        println!("Unpaired from cloud gateway. Your local knowledge base files were not touched.");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_node_auth_message_matches_gateway_spec() {
        let msg = canonical_node_auth_message(
            "POST",
            "/node/drop/d1/ack",
            "",
            "t_acme",
            "node_1",
            3,
            1_700_000_000,
            "nonce42",
            "deadbeef",
        );
        assert_eq!(
            msg,
            "escurel-node-auth/1\nPOST\n/node/drop/d1/ack\n\nt_acme\nnode_1\n3\n1700000000\nnonce42\ndeadbeef"
        );
    }

    #[test]
    fn local_mcp_headers_propagate_identity_and_strip_reserved_groups() {
        let mut src = BTreeMap::new();
        src.insert("Authorization".to_owned(), "Bearer attacker".to_owned());
        src.insert("x-escurel-gateway-subject".to_owned(), "spoofed".to_owned());
        src.insert("Mcp-Session-Id".to_owned(), "sess-9".to_owned());
        src.insert("Accept".to_owned(), "application/json".to_owned());

        let authz = TrustDecision {
            allowed: true,
            paired_subject: "paired:alice@acme.test".to_owned(),
            effective_subject: "alice@acme.test".to_owned(),
            roles: vec![
                "ops".to_owned(),
                "escurel:admin".to_owned(),
                "admin".to_owned(),
                "owner".to_owned(),
                "reviewers".to_owned(),
            ],
            is_admin: false,
            ..Default::default()
        };

        let h = build_local_mcp_headers(Some("local-secret"), &authz, "t_acme", &src).unwrap();
        assert_eq!(h.get(AUTHORIZATION).unwrap(), "Bearer local-secret");
        assert_eq!(h.get(GATEWAY_SUBJECT_HEADER).unwrap(), "alice@acme.test");
        assert_eq!(h.get(GATEWAY_TENANT_HEADER).unwrap(), "t_acme");
        assert_eq!(h.get(GATEWAY_GROUPS_HEADER).unwrap(), "ops,reviewers");
        assert_eq!(h.get("mcp-session-id").unwrap(), "sess-9");
        assert_eq!(h.get("accept").unwrap(), "application/json");
    }

    #[test]
    fn file_revocation_store_persists_and_rejects_rollback() {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("revocations.json");
        let store = FileRevocationStore::open(path.clone()).unwrap();
        assert_eq!(store.current_seq(), 0);
        store
            .apply_delta(&RevocationDelta {
                revocation_seq: 5,
                revoked_device_ids: vec!["dev-old".to_owned()],
                revoked_subs: vec!["mallory@acme.test".to_owned()],
            })
            .unwrap();
        assert!(store.is_revoked("dev-old", ""));
        assert!(store.is_revoked("", "mallory@acme.test"));
        assert!(!store.is_revoked("dev-ok", "alice@acme.test"));
        // Rollback rejected!
        assert!(
            store
                .apply_delta(&RevocationDelta {
                    revocation_seq: 4,
                    revoked_device_ids: vec![],
                    revoked_subs: vec![],
                })
                .is_err()
        );
        // Reopen preserves monotonic state.
        let reopened = FileRevocationStore::open(path).unwrap();
        assert_eq!(reopened.current_seq(), 5);
        assert!(reopened.is_revoked("dev-old", ""));
    }

    #[test]
    fn pairing_uri_normalization_and_workspace_validation() {
        let uri =
            "escurel-pair://v2?gw=https://gw.test&c=ABC123&k=0123456789abcdef0123456789abcdef";
        let norm = normalize_escurel_pairing_uri(uri).unwrap();
        assert!(norm.starts_with("epl-pair://v2?"));
        assert!(normalize_escurel_pairing_uri("http://bad#frag").is_err());

        let ws = resolve_workspaces(&["team-ops".to_owned()], None, None).unwrap();
        assert_eq!(ws, vec!["team-ops".to_owned()]);
        assert!(resolve_workspaces(&["../bad".to_owned()], None, None).is_err());
    }
}
