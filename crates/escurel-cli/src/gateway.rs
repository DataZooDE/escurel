//! Cloud gateway pairing & outbound relay (`escurel gateway pair | link | status | unpair | export-drop-key | add-sender`).
//!
//! Reuses `escurel-link-adapter`, `escurel-offline-drop`, and `datazoo-link-node` directly
//! with zero protocol reimplementation:
//! - `pair`: normalizes `escurel-pair://v2?...`, claims pairing via `PairingClient`, displays
//!   the 6-digit SAS code, waits for local + Console confirmation, persists `enrollment.json`
//!   (`0600`) and generates an RFC 9180 HPKE keypair bound to `(node_id, enrollment_gen)`.
//! - `link`: maintains an outbound WSS relay forwarding `/w/{ws}/mcp`, SSE hints, and chunked
//!   ingest to the live local `escurel-server` (via `local::resolve_local_info` + `.no_proxy()`),
//!   propagating verified assertion identity headers so team workspaces enforce two-person
//!   approval (`self_review`). Relayed chunked ingests are forwarded into local `escurel-server`
//!   `/w/{ws}/ingest/upload` **before** returning a signed receipt. Automatically runs
//!   serialized, paginated `OfflineDropDrainer` (revocation-first barrier + HPKE decrypt +
//!   idempotent ingest + owner-signed receipt) on connect, wake, and periodic retry tick.
//! - `export-drop-key`: exports this desktop's HPKE public descriptor + owner ES256 receipt
//!   signing public key so mobile companions can pin both keys.
//! - `add-sender`: registers an authorized sender device public key (`0600` atomic store)
//!   required by `OfflineDropDrainer` to verify sender signatures and subject binding.
//! - `status`: reports enrollment metadata, HPKE + owner key descriptors, pending SAS, and relay state.
//! - `unpair`: stops any running relay process and wipes enrollment/key material (`0600` files)
//!   without touching local knowledge base files.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, BufRead as _, IsTerminal as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use async_trait::async_trait;
use base64::Engine as _;
use clap::{Args, Subcommand, ValueEnum};
use datazoo_link_core::{
    CoreSigner as _, LocalSigner, b64url_decode, b64url_encode, es256_sign, es256_verify,
    is_valid_workspace_id, sha256_hex,
};
use datazoo_link_node::{
    CloudEnrollment, DEFAULT_MAX_REPLAY_ENTRIES, EnrollmentStore, FileEnrollmentStore,
    FileReplayLedger, HttpClient as _, HttpRequest, HyperlessHttpClient, PairingClaimRequest,
    PairingClient, PairingClientConfig, ProxyConfig, ProxyRoute, RelayEvent, RelayLinkClient,
    RelayLinkConfig, TrustDecision, make_proxy_auths, make_proxy_resolver, proxy_source_id,
};
use escurel_link_adapter::{
    AdapterError, ApprovalMode, AuditRecord, AuditSink, ChunkedIngestService, DrainOutcome,
    DropCommitOutcome, DropCommitSink, DropGatewayClient, EscurelLinkDispatcher,
    EscurelPolicyConfig, EscurelTrustPolicy, EventHintSource, FileIngestStore, IngestStore,
    McpBackend, McpForwardRequest, McpForwardResponse, NackReason, OfflineDropDrainer,
    OwnerReceipt, PendingDropSummary, RevocationDelta, RevocationStore, SenderDeviceRecord,
    SenderKeyDirectory, SseHint, WorkspaceAclChecker, default_read_only_tools,
    parse_node_pairing_input,
};
use escurel_local::{create_dir_0700, write_secret_0600};
use escurel_offline_drop::{DropAad, DropInnerPayload, HpkeKeypair};
use p256::ecdsa::VerifyingKey;
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue};
use reqwest::redirect::Policy;
use serde::{Deserialize, Serialize};
use tokio::sync::{Notify, mpsc};

use crate::local;

const GATEWAY_SUBDIR: &str = "gateway";
const ENROLLMENT_FILE: &str = "enrollment.json";
const REPLAY_FILE: &str = "replay.json";
const CONFIG_FILE: &str = "config.json";
const HPKE_KEY_FILE: &str = "hpke_key.json";
const PENDING_FILE: &str = "pending.json";
const SENDER_DEVICES_FILE: &str = "sender_devices.json";
const LINK_PID_FILE: &str = "link.pid";
const LINK_LOCK_FILE: &str = "link.lock";
const INGEST_SUBDIR: &str = "ingest";
const DROPS_SUBDIR: &str = "drops";
const REVOCATIONS_FILE: &str = "revocations.json";
const DROP_LEDGER_FILE: &str = "drop_ledger.json";
const MAX_LOCAL_RESPONSE_BYTES: usize = 16 * 1024 * 1024;
/// Raw byte cap leaving headroom for base64 + JSON envelope under local server's 16 MiB body cap.
const MAX_LOCAL_INGEST_RAW_BYTES: usize = 11 * 1024 * 1024;
const DROP_LIST_PAGE_LIMIT: usize = 50;
const DROP_LIST_MAX_PAGES: usize = 20;
const DRAIN_RETRY_INTERVAL_SECS: u64 = 30;
const ALLOWED_LINK_CHANNELS: &[&str] = &["mcp", "events", "ingest", "drop"];
const GATEWAY_BOOTSTRAP_TOOL: &str = "escurel_gateway_bootstrap";
const MAX_REGISTERED_SENDERS: usize = 64;
const MAX_REGISTERED_SENDERS_PER_SUBJECT: usize = 16;
const SENDER_POP_MAX_SKEW_SECS: i64 = 300;
const MAX_SEEN_BOOTSTRAP_NONCES: usize = 1024;

pub const GATEWAY_SUBJECT_HEADER: &str = "x-escurel-gateway-subject";
pub const GATEWAY_TENANT_HEADER: &str = "x-escurel-gateway-tenant";
pub const GATEWAY_GROUPS_HEADER: &str = "x-escurel-gateway-groups";

#[derive(Subcommand, Debug)]
pub enum GatewayCmd {
    /// Pair this desktop node with an `escurel-gateway` (use `--stdin` to keep the secret off argv).
    Pair(PairArgs),
    /// Maintain the outbound WSS relay link and drain offline HPKE drops into local `escurel-server`.
    Link(LinkArgs),
    /// Export this desktop's HPKE public key and owner receipt-signing key descriptor.
    ExportDropKey,
    /// Update the local knowledge bases exposed through this desktop's Cloud Gateway link.
    SetWorkspaces(SetWorkspacesArgs),
    /// Register an authorized sender device public key for offline HPKE drop verification.
    AddSender(AddSenderArgs),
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
    /// Pairing URI (`https://<origin>/pair#v=3&...`, `escurel-pair://v2?...`, or `epl-pair://v2?...`).
    /// Deprecated: prefer `--stdin` so the one-time pairing code stays off process argv.
    #[arg(
        value_name = "URI",
        required_unless_present = "stdin",
        conflicts_with = "stdin"
    )]
    pub uri: Option<String>,
    /// Read the pairing URI from standard input (recommended; keeps the one-time code off argv).
    #[arg(long)]
    pub stdin: bool,
    /// Friendly hostname shown in the gateway Console.
    #[arg(long)]
    pub host: Option<String>,
    /// Workspace names permitted through this relay (repeatable or comma-separated; defaults to single default workspace).
    #[arg(
        long = "allow-workspace",
        visible_alias = "workspaces",
        value_delimiter = ','
    )]
    pub allow_workspaces: Vec<String>,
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
    /// Override allowed workspaces for this link session (repeatable or comma-separated).
    #[arg(
        long = "allow-workspace",
        visible_alias = "workspaces",
        value_delimiter = ','
    )]
    pub allow_workspaces: Vec<String>,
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

#[derive(Args, Debug)]
pub struct SetWorkspacesArgs {
    /// Workspace names permitted through this relay (repeatable or comma-separated).
    #[arg(
        long = "allow-workspace",
        visible_alias = "workspaces",
        value_delimiter = ',',
        required = true
    )]
    pub allow_workspaces: Vec<String>,
}

#[derive(Args, Debug)]
pub struct AddSenderArgs {
    /// Unique sender device identifier (e.g. `android-pixel9`).
    #[arg(long)]
    pub device_id: String,
    /// Standard base64-encoded SEC1 P-256 verifying key bytes.
    #[arg(long)]
    pub pubkey_sec1_b64: String,
    /// Authoritative owner subject bound to this sender device (e.g. `alice@acme.test`).
    #[arg(long)]
    pub owner_sub: String,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct SenderDeviceEntry {
    device_id: String,
    public_key_sec1_b64: String,
    owner_sub: String,
    #[serde(default)]
    last_seen_unix: i64,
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
    fn sender_devices(&self) -> PathBuf {
        self.root.join(SENDER_DEVICES_FILE)
    }
    fn link_pid(&self) -> PathBuf {
        self.root.join(LINK_PID_FILE)
    }
    fn link_lock(&self) -> PathBuf {
        self.root.join(LINK_LOCK_FILE)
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

/// Fail-closed workspace resolution: when `--allow-workspace` is omitted, exposes ONLY the
/// single default/specified workspace (never silently grants every configured workspace).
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
            if let Some(ref def) = c.server.default_workspace
                && is_valid_workspace_id(def)
            {
                out.insert(def.clone());
            } else if c.workspaces.contains_key("personal") {
                out.insert("personal".to_owned());
            } else if let Some(first) = c.workspaces.keys().next()
                && is_valid_workspace_id(first)
            {
                out.insert(first.clone());
            }
        }
    }
    if out.is_empty() {
        out.insert("personal".to_owned());
    }
    Ok(out.into_iter().collect())
}

fn resolve_link_workspaces(
    explicit: &[String],
    cli_workspace: Option<&str>,
    gw_cfg: &GatewayConfigFile,
    cfg: Option<&local::LocalConfig>,
) -> Result<Vec<String>> {
    if explicit.is_empty() && cli_workspace.is_none() && !gw_cfg.allowed_workspaces.is_empty() {
        resolve_workspaces(&gw_cfg.allowed_workspaces, None, None)
    } else {
        resolve_workspaces(explicit, cli_workspace, cfg)
    }
}

/// Resolve the effective outbound [`ProxyConfig`] for gateway commands.
///
/// Precedence: CLI `--proxy` > `gateway/config.json` `proxy_url` > `[network.proxy]` in
/// `config.toml` > `ProxyMode::Automatic` (`HTTPS_PROXY`/`NO_PROXY` -> OS system proxy -> direct).
/// Omitting `--proxy` never disables proxy resolution!
fn resolve_gateway_proxy_config(
    cli_proxy: Option<&str>,
    gw_cfg_proxy: Option<&str>,
    ca_bundle: Option<&Path>,
    local_cfg: Option<&local::LocalConfig>,
) -> Result<ProxyConfig> {
    let default_section = escurel_local::NetworkProxySection::default();
    let section = local_cfg
        .and_then(|c| c.network.proxy.as_ref())
        .unwrap_or(&default_section);
    let override_proxy = cli_proxy
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| gw_cfg_proxy.map(str::trim).filter(|s| !s.is_empty()));
    escurel_net::build_proxy_config(section, override_proxy, ca_bundle)
        .map_err(|e| anyhow::anyhow!("invalid proxy configuration: {e}"))
}

/// Validate a `--proxy` string before persisting to `gateway/config.json` (never stores userinfo).
fn sanitize_persistable_proxy(raw: Option<String>) -> Result<Option<String>> {
    let Some(s) = raw else {
        return Ok(None);
    };
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let lower = trimmed.to_ascii_lowercase();
    if matches!(lower.as_str(), "direct" | "none" | "automatic" | "auto") {
        return Ok(Some(if lower == "none" {
            "direct".to_owned()
        } else if lower == "auto" {
            "automatic".to_owned()
        } else {
            lower
        }));
    }
    escurel_net::validate_persistable_proxy_url(trimmed)
        .map(Some)
        .map_err(|e| anyhow::anyhow!("{e}"))
}

/// Loopback-only HTTP client for local `escurel-server` calls: always sets `.no_proxy()`
/// so ambient `HTTP_PROXY`/`HTTPS_PROXY` can never capture the owner bearer token.
fn build_loopback_reqwest_client(timeout: Duration) -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .redirect(Policy::none())
        .no_proxy()
        .connect_timeout(Duration::from_secs(5))
        .timeout(timeout)
        .build()
        .context("build loopback HTTP client")
}

async fn read_bounded_bytes(mut resp: reqwest::Response, max_bytes: usize) -> Result<Vec<u8>> {
    if let Some(len) = resp.content_length()
        && len > max_bytes as u64
    {
        bail!("HTTP response ({len} bytes) exceeds limit ({max_bytes} bytes)");
    }
    let mut buf = Vec::new();
    while let Some(chunk) = resp.chunk().await.context("read HTTP response chunk")? {
        if buf.len().saturating_add(chunk.len()) > max_bytes {
            bail!("HTTP response exceeded limit ({max_bytes} bytes)");
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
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

fn is_reserved_identity(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    matches!(lower.as_str(), "owner" | "anonymous" | "admin" | "public")
        || lower.starts_with("escurel:")
        || lower.starts_with("companion:")
        || lower.starts_with("agent:")
        || lower.starts_with("group:")
}

fn validate_mcp_profile_value(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "personal" => Some("personal"),
        "knowledge" => Some("knowledge"),
        "agent" => Some("agent"),
        "full" => Some("full"),
        _ => None,
    }
}

fn mcp_profile_rank(canonical: &str) -> u8 {
    match canonical {
        "personal" => 0,
        "knowledge" => 1,
        "agent" => 2,
        _ => 3,
    }
}

/// Extract and validate any `?profile=<value>` query parameter(s) from a relayed MCP path.
/// Untrusted query parameters are stripped; invalid `profile` values fail closed with Err.
/// Multiple valid `profile=` parameters narrow to the strictest profile (`personal < knowledge < agent < full`).
fn extract_validated_query_profile(
    req_path: &str,
) -> std::result::Result<Option<&'static str>, &'static str> {
    let Some((_, raw_query)) = req_path.split_once('?') else {
        return Ok(None);
    };
    let mut selected: Option<&'static str> = None;
    for pair in raw_query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v_opt) = match pair.split_once('=') {
            Some((k, v)) => (k, Some(v)),
            None => (pair, None),
        };
        let key_decoded = datazoo_link_core::url_decode(k);
        if key_decoded == "profile" {
            let raw_val = v_opt.ok_or("ESC-INVALID-PROFILE")?;
            let val_decoded = datazoo_link_core::url_decode(raw_val);
            let canonical =
                validate_mcp_profile_value(&val_decoded).ok_or("ESC-INVALID-PROFILE")?;
            selected = Some(match selected {
                Some(prev) if mcp_profile_rank(prev) <= mcp_profile_rank(canonical) => prev,
                _ => canonical,
            });
        }
    }
    Ok(selected)
}

