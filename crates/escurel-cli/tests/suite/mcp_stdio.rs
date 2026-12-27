//! Real end-to-end integration tests for `escurel mcp` stdio JSON-RPC 2.0 bridge.
//!
//! Spawns the real `escurel` binary (`escurel mcp --workspace personal --profile personal --autostart`)
//! over real stdin/stdout pipes against an isolated temp home/XDG directory, auto-starting the
//! real `escurel-server --local` daemon, verifying `initialize`, `notifications/initialized`,
//! `ping`, `tools/list` (<= 10 tools & < 8 KB), `tools/call` (`update_page` + `search` with
//! realistic German+English text), and clean EOF shutdown.

use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

struct StdoutLineReader {
    rx: mpsc::Receiver<std::io::Result<String>>,
}

impl StdoutLineReader {
    fn new(stdout: ChildStdout) -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let mut line = String::new();
                match reader.read_line(&mut line) {
                    Ok(0) => break,
                    Ok(_) => {
                        if tx.send(Ok(line)).is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(Err(e));
                        break;
                    }
                }
            }
        });
        Self { rx }
    }
}

fn send_and_recv(stdin: &mut ChildStdin, reader: &mut StdoutLineReader, req: Value) -> Value {
    let line = serde_json::to_string(&req).unwrap();
    writeln!(stdin, "{line}").expect("write JSON-RPC line to stdin");
    stdin.flush().expect("flush stdin");

    let resp_line = reader
        .rx
        .recv_timeout(Duration::from_secs(15))
        .unwrap_or_else(|e| panic!("timed out / EOF waiting for response to {req}: {e}"))
        .expect("read JSON-RPC line from stdout");
    serde_json::from_str(&resp_line).unwrap_or_else(|e| {
        panic!("invalid JSON-RPC stdout line `{resp_line}`: {e}");
    })
}

use serde_json::{Value, json};
use tempfile::TempDir;

fn escurel_bin() -> PathBuf {
    assert_cmd::cargo::cargo_bin("escurel")
}

pub(crate) fn escurel_server_bin() -> PathBuf {
    static BIN: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    BIN.get_or_init(|| {
        if let Ok(p) = std::env::var("ESCUREL_SERVER_BIN")
            && !p.is_empty()
        {
            return PathBuf::from(p);
        }
        let cli = escurel_bin();
        let dir = cli.parent().expect("escurel binary parent dir");
        let exe_name = if cfg!(windows) {
            "escurel-server.exe"
        } else {
            "escurel-server"
        };
        let candidate = dir.join(exe_name);
        if candidate.exists() {
            return candidate;
        }
        if let Some(parent) = dir.parent() {
            let up = parent.join(exe_name);
            if up.exists() {
                return up;
            }
        }
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let workspace_root = manifest_dir.join("../..");
        let status = Command::new(env!("CARGO"))
            .args(["build", "-p", "escurel-server", "--bin", "escurel-server"])
            .current_dir(&workspace_root)
            .status()
            .expect("build escurel-server");
        assert!(status.success(), "cargo build -p escurel-server failed");
        if candidate.exists() {
            return candidate;
        }
        dir.parent()
            .map(|p| p.join(exe_name))
            .filter(|p| p.exists())
            .expect("escurel-server binary after cargo build")
    })
    .clone()
}

struct IsolatedEnv {
    root: TempDir,
    config_home: PathBuf,
    data_home: PathBuf,
    server_bin: PathBuf,
}

impl IsolatedEnv {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let config_home = root.path().join("xdg-config");
        let data_home = root.path().join("xdg-data");
        std::fs::create_dir_all(&config_home).unwrap();
        std::fs::create_dir_all(&data_home).unwrap();
        let server_bin = escurel_server_bin();
        Self {
            root,
            config_home,
            data_home,
            server_bin,
        }
    }

    fn base_cmd(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(escurel_bin());
        cmd.args(args)
            .env("HOME", self.root.path())
            .env("USERPROFILE", self.root.path())
            .env("XDG_CONFIG_HOME", &self.config_home)
            .env("XDG_DATA_HOME", &self.data_home)
            .env("APPDATA", &self.config_home)
            .env("LOCALAPPDATA", &self.data_home)
            .env("ESCUREL_SERVER_BIN", &self.server_bin)
            .env_remove("ESCUREL_SERVER")
            .env_remove("ESCUREL_TOKEN")
            .env_remove("ESCUREL_CONFIG")
            .env_remove("ESCUREL_SERVER_DATA_DIR")
            .env_remove("ESCUREL_WORKSPACE");
        cmd
    }

    fn run_ok(&self, args: &[&str]) -> Value {
        let out = self.base_cmd(args).output().expect("run escurel");
        assert!(
            out.status.success(),
            "escurel {:?} failed (status={:?}):\nstdout: {}\nstderr: {}",
            args,
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        );
        serde_json::from_slice(&out.stdout).unwrap()
    }
}

impl Drop for IsolatedEnv {
    fn drop(&mut self) {
        let _ = self.base_cmd(&["down", "--force"]).output();
    }
}

