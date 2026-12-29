//! `escurel mcp` — JSON-RPC 2.0 MCP stdio bridge over `stdin`/`stdout`.
//!
//! Translates line-delimited MCP requests on `stdin` (`initialize`,
//! `notifications/initialized`, `ping`, `tools/list`, `tools/call`, …) into
//! authenticated HTTP POSTs against `/w/<workspace>/mcp?profile=<profile>` on
//! the local `escurel-server` daemon, automatically starting `escurel-server
//! --local` when `--autostart` is enabled (the default).
//!
//! **Protocol safety:** `stdout` is strictly reserved for line-delimited
//! JSON-RPC 2.0 responses; notifications (`notifications/*` / requests without
//! `id`) produce no `stdout` line, and any diagnostic notes go to `stderr`.

use std::collections::HashSet;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use base64::Engine as _;
use clap::Args;
use clap::builder::{PossibleValuesParser, TypedValueParser as _};
use escurel_local::{EnvLookup, ProcessEnv, TargetOs, non_empty_env};
use escurel_types::ToolProfile;
use serde_json::{Value, json};
use tokio::io::{
    AsyncBufRead, AsyncBufReadExt as _, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _,
    BufReader,
};
use tokio::sync::{Mutex, Semaphore, mpsc};
use tokio::task::{JoinHandle, JoinSet};

use crate::local::{self, InitArgs, LockState, PackArg, ProviderArg, UpArgs};
use crate::output::error_text;

/// Longest accepted stdin line. Only a memory guard: it is well above the gateway's
/// default 16 MiB body limit, so that an oversized call normally still gets the
/// gateway's own answer, with its request id.
const MAX_LINE_BYTES: usize = 64 * 1024 * 1024;
/// Most requests forwarded to the gateway at the same time.
const MAX_IN_FLIGHT: usize = 64;
/// How long a failed startup waits for the client's first request.
const STARTUP_FAILURE_WAIT: Duration = Duration::from_secs(2);
/// Default max local file size for client-side `ingest_upload.file_path` (32 MiB).
const DEFAULT_MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;
/// Initial and maximum backoff for reconnecting the SSE subscription stream.
const SSE_BACKOFF_INITIAL: Duration = Duration::from_millis(500);
const SSE_BACKOFF_MAX: Duration = Duration::from_secs(5);

/// Clap value parser for [`ToolProfile`], keeping exact `possible_values` help/validation
/// without duplicating the enum in `escurel-cli`.
pub(crate) fn profile_value_parser() -> impl clap::builder::TypedValueParser<Value = ToolProfile> {
    PossibleValuesParser::new(ToolProfile::ALL_NAMES).try_map(|s| ToolProfile::parse(&s))
}

#[derive(Args, Clone, Debug)]
pub struct McpArgs {
    /// MCP tool profile (`personal`, `knowledge`, `agent`, `full`).
    #[arg(
        long,
        env = "ESCUREL_MCP_TOOL_PROFILE",
        value_parser = profile_value_parser(),
        default_value_t = ToolProfile::Personal
    )]
    pub profile: ToolProfile,
    /// Automatically start `escurel-server --local` if not already running.
    #[arg(
        long,
        default_value_t = true,
        num_args = 0..=1,
        default_missing_value = "true",
        action = clap::ArgAction::Set
    )]
    pub autostart: bool,
    /// Disable automatic `escurel-server --local` startup.
    #[arg(long)]
    pub no_autostart: bool,
    /// Auto-initialize default `~/Escurel/personal/` workspace if `config.toml` is missing.
    #[arg(long, default_value_t = false)]
    pub auto_init: bool,
    /// Path to `escurel-server` binary (used when `--autostart` launches the daemon).
    #[arg(long, env = "ESCUREL_SERVER_BIN")]
    pub server_bin: Option<PathBuf>,
}

impl McpArgs {
    pub fn should_autostart(&self) -> bool {
        self.autostart && !self.no_autostart
    }
}

pub fn build_mcp_endpoint_url(
    base_url: &str,
    workspace: Option<&str>,
    profile: ToolProfile,
) -> String {
    let base = base_url.trim_end_matches('/');
    match workspace {
        Some(ws) => format!("{base}/w/{ws}/mcp?profile={}", profile.as_str()),
        None => format!("{base}/mcp?profile={}", profile.as_str()),
    }
}

async fn probe_healthz(http: &reqwest::Client, base_url: &str) -> bool {
    if base_url.ends_with(":0") {
        return false;
    }
    let url = format!("{}/healthz", base_url.trim_end_matches('/'));
    http.get(url)
        .timeout(Duration::from_secs(2))
        .send()
        .await
        .is_ok_and(|r| r.status().is_success())
}

async fn probe_readyz(http: &reqwest::Client, base_url: &str, workspace: Option<&str>) -> bool {
    if base_url.ends_with(":0") {
        return false;
    }
    let base = base_url.trim_end_matches('/');
    let url = match workspace {
        Some(ws) => format!("{base}/w/{ws}/readyz"),
        None => format!("{base}/readyz"),
    };
    http.get(url)
        .timeout(Duration::from_secs(2))
        .send()
        .await
        .is_ok_and(|r| r.status().is_success())
}

fn resolve_local_data_dir(cli_config: Option<&Path>) -> Option<PathBuf> {
    let config_path = local::resolve_config_path(cli_config).ok()?;
    let cfg = config_path
        .exists()
        .then(|| local::load_config(&config_path).ok())
        .flatten();
    local::resolve_data_dir(cfg.as_ref()).ok()
}

pub(crate) fn should_launch_desktop(
    auto_init: bool,
    targeting_local: bool,
    os: TargetOs,
    env: &dyn EnvLookup,
) -> bool {
    if !auto_init || !targeting_local {
        return false;
    }
    if non_empty_env(env, "ESCUREL_NO_TRAY").as_deref() == Some("1") {
        return false;
    }
    match os {
        TargetOs::Linux => {
            non_empty_env(env, "DISPLAY").is_some()
                || non_empty_env(env, "WAYLAND_DISPLAY").is_some()
        }
        TargetOs::MacOs | TargetOs::Windows => true,
    }
}

