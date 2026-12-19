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
use clap::{Args, ValueEnum};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};

use crate::local::{self, UpArgs};

/// MCP tool-surface profile (`ESCUREL_MCP_TOOL_PROFILE` / `?profile=`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ProfileArg {
    Personal,
    Knowledge,
    Agent,
    Full,
}

impl ProfileArg {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Personal => "personal",
            Self::Knowledge => "knowledge",
            Self::Agent => "agent",
            Self::Full => "full",
        }
    }
}

#[derive(Args, Debug)]
pub struct McpArgs {
    /// MCP tool profile (`personal`, `knowledge`, `agent`, `full`).
    #[arg(long, value_enum, default_value_t = ProfileArg::Personal)]
    pub profile: ProfileArg,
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
    profile: ProfileArg,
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

    let healthy = info.server_running && probe_healthz(http, &info.base_url).await;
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
            // may race on `cmd_up`: if another process already acquired `server.lock`, wait
            // cleanly until `/healthz` reports ready.
            if !err.to_string().contains("already running") {
                return Err(err);
            }
        }

        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            info = local::resolve_local_info(cli_server, cli_token, cli_workspace, cli_config)?;
            if info.server_running && probe_healthz(http, &info.base_url).await {
                break;
            }
            if Instant::now() >= deadline {
                bail!(
                    "timed out waiting for escurel-server /healthz at {}",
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

    let id = req.get("id").cloned();
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let is_notification = method.starts_with("notifications/") || id.is_none();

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
            if is_notification {
                eprintln!("escurel mcp notification `{method}` transport error: {e}");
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
            if is_notification {
                return None;
            }
            return Some(jsonrpc_error(
                id.unwrap_or(Value::Null),
                -32000,
                format!("read HTTP response failed: {e}"),
            ));
        }
    };

    if is_notification {
        if !status.is_success() {
            let body = String::from_utf8_lossy(&body_bytes);
            eprintln!("escurel mcp notification `{method}` failed ({status}): {body}");
        }
        return None;
    }

    let req_id = id.unwrap_or(Value::Null);
    if !status.is_success() {
        let body = String::from_utf8_lossy(&body_bytes);
        if let Ok(parsed) = serde_json::from_slice::<Value>(&body_bytes)
            && parsed.get("error").is_some()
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

async fn write_json_line(stdout: &mut tokio::io::Stdout, val: &Value) -> Result<()> {
    let mut line = serde_json::to_string(val).context("serialize JSON-RPC response")?;
    line.push('\n');
    if let Err(e) = stdout.write_all(line.as_bytes()).await {
        if e.kind() == std::io::ErrorKind::BrokenPipe {
            return Ok(());
        }
        return Err(e).context("write JSON-RPC response to stdout");
    }
    if let Err(e) = stdout.flush().await
        && e.kind() != std::io::ErrorKind::BrokenPipe
    {
        return Err(e).context("flush stdout");
    }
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

    let stdin = tokio::io::stdin();
    let mut lines = BufReader::new(stdin).lines();
    let mut stdout = tokio::io::stdout();

    while let Some(line) = lines.next_line().await.context("read stdin line")? {
        if let Some(resp) = forward_line(&http, &mcp_url, token.as_deref(), &line).await {
            write_json_line(&mut stdout, &resp).await?;
        }
    }

    Ok(())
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
        assert_eq!(a.profile, ProfileArg::Personal);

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
                ProfileArg::Personal
            ),
            "http://127.0.0.1:8080/w/acme-team/mcp?profile=personal"
        );
        assert_eq!(
            build_mcp_endpoint_url("http://127.0.0.1:8080", None, ProfileArg::Knowledge),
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
}