fn node_offline_mcp_response(detail: &str) -> McpForwardResponse {
    let body = serde_json::to_vec(&serde_json::json!({
        "error": "NODE_OFFLINE",
        "error_code": "NODE_OFFLINE",
        "message": "Local Escurel daemon is offline.",
        "detail": detail,
    }))
    .unwrap_or_else(|_| br#"{"error":"NODE_OFFLINE"}"#.to_vec());
    let mut headers = BTreeMap::new();
    headers.insert("content-type".to_owned(), "application/json".to_owned());
    McpForwardResponse {
        status: 503,
        headers,
        body,
    }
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
    // Validate and allowlist `x-escurel-profile` (personal|knowledge|agent|full, lowercased).
    for (k, v) in src_headers {
        let lower = k.to_ascii_lowercase();
        if lower == "x-escurel-profile" {
            let Some(canonical) = validate_mcp_profile_value(v) else {
                bail!("ESC-INVALID-PROFILE: invalid X-Escurel-Profile value");
            };
            out.insert(
                HeaderName::from_static("x-escurel-profile"),
                HeaderValue::from_static(canonical),
            );
        } else if matches!(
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
            .filter(|r| !r.is_empty() && !is_reserved_identity(r))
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

/// Build the exact JSON body expected by `escurel-server`'s `IngestUploadRequest`
/// (`content_type`, `skill`, `park_in_inbox: true`, `event_id`, `filename`, `bytes_b64`).
pub(crate) fn build_local_ingest_payload(
    content: &[u8],
    filename: &str,
    content_type: &str,
    event_id: &str,
    skill: Option<&str>,
) -> Result<serde_json::Value> {
    if content.len() > MAX_LOCAL_INGEST_RAW_BYTES {
        bail!(
            "upload ({} bytes) exceeds local JSON ingest limit ({MAX_LOCAL_INGEST_RAW_BYTES} bytes)",
            content.len()
        );
    }
    let b64 = base64::engine::general_purpose::STANDARD.encode(content);
    let mut obj = serde_json::json!({
        "bytes_b64": b64,
        "filename": filename,
        "content_type": content_type,
        "event_id": event_id,
        "park_in_inbox": true,
    });
    if let Some(sk) = skill.map(str::trim).filter(|s| !s.is_empty()) {
        obj["skill"] = serde_json::Value::String(sk.to_owned());
    }
    Ok(obj)
}

#[allow(clippy::too_many_arguments)]
async fn ingest_to_local_server(
    client: &reqwest::Client,
    local_server_url: &str,
    local_token: Option<&str>,
    tenant_id: &str,
    workspace: &str,
    sender_sub: &str,
    event_id: &str,
    filename: &str,
    content_type: &str,
    skill: Option<&str>,
    content: &[u8],
) -> escurel_link_adapter::Result<()> {
    if content.len() > MAX_LOCAL_INGEST_RAW_BYTES {
        return Err(AdapterError::PayloadTooLarge(format!(
            "upload ({} bytes) exceeds local JSON ingest limit ({MAX_LOCAL_INGEST_RAW_BYTES} bytes)",
            content.len()
        )));
    }
    let payload = build_local_ingest_payload(content, filename, content_type, event_id, skill)
        .map_err(|e| AdapterError::InvalidRequest(e.to_string()))?;
    let url = format!("{local_server_url}/w/{workspace}/ingest/upload");
    let authz = TrustDecision {
        allowed: true,
        paired_subject: format!("paired:{sender_sub}"),
        effective_subject: sender_sub.to_owned(),
        roles: vec!["device".to_owned()],
        is_admin: false,
        ..Default::default()
    };
    let headers = build_local_mcp_headers(local_token, &authz, tenant_id, &BTreeMap::new())
        .map_err(|e| AdapterError::StorageError(e.to_string()))?;
    let resp = client
        .post(&url)
        .headers(headers)
        .json(&payload)
        .send()
        .await
        .map_err(|e| {
            AdapterError::UpstreamError(format!(
                "NODE_OFFLINE: local ingest upload POST {url}: {e}"
            ))
        })?;
    if !resp.status().is_success() {
        let status = resp.status();
        let body = read_bounded_bytes(resp, 4096).await.unwrap_or_default();
        let msg = format!(
            "local ingest upload returned HTTP {status}: {}",
            String::from_utf8_lossy(&body)
        );
        return match status.as_u16() {
            403 => Err(AdapterError::Forbidden(msg)),
            413 => Err(AdapterError::PayloadTooLarge(msg)),
            400 | 404 | 405 | 409 | 415 | 422 => Err(AdapterError::InvalidRequest(msg)),
            502..=504 => Err(AdapterError::UpstreamError(format!("NODE_OFFLINE: {msg}"))),
            _ => Err(AdapterError::StorageError(msg)),
        };
    }
    Ok(())
}

/// Fail closed if an existing `hpke_key.json` is corrupt or mismatched with `(node_id, enrollment_gen)`
/// (never silently rotate keys and break in-flight offline drops!).
fn load_or_create_hpke_keypair(
    paths: &GatewayPaths,
    node_id: &str,
    enrollment_gen: u64,
) -> Result<HpkeKeypair> {
    let key_path = paths.hpke_key();
    if key_path.exists() {
        let kp = HpkeKeypair::load_0600(&key_path).map_err(|e| {
            anyhow::anyhow!(
                "refusing to rotate corrupt HPKE keypair {}: {e}",
                key_path.display()
            )
        })?;
        if kp.node_id() != node_id || kp.enrollment_gen() != enrollment_gen {
            bail!(
                "HPKE keypair {} does not match enrollment ({node_id}, gen={enrollment_gen}); run `escurel gateway unpair` and re-pair cleanly",
                key_path.display()
            );
        }
        return Ok(kp);
    }
    let kp = HpkeKeypair::generate(node_id, enrollment_gen)
        .map_err(|e| anyhow::anyhow!("generate HPKE keypair: {e}"))?;
    kp.save_0600(&key_path)
        .map_err(|e| anyhow::anyhow!("save HPKE keypair {}: {e}", key_path.display()))?;
    Ok(kp)
}

fn export_owner_signing_pubkey_b64(enrollment: &CloudEnrollment) -> Result<String> {
    let signer = LocalSigner::from_pem(&enrollment.outpost_privkey_pem)
        .map_err(|e| anyhow::anyhow!("load node signing key: {e}"))?;
    export_owner_signing_pubkey_b64_from_signer(&signer)
}

fn export_owner_signing_pubkey_b64_from_signer(signer: &LocalSigner) -> Result<String> {
    let jwk = signer
        .public_keys()
        .into_iter()
        .next()
        .ok_or_else(|| anyhow::anyhow!("node signing key missing public JWK"))?;
    let x = b64url_decode(&jwk.x).map_err(|e| anyhow::anyhow!("decode JWK x: {e}"))?;
    let y = b64url_decode(&jwk.y).map_err(|e| anyhow::anyhow!("decode JWK y: {e}"))?;
    let mut sec1 = Vec::with_capacity(65);
    sec1.push(0x04);
    sec1.extend_from_slice(&x);
    sec1.extend_from_slice(&y);
    Ok(b64url_encode(&sec1))
}

fn normalize_gateway_origin_key(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if let Some((scheme, rest)) = trimmed.split_once("://") {
        let (host, path) = match rest.find('/') {
            Some(idx) => (&rest[..idx], &rest[idx..]),
            None => (rest, ""),
        };
        format!(
            "{}://{}{}",
            scheme.to_ascii_lowercase(),
            host.to_ascii_lowercase(),
            path
        )
    } else {
        trimmed.to_owned()
    }
}

#[allow(clippy::too_many_arguments)]
fn canonical_drop_key_descriptor_message(
    gateway_origin: &str,
    tenant_id: &str,
    node_id: &str,
    enrollment_gen: u64,
    enc_kid: &str,
    hpke_public_key_b64url: &str,
    hpke_alg: &str,
    owner_signing_pubkey_b64: &str,
) -> Result<String> {
    for field in [
        gateway_origin,
        tenant_id,
        node_id,
        enc_kid,
        hpke_public_key_b64url,
        hpke_alg,
        owner_signing_pubkey_b64,
    ] {
        if field.is_empty() || field.chars().any(char::is_control) {
            bail!("drop-key descriptor field contains invalid control characters or is empty");
        }
    }
    Ok(format!(
        "escurel-drop-key-descriptor/1\n{gateway_origin}\n{tenant_id}\n{node_id}\n{enrollment_gen}\n{enc_kid}\n{hpke_public_key_b64url}\n{hpke_alg}\n{owner_signing_pubkey_b64}"
    ))
}

fn canonical_sender_bootstrap_pop_message(
    gateway_origin: &str,
    workspace: &str,
    device_id: &str,
    pubkey_sec1_b64: &str,
    ts: i64,
    nonce: &str,
) -> String {
    let norm_origin = normalize_gateway_origin_key(gateway_origin);
    format!(
        "escurel-sender-bootstrap/1\n{norm_origin}\n{workspace}\n{device_id}\n{pubkey_sec1_b64}\n{ts}\n{nonce}"
    )
}

fn derive_sender_device_id_from_sec1(raw_sec1: &[u8]) -> String {
    let pk_b64url = b64url_encode(raw_sec1);
    format!("device-{}", &sha256_hex(pk_b64url.as_bytes())[..16])
}

fn build_signed_drop_key_descriptor_json(
    gateway_origin: &str,
    tenant_id: &str,
    node_id: &str,
    enrollment_gen: u64,
    hpke: &HpkeKeypair,
    signer: &LocalSigner,
) -> Result<serde_json::Value> {
    let clean_origin = gateway_origin.trim().trim_end_matches('/');
    let desc = hpke.public_descriptor();
    let owner_pk_b64 = export_owner_signing_pubkey_b64_from_signer(signer)?;
    let msg = canonical_drop_key_descriptor_message(
        clean_origin,
        tenant_id,
        node_id,
        enrollment_gen,
        &desc.enc_kid,
        &desc.public_key_b64url,
        &desc.alg,
        &owner_pk_b64,
    )?;
    let sig = signer
        .sign_es256(msg.as_bytes())
        .map_err(|e| anyhow::anyhow!("sign drop-key descriptor: {e}"))?;
    Ok(serde_json::json!({
        "gateway_url": clean_origin,
        "gateway_origin": clean_origin,
        "tenant_id": tenant_id,
        "node_id": node_id,
        "enrollment_gen": enrollment_gen,
        "enc_kid": desc.enc_kid,
        "hpke_public_key_b64url": desc.public_key_b64url,
        "hpke_alg": desc.alg,
        "owner_signing_pubkey_b64": owner_pk_b64,
        "descriptor_sig": b64url_encode(&sig),
    }))
}

fn pid_is_alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let filter = format!("PID eq {pid}");
        let needle = format!(",\"{pid}\",");
        std::process::Command::new("tasklist")
            .args(["/FI", &filter, "/NH", "/FO", "CSV"])
            .stderr(std::process::Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .is_ok_and(|out| {
                out.status.success() && String::from_utf8_lossy(&out.stdout).contains(&needle)
            })
    }
    #[cfg(not(any(unix, windows)))]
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
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status();
        for _ in 0..20 {
            if !pid_is_alive(pid) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = pid;
    }
    let _ = std::fs::remove_file(pid_file);
    true
}

struct LinkInstanceGuard {
    pid_path: PathBuf,
    lock_file: std::fs::File,
}

impl LinkInstanceGuard {
    fn acquire(pid_path: PathBuf, lock_path: PathBuf) -> Result<Self> {
        if let Some(parent) = lock_path.parent() {
            create_dir_0700(parent)?;
        }
        let mut opts = std::fs::OpenOptions::new();
        opts.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            opts.mode(0o600);
        }
        let lock_file = opts
            .open(&lock_path)
            .with_context(|| format!("open {}", lock_path.display()))?;
        lock_file.try_lock().map_err(|_| {
            anyhow::anyhow!(
                "another `escurel gateway link` or drain process holds {}",
                lock_path.display()
            )
        })?;
        if let Ok(existing) = std::fs::read_to_string(&pid_path)
            && let Ok(pid) = existing.trim().parse::<u32>()
            && pid != std::process::id()
            && pid_is_alive(pid)
        {
            bail!("another `escurel gateway link` process is already running (pid={pid})");
        }
        let _ = write_secret_0600(&pid_path, &std::process::id().to_string());
        Ok(Self {
            pid_path,
            lock_file,
        })
    }
}

impl Drop for LinkInstanceGuard {
    fn drop(&mut self) {
        // Remove link.pid while still holding the exclusive OS lock, then unlock.
        // Intentionally keep `link.lock` on disk (matching `escurel-local/src/lock.rs`):
        // unlinking a Unix flock file opens an acquire race where two concurrent link
        // starts can lock different inodes simultaneously.
        let _ = std::fs::remove_file(&self.pid_path);
        let _ = self.lock_file.unlock();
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

struct GatewayBootstrapContext {
    gateway_origin: String,
    tenant_id: String,
    node_id: String,
    enrollment_gen: u64,
    signer: Arc<LocalSigner>,
    hpke: Arc<HpkeKeypair>,
    sender_devices_path: PathBuf,
    sender_lock: Arc<Mutex<()>>,
    seen_nonces: Arc<Mutex<BTreeMap<String, i64>>>,
    drain_notify: Option<Arc<Notify>>,
}

impl GatewayBootstrapContext {
    fn handle_tool_call(
        &self,
        workspace: &str,
        authz: &TrustDecision,
        rpc_id: serde_json::Value,
        arguments: &serde_json::Value,
    ) -> std::result::Result<McpForwardResponse, (u16, String)> {
        let owner_sub = authz.effective_subject.trim();
        if owner_sub.is_empty() || is_reserved_identity(owner_sub) {
            return Err((403, "ESC-ACL-DENIED".to_owned()));
        }

        let mut sender_registered = false;
        let has_sender_fields = arguments
            .get("sender_pubkey_sec1_b64")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|s| !s.trim().is_empty());

        if has_sender_fields {
            if let Err(err_msg) = self.verify_and_register_sender(workspace, owner_sub, arguments) {
                let err_resp = serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": rpc_id,
                    "result": {
                        "isError": true,
                        "content": [{ "type": "text", "text": err_msg }],
                    },
                });
                let bytes = serde_json::to_vec(&err_resp).map_err(|e| (500, e.to_string()))?;
                let mut headers = BTreeMap::new();
                headers.insert("content-type".to_owned(), "application/json".to_owned());
                return Ok(McpForwardResponse {
                    status: 200,
                    headers,
                    body: bytes,
                });
            }
            sender_registered = true;
        }

        let mut payload = build_signed_drop_key_descriptor_json(
            &self.gateway_origin,
            &self.tenant_id,
            &self.node_id,
            self.enrollment_gen,
            &self.hpke,
            &self.signer,
        )
        .map_err(|e| (500, format!("build drop-key descriptor: {e}")))?;
        payload["sender_registered"] = serde_json::Value::Bool(sender_registered);

        let text = serde_json::to_string(&payload).map_err(|e| (500, e.to_string()))?;
        let ok_resp = serde_json::json!({
            "jsonrpc": "2.0",
            "id": rpc_id,
            "result": {
                "content": [{ "type": "text", "text": text }],
                "structuredContent": payload,
            },
        });
        let bytes = serde_json::to_vec(&ok_resp).map_err(|e| (500, e.to_string()))?;
        let mut headers = BTreeMap::new();
        headers.insert("content-type".to_owned(), "application/json".to_owned());
        Ok(McpForwardResponse {
            status: 200,
            headers,
            body: bytes,
        })
    }

    fn verify_and_register_sender(
        &self,
        workspace: &str,
        owner_sub: &str,
        arguments: &serde_json::Value,
    ) -> std::result::Result<(), String> {
        let req_str = |k: &str| -> std::result::Result<&str, String> {
            arguments
                .get(k)
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| format!("missing `{k}` for sender bootstrap"))
        };
        let device_id = req_str("sender_device_id")?;
        let pubkey_raw_b64 = req_str("sender_pubkey_sec1_b64")?;
        let pop_nonce = req_str("sender_pop_nonce")?;
        let pop_sig_b64 = req_str("sender_pop_sig")?;
        let pop_ts = arguments
            .get("sender_pop_ts")
            .and_then(serde_json::Value::as_i64)
            .ok_or_else(|| "missing `sender_pop_ts` for sender bootstrap".to_owned())?;

        if !(16..=128).contains(&pop_nonce.len())
            || !pop_nonce
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        {
            return Err("invalid `sender_pop_nonce`".to_owned());
        }
        let now_s = now_unix_s();
        if (now_s - pop_ts).abs() > SENDER_POP_MAX_SKEW_SECS {
            return Err("sender proof timestamp out of allowed window".to_owned());
        }
        let raw_sec1 = base64::engine::general_purpose::STANDARD
            .decode(pubkey_raw_b64)
            .map_err(|_| "invalid `sender_pubkey_sec1_b64` encoding".to_owned())?;
        if raw_sec1.len() != 65 || raw_sec1[0] != 0x04 {
            return Err("sender public key must be 65-byte uncompressed SEC1 P-256".to_owned());
        }
        let vk = VerifyingKey::from_sec1_bytes(&raw_sec1)
            .map_err(|_| "invalid P-256 sender verifying key".to_owned())?;
        let expected_device_id = derive_sender_device_id_from_sec1(&raw_sec1);
        if device_id != expected_device_id {
            return Err("`sender_device_id` does not match `sender_pubkey_sec1_b64`".to_owned());
        }
        let canonical_std_b64 = base64::engine::general_purpose::STANDARD.encode(&raw_sec1);
        let sig_bytes = b64url_decode(pop_sig_b64)
            .map_err(|_| "invalid `sender_pop_sig` base64url encoding".to_owned())?;
        if sig_bytes.len() != 64 {
            return Err("`sender_pop_sig` must be 64-byte ES256 signature".to_owned());
        }
        let pop_msg = canonical_sender_bootstrap_pop_message(
            &self.gateway_origin,
            workspace,
            device_id,
            &canonical_std_b64,
            pop_ts,
            pop_nonce,
        );
        if !es256_verify(&vk, pop_msg.as_bytes(), &sig_bytes) {
            return Err("sender proof-of-possession signature verification failed".to_owned());
        }

        // Single-use nonce check (pruned by age & fail-closed on saturation so unexpired
        // nonces within the ±300s PoP window can never be flushed to allow replay).
        {
            let mut nonces = self
                .seen_nonces
                .lock()
                .map_err(|_| "nonce cache poisoned".to_owned())?;
            nonces.retain(|_, ts| (now_s - *ts).abs() <= SENDER_POP_MAX_SKEW_SECS * 2);
            let key = format!("{device_id}:{pop_nonce}");
            if nonces.contains_key(&key) {
                return Err("replayed sender bootstrap nonce".to_owned());
            }
            if nonces.len() >= MAX_SEEN_BOOTSTRAP_NONCES {
                return Err("too many bootstrap requests; retry shortly".to_owned());
            }
            nonces.insert(key, now_s);
        }

        // Atomically register sender device (never overwrite an existing different key or owner!).
        let _guard = self
            .sender_lock
            .lock()
            .map_err(|_| "sender lock poisoned".to_owned())?;
        let mut entries = read_json_opt::<Vec<SenderDeviceEntry>>(&self.sender_devices_path)
            .map_err(|e| format!("failed to read sender devices store: {e}"))?
            .unwrap_or_default();
        if let Some(existing) = entries.iter_mut().find(|e| e.device_id == device_id) {
            if existing.public_key_sec1_b64 == canonical_std_b64 && existing.owner_sub == owner_sub
            {
                existing.last_seen_unix = now_s;
                write_json_0600(&self.sender_devices_path, &entries)
                    .map_err(|e| format!("failed to persist sender device activity: {e}"))?;
                return Ok(());
            }
            return Err(
                "sender device is already registered with a different key or account".to_owned(),
            );
        }
        // Enforce per-subject cap first via LRU eviction (oldest `last_seen_unix`, registration-order tie-break)
        // so one churning user cannot exhaust the node's global sender slots or evict other members.
        while entries.iter().filter(|e| e.owner_sub == owner_sub).count()
            >= MAX_REGISTERED_SENDERS_PER_SUBJECT
        {
            if let Some((evict_idx, _)) = entries
                .iter()
                .enumerate()
                .filter(|(_, e)| e.owner_sub == owner_sub)
                .min_by_key(|(idx, e)| (e.last_seen_unix, *idx))
            {
                entries.remove(evict_idx);
            } else {
                break;
            }
        }
        // Enforce global cap via LRU eviction (preferring subjects holding >1 device before evicting
        // a single-device member, so legitimate re-registrations are never permanently DoSed).
        while entries.len() >= MAX_REGISTERED_SENDERS {
            let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
            for e in &entries {
                *counts.entry(e.owner_sub.as_str()).or_insert(0) += 1;
            }
            let evict_idx = entries
                .iter()
                .enumerate()
                .filter(|(_, e)| counts.get(e.owner_sub.as_str()).copied().unwrap_or(0) > 1)
                .min_by_key(|(idx, e)| (e.last_seen_unix, *idx))
                .or_else(|| {
                    entries
                        .iter()
                        .enumerate()
                        .min_by_key(|(idx, e)| (e.last_seen_unix, *idx))
                })
                .map(|(idx, _)| idx);
            if let Some(idx) = evict_idx {
                entries.remove(idx);
            } else {
                break;
            }
        }
        entries.push(SenderDeviceEntry {
            device_id: device_id.to_owned(),
            public_key_sec1_b64: canonical_std_b64,
            owner_sub: owner_sub.to_owned(),
            last_seen_unix: now_s,
        });
        write_json_0600(&self.sender_devices_path, &entries)
            .map_err(|e| format!("failed to persist sender device: {e}"))?;
        if let Some(ref notify) = self.drain_notify {
            notify.notify_one();
        }
        Ok(())
    }
}

