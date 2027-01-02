//! Red/Green integration tests for CLI ergonomics, global flags, secret-in-argv
//! safety, human-mode stderr parity, failure exit codes, `page expand`,
//! `link neighbours --limit`, `parse_json_arg`, `export`, `mirror login`,
//! `connect agy-cli`, and `admin pack list` (P2-27, P1-17 CLI help, P3-4).

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};

fn escurel_bin() -> PathBuf {
    assert_cmd::cargo::cargo_bin("escurel")
}

#[derive(Debug, Clone)]
struct CapturedReq {
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

async fn read_http_req(stream: &mut TcpStream) -> Option<CapturedReq> {
    let mut buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    let header_end;
    loop {
        let n = stream.read(&mut tmp).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
    }
    let head = std::str::from_utf8(&buf[..header_end - 4]).ok()?;
    let mut lines = head.split("\r\n");
    let _req_line = lines.next()?;
    let mut headers = HashMap::new();
    let mut content_length = 0usize;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().to_owned();
            if key == "content-length" {
                content_length = val.parse().unwrap_or(0);
            }
            headers.insert(key, val);
        }
    }
    while buf.len() < header_end + content_length {
        let n = stream.read(&mut tmp).await.ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
    }
    let body = buf[header_end..(header_end + content_length).min(buf.len())].to_vec();
    Some(CapturedReq { headers, body })
}

async fn spawn_mcp_capture<F>(
    handler: F,
) -> (
    SocketAddr,
    Arc<Mutex<Vec<CapturedReq>>>,
    tokio::task::JoinHandle<()>,
)
where
    F: Fn(&CapturedReq, &Value) -> Value + Send + Sync + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let captured = Arc::new(Mutex::new(Vec::new()));
    let cap_clone = Arc::clone(&captured);
    let handler = Arc::new(handler);
    let task = tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let cap = Arc::clone(&cap_clone);
            let h = Arc::clone(&handler);
            tokio::spawn(async move {
                while let Some(req) = read_http_req(&mut stream).await {
                    let rpc: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
                    cap.lock().unwrap().push(req.clone());
                    let id = rpc.get("id").cloned().unwrap_or(json!(1));
                    let method = rpc["method"].as_str().unwrap_or("");
                    let response = if method == "initialize" {
                        json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": {
                                "protocolVersion": "2025-03-26",
                                "capabilities": { "tools": {} },
                                "serverInfo": { "name": "capture", "version": "0.1" }
                            }
                        })
                    } else if method == "notifications/initialized" {
                        let head = "HTTP/1.1 202 Accepted\r\ncontent-length: 0\r\nconnection: keep-alive\r\n\r\n";
                        let _ = stream.write_all(head.as_bytes()).await;
                        let _ = stream.flush().await;
                        continue;
                    } else {
                        let tool_payload = h(&req, &rpc);
                        let text = serde_json::to_string(&tool_payload).unwrap();
                        json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": {
                                "content": [{ "type": "text", "text": text }],
                                "structuredContent": tool_payload,
                                "isError": false
                            }
                        })
                    };
                    let body = serde_json::to_vec(&response).unwrap();
                    let head = format!(
                        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: keep-alive\r\n\r\n",
                        body.len()
                    );
                    if stream.write_all(head.as_bytes()).await.is_err() {
                        break;
                    }
                    if stream.write_all(&body).await.is_err() {
                        break;
                    }
                    let _ = stream.flush().await;
                }
            });
        }
    });
    (addr, captured, task)
}

