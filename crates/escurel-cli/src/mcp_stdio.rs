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

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use clap::Args;
use clap::builder::{PossibleValuesParser, TypedValueParser as _};
use escurel_local::{
    DEFAULT_LOCAL_LISTEN_HTTP, EnvLookup, ProcessEnv, TargetOs, non_empty_env,
};
use escurel_types::ToolProfile;
use serde_json::{Value, json};
use tokio::io::{AsyncBufRead, AsyncBufReadExt as _, AsyncWrite, AsyncWriteExt as _, BufReader};
use tokio::sync::mpsc;
use tokio::task::JoinSet;

use crate::local::{self, InitArgs, LockState, PackArg, ProviderArg, UpArgs};

/// Clap value parser for [`ToolProfile`], keeping exact `possible_values` help/validation
/// without duplicating the enum in `escurel-cli`.
pub(crate) fn profile_value_parser() -> impl clap::builder::TypedValueParser<Value = ToolProfile> {
    PossibleValuesParser::new(ToolProfile::ALL_NAMES).try_map(|s| ToolProfile::parse(&s))
}

#[derive(Args, Debug)]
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

    let listen = local::non_empty_env("ESCUREL_SERVER_LISTEN_HTTP")
        .unwrap_or_else(|| DEFAULT_LOCAL_LISTEN_HTTP.to_owned());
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

async fn ensure_server_ready(
    args: &McpArgs,
    http: &reqwest::Client,
    cli_server: Option<&str>,
    cli_token: Option<&str>,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
) -> Result<(String, Option<String>)> {
    let mut info = local::resolve_local_info(cli_server, cli_token, cli_workspace, cli_config)?;

    if !info.targeting_local {
        if !probe_healthz(http, &info.base_url).await {
            bail!("escurel-server is not reachable at {}", info.base_url);
        }
        let url = build_mcp_endpoint_url(&info.base_url, info.workspace.as_deref(), args.profile);
        return Ok((url, info.token));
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
                        .is_some_and(|st| matches!(st, LockState::Running(_)));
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
    Ok((url, info.token))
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
    http: &reqwest::Client,
    mcp_url: &str,
    token: Option<&str>,
    req: Value,
) -> Option<Value> {
    let id = req.get("id").cloned();
    if req.get("method").is_some_and(|m| !m.is_string()) {
        return Some(jsonrpc_error(
            id.unwrap_or(Value::Null),
            -32600,
            "Invalid Request: `method` must be a string",
        ));
    }
    let method = req.get("method").and_then(Value::as_str);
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

    let method_label = method.unwrap_or("<client-response>");
    let is_notification = method.is_some_and(|m| m.starts_with("notifications/")) || id.is_none();
    let suppress_reply = is_client_response || is_notification;

    let mut post = http
        .post(mcp_url)
        .header("content-type", "application/json")
        .json(&req);
    if let Some(tok) = token.filter(|t| !t.is_empty()) {
        post = post.bearer_auth(tok);
    }

    let resp = match post.send().await {
        Ok(r) => r,
        Err(e) => {
            if suppress_reply {
                eprintln!("escurel mcp `{method_label}` transport error: {e}");
                return None;
            }
            return Some(jsonrpc_error(
                id.unwrap_or(Value::Null),
                -32000,
                format!("HTTP transport error: {e}"),
            ));
        }
    };

    let status = resp.status();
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
            && reqwest::Url::parse(mcp_url)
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
        Ok(parsed) => Some(parsed),
        Err(e) => Some(jsonrpc_error(
            req_id,
            -32603,
            format!("invalid JSON-RPC response from gateway: {e}"),
        )),
    }
}

async fn forward_single_value(
    http: &reqwest::Client,
    mcp_url: &str,
    token: Option<&str>,
    val: Value,
) -> Option<Value> {
    if !val.is_object() {
        return Some(jsonrpc_error(
            Value::Null,
            -32600,
            "Invalid Request: expected JSON-RPC object",
        ));
    }
    forward_object(http, mcp_url, token, val).await
}