struct LocalMcpBackend {
    client: reqwest::Client,
    cli_server: Option<String>,
    cli_workspace: Option<String>,
    cli_config: Option<PathBuf>,
    fallback_url: String,
    fallback_token: Option<String>,
    tenant_id: String,
    bootstrap: Option<Arc<GatewayBootstrapContext>>,
}

#[async_trait]
impl McpBackend for LocalMcpBackend {
    async fn forward(
        &self,
        req: McpForwardRequest,
        authz: &TrustDecision,
    ) -> std::result::Result<McpForwardResponse, (u16, String)> {
        if req.method == "POST"
            && let Some(ref bootstrap) = self.bootstrap
            && let Ok(val) = serde_json::from_slice::<serde_json::Value>(&req.body)
            && val.get("method").and_then(serde_json::Value::as_str) == Some("tools/call")
            && val
                .pointer("/params/name")
                .and_then(serde_json::Value::as_str)
                == Some(GATEWAY_BOOTSTRAP_TOOL)
        {
            let rpc_id = val.get("id").cloned().unwrap_or(serde_json::Value::Null);
            let args = val
                .pointer("/params/arguments")
                .cloned()
                .unwrap_or_else(|| serde_json::json!({}));
            return bootstrap.handle_tool_call(&req.workspace, authz, rpc_id, &args);
        }
        // Re-resolve live `server.lock` dynamically so daemon restarts on fallback ports work seamlessly!
        let (local_url, local_token) = match local::resolve_local_info(
            self.cli_server.as_deref(),
            None,
            self.cli_workspace.as_deref(),
            self.cli_config.as_deref(),
        ) {
            Ok(info) => (info.base_url.trim_end_matches('/').to_owned(), info.token),
            Err(_) => (self.fallback_url.clone(), self.fallback_token.clone()),
        };
        let query_profile =
            extract_validated_query_profile(&req.path).map_err(|code| (400, code.to_owned()))?;
        let headers =
            build_local_mcp_headers(local_token.as_deref(), authz, &self.tenant_id, &req.headers)
                .map_err(|e| {
                let msg = e.to_string();
                if msg.contains("ESC-INVALID-PROFILE") {
                    (400, "ESC-INVALID-PROFILE".to_owned())
                } else {
                    (500, msg)
                }
            })?;
        let url = match query_profile {
            Some(prof) => format!("{local_url}/w/{}/mcp?profile={prof}", req.workspace),
            None => format!("{local_url}/w/{}/mcp", req.workspace),
        };

        let builder = match req.method.as_str() {
            "POST" => self.client.post(&url).headers(headers).body(req.body),
            "DELETE" => self.client.delete(&url).headers(headers),
            _ => return Err((405, "EPL-AUTH-METHOD-DENIED".to_owned())),
        };
        let resp = match builder.send().await {
            Ok(r) => r,
            Err(e) => {
                return Ok(node_offline_mcp_response(&format!(
                    "local escurel-server unreachable: {e}"
                )));
            }
        };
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
        let body = read_bounded_bytes(resp, MAX_LOCAL_RESPONSE_BYTES)
            .await
            .map_err(|e| (502, e.to_string()))?;
        Ok(McpForwardResponse {
            status,
            headers: resp_headers,
            body,
        })
    }
}

/// Keeps the SSE hint channel open for the lifetime of the relay (no premature EOF churn).
struct OpenEventHintSource {
    keepalive: Arc<Notify>,
}

#[async_trait]
impl EventHintSource for OpenEventHintSource {
    async fn subscribe(
        &self,
        _workspace: &str,
        _authz: &TrustDecision,
    ) -> std::result::Result<mpsc::Receiver<SseHint>, (u16, String)> {
        let (tx, rx) = mpsc::channel(16);
        let notify = self.keepalive.clone();
        tokio::spawn(async move {
            tokio::select! {
                _ = tx.closed() => {}
                _ = notify.notified() => {}
            }
        });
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

#[derive(Clone)]
struct LocalEndpointResolver {
    cli_server: Option<String>,
    cli_workspace: Option<String>,
    cli_config: Option<PathBuf>,
}

impl LocalEndpointResolver {
    fn resolve(&self) -> escurel_link_adapter::Result<(String, Option<String>)> {
        local::resolve_local_info(
            self.cli_server.as_deref(),
            None,
            self.cli_workspace.as_deref(),
            self.cli_config.as_deref(),
        )
        .map(|info| (info.base_url.trim_end_matches('/').to_owned(), info.token))
        .map_err(|e| {
            AdapterError::UpstreamError(format!("NODE_OFFLINE: resolve live local server: {e}"))
        })
    }
}

/// Wraps `FileIngestStore` so every committed chunked ingest is pushed into local
/// `escurel-server` `/w/{ws}/ingest/upload` **before** persisting/returning the signed receipt,
/// attributed to the verified caller's `effective_subject`.
struct ForwardingIngestStore {
    inner: Arc<FileIngestStore>,
    staging_root: PathBuf,
    client: reqwest::Client,
    endpoint_resolver: Option<LocalEndpointResolver>,
    local_server_url: String,
    local_token: Option<String>,
    tenant_id: String,
    upload_subjects: Mutex<BTreeMap<String, String>>,
    event_subjects: Mutex<BTreeMap<(String, String), String>>,
}

impl IngestStore for ForwardingIngestStore {
    fn record_upload_subject(&self, upload_id: &str, subject: &str) {
        let trimmed = subject.trim();
        if !trimmed.is_empty()
            && let Ok(mut g) = self.upload_subjects.lock()
        {
            g.entry(upload_id.to_owned())
                .or_insert_with(|| trimmed.to_owned());
        }
    }
    fn verify_upload_subject(
        &self,
        upload_id: &str,
        subject: &str,
    ) -> escurel_link_adapter::Result<()> {
        let trimmed = subject.trim();
        let g = self
            .upload_subjects
            .lock()
            .map_err(|_| AdapterError::StorageError("upload subject map poisoned".to_owned()))?;
        let Some(recorded) = g.get(upload_id) else {
            return Err(AdapterError::Forbidden(
                "missing verified caller subject for ingest commit".to_owned(),
            ));
        };
        if recorded != trimmed {
            return Err(AdapterError::Forbidden(
                "ingest commit caller does not match upload initiator".to_owned(),
            ));
        }
        Ok(())
    }
    fn verify_event_subject(
        &self,
        workspace: &str,
        event_id: &str,
        subject: &str,
    ) -> escurel_link_adapter::Result<()> {
        let trimmed = subject.trim();
        // Durable disk check first so restarts never lose uploader attribution on committed events.
        if let Some(meta) = self.inner.load_committed_meta(workspace, event_id)? {
            return match meta.uploader_subject.as_deref() {
                Some(uploader) if uploader == trimmed => Ok(()),
                _ => Err(AdapterError::Forbidden(
                    "ingest replay caller does not match original uploader".to_owned(),
                )),
            };
        }
        let g = self
            .event_subjects
            .lock()
            .map_err(|_| AdapterError::StorageError("event subject map poisoned".to_owned()))?;
        if let Some(recorded) = g.get(&(workspace.to_owned(), event_id.to_owned()))
            && recorded != trimmed
        {
            return Err(AdapterError::Forbidden(
                "ingest replay caller does not match original uploader".to_owned(),
            ));
        }
        Ok(())
    }
    fn get_committed(
        &self,
        workspace: &str,
        event_id: &str,
    ) -> escurel_link_adapter::Result<Option<OwnerReceipt>> {
        self.inner.get_committed(workspace, event_id)
    }

    fn stage_part(
        &self,
        upload_id: &str,
        part_index: u32,
        sha256: &str,
        bytes: &[u8],
    ) -> escurel_link_adapter::Result<()> {
        self.inner.stage_part(upload_id, part_index, sha256, bytes)
    }

    fn verify_staged_stream(
        &self,
        upload_id: &str,
        total_parts: u32,
    ) -> escurel_link_adapter::Result<(u64, String)> {
        self.inner.verify_staged_stream(upload_id, total_parts)
    }

    fn discard_staged(&self, upload_id: &str) -> escurel_link_adapter::Result<()> {
        self.inner.discard_staged(upload_id)
    }

    fn commit_staged_atomic(
        &self,
        workspace: &str,
        event_id: &str,
        upload_id: &str,
        filename: &str,
        mime: &str,
        label_skill: Option<&str>,
        total_parts: u32,
        content_sha256: &str,
        receipt: &OwnerReceipt,
    ) -> escurel_link_adapter::Result<OwnerReceipt> {
        // Idempotent replay: already ingested and committed locally.
        if let Some(existing) = self.inner.get_committed(workspace, event_id)? {
            return Ok(existing);
        }
        let upload_dir = self.staging_root.join(upload_id);
        let mut content = Vec::new();
        for idx in 0..total_parts {
            let p = upload_dir.join(format!("part-{idx:08}.bin"));
            let chunk = std::fs::read(&p).map_err(|e| {
                AdapterError::StorageError(format!("read staged part {idx} for ingest: {e}"))
            })?;
            if content.len().saturating_add(chunk.len()) > MAX_LOCAL_INGEST_RAW_BYTES {
                return Err(AdapterError::PayloadTooLarge(format!(
                    "relayed upload exceeds local JSON ingest limit ({MAX_LOCAL_INGEST_RAW_BYTES} bytes)"
                )));
            }
            content.extend_from_slice(&chunk);
        }
        let client = self.client.clone();
        let (url, tok) = match &self.endpoint_resolver {
            Some(resolver) => resolver.resolve()?,
            None => (self.local_server_url.clone(), self.local_token.clone()),
        };
        let tid = self.tenant_id.clone();
        let ws = workspace.to_owned();
        let sub = self
            .upload_subjects
            .lock()
            .map_err(|_| AdapterError::StorageError("upload subject map poisoned".to_owned()))?
            .get(upload_id)
            .filter(|s| !s.is_empty())
            .cloned()
            .ok_or_else(|| {
                AdapterError::Forbidden(
                    "missing verified caller subject for ingest commit".to_owned(),
                )
            })?;
        let ev = event_id.to_owned();
        let fname = filename.to_owned();
        let ctype = mime.to_owned();
        let skill = label_skill.map(str::to_owned);
        let sub_for_req = sub.clone();
        tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current().block_on(async move {
                ingest_to_local_server(
                    &client,
                    &url,
                    tok.as_deref(),
                    &tid,
                    &ws,
                    &sub_for_req,
                    &ev,
                    &fname,
                    &ctype,
                    skill.as_deref(),
                    &content,
                )
                .await
            })
        })?;

        let committed = self.inner.commit_staged_atomic_with_uploader(
            workspace,
            event_id,
            upload_id,
            filename,
            mime,
            label_skill,
            total_parts,
            content_sha256,
            receipt,
            Some(&sub),
        )?;
        // Retain recorded upload & event subjects so idempotent commit replays still enforce caller match.
        if let Ok(mut eg) = self.event_subjects.lock() {
            eg.entry((workspace.to_owned(), event_id.to_owned()))
                .or_insert(sub);
        }
        Ok(committed)
    }

    fn next_revision(&self, workspace: &str) -> escurel_link_adapter::Result<u64> {
        self.inner.next_revision(workspace)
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
        let mut g = self
            .inner
            .lock()
            .map_err(|_| AdapterError::StorageError("revocation lock poisoned".to_owned()))?;
        if delta.revocation_seq < g.seq {
            return Err(AdapterError::RevocationSyncFailed(format!(
                "revocation_seq rollback rejected ({} < {})",
                delta.revocation_seq, g.seq
            )));
        }
        g.seq = delta.revocation_seq;
        for d in &delta.revoked_device_ids {
            g.devices.insert(d.clone());
        }
        for s in &delta.revoked_subs {
            g.subs.insert(s.clone());
        }
        write_json_0600(&self.path, &*g)
            .map_err(|e| AdapterError::StorageError(format!("persist revocations failed: {e}")))?;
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
    endpoint_resolver: Option<LocalEndpointResolver>,
    local_server_url: String,
    local_token: Option<String>,
    tenant_id: String,
}

impl FileDropCommitSink {
    fn open(
        path: PathBuf,
        client: reqwest::Client,
        endpoint_resolver: Option<LocalEndpointResolver>,
        local_server_url: String,
        local_token: Option<String>,
        tenant_id: String,
    ) -> Result<Self> {
        let state = read_json_opt::<DropLedgerState>(&path)?.unwrap_or_default();
        Ok(Self {
            path,
            inner: Mutex::new(state),
            client,
            endpoint_resolver,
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
        write_json_0600(&self.path, st)
            .map_err(|e| AdapterError::StorageError(format!("persist drop ledger failed: {e}")))
    }
}

impl DropCommitSink for FileDropCommitSink {
    fn get_pending_ack(
        &self,
        drop_id: &str,
        ciphertext_sha256: &str,
    ) -> escurel_link_adapter::Result<Option<(String, OwnerReceipt)>> {
        let g = self
            .inner
            .lock()
            .map_err(|_| AdapterError::StorageError("drop ledger poisoned".to_owned()))?;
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
        let mut g = self
            .inner
            .lock()
            .map_err(|_| AdapterError::StorageError("drop ledger poisoned".to_owned()))?;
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
        let mut g = self
            .inner
            .lock()
            .map_err(|_| AdapterError::StorageError("drop ledger poisoned".to_owned()))?;
        g.pending_acks
            .remove(&Self::pending_key(drop_id, ciphertext_sha256));
        self.persist_locked(&g)
    }

    fn get_committed(
        &self,
        workspace: &str,
        event_id: &str,
    ) -> escurel_link_adapter::Result<Option<(String, OwnerReceipt)>> {
        let g = self
            .inner
            .lock()
            .map_err(|_| AdapterError::StorageError("drop ledger poisoned".to_owned()))?;
        Ok(g.committed
            .get(&Self::commit_key(workspace, event_id))
            .cloned())
    }

    fn next_revision(&self, workspace: &str) -> escurel_link_adapter::Result<u64> {
        let mut g = self
            .inner
            .lock()
            .map_err(|_| AdapterError::StorageError("drop ledger poisoned".to_owned()))?;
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
            let g = self
                .inner
                .lock()
                .map_err(|_| AdapterError::StorageError("drop ledger poisoned".to_owned()))?;
            if let Some((existing_sha, existing_receipt)) = g.committed.get(&ck) {
                if existing_sha == &inner.content_sha256 {
                    return Ok(DropCommitOutcome::AlreadyCommitted(
                        existing_receipt.clone(),
                    ));
                }
                return Ok(DropCommitOutcome::Conflict);
            }
        }

        let client = self.client.clone();
        let (url, tok) = match &self.endpoint_resolver {
            Some(resolver) => resolver.resolve()?,
            None => (self.local_server_url.clone(), self.local_token.clone()),
        };
        let tid = self.tenant_id.clone();
        let ws = inner.workspace.clone();
        let sub = inner.sender_sub.clone();
        let ev = inner.event_id.clone();
        let fname = inner.filename.clone();
        let ctype = inner.mime.clone();
        let skill = inner.label_skill.clone();
        let bytes = content.to_vec();

        tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current().block_on(async move {
                ingest_to_local_server(
                    &client,
                    &url,
                    tok.as_deref(),
                    &tid,
                    &ws,
                    &sub,
                    &ev,
                    &fname,
                    &ctype,
                    skill.as_deref(),
                    &bytes,
                )
                .await
            })
        })?;

        let mut g = self
            .inner
            .lock()
            .map_err(|_| AdapterError::StorageError("drop ledger poisoned".to_owned()))?;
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
    fn lookup_device(
        &self,
        _tenant: &str,
        device_id: &str,
    ) -> escurel_link_adapter::Result<Option<SenderDeviceRecord>> {
        Ok(self.devices.get(device_id).cloned())
    }
}

struct GatewayDropClient {
    client: Arc<HyperlessHttpClient>,
    gateway_origin: String,
    tenant_id: String,
    node_id: String,
    enrollment_gen: u64,
    privkey_pem: String,
    ca_bundle_path: Option<PathBuf>,
}

impl GatewayDropClient {
    fn sign_headers(
        &self,
        method: &str,
        path: &str,
        query: &str,
        body: &[u8],
    ) -> escurel_link_adapter::Result<BTreeMap<String, String>> {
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
        let sk = datazoo_link_core::ec_private_from_pem(&self.privkey_pem)
            .map_err(|e| AdapterError::CryptoError(format!("load node key: {e}")))?;
        let sig = es256_sign(&sk, msg.as_bytes());
        let mut h = BTreeMap::new();
        h.insert("x-escurel-tenant".to_owned(), self.tenant_id.clone());
        h.insert("x-escurel-node".to_owned(), self.node_id.clone());
        h.insert("x-escurel-gen".to_owned(), self.enrollment_gen.to_string());
        h.insert("x-escurel-ts".to_owned(), ts.to_string());
        h.insert("x-escurel-nonce".to_owned(), nonce);
        h.insert("x-escurel-sig".to_owned(), b64url_encode(&sig));
        Ok(h)
    }

