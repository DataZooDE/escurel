//! Real end-to-end integration tests for live RFC 8628 `escurel mirror login`
//! and `escurel doctor` cloud peer checks against real local HTTP OAuth +
//! Google Drive API servers.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};

fn escurel_bin() -> PathBuf {
    assert_cmd::cargo::cargo_bin("escurel")
}

fn escurel_server_bin() -> PathBuf {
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
}

struct IsolatedCli {
    root: TempDir,
    config_home: PathBuf,
    data_home: PathBuf,
    server_bin: PathBuf,
}

impl IsolatedCli {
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

    fn cmd(&self, args: &[&str]) -> std::process::Output {
        Command::new(escurel_bin())
            .args(args)
            .env("HOME", self.root.path())
            .env("XDG_CONFIG_HOME", &self.config_home)
            .env("XDG_DATA_HOME", &self.data_home)
            .env("ESCUREL_SERVER_BIN", &self.server_bin)
            .env_remove("ESCUREL_SERVER")
            .env_remove("ESCUREL_TOKEN")
            .env_remove("ESCUREL_CONFIG")
            .env_remove("ESCUREL_SERVER_DATA_DIR")
            .output()
            .expect("run escurel CLI")
    }

    fn run_json(&self, args: &[&str]) -> Value {
        let out = self.cmd(args);
        assert!(
            out.status.success(),
            "escurel {:?} failed (status={:?}):\nstdout: {}\nstderr: {}",
            args,
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        );
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
            panic!(
                "invalid JSON stdout from escurel {:?}: {e}\nstdout: {}",
                args,
                String::from_utf8_lossy(&out.stdout)
            )
        })
    }

    fn config_path(&self) -> PathBuf {
        self.config_home.join("escurel/config.toml")
    }

    fn data_dir(&self) -> PathBuf {
        self.data_home.join("escurel")
    }
}

#[derive(Debug, Clone)]
struct HttpRequest {
    method: String,
    path: String,
    query: HashMap<String, String>,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

struct HttpResponse {
    status: u16,
    reason: &'static str,
    body: Vec<u8>,
}

impl HttpResponse {
    fn json(status: u16, value: Value) -> Self {
        let reason = match status {
            200 => "OK",
            400 => "Bad Request",
            401 => "Unauthorized",
            403 => "Forbidden",
            404 => "Not Found",
            _ => "Error",
        };
        Self {
            status,
            reason,
            body: serde_json::to_vec(&value).unwrap(),
        }
    }
}

async fn read_http_request(stream: &mut TcpStream) -> Option<HttpRequest> {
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
    let req_line = lines.next()?;
    let mut parts = req_line.split_whitespace();
    let method = parts.next()?.to_owned();
    let target = parts.next()?.to_owned();
    let mut headers = HashMap::new();
    let mut content_length = 0usize;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let k = k.trim().to_ascii_lowercase();
            let v = v.trim().to_owned();
            if k == "content-length" {
                content_length = v.parse::<usize>().unwrap_or(0);
            }
            headers.insert(k, v);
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
    let (path, query_str) = target.split_once('?').unwrap_or((&target, ""));
    let query = parse_form_str(query_str);
    Some(HttpRequest {
        method,
        path: path.to_owned(),
        query,
        headers,
        body,
    })
}

async fn spawn_http_server<F>(handler: F) -> (SocketAddr, tokio::task::JoinHandle<()>)
where
    F: Fn(HttpRequest) -> HttpResponse + Send + Sync + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handler = Arc::new(handler);
    let task = tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let h = Arc::clone(&handler);
            tokio::spawn(async move {
                while let Some(req) = read_http_request(&mut stream).await {
                    let resp = h(req);
                    let head = format!(
                        "HTTP/1.1 {} {}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: keep-alive\r\n\r\n",
                        resp.status,
                        resp.reason,
                        resp.body.len()
                    );
                    if stream.write_all(head.as_bytes()).await.is_err() {
                        break;
                    }
                    if stream.write_all(&resp.body).await.is_err() {
                        break;
                    }
                    let _ = stream.flush().await;
                }
            });
        }
    });
    (addr, task)
}

#[derive(Default)]
struct OAuthAndDriveState {
    poll_count: usize,
    deny_oauth: bool,
    expected_access_token: String,
    next_folder_id: u64,
    folders: Vec<(String, String, String)>, // (id, name, parent)
}

