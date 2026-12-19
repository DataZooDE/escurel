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

fn escurel_server_bin() -> PathBuf {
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

    // 4. tools/list under `personal` profile: <= 10 tools & < 8 KB JSON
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
    assert!(
        !tools.is_empty() && tools.len() <= 10,
        "expected <= 10 tools under personal profile, got {}: {list_resp}",
        tools.len()
    );
    let tools_json_bytes = serde_json::to_vec(&list_resp["result"]).unwrap().len();
    assert!(
        tools_json_bytes < 8192,
        "expected tools/list result < 8192 bytes, got {tools_json_bytes}"
    );
    let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
    assert!(
        names.contains(&"update_page"),
        "missing update_page: {names:?}"
    );
    assert!(names.contains(&"search"), "missing search: {names:?}");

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