    async fn get_bytes(&self, path: &str, query: &str) -> escurel_link_adapter::Result<Vec<u8>> {
        let headers = self.sign_headers("GET", path, query, b"")?;
        let url = if query.is_empty() {
            format!("{}{path}", self.gateway_origin)
        } else {
            format!("{}{path}?{query}", self.gateway_origin)
        };
        let req = HttpRequest {
            method: "GET".to_owned(),
            url,
            headers,
            body: Vec::new(),
            timeout_ms: 60_000,
            ca_bundle_path: self.ca_bundle_path.clone(),
        };
        let resp = self
            .client
            .send(&req)
            .await
            .map_err(|e| AdapterError::StorageError(e.to_string()))?;
        if !(200..300).contains(&resp.status) {
            let limit = resp.body.len().min(4096);
            return Err(AdapterError::StorageError(format!(
                "GET {path} returned {}: {}",
                resp.status,
                String::from_utf8_lossy(&resp.body[..limit])
            )));
        }
        Ok(resp.body)
    }

    async fn post_json(
        &self,
        path: &str,
        body: &serde_json::Value,
    ) -> escurel_link_adapter::Result<()> {
        let raw =
            serde_json::to_vec(body).map_err(|e| AdapterError::StorageError(e.to_string()))?;
        let mut headers = self.sign_headers("POST", path, "", &raw)?;
        headers.insert("content-type".to_owned(), "application/json".to_owned());
        let url = format!("{}{path}", self.gateway_origin);
        let req = HttpRequest {
            method: "POST".to_owned(),
            url,
            headers,
            body: raw,
            timeout_ms: 60_000,
            ca_bundle_path: self.ca_bundle_path.clone(),
        };
        let resp = self
            .client
            .send(&req)
            .await
            .map_err(|e| AdapterError::StorageError(e.to_string()))?;
        if !(200..300).contains(&resp.status) {
            let limit = resp.body.len().min(4096);
            return Err(AdapterError::StorageError(format!(
                "POST {path} returned {}: {}",
                resp.status,
                String::from_utf8_lossy(&resp.body[..limit])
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
            .map_err(|e| AdapterError::StorageError(e.to_string()))?;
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
        let query = format!("limit={DROP_LIST_PAGE_LIMIT}");
        let bytes = self.get_bytes("/node/drop/list", &query).await?;
        let val: serde_json::Value = serde_json::from_slice(&bytes)
            .map_err(|e| AdapterError::StorageError(e.to_string()))?;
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
            let envelope = serde_json::from_value(env_val.clone())
                .map_err(|e| AdapterError::InvalidRequest(format!("bad envelope: {e}")))?;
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

/// Reloads `sender_devices.json` dynamically on every lookup so `escurel gateway add-sender`
/// takes effect without restarting `escurel gateway link`.
struct ReloadingSenderDirectory {
    path: PathBuf,
}

impl SenderKeyDirectory for ReloadingSenderDirectory {
    fn lookup_device(
        &self,
        _tenant: &str,
        device_id: &str,
    ) -> escurel_link_adapter::Result<Option<SenderDeviceRecord>> {
        let dir = load_sender_keys_from_path(&self.path)
            .map_err(|e| AdapterError::StorageError(format!("reload sender keys: {e}")))?;
        Ok(dir.devices.get(device_id).cloned())
    }
}

fn sender_devices_ready(path: &Path) -> Result<bool> {
    if !path.exists() {
        return Ok(false);
    }
    let dir = load_sender_keys_from_path(path)?;
    Ok(!dir.devices.is_empty())
}

fn load_sender_keys_from_path(dir_path: &Path) -> Result<ConfiguredSenderDirectory> {
    let entries = read_json_opt::<Vec<SenderDeviceEntry>>(dir_path)?.unwrap_or_default();
    let mut devices = BTreeMap::new();
    for entry in entries {
        if entry.device_id.trim().is_empty() || entry.owner_sub.trim().is_empty() {
            bail!(
                "invalid sender device entry in {} (empty device_id or owner_sub)",
                dir_path.display()
            );
        }
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(entry.public_key_sec1_b64.trim())
            .with_context(|| format!("decode sender {} pubkey base64", entry.device_id))?;
        let vk = VerifyingKey::from_sec1_bytes(&bytes)
            .with_context(|| format!("parse sender {} P-256 verifying key", entry.device_id))?;
        devices.insert(
            entry.device_id,
            SenderDeviceRecord {
                verifying_key: vk,
                owner_sub: entry.owner_sub,
            },
        );
    }
    Ok(ConfiguredSenderDirectory { devices })
}

/// Fail loudly on corrupt/unreadable `sender_devices.json` instead of silently dropping senders!
fn load_sender_keys(paths: &GatewayPaths) -> Result<ConfiguredSenderDirectory> {
    load_sender_keys_from_path(&paths.sender_devices())
}

/// Serialized, paginated offline-drop drain loop so concurrent Ready/Wake triggers never race
/// and mailboxes with >50 queued drops finish draining cleanly.
/// Refuses to drain (never sends terminal `KeyMismatch` NACKs!) when `sender_devices.json` is
/// missing or empty.
async fn run_drain_serialized(
    drain_lock: &tokio::sync::Mutex<()>,
    drainer: &OfflineDropDrainer,
    cfg_path: &Path,
    sender_devices_path: &Path,
) -> Result<(u64, usize, usize, usize)> {
    let _guard = drain_lock.lock().await;
    if !sender_devices_ready(sender_devices_path)? {
        let _ = writeln!(
            io::stderr(),
            "{}",
            serde_json::json!({
                "event": "offline_drop_drain_skipped",
                "reason": "no authorized sender devices registered; run `escurel gateway add-sender` to enable draining without NACKing valid drops",
            })
        );
        return Ok((0, 0, 0, 0));
    }
    let mut last_seq = 0u64;
    let mut total = 0usize;
    let mut acked = 0usize;
    let mut nacked = 0usize;
    for _page in 0..DROP_LIST_MAX_PAGES {
        let summary = drainer
            .drain_once(now_unix_s())
            .await
            .map_err(|e| anyhow::anyhow!("offline drop drain failed: {e}"))?;
        last_seq = summary.revocation_seq;
        let count = summary.outcomes.len();
        let page_acked = summary
            .outcomes
            .iter()
            .filter(|o| matches!(o, DrainOutcome::Acked { .. }))
            .count();
        let page_nacked = summary
            .outcomes
            .iter()
            .filter(|o| matches!(o, DrainOutcome::Nacked { .. }))
            .count();
        total += count;
        acked += page_acked;
        nacked += page_nacked;
        // Stop once page isn't full or no item was removed (avoid infinite retry loop).
        if count < DROP_LIST_PAGE_LIMIT || (page_acked == 0 && page_nacked == 0) {
            break;
        }
    }
    if let Ok(Some(mut gw_cfg)) = read_json_opt::<GatewayConfigFile>(cfg_path) {
        gw_cfg.last_drain_unix = Some(now_unix_s());
        let _ = write_json_0600(cfg_path, &gw_cfg);
    }
    let log = serde_json::json!({
        "event": "offline_drop_drain",
        "revocation_seq": last_seq,
        "total": total,
        "acked": acked,
        "nacked": nacked,
    });
    let _ = writeln!(io::stderr(), "{log}");
    Ok((last_seq, total, acked, nacked))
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
                cli_config,
                cfg.as_ref(),
                &paths,
            )
            .await
        }
        GatewayCmd::ExportDropKey => cmd_export_drop_key(&paths, json_output),
        GatewayCmd::SetWorkspaces(args) => cmd_set_workspaces(args, &paths, json_output),
        GatewayCmd::AddSender(args) => cmd_add_sender(&paths, args, json_output),
        GatewayCmd::Status => cmd_status(&paths, json_output),
        GatewayCmd::Unpair => cmd_unpair(&paths, json_output),
    }
}

fn cmd_export_drop_key(paths: &GatewayPaths, json_output: bool) -> Result<()> {
    let enr_store = FileEnrollmentStore::new(paths.enrollment(), true);
    let Some(enrollment) = enr_store
        .load()
        .map_err(|e| anyhow::anyhow!("load enrollment: {e}"))?
    else {
        bail!("not paired with any escurel-gateway; run `escurel gateway pair <uri>` first");
    };
    let hpke =
        load_or_create_hpke_keypair(paths, &enrollment.outpost_id, enrollment.enrollment_gen)?;
    let signer = LocalSigner::from_pem(&enrollment.outpost_privkey_pem)
        .map_err(|e| anyhow::anyhow!("load node signing key: {e}"))?;
    let out = build_signed_drop_key_descriptor_json(
        &enrollment.gateway_origin,
        &enrollment.tenant_id,
        &enrollment.outpost_id,
        enrollment.enrollment_gen,
        &hpke,
        &signer,
    )?;
    if json_output {
        println!("{}", serde_json::to_string_pretty(&out)?);
    } else {
        println!("{}", serde_json::to_string(&out)?);
    }
    Ok(())
}

fn cmd_add_sender(paths: &GatewayPaths, args: AddSenderArgs, json_output: bool) -> Result<()> {
    let dev_id = args.device_id.trim();
    let owner_sub = args.owner_sub.trim();
    if dev_id.is_empty() || owner_sub.is_empty() {
        bail!("--device-id and --owner-sub must be non-empty");
    }
    if is_reserved_identity(owner_sub) {
        bail!("--owner-sub must not be a reserved identity ({owner_sub})");
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(args.pubkey_sec1_b64.trim())
        .context("decode --pubkey-sec1-b64 as standard base64")?;
    VerifyingKey::from_sec1_bytes(&bytes).context("invalid SEC1 P-256 verifying key")?;

    let mut entries =
        read_json_opt::<Vec<SenderDeviceEntry>>(&paths.sender_devices())?.unwrap_or_default();
    entries.retain(|e| e.device_id != dev_id);
    entries.push(SenderDeviceEntry {
        device_id: dev_id.to_owned(),
        public_key_sec1_b64: args.pubkey_sec1_b64.trim().to_owned(),
        owner_sub: owner_sub.to_owned(),
        last_seen_unix: now_unix_s(),
    });
    write_json_0600(&paths.sender_devices(), &entries)?;

    let out = serde_json::json!({
        "registered": true,
        "device_id": dev_id,
        "owner_sub": owner_sub,
        "total_senders": entries.len(),
    });
    if json_output {
        println!("{}", serde_json::to_string_pretty(&out)?);
    } else {
        println!("Registered sender device {dev_id} for {owner_sub}.");
    }
    Ok(())
}

const MAX_STDIN_PAIR_URI_BYTES: usize = 8192;

fn read_pairing_uri_from_reader<R: io::BufRead>(mut reader: R) -> Result<String> {
    use std::io::Read as _;
    let mut line = String::new();
    let mut bounded = (&mut reader).take((MAX_STDIN_PAIR_URI_BYTES + 1) as u64);
    bounded
        .read_line(&mut line)
        .context("read pairing URI from stdin")?;
    if line.len() > MAX_STDIN_PAIR_URI_BYTES {
        bail!("pairing URI from stdin exceeds maximum allowed length");
    }
    if line.ends_with('\n') {
        line.pop();
        if line.ends_with('\r') {
            line.pop();
        }
    }
    if line.trim().is_empty() {
        bail!(
            "no pairing URI received on stdin; pipe a pairing link into `escurel gateway pair --stdin`"
        );
    }
    Ok(line)
}

fn read_pairing_uri_from_args(args: &PairArgs) -> Result<String> {
    if args.stdin {
        read_pairing_uri_from_reader(io::stdin().lock())
    } else if let Some(ref uri) = args.uri {
        eprintln!(
            "warning: passing the pairing URI as a positional argument is deprecated because it exposes the one-time code in process listings; use `escurel gateway pair --stdin` instead."
        );
        Ok(uri.clone())
    } else {
        bail!("provide a pairing URI via `--stdin` (recommended)");
    }
}

fn format_pairing_claim_error(err: &dyn std::fmt::Display) -> anyhow::Error {
    let msg = err.to_string();
    if msg.contains("HTTP 409") {
        anyhow::anyhow!("Already used — if you didn't do this, check and revoke devices. ({msg})")
    } else if msg.contains("HTTP 410") {
        anyhow::anyhow!("Expired — generate a new pairing link and try again. ({msg})")
    } else if msg.contains("HTTP 403") {
        anyhow::anyhow!(
            "Pairing link revoked or burned — generate a new pairing link and check devices. ({msg})"
        )
    } else {
        anyhow::anyhow!("pairing claim failed: {msg}")
    }
}

enum SasConfirmSource {
    NoneNeeded,
    Stdin,
    Tty(io::BufReader<std::fs::File>),
}

fn open_controlling_tty() -> io::Result<std::fs::File> {
    #[cfg(unix)]
    {
        std::fs::OpenOptions::new().read(true).open("/dev/tty")
    }
    #[cfg(windows)]
    {
        std::fs::OpenOptions::new().read(true).open("CONIN$")
    }
    #[cfg(not(any(unix, windows)))]
    {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "interactive controlling terminal not supported on this platform",
        ))
    }
}

/// Verify BEFORE calling `client.claim(&req)` that interactive SAS confirmation can actually
/// be collected so a single-use pairing code is NEVER burned when stdin is piped/non-interactive
/// without a controlling TTY.
fn prepare_sas_confirmation_source<F>(
    needs_interactive: bool,
    stdin_used_for_uri: bool,
    stdin_is_tty: bool,
    open_tty: F,
) -> Result<SasConfirmSource>
where
    F: FnOnce() -> io::Result<std::fs::File>,
{
    if !needs_interactive {
        return Ok(SasConfirmSource::NoneNeeded);
    }
    if !stdin_used_for_uri && stdin_is_tty {
        return Ok(SasConfirmSource::Stdin);
    }
    match open_tty() {
        Ok(file) if file.is_terminal() => Ok(SasConfirmSource::Tty(io::BufReader::new(file))),
        _ => bail!(
            "cannot prompt for interactive SAS confirmation without a TTY (stdin is piped or non-interactive and no controlling terminal is available); pass `--yes` after verifying the 6-digit SAS code in the Console, or run from an interactive terminal — pairing code was not consumed"
        ),
    }
}

async fn cmd_pair(
    args: PairArgs,
    cli_workspace: Option<&str>,
    cfg: Option<&local::LocalConfig>,
    paths: &GatewayPaths,
    json_output: bool,
) -> Result<()> {
    let raw_uri = read_pairing_uri_from_args(&args)?;
    let parsed_input = parse_node_pairing_input(&raw_uri, args.allow_insecure_loopback)
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let normalized = parsed_input
        .to_pairing_client_string()
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let workspaces = resolve_workspaces(&args.allow_workspaces, cli_workspace, cfg)?;
    // Fail BEFORE calling `client.claim(&req)` if interactive SAS confirmation is needed
    // and neither stdin nor a controlling TTY (/dev/tty / CONIN$) can be read.
    let mut confirm_source = prepare_sas_confirmation_source(
        !args.yes && args.confirm_flag.is_none(),
        args.stdin,
        io::stdin().is_terminal(),
        open_controlling_tty,
    )?;
    create_dir_0700(&paths.root)?;
    // Fail closed unconditionally (even when `--confirm-flag` is passed by Desktop UI)
    // if an existing/corrupt enrollment or orphaned/corrupt HPKE key exists BEFORE consuming
    // a one-time pairing token.
    if paths.enrollment().exists() {
        match FileEnrollmentStore::new(paths.enrollment(), args.allow_insecure_loopback).load() {
            Ok(Some(existing_enr)) => bail!(
                "already enrolled as node `{}` at {}; run `escurel gateway unpair` before re-pairing",
                existing_enr.outpost_id,
                existing_enr.gateway_origin
            ),
            Ok(None) => bail!(
                "enrollment file {} exists; run `escurel gateway unpair` before re-pairing",
                paths.enrollment().display()
            ),
            Err(e) => bail!(
                "refusing to consume pairing token with unreadable/corrupt enrollment {}: {e} (run `escurel gateway unpair` first)",
                paths.enrollment().display()
            ),
        }
    }
    if paths.hpke_key().exists() {
        match HpkeKeypair::load_0600(&paths.hpke_key()) {
            Ok(kp) => bail!(
                "orphaned HPKE key {} exists for node `{}` (gen={}); run `escurel gateway unpair` before pairing",
                paths.hpke_key().display(),
                kp.node_id(),
                kp.enrollment_gen()
            ),
            Err(e) => bail!(
                "refusing to consume pairing token with corrupt existing HPKE key {}: {e} (run `escurel gateway unpair` first)",
                paths.hpke_key().display()
            ),
        }
    }

    let persistable_proxy = sanitize_persistable_proxy(args.proxy.clone())?;
    let proxy_cfg =
        resolve_gateway_proxy_config(args.proxy.as_deref(), None, args.ca_bundle.as_deref(), cfg)?;
    let http = Arc::new(HyperlessHttpClient::new(
        &proxy_cfg,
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
        .map_err(|e| format_pairing_claim_error(&e))?;

    if let Some(ref expected_id) = parsed_input.expected_pairing_id
        && pending.pairing_id != *expected_id
    {
        client.reject_local();
        bail!(
            "gateway returned a mismatched pairing ID; pairing was stopped to protect your connection"
        );
    }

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

    let sas_ready_json = serde_json::json!({
        "event": "sas_ready",
        "pairing_id": pending.pairing_id,
        "gateway_origin": pending.gateway_origin,
        "display_host": parsed_input.display_host,
        "tenant_id": pending.tenant_id,
        "org_name": pending.org_name,
        "admin_display": pending.admin_display,
        "sas": pending.sas,
        "trust_root_thumbprint": pending.trust_root_thumbprint,
    });
    if args.confirm_flag.is_some() {
        // Desktop UI `--confirm-flag` handshake reads `sas_ready` then `paired` NDJSON on stdout.
        println!("{sas_ready_json}");
        let _ = io::stdout().flush();
    } else if json_output {
        // CLI `--json` emits intermediate `sas_ready` progress on stderr so stdout stays a
        // single valid JSON object (`event: "paired"`).
        let _ = writeln!(io::stderr(), "{sas_ready_json}");
        let _ = io::stderr().flush();
    } else {
        // Always write interactive SAS details and confirmation prompt to stderr (never stdout).
        let mut err = io::stderr();
        let _ = writeln!(err, "Gateway host: {}", parsed_input.display_host);
        let _ = writeln!(err, "Gateway URL:  {}", pending.gateway_origin);
        let _ = writeln!(
            err,
            "Organization: {} ({})",
            pending.org_name, pending.tenant_id
        );
        let _ = writeln!(err, "Trust key:    {}", pending.trust_root_thumbprint);
        let _ = writeln!(err, "SAS verification code: {}", pending.sas);
        let _ = writeln!(
            err,
            "Confirm that this exact 6-digit code matches the gateway Console."
        );
        let _ = err.flush();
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
        write!(
            io::stderr(),
            "Does the 6-digit code match your Console? [y/N]: "
        )?;
        io::stderr().flush()?;
        let mut line = String::new();
        let read_n = match &mut confirm_source {
            SasConfirmSource::Stdin => io::stdin().lock().read_line(&mut line)?,
            SasConfirmSource::Tty(reader) => reader.read_line(&mut line)?,
            SasConfirmSource::NoneNeeded => 0,
        };
        if read_n == 0 {
            let _ = std::fs::remove_file(paths.pending());
            bail!(
                "input reached EOF before SAS confirmation; re-run interactively or pass --yes after verifying the 6-digit code"
            );
        }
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
    let owner_pk_b64 = export_owner_signing_pubkey_b64(&enrollment)?;
    let gw_cfg = GatewayConfigFile {
        allowed_workspaces: workspaces.clone(),
        approval_mode: args.approval_mode,
        ca_bundle_path: args.ca_bundle.map(|p| p.display().to_string()),
        proxy_url: persistable_proxy,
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
        "owner_signing_pubkey_b64": owner_pk_b64,
    });
    if args.confirm_flag.is_some() {
        println!("{}", serde_json::to_string(&out)?);
    } else if json_output {
        println!("{}", serde_json::to_string_pretty(&out)?);
    } else {
        println!("Paired successfully!");
        println!("  Node ID:    {}", enrollment.outpost_id);
        println!("  Tenant:     {}", enrollment.tenant_id);
        println!("  Workspaces: {}", workspaces.join(", "));
        println!("  HPKE kid:   {}", desc.enc_kid);
        println!("Run `escurel gateway link` to connect this computer for phone access.");
    }
    Ok(())
}

fn load_link_enrollment_and_config(
    paths: &GatewayPaths,
    allow_insecure: bool,
) -> Result<(
    Arc<FileEnrollmentStore>,
    CloudEnrollment,
    GatewayConfigFile,
    bool,
)> {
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
    let enr_store = Arc::new(FileEnrollmentStore::new(
        paths.enrollment(),
        effective_insecure,
    ));
    let Some(enrollment): Option<CloudEnrollment> = enr_store
        .load()
        .map_err(|e| anyhow::anyhow!("load enrollment: {e}"))?
    else {
        bail!("not paired with any escurel-gateway; run `escurel gateway pair <uri>` first");
    };
    Ok((enr_store, enrollment, gw_cfg, effective_insecure))
}

async fn cmd_link(
    args: LinkArgs,
    cli_server: Option<&str>,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
    cfg: Option<&local::LocalConfig>,
    paths: &GatewayPaths,
) -> Result<()> {
    let (enr_store, enrollment, gw_cfg, effective_insecure) =
        load_link_enrollment_and_config(paths, args.allow_insecure_loopback)?;
    let ca_bundle = args
        .ca_bundle
        .or_else(|| gw_cfg.ca_bundle_path.as_deref().map(PathBuf::from));
    let proxy_cfg = resolve_gateway_proxy_config(
        args.proxy.as_deref(),
        gw_cfg.proxy_url.as_deref(),
        ca_bundle.as_deref(),
        cfg,
    )?;
    let proxy_resolver = make_proxy_resolver(&proxy_cfg);
    let proxy_auths = make_proxy_auths(&proxy_cfg);
    let workspaces = resolve_link_workspaces(&args.allow_workspaces, cli_workspace, &gw_cfg, cfg)?;
    let allowed_ws: BTreeSet<String> = workspaces.iter().cloned().collect();

    // Reuse `local::resolve_local_info` so we follow live `server.lock` fallback ports and ONLY
    // attach the local owner bearer token when held `server.lock` proves daemon ownership!
    let local_info = local::resolve_local_info(cli_server, None, cli_workspace, cli_config)?;
    let local_server_url = local_info.base_url.trim_end_matches('/').to_owned();
    let local_token = local_info.token;

    let signer = Arc::new(
        LocalSigner::from_pem(&enrollment.outpost_privkey_pem)
            .map_err(|e| anyhow::anyhow!("load node signing key: {e}"))?,
    );
    let hpke = Arc::new(load_or_create_hpke_keypair(
        paths,
        &enrollment.outpost_id,
        enrollment.enrollment_gen,
    )?);
    let _sender_check = load_sender_keys(paths)?;
    let sender_keys = Arc::new(ReloadingSenderDirectory {
        path: paths.sender_devices(),
    });

    let gw_http = Arc::new(HyperlessHttpClient::with_resolver(
        proxy_resolver.clone(),
        proxy_auths.clone(),
        proxy_cfg.ca_bundle_path.clone(),
        effective_insecure,
    ));
    let local_client = build_loopback_reqwest_client(Duration::from_secs(60))?;
    let acl = Arc::new(LocalAclChecker {
        allowed: allowed_ws.clone(),
    });
    let endpoint_resolver = LocalEndpointResolver {
        cli_server: cli_server.map(str::to_owned),
        cli_workspace: cli_workspace.map(str::to_owned),
        cli_config: cli_config.map(Path::to_path_buf),
    };
    let rev_store = Arc::new(FileRevocationStore::open(paths.revocations())?);
    let commit_sink = Arc::new(FileDropCommitSink::open(
        paths.drop_ledger(),
        local_client.clone(),
        Some(endpoint_resolver.clone()),
        local_server_url.clone(),
        local_token.clone(),
        enrollment.tenant_id.clone(),
    )?);
    let gw_drop_client = Arc::new(GatewayDropClient {
        client: gw_http,
        gateway_origin: enrollment.gateway_origin.clone(),
        tenant_id: enrollment.tenant_id.clone(),
        node_id: enrollment.outpost_id.clone(),
        enrollment_gen: enrollment.enrollment_gen,
        privkey_pem: enrollment.outpost_privkey_pem.clone(),
        ca_bundle_path: proxy_cfg.ca_bundle_path.clone(),
    });
    let sender_drain_notify = Arc::new(Notify::new());
    let bootstrap_ctx = Arc::new(GatewayBootstrapContext {
        gateway_origin: enrollment.gateway_origin.clone(),
        tenant_id: enrollment.tenant_id.clone(),
        node_id: enrollment.outpost_id.clone(),
        enrollment_gen: enrollment.enrollment_gen,
        signer: signer.clone(),
        hpke: hpke.clone(),
        sender_devices_path: paths.sender_devices(),
        sender_lock: Arc::new(Mutex::new(())),
        seen_nonces: Arc::new(Mutex::new(BTreeMap::new())),
        drain_notify: Some(sender_drain_notify.clone()),
    });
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
    let drain_lock = Arc::new(tokio::sync::Mutex::new(()));

    if args.drain_only {
        let _drain_guard = LinkInstanceGuard::acquire(paths.link_pid(), paths.link_lock())?;
        let (seq, total, acked, nacked) = run_drain_serialized(
            &drain_lock,
            &drainer,
            &paths.config(),
            &paths.sender_devices(),
        )
        .await?;
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "revocation_seq": seq,
                "total": total,
                "acked": acked,
                "nacked": nacked,
            }))?
        );
        return Ok(());
    }