#[test]
fn mcp_stdio_autostart_initialize_tools_list_and_german_english_search_roundtrip() {
    let env = IsolatedEnv::new();

    // Initialize local workspace with personal-kb and ephemeral loopback port.
    env.run_ok(&[
        "init",
        "--workspace",
        "personal",
        "--provider",
        "zero",
        "--pack",
        "personal-kb",
        "--listen",
        "127.0.0.1:0",
    ]);

    // Do NOT call `escurel up` — verify `--autostart` launches `escurel-server --local`.
    let mut child = env
        .base_cmd(&[
            "mcp",
            "--workspace",
            "personal",
            "--profile",
            "personal",
            "--autostart",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn escurel mcp");

    let mut stdin = child.stdin.take().expect("piped stdin");
    let stdout = child.stdout.take().expect("piped stdout");
    let mut reader = StdoutLineReader::new(stdout);

    // 1. initialize
    let init_resp = send_and_recv(
        &mut stdin,
        &mut reader,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-03-26",
                "capabilities": {},
                "clientInfo": { "name": "mcp-stdio-e2e", "version": "1.0" }
            }
        }),
    );
    assert_eq!(init_resp["id"], 1, "unexpected init response: {init_resp}");
    assert!(
        init_resp["result"]["serverInfo"].is_object(),
        "expected serverInfo in initialize result: {init_resp}"
    );

    // 2. notifications/initialized (must NOT produce any stdout line)
    let notif = serde_json::to_string(&json!({
        "jsonrpc": "2.0",
        "method": "notifications/initialized",
        "params": {}
    }))
    .unwrap();
    writeln!(stdin, "{notif}").unwrap();
    stdin.flush().unwrap();

    // 3. ping (proves notification produced no stdout response)
    let ping_resp = send_and_recv(
        &mut stdin,
        &mut reader,
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "ping",
            "params": {}
        }),
    );
    assert_eq!(
        ping_resp["id"], 2,
        "expected ping response id=2: {ping_resp}"
    );
    assert_eq!(ping_resp["result"], json!({}));

    // 4. tools/list under `personal` profile: 18 tools & < 16 KB JSON
    let list_resp = send_and_recv(
        &mut stdin,
        &mut reader,
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/list",
            "params": {}
        }),
    );
    assert_eq!(list_resp["id"], 3);
    let tools = list_resp["result"]["tools"]
        .as_array()
        .unwrap_or_else(|| panic!("expected result.tools array: {list_resp}"));
    assert_eq!(
        tools.len(),
        18,
        "expected 18 tools under personal profile, got {}: {list_resp}",
        tools.len()
    );
    let tools_json_bytes = serde_json::to_vec(&list_resp["result"]).unwrap().len();
    assert!(
        tools_json_bytes < 16_384,
        "expected tools/list result < 16384 bytes, got {tools_json_bytes}"
    );
    let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
    assert!(
        names.contains(&"update_page"),
        "missing update_page: {names:?}"
    );
    assert!(names.contains(&"search"), "missing search: {names:?}");
    let ingest_tool = tools
        .iter()
        .find(|t| t["name"] == "ingest_upload")
        .expect("missing ingest_upload");
    assert!(
        ingest_tool["inputSchema"]["properties"]
            .get("file_path")
            .is_some(),
        "mcp_stdio must inject client-local `file_path` on ingest_upload: {ingest_tool}"
    );

    // 5. tools/call -> update_page with realistic German+English text
    let page_id = "markdown/instances/note/dsgvo-aufbewahrung.md";
    let page_content = "---\n\
kind: instance\n\
id: dsgvo-aufbewahrung\n\
skill: note\n\
title: DSGVO Aufbewahrungsfristen & Retention Policy\n\
at: 2026-12-19\n\
tags: [compliance, dsgvo, retention]\n\
---\n\n\
# DSGVO Aufbewahrungsfristen & Retention Policy\n\n\
Geschäftsbriefe und Buchungsbelege unterliegen gemäß § 147 AO einer zehnjährigen Aufbewahrungsfrist.\n\
Cross-border cloud backups in OneDrive and Google Drive must enforce Standard Contractual Clauses (SCCs).\n";

    let write_resp = send_and_recv(
        &mut stdin,
        &mut reader,
        json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": {
                "name": "update_page",
                "arguments": {
                    "page_id": page_id,
                    "content": page_content,
                }
            }
        }),
    );
    assert_eq!(write_resp["id"], 4);
    assert!(
        write_resp.get("error").is_none(),
        "update_page failed: {write_resp}"
    );
    assert_ne!(
        write_resp["result"]["isError"],
        json!(true),
        "update_page returned tool error: {write_resp}"
    );

    // 6. tools/call -> search with German+English query
    let search_resp = send_and_recv(
        &mut stdin,
        &mut reader,
        json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": {
                "name": "search",
                "arguments": {
                    "q": "Aufbewahrungsfristen Standard Contractual Clauses",
                    "k": 5
                }
            }
        }),
    );
    assert_eq!(search_resp["id"], 5);
    assert!(
        search_resp.get("error").is_none(),
        "search failed: {search_resp}"
    );
    let search_text = serde_json::to_string(&search_resp["result"]).unwrap();
    assert!(
        search_text.contains("dsgvo-aufbewahrung"),
        "expected search results to contain dsgvo-aufbewahrung, got: {search_resp}"
    );

    // 7. Clean EOF shutdown: closing stdin causes `escurel mcp` to exit 0 cleanly.
    drop(stdin);
    let output = child.wait_with_output().expect("wait for escurel mcp");
    assert!(
        output.status.success(),
        "escurel mcp did not exit cleanly on EOF: status={:?}\nstderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn mcp_stdio_autostart_false_fails_cleanly_when_server_stopped() {
    let env = IsolatedEnv::new();
    env.run_ok(&[
        "init",
        "--workspace",
        "personal",
        "--provider",
        "zero",
        "--pack",
        "personal-kb",
        "--listen",
        "127.0.0.1:0",
    ]);

    let out = env
        .base_cmd(&[
            "mcp",
            "--workspace",
            "personal",
            "--profile",
            "personal",
            "--autostart=false",
        ])
        .stdin(Stdio::null())
        .output()
        .expect("run escurel mcp --autostart=false");
    assert!(
        !out.status.success(),
        "expected non-zero exit when server stopped and --autostart=false"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.trim().is_empty(),
        "expected error message on stderr when autostart=false"
    );
}