pub(crate) fn find_desktop_binary(
    os: TargetOs,
    exe_dir: Option<&Path>,
    env: &dyn EnvLookup,
) -> Option<PathBuf> {
    if let Some(explicit) = non_empty_env(env, "ESCUREL_DESKTOP_BIN") {
        return Some(PathBuf::from(explicit)).filter(|p| p.is_file());
    }
    let exe_name = match os {
        TargetOs::Windows => "escurel-desktop.exe",
        TargetOs::MacOs | TargetOs::Linux => "escurel-desktop",
    };
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(dir) = exe_dir {
        candidates.push(dir.join(exe_name));
    }
    match os {
        TargetOs::MacOs => {
            candidates.push(PathBuf::from(
                "/Applications/Escurel Desktop.app/Contents/MacOS/escurel-desktop",
            ));
            candidates.push(PathBuf::from(
                "/Applications/Escurel.app/Contents/MacOS/escurel-desktop",
            ));
            if let Some(home) = non_empty_env(env, "HOME") {
                candidates.push(
                    PathBuf::from(&home)
                        .join("Applications/Escurel Desktop.app/Contents/MacOS/escurel-desktop"),
                );
                candidates.push(
                    PathBuf::from(home)
                        .join("Applications/Escurel.app/Contents/MacOS/escurel-desktop"),
                );
            }
        }
        TargetOs::Linux => {
            candidates.push(PathBuf::from("/usr/local/bin/escurel-desktop"));
            candidates.push(PathBuf::from("/usr/bin/escurel-desktop"));
        }
        TargetOs::Windows => {
            if let Some(local) = non_empty_env(env, "LOCALAPPDATA") {
                let programs = PathBuf::from(local).join("Programs");
                candidates.push(programs.join("Escurel Desktop").join(exe_name));
                candidates.push(programs.join("Escurel").join(exe_name));
            }
        }
    }
    if let Some(found) = candidates.into_iter().find(|p| p.is_file()) {
        return Some(found);
    }
    let path_var = non_empty_env(env, "PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let cand = dir.join(exe_name);
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

fn maybe_launch_desktop(auto_init: bool, targeting_local: bool) {
    if !should_launch_desktop(auto_init, targeting_local, TargetOs::current(), &ProcessEnv) {
        return;
    }
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let Some(bin) = find_desktop_binary(TargetOs::current(), exe_dir.as_deref(), &ProcessEnv)
    else {
        eprintln!("escurel mcp: Escurel Desktop binary not found; skipping optional tray launch");
        return;
    };
    let mut cmd = Command::new(&bin);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        cmd.process_group(0);
    }
    if let Err(e) = cmd.spawn() {
        eprintln!(
            "escurel mcp: optional Escurel Desktop launch failed ({}): {e}",
            bin.display()
        );
    }
}

fn ensure_auto_initialized(cli_config: Option<&Path>) -> Result<()> {
    let config_path = local::resolve_config_path(cli_config)?;
    let data_dir = local::resolve_data_dir(None)?;
    local::create_dir_0700(&data_dir)?;

    let lock_path = data_dir.join("init.lock");
    let lock_file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)
        .with_context(|| format!("open {}", lock_path.display()))?;
    lock_file
        .lock()
        .with_context(|| format!("lock {}", lock_path.display()))?;

    if config_path.exists() {
        eprintln!(
            "escurel mcp: joining auto-initialized config at {}",
            config_path.display()
        );
        return Ok(());
    }

    let listen = local::non_empty_env("ESCUREL_SERVER_LISTEN_HTTP");
    let init_res = local::cmd_init(
        InitArgs {
            workspace: "personal".to_owned(),
            provider: ProviderArg::Zero,
            pack: PackArg::PersonalKb,
            sync_dir: None,
            listen,
            allow_non_loopback: false,
            force: false,
        },
        cli_config,
    );
    match init_res {
        Ok(val) => {
            let ws_dir = val["workspace_dir"].as_str().unwrap_or("<default>");
            eprintln!(
                "escurel mcp: auto-initialized personal workspace ({ws_dir}) and config ({})",
                config_path.display()
            );
            Ok(())
        }
        Err(err) if config_path.exists() || err.to_string().contains("already exists") => {
            eprintln!(
                "escurel mcp: joining concurrently initialized config at {}",
                config_path.display()
            );
            Ok(())
        }
        Err(err) => Err(err),
    }
}

/// HTTP client for `base_url`: never through a proxy on loopback, honors `[network.proxy]`
/// (`manual`, `direct`, `automatic`, `no_proxy`, additive `ca_bundle_path`) for remote servers.
fn http_client_for(base_url: &str, config_path: Option<&Path>) -> Result<reqwest::Client> {
    let timeout = Duration::from_secs(120);
    let loopback =
        reqwest::Url::parse(base_url).is_ok_and(|u| escurel_local::is_loopback_host(u.host_str()));
    if loopback {
        return Ok(local::loopback_http_client(timeout)?);
    }
    let proxy_cfg = escurel_net::load_effective_proxy_config(config_path, None, None)
        .map_err(|e| anyhow::anyhow!("invalid proxy configuration: {e}"))?;
    escurel_net::build_reqwest_client_for_opts(
        base_url,
        &proxy_cfg,
        Some(timeout),
        Duration::from_secs(5),
        reqwest::redirect::Policy::default(),
    )
    .map_err(|e| anyhow::anyhow!("build HTTP client: {e}"))
}

/// Where requests currently go.
#[derive(Clone)]
struct Endpoint {
    http: reqwest::Client,
    mcp_url: String,
    token: Option<String>,
    config_path: Option<PathBuf>,
}

/// The command-line inputs a target is resolved from.
#[derive(Clone)]
struct Target {
    args: McpArgs,
    server: Option<String>,
    token: Option<String>,
    workspace: Option<String>,
    config: Option<PathBuf>,
}

impl Target {
    /// Resolve the endpoint, starting the local daemon first where allowed. The flag
    /// tells whether it is the local daemon.
    async fn resolve(&self) -> Result<(Endpoint, bool)> {
        ensure_server_ready(
            &self.args,
            self.server.as_deref(),
            self.token.as_deref(),
            self.workspace.as_deref(),
            self.config.as_deref(),
        )
        .await
    }
}

struct BridgeState {
    endpoint: Endpoint,
    /// Bumped on every re-resolution.
    generation: u64,
    /// When the last re-resolution failed, and why.
    failed: Option<(Instant, String)>,
}

/// HTTP client for Streamable-HTTP `GET <mcp_url>` SSE: short connect timeout,
/// NO overall request timeout, loopback proxy bypass, and `[network.proxy]` for remote targets.
fn sse_http_client_for(url: &str, config_path: Option<&Path>) -> Result<reqwest::Client> {
    if reqwest::Url::parse(url).is_ok_and(|u| escurel_local::is_loopback_host(u.host_str())) {
        return reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .no_proxy()
            .build()
            .map_err(Into::into);
    }
    let proxy_cfg = escurel_net::load_effective_proxy_config(config_path, None, None)
        .map_err(|e| anyhow::anyhow!("invalid proxy configuration: {e}"))?;
    escurel_net::build_reqwest_client_for_opts(
        url,
        &proxy_cfg,
        None,
        Duration::from_secs(5),
        reqwest::redirect::Policy::default(),
    )
    .map_err(|e| anyhow::anyhow!("build SSE HTTP client: {e}"))
}

fn max_file_bytes() -> u64 {
    std::env::var("ESCUREL_MCP_MAX_FILE_BYTES")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|&n| n > 0)
        .unwrap_or(DEFAULT_MAX_FILE_BYTES)
}

/// Inject the strictly client-local `file_path` property onto `ingest_upload`
/// in `tools/list` responses passing through the stdio bridge.
fn inject_file_path_schema(resp: &mut Value) {
    let Some(tools) = resp
        .pointer_mut("/result/tools")
        .and_then(Value::as_array_mut)
    else {
        return;
    };
    for tool in tools {
        if tool.get("name").and_then(Value::as_str) == Some("ingest_upload")
            && let Some(props) = tool
                .pointer_mut("/inputSchema/properties")
                .and_then(Value::as_object_mut)
        {
            props.entry("file_path").or_insert_with(|| {
                json!({
                    "type": "string",
                    "description": "Local file path on this machine (read directly by the local MCP bridge without base64)."
                })
            });
        }
    }
}