    let _link_guard = LinkInstanceGuard::acquire(paths.link_pid(), paths.link_lock())?;
    let ingest_dir = paths.ingest_dir();
    let file_ingest = Arc::new(
        FileIngestStore::new(&ingest_dir).map_err(|e| anyhow::anyhow!("open ingest store: {e}"))?,
    );
    let ingest_store = Arc::new(ForwardingIngestStore {
        inner: file_ingest,
        staging_root: ingest_dir.join("staging"),
        client: local_client.clone(),
        endpoint_resolver: Some(endpoint_resolver),
        local_server_url: local_server_url.clone(),
        local_token: local_token.clone(),
        tenant_id: enrollment.tenant_id.clone(),
        upload_subjects: Mutex::new(BTreeMap::new()),
        event_subjects: Mutex::new(BTreeMap::new()),
    });
    let ingest = Arc::new(
        ChunkedIngestService::new(enrollment.outpost_id.clone(), signer, ingest_store)
            .with_max_total_bytes(MAX_LOCAL_INGEST_RAW_BYTES as u64),
    );
    let sse_keepalive = Arc::new(Notify::new());
    let dispatcher = Arc::new(EscurelLinkDispatcher::new(
        Arc::new(LocalMcpBackend {
            client: local_client,
            cli_server: cli_server.map(str::to_owned),
            cli_workspace: cli_workspace.map(str::to_owned),
            cli_config: cli_config.map(Path::to_path_buf),
            fallback_url: local_server_url,
            fallback_token: local_token,
            tenant_id: enrollment.tenant_id.clone(),
            bootstrap: Some(bootstrap_ctx),
        }),
        Arc::new(OpenEventHintSource {
            keepalive: sse_keepalive.clone(),
        }),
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
    let sender_path_ev = paths.sender_devices();
    let drainer_for_ev = drainer.clone();
    let drain_lock_ev = drain_lock.clone();
    let rt_handle = tokio::runtime::Handle::current();
    let link_cfg = RelayLinkConfig {
        link_url: enrollment.link_url.clone(),
        allow_insecure_transport: effective_insecure,
        outpost_version: env!("CARGO_PKG_VERSION").to_owned(),
        allowed_res: workspaces.clone(),
        allowed_channels: ALLOWED_LINK_CHANNELS
            .iter()
            .map(|s| (*s).to_owned())
            .collect(),
        ca_bundle_path: proxy_cfg.ca_bundle_path.clone(),
        proxy_resolver: Some(proxy_resolver),
        proxy_auths,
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
                let dl = drain_lock_ev.clone();
                let cp = cfg_path_for_ev.clone();
                let sp = sender_path_ev.clone();
                rt_handle.spawn(async move {
                    if let Err(e) = run_drain_serialized(&dl, &d, &cp, &sp).await {
                        let _ = writeln!(
                            io::stderr(),
                            "{}",
                            serde_json::json!({ "event": "drain_error", "error": e.to_string() })
                        );
                    }
                });
            }
            RelayEvent::WakeTriggerProcessed => {
                let d = drainer_for_ev.clone();
                let dl = drain_lock_ev.clone();
                let cp = cfg_path_for_ev.clone();
                let sp = sender_path_ev.clone();
                rt_handle.spawn(async move {
                    if let Err(e) = run_drain_serialized(&dl, &d, &cp, &sp).await {
                        let _ = writeln!(
                            io::stderr(),
                            "{}",
                            serde_json::json!({ "event": "drain_error", "error": e.to_string() })
                        );
                    }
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
            RelayEvent::ProxyResolved(res) => {
                let endpoint = res.routes.iter().find_map(|r| match r {
                    ProxyRoute::Via(ep) => Some(ep.display_addr()),
                    ProxyRoute::Direct => None,
                });
                let _ = writeln!(
                    io::stderr(),
                    "{}",
                    serde_json::json!({
                        "event": "proxy_resolved",
                        "source": proxy_source_id(res.source),
                        "source_label": res.source_label,
                        "endpoint": endpoint,
                        "warning": res.warning,
                    })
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

    // Periodic retry tick (plus immediate wakeup when a new sender device bootstraps).
    let retry_drainer = drainer.clone();
    let retry_lock = drain_lock.clone();
    let retry_cfg = paths.config();
    let retry_sender = paths.sender_devices();
    let retry_notify = sender_drain_notify;
    let retry_task = tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(DRAIN_RETRY_INTERVAL_SECS));
        tick.tick().await;
        loop {
            tokio::select! {
                _ = tick.tick() => {}
                _ = retry_notify.notified() => {}
            }
            if let Err(e) =
                run_drain_serialized(&retry_lock, &retry_drainer, &retry_cfg, &retry_sender).await
            {
                let _ = writeln!(
                    io::stderr(),
                    "{}",
                    serde_json::json!({ "event": "drain_error", "error": e.to_string() })
                );
            }
        }
    });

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
        #[cfg(unix)]
        {
            use tokio::signal::unix::{SignalKind, signal};
            if let Ok(mut term) = signal(SignalKind::terminate()) {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = term.recv() => {}
                }
            } else {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
        #[cfg(not(unix))]
        {
            let _ = tokio::signal::ctrl_c().await;
        }
        sig_client.request_stop();
    });

    client.run().await;
    retry_task.abort();
    sse_keepalive.notify_waiters();
    Ok(())
}

fn cmd_set_workspaces(
    args: SetWorkspacesArgs,
    paths: &GatewayPaths,
    json_output: bool,
) -> Result<()> {
    if args.allow_workspaces.is_empty() {
        bail!("at least one workspace must be specified");
    }
    let workspaces = resolve_workspaces(&args.allow_workspaces, None, None)?;
    let enr_store = FileEnrollmentStore::new(paths.enrollment(), true);
    let Some(_enrollment) = enr_store
        .load()
        .map_err(|e| anyhow::anyhow!("load enrollment: {e}"))?
    else {
        bail!("not paired with any escurel-gateway; run `escurel gateway pair <uri>` first");
    };
    let mut gw_cfg =
        read_json_opt::<GatewayConfigFile>(&paths.config())?.unwrap_or(GatewayConfigFile {
            allowed_workspaces: workspaces.clone(),
            approval_mode: CliApprovalMode::SoloConfirm,
            ca_bundle_path: None,
            proxy_url: None,
            hpke_enc_kid: None,
            hpke_public_key_b64url: None,
            hpke_alg: None,
            allow_insecure_loopback: false,
            last_connected_unix: None,
            last_drain_unix: None,
        });
    gw_cfg.allowed_workspaces = workspaces.clone();
    write_json_0600(&paths.config(), &gw_cfg)?;
    let out = serde_json::json!({
        "ok": true,
        "workspaces": workspaces,
    });
    if json_output {
        println!("{}", serde_json::to_string_pretty(&out)?);
    } else {
        println!("Updated shared workspaces: {}", workspaces.join(", "));
    }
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
    let owner_signing_pubkey_b64 = enrollment
        .as_ref()
        .and_then(|e| export_owner_signing_pubkey_b64(e).ok());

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
        "owner_signing_pubkey_b64": owner_signing_pubkey_b64,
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
        if let Some(ref cfg) = gw_cfg
            && !cfg.allowed_workspaces.is_empty()
        {
            println!("  Workspaces: {}", cfg.allowed_workspaces.join(", "));
        }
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
        paths.sender_devices(),
        paths.revocations(),
        paths.drop_ledger(),
        paths.link_pid(),
        paths.link_lock(),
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
                "ADMIN".to_owned(),
                "Owner".to_owned(),
                "companion:dev1".to_owned(),
                "agent:bot".to_owned(),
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
    fn local_ingest_payload_uses_server_field_names_and_size_cap() {
        let payload = build_local_ingest_payload(
            b"hello world",
            "note.md",
            "text/markdown",
            "evt-42",
            Some("note"),
        )
        .unwrap();
        assert_eq!(payload["content_type"], "text/markdown");
        assert_eq!(payload["skill"], "note");
        assert_eq!(payload["park_in_inbox"], true);
        assert_eq!(payload["event_id"], "evt-42");
        assert_eq!(payload["filename"], "note.md");
        assert!(payload.get("mime").is_none());
        assert!(payload.get("label_skill").is_none());

        let too_big = vec![0u8; MAX_LOCAL_INGEST_RAW_BYTES + 1];
        assert!(
            build_local_ingest_payload(&too_big, "big.bin", "application/octet-stream", "e", None)
                .is_err()
        );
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
        assert!(
            store
                .apply_delta(&RevocationDelta {
                    revocation_seq: 4,
                    revoked_device_ids: vec![],
                    revoked_subs: vec![],
                })
                .is_err()
        );
        let reopened = FileRevocationStore::open(path).unwrap();
        assert_eq!(reopened.current_seq(), 5);
        assert!(reopened.is_revoked("dev-old", ""));
    }

    #[test]
    fn hpke_keypair_fails_closed_on_corrupt_or_mismatched_file() {
        let tmp = tempfile::TempDir::new().unwrap();
        let paths = GatewayPaths::new(tmp.path());
        create_dir_0700(&paths.root).unwrap();
        let kp = load_or_create_hpke_keypair(&paths, "node-1", 1).unwrap();
        assert_eq!(kp.node_id(), "node-1");
        assert!(load_or_create_hpke_keypair(&paths, "node-2", 1).is_err());
        write_secret_0600(&paths.hpke_key(), "{not json").unwrap();
        assert!(load_or_create_hpke_keypair(&paths, "node-1", 1).is_err());
    }

    #[test]
    fn add_sender_persists_and_fails_on_corrupt_file() {
        let tmp = tempfile::TempDir::new().unwrap();
        let paths = GatewayPaths::new(tmp.path());
        create_dir_0700(&paths.root).unwrap();
        let sk = p256::ecdsa::SigningKey::random(&mut p256::elliptic_curve::rand_core::OsRng);
        let pk_b64 = base64::engine::general_purpose::STANDARD
            .encode(sk.verifying_key().to_encoded_point(false).as_bytes());
        cmd_add_sender(
            &paths,
            AddSenderArgs {
                device_id: "pixel9".to_owned(),
                pubkey_sec1_b64: pk_b64,
                owner_sub: "alice@acme.test".to_owned(),
            },
            true,
        )
        .unwrap();
        let dir = load_sender_keys(&paths).unwrap();
        assert_eq!(
            dir.lookup_device("t_acme", "pixel9")
                .unwrap()
                .unwrap()
                .owner_sub,
            "alice@acme.test"
        );
        // Corrupt file fails closed!
        write_secret_0600(&paths.sender_devices(), "{broken").unwrap();
        assert!(load_sender_keys(&paths).is_err());
    }

    #[test]
    fn default_workspace_honors_config_default_and_is_single() {
        let mut cfg = local::LocalConfig::default();
        cfg.workspaces
            .insert("alpha".to_owned(), Default::default());
        cfg.workspaces
            .insert("team-ops".to_owned(), Default::default());
        cfg.server.default_workspace = Some("team-ops".to_owned());
        assert_eq!(
            resolve_workspaces(&[], None, Some(&cfg)).unwrap(),
            vec!["team-ops".to_owned()]
        );
        assert_eq!(
            resolve_workspaces(&["alpha".to_owned()], None, Some(&cfg)).unwrap(),
            vec!["alpha".to_owned()]
        );
    }

    #[test]
    fn pairing_uri_normalization_and_workspace_validation() {
        use escurel_link_adapter::normalize_escurel_pairing_uri;
        let uri =
            "escurel-pair://v2?gw=https://gw.test&c=ABC123&k=0123456789abcdef0123456789abcdef";
        let norm = normalize_escurel_pairing_uri(uri).unwrap();
        assert!(norm.starts_with("epl-pair://v2?"));
        assert!(normalize_escurel_pairing_uri("http://bad#frag").is_err());

        let ws = resolve_workspaces(&["team-ops".to_owned()], None, None).unwrap();
        assert_eq!(ws, vec!["team-ops".to_owned()]);
        assert!(resolve_workspaces(&["../bad".to_owned()], None, None).is_err());
    }

    #[test]
    fn read_pairing_uri_from_reader_handles_stdin_crlf_empty_and_oversized() {
        let ok = read_pairing_uri_from_reader(std::io::Cursor::new(
            b"https://gateway.escurel.io/pair#v=3&purpose=escurel.node\r\n",
        ))
        .unwrap();
        assert_eq!(
            ok,
            "https://gateway.escurel.io/pair#v=3&purpose=escurel.node"
        );
        assert!(read_pairing_uri_from_reader(std::io::Cursor::new(b"   \n")).is_err());
        let huge = vec![b'a'; MAX_STDIN_PAIR_URI_BYTES + 16];
        assert!(read_pairing_uri_from_reader(std::io::Cursor::new(huge)).is_err());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn forwarding_ingest_store_attributes_verified_caller_and_server_fields() {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        use tokio::net::TcpListener;

        let captured: Arc<Mutex<(String, serde_json::Value)>> =
            Arc::new(Mutex::new((String::new(), serde_json::Value::Null)));
        let cap_clone = captured.clone();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = Vec::new();
            let mut tmp = [0u8; 4096];
            let header_end = loop {
                let n = sock.read(&mut tmp).await.unwrap();
                buf.extend_from_slice(&tmp[..n]);
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    break pos + 4;
                }
            };
            let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
            let clen = head
                .lines()
                .find_map(|l| {
                    l.to_ascii_lowercase()
                        .strip_prefix("content-length:")
                        .and_then(|v| v.trim().parse::<usize>().ok())
                })
                .unwrap_or(0);
            while buf.len() - header_end < clen {
                let n = sock.read(&mut tmp).await.unwrap();
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&tmp[..n]);
            }
            let body: serde_json::Value =
                serde_json::from_slice(&buf[header_end..header_end + clen]).unwrap();
            *cap_clone.lock().unwrap() = (head, body);
            let resp = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"ok\":true}";
            sock.write_all(resp).await.unwrap();
        });

        let tmp = tempfile::TempDir::new().unwrap();
        let ingest_dir = tmp.path().join("ingest");
        let file_ingest = Arc::new(FileIngestStore::new(&ingest_dir).unwrap());
        let store = ForwardingIngestStore {
            inner: file_ingest,
            staging_root: ingest_dir.join("staging"),
            client: build_loopback_reqwest_client(Duration::from_secs(5)).unwrap(),
            endpoint_resolver: None,
            local_server_url: format!("http://{addr}"),
            local_token: Some("local-tok".to_owned()),
            tenant_id: "t_acme".to_owned(),
            upload_subjects: Mutex::new(BTreeMap::new()),
            event_subjects: Mutex::new(BTreeMap::new()),
        };
        let bytes = b"Carol note for team-ops";
        let sha = sha256_hex(bytes);
        store.record_upload_subject("upl-1", "carol@acme.test");
        store.stage_part("upl-1", 0, &sha, bytes).unwrap();
        let signer = LocalSigner::generate().unwrap();
        let receipt = escurel_link_adapter::sign_owner_receipt(
            &signer,
            "evt-carol-1",
            "team-ops",
            "node-1",
            1,
            &sha,
            1_700_000_000,
        )
        .unwrap();
        store
            .commit_staged_atomic(
                "team-ops",
                "evt-carol-1",
                "upl-1",
                "carol.md",
                "text/markdown",
                Some("note"),
                1,
                &sha,
                &receipt,
            )
            .unwrap();
        server.await.unwrap();

        let (head, body) = captured.lock().unwrap().clone();
        assert!(
            head.to_ascii_lowercase()
                .contains("x-escurel-gateway-subject: carol@acme.test")
        );
        assert!(
            head.to_ascii_lowercase()
                .contains("x-escurel-gateway-tenant: t_acme")
        );
        assert_eq!(body["content_type"], "text/markdown");
        assert_eq!(body["skill"], "note");
        assert_eq!(body["park_in_inbox"], true);
        assert_eq!(body["event_id"], "evt-carol-1");
        // Verify completed event replay rejects a different caller while allowing Carol.
        assert!(
            store
                .verify_event_subject("team-ops", "evt-carol-1", "carol@acme.test")
                .is_ok()
        );
        // Verify restart durability: fresh FileIngestStore + ForwardingIngestStore (empty RAM maps)
        // over the same directory still allows Carol and rejects Alice.
        // Under parallel Linux test fork/exec, a transient inherited fd can briefly hold the flock;
        // retry only in this test while keeping production FileIngestStore strictly fail-closed.
        drop(store);
        let mut reopened = None;
        for attempt in 0..40 {
            match FileIngestStore::new(&ingest_dir) {
                Ok(s) => {
                    reopened = Some(s);
                    break;
                }
                Err(e) => {
                    let msg = e.to_string();
                    let transient_lock = msg.contains("is locked by another instance")
                        || msg.contains("os error 11")
                        || msg.contains("EAGAIN");
                    if transient_lock && attempt + 1 < 40 {
                        std::thread::sleep(Duration::from_millis(25));
                        continue;
                    }
                    panic!("reopen FileIngestStore after drop failed: {e}");
                }
            }
        }
        let restarted_inner = Arc::new(reopened.unwrap());
        let restarted = ForwardingIngestStore {
            inner: restarted_inner,
            staging_root: ingest_dir.join("staging"),
            client: build_loopback_reqwest_client(Duration::from_secs(5)).unwrap(),
            endpoint_resolver: None,
            local_server_url: format!("http://{addr}"),
            local_token: Some("local-tok".to_owned()),
            tenant_id: "t_acme".to_owned(),
            upload_subjects: Mutex::new(BTreeMap::new()),
            event_subjects: Mutex::new(BTreeMap::new()),
        };
        assert!(
            restarted
                .verify_event_subject("team-ops", "evt-carol-1", "carol@acme.test")
                .is_ok()
        );
        assert!(
            restarted
                .verify_event_subject("team-ops", "evt-carol-1", "alice@acme.test")
                .is_err()
        );
    }