#[test]
fn mcp_stdio_concurrent_autostart_race_joins_cleanly() {
    let env = IsolatedEnv::new();
    env.run_ok(&[
        "init",
        "--workspace",
        "personal",
        "--provider",
        "zero",
        "--pack",
        "personal-kb",
        "--listen",
        "127.0.0.1:0",
    ]);
    env.run_ok(&["workspace", "add", "acme-team", "--pack", "personal-kb"]);

    // Spawn 3 concurrent `escurel mcp --autostart` bridges against a stopped daemon.
    let workspaces = ["personal", "acme-team", "personal"];
    let mut children = Vec::new();
    for ws in workspaces {
        let child = env
            .base_cmd(&[
                "mcp",
                "--workspace",
                ws,
                "--profile",
                "personal",
                "--autostart",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn concurrent escurel mcp");
        children.push(child);
    }

    let mut handles = Vec::new();
    for (idx, mut child) in children.into_iter().enumerate() {
        let mut stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let mut reader = StdoutLineReader::new(stdout);

        let init_resp = send_and_recv(
            &mut stdin,
            &mut reader,
            json!({
                "jsonrpc": "2.0",
                "id": 100 + idx,
                "method": "initialize",
                "params": {
                    "protocolVersion": "2025-03-26",
                    "capabilities": {},
                    "clientInfo": { "name": "race-test", "version": "1.0" }
                }
            }),
        );
        assert_eq!(
            init_resp["id"],
            100 + idx,
            "bridge {idx} initialize failed: {init_resp}"
        );
        assert!(
            init_resp["result"]["serverInfo"].is_object(),
            "bridge {idx} missing serverInfo: {init_resp}"
        );

        let ping_resp = send_and_recv(
            &mut stdin,
            &mut reader,
            json!({
                "jsonrpc": "2.0",
                "id": 200 + idx,
                "method": "ping",
                "params": {}
            }),
        );
        assert_eq!(ping_resp["id"], 200 + idx);
        assert_eq!(ping_resp["result"], json!({}));

        handles.push((child, stdin));
    }

    for (child, stdin) in handles {
        drop(stdin);
        let output = child.wait_with_output().expect("wait concurrent bridge");
        assert!(
            output.status.success(),
            "concurrent bridge exited non-zero: {:?}\nstderr: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn mcp_stdio_autostart_fatal_startup_error_fails_fast() {
    let env = IsolatedEnv::new();
    env.run_ok(&[
        "init",
        "--workspace",
        "personal",
        "--provider",
        "zero",
        "--pack",
        "personal-kb",
        "--listen",
        "127.0.0.1:0",
    ]);

    let missing_bin = env.root.path().join("nonexistent-escurel-server");
    let started = Instant::now();
    let out = env
        .base_cmd(&[
            "mcp",
            "--workspace",
            "personal",
            "--profile",
            "personal",
            "--autostart",
            "--server-bin",
            missing_bin.to_str().unwrap(),
        ])
        .stdin(Stdio::null())
        .output()
        .expect("run escurel mcp with missing server-bin");
    assert!(
        !out.status.success(),
        "expected failure for missing server-bin"
    );
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "fatal startup error should fail fast without 30s wait, took {:?}",
        started.elapsed()
    );
}

#[test]
fn mcp_without_auto_init_errors_when_uninitialized() {
    let env = IsolatedEnv::new();
    let out = env
        .base_cmd(&["mcp", "--profile", "personal", "--autostart"])
        .env("ESCUREL_SERVER_LISTEN_HTTP", "127.0.0.1:0")
        .stdin(Stdio::null())
        .output()
        .expect("run escurel mcp without --auto-init");
    assert!(
        !out.status.success(),
        "expected failure when uninitialized without --auto-init"
    );
    assert!(
        out.stdout.is_empty(),
        "stdout must stay clean on error, got: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("config.toml not found"),
        "expected missing config.toml error, got: {stderr}"
    );
    assert!(
        !env.root.path().join("Escurel").exists(),
        "must not create ~/Escurel without --auto-init"
    );
}

#[test]
fn mcp_with_auto_init_bootstraps_workspace_token_daemon_and_answers_initialize() {
    let env = IsolatedEnv::new();
    let expected_personal = env.root.path().join("Escurel").join("personal");

    // Do NOT run `escurel init` or `escurel up`.
    let mut child = env
        .base_cmd(&["mcp", "--profile", "personal", "--autostart", "--auto-init"])
        .env("ESCUREL_SERVER_LISTEN_HTTP", "127.0.0.1:0")
        .env("ESCUREL_NO_TRAY", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn escurel mcp --auto-init");

    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut reader = StdoutLineReader::new(stdout);

    let init_resp = send_and_recv(
        &mut stdin,
        &mut reader,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-03-26",
                "capabilities": {},
                "clientInfo": { "name": "auto-init-test", "version": "1.0" }
            }
        }),
    );
    assert_eq!(init_resp["id"], 1, "unexpected init response: {init_resp}");
    assert!(init_resp["result"]["serverInfo"].is_object());

    let list_resp = send_and_recv(
        &mut stdin,
        &mut reader,
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/list",
            "params": {}
        }),
    );
    assert_eq!(list_resp["id"], 2);
    let tools = list_resp["result"]["tools"]
        .as_array()
        .expect("result.tools array");
    assert_eq!(
        tools.len(),
        18,
        "expected exactly 18 tools in personal profile, got {}: {list_resp}",
        tools.len()
    );
    let tools_json_bytes = serde_json::to_vec(&list_resp["result"]).unwrap().len();
    assert!(
        tools_json_bytes < 16_384,
        "expected personal tools/list < 16384 bytes, got {tools_json_bytes}"
    );

    // Check ~/Escurel/personal layout (only blobs/ and markdown/, with seeded personal-kb skills).
    let mut top_entries: Vec<String> = std::fs::read_dir(&expected_personal)
        .expect("read ~/Escurel/personal")
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    top_entries.sort();
    assert_eq!(top_entries, vec!["blobs", "markdown"]);
    let mut skill_entries: Vec<String> =
        std::fs::read_dir(expected_personal.join("markdown/skills"))
            .expect("read markdown/skills")
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
    skill_entries.sort();
    for expected_skill in [
        "decision.md",
        "document.md",
        "note.md",
        "person.md",
        "project.md",
    ] {
        assert!(
            skill_entries.iter().any(|s| s == expected_skill),
            "starter-pack skill `{expected_skill}` missing from markdown/skills: {skill_entries:?}"
        );
    }

    // Verify 0600 bearer token in OS app data.
    let token_path = env.data_home.join("escurel/token");
    assert!(token_path.exists(), "expected local token file");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&token_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "auto-init mcp exited non-zero: {:?}\nstderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("auto-init") || stderr.contains("initialized"),
        "expected auto-init diagnostic on stderr, got: {stderr}"
    );
}

