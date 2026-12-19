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
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use clap::Args;
use clap::builder::{PossibleValuesParser, TypedValueParser as _};
use escurel_types::ToolProfile;
use serde_json::{Value, json};
use tokio::io::{AsyncBufRead, AsyncBufReadExt as _, AsyncWrite, AsyncWriteExt as _, BufReader};
use tokio::sync::mpsc;
use tokio::task::JoinSet;

use crate::local::{self, LockState, UpArgs};

/// Clap value parser for [`ToolProfile`], keeping exact `possible_values` help/validation
/// without duplicating the enum in `escurel-cli`.
pub(crate) fn profile_value_parser() -> impl clap::builder::TypedValueParser<Value = ToolProfile> {
    PossibleValuesParser::new(ToolProfile::ALL_NAMES).try_map(|s| ToolProfile::parse(&s))
}

#[derive(Args, Debug)]
pub struct McpArgs {
    /// MCP tool profile (`personal`, `knowledge`, `agent`, `full`).
    #[arg(long, value_parser = profile_value_parser(), default_value_t = ToolProfile::Personal)]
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
            bail!("local escurel config.toml not found (run `escurel init` first)");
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

        if let Err(err) = up_res {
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
        return Some(jsonrpc_error(
            req_id,
            -32000,
            format!("HTTP {status}: {body}"),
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
}