    #[test]
    fn omitting_proxy_uses_automatic_mode_and_userinfo_is_rejected() {
        let cfg = resolve_gateway_proxy_config(None, None, None, None).expect("default proxy cfg");
        assert_eq!(cfg.mode, datazoo_link_node::ProxyMode::Automatic);
        assert!(cfg.manual_url.is_none());

        let direct =
            resolve_gateway_proxy_config(Some("none"), None, None, None).expect("direct mode");
        assert_eq!(direct.mode, datazoo_link_node::ProxyMode::Direct);

        let err = sanitize_persistable_proxy(Some("http://alice:hunter2@proxy:8080".to_owned()))
            .expect_err("must refuse persisting userinfo");
        assert!(!err.to_string().contains("hunter2"));
        assert_eq!(
            sanitize_persistable_proxy(Some("none".to_owned())).unwrap(),
            Some("direct".to_owned())
        );
        assert_eq!(
            sanitize_persistable_proxy(Some("http://proxy.corp:8080".to_owned())).unwrap(),
            Some("http://proxy.corp:8080".to_owned())
        );
    }

    #[test]
    fn load_link_enrollment_honors_persisted_allow_insecure_loopback_and_fails_closed() {
        use datazoo_link_core::CoreSigner;
        let tmp = tempfile::TempDir::new().expect("tempdir");
        let paths = GatewayPaths::new(tmp.path());
        create_dir_0700(&paths.root).expect("create gateway dir");
        let root_signer = datazoo_link_core::LocalSigner::generate().expect("root signer");
        let online_signer = datazoo_link_core::LocalSigner::generate().expect("online signer");
        let node_pem =
            datazoo_link_core::ec_private_pem(&datazoo_link_core::ec_generate()).expect("node pem");
        let enrollment = CloudEnrollment {
            gateway_origin: "http://127.0.0.1:8080".to_owned(),
            link_url: "ws://127.0.0.1:8080/datazoo-link/v1/link".to_owned(),
            tenant_id: "t_loop".to_owned(),
            org_name: "Loop".to_owned(),
            outpost_id: "node_loop".to_owned(),
            enrollment_gen: 1,
            account_issuer: "http://127.0.0.1:8080".to_owned(),
            owner_sub: "u_loop".to_owned(),
            outpost_privkey_pem: node_pem,
            trust_bundle: datazoo_link_core::TrustBundle {
                issuer: "http://127.0.0.1:8080".to_owned(),
                tenant_id: "t_loop".to_owned(),
                bundle_version: 1,
                issued_at: 1_700_000_000,
                not_after: 1_900_000_000,
                root_keys: root_signer.public_keys(),
                keys: online_signer.public_keys(),
                revoked_kids: vec![],
            },
            active: true,
        };
        // Persist using allow_insecure=true just like `escurel gateway pair --allow-insecure-loopback`.
        FileEnrollmentStore::new(paths.enrollment(), true)
            .save_atomic(&enrollment)
            .expect("save loopback enrollment");

        // Persisted config allows loopback -> bare `cmd_link` (`allow_insecure = false`) succeeds.
        let cfg_allow = GatewayConfigFile {
            allowed_workspaces: vec!["personal".to_owned()],
            approval_mode: CliApprovalMode::SoloConfirm,
            ca_bundle_path: None,
            proxy_url: None,
            hpke_enc_kid: None,
            hpke_public_key_b64url: None,
            hpke_alg: None,
            allow_insecure_loopback: true,
            last_connected_unix: None,
            last_drain_unix: None,
        };
        write_json_0600(&paths.config(), &cfg_allow).expect("write cfg_allow");
        let (_, loaded, _, effective) =
            load_link_enrollment_and_config(&paths, false).expect("should honor persisted flag");
        assert!(effective);
        assert_eq!(loaded.gateway_origin, "http://127.0.0.1:8080");

        // Persisted config disallows loopback -> bare `cmd_link` MUST fail closed.
        let cfg_deny = GatewayConfigFile {
            allow_insecure_loopback: false,
            ..cfg_allow
        };
        write_json_0600(&paths.config(), &cfg_deny).expect("write cfg_deny");
        let err = match load_link_enrollment_and_config(&paths, false) {
            Ok(_) => panic!("must reject http:// when allow_insecure_loopback is false"),
            Err(e) => e,
        };
        assert!(
            err.to_string().contains("https://"),
            "unexpected error: {err}"
        );
    }

    #[tokio::test]
    async fn gateway_bootstrap_tool_returns_signed_descriptor_and_enforces_sender_pop() {
        let tmp = tempfile::TempDir::new().unwrap();
        let paths = GatewayPaths::new(tmp.path());
        create_dir_0700(&paths.root).unwrap();
        let node_signer = Arc::new(LocalSigner::generate().unwrap());
        let hpke = Arc::new(HpkeKeypair::generate("node-boot-1", 2).unwrap());
        let ctx = Arc::new(GatewayBootstrapContext {
            gateway_origin: "https://gateway.escurel.io".to_owned(),
            tenant_id: "t_joachim".to_owned(),
            node_id: "node-boot-1".to_owned(),
            enrollment_gen: 2,
            signer: node_signer.clone(),
            hpke: hpke.clone(),
            sender_devices_path: paths.sender_devices(),
            sender_lock: Arc::new(Mutex::new(())),
            seen_nonces: Arc::new(Mutex::new(BTreeMap::new())),
            drain_notify: None,
        });
        let backend = LocalMcpBackend {
            client: build_loopback_reqwest_client(Duration::from_secs(2)).unwrap(),
            cli_server: None,
            cli_workspace: None,
            cli_config: None,
            fallback_url: "http://127.0.0.1:1".to_owned(),
            fallback_token: None,
            tenant_id: "t_joachim".to_owned(),
            bootstrap: Some(ctx),
        };

        let phone_sk = p256::ecdsa::SigningKey::random(&mut p256::elliptic_curve::rand_core::OsRng);
        let phone_sec1 = phone_sk
            .verifying_key()
            .to_encoded_point(false)
            .as_bytes()
            .to_vec();
        let phone_pub_std = base64::engine::general_purpose::STANDARD.encode(&phone_sec1);
        let phone_dev_id = derive_sender_device_id_from_sec1(&phone_sec1);
        let ts = now_unix_s();
        let nonce1 = "nonce-boot-0000000001";
        let pop_msg = canonical_sender_bootstrap_pop_message(
            "https://gateway.escurel.io",
            "personal",
            &phone_dev_id,
            &phone_pub_std,
            ts,
            nonce1,
        );
        let pop_sig = b64url_encode(&es256_sign(&phone_sk, pop_msg.as_bytes()));
        let authz_joachim = TrustDecision {
            allowed: true,
            effective_subject: "joachim@example.com".to_owned(),
            ..Default::default()
        };

        let make_req = |args: serde_json::Value| McpForwardRequest {
            workspace: "personal".to_owned(),
            method: "POST".to_owned(),
            path: "/w/personal/mcp".to_owned(),
            headers: BTreeMap::new(),
            body: serde_json::to_vec(&serde_json::json!({
                "jsonrpc": "2.0",
                "id": 7,
                "method": "tools/call",
                "params": {
                    "name": GATEWAY_BOOTSTRAP_TOOL,
                    "arguments": args,
                }
            }))
            .unwrap(),
        };

        // 1) Valid PoP registers sender and returns ES256-signed drop-key descriptor.
        let resp = backend
            .forward(
                make_req(serde_json::json!({
                    "sender_device_id": phone_dev_id,
                    "sender_pubkey_sec1_b64": phone_pub_std,
                    "sender_pop_ts": ts,
                    "sender_pop_nonce": nonce1,
                    "sender_pop_sig": pop_sig,
                })),
                &authz_joachim,
            )
            .await
            .expect("bootstrap must succeed");
        assert_eq!(resp.status, 200);
        let val: serde_json::Value = serde_json::from_slice(&resp.body).unwrap();
        let sc = val.pointer("/result/structuredContent").unwrap();
        assert_eq!(sc["node_id"], "node-boot-1");
        assert_eq!(sc["tenant_id"], "t_joachim");
        assert_eq!(sc["enrollment_gen"], 2);
        assert_eq!(sc["sender_registered"], true);

        // Verify descriptor_sig using owner_signing_pubkey_b64!
        let owner_pk_raw = b64url_decode(sc["owner_signing_pubkey_b64"].as_str().unwrap()).unwrap();
        let owner_vk = VerifyingKey::from_sec1_bytes(&owner_pk_raw).unwrap();
        let d_msg = canonical_drop_key_descriptor_message(
            sc["gateway_origin"].as_str().unwrap(),
            sc["tenant_id"].as_str().unwrap(),
            sc["node_id"].as_str().unwrap(),
            sc["enrollment_gen"].as_u64().unwrap(),
            sc["enc_kid"].as_str().unwrap(),
            sc["hpke_public_key_b64url"].as_str().unwrap(),
            sc["hpke_alg"].as_str().unwrap(),
            sc["owner_signing_pubkey_b64"].as_str().unwrap(),
        )
        .unwrap();
        let d_sig = b64url_decode(sc["descriptor_sig"].as_str().unwrap()).unwrap();
        assert!(es256_verify(&owner_vk, d_msg.as_bytes(), &d_sig));

        // Verify sender persisted to sender_devices.json bound to authz.effective_subject.
        let dir = load_sender_keys(&paths).unwrap();
        let rec = dir
            .lookup_device("t_joachim", &phone_dev_id)
            .unwrap()
            .expect("sender must be persisted");
        assert_eq!(rec.owner_sub, "joachim@example.com");

        // 2) Replayed nonce must fail closed!
        let replay = backend
            .forward(
                make_req(serde_json::json!({
                    "sender_device_id": phone_dev_id,
                    "sender_pubkey_sec1_b64": phone_pub_std,
                    "sender_pop_ts": ts,
                    "sender_pop_nonce": nonce1,
                    "sender_pop_sig": pop_sig,
                })),
                &authz_joachim,
            )
            .await
            .unwrap();
        let rval: serde_json::Value = serde_json::from_slice(&replay.body).unwrap();
        assert_eq!(
            rval.pointer("/result/isError"),
            Some(&serde_json::json!(true))
        );

        // 3) Different account trying to hijack the same sender_device_id must fail closed!
        let nonce2 = "nonce-boot-0000000002";
        let pop_msg2 = canonical_sender_bootstrap_pop_message(
            "https://gateway.escurel.io",
            "personal",
            &phone_dev_id,
            &phone_pub_std,
            ts,
            nonce2,
        );
        let pop_sig2 = b64url_encode(&es256_sign(&phone_sk, pop_msg2.as_bytes()));
        let authz_other = TrustDecision {
            allowed: true,
            effective_subject: "mallory@example.com".to_owned(),
            ..Default::default()
        };
        let hijack = backend
            .forward(
                make_req(serde_json::json!({
                    "sender_device_id": phone_dev_id,
                    "sender_pubkey_sec1_b64": phone_pub_std,
                    "sender_pop_ts": ts,
                    "sender_pop_nonce": nonce2,
                    "sender_pop_sig": pop_sig2,
                })),
                &authz_other,
            )
            .await
            .unwrap();
        let hval: serde_json::Value = serde_json::from_slice(&hijack.body).unwrap();
        assert_eq!(
            hval.pointer("/result/isError"),
            Some(&serde_json::json!(true))
        );

        // 4) Forged PoP signature must fail closed!
        let nonce3 = "nonce-boot-0000000003";
        let forged_sig = b64url_encode(&[0u8; 64]);
        let forged = backend
            .forward(
                make_req(serde_json::json!({
                    "sender_device_id": phone_dev_id,
                    "sender_pubkey_sec1_b64": phone_pub_std,
                    "sender_pop_ts": ts,
                    "sender_pop_nonce": nonce3,
                    "sender_pop_sig": forged_sig,
                })),
                &authz_joachim,
            )
            .await
            .unwrap();
        let fval: serde_json::Value = serde_json::from_slice(&forged.body).unwrap();
        assert_eq!(
            fval.pointer("/result/isError"),
            Some(&serde_json::json!(true))
        );

        // 5) Idempotent re-registration for same user with fresh nonce succeeds!
        let nonce4 = "nonce-boot-0000000004";
        let pop_msg4 = canonical_sender_bootstrap_pop_message(
            "https://gateway.escurel.io",
            "personal",
            &phone_dev_id,
            &phone_pub_std,
            ts,
            nonce4,
        );
        let pop_sig4 = b64url_encode(&es256_sign(&phone_sk, pop_msg4.as_bytes()));
        let idem = backend
            .forward(
                make_req(serde_json::json!({
                    "sender_device_id": phone_dev_id,
                    "sender_pubkey_sec1_b64": phone_pub_std,
                    "sender_pop_ts": ts,
                    "sender_pop_nonce": nonce4,
                    "sender_pop_sig": pop_sig4,
                })),
                &authz_joachim,
            )
            .await
            .unwrap();
        let ival: serde_json::Value = serde_json::from_slice(&idem.body).unwrap();
        assert_eq!(
            ival.pointer("/result/structuredContent/sender_registered"),
            Some(&serde_json::json!(true))
        );
    }