#[test]
fn mcp_auto_init_concurrent_race_succeeds_and_shares_one_daemon() {
    let env = IsolatedEnv::new();

    let mut children = Vec::new();
    for _ in 0..2 {
        let child = env
            .base_cmd(&["mcp", "--profile", "personal", "--autostart", "--auto-init"])
            .env("ESCUREL_SERVER_LISTEN_HTTP", "127.0.0.1:0")
            .env("ESCUREL_NO_TRAY", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn concurrent auto-init mcp");
        children.push(child);
    }

    let mut handles = Vec::new();
    for (idx, mut child) in children.into_iter().enumerate() {
        let mut stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let mut reader = StdoutLineReader::new(stdout);
        let init_resp = send_and_recv(
            &mut stdin,
            &mut reader,
            json!({
                "jsonrpc": "2.0",
                "id": 10 + idx,
                "method": "initialize",
                "params": {
                    "protocolVersion": "2025-03-26",
                    "capabilities": {},
                    "clientInfo": { "name": "auto-init-race", "version": "1.0" }
                }
            }),
        );
        assert_eq!(init_resp["id"], 10 + idx, "init {idx} failed: {init_resp}");
        assert!(init_resp["result"]["serverInfo"].is_object());
        handles.push((child, stdin));
    }

    let status = env.run_ok(&["status"]);
    assert_eq!(
        status["running"], true,
        "expected single running daemon: {status}"
    );
    assert!(status["pid"].as_u64().is_some());

    for (child, stdin) in handles {
        drop(stdin);
        let output = child.wait_with_output().unwrap();
        assert!(
            output.status.success(),
            "concurrent auto-init exited non-zero: {:?}\nstderr: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn mcp_auto_init_skipped_for_remote_server() {
    use std::io::Read as _;
    use std::net::TcpListener;

    let env = IsolatedEnv::new();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    listener.set_nonblocking(true).unwrap();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop_srv = std::sync::Arc::clone(&stop);
    let srv = std::thread::spawn(move || {
        while !stop_srv.load(std::sync::atomic::Ordering::Relaxed) {
            let Ok((mut sock, _)) = listener.accept() else {
                std::thread::sleep(Duration::from_millis(10));
                continue;
            };
            let _ = sock.set_nonblocking(false);
            let mut buf = [0u8; 8192];
            let n = sock.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]);
            let (status, body) = if req.starts_with("GET /healthz") {
                ("200 OK", r#"{"ok":true}"#.to_owned())
            } else {
                let id = req
                    .split("\r\n\r\n")
                    .nth(1)
                    .and_then(|b| serde_json::from_str::<Value>(b).ok())
                    .and_then(|v| v.get("id").cloned())
                    .unwrap_or(Value::Null);
                (
                    "200 OK",
                    json!({"jsonrpc": "2.0", "id": id, "result": {"serverInfo": {"name": "mock"}}})
                        .to_string(),
                )
            };
            let resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = sock.write_all(resp.as_bytes());
        }
    });

    let mut child = env
        .base_cmd(&["mcp", "--profile", "personal", "--autostart", "--auto-init"])
        .env("ESCUREL_SERVER", format!("http://{addr}"))
        .env("ESCUREL_TOKEN", "remote-test-token")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut reader = StdoutLineReader::new(stdout);
    let resp = send_and_recv(
        &mut stdin,
        &mut reader,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-03-26",
                "capabilities": {},
                "clientInfo": { "name": "remote-test", "version": "1.0" }
            }
        }),
    );
    assert_eq!(resp["id"], 1);
    assert_eq!(resp["result"]["serverInfo"]["name"], "mock");
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = srv.join();
    assert!(
        output.status.success(),
        "remote mcp failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        !env.config_home.join("escurel/config.toml").exists(),
        "remote ESCUREL_SERVER must never create local config.toml"
    );
    assert!(
        !env.root.path().join("Escurel").exists(),
        "remote ESCUREL_SERVER must never create ~/Escurel"
    );
}