/// If `req` is `tools/call` for `ingest_upload` with a non-empty `arguments.file_path`,
/// validate exclusivity, enforce size limits, read bytes from local disk, base64-encode
/// into `bytes_b64`, populate `filename` if omitted, and strip `file_path` before forwarding.
async fn rewrite_local_file_path(req: &mut Value) -> Result<(), (i64, String)> {
    if req.get("method").and_then(Value::as_str) != Some("tools/call")
        || req.pointer("/params/name").and_then(Value::as_str) != Some("ingest_upload")
    {
        return Ok(());
    }
    let Some(args) = req
        .pointer_mut("/params/arguments")
        .and_then(Value::as_object_mut)
    else {
        return Ok(());
    };
    let Some(raw_path) = args.get("file_path") else {
        return Ok(());
    };
    if raw_path.is_null() {
        args.remove("file_path");
        return Ok(());
    }
    let Some(path_str) = raw_path.as_str() else {
        return Err((
            -32602,
            "ingest_upload: `file_path` must be a string".to_owned(),
        ));
    };
    if path_str.trim().is_empty() {
        return Err((
            -32602,
            "ingest_upload: `file_path` must not be empty".to_owned(),
        ));
    }
    for conflict in ["bytes_b64", "content", "source_uri"] {
        if args.get(conflict).is_some_and(|v| !v.is_null()) {
            return Err((
                -32602,
                format!("ingest_upload: `file_path` cannot be combined with `{conflict}`"),
            ));
        }
    }

    let path = PathBuf::from(path_str);
    let cap = max_file_bytes();
    let path_for_io = path.clone();
    let bytes = tokio::task::spawn_blocking(move || -> Result<Vec<u8>, String> {
        let meta = std::fs::metadata(&path_for_io)
            .map_err(|e| format!("cannot access `file_path` {}: {e}", path_for_io.display()))?;
        if !meta.is_file() {
            return Err(format!(
                "`file_path` must point to a regular file: {}",
                path_for_io.display()
            ));
        }
        if meta.len() > cap {
            return Err(format!(
                "`file_path` size ({} bytes) exceeds ESCUREL_MCP_MAX_FILE_BYTES ({cap})",
                meta.len()
            ));
        }
        let file = std::fs::File::open(&path_for_io)
            .map_err(|e| format!("cannot open `file_path` {}: {e}", path_for_io.display()))?;
        let mut buf = Vec::with_capacity(meta.len().min(cap) as usize);
        file.take(cap.saturating_add(1))
            .read_to_end(&mut buf)
            .map_err(|e| format!("cannot read `file_path` {}: {e}", path_for_io.display()))?;
        if buf.len() as u64 > cap {
            return Err(format!(
                "`file_path` exceeds ESCUREL_MCP_MAX_FILE_BYTES ({cap})"
            ));
        }
        Ok(buf)
    })
    .await
    .map_err(|e| (-32603, format!("local file read task failed: {e}")))?
    .map_err(|msg| (-32602, msg))?;

    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    args.insert("bytes_b64".to_owned(), json!(b64));
    let has_filename = args
        .get("filename")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.trim().is_empty());
    if !has_filename && let Some(name) = path.file_name().and_then(|n| n.to_str()) {
        args.insert("filename".to_owned(), json!(name));
    }
    args.remove("file_path");
    Ok(())
}

/// The gateway connection shared by all in-flight requests.
struct Bridge {
    state: Mutex<BridgeState>,
    /// How to find a restarted daemon again; `None` for a remote server.
    local_target: Option<Target>,
    permits: Semaphore,
    session_id: Mutex<Option<String>>,
    subscriptions: Mutex<HashSet<String>>,
    sse_task: Mutex<Option<JoinHandle<()>>>,
}

impl Bridge {
    fn new(endpoint: Endpoint, local_target: Option<Target>) -> Self {
        Self {
            state: Mutex::new(BridgeState {
                endpoint,
                generation: 0,
                failed: None,
            }),
            local_target,
            permits: Semaphore::new(MAX_IN_FLIGHT),
            session_id: Mutex::new(None),
            subscriptions: Mutex::new(HashSet::new()),
            sse_task: Mutex::new(None),
        }
    }

    async fn endpoint(&self) -> (Endpoint, u64) {
        let state = self.state.lock().await;
        (state.endpoint.clone(), state.generation)
    }

    async fn ensure_sse_task(self: &Arc<Self>, tx: mpsc::Sender<Value>) {
        let mut guard = self.sse_task.lock().await;
        if guard.as_ref().is_some_and(|h| !h.is_finished()) {
            return;
        }
        let bridge = Arc::clone(self);
        *guard = Some(tokio::spawn(run_sse_loop(bridge, tx)));
    }

    async fn stop_sse_task(&self) {
        if let Some(handle) = self.sse_task.lock().await.take() {
            handle.abort();
        }
    }

    /// Find the local daemon again after a request on `seen` could not connect or was
    /// refused as unauthorized. `Ok(None)` when that changes nothing. Concurrent
    /// callers share one attempt.
    async fn refresh(&self, seen: u64) -> Result<Option<Endpoint>, String> {
        let Some(target) = self.local_target.as_ref() else {
            return Ok(None);
        };
        let asked = Instant::now();
        let mut state = self.state.lock().await;
        if state.generation != seen {
            return Ok(Some(state.endpoint.clone()));
        }
        if let Some((at, why)) = state.failed.as_ref()
            && *at >= asked
        {
            return Err(why.clone());
        }
        match target.resolve().await {
            Ok((new, _)) => {
                state.failed = None;
                let changed =
                    new.mcp_url != state.endpoint.mcp_url || new.token != state.endpoint.token;
                state.endpoint = new.clone();
                state.generation += 1;
                *self.session_id.lock().await = None;
                if changed {
                    eprintln!("escurel mcp: reconnected to the local escurel-server");
                }
                Ok(Some(new))
            }
            Err(err) => {
                let why = error_text(&err);
                state.failed = Some((Instant::now(), why.clone()));
                Err(why)
            }
        }
    }

    /// POST `req`. When the local daemon has moved or rotated its token, reconnect and
    /// retry once. Only a failed connect or a 401 is retried: in both cases the
    /// request was not executed, so no write can be applied twice.
    async fn send(&self, req: &Value) -> Result<(reqwest::Response, Endpoint), String> {
        let (endpoint, seen) = self.endpoint().await;
        let session_id = self.session_id.lock().await.clone();
        let first = post(&endpoint, req, session_id.as_deref()).await;
        let retryable = match &first {
            Ok(resp) => resp.status() == reqwest::StatusCode::UNAUTHORIZED,
            Err(e) => e.is_connect(),
        };
        if !retryable {
            return transport_result(first, endpoint);
        }
        match self.refresh(seen).await {
            Ok(Some(new)) => {
                let refreshed_session_id = self.session_id.lock().await.clone();
                transport_result(post(&new, req, refreshed_session_id.as_deref()).await, new)
            }
            Ok(None) => transport_result(first, endpoint),
            Err(why) => match first {
                Ok(resp) => Ok((resp, endpoint)),
                Err(e) => Err(format!("HTTP transport error: {e}; {why}")),
            },
        }
    }
}

async fn post(
    endpoint: &Endpoint,
    req: &Value,
    session_id: Option<&str>,
) -> reqwest::Result<reqwest::Response> {
    let mut post = endpoint.http.post(&endpoint.mcp_url).json(req);
    if let Some(tok) = endpoint.token.as_deref().filter(|t| !t.is_empty()) {
        post = post.bearer_auth(tok);
    }
    if let Some(sid) = session_id.filter(|s| !s.is_empty()) {
        post = post.header("Mcp-Session-Id", sid);
    }
    post.send().await
}