    #[tokio::test]
    async fn gateway_bootstrap_nonce_cache_fails_closed_when_full_without_wiping_unexpired_nonces()
    {
        let tmp = tempfile::TempDir::new().unwrap();
        let paths = GatewayPaths::new(tmp.path());
        create_dir_0700(&paths.root).unwrap();
        let node_signer = Arc::new(LocalSigner::generate().unwrap());
        let hpke = Arc::new(HpkeKeypair::generate("node-cap-1", 1).unwrap());
        let seen_nonces = Arc::new(Mutex::new(BTreeMap::new()));
        let ctx = Arc::new(GatewayBootstrapContext {
            gateway_origin: "https://gateway.escurel.io".to_owned(),
            tenant_id: "t_cap".to_owned(),
            node_id: "node-cap-1".to_owned(),
            enrollment_gen: 1,
            signer: node_signer,
            hpke,
            sender_devices_path: paths.sender_devices(),
            sender_lock: Arc::new(Mutex::new(())),
            seen_nonces: seen_nonces.clone(),
            drain_notify: None,
        });

        let phone_sk = p256::ecdsa::SigningKey::random(&mut p256::elliptic_curve::rand_core::OsRng);
        let phone_sec1 = phone_sk
            .verifying_key()
            .to_encoded_point(false)
            .as_bytes()
            .to_vec();
        let phone_pub_std = base64::engine::general_purpose::STANDARD.encode(&phone_sec1);
        let phone_dev_id = derive_sender_device_id_from_sec1(&phone_sec1);
        let ts = now_unix_s();
        let captured_nonce = "nonce-captured-00001";
        let captured_msg = canonical_sender_bootstrap_pop_message(
            "https://gateway.escurel.io",
            "personal",
            &phone_dev_id,
            &phone_pub_std,
            ts,
            captured_nonce,
        );
        let captured_sig = b64url_encode(&es256_sign(&phone_sk, captured_msg.as_bytes()));
        let authz = TrustDecision {
            allowed: true,
            effective_subject: "alice@example.com".to_owned(),
            ..Default::default()
        };

        // 1) Record captured_nonce legitimately.
        let r1 = ctx
            .handle_tool_call(
                "personal",
                &authz,
                serde_json::json!(1),
                &serde_json::json!({
                    "sender_device_id": phone_dev_id,
                    "sender_pubkey_sec1_b64": phone_pub_std,
                    "sender_pop_ts": ts,
                    "sender_pop_nonce": captured_nonce,
                    "sender_pop_sig": captured_sig,
                }),
            )
            .unwrap();
        let v1: serde_json::Value = serde_json::from_slice(&r1.body).unwrap();
        assert_eq!(
            v1.pointer("/result/structuredContent/sender_registered"),
            Some(&serde_json::json!(true))
        );

        // 2) Saturate seen_nonces to MAX_SEEN_BOOTSTRAP_NONCES with unexpired entries.
        {
            let mut g = seen_nonces.lock().unwrap();
            let mut i = 0usize;
            while g.len() < MAX_SEEN_BOOTSTRAP_NONCES {
                g.insert(format!("other-dev:filler-nonce-{i:06}"), ts);
                i += 1;
            }
        }

        // 3) New fresh nonce MUST fail closed (rate-limited) without clearing the cache!
        let fresh_nonce = "nonce-fresh-overflow1";
        let fresh_msg = canonical_sender_bootstrap_pop_message(
            "https://gateway.escurel.io",
            "personal",
            &phone_dev_id,
            &phone_pub_std,
            ts,
            fresh_nonce,
        );
        let fresh_sig = b64url_encode(&es256_sign(&phone_sk, fresh_msg.as_bytes()));
        let r2 = ctx
            .handle_tool_call(
                "personal",
                &authz,
                serde_json::json!(2),
                &serde_json::json!({
                    "sender_device_id": phone_dev_id,
                    "sender_pubkey_sec1_b64": phone_pub_std,
                    "sender_pop_ts": ts,
                    "sender_pop_nonce": fresh_nonce,
                    "sender_pop_sig": fresh_sig,
                }),
            )
            .unwrap();
        let v2: serde_json::Value = serde_json::from_slice(&r2.body).unwrap();
        assert_eq!(
            v2.pointer("/result/isError"),
            Some(&serde_json::json!(true))
        );
        assert!(
            v2.pointer("/result/content/0/text")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .contains("too many bootstrap requests")
        );
        assert_eq!(
            seen_nonces.lock().unwrap().len(),
            MAX_SEEN_BOOTSTRAP_NONCES,
            "unexpired nonce cache must never be cleared on saturation"
        );

        // 4) Replaying captured_nonce MUST still be rejected as a replay!
        let r3 = ctx
            .handle_tool_call(
                "personal",
                &authz,
                serde_json::json!(3),
                &serde_json::json!({
                    "sender_device_id": phone_dev_id,
                    "sender_pubkey_sec1_b64": phone_pub_std,
                    "sender_pop_ts": ts,
                    "sender_pop_nonce": captured_nonce,
                    "sender_pop_sig": captured_sig,
                }),
            )
            .unwrap();
        let v3: serde_json::Value = serde_json::from_slice(&r3.body).unwrap();
        assert_eq!(
            v3.pointer("/result/isError"),
            Some(&serde_json::json!(true))
        );
        assert!(
            v3.pointer("/result/content/0/text")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .contains("replayed")
        );
    }

    #[tokio::test]
    async fn local_mcp_backend_returns_503_node_offline_when_server_unreachable() {
        // Bind then drop an ephemeral port so loopback connect fails immediately with ECONNREFUSED.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let closed_addr = listener.local_addr().unwrap();
        drop(listener);

        let backend = LocalMcpBackend {
            client: build_loopback_reqwest_client(Duration::from_secs(2)).unwrap(),
            cli_server: Some(format!("http://{closed_addr}")),
            cli_workspace: Some("personal".to_owned()),
            cli_config: None,
            fallback_url: format!("http://{closed_addr}"),
            fallback_token: None,
            tenant_id: "t_acme".to_owned(),
            bootstrap: None,
        };
        let authz = TrustDecision {
            allowed: true,
            effective_subject: "alice@acme.test".to_owned(),
            ..Default::default()
        };
        let req = McpForwardRequest {
            workspace: "personal".to_owned(),
            method: "POST".to_owned(),
            path: "/w/personal/mcp".to_owned(),
            headers: BTreeMap::new(),
            body: br#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#.to_vec(),
        };
        let resp = backend
            .forward(req, &authz)
            .await
            .expect("unreachable local server should return structured 503 NODE_OFFLINE response");
        assert_eq!(resp.status, 503);
        let body_str = String::from_utf8_lossy(&resp.body);
        assert!(
            body_str.contains("NODE_OFFLINE"),
            "expected NODE_OFFLINE in 503 body, got: {body_str}"
        );
    }

    #[tokio::test]
    async fn ingest_to_local_server_maps_unreachable_to_503_upstream_node_offline() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let closed_addr = listener.local_addr().unwrap();
        drop(listener);

        let client = build_loopback_reqwest_client(Duration::from_secs(2)).unwrap();
        let err = ingest_to_local_server(
            &client,
            &format!("http://{closed_addr}"),
            None,
            "t_acme",
            "personal",
            "alice@acme.test",
            "evt-offline-1",
            "note.md",
            "text/markdown",
            None,
            b"hello",
        )
        .await
        .expect_err("unreachable local server must fail");
        assert_eq!(
            err.http_status(),
            503,
            "expected 503 UpstreamError for offline local server, got: {err:?}"
        );
        assert!(
            err.to_string().contains("NODE_OFFLINE"),
            "expected NODE_OFFLINE marker in error: {err}"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn cmd_unpair_wipes_revocations_drop_ledger_and_sender_devices_for_fresh_seq0_drain() {
        use escurel_offline_drop::{DropPart, seal_drop, sign_inner_capture_request};
        use p256::PublicKey;
        use p256::ecdsa::SigningKey;
        use p256::elliptic_curve::rand_core::OsRng;

        let tmp = tempfile::TempDir::new().unwrap();
        let paths = GatewayPaths::new(tmp.path());
        create_dir_0700(&paths.root).unwrap();

        // Seed stale state from an old gateway enrollment with revocation_seq = 9 + old sender.
        write_secret_0600(&paths.enrollment(), r#"{"stub":true}"#).unwrap();
        write_secret_0600(&paths.config(), r#"{"stub":true}"#).unwrap();
        let _old_hpke = load_or_create_hpke_keypair(&paths, "node-old", 1).unwrap();
        let old_rev = FileRevocationStore::open(paths.revocations()).unwrap();
        old_rev
            .apply_delta(&RevocationDelta {
                revocation_seq: 9,
                revoked_device_ids: vec!["dev-old-revoked".to_owned()],
                revoked_subs: vec![],
            })
            .unwrap();
        write_secret_0600(
            &paths.drop_ledger(),
            r#"{"revisions":{"personal":4},"pending_acks":{},"committed":{}}"#,
        )
        .unwrap();
        let old_phone_sk = SigningKey::random(&mut OsRng);
        let old_phone_pub = base64::engine::general_purpose::STANDARD.encode(
            old_phone_sk
                .verifying_key()
                .to_encoded_point(false)
                .as_bytes(),
        );
        cmd_add_sender(
            &paths,
            AddSenderArgs {
                device_id: "old-phone".to_owned(),
                pubkey_sec1_b64: old_phone_pub,
                owner_sub: "old@acme.test".to_owned(),
            },
            true,
        )
        .unwrap();

        // Unpair must wipe revocations.json, drop_ledger.json, and sender_devices.json.
        cmd_unpair(&paths, true).unwrap();
        assert!(
            !paths.revocations().exists(),
            "revocations.json must be deleted on unpair"
        );
        assert!(
            !paths.drop_ledger().exists(),
            "drop_ledger.json must be deleted on unpair"
        );
        assert!(
            !paths.sender_devices().exists(),
            "sender_devices.json must be deleted on unpair"
        );
        let senders_after = load_sender_keys(&paths).unwrap();
        assert!(
            senders_after
                .lookup_device("t_fresh", "old-phone")
                .unwrap()
                .is_none(),
            "previous sender_devices.json keys must not remain trusted after unpair"
        );

        // Fresh re-pair to a new gateway with revocation_seq = 0 drains drops cleanly.
        let fresh_rev = Arc::new(FileRevocationStore::open(paths.revocations()).unwrap());
        assert_eq!(fresh_rev.current_seq(), 0);
        fresh_rev
            .apply_delta(&RevocationDelta {
                revocation_seq: 0,
                revoked_device_ids: vec![],
                revoked_subs: vec![],
            })
            .expect("fresh revocation_seq=0 must not be rejected as rollback after unpair");

        let new_hpke = Arc::new(load_or_create_hpke_keypair(&paths, "node-fresh", 1).unwrap());
        let new_signer = Arc::new(LocalSigner::generate().unwrap());
        let new_phone_sk = SigningKey::random(&mut OsRng);
        let new_phone_sec1 = new_phone_sk
            .verifying_key()
            .to_encoded_point(false)
            .as_bytes()
            .to_vec();
        cmd_add_sender(
            &paths,
            AddSenderArgs {
                device_id: "new-phone".to_owned(),
                pubkey_sec1_b64: base64::engine::general_purpose::STANDARD.encode(&new_phone_sec1),
                owner_sub: "alice@fresh.test".to_owned(),
            },
            true,
        )
        .unwrap();

        let now_s = now_unix_s();
        let desc = new_hpke.public_descriptor();
        let pub_bytes = b64url_decode(&desc.public_key_b64url).unwrap();
        let recipient_pub = PublicKey::from_sec1_bytes(&pub_bytes).unwrap();
        let aad = DropAad {
            tenant: "t_fresh".to_owned(),
            target_node_id: "node-fresh".to_owned(),
            enc_kid: desc.enc_kid.clone(),
            enrollment_gen: 1,
            workspace: "personal".to_owned(),
            sender_device_id: "new-phone".to_owned(),
            event_id: "evt-fresh-1".to_owned(),
            expires_at_unix: now_s + 3600,
        };
        let body = b"fresh note after unpair";
        let inner = sign_inner_capture_request(
            &new_phone_sk,
            &aad,
            "new-phone",
            "alice@fresh.test",
            "personal",
            "evt-fresh-1",
            now_s,
            body,
            "note.md",
            "text/markdown",
            None,
        )
        .unwrap();
        let (envelope, parts) =
            seal_drop(&recipient_pub, &desc.enc_kid, aad, &inner, body, now_s).unwrap();

        struct SeqZeroMockGateway {
            envelope: escurel_offline_drop::DropEnvelope,
            parts: Vec<DropPart>,
            acked: Mutex<Vec<String>>,
        }
        #[async_trait]
        impl DropGatewayClient for SeqZeroMockGateway {
            async fn sync_revocations(
                &self,
                _since_seq: u64,
            ) -> escurel_link_adapter::Result<RevocationDelta> {
                Ok(RevocationDelta {
                    revocation_seq: 0,
                    revoked_device_ids: vec![],
                    revoked_subs: vec![],
                })
            }
            async fn list_drops(&self) -> escurel_link_adapter::Result<Vec<PendingDropSummary>> {
                Ok(vec![PendingDropSummary {
                    drop_id: "drop-fresh-1".to_owned(),
                    envelope: self.envelope.clone(),
                }])
            }
            async fn fetch_part(
                &self,
                _drop_id: &str,
                part_index: u32,
            ) -> escurel_link_adapter::Result<Vec<u8>> {
                Ok(self.parts[part_index as usize].bytes.clone())
            }
            async fn ack_drop(
                &self,
                drop_id: &str,
                _event_id: &str,
                _receipt: &OwnerReceipt,
            ) -> escurel_link_adapter::Result<()> {
                self.acked.lock().unwrap().push(drop_id.to_owned());
                Ok(())
            }
            async fn nack_drop(
                &self,
                _drop_id: &str,
                _event_id: &str,
                reason: NackReason,
            ) -> escurel_link_adapter::Result<()> {
                Err(AdapterError::StorageError(format!(
                    "unexpected nack: {reason:?}"
                )))
            }
        }

        // Local HTTP sink accepting /w/personal/ingest/upload
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 8192];
            let _ = sock.read(&mut buf).await;
            let resp = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"ok\":true}";
            let _ = sock.write_all(resp).await;
        });

        let gw = Arc::new(SeqZeroMockGateway {
            envelope,
            parts,
            acked: Mutex::new(Vec::new()),
        });
        let commit_sink = Arc::new(
            FileDropCommitSink::open(
                paths.drop_ledger(),
                build_loopback_reqwest_client(Duration::from_secs(5)).unwrap(),
                None,
                format!("http://{addr}"),
                None,
                "t_fresh".to_owned(),
            )
            .unwrap(),
        );
        let mut allowed = BTreeSet::new();
        allowed.insert("personal".to_owned());
        let drainer = OfflineDropDrainer::new(
            "t_fresh".to_owned(),
            "node-fresh".to_owned(),
            new_hpke,
            new_signer,
            gw.clone(),
            fresh_rev,
            Arc::new(ReloadingSenderDirectory {
                path: paths.sender_devices(),
            }),
            Arc::new(LocalAclChecker { allowed }),
            commit_sink,
            escurel_link_adapter::DEFAULT_MAX_OFFLINE_AGE_SEC,
        );
        let summary = drainer
            .drain_once(now_s)
            .await
            .expect("seq=0 drain after unpair must succeed");
        srv.await.unwrap();
        assert_eq!(summary.revocation_seq, 0);
        assert_eq!(gw.acked.lock().unwrap().as_slice(), &["drop-fresh-1"]);
    }