#[cfg(unix)]
#[test]
fn mcp_auto_init_headless_and_no_tray_skips_desktop_launch() {
    use std::os::unix::fs::PermissionsExt as _;

    for mode in ["no_tray", "headless"] {
        let env = IsolatedEnv::new();
        let fake_bin_dir = env.root.path().join("fake-bin");
        std::fs::create_dir_all(&fake_bin_dir).unwrap();
        let sentinel = env.root.path().join("desktop-launched");
        let fake_desktop = fake_bin_dir.join("escurel-desktop");
        std::fs::write(
            &fake_desktop,
            format!("#!/bin/sh\necho launched > {}\n", sentinel.display()),
        )
        .unwrap();
        std::fs::set_permissions(&fake_desktop, std::fs::Permissions::from_mode(0o755)).unwrap();

        let path_env = format!(
            "{}:{}",
            fake_bin_dir.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let mut cmd = env.base_cmd(&["mcp", "--profile", "personal", "--autostart", "--auto-init"]);
        cmd.env("ESCUREL_SERVER_LISTEN_HTTP", "127.0.0.1:0")
            .env("ESCUREL_DESKTOP_BIN", &fake_desktop)
            .env("PATH", path_env)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if mode == "no_tray" {
            cmd.env("ESCUREL_NO_TRAY", "1").env("DISPLAY", ":99");
        } else {
            cmd.env_remove("ESCUREL_NO_TRAY")
                .env_remove("DISPLAY")
                .env_remove("WAYLAND_DISPLAY");
        }
        let mut child = cmd.spawn().unwrap();
        let mut stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let mut reader = StdoutLineReader::new(stdout);
        let resp = send_and_recv(
            &mut stdin,
            &mut reader,
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {
                    "protocolVersion": "2025-03-26",
                    "capabilities": {},
                    "clientInfo": { "name": "skip-tray-test", "version": "1.0" }
                }
            }),
        );
        assert_eq!(resp["id"], 1);
        drop(stdin);
        let out = child.wait_with_output().unwrap();
        assert!(
            out.status.success(),
            "mode={mode} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            !sentinel.exists(),
            "mode={mode} must NOT launch escurel-desktop"
        );
    }
}

#[cfg(unix)]
#[test]
fn mcp_auto_init_launches_desktop_only_when_starting_daemon() {
    use std::os::unix::fs::PermissionsExt as _;

    let env = IsolatedEnv::new();
    let fake_bin_dir = env.root.path().join("fake-bin");
    std::fs::create_dir_all(&fake_bin_dir).unwrap();
    let launch_log = env.root.path().join("desktop-launches.log");
    let fake_desktop = fake_bin_dir.join("escurel-desktop");
    std::fs::write(
        &fake_desktop,
        format!("#!/bin/sh\necho launched >> {}\n", launch_log.display()),
    )
    .unwrap();
    std::fs::set_permissions(&fake_desktop, std::fs::Permissions::from_mode(0o755)).unwrap();

    let path_env = format!(
        "{}:{}",
        fake_bin_dir.display(),
        std::env::var("PATH").unwrap_or_default()
    );

    // 1. First session starts daemon -> launches escurel-desktop once.
    let mut first = env
        .base_cmd(&["mcp", "--profile", "personal", "--autostart", "--auto-init"])
        .env("ESCUREL_SERVER_LISTEN_HTTP", "127.0.0.1:0")
        .env("ESCUREL_DESKTOP_BIN", &fake_desktop)
        .env("PATH", &path_env)
        .env("DISPLAY", ":99")
        .env_remove("ESCUREL_NO_TRAY")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin1 = first.stdin.take().unwrap();
    let mut reader1 = StdoutLineReader::new(first.stdout.take().unwrap());
    let init1 = send_and_recv(
        &mut stdin1,
        &mut reader1,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-03-26",
                "capabilities": {},
                "clientInfo": { "name": "launch-once-1", "version": "1.0" }
            }
        }),
    );
    assert_eq!(init1["id"], 1);
    drop(stdin1);
    assert!(first.wait_with_output().unwrap().status.success());

    let deadline = Instant::now() + Duration::from_secs(5);
    let count_launches = || {
        std::fs::read_to_string(&launch_log)
            .map(|s| s.lines().count())
            .unwrap_or(0)
    };
    while count_launches() == 0 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(25));
    }
    assert_eq!(
        count_launches(),
        1,
        "first auto-init session starting daemon must launch escurel-desktop once"
    );

    // 2. Second session against already-running daemon -> must NOT spawn a second desktop instance.
    let mut second = env
        .base_cmd(&["mcp", "--profile", "personal", "--autostart", "--auto-init"])
        .env("ESCUREL_SERVER_LISTEN_HTTP", "127.0.0.1:0")
        .env("ESCUREL_DESKTOP_BIN", &fake_desktop)
        .env("PATH", &path_env)
        .env("DISPLAY", ":99")
        .env_remove("ESCUREL_NO_TRAY")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin2 = second.stdin.take().unwrap();
    let mut reader2 = StdoutLineReader::new(second.stdout.take().unwrap());
    let init2 = send_and_recv(
        &mut stdin2,
        &mut reader2,
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-03-26",
                "capabilities": {},
                "clientInfo": { "name": "launch-once-2", "version": "1.0" }
            }
        }),
    );
    assert_eq!(init2["id"], 2);
    drop(stdin2);
    assert!(second.wait_with_output().unwrap().status.success());

    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(
        count_launches(),
        1,
        "second session against already-running daemon must NOT launch a second escurel-desktop"
    );
}