fn isolated_cmd(root: &TempDir) -> Command {
    let cfg = root.path().join("xdg-config");
    let data = root.path().join("xdg-data");
    std::fs::create_dir_all(&cfg).unwrap();
    std::fs::create_dir_all(&data).unwrap();
    let mut cmd = Command::new(escurel_bin());
    cmd.env("HOME", root.path())
        .env("USERPROFILE", root.path())
        .env("XDG_CONFIG_HOME", &cfg)
        .env("XDG_DATA_HOME", &data)
        .env("APPDATA", &cfg)
        .env("LOCALAPPDATA", &data)
        .env_remove("ESCUREL_SERVER")
        .env_remove("ESCUREL_TOKEN")
        .env_remove("ESCUREL_CONFIG")
        .env_remove("ESCUREL_SERVER_DATA_DIR")
        .env_remove("ESCUREL_WORKSPACE");
    cmd
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn global_server_and_token_flags_work_after_subcommand_and_secret_sources() {
    let (addr, captured, task) = spawn_mcp_capture(|_req, _rpc| {
        json!({
            "subject": "alice",
            "tenant_id": "acme",
            "admin": false
        })
    })
    .await;
    let url = format!("http://{addr}");
    let root = TempDir::new().unwrap();

    // 1. --server and --token placed AFTER the subcommand.
    let out = isolated_cmd(&root)
        .args(["whoami", "--server", &url, "--token", "tok-after-subcmd"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "whoami with trailing --server/--token failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let last_auth = captured
        .lock()
        .unwrap()
        .last()
        .and_then(|r| r.headers.get("authorization").cloned());
    assert_eq!(last_auth.as_deref(), Some("Bearer tok-after-subcmd"));

    // 2. --token-file trims trailing \r\n and overrides ambient ESCUREL_TOKEN.
    let tok_file = root.path().join("bearer.token");
    std::fs::write(&tok_file, "tok-from-file\r\n").unwrap();
    let out_file = isolated_cmd(&root)
        .env("ESCUREL_TOKEN", "stale-env-token")
        .args([
            "whoami",
            "--server",
            &url,
            "--token-file",
            tok_file.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        out_file.status.success(),
        "--token-file failed:\nstderr: {}",
        String::from_utf8_lossy(&out_file.stderr)
    );
    let auth_file = captured
        .lock()
        .unwrap()
        .last()
        .and_then(|r| r.headers.get("authorization").cloned());
    assert_eq!(auth_file.as_deref(), Some("Bearer tok-from-file"));

    // 3. --token-stdin reads bearer from stdin and trims trailing \r\n.
    let mut child = isolated_cmd(&root)
        .args(["whoami", "--server", &url, "--token-stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        use std::io::Write as _;
        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(b"tok-from-stdin\r\n")
            .unwrap();
    }
    let out_stdin = child.wait_with_output().unwrap();
    assert!(
        out_stdin.status.success(),
        "--token-stdin failed:\nstderr: {}",
        String::from_utf8_lossy(&out_stdin.stderr)
    );
    let auth_stdin = captured
        .lock()
        .unwrap()
        .last()
        .and_then(|r| r.headers.get("authorization").cloned());
    assert_eq!(auth_stdin.as_deref(), Some("Bearer tok-from-stdin"));

    // 4. Mutual exclusion & empty/multiline token errors.
    let conflict1 = isolated_cmd(&root)
        .args([
            "whoami",
            "--server",
            &url,
            "--token",
            "a",
            "--token-file",
            tok_file.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        !conflict1.status.success(),
        "--token + --token-file must fail"
    );

    let conflict2 = isolated_cmd(&root)
        .args([
            "whoami",
            "--server",
            &url,
            "--token-file",
            tok_file.to_str().unwrap(),
            "--token-stdin",
        ])
        .output()
        .unwrap();
    assert!(
        !conflict2.status.success(),
        "--token-file + --token-stdin must fail"
    );

    let empty_file = root.path().join("empty.token");
    std::fs::write(&empty_file, "\r\n").unwrap();
    let empty_out = isolated_cmd(&root)
        .args([
            "whoami",
            "--server",
            &url,
            "--token-file",
            empty_file.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!empty_out.status.success(), "empty token file must fail");

    let mcp_stdin_conflict = isolated_cmd(&root)
        .args(["mcp", "--token-stdin"])
        .output()
        .unwrap();
    assert!(
        !mcp_stdin_conflict.status.success(),
        "`escurel mcp --token-stdin` must fail cleanly"
    );

    let update_stdin_conflict = isolated_cmd(&root)
        .args([
            "page",
            "update",
            "markdown/instances/note/a.md",
            "--server",
            &url,
            "--token-stdin",
        ])
        .output()
        .unwrap();
    assert!(
        !update_stdin_conflict.status.success(),
        "`escurel page update --token-stdin` must fail cleanly"
    );

    task.abort();
}

#[test]
fn mobile_and_gateway_errors_use_human_stderr_by_default_and_json_with_json_flag() {
    let root = TempDir::new().unwrap();

    // `escurel mobile unpair` (missing <id> / --all) in human mode -> plain text stderr, NOT JSON.
    let mob_human = isolated_cmd(&root)
        .args(["mobile", "unpair"])
        .output()
        .unwrap();
    assert!(!mob_human.status.success());
    let mob_stderr = String::from_utf8_lossy(&mob_human.stderr);
    assert!(
        mob_stderr.trim_start().starts_with("error:"),
        "expected plain `error:` on stderr in human mode, got: {mob_stderr}"
    );
    assert!(
        serde_json::from_str::<Value>(&mob_stderr).is_err(),
        "human-mode mobile stderr must not be JSON: {mob_stderr}"
    );

    // Same command with --json -> JSON object on stderr.
    let mob_json = isolated_cmd(&root)
        .args(["mobile", "unpair", "--json"])
        .output()
        .unwrap();
    assert!(!mob_json.status.success());
    let mob_json_err: Value = serde_json::from_slice(&mob_json.stderr).unwrap_or_else(|e| {
        panic!(
            "expected JSON stderr with --json, got `{}` ({e})",
            String::from_utf8_lossy(&mob_json.stderr)
        )
    });
    assert!(mob_json_err["error"].as_str().is_some());

    // `escurel gateway link` (unpaired) in human mode -> plain text stderr, NOT JSON.
    let gw_human = isolated_cmd(&root)
        .args(["gateway", "link"])
        .output()
        .unwrap();
    assert!(!gw_human.status.success());
    let gw_stderr = String::from_utf8_lossy(&gw_human.stderr);
    assert!(
        gw_stderr.trim_start().starts_with("error:"),
        "expected plain `error:` on stderr in human mode, got: {gw_stderr}"
    );
    assert!(
        serde_json::from_str::<Value>(&gw_stderr).is_err(),
        "human-mode gateway stderr must not be JSON: {gw_stderr}"
    );

    // Same command with --format json -> JSON object on stderr.
    let gw_json = isolated_cmd(&root)
        .args(["gateway", "link", "--format", "json"])
        .output()
        .unwrap();
    assert!(!gw_json.status.success());
    let gw_json_err: Value = serde_json::from_slice(&gw_json.stderr).unwrap_or_else(|e| {
        panic!(
            "expected JSON stderr with --format json, got `{}` ({e})",
            String::from_utf8_lossy(&gw_json.stderr)
        )
    });
    assert!(gw_json_err["error"].as_str().is_some());
}

#[test]
fn proxy_test_exits_nonzero_when_probe_fails_while_emitting_diagnostics() {
    let root = TempDir::new().unwrap();
    // Bind an ephemeral loopback port and drop it immediately so connection fails fast.
    let closed_port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let target = format!("http://127.0.0.1:{closed_port}");

    let out = isolated_cmd(&root)
        .args(["proxy", "test", "--url", &target, "--timeout-secs", "2"])
        .output()
        .unwrap();
    assert!(
        !out.status.success(),
        "proxy test must exit non-zero when ok=false:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let body: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "proxy test must still emit structured JSON on stdout ({e}): {}",
            String::from_utf8_lossy(&out.stdout)
        )
    });
    assert_eq!(body["ok"], false, "{body}");
    assert!(body["error"].as_str().is_some(), "{body}");
}

#[test]
fn doctor_exits_nonzero_when_ok_is_false_while_emitting_structured_report() {
    let root = TempDir::new().unwrap();
    // Uninitialized environment -> doctor reports ok: false and must exit non-zero (1).
    let out_json = isolated_cmd(&root).args(["doctor"]).output().unwrap();
    assert!(
        !out_json.status.success(),
        "doctor must exit non-zero when ok=false:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out_json.stdout),
        String::from_utf8_lossy(&out_json.stderr)
    );
    let report: Value = serde_json::from_slice(&out_json.stdout).unwrap_or_else(|e| {
        panic!(
            "doctor must still emit valid JSON on stdout ({e}): {}",
            String::from_utf8_lossy(&out_json.stdout)
        )
    });
    assert_eq!(report["ok"], false, "{report}");
    assert!(report["checks"].is_array(), "{report}");
    assert!(
        out_json.stderr.is_empty(),
        "doctor ok=false should not pollute stderr with duplicate JSON: {}",
        String::from_utf8_lossy(&out_json.stderr)
    );

    // Table mode also exits non-zero while printing human-readable report to stdout.
    let out_table = isolated_cmd(&root)
        .args(["doctor", "--format", "table"])
        .output()
        .unwrap();
    assert!(!out_table.status.success());
    let table_stdout = String::from_utf8_lossy(&out_table.stdout);
    assert!(
        table_stdout.contains("ok: false"),
        "expected table doctor output on stdout, got:\n{table_stdout}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn page_expand_forwards_as_of_and_viz_flags_and_preserves_viz_payload() {
    let (addr, captured, task) = spawn_mcp_capture(|_req, _rpc| {
        json!({
            "page": {
                "page_id": "markdown/instances/dashboard/sales.md",
                "skill": "dashboard",
                "page_kind": "instance"
            },
            "frontmatter": { "title": "Sales" },
            "body": "# Sales",
            "blocks": [],
            "wikilinks_out": [],
            "rendered_viz": [{ "id": "chart-1", "svg_data_uri": "data:image/svg+xml;base64,PHN2Zy8+" }]
        })
    })
    .await;
    let url = format!("http://{addr}");
    let root = TempDir::new().unwrap();

    let out = isolated_cmd(&root)
        .args([
            "page",
            "expand",
            "markdown/instances/dashboard/sales.md",
            "--as-of",
            "2026-06-01T00:00:00Z",
            "--render-viz",
            "--viz-theme",
            "dark",
            "--viz-width",
            "640",
            "--server",
            &url,
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "page expand with --as-of/--viz-* failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let val: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(val["rendered_viz"][0]["id"], "chart-1", "{val}");

    let reqs = captured.lock().unwrap();
    let call = reqs
        .iter()
        .filter_map(|r| serde_json::from_slice::<Value>(&r.body).ok())
        .find(|v| v["method"] == "tools/call" && v["params"]["name"] == "expand")
        .expect("captured expand tools/call");
    let args = &call["params"]["arguments"];
    assert_eq!(args["as_of"], "2026-06-01T00:00:00Z", "{args}");
    assert_eq!(args["render_viz"], true, "{args}");
    assert_eq!(args["viz_theme"], "dark", "{args}");
    assert_eq!(args["viz_width"], 640, "{args}");

    task.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn link_neighbours_honors_limit_against_real_server_and_forwards_as_of() {
    use escurel_test_support::{AuthMode, EscurelProcess, FixtureBuilder, Opts, Role};

    let fixtures = FixtureBuilder::new()
        .tenant("nbr")
        .skill(
            "note",
            "---\nkind: skill\nid: note\ndescription: Notes.\n---\n# note\n",
        )
        .instance(
            "note",
            "hub",
            "---\nkind: instance\nskill: note\nid: hub\ntitle: Hub\n---\nLinks: [[note::a]] [[note::b]] [[note::c]]\n",
        )
        .instance(
            "note",
            "a",
            "---\nkind: instance\nskill: note\nid: a\ntitle: A\n---\n# A\n",
        )
        .instance(
            "note",
            "b",
            "---\nkind: instance\nskill: note\nid: b\ntitle: B\n---\n# B\n",
        )
        .instance(
            "note",
            "c",
            "---\nkind: instance\nskill: note\nid: c\ntitle: C\n---\n# C\n",
        )
        .done();

    let process = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: Some(fixtures),
        config_overrides: Default::default(),
    })
    .await;
    let tok = process.mint_token("nbr", Role::Agent);
    let root = TempDir::new().unwrap();
    let tok_file = root.path().join("nbr.token");
    std::fs::write(&tok_file, format!("{tok}\r\n")).unwrap();

    // --limit 1 returns exactly 1 edge from the real server (without triggering invalid_argument).
    let out1 = isolated_cmd(&root)
        .args([
            "link",
            "neighbours",
            "markdown/instances/note/hub.md",
            "--direction",
            "out",
            "--limit",
            "1",
            "--server",
            process.base_url(),
            "--token-file",
            tok_file.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        out1.status.success(),
        "link neighbours --limit 1 failed:\nstderr: {}",
        String::from_utf8_lossy(&out1.stderr)
    );
    let v1: Value = serde_json::from_slice(&out1.stdout).unwrap();
    assert_eq!(v1["edges"].as_array().unwrap().len(), 1, "{v1}");

    // --limit 2 returns 2 edges; --limit 0 returns all 3 edges.
    let out2 = isolated_cmd(&root)
        .args([
            "link",
            "neighbours",
            "markdown/instances/note/hub.md",
            "--direction",
            "out",
            "--limit",
            "2",
            "--server",
            process.base_url(),
            "--token-file",
            tok_file.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(out2.status.success());
    let v2: Value = serde_json::from_slice(&out2.stdout).unwrap();
    assert_eq!(v2["edges"].as_array().unwrap().len(), 2, "{v2}");

    let out_all = isolated_cmd(&root)
        .args([
            "link",
            "neighbours",
            "markdown/instances/note/hub.md",
            "--direction",
            "out",
            "--limit",
            "0",
            "--server",
            process.base_url(),
            "--token-file",
            tok_file.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(out_all.status.success());
    let v_all: Value = serde_json::from_slice(&out_all.stdout).unwrap();
    assert_eq!(v_all["edges"].as_array().unwrap().len(), 3, "{v_all}");

    process.shutdown().await;
}

#[test]
fn run_lineage_help_documents_tool_calls() {
    let out = Command::new(escurel_bin())
        .args(["run", "lineage", "--help"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let help = String::from_utf8_lossy(&out.stdout);
    assert!(
        help.contains("tool_calls"),
        "`run lineage --help` must document `tool_calls`:\n{help}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn malformed_json_cli_args_are_rejected_before_rpc() {
    let (addr, captured, task) = spawn_mcp_capture(|_req, _rpc| json!({})).await;
    let url = format!("http://{addr}");
    let root = TempDir::new().unwrap();

    for args in [
        vec![
            "event",
            "capture",
            "--title",
            "t",
            "--body",
            "b",
            "--provenance",
            "{bad",
            "--server",
            &url,
        ],
        vec![
            "query", "instance", "q", "--params", "[1,2", "--server", &url,
        ],
        vec![
            "chat",
            "append",
            "-g",
            "g1",
            "--content",
            "hi",
            "--metadata",
            "{bad",
            "--server",
            &url,
        ],
    ] {
        let out = isolated_cmd(&root).args(&args).output().unwrap();
        assert!(
            !out.status.success(),
            "malformed JSON must be rejected for {args:?}, got stdout={}",
            String::from_utf8_lossy(&out.stdout)
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.to_ascii_lowercase().contains("json"),
            "expected clear JSON error for {args:?}, got stderr: {stderr}"
        );
    }

    let tool_calls = captured
        .lock()
        .unwrap()
        .iter()
        .filter_map(|r| serde_json::from_slice::<Value>(&r.body).ok())
        .filter(|v| v["method"] == "tools/call")
        .count();
    assert_eq!(tool_calls, 0, "malformed JSON must not reach RPC");

    task.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn export_as_html_with_format_json_succeeds_with_and_without_out() {
    let (addr, _captured, task) = spawn_mcp_capture(|_req, _rpc| {
        json!({
            "page_id": "markdown/instances/dashboard/sales.md",
            "format": "html",
            "html": "<!DOCTYPE html><html><body><h1>Sales</h1></body></html>",
            "had_errors": false,
            "viz_errors": []
        })
    })
    .await;
    let url = format!("http://{addr}");
    let root = TempDir::new().unwrap();

    // 1. `escurel export <page> --as html --format json` (without --out) returns JSON with `html`.
    let out_inline = isolated_cmd(&root)
        .args([
            "export",
            "markdown/instances/dashboard/sales.md",
            "--as",
            "html",
            "--format",
            "json",
            "--server",
            &url,
        ])
        .output()
        .unwrap();
    assert!(
        out_inline.status.success(),
        "export --as html --format json failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out_inline.stdout),
        String::from_utf8_lossy(&out_inline.stderr)
    );
    let inline_json: Value = serde_json::from_slice(&out_inline.stdout).unwrap();
    assert_eq!(inline_json["format"], "html");
    assert!(
        inline_json["html"]
            .as_str()
            .is_some_and(|h| h.contains("<h1>Sales</h1>")),
        "JSON output must carry HTML document: {inline_json}"
    );

    // 2. `escurel export <page> --as html --out <file> --format json` writes file and emits valid JSON.
    let html_file = root.path().join("sales.html");
    let out_file = isolated_cmd(&root)
        .args([
            "export",
            "markdown/instances/dashboard/sales.md",
            "--as",
            "html",
            "--out",
            html_file.to_str().unwrap(),
            "--format",
            "json",
            "--server",
            &url,
        ])
        .output()
        .unwrap();
    assert!(
        out_file.status.success(),
        "export --as html --out ... --format json failed:\nstderr: {}",
        String::from_utf8_lossy(&out_file.stderr)
    );
    let file_json: Value = serde_json::from_slice(&out_file.stdout).unwrap();
    assert_eq!(file_json["format"], "html");
    assert_eq!(file_json["out"], html_file.display().to_string());
    assert!(
        std::fs::read_to_string(&html_file)
            .unwrap()
            .contains("<h1>Sales</h1>")
    );

    task.abort();
}

#[test]
fn connect_agy_cli_writes_distinct_workspace_scoped_skills() {
    let root = TempDir::new().unwrap();
    let init = isolated_cmd(&root)
        .args(["init", "--workspace", "personal", "--provider", "zero"])
        .output()
        .unwrap();
    assert!(init.status.success());
    let add = isolated_cmd(&root)
        .args(["workspace", "add", "acme-team"])
        .output()
        .unwrap();
    assert!(add.status.success());

    let c1 = isolated_cmd(&root)
        .args(["connect", "agy-cli", "--workspace", "personal"])
        .output()
        .unwrap();
    assert!(
        c1.status.success(),
        "{}",
        String::from_utf8_lossy(&c1.stderr)
    );
    let j1: Value = serde_json::from_slice(&c1.stdout).unwrap();

    let c2 = isolated_cmd(&root)
        .args(["connect", "agy-cli", "--workspace", "acme-team"])
        .output()
        .unwrap();
    assert!(
        c2.status.success(),
        "{}",
        String::from_utf8_lossy(&c2.stderr)
    );
    let j2: Value = serde_json::from_slice(&c2.stdout).unwrap();

    let p1 = root
        .path()
        .join(".gemini/config/skills/escurel-kb-personal/SKILL.md");
    let p2 = root
        .path()
        .join(".gemini/config/skills/escurel-kb-acme-team/SKILL.md");
    assert_eq!(j1["skill_path"], p1.display().to_string(), "{j1}");
    assert_eq!(j2["skill_path"], p2.display().to_string(), "{j2}");
    assert!(p1.is_file(), "missing {}", p1.display());
    assert!(p2.is_file(), "missing {}", p2.display());
    assert!(
        std::fs::read_to_string(&p1)
            .unwrap()
            .contains("escurel-personal")
    );
    assert!(
        std::fs::read_to_string(&p2)
            .unwrap()
            .contains("escurel-acme-team")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn admin_pack_list_does_not_require_ignored_tenant_flag() {
    let (addr, _captured, task) = spawn_mcp_capture(|_req, _rpc| json!({ "packs": [] })).await;
    let url = format!("http://{addr}");
    let root = TempDir::new().unwrap();

    let out = isolated_cmd(&root)
        .args(["admin", "pack", "list", "--server", &url])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "`admin pack list` should work without ignored --tenant:\nstderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let val: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(val["packs"], json!([]));

    task.abort();
}