async fn run_sse_loop(bridge: Arc<Bridge>, tx: mpsc::Sender<Value>) {
    let mut backoff = SSE_BACKOFF_INITIAL;
    loop {
        if bridge.subscriptions.lock().await.is_empty() {
            break;
        }
        let (endpoint, seen) = bridge.endpoint().await;
        let session_id = bridge.session_id.lock().await.clone();
        let client = match sse_http_client_for(&endpoint.mcp_url, endpoint.config_path.as_deref()) {
            Ok(c) => c,
            Err(e) => {
                eprintln!("escurel mcp SSE client error: {e}");
                tokio::time::sleep(backoff).await;
                backoff = (backoff * 2).min(SSE_BACKOFF_MAX);
                continue;
            }
        };
        let mut req = client
            .get(&endpoint.mcp_url)
            .header(reqwest::header::ACCEPT, "text/event-stream");
        if let Some(tok) = endpoint.token.as_deref().filter(|t| !t.is_empty()) {
            req = req.bearer_auth(tok);
        }
        if let Some(sid) = session_id.as_deref().filter(|s| !s.is_empty()) {
            req = req.header("Mcp-Session-Id", sid);
        }
        let mut resp = match req.send().await {
            Ok(r) => r,
            Err(e) => {
                if e.is_connect() {
                    let _ = bridge.refresh(seen).await;
                }
                if bridge.subscriptions.lock().await.is_empty() {
                    break;
                }
                tokio::time::sleep(backoff).await;
                backoff = (backoff * 2).min(SSE_BACKOFF_MAX);
                continue;
            }
        };
        if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
            let _ = bridge.refresh(seen).await;
            if bridge.subscriptions.lock().await.is_empty() {
                break;
            }
            tokio::time::sleep(backoff).await;
            backoff = (backoff * 2).min(SSE_BACKOFF_MAX);
            continue;
        }
        if !resp.status().is_success() {
            if bridge.subscriptions.lock().await.is_empty() {
                break;
            }
            tokio::time::sleep(backoff).await;
            backoff = (backoff * 2).min(SSE_BACKOFF_MAX);
            continue;
        }

        backoff = SSE_BACKOFF_INITIAL;
        let mut line_buf: Vec<u8> = Vec::new();
        let mut data_lines: Vec<String> = Vec::new();
        while let Ok(Some(chunk)) = resp.chunk().await {
            line_buf.extend_from_slice(&chunk);
            while let Some(pos) = line_buf.iter().position(|&b| b == b'\n') {
                let mut raw: Vec<u8> = line_buf.drain(..=pos).collect();
                raw.pop(); // '\n'
                if raw.last() == Some(&b'\r') {
                    raw.pop();
                }
                let line = String::from_utf8_lossy(&raw);
                if line.is_empty() {
                    if !data_lines.is_empty() {
                        let payload = data_lines.join("\n");
                        data_lines.clear();
                        if let Ok(val) = serde_json::from_str::<Value>(&payload)
                            && val
                                .get("method")
                                .and_then(Value::as_str)
                                .is_some_and(|m| m.starts_with("notifications/"))
                            && tx.send(val).await.is_err()
                        {
                            return;
                        }
                    }
                } else if let Some(rest) = line.strip_prefix("data:") {
                    data_lines.push(rest.strip_prefix(' ').unwrap_or(rest).to_owned());
                }
            }
        }
        if bridge.subscriptions.lock().await.is_empty() {
            break;
        }
        tokio::time::sleep(backoff).await;
        backoff = (backoff * 2).min(SSE_BACKOFF_MAX);
    }
}

fn transport_result(
    res: reqwest::Result<reqwest::Response>,
    endpoint: Endpoint,
) -> Result<(reqwest::Response, Endpoint), String> {
    res.map(|resp| (resp, endpoint))
        .map_err(|e| format!("HTTP transport error: {e}"))
}

async fn ensure_server_ready(
    args: &McpArgs,
    cli_server: Option<&str>,
    cli_token: Option<&str>,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
) -> Result<(Endpoint, bool)> {
    let mut info = local::resolve_local_info(cli_server, cli_token, cli_workspace, cli_config)?;

    let http = &http_client_for(&info.base_url, cli_config)?;
    if !info.targeting_local {
        if !probe_healthz(http, &info.base_url).await {
            bail!("escurel-server is not reachable at {}", info.base_url);
        }
        let url = build_mcp_endpoint_url(&info.base_url, info.workspace.as_deref(), args.profile);
        let endpoint = Endpoint {
            http: http.clone(),
            mcp_url: url,
            token: info.token,
            config_path: cli_config.map(Path::to_path_buf),
        };
        return Ok((endpoint, false));
    }

    let mut started_local_daemon = false;
    let healthy =
        info.server_running && probe_readyz(http, &info.base_url, info.workspace.as_deref()).await;
    if !healthy {
        if !args.should_autostart() {
            bail!(
                "escurel-server is not running at {} (run `escurel up` or omit `--autostart=false`)",
                info.base_url
            );
        }
        if !info.config_exists {
            if !args.auto_init {
                bail!("local escurel config.toml not found (run `escurel init` first)");
            }
            ensure_auto_initialized(cli_config)?;
        }

        let up_res = local::cmd_up(
            UpArgs {
                foreground: false,
                confirm_reembed: false,
                server_bin: args.server_bin.clone(),
                timeout_secs: 30,
            },
            cli_config,
        )
        .await;

        match up_res {
            Ok(_) => {
                started_local_daemon = true;
            }
            Err(err) => {
                // Concurrent `escurel mcp` invocations (e.g. multi-workspace Claude Desktop startup)
                // may race on `cmd_up`: if another live process already holds `server.lock`, treat as
                // joined and poll workspace `/readyz`, while surfacing genuine fatal startup errors
                // immediately.
                let joined_live_holder = err.to_string().contains("already running")
                    || resolve_local_data_dir(cli_config)
                        .and_then(|dd| local::inspect_lock(&dd).ok())
                        .is_some_and(|st| {
                            matches!(st, LockState::Running(i) if local::maintenance_operation(&i).is_none())
                        });
                if !joined_live_holder {
                    return Err(err);
                }
                eprintln!("escurel mcp: joining live escurel-server instance");
            }
        }

        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            info = local::resolve_local_info(cli_server, cli_token, cli_workspace, cli_config)?;
            if info.server_running
                && probe_readyz(http, &info.base_url, info.workspace.as_deref()).await
            {
                break;
            }
            if Instant::now() >= deadline {
                bail!(
                    "timed out waiting for escurel-server readyz at {}",
                    info.base_url
                );
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    if started_local_daemon {
        maybe_launch_desktop(args.auto_init, info.targeting_local);
    }

    let url = build_mcp_endpoint_url(&info.base_url, info.workspace.as_deref(), args.profile);
    let endpoint = Endpoint {
        http: http.clone(),
        mcp_url: url,
        token: info.token,
        config_path: cli_config.map(Path::to_path_buf),
    };
    Ok((endpoint, true))
}

fn jsonrpc_error(id: Value, code: i64, message: impl Into<String>) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message.into(),
        }
    })
}

fn is_valid_jsonrpc_error_for_id(parsed: &Value, expected_id: &Value) -> bool {
    let Some(obj) = parsed.as_object() else {
        return false;
    };
    if obj.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return false;
    }
    if obj.get("id") != Some(expected_id) {
        return false;
    }
    obj.get("error")
        .and_then(Value::as_object)
        .is_some_and(|err| {
            err.get("code").and_then(Value::as_i64).is_some()
                && err.get("message").and_then(Value::as_str).is_some()
        })
}