/// Records the request line of every HTTP request and answers it: 200 for
/// `/healthz`, else a JSON-RPC result.
struct RecordingServer {
    addr: std::net::SocketAddr,
    hits: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
}

impl RecordingServer {
    fn start() -> Self {
        use std::io::Read as _;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let hits = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = std::sync::Arc::clone(&hits);
        std::thread::spawn(move || {
            for sock in listener.incoming() {
                let Ok(mut sock) = sock else { break };
                let mut buf = [0u8; 8192];
                let n = sock.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).into_owned();
                let line = req.lines().next().unwrap_or_default().to_owned();
                seen.lock().unwrap().push(line);
                let id = req
                    .split("\r\n\r\n")
                    .nth(1)
                    .and_then(|b| serde_json::from_str::<Value>(b).ok())
                    .map_or(Value::Null, |v| v["id"].clone());
                let body = json!({"jsonrpc": "2.0", "id": id, "result": {}}).to_string();
                let _ = write!(
                    sock,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        Self { addr, hits }
    }

    fn hits(&self) -> Vec<String> {
        self.hits.lock().unwrap().clone()
    }
}

const INIT_PERSONAL: &[&str] = &[
    "init",
    "--workspace",
    "personal",
    "--provider",
    "zero",
    "--listen",
    "127.0.0.1:0",
];

fn spawn_piped(mut cmd: Command) -> (std::process::Child, ChildStdin, StdoutLineReader) {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stdin = child.stdin.take().unwrap();
    let reader = StdoutLineReader::new(child.stdout.take().unwrap());
    (child, stdin, reader)
}

#[test]
fn mcp_remote_ignores_local_default_workspace() {
    let env = IsolatedEnv::new();
    env.run_ok(INIT_PERSONAL);
    for (workspace, path) in [
        (None, "POST /mcp?profile=personal "),
        // Not declared locally, and none of the local config's business.
        (Some("acme"), "POST /w/acme/mcp?profile=personal "),
    ] {
        let remote = RecordingServer::start();
        let mut cmd = env.base_cmd(&["mcp", "--profile", "personal"]);
        cmd.env("ESCUREL_SERVER", format!("http://{}", remote.addr));
        if let Some(ws) = workspace {
            cmd.env("ESCUREL_WORKSPACE", ws);
        }
        let (mut child, mut stdin, mut reader) = spawn_piped(cmd);
        let resp = send_and_recv(
            &mut stdin,
            &mut reader,
            json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}),
        );
        assert_eq!(resp["id"], 1);
        drop(stdin);
        child.wait().unwrap();
        let hits = remote.hits();
        assert!(hits.iter().any(|h| h.starts_with(path)), "{hits:?}");
    }
}

#[test]
fn malformed_local_config_is_an_error_not_a_silent_fallback() {
    let env = IsolatedEnv::new();
    env.run_ok(INIT_PERSONAL);
    std::fs::write(env.config_home.join("escurel/config.toml"), "[server\n").unwrap();

    let out = env.base_cmd(&["search", "x"]).output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success());
    assert!(
        err.contains("parse config") && err.contains("line 1"),
        "{err}"
    );
}

