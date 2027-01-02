//! Unit tests for `cli_bridge`, split by domain.

use std::collections::HashMap;
use std::io::{Read as _, Write as _};
use std::path::Path;
use std::time::Duration;

use super::capture::bounded_markdown_filename;
use super::paths::{
    connect_first_loopback, parse_loopback_http_host_port, replace_file_atomic_fallback,
};
use super::targets::{parse_mcp_http_response, send_http_mcp_post};
use super::*;

mod capture_http;
mod capture_oauth_drop;
mod detect_and_embedding;
mod paths_and_process;
mod runner;
mod sync;
mod targets_and_mcp;

fn map_env(pairs: &[(&str, &str)]) -> impl EnvLookup {
    let map: HashMap<String, String> = pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    move |key: &str| map.get(key).cloned()
}

// --- CLI runner integration with fake executable ---

#[cfg(unix)]
static CLI_SCRIPT_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

// --- call_local_mcp (RED tests) ---

fn write_test_token_0600(path: &Path, token: &str) {
    std::fs::write(path, token).expect("write token");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).expect("chmod 0600");
    }
}

fn write_test_server_lock(data_dir: &Path, url: &str) {
    let lock_body = serde_json::json!({
        "pid": std::process::id(),
        "url": url,
        "workspaces": ["personal", "acme-team"],
        "started_at": "2026-12-20T00:00:00Z"
    });
    std::fs::write(
        data_dir.join("server.lock"),
        serde_json::to_string(&lock_body).unwrap(),
    )
    .expect("write server.lock");
}

fn spawn_mock_mcp_server(
    response_bytes: Vec<u8>,
) -> (
    String,
    std::sync::mpsc::Receiver<String>,
    std::thread::JoinHandle<()>,
) {
    use std::io::BufRead as _;
    use std::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock mcp");
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = std::sync::mpsc::channel();
    let handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
        let mut raw = String::new();
        let mut content_length = 0usize;
        loop {
            let mut line = String::new();
            let n = reader.read_line(&mut line).expect("read header");
            if n == 0 || line == "\r\n" || line == "\n" {
                raw.push_str(&line);
                break;
            }
            if let Some((k, v)) = line.split_once(':')
                && k.trim().eq_ignore_ascii_case("content-length")
            {
                content_length = v.trim().parse().unwrap_or(0);
            }
            raw.push_str(&line);
        }
        let mut body = vec![0u8; content_length];
        if content_length > 0 {
            reader.read_exact(&mut body).expect("read body");
            raw.push_str(&String::from_utf8_lossy(&body));
        }
        let _ = tx.send(raw);
        let _ = stream.write_all(&response_bytes);
        let _ = stream.flush();
    });
    (format!("http://127.0.0.1:{port}"), rx, handle)
}

#[cfg(unix)]
fn write_script(path: &Path, body: &str) {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::write(path, body).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}