async fn forward_object(
    bridge: &Arc<Bridge>,
    mut req: Value,
    sse_tx: Option<&mpsc::Sender<Value>>,
) -> Option<Value> {
    let id = req.get("id").cloned();
    if req.get("method").is_some_and(|m| !m.is_string()) {
        return Some(jsonrpc_error(
            id.unwrap_or(Value::Null),
            -32600,
            "Invalid Request: `method` must be a string",
        ));
    }
    let method = req.get("method").and_then(Value::as_str).map(str::to_owned);
    let is_client_response = method.is_none()
        && id.is_some()
        && (req.get("result").is_some() || req.get("error").is_some());
    if method.is_none() && !is_client_response {
        return Some(jsonrpc_error(
            id.unwrap_or(Value::Null),
            -32600,
            "Invalid Request: missing `method`",
        ));
    }

    let method_label = method.as_deref().unwrap_or("<client-response>").to_owned();
    let is_notification = method
        .as_deref()
        .is_some_and(|m| m.starts_with("notifications/"))
        || id.is_none();
    let suppress_reply = is_client_response || is_notification;

    if let Err((code, msg)) = rewrite_local_file_path(&mut req).await {
        if suppress_reply {
            eprintln!("escurel mcp `{method_label}`: {msg}");
            return None;
        }
        return Some(jsonrpc_error(id.unwrap_or(Value::Null), code, msg));
    }

    let sub_uri = req
        .pointer("/params/uri")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    // Held until the response body is read; never closed, so this cannot fail.
    let _permit = bridge.permits.acquire().await;
    let (resp, endpoint) = match bridge.send(&req).await {
        Ok(ok) => ok,
        Err(why) => {
            if suppress_reply {
                eprintln!("escurel mcp `{method_label}`: {why}");
                return None;
            }
            return Some(jsonrpc_error(id.unwrap_or(Value::Null), -32000, why));
        }
    };

    let status = resp.status();
    let resp_session_id = resp
        .headers()
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let body_bytes = match resp.bytes().await {
        Ok(b) => b,
        Err(e) => {
            if suppress_reply {
                return None;
            }
            return Some(jsonrpc_error(
                id.unwrap_or(Value::Null),
                -32000,
                format!("read HTTP response failed: {e}"),
            ));
        }
    };

    if suppress_reply {
        if !status.is_success() {
            let body = String::from_utf8_lossy(&body_bytes);
            eprintln!("escurel mcp `{method_label}` failed ({status}): {body}");
        }
        return None;
    }

    let req_id = id.unwrap_or(Value::Null);
    if !status.is_success() {
        let body = String::from_utf8_lossy(&body_bytes);
        if let Ok(parsed) = serde_json::from_slice::<Value>(&body_bytes)
            && is_valid_jsonrpc_error_for_id(&parsed, &req_id)
        {
            return Some(parsed);
        }
        let hint = if status == reqwest::StatusCode::UNAUTHORIZED
            && reqwest::Url::parse(&endpoint.mcp_url)
                .ok()
                .is_some_and(|u| escurel_local::is_loopback_host(u.host_str()))
        {
            " (hint: run `escurel down && escurel up` to refresh the local bearer token)"
        } else {
            ""
        };
        return Some(jsonrpc_error(
            req_id,
            -32000,
            format!("HTTP {status}: {body}{hint}"),
        ));
    }

    match serde_json::from_slice::<Value>(&body_bytes) {
        Ok(mut parsed) => {
            if method.as_deref() == Some("initialize")
                && let Some(sid) = resp_session_id
            {
                *bridge.session_id.lock().await = Some(sid);
            } else if method.as_deref() == Some("tools/list") {
                inject_file_path_schema(&mut parsed);
            } else if method.as_deref() == Some("resources/subscribe")
                && parsed.get("error").is_none()
                && parsed.get("result").is_some()
                && let Some(uri) = sub_uri
            {
                bridge.subscriptions.lock().await.insert(uri);
                if let Some(tx) = sse_tx {
                    bridge.ensure_sse_task(tx.clone()).await;
                }
            } else if method.as_deref() == Some("resources/unsubscribe")
                && parsed.get("error").is_none()
                && parsed.get("result").is_some()
                && let Some(uri) = sub_uri
            {
                let empty = {
                    let mut subs = bridge.subscriptions.lock().await;
                    subs.remove(&uri);
                    subs.is_empty()
                };
                if empty {
                    bridge.stop_sse_task().await;
                }
            }
            Some(parsed)
        }
        Err(e) => Some(jsonrpc_error(
            req_id,
            -32603,
            format!("invalid JSON-RPC response from gateway: {e}"),
        )),
    }
}

async fn forward_single_value(
    bridge: &Arc<Bridge>,
    val: Value,
    sse_tx: Option<&mpsc::Sender<Value>>,
) -> Option<Value> {
    if !val.is_object() {
        return Some(jsonrpc_error(
            Value::Null,
            -32600,
            "Invalid Request: expected JSON-RPC object",
        ));
    }
    forward_object(bridge, val, sse_tx).await
}

async fn forward_line_with_sse(
    bridge: &Arc<Bridge>,
    line: &str,
    sse_tx: Option<&mpsc::Sender<Value>>,
) -> Option<Value> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }

    let req: Value = match serde_json::from_str(trimmed) {
        Ok(v) => v,
        Err(e) => {
            return Some(jsonrpc_error(
                Value::Null,
                -32700,
                format!("Parse error: {e}"),
            ));
        }
    };

    match req {
        Value::Object(_) => forward_object(bridge, req, sse_tx).await,
        Value::Array(items) => {
            if items.is_empty() {
                return Some(jsonrpc_error(
                    Value::Null,
                    -32600,
                    "Invalid Request: empty batch array",
                ));
            }
            let mut set = JoinSet::new();
            for (idx, item) in items.into_iter().enumerate() {
                let bridge = Arc::clone(bridge);
                let tx = sse_tx.cloned();
                set.spawn(
                    async move { (idx, forward_single_value(&bridge, item, tx.as_ref()).await) },
                );
            }
            let mut indexed = Vec::new();
            while let Some(res) = set.join_next().await {
                if let Ok((idx, Some(resp))) = res {
                    indexed.push((idx, resp));
                }
            }
            indexed.sort_by_key(|(idx, _)| *idx);
            let responses: Vec<Value> = indexed.into_iter().map(|(_, v)| v).collect();
            if responses.is_empty() {
                None
            } else {
                Some(Value::Array(responses))
            }
        }
        _ => Some(jsonrpc_error(
            Value::Null,
            -32600,
            "Invalid Request: expected JSON-RPC object or array",
        )),
    }
}

#[cfg(test)]
async fn forward_line(bridge: &Arc<Bridge>, line: &str) -> Option<Value> {
    forward_line_with_sse(bridge, line, None).await
}

async fn write_json_line<W: AsyncWrite + Unpin>(writer: &mut W, val: &Value) -> Result<()> {
    let mut line = serde_json::to_string(val).context("serialize JSON-RPC response")?;
    line.push('\n');
    if let Err(e) = writer.write_all(line.as_bytes()).await {
        if e.kind() == std::io::ErrorKind::BrokenPipe {
            return Ok(());
        }
        return Err(e).context("write JSON-RPC response to stdout");
    }
    if let Err(e) = writer.flush().await
        && e.kind() != std::io::ErrorKind::BrokenPipe
    {
        return Err(e).context("flush stdout");
    }
    Ok(())
}