async fn forward_line(
    http: &reqwest::Client,
    mcp_url: &str,
    token: Option<&str>,
    line: &str,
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
        Value::Object(_) => forward_object(http, mcp_url, token, req).await,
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
                let http = http.clone();
                let url = mcp_url.to_owned();
                let tok = token.map(str::to_owned);
                set.spawn(async move {
                    (
                        idx,
                        forward_single_value(&http, &url, tok.as_deref(), item).await,
                    )
                });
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

async fn run_stdio_loop<R, W>(
    reader: R,
    mut writer: W,
    http: reqwest::Client,
    mcp_url: String,
    token: Option<String>,
) -> Result<()>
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

    let mut lines = reader.lines();
    let mut in_flight = JoinSet::new();

    while let Some(line) = lines.next_line().await.context("read stdin line")? {
        while in_flight.try_join_next().is_some() {}
        let http = http.clone();
        let mcp_url = mcp_url.clone();
        let token = token.clone();
        let tx = tx.clone();
        in_flight.spawn(async move {
            if let Some(resp) = forward_line(&http, &mcp_url, token.as_deref(), &line).await {
                let _ = tx.send(resp).await;
            }
        });
    }

    while in_flight.join_next().await.is_some() {}
    drop(tx);
    writer_handle
        .await
        .context("stdout writer task panicked")??;
    Ok(())
}

pub async fn run(
    args: McpArgs,
    cli_server: Option<&str>,
    cli_token: Option<&str>,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
) -> Result<()> {
    let http = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(120))
        .build()?;

    let (mcp_url, token) = ensure_server_ready(
        &args,
        &http,
        cli_server,
        cli_token,
        cli_workspace,
        cli_config,
    )
    .await?;

    run_stdio_loop(
        BufReader::new(tokio::io::stdin()),
        tokio::io::stdout(),
        http,
        mcp_url,
        token,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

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
        assert!(should_launch_desktop(
            true,
            true,
            TargetOs::MacOs,
            &mk(&[])
        ));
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
        let env_present = move |k: &str| {
            (k == "ESCUREL_DESKTOP_BIN").then(|| override_str.clone())
        };
        assert_eq!(
            find_desktop_binary(TargetOs::Linux, Some(dir.path()), &env_present),
            Some(override_exe)
        );

        let missing_str = missing_exe.to_str().unwrap().to_owned();
        let env_missing = move |k: &str| {
            (k == "ESCUREL_DESKTOP_BIN").then(|| missing_str.clone())
        };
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
        let http = reqwest::Client::new();
        assert!(
            forward_line(&http, "http://127.0.0.1:1/mcp", None, "   ")
                .await
                .is_none()
        );
        let err = forward_line(&http, "http://127.0.0.1:1/mcp", None, "{bad json")
            .await
            .expect("expected parse error response");
        assert_eq!(err["jsonrpc"], "2.0");
        assert_eq!(err["id"], Value::Null);
        assert_eq!(err["error"]["code"], -32700);
    }

    #[tokio::test]
    async fn scalar_json_values_rejected_with_invalid_request() {
        let http = reqwest::Client::new();
        for scalar in [r#""text""#, "42", "null", "true", "[]"] {
            let err = forward_line(&http, "http://127.0.0.1:1/mcp", None, scalar)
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
        let http = reqwest::Client::new();

        // 1. Non-JSON-RPC 404 wrapped into valid JSON-RPC 2.0 error with matching id.
        let wrapped = forward_line(
            &http,
            &url,
            None,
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
                &http,
                &url,
                None,
                r#"{"jsonrpc":"2.0","id":99,"result":{"roots":[]}}"#
            )
            .await
            .is_none()
        );

        // 3. Batch array containing ping, notification, and invalid scalar.
        let batch = forward_line(
            &http,
            &url,
            None,
            r#"[{"jsonrpc":"2.0","id":1,"method":"ping"},{"jsonrpc":"2.0","method":"notifications/initialized"},"bad"]"#,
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
                &http,
                &url,
                None,
                r#"[{"jsonrpc":"2.0","method":"notifications/initialized"}]"#
            )
            .await
            .is_none()
        );
    }

    #[tokio::test]
    async fn concurrent_requests_allow_fast_ping_to_overtake_slow_tool() {
        let url = spawn_mock_mcp_gateway().await;
        let http = reqwest::Client::new();

        let (in_tx, in_rx) = tokio::io::duplex(4096);
        let (out_tx, mut out_rx) = tokio::io::duplex(4096);

        let loop_task = tokio::spawn(run_stdio_loop(
            BufReader::new(in_rx),
            out_tx,
            http,
            url,
            None,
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
        assert_eq!(
            prof_arg.get_env().and_then(|s| s.to_str()),
            Some(env_name)
        );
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
                .write_all(
                    b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 12\r\n\r\nunauthorized",
                )
                .await;
        });

        let http = reqwest::Client::new();
        let resp = forward_object(
            &http,
            &format!("http://{addr}/w/personal/mcp"),
            Some("stale"),
            json!({"jsonrpc": "2.0", "id": 7, "method": "tools/list"}),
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
}