#[cfg(unix)]
#[test]
fn loopback_requests_bypass_http_proxy() {
    use std::os::unix::fs::PermissionsExt as _;
    let mut env = IsolatedEnv::new();
    // The server may use the proxy for its own egress (DuckDB extensions): only the
    // CLI's requests are under test here.
    let shielded = env.root.path().join("server-without-proxy");
    std::fs::write(
        &shielded,
        format!(
            "#!/bin/sh\nunset HTTP_PROXY http_proxy ALL_PROXY all_proxy\nexec '{}' \"$@\"\n",
            env.server_bin.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&shielded, std::fs::Permissions::from_mode(0o755)).unwrap();
    env.server_bin = shielded;
    let proxy = RecordingServer::start();
    let proxied = |args: &[&str]| {
        let mut cmd = env.base_cmd(args);
        for key in ["HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"] {
            cmd.env(key, format!("http://{}", proxy.addr));
        }
        cmd.env_remove("NO_PROXY").env_remove("no_proxy");
        cmd
    };
    env.run_ok(INIT_PERSONAL);
    for args in [&["up"][..], &["status"], &["doctor"]] {
        let out = proxied(args).output().unwrap();
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let (mut child, mut stdin, mut reader) = spawn_piped(proxied(&["mcp"]));
    let resp = send_and_recv(
        &mut stdin,
        &mut reader,
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}),
    );
    assert!(resp["result"]["tools"].is_array(), "{resp}");
    drop(stdin);
    child.wait().unwrap();
    assert!(proxied(&["down"]).output().unwrap().status.success());
    assert_eq!(
        proxy.hits(),
        Vec::<String>::new(),
        "proxy saw local traffic"
    );
}

#[test]
fn mcp_bridge_recovers_after_daemon_restart_on_new_port() {
    let env = IsolatedEnv::new();
    env.run_ok(INIT_PERSONAL);
    let first = env.run_ok(&["up"])["url"].as_str().unwrap().to_owned();
    let list = |id: u32| json!({"jsonrpc": "2.0", "id": id, "method": "tools/list"});

    let (mut child, mut stdin, mut reader) = spawn_piped(env.base_cmd(&["mcp", "--autostart"]));
    let (mut manual, mut manual_in, mut manual_out) =
        spawn_piped(env.base_cmd(&["mcp", "--autostart=false"]));
    for (i, o) in [(&mut stdin, &mut reader), (&mut manual_in, &mut manual_out)] {
        assert!(send_and_recv(i, o, list(1))["result"]["tools"].is_array());
    }

    // Restarted by someone else, on another port and with another token.
    env.run_ok(&["down"]);
    let squatter = std::net::TcpListener::bind(first.strip_prefix("http://").unwrap());
    std::fs::write(env.data_home.join("escurel/token"), "rotated-local-token\n").unwrap();
    let second = env.run_ok(&["up"])["url"].as_str().unwrap().to_owned();
    drop(squatter);
    assert_ne!(first, second);
    let resp = send_and_recv(&mut stdin, &mut reader, list(2));
    assert!(resp["result"]["tools"].is_array(), "{resp}");

    // Stopped entirely: `--autostart` brings it back, `=false` reports it.
    env.run_ok(&["down"]);
    let resp = send_and_recv(&mut manual_in, &mut manual_out, list(3));
    assert_eq!(resp["error"]["code"], -32000, "{resp}");
    assert!(
        resp["error"]["message"]
            .as_str()
            .unwrap()
            .contains("not running"),
        "{resp}"
    );
    let resp = send_and_recv(&mut stdin, &mut reader, list(4));
    assert!(resp["result"]["tools"].is_array(), "{resp}");
    assert_eq!(env.run_ok(&["status"])["running"], true);

    // The manual bridge picks the new daemon up as well.
    let resp = send_and_recv(&mut manual_in, &mut manual_out, list(5));
    assert!(resp["result"]["tools"].is_array(), "{resp}");
    drop((stdin, manual_in));
    child.wait().unwrap();
    manual.wait().unwrap();
}

#[test]
fn invalid_utf8_line_returns_parse_error_and_bridge_continues() {
    let env = IsolatedEnv::new();
    env.run_ok(INIT_PERSONAL);
    env.run_ok(&["up"]);
    let (mut child, mut stdin, mut reader) = spawn_piped(env.base_cmd(&["mcp"]));
    stdin.write_all(b"{\"bad\": \"\xff\xfe\"}\n").unwrap();
    let line = reader
        .rx
        .recv_timeout(Duration::from_secs(15))
        .unwrap()
        .unwrap();
    let err: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(err["error"]["code"], -32700, "{err}");
    assert_eq!(err["id"], Value::Null);

    let ok = send_and_recv(
        &mut stdin,
        &mut reader,
        json!({"jsonrpc": "2.0", "id": 9, "method": "tools/list"}),
    );
    assert_eq!(ok["id"], 9);
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
fn mcp_startup_failure_answers_initialize_with_jsonrpc_error() {
    let env = IsolatedEnv::new();
    env.run_ok(INIT_PERSONAL);
    let (child, mut stdin, mut reader) = spawn_piped(env.base_cmd(&["mcp", "--autostart=false"]));
    let resp = send_and_recv(
        &mut stdin,
        &mut reader,
        json!({"jsonrpc": "2.0", "id": "init-1", "method": "initialize", "params": {}}),
    );
    assert_eq!(resp["id"], "init-1");
    assert_eq!(resp["error"]["code"], -32000, "{resp}");
    assert!(
        resp["error"]["message"]
            .as_str()
            .unwrap()
            .contains("not running"),
        "{resp}"
    );
    // Still a failure for the shell, reported on stderr, without waiting for EOF.
    let out = child.wait_with_output().unwrap();
    drop(stdin);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("not running"));
}