    #[tokio::test]
    async fn local_mcp_backend_forwards_validated_profile_header_and_query_and_rejects_invalid() {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

        let captured: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let cap_clone = captured.clone();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            for _ in 0..2 {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = Vec::new();
                let mut tmp = [0u8; 4096];
                let header_end = loop {
                    let n = sock.read(&mut tmp).await.unwrap();
                    if n == 0 {
                        break buf.len();
                    }
                    buf.extend_from_slice(&tmp[..n]);
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        break pos + 4;
                    }
                };
                let head = String::from_utf8_lossy(&buf[..header_end]).into_owned();
                cap_clone.lock().unwrap().push(head);
                let body = r#"{"jsonrpc":"2.0","id":1,"result":{"tools":[]}}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                sock.write_all(resp.as_bytes()).await.unwrap();
            }
        });

        let backend = LocalMcpBackend {
            client: build_loopback_reqwest_client(Duration::from_secs(5)).unwrap(),
            cli_server: Some(format!("http://{addr}")),
            cli_workspace: Some("personal".to_owned()),
            cli_config: None,
            fallback_url: format!("http://{addr}"),
            fallback_token: None,
            tenant_id: "t_acme".to_owned(),
            bootstrap: None,
        };
        let authz = TrustDecision {
            allowed: true,
            effective_subject: "alice@acme.test".to_owned(),
            ..Default::default()
        };

        // 1) Valid X-Escurel-Profile header + ?profile= query forwarded (lowercased, extra query dropped).
        let mut hdrs = BTreeMap::new();
        hdrs.insert("X-Escurel-Profile".to_owned(), "  Personal ".to_owned());
        let r1 = backend
            .forward(
                McpForwardRequest {
                    workspace: "personal".to_owned(),
                    method: "POST".to_owned(),
                    path: "/w/personal/mcp?profile=KnOwLeDgE&untrusted=evil".to_owned(),
                    headers: hdrs,
                    body: br#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#.to_vec(),
                },
                &authz,
            )
            .await
            .expect("valid profile request must forward");
        assert_eq!(r1.status, 200);

        // 2) Bare path without profile stays clean /w/personal/mcp with no profile header.
        let r2 = backend
            .forward(
                McpForwardRequest {
                    workspace: "personal".to_owned(),
                    method: "POST".to_owned(),
                    path: "/w/personal/mcp".to_owned(),
                    headers: BTreeMap::new(),
                    body: br#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#.to_vec(),
                },
                &authz,
            )
            .await
            .expect("bare request must forward");
        assert_eq!(r2.status, 200);

        // 3) Invalid profile values in header or query MUST fail closed with 400 (never reach local server).
        let mut bad_hdrs = BTreeMap::new();
        bad_hdrs.insert("x-escurel-profile".to_owned(), "superadmin".to_owned());
        let bad1 = backend
            .forward(
                McpForwardRequest {
                    workspace: "personal".to_owned(),
                    method: "POST".to_owned(),
                    path: "/w/personal/mcp".to_owned(),
                    headers: bad_hdrs,
                    body: br#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#.to_vec(),
                },
                &authz,
            )
            .await
            .expect_err("invalid X-Escurel-Profile must fail closed");
        assert_eq!(bad1.0, 400);

        let bad2 = backend
            .forward(
                McpForwardRequest {
                    workspace: "personal".to_owned(),
                    method: "POST".to_owned(),
                    path: "/w/personal/mcp?profile=invalid".to_owned(),
                    headers: BTreeMap::new(),
                    body: br#"{"jsonrpc":"2.0","id":4,"method":"tools/list"}"#.to_vec(),
                },
                &authz,
            )
            .await
            .expect_err("invalid ?profile= must fail closed");
        assert_eq!(bad2.0, 400);

        srv.await.unwrap();
        let reqs = captured.lock().unwrap();
        assert_eq!(reqs.len(), 2);
        let first_line = reqs[0].lines().next().unwrap_or("");
        assert!(
            first_line.starts_with("POST /w/personal/mcp?profile=knowledge "),
            "expected validated ?profile=knowledge without untrusted params, got: {first_line}"
        );
        assert!(
            reqs[0]
                .to_ascii_lowercase()
                .contains("x-escurel-profile: personal"),
            "expected lowercased x-escurel-profile: personal header, got:\n{}",
            reqs[0]
        );
        assert!(
            reqs[1]
                .lines()
                .next()
                .unwrap_or("")
                .starts_with("POST /w/personal/mcp "),
            "bare path should stay bare"
        );
        assert!(
            !reqs[1].to_ascii_lowercase().contains("x-escurel-profile:"),
            "bare request must not synthesize x-escurel-profile"
        );
    }

    #[tokio::test]
    async fn gateway_bootstrap_enforces_per_subject_quota_and_lru_eviction() {
        let tmp = tempfile::TempDir::new().unwrap();
        let paths = GatewayPaths::new(tmp.path());
        create_dir_0700(&paths.root).unwrap();
        let node_signer = Arc::new(LocalSigner::generate().unwrap());
        let hpke = Arc::new(HpkeKeypair::generate("node-lru-1", 1).unwrap());
        let ctx = Arc::new(GatewayBootstrapContext {
            gateway_origin: "https://gateway.escurel.io".to_owned(),
            tenant_id: "t_lru".to_owned(),
            node_id: "node-lru-1".to_owned(),
            enrollment_gen: 1,
            signer: node_signer,
            hpke,
            sender_devices_path: paths.sender_devices(),
            sender_lock: Arc::new(Mutex::new(())),
            seen_nonces: Arc::new(Mutex::new(BTreeMap::new())),
            drain_notify: None,
        });

        let register_new = |sub: &str, idx: usize| -> String {
            let sk = p256::ecdsa::SigningKey::random(&mut p256::elliptic_curve::rand_core::OsRng);
            let sec1 = sk
                .verifying_key()
                .to_encoded_point(false)
                .as_bytes()
                .to_vec();
            let pub_std = base64::engine::general_purpose::STANDARD.encode(&sec1);
            let dev_id = derive_sender_device_id_from_sec1(&sec1);
            let ts = now_unix_s();
            let nonce = format!("nonce-lru-{sub}-{idx:06}")
                .replace('@', "_")
                .replace('.', "_");
            let msg = canonical_sender_bootstrap_pop_message(
                "https://gateway.escurel.io",
                "personal",
                &dev_id,
                &pub_std,
                ts,
                &nonce,
            );
            let sig = b64url_encode(&es256_sign(&sk, msg.as_bytes()));
            let authz = TrustDecision {
                allowed: true,
                effective_subject: sub.to_owned(),
                ..Default::default()
            };
            let resp = ctx
                .handle_tool_call(
                    "personal",
                    &authz,
                    serde_json::json!(idx),
                    &serde_json::json!({
                        "sender_device_id": dev_id,
                        "sender_pubkey_sec1_b64": pub_std,
                        "sender_pop_ts": ts,
                        "sender_pop_nonce": nonce,
                        "sender_pop_sig": sig,
                    }),
                )
                .expect("bootstrap call must not fail transport");
            let val: serde_json::Value = serde_json::from_slice(&resp.body).unwrap();
            assert_ne!(
                val.pointer("/result/isError"),
                Some(&serde_json::json!(true)),
                "bootstrap registration #{idx} for {sub} should succeed via LRU eviction, got: {val}"
            );
            dev_id
        };

        // 1) Bob registers 1 device first.
        let bob_dev = register_new("bob@acme.test", 0);

        // 2) Alice registers 20 devices (> per-subject cap) -> must NOT evict Bob, must evict Alice's oldest!
        let mut alice_devs = Vec::new();
        for i in 1..=20 {
            alice_devs.push(register_new("alice@acme.test", i));
        }
        let entries_after_alice = read_json_opt::<Vec<SenderDeviceEntry>>(&paths.sender_devices())
            .unwrap()
            .unwrap();
        assert!(
            entries_after_alice.iter().any(|e| e.device_id == bob_dev),
            "Alice's churn must never evict Bob's device"
        );
        let alice_count = entries_after_alice
            .iter()
            .filter(|e| e.owner_sub == "alice@acme.test")
            .count();
        assert!(
            alice_count < 20,
            "per-subject cap should evict Alice's oldest devices (got {alice_count})"
        );
        assert!(
            !entries_after_alice
                .iter()
                .any(|e| e.device_id == alice_devs[0]),
            "Alice's oldest device should have been evicted first"
        );
        assert!(
            entries_after_alice
                .iter()
                .any(|e| e.device_id == *alice_devs.last().unwrap()),
            "Alice's newest device must remain registered"
        );

        // 3) Fill across subjects past MAX_REGISTERED_SENDERS (64) -> 65th+ legitimate registration
        //    must succeed via LRU eviction rather than permanently DoSing the node!
        for subj_idx in 0..8 {
            let sub = format!("user{subj_idx}@acme.test");
            for dev_idx in 0..10 {
                let _ = register_new(&sub, 1000 + subj_idx * 100 + dev_idx);
            }
        }
        let final_entries = read_json_opt::<Vec<SenderDeviceEntry>>(&paths.sender_devices())
            .unwrap()
            .unwrap();
        assert!(
            final_entries.len() <= MAX_REGISTERED_SENDERS,
            "global cap MAX_REGISTERED_SENDERS={MAX_REGISTERED_SENDERS} must never be exceeded (got {})",
            final_entries.len()
        );
    }

    #[test]
    fn link_instance_guard_keeps_lock_file_on_disk_after_drop() {
        let tmp = tempfile::TempDir::new().unwrap();
        let pid_path = tmp.path().join("link.pid");
        let lock_path = tmp.path().join("link.lock");

        let guard1 = LinkInstanceGuard::acquire(pid_path.clone(), lock_path.clone()).unwrap();
        assert!(pid_path.exists());
        assert!(lock_path.exists());
        assert!(
            LinkInstanceGuard::acquire(pid_path.clone(), lock_path.clone()).is_err(),
            "concurrent acquire must fail while lock is held"
        );
        #[cfg(unix)]
        let ino1 = {
            use std::os::unix::fs::MetadataExt as _;
            std::fs::metadata(&lock_path).unwrap().ino()
        };

        drop(guard1);
        assert!(!pid_path.exists(), "link.pid should be removed on drop");
        assert!(
            lock_path.exists(),
            "link.lock MUST remain on disk on drop to prevent Unix flock-unlink inode races"
        );

        let guard2 = LinkInstanceGuard::acquire(pid_path.clone(), lock_path.clone()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt as _;
            let ino2 = std::fs::metadata(&lock_path).unwrap().ino();
            assert_eq!(ino1, ino2, "re-acquiring must lock the exact same inode");
        }
        drop(guard2);
    }

    #[test]
    fn prepare_sas_confirmation_requires_tty_before_claim_when_stdin_non_tty() {
        // 1) --yes or --confirm-flag does not require a TTY.
        assert!(matches!(
            prepare_sas_confirmation_source(false, true, false, || {
                Err(io::Error::new(io::ErrorKind::NotFound, "no tty"))
            })
            .unwrap(),
            SasConfirmSource::NoneNeeded
        ));

        // 2) Non-stdin interactive terminal uses stdin directly.
        assert!(matches!(
            prepare_sas_confirmation_source(true, false, true, || {
                Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    "should not be called",
                ))
            })
            .unwrap(),
            SasConfirmSource::Stdin
        ));

        // 3) --stdin piped without controlling TTY fails BEFORE claiming token.
        let err = match prepare_sas_confirmation_source(true, true, false, || {
            Err(io::Error::new(io::ErrorKind::NotFound, "ENXIO"))
        }) {
            Ok(_) => panic!("piped --stdin with no /dev/tty must fail before claim"),
            Err(e) => e,
        };
        assert!(
            err.to_string().contains("pairing code was not consumed"),
            "unexpected error: {err}"
        );

        // 4) Non-TTY controlling file (e.g., regular file returned instead of real TTY) also fails closed.
        let tmp = tempfile::NamedTempFile::new().unwrap();
        let err2 = match prepare_sas_confirmation_source(true, true, false, || {
            std::fs::File::open(tmp.path())
        }) {
            Ok(_) => panic!("regular non-TTY file must not satisfy TTY check"),
            Err(e) => e,
        };
        assert!(err2.to_string().contains("--yes"));
    }

    #[test]
    fn gateway_multi_kb_workspaces_cli_flags_and_set_workspaces_roundtrip() {
        use clap::Parser as _;
        use datazoo_link_core::CoreSigner as _;

        #[derive(clap::Parser)]
        struct Harness {
            #[command(subcommand)]
            cmd: GatewayCmd,
        }

        // 1) Comma-separated `--workspaces` alias parses identically for pair, link, and set-workspaces.
        let parsed_pair = Harness::try_parse_from([
            "gateway",
            "pair",
            "--stdin",
            "--workspaces",
            "personal,supplier-lead-times",
        ])
        .expect("parse pair --workspaces");
        match parsed_pair.cmd {
            GatewayCmd::Pair(a) => {
                assert_eq!(a.allow_workspaces, vec!["personal", "supplier-lead-times"]);
            }
            other => panic!("unexpected cmd: {other:?}"),
        }

        let parsed_link = Harness::try_parse_from([
            "gateway",
            "link",
            "--workspaces",
            "personal,supplier-lead-times",
        ])
        .expect("parse link --workspaces");
        match parsed_link.cmd {
            GatewayCmd::Link(a) => {
                assert_eq!(a.allow_workspaces, vec!["personal", "supplier-lead-times"]);
            }
            other => panic!("unexpected cmd: {other:?}"),
        }

        let parsed_set = Harness::try_parse_from([
            "gateway",
            "set-workspaces",
            "--allow-workspace",
            "personal",
            "--allow-workspace",
            "supplier-lead-times",
        ])
        .expect("parse set-workspaces repeatable");
        let set_args = match parsed_set.cmd {
            GatewayCmd::SetWorkspaces(a) => a,
            other => panic!("unexpected cmd: {other:?}"),
        };
        assert_eq!(
            set_args.allow_workspaces,
            vec!["personal", "supplier-lead-times"]
        );

        // 2) Unpaired `cmd_set_workspaces` fails closed.
        let tmp = tempfile::TempDir::new().expect("tempdir");
        let paths = GatewayPaths::new(tmp.path());
        create_dir_0700(&paths.root).expect("create gateway dir");
        assert!(
            cmd_set_workspaces(
                SetWorkspacesArgs {
                    allow_workspaces: vec!["personal".to_owned(), "supplier-lead-times".to_owned()],
                },
                &paths,
                true,
            )
            .is_err()
        );

        // 3) Paired node can update allowed_workspaces cleanly without unpairing; invalid names fail closed.
        let root_signer = datazoo_link_core::LocalSigner::generate().unwrap();
        let online_signer = datazoo_link_core::LocalSigner::generate().unwrap();
        let node_pem =
            datazoo_link_core::ec_private_pem(&datazoo_link_core::ec_generate()).unwrap();
        let enrollment = CloudEnrollment {
            gateway_origin: "https://gateway.escurel.io".to_owned(),
            link_url: "wss://gateway.escurel.io/datazoo-link/v1/link".to_owned(),
            tenant_id: "t_multi".to_owned(),
            org_name: "Multi".to_owned(),
            outpost_id: "node_multi".to_owned(),
            enrollment_gen: 1,
            account_issuer: "https://gateway.escurel.io".to_owned(),
            owner_sub: "u_owner".to_owned(),
            outpost_privkey_pem: node_pem,
            trust_bundle: datazoo_link_core::TrustBundle {
                issuer: "https://gateway.escurel.io".to_owned(),
                tenant_id: "t_multi".to_owned(),
                bundle_version: 1,
                issued_at: 1_700_000_000,
                not_after: 1_900_000_000,
                root_keys: root_signer.public_keys(),
                keys: online_signer.public_keys(),
                revoked_kids: vec![],
            },
            active: true,
        };
        FileEnrollmentStore::new(paths.enrollment(), false)
            .save_atomic(&enrollment)
            .expect("save enrollment");
        let initial_cfg = GatewayConfigFile {
            allowed_workspaces: vec!["personal".to_owned()],
            approval_mode: CliApprovalMode::SoloConfirm,
            ca_bundle_path: None,
            proxy_url: None,
            hpke_enc_kid: Some("kid-1".to_owned()),
            hpke_public_key_b64url: Some("pk-1".to_owned()),
            hpke_alg: Some("hpke-v1".to_owned()),
            allow_insecure_loopback: false,
            last_connected_unix: Some(1_700_000_123),
            last_drain_unix: None,
        };
        write_json_0600(&paths.config(), &initial_cfg).unwrap();

        assert!(
            cmd_set_workspaces(
                SetWorkspacesArgs {
                    allow_workspaces: vec!["personal".to_owned(), "../evil".to_owned()],
                },
                &paths,
                true,
            )
            .is_err(),
            "path traversal workspace name must be rejected"
        );

        cmd_set_workspaces(set_args, &paths, true).expect("set-workspaces succeeds");
        let reloaded = read_json_opt::<GatewayConfigFile>(&paths.config())
            .unwrap()
            .unwrap();
        assert_eq!(
            reloaded.allowed_workspaces,
            vec!["personal".to_owned(), "supplier-lead-times".to_owned()]
        );
        // Must preserve existing HPKE / metadata fields!
        assert_eq!(reloaded.hpke_enc_kid.as_deref(), Some("kid-1"));
        assert_eq!(reloaded.last_connected_unix, Some(1_700_000_123));

        // `resolve_link_workspaces` uses persisted multi-KB list when CLI flags omitted,
        // and honors explicit `--workspaces` override when supplied.
        assert_eq!(
            resolve_link_workspaces(&[], None, &reloaded, None).unwrap(),
            vec!["personal".to_owned(), "supplier-lead-times".to_owned()]
        );
        assert_eq!(
            resolve_link_workspaces(&["supplier-lead-times".to_owned()], None, &reloaded, None)
                .unwrap(),
            vec!["supplier-lead-times".to_owned()]
        );
    }
}