fn parse_form_str(raw: &str) -> HashMap<String, String> {
    let parsed =
        reqwest::Url::parse(&format!("http://localhost/?{raw}")).expect("parse form query");
    parsed
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect()
}

fn form_map(body: &[u8]) -> HashMap<String, String> {
    parse_form_str(&String::from_utf8_lossy(body))
}

fn assert_0600_file(path: &Path) {
    assert!(path.is_file(), "expected token file at {}", path.display());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let meta = std::fs::symlink_metadata(path).unwrap();
        assert!(!meta.file_type().is_symlink());
        assert_eq!(
            meta.permissions().mode() & 0o777,
            0o600,
            "token file {} must be 0600",
            path.display()
        );
        let dir_mode = std::fs::metadata(path.parent().unwrap())
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(dir_mode & 0o077, 0, "oauth parent dir must be 0700");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mirror_login_onedrive_and_gdrive_run_live_device_flow_resolve_folder_and_pass_doctor() {
    let state = Arc::new(Mutex::new(OAuthAndDriveState {
        expected_access_token: "live-oauth-access-token".to_owned(),
        ..Default::default()
    }));
    let st = Arc::clone(&state);
    let (addr, server_task) = spawn_http_server(move |req| {
        let mut s = st.lock().unwrap();
        if req.method == "POST" && req.path == "/devicecode" {
            let form = form_map(&req.body);
            assert!(
                form.get("client_id").is_some_and(|c| !c.is_empty()),
                "devicecode missing client_id: {form:?}"
            );
            return HttpResponse::json(
                200,
                json!({
                    "device_code": "dev-code-abc",
                    "user_code": "USER-XYZ9",
                    "verification_uri": "https://verify.example.invalid/device",
                    "expires_in": 300,
                    "interval": 0
                }),
            );
        }
        if req.method == "POST" && req.path == "/token" {
            let form = form_map(&req.body);
            assert_eq!(
                form.get("grant_type").map(String::as_str),
                Some("urn:ietf:params:oauth:grant-type:device_code")
            );
            if s.deny_oauth {
                return HttpResponse::json(
                    400,
                    json!({
                        "error": "access_denied",
                        "error_description": "user cancelled device login"
                    }),
                );
            }
            s.poll_count += 1;
            if s.poll_count == 1 {
                return HttpResponse::json(400, json!({ "error": "authorization_pending" }));
            }
            return HttpResponse::json(
                200,
                json!({
                    "access_token": s.expected_access_token,
                    "refresh_token": "live-refresh-token",
                    "expires_in": 3600,
                    "token_type": "Bearer"
                }),
            );
        }
        if req.path == "/drive/v3/files" {
            let auth = req
                .headers
                .get("authorization")
                .cloned()
                .unwrap_or_default();
            if auth != format!("Bearer {}", s.expected_access_token) {
                return HttpResponse::json(401, json!({}));
            }
            if req.method == "GET" {
                let q = req.query.get("q").cloned().unwrap_or_default();
                let files: Vec<Value> = s
                    .folders
                    .iter()
                    .filter(|(_, name, parent)| {
                        q.contains(&format!("'{parent}' in parents"))
                            && q.contains(&format!("name = '{name}'"))
                    })
                    .map(|(id, name, parent)| {
                        json!({
                            "id": id,
                            "name": name,
                            "mimeType": "application/vnd.google-apps.folder",
                            "parents": [parent],
                            "trashed": false
                        })
                    })
                    .collect();
                return HttpResponse::json(200, json!({ "files": files }));
            }
            if req.method == "POST" {
                let meta: Value = serde_json::from_slice(&req.body).unwrap();
                s.next_folder_id += 1;
                let id = format!("gd-folder-{}", s.next_folder_id);
                let name = meta["name"].as_str().unwrap().to_owned();
                let parent = meta["parents"][0].as_str().unwrap().to_owned();
                s.folders.push((id.clone(), name, parent));
                return HttpResponse::json(200, json!({ "id": id }));
            }
        }
        HttpResponse::json(404, json!({}))
    })
    .await;

    let cli = IsolatedCli::new();
    cli.run_json(&[
        "init",
        "--workspace",
        "acme",
        "--provider",
        "zero",
        "--pack",
        "personal-kb",
        "--listen",
        "127.0.0.1:0",
    ]);

    let device_url = format!("http://{addr}/devicecode");
    let token_url = format!("http://{addr}/token");
    let api_base = format!("http://{addr}");

    // 1. Denied OAuth must NOT modify config.toml.
    state.lock().unwrap().deny_oauth = true;
    let config_before = std::fs::read_to_string(cli.config_path()).unwrap();
    let denied_out = cli.cmd(&[
        "mirror",
        "login",
        "onedrive",
        "--workspace",
        "acme",
        "--folder",
        "Escurel/Acme",
        "--client-id",
        "cid-onedrive",
        "--device-code-url",
        &device_url,
        "--token-url",
        &token_url,
    ]);
    assert!(!denied_out.status.success(), "denied OAuth login must fail");
    assert_eq!(
        std::fs::read_to_string(cli.config_path()).unwrap(),
        config_before,
        "failed OAuth must NOT modify config.toml"
    );

    // 2. Live OneDrive login succeeds -> 0600 token file + stderr prompt + doctor passes.
    state.lock().unwrap().deny_oauth = false;
    let od_out = cli.cmd(&[
        "mirror",
        "login",
        "onedrive",
        "--workspace",
        "acme",
        "--folder",
        "Escurel/Acme",
        "--client-id",
        "cid-onedrive",
        "--device-code-url",
        &device_url,
        "--token-url",
        &token_url,
    ]);
    assert!(
        od_out.status.success(),
        "onedrive login failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&od_out.stdout),
        String::from_utf8_lossy(&od_out.stderr)
    );
    let od_stderr = String::from_utf8_lossy(&od_out.stderr);
    assert!(
        od_stderr.contains("https://verify.example.invalid/device")
            && od_stderr.contains("USER-XYZ9"),
        "expected verification_uri + user_code on stderr, got: {od_stderr}"
    );
    let od_json: Value = serde_json::from_slice(&od_out.stdout).unwrap();
    assert_eq!(od_json["status"], "logged_in");
    let od_token = cli.data_dir().join("oauth/acme-onedrive.json");
    assert_0600_file(&od_token);

    let doc_od = cli.run_json(&["doctor"]);
    assert_eq!(doc_od["ok"], json!(true), "doctor failed: {doc_od}");

    // 3. Live Google Drive login resolves/creates folder_id & persists 0600 token + config.toml.
    state.lock().unwrap().poll_count = 0;
    let gd_json = cli.run_json(&[
        "mirror",
        "login",
        "gdrive",
        "--workspace",
        "acme",
        "--folder",
        "Acme/SharedKB",
        "--client-id",
        "cid-gdrive",
        "--device-code-url",
        &device_url,
        "--token-url",
        &token_url,
        "--api-base",
        &api_base,
    ]);
    assert_eq!(gd_json["status"], "logged_in");
    assert_eq!(gd_json["sync"]["kind"], "gdrive");
    assert_eq!(gd_json["sync"]["folder"], "Acme/SharedKB");
    assert_eq!(gd_json["sync"]["folder_id"], "gd-folder-2");
    let gd_token = cli.data_dir().join("oauth/acme-gdrive.json");
    assert_0600_file(&gd_token);

    let saved_toml: toml::Value =
        toml::from_str(&std::fs::read_to_string(cli.config_path()).unwrap()).unwrap();
    assert_eq!(
        saved_toml["workspaces"]["acme"]["sync"]["folder_id"].as_str(),
        Some("gd-folder-2")
    );

    let doc_gd = cli.run_json(&["doctor"]);
    assert_eq!(doc_gd["ok"], json!(true), "doctor failed: {doc_gd}");

    // 4. `doctor` flags insecure 0644 OAuth token and unsupported sync.kind (exiting non-zero)!
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&gd_token, std::fs::Permissions::from_mode(0o644)).unwrap();
        let bad_perm_out = cli.cmd(&["doctor"]);
        assert!(
            !bad_perm_out.status.success(),
            "0644 OAuth token must exit doctor non-zero"
        );
        let doc_bad_perm: Value = serde_json::from_slice(&bad_perm_out.stdout).unwrap();
        assert_eq!(
            doc_bad_perm["ok"],
            json!(false),
            "0644 OAuth token must fail doctor: {doc_bad_perm}"
        );
        std::fs::set_permissions(&gd_token, std::fs::Permissions::from_mode(0o600)).unwrap();
    }

    std::fs::write(
        cli.config_path(),
        std::fs::read_to_string(cli.config_path())
            .unwrap()
            .replace("kind = \"gdrive\"", "kind = \"dropbox\""),
    )
    .unwrap();
    let bad_kind_out = cli.cmd(&["doctor"]);
    assert!(
        !bad_kind_out.status.success(),
        "unknown sync.kind must exit doctor non-zero"
    );
    let doc_bad_kind: Value = serde_json::from_slice(&bad_kind_out.stdout).unwrap();
    assert_eq!(
        doc_bad_kind["ok"],
        json!(false),
        "unknown sync.kind must fail doctor: {doc_bad_kind}"
    );

    server_task.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mirror_login_gdrive_reads_client_secret_file_and_never_leaks_it() {
    let seen_token_bodies: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let bodies_clone = Arc::clone(&seen_token_bodies);
    let state = Arc::new(Mutex::new(OAuthAndDriveState {
        expected_access_token: "live-secret-access-token".to_owned(),
        ..Default::default()
    }));
    let st = Arc::clone(&state);
    let (addr, server_task) = spawn_http_server(move |req| {
        let mut s = st.lock().unwrap();
        if req.method == "POST" && req.path == "/devicecode" {
            return HttpResponse::json(
                200,
                json!({
                    "device_code": "dev-code-secret",
                    "user_code": "SEC-1234",
                    "verification_uri": "https://verify.example.invalid/device",
                    "expires_in": 300,
                    "interval": 0
                }),
            );
        }
        if req.method == "POST" && req.path == "/token" {
            bodies_clone
                .lock()
                .unwrap()
                .push(String::from_utf8_lossy(&req.body).into_owned());
            return HttpResponse::json(
                200,
                json!({
                    "access_token": s.expected_access_token,
                    "refresh_token": "live-refresh-secret",
                    "expires_in": 3600,
                    "token_type": "Bearer"
                }),
            );
        }
        if req.path == "/drive/v3/files" {
            if req.method == "GET" {
                return HttpResponse::json(200, json!({ "files": [] }));
            }
            if req.method == "POST" {
                let meta: Value = serde_json::from_slice(&req.body).unwrap();
                s.next_folder_id += 1;
                let id = format!("gd-secret-folder-{}", s.next_folder_id);
                let name = meta["name"].as_str().unwrap().to_owned();
                let parent = meta["parents"][0].as_str().unwrap().to_owned();
                s.folders.push((id.clone(), name, parent));
                return HttpResponse::json(200, json!({ "id": id }));
            }
        }
        HttpResponse::json(404, json!({}))
    })
    .await;

    let cli = IsolatedCli::new();
    cli.run_json(&[
        "init",
        "--workspace",
        "acme",
        "--provider",
        "zero",
        "--pack",
        "personal-kb",
        "--listen",
        "127.0.0.1:0",
    ]);

    let secret_value = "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65";
    let secret_file = cli.root.path().join("gdrive-client-secret.txt");
    std::fs::write(&secret_file, format!("{secret_value}\r\n")).unwrap();

    let device_url = format!("http://{addr}/devicecode");
    let token_url = format!("http://{addr}/token");
    let api_base = format!("http://{addr}");

    let out = cli.cmd(&[
        "mirror",
        "login",
        "gdrive",
        "--workspace",
        "acme",
        "--folder",
        "Acme/SecretKB",
        "--client-id",
        "cid-gdrive-secret",
        "--client-secret-file",
        secret_file.to_str().unwrap(),
        "--device-code-url",
        &device_url,
        "--token-url",
        &token_url,
        "--api-base",
        &api_base,
    ]);
    assert!(
        out.status.success(),
        "mirror login --client-secret-file failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout_str = String::from_utf8_lossy(&out.stdout);
    let stderr_str = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stdout_str.contains(secret_value) && !stderr_str.contains(secret_value),
        "mirror login output must never leak client_secret"
    );
    let bodies = seen_token_bodies.lock().unwrap();
    assert!(
        bodies
            .iter()
            .any(|b| b.contains(&format!("client_secret={secret_value}"))),
        "token endpoint must receive client_secret from --client-secret-file, got: {bodies:?}"
    );
    let persisted_secret = cli.data_dir().join("oauth/acme-gdrive.client-secret");
    assert_0600_file(&persisted_secret);
    assert_eq!(
        std::fs::read_to_string(&persisted_secret).unwrap().trim(),
        secret_value
    );

    server_task.abort();
}