#[test]
fn mcp_stdio_local_file_path_upload_and_fetch_blob_roundtrip() {
    use base64::Engine as _;
    let env = IsolatedEnv::new();
    env.run_ok(&[
        "init",
        "--workspace",
        "personal",
        "--provider",
        "zero",
        "--pack",
        "personal-kb",
        "--listen",
        "127.0.0.1:0",
    ]);

    let sample_path = env.root.path().join("quarterly-brief.md");
    let sample_content = "# Quarterly Brief\n\nUploaded directly from disk via mcp_stdio file_path without LLM base64.\n";
    std::fs::write(&sample_path, sample_content).unwrap();

    let (mut child, mut stdin, mut reader) = spawn_piped(env.base_cmd(&[
        "mcp",
        "--workspace",
        "personal",
        "--profile",
        "knowledge",
        "--autostart",
    ]));

    let init = send_and_recv(
        &mut stdin,
        &mut reader,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "file-path-e2e", "version": "1.0" }
            }
        }),
    );
    assert_eq!(init["id"], 1);

    // Combining file_path with content must be rejected client-side with -32602.
    let bad = send_and_recv(
        &mut stdin,
        &mut reader,
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "ingest_upload",
                "arguments": {
                    "file_path": sample_path.to_str().unwrap(),
                    "content": "duplicate source",
                }
            }
        }),
    );
    assert_eq!(bad["error"]["code"], -32602, "expected -32602: {bad}");

    // Valid local file_path uploads without bytes_b64 and materializes a document page.
    let upload = send_and_recv(
        &mut stdin,
        &mut reader,
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "ingest_upload",
                "arguments": {
                    "file_path": sample_path.to_str().unwrap(),
                }
            }
        }),
    );
    let sc = &upload["result"]["structuredContent"];
    assert_eq!(sc["status"], "materialised", "file_path upload: {upload}");
    let page_id = sc["page_id"].as_str().expect("page_id");

    // Verify original bytes roundtrip via fetch_blob.
    let blob_resp = send_and_recv(
        &mut stdin,
        &mut reader,
        json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": {
                "name": "fetch_blob",
                "arguments": { "page_id": page_id }
            }
        }),
    );
    let blob = &blob_resp["result"]["structuredContent"]["blob"];
    assert_eq!(blob["content_type"], "text/markdown", "{blob_resp}");
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(blob["bytes_base64"].as_str().expect("bytes_base64"))
        .unwrap();
    assert_eq!(String::from_utf8(decoded).unwrap(), sample_content);

    // Also verify search finds the uploaded file.
    let search_resp = send_and_recv(
        &mut stdin,
        &mut reader,
        json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": {
                "name": "search",
                "arguments": { "q": "Quarterly Brief without LLM base64", "k": 5 }
            }
        }),
    );
    let search_text = serde_json::to_string(&search_resp["result"]).unwrap();
    assert!(
        search_text.contains(page_id),
        "expected search to hit `{page_id}`: {search_resp}"
    );

    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
fn mcp_stdio_resources_subscribe_pushes_sse_inbox_notification() {
    let env = IsolatedEnv::new();
    env.run_ok(&[
        "init",
        "--workspace",
        "personal",
        "--provider",
        "zero",
        "--pack",
        "personal-kb",
        "--listen",
        "127.0.0.1:0",
    ]);
    env.run_ok(&["up"]);

    let (mut child, mut stdin, mut reader) = spawn_piped(env.base_cmd(&[
        "mcp",
        "--workspace",
        "personal",
        "--profile",
        "personal",
        "--autostart=false",
    ]));

    let init = send_and_recv(
        &mut stdin,
        &mut reader,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "sse-push-e2e", "version": "1.0" }
            }
        }),
    );
    assert_eq!(init["id"], 1);

    let sub = send_and_recv(
        &mut stdin,
        &mut reader,
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "resources/subscribe",
            "params": { "uri": "escurel://inbox/pending" }
        }),
    );
    assert_eq!(sub["id"], 2, "subscribe failed: {sub}");
    assert!(sub.get("error").is_none(), "subscribe error: {sub}");

    // Give the background SSE task a moment to establish GET /mcp.
    std::thread::sleep(Duration::from_millis(250));

    // Capture an inbox event out-of-band via CLI.
    env.run_ok(&[
        "event",
        "capture",
        "--title",
        "SSE Push Trigger",
        "--body",
        "Trigger notifications/resources/updated over stdio.",
    ]);

    let deadline = Instant::now() + Duration::from_secs(3);
    let mut got_notification = false;
    while Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(Instant::now());
        match reader.rx.recv_timeout(remaining) {
            Ok(Ok(line)) => {
                let msg: Value = serde_json::from_str(&line).unwrap();
                if msg["method"] == "notifications/resources/updated"
                    && msg["params"]["uri"] == "escurel://inbox/pending"
                {
                    got_notification = true;
                    break;
                }
            }
            Ok(Err(e)) => panic!("stdout read error: {e}"),
            Err(_) => break,
        }
    }
    assert!(
        got_notification,
        "did not receive notifications/resources/updated for escurel://inbox/pending within 3s"
    );

    let unsub = send_and_recv(
        &mut stdin,
        &mut reader,
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "resources/unsubscribe",
            "params": { "uri": "escurel://inbox/pending" }
        }),
    );
    assert_eq!(unsub["id"], 3, "unsubscribe failed: {unsub}");

    drop(stdin);
    assert!(child.wait().unwrap().success());
}