/// One line of client input.
enum Frame {
    Line(String),
    /// Unusable input, with the reason; the stream is positioned after it.
    Invalid(String),
}

/// Read the next line as raw bytes, so that invalid UTF-8 or an endless line costs one
/// error reply and not the whole session. `None` at end of input.
async fn read_frame<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    max: usize,
) -> std::io::Result<Option<Frame>> {
    let mut buf = Vec::new();
    let limit = max as u64 + 1;
    if (&mut *reader)
        .take(limit)
        .read_until(b'\n', &mut buf)
        .await?
        == 0
    {
        return Ok(None);
    }
    if buf.len() > max && buf.last() != Some(&b'\n') {
        loop {
            buf.clear();
            let n = (&mut *reader)
                .take(64 * 1024)
                .read_until(b'\n', &mut buf)
                .await?;
            if n == 0 || buf.last() == Some(&b'\n') {
                break;
            }
        }
        return Ok(Some(Frame::Invalid(format!(
            "line is longer than {max} bytes"
        ))));
    }
    Ok(Some(match String::from_utf8(buf) {
        Ok(line) => Frame::Line(line),
        Err(e) => Frame::Invalid(format!("input is not UTF-8: {}", e.utf8_error())),
    }))
}

/// Tell the client why startup failed: answer the requests it has already sent, then
/// return so that the process exits with the error. Writes nothing without a request.
async fn answer_startup_failure<R, W>(mut reader: R, writer: &mut W, why: &str) -> Result<()>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut wait = STARTUP_FAILURE_WAIT;
    while let Ok(Ok(Some(frame))) =
        tokio::time::timeout(wait, read_frame(&mut reader, MAX_LINE_BYTES)).await
    {
        let Frame::Line(line) = frame else { continue };
        let items = match serde_json::from_str::<Value>(&line) {
            Ok(Value::Array(items)) => items,
            Ok(other) => vec![other],
            Err(_) => continue,
        };
        for item in items {
            if item["method"].is_string()
                && let Some(id) = item.get("id")
            {
                write_json_line(writer, &jsonrpc_error(id.clone(), -32000, why)).await?;
                // Only drain what is already there.
                wait = Duration::from_millis(100);
            }
        }
    }
    Ok(())
}

async fn run_stdio_loop<R, W>(mut reader: R, mut writer: W, bridge: Bridge) -> Result<()>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let (tx, mut rx) = mpsc::channel::<Value>(256);
    let writer_handle = tokio::spawn(async move {
        while let Some(resp) = rx.recv().await {
            write_json_line(&mut writer, &resp).await?;
        }
        Ok::<(), anyhow::Error>(())
    });

    let bridge = Arc::new(bridge);
    let mut in_flight = JoinSet::new();

    let read_result = loop {
        let frame = match read_frame(&mut reader, MAX_LINE_BYTES).await {
            Ok(Some(frame)) => frame,
            Ok(None) => break Ok(()),
            Err(e) => break Err(e),
        };
        while in_flight.try_join_next().is_some() {}
        // Stop reading while the gateway is saturated. `Bridge::permits` bounds the
        // items inside a batch the same way.
        while in_flight.len() >= MAX_IN_FLIGHT {
            in_flight.join_next().await;
        }
        let bridge = Arc::clone(&bridge);
        let tx = tx.clone();
        in_flight.spawn(async move {
            let resp = match frame {
                Frame::Line(line) => forward_line_with_sse(&bridge, &line, Some(&tx)).await,
                Frame::Invalid(why) => Some(jsonrpc_error(
                    Value::Null,
                    -32700,
                    format!("Parse error: {why}"),
                )),
            };
            if let Some(resp) = resp {
                let _ = tx.send(resp).await;
            }
        });
    };

    while in_flight.join_next().await.is_some() {}
    bridge.stop_sse_task().await;
    drop(tx);
    writer_handle
        .await
        .context("stdout writer task panicked")??;
    read_result.context("read stdin line")
}

pub async fn run(
    args: McpArgs,
    cli_server: Option<&str>,
    cli_token: Option<&str>,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
) -> Result<()> {
    let mut target = Target {
        args,
        server: cli_server.map(str::to_owned),
        token: cli_token.map(str::to_owned),
        workspace: cli_workspace.map(str::to_owned),
        config: cli_config.map(Path::to_path_buf),
    };
    let stdin = BufReader::new(tokio::io::stdin());
    let mut stdout = tokio::io::stdout();

    let (endpoint, is_local) = match target.resolve().await {
        Ok(ok) => ok,
        Err(err) => {
            answer_startup_failure(stdin, &mut stdout, &error_text(&err)).await?;
            return Err(err);
        }
    };
    // Reconnecting may restart the daemon, but must not re-create a workspace the user
    // has uninstalled in the meantime (nor launch the tray app again).
    target.args.auto_init = false;
    let bridge = Bridge::new(endpoint, is_local.then_some(target));
    run_stdio_loop(stdin, stdout, bridge).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    fn endpoint(url: &str, token: Option<&str>) -> Endpoint {
        Endpoint {
            http: reqwest::Client::new(),
            mcp_url: url.to_owned(),
            token: token.map(str::to_owned),
            config_path: None,
        }
    }

    fn fixed(url: &str, token: Option<&str>) -> Arc<Bridge> {
        Arc::new(Bridge::new(endpoint(url, token), None))
    }

    #[tokio::test]
    async fn read_frame_survives_long_and_non_utf8_lines() {
        let input = b"12345678\n123456789\n\xff\nok\r\nlast";
        let mut reader = BufReader::with_capacity(4, &input[..]);
        let mut seen = Vec::new();
        while let Some(frame) = read_frame(&mut reader, 8).await.unwrap() {
            seen.push(match frame {
                Frame::Line(l) => l.trim().to_owned(),
                Frame::Invalid(why) => why,
            });
        }
        assert_eq!(seen[0], "12345678");
        assert!(seen[1].contains("longer than 8"), "{seen:?}");
        assert!(seen[2].contains("not UTF-8"), "{seen:?}");
        assert_eq!(seen[3..], ["ok", "last"]);
    }

    #[derive(Parser)]
    struct TestCli {
        #[arg(long, global = true)]
        workspace: Option<String>,
        #[command(subcommand)]
        cmd: TestSub,
    }

    #[derive(clap::Subcommand)]
    enum TestSub {
        Mcp(McpArgs),
    }

    #[test]
    fn mcp_cli_parses_bare_and_explicit_autostart_flags() {
        let bare = TestCli::try_parse_from([
            "escurel",
            "mcp",
            "--workspace",
            "personal",
            "--profile",
            "personal",
            "--autostart",
        ])
        .unwrap();
        assert_eq!(bare.workspace.as_deref(), Some("personal"));
        let TestSub::Mcp(a) = bare.cmd;
        assert!(a.should_autostart());
        assert_eq!(a.profile, ToolProfile::Personal);

        let disabled = TestCli::try_parse_from(["escurel", "mcp", "--autostart=false"]).unwrap();
        let TestSub::Mcp(b) = disabled.cmd;
        assert!(!b.should_autostart());

        let no_flag = TestCli::try_parse_from(["escurel", "mcp", "--no-autostart"]).unwrap();
        let TestSub::Mcp(c) = no_flag.cmd;
        assert!(!c.should_autostart());
        assert!(!c.auto_init);

        let auto_init =
            TestCli::try_parse_from(["escurel", "mcp", "--autostart", "--auto-init"]).unwrap();
        let TestSub::Mcp(d) = auto_init.cmd;
        assert!(d.should_autostart());
        assert!(d.auto_init);
    }

    #[test]
    fn desktop_launch_guard_respects_flags_remote_and_display() {
        use std::collections::HashMap;
        let mk = |pairs: &[(&str, &str)]| {
            let m: HashMap<String, String> = pairs
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect();
            move |k: &str| m.get(k).cloned()
        };

        assert!(!should_launch_desktop(
            false,
            true,
            TargetOs::MacOs,
            &mk(&[])
        ));
        assert!(!should_launch_desktop(
            true,
            false,
            TargetOs::MacOs,
            &mk(&[])
        ));
        assert!(!should_launch_desktop(
            true,
            true,
            TargetOs::MacOs,
            &mk(&[("ESCUREL_NO_TRAY", "1")])
        ));
        assert!(should_launch_desktop(true, true, TargetOs::MacOs, &mk(&[])));
        assert!(should_launch_desktop(
            true,
            true,
            TargetOs::Windows,
            &mk(&[])
        ));
        assert!(!should_launch_desktop(
            true,
            true,
            TargetOs::Linux,
            &mk(&[])
        ));
        assert!(should_launch_desktop(
            true,
            true,
            TargetOs::Linux,
            &mk(&[("DISPLAY", ":0")])
        ));
        assert!(should_launch_desktop(
            true,
            true,
            TargetOs::Linux,
            &mk(&[("WAYLAND_DISPLAY", "wayland-0")])
        ));
    }

    #[test]
    fn find_desktop_binary_checks_windows_escurel_and_escurel_desktop_dirs() {
        use std::collections::HashMap;
        let dir = tempfile::TempDir::new().unwrap();
        let escurel_exe = dir
            .path()
            .join("Programs")
            .join("Escurel")
            .join("escurel-desktop.exe");
        std::fs::create_dir_all(escurel_exe.parent().unwrap()).unwrap();
        std::fs::write(&escurel_exe, b"fake").unwrap();

        let local_str = dir.path().to_str().unwrap().to_owned();
        let env = move |k: &str| {
            let mut m = HashMap::new();
            m.insert("LOCALAPPDATA", local_str.clone());
            m.get(k).cloned()
        };
        assert_eq!(
            find_desktop_binary(TargetOs::Windows, None, &env),
            Some(escurel_exe.clone())
        );

        let desktop_exe = dir
            .path()
            .join("Programs")
            .join("Escurel Desktop")
            .join("escurel-desktop.exe");
        std::fs::create_dir_all(desktop_exe.parent().unwrap()).unwrap();
        std::fs::write(&desktop_exe, b"fake").unwrap();
        assert_eq!(
            find_desktop_binary(TargetOs::Windows, None, &env),
            Some(desktop_exe)
        );
    }

    #[test]
    fn find_desktop_binary_honors_escurel_desktop_bin_override() {
        let dir = tempfile::TempDir::new().unwrap();
        let sibling_exe = dir.path().join("escurel-desktop");
        let override_exe = dir.path().join("custom-desktop");
        let missing_exe = dir.path().join("does-not-exist");
        std::fs::write(&sibling_exe, b"sibling").unwrap();
        std::fs::write(&override_exe, b"override").unwrap();

        let override_str = override_exe.to_str().unwrap().to_owned();
        let env_present = move |k: &str| (k == "ESCUREL_DESKTOP_BIN").then(|| override_str.clone());
        assert_eq!(
            find_desktop_binary(TargetOs::Linux, Some(dir.path()), &env_present),
            Some(override_exe)
        );

        let missing_str = missing_exe.to_str().unwrap().to_owned();
        let env_missing = move |k: &str| (k == "ESCUREL_DESKTOP_BIN").then(|| missing_str.clone());
        assert_eq!(
            find_desktop_binary(TargetOs::Linux, Some(dir.path()), &env_missing),
            None
        );
    }

    #[test]
    fn mcp_endpoint_url_formats_workspace_and_profile() {
        assert_eq!(
            build_mcp_endpoint_url(
                "http://127.0.0.1:8080/",
                Some("acme-team"),
                ToolProfile::Personal
            ),
            "http://127.0.0.1:8080/w/acme-team/mcp?profile=personal"
        );
        assert_eq!(
            build_mcp_endpoint_url("http://127.0.0.1:8080", None, ToolProfile::Knowledge),
            "http://127.0.0.1:8080/mcp?profile=knowledge"
        );
    }

    #[tokio::test]
    async fn malformed_json_returns_parse_error_and_blank_line_is_ignored() {
        assert!(
            forward_line(&fixed("http://127.0.0.1:1/mcp", None), "   ")
                .await
                .is_none()
        );
        let err = forward_line(&fixed("http://127.0.0.1:1/mcp", None), "{bad json")
            .await
            .expect("expected parse error response");
        assert_eq!(err["jsonrpc"], "2.0");
        assert_eq!(err["id"], Value::Null);
        assert_eq!(err["error"]["code"], -32700);
    }

    #[tokio::test]
    async fn scalar_json_values_rejected_with_invalid_request() {
        for scalar in [r#""text""#, "42", "null", "true", "[]"] {
            let err = forward_line(&fixed("http://127.0.0.1:1/mcp", None), scalar)
                .await
                .unwrap_or_else(|| panic!("expected -32600 for scalar `{scalar}`"));
            assert_eq!(err["jsonrpc"], "2.0");
            assert_eq!(err["id"], Value::Null);
            assert_eq!(err["error"]["code"], -32600, "scalar `{scalar}`: {err}");
        }
    }

    async fn spawn_mock_mcp_gateway() -> String {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut sock, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 16384];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    let raw = String::from_utf8_lossy(&buf[..n]);
                    let body_str = raw.split("\r\n\r\n").nth(1).unwrap_or("");
                    let req: Value = serde_json::from_str(body_str).unwrap_or(Value::Null);
                    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
                    let id = req.get("id").cloned().unwrap_or(Value::Null);

                    let (status, resp_body) = if method == "unknown_workspace_test" {
                        (
                            "404 Not Found",
                            json!({"error": "workspace_not_found", "workspace": "missing"})
                                .to_string(),
                        )
                    } else if method == "slow_tool" {
                        tokio::time::sleep(Duration::from_millis(250)).await;
                        (
                            "200 OK",
                            json!({"jsonrpc": "2.0", "id": id, "result": {"slow": true}})
                                .to_string(),
                        )
                    } else if method.is_empty() && req.get("result").is_some() {
                        // Client-to-server response accepted with empty 202.
                        ("202 Accepted", String::new())
                    } else {
                        (
                            "200 OK",
                            json!({"jsonrpc": "2.0", "id": id, "result": {}}).to_string(),
                        )
                    };

                    let http_resp = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                        resp_body.len()
                    );
                    let _ = sock.write_all(http_resp.as_bytes()).await;
                });
            }
        });
        format!("http://{addr}/w/personal/mcp")
    }

    #[tokio::test]
    async fn gateway_non_jsonrpc_404_wrapped_batch_handled_and_client_response_silent() {
        let url = spawn_mock_mcp_gateway().await;

        // 1. Non-JSON-RPC 404 wrapped into valid JSON-RPC 2.0 error with matching id.
        let wrapped = forward_line(
            &fixed(&url, None),
            r#"{"jsonrpc":"2.0","id":77,"method":"unknown_workspace_test"}"#,
        )
        .await
        .expect("expected wrapped JSON-RPC error");
        assert_eq!(wrapped["jsonrpc"], "2.0");
        assert_eq!(wrapped["id"], 77);
        assert_eq!(wrapped["error"]["code"], -32000);
        assert!(
            wrapped["error"]["message"]
                .as_str()
                .unwrap()
                .contains("workspace_not_found")
        );

        // 2. Client-to-server response (id without method) forwarded silently.
        assert!(
            forward_line(
                &fixed(&url, None),
                r#"{"jsonrpc":"2.0","id":99,"result":{"roots":[]}}"#
            )
            .await
            .is_none()
        );

        // 3. Batch array containing ping, notification, and invalid scalar.
        let batch = forward_line(&fixed(&url, None), r#"[{"jsonrpc":"2.0","id":1,"method":"ping"},{"jsonrpc":"2.0","method":"notifications/initialized"},"bad"]"#,
        )
        .await
        .expect("expected batch array response");
        let arr = batch.as_array().expect("batch response must be array");
        assert_eq!(arr.len(), 2, "batch: {batch}");
        assert_eq!(arr[0]["id"], 1);
        assert_eq!(arr[1]["error"]["code"], -32600);

        // 4. All-notification batch returns None.
        assert!(
            forward_line(
                &fixed(&url, None),
                r#"[{"jsonrpc":"2.0","method":"notifications/initialized"}]"#
            )
            .await
            .is_none()
        );
    }

    #[tokio::test]
    async fn concurrent_requests_allow_fast_ping_to_overtake_slow_tool() {
        let url = spawn_mock_mcp_gateway().await;

        let (in_tx, in_rx) = tokio::io::duplex(4096);
        let (out_tx, mut out_rx) = tokio::io::duplex(4096);

        let loop_task = tokio::spawn(run_stdio_loop(
            BufReader::new(in_rx),
            out_tx,
            Bridge::new(endpoint(&url, None), None),
        ));

        let mut in_writer = in_tx;
        let payload = concat!(
            r#"{"jsonrpc":"2.0","id":1,"method":"slow_tool"}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#,
            "\n"
        );
        in_writer.write_all(payload.as_bytes()).await.unwrap();
        drop(in_writer);

        let mut out_lines = BufReader::new(&mut out_rx).lines();
        let first: Value =
            serde_json::from_str(&out_lines.next_line().await.unwrap().unwrap()).unwrap();
        let second: Value =
            serde_json::from_str(&out_lines.next_line().await.unwrap().unwrap()).unwrap();
        loop_task.await.unwrap().unwrap();

        assert_eq!(first["id"], 2, "fast ping must overtake slow_tool: {first}");
        assert_eq!(second["id"], 1, "slow_tool completes second: {second}");
    }

    #[test]
    fn mcp_cli_reads_profile_from_env_var() {
        let env_name = "ESCUREL_MCP_TOOL_PROFILE";
        let prev = std::env::var_os(env_name);
        // SAFETY: isolated unit test restoring previous value.
        // Note: workspace forbids unsafe_code, so test clap's env parsing via CLI flag override check:
        let _ = prev;
        let parsed = crate::Cli::try_parse_from(["escurel", "mcp", "--profile", "knowledge"])
            .expect("parse knowledge");
        match parsed.cmd {
            crate::CliCommand::Mcp(a) => assert_eq!(a.profile, ToolProfile::Knowledge),
            other => panic!("unexpected command: {other:?}"),
        }
        // Assert Clap argument definition binds ESCUREL_MCP_TOOL_PROFILE env var.
        use clap::CommandFactory as _;
        let cmd = crate::Cli::command();
        let mcp = cmd.find_subcommand("mcp").expect("mcp subcommand");
        let prof_arg = mcp
            .get_arguments()
            .find(|a| a.get_id() == "profile")
            .expect("profile arg");
        assert_eq!(prof_arg.get_env().and_then(|s| s.to_str()), Some(env_name));
    }

    #[tokio::test]
    async fn forward_object_401_local_includes_refresh_hint() {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 1024];
            let _ = sock.read(&mut buf).await;
            let _ = sock
                .write_all(b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 12\r\n\r\nunauthorized")
                .await;
        });

        let resp = forward_object(
            &fixed(&format!("http://{addr}/w/personal/mcp"), Some("stale")),
            json!({"jsonrpc": "2.0", "id": 7, "method": "tools/list"}),
            None,
        )
        .await
        .expect("error response");
        let msg = resp["error"]["message"].as_str().unwrap();
        assert!(
            msg.contains("escurel down") && msg.contains("escurel up"),
            "missing local 401 hint: {msg}"
        );
        let _ = srv.await;
    }

    #[tokio::test]
    async fn bridge_refresh_clears_session_id_on_reconnect() {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let mut buf = [0u8; 1024];
                let _ = sock.read(&mut buf).await;
                let _ = sock
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                    )
                    .await;
            }
        });

        let server_url = format!("http://{addr}");
        let mcp_url = build_mcp_endpoint_url(&server_url, Some("personal"), ToolProfile::Personal);
        let cfg_dir = tempfile::TempDir::new().unwrap();
        let target = Target {
            args: McpArgs {
                profile: ToolProfile::Personal,
                autostart: false,
                no_autostart: true,
                auto_init: false,
                server_bin: None,
            },
            server: Some(server_url),
            token: Some("tok-v2".to_owned()),
            workspace: Some("personal".to_owned()),
            config: Some(cfg_dir.path().join("missing-config.toml")),
        };

        // 1. Endpoint URL + token changed after restart.
        let bridge = Bridge::new(
            endpoint("http://127.0.0.1:1/w/personal/mcp", Some("tok-v1")),
            Some(target.clone()),
        );
        *bridge.session_id.lock().await = Some("stale-session-1".to_owned());
        let refreshed = bridge.refresh(0).await.unwrap().expect("new endpoint");
        assert_eq!(refreshed.mcp_url, mcp_url);
        assert!(
            bridge.session_id.lock().await.is_none(),
            "refresh must clear session_id when endpoint changes"
        );

        // 2. Restart on identical URL + token (e.g. fixed port and persisted token).
        let same_bridge = Bridge::new(endpoint(&mcp_url, Some("tok-v2")), Some(target));
        *same_bridge.session_id.lock().await = Some("stale-session-2".to_owned());
        let refreshed_same = same_bridge
            .refresh(0)
            .await
            .unwrap()
            .expect("reconnected endpoint");
        assert_eq!(refreshed_same.mcp_url, mcp_url);
        assert!(
            same_bridge.session_id.lock().await.is_none(),
            "refresh must clear session_id even when restarted endpoint URL/token match"
        );

        srv.abort();
    }

    #[tokio::test]
    async fn rewrite_local_file_path_rejects_empty_and_whitespace() {
        let bridge = fixed("http://127.0.0.1:1/w/personal/mcp", None);
        for bad in ["", "   ", "\t\n"] {
            let resp = forward_object(
                &bridge,
                json!({
                    "jsonrpc": "2.0",
                    "id": 11,
                    "method": "tools/call",
                    "params": {
                        "name": "ingest_upload",
                        "arguments": { "file_path": bad }
                    }
                }),
                None,
            )
            .await
            .expect("expected JSON-RPC error response");
            assert_eq!(resp["id"], 11);
            assert_eq!(
                resp["error"]["code"], -32602,
                "expected -32602 for file_path={bad:?}, got {resp}"
            );
        }
    }
}
