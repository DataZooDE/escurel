//! Red -> Green TDD integration tests for `escurel sync`:
//! - Migration matrix (`local <-> local_folder <-> local_folder (keep & move) <-> mock onedrive/gdrive`)
//! - SHA-256 verification, collision policies (`keep-both`, `prefer-local`, `prefer-remote`),
//!   and guarantee that cloud files are NEVER deleted when leaving cloud sync
//! - Maintenance lock blocking proof (`escurel up`, `escurel runner up`, second `escurel sync set`
//!   all fail closed with `maintenance://sync-migrate`)
//! - Crash recovery proof (`sync-migration.journal.json` + backup archive -> `doctor` detects ->
//!   `--rollback` and `--resume` both recover cleanly)
//! - Live mock RFC 8628 OAuth `--emit-device-code-json` NDJSON streaming + env client ID fallback
//! - `escurel sync now` calling `POST /w/<ws>/sync/trigger` + refusing during maintenance
//! - Human-mode CLI unslop tests (crisp text, no raw JSON dumps) + strict `--json` & NDJSON

use std::collections::{BTreeMap, HashMap};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};

use escurel_local::{LocalInstanceLock, write_secret_0600};
use escurel_storage::remote::sha256_hex;
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};

fn escurel_bin() -> PathBuf {
    assert_cmd::cargo::cargo_bin("escurel")
}

struct IsolatedSyncCli {
    root: TempDir,
    config_home: PathBuf,
    data_home: PathBuf,
}

impl IsolatedSyncCli {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let config_home = root.path().join("xdg-config");
        let data_home = root.path().join("xdg-data");
        std::fs::create_dir_all(&config_home).unwrap();
        std::fs::create_dir_all(&data_home).unwrap();
        Self {
            root,
            config_home,
            data_home,
        }
    }

    fn cmd_with_env(&self, args: &[&str], extra_env: &[(&str, &str)]) -> std::process::Output {
        let mut c = Command::new(escurel_bin());
        c.args(args)
            .env("HOME", self.root.path())
            .env("XDG_CONFIG_HOME", &self.config_home)
            .env("XDG_DATA_HOME", &self.data_home)
            .env("ESCUREL_DEFAULT_SYNC_DIR", "0")
            .env_remove("ESCUREL_SERVER")
            .env_remove("ESCUREL_TOKEN")
            .env_remove("ESCUREL_CONFIG")
            .env_remove("ESCUREL_SERVER_DATA_DIR")
            .env_remove("ESCUREL_ONEDRIVE_CLIENT_ID")
            .env_remove("ESCUREL_GDRIVE_CLIENT_ID");
        for (k, v) in extra_env {
            c.env(k, v);
        }
        c.output().expect("run escurel CLI")
    }

    fn cmd(&self, args: &[&str]) -> std::process::Output {
        self.cmd_with_env(args, &[])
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

    fn ws_dir(&self, ws: &str) -> PathBuf {
        self.data_dir().join("workspaces").join(ws)
    }

    fn internal_tenant_root(&self, ws: &str) -> PathBuf {
        self.ws_dir(ws).join("tenants").join(ws)
    }

    fn init_local(&self, ws: &str) {
        self.run_json(&[
            "init",
            "--workspace",
            ws,
            "--provider",
            "zero",
            "--pack",
            "personal-kb",
            "--listen",
            "127.0.0.1:0",
        ]);
    }

    fn seed_oauth_token(&self, ws: &str, provider: &str, access_token: &str) -> PathBuf {
        let p = self
            .data_dir()
            .join("oauth")
            .join(format!("{ws}-{provider}.json"));
        let body = serde_json::to_string_pretty(&json!({
            "access_token": access_token,
            "refresh_token": "mock-refresh-token",
            "expires_at_unix": 4_102_444_800u64,
            "token_type": "Bearer"
        }))
        .unwrap();
        write_secret_0600(&p, &body).unwrap();
        p
    }
}

// ---------------------------------------------------------------------------
// Minimal HTTP test server helper for mock OAuth + OneDrive Graph + GDrive + Daemon
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct MockReq {
    method: String,
    path: String,
    query: HashMap<String, String>,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

struct MockResp {
    status: u16,
    reason: &'static str,
    content_type: &'static str,
    body: Vec<u8>,
}

impl MockResp {
    fn json(status: u16, value: Value) -> Self {
        let reason = match status {
            200 => "OK",
            201 => "Created",
            202 => "Accepted",
            400 => "Bad Request",
            401 => "Unauthorized",
            403 => "Forbidden",
            404 => "Not Found",
            409 => "Conflict",
            412 => "Precondition Failed",
            _ => "Error",
        };
        Self {
            status,
            reason,
            content_type: "application/json",
            body: serde_json::to_vec(&value).unwrap(),
        }
    }

    fn bytes(status: u16, body: Vec<u8>) -> Self {
        Self {
            status,
            reason: if status == 200 { "OK" } else { "Error" },
            content_type: "application/octet-stream",
            body,
        }
    }
}

fn parse_query(raw: &str) -> HashMap<String, String> {
    reqwest::Url::parse(&format!("http://localhost/?{raw}"))
        .map(|u| {
            u.query_pairs()
                .map(|(k, v)| (k.into_owned(), v.into_owned()))
                .collect()
        })
        .unwrap_or_default()
}

fn percent_decode_path(raw: &str) -> String {
    reqwest::Url::parse(&format!("http://localhost/?x={}", raw.replace('+', "%2B")))
        .ok()
        .and_then(|u| u.query_pairs().next().map(|(_, v)| v.into_owned()))
        .unwrap_or_else(|| raw.to_owned())
}

async fn read_mock_req(stream: &mut TcpStream) -> Option<MockReq> {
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
    Some(MockReq {
        method,
        path: path.to_owned(),
        query: parse_query(query_str),
        headers,
        body,
    })
}

async fn spawn_mock_http<F>(handler: F) -> (SocketAddr, tokio::task::JoinHandle<()>)
where
    F: Fn(MockReq) -> MockResp + Send + Sync + 'static,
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
                while let Some(req) = read_mock_req(&mut stream).await {
                    let resp = h(req);
                    let head = format!(
                        "HTTP/1.1 {} {}\r\ncontent-type: {}\r\ncontent-length: {}\r\nconnection: keep-alive\r\n\r\n",
                        resp.status,
                        resp.reason,
                        resp.content_type,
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

type OdItem = (String, Vec<u8>, u64);

#[derive(Default)]
struct MockCloudState {
    poll_count: usize,
    expected_token: String,
    // OneDrive (Graph) state
    od_next_id: u64,
    od_items: BTreeMap<String, OdItem>, // rel_path -> (id, bytes, ver)
    od_sessions: HashMap<String, String>, // session_id -> full_path
    od_delete_calls: usize,
    // Google Drive state
    gd_next_id: u64,
    gd_folders: Vec<(String, String, String)>, // (id, name, parent)
    gd_files: BTreeMap<String, (String, String, Vec<u8>, u64)>, // id -> (name, parent, bytes, rev)
    gd_delete_calls: usize,
}

impl MockCloudState {
    fn od_find_by_id(&self, id: &str) -> Option<(&String, &OdItem)> {
        self.od_items.iter().find(|(_, (iid, _, _))| iid == id)
    }
}

async fn spawn_mock_cloud_server(
    state: Arc<Mutex<MockCloudState>>,
) -> (String, tokio::task::JoinHandle<()>) {
    let origin_slot: Arc<Mutex<String>> = Arc::new(Mutex::new(String::new()));
    let origin_ref = Arc::clone(&origin_slot);
    let st = Arc::clone(&state);
    let (addr, task) = spawn_mock_http(move |req| {
        let origin = origin_ref.lock().unwrap().clone();
        let mut s = st.lock().unwrap();

        // 1. OAuth RFC 8628 device code + token
        if req.method == "POST" && req.path == "/devicecode" {
            return MockResp::json(
                200,
                json!({
                    "device_code": "mock-dev-code",
                    "user_code": "SYNC-4242",
                    "verification_uri": "https://login.example.invalid/device",
                    "verification_uri_complete": "https://login.example.invalid/device?code=SYNC-4242",
                    "expires_in": 600,
                    "interval": 0
                }),
            );
        }
        if req.method == "POST" && req.path == "/token" {
            s.poll_count += 1;
            if s.poll_count == 1 {
                return MockResp::json(400, json!({ "error": "authorization_pending" }));
            }
            return MockResp::json(
                200,
                json!({
                    "access_token": s.expected_token,
                    "refresh_token": "mock-refresh-token",
                    "expires_in": 3600,
                    "token_type": "Bearer"
                }),
            );
        }

        // 2. OneDrive upload session PUT (no auth header per Graph spec)
        if req.method == "PUT"
            && let Some(sid) = req.path.strip_prefix("/upload/")
        {
            let Some(full_path) = s.od_sessions.remove(sid) else {
                return MockResp::json(404, json!({ "error": { "code": "itemNotFound" } }));
            };
            let (id, ver) = if let Some((eid, bytes, v)) = s.od_items.get_mut(&full_path) {
                *bytes = req.body.clone();
                *v += 1;
                (eid.clone(), *v)
            } else {
                s.od_next_id += 1;
                let id = format!("od-item-{}", s.od_next_id);
                s.od_items.insert(full_path.clone(), (id.clone(), req.body.clone(), 1));
                (id, 1)
            };
            let len = req.body.len();
            return MockResp::json(
                201,
                json!({
                    "id": id,
                    "cTag": format!("ctag-{ver}"),
                    "eTag": format!("etag-{ver}"),
                    "size": len,
                    "file": {},
                }),
            );
        }

        // Auth check for Graph + Drive endpoints
        let auth = req.headers.get("authorization").cloned().unwrap_or_default();
        if auth != format!("Bearer {}", s.expected_token) {
            return MockResp::json(401, json!({ "error": { "code": "InvalidAuthenticationToken" } }));
        }

        // 3. Microsoft Graph personal OneDrive (`/me/drive/...`)
        if let Some(rest) = req.path.strip_prefix("/me/drive") {
            if req.method == "DELETE" {
                s.od_delete_calls += 1;
                return MockResp::json(204, json!({}));
            }
            // Delta / list_folder / change_token
            if req.method == "GET" && rest.ends_with(":/delta") {
                if req.query.get("token").map(String::as_str) == Some("latest") {
                    return MockResp::json(
                        200,
                        json!({
                            "value": [],
                            "@odata.deltaLink": format!("{origin}/me/drive{rest}?token=tok-1")
                        }),
                    );
                }
                let folder = rest
                    .strip_prefix("/root:/")
                    .and_then(|x| x.strip_suffix(":/delta"))
                    .map(percent_decode_path)
                    .unwrap_or_default();
                let prefix = if folder.is_empty() {
                    String::new()
                } else {
                    format!("{folder}/")
                };
                let items: Vec<Value> = s
                    .od_items
                    .iter()
                    .filter(|(p, _)| p.starts_with(&prefix))
                    .map(|(p, (id, bytes, ver))| {
                        let (dir, name) = p.rsplit_once('/').unwrap_or(("", p));
                        json!({
                            "id": id,
                            "name": name,
                            "cTag": format!("ctag-{ver}"),
                            "eTag": format!("etag-{ver}"),
                            "size": bytes.len(),
                            "file": {},
                            "parentReference": { "path": format!("/drive/root:/{dir}") }
                        })
                    })
                    .collect();
                return MockResp::json(
                    200,
                    json!({
                        "value": items,
                        "@odata.deltaLink": format!("{origin}/me/drive{rest}?token=tok-1")
                    }),
                );
            }
            // List folder children (`GET /root:/<folder>:/children` or `/root/children`)
            if req.method == "GET" && rest.ends_with("/children") {
                let folder = if rest == "/root/children" {
                    String::new()
                } else {
                    rest.strip_prefix("/root:/")
                        .and_then(|x| x.strip_suffix(":/children"))
                        .map(percent_decode_path)
                        .unwrap_or_default()
                };
                let prefix = if folder.is_empty() {
                    String::new()
                } else {
                    format!("{folder}/")
                };
                let mut seen_dirs = std::collections::BTreeSet::new();
                let mut children: Vec<Value> = Vec::new();
                for (p, (id, bytes, ver)) in &s.od_items {
                    let Some(rem) = p.strip_prefix(&prefix) else {
                        continue;
                    };
                    if let Some((subdir, _)) = rem.split_once('/') {
                        if seen_dirs.insert(subdir.to_owned()) {
                            children.push(json!({
                                "id": format!("od-dir-{subdir}"),
                                "name": subdir,
                                "folder": {},
                            }));
                        }
                    } else if !rem.is_empty() {
                        children.push(json!({
                            "id": id,
                            "name": rem,
                            "cTag": format!("ctag-{ver}"),
                            "eTag": format!("etag-{ver}"),
                            "size": bytes.len(),
                            "file": {},
                            "parentReference": { "path": format!("/drive/root:/{folder}") }
                        }));
                    }
                }
                if children.is_empty() {
                    return MockResp::json(404, json!({ "error": { "code": "itemNotFound" } }));
                }
                return MockResp::json(200, json!({ "value": children }));
            }
            // Create folder children
            if req.method == "POST" && rest.ends_with("/children") {
                return MockResp::json(201, json!({ "id": "od-folder", "folder": {} }));
            }
            // Create upload session by path
            if req.method == "POST" && rest.ends_with(":/createUploadSession") {
                let raw_path = rest
                    .strip_prefix("/root:/")
                    .and_then(|x| x.strip_suffix(":/createUploadSession"))
                    .unwrap_or("");
                let full_path = percent_decode_path(raw_path);
                if s.od_items.contains_key(&full_path) {
                    return MockResp::json(409, json!({ "error": { "code": "nameAlreadyExists" } }));
                }
                s.od_next_id += 1;
                let sid = format!("sess-{}", s.od_next_id);
                s.od_sessions.insert(sid.clone(), full_path);
                return MockResp::json(200, json!({ "uploadUrl": format!("{origin}/upload/{sid}") }));
            }
            // Create upload session by item id (replace)
            if req.method == "POST"
                && let Some(id) = rest
                    .strip_prefix("/items/")
                    .and_then(|x| x.strip_suffix("/createUploadSession"))
            {
                let Some((full_path, _)) = s.od_find_by_id(id) else {
                    return MockResp::json(404, json!({ "error": { "code": "itemNotFound" } }));
                };
                let full_path = full_path.clone();
                s.od_next_id += 1;
                let sid = format!("sess-{}", s.od_next_id);
                s.od_sessions.insert(sid.clone(), full_path);
                return MockResp::json(200, json!({ "uploadUrl": format!("{origin}/upload/{sid}") }));
            }
            // Item by path
            if req.method == "GET" && rest.starts_with("/root:/") && rest.ends_with(':') {
                let raw_path = &rest["/root:/".len()..rest.len() - 1];
                let full_path = percent_decode_path(raw_path);
                if let Some((id, bytes, ver)) = s.od_items.get(&full_path) {
                    return MockResp::json(
                        200,
                        json!({
                            "id": id,
                            "cTag": format!("ctag-{ver}"),
                            "eTag": format!("etag-{ver}"),
                            "size": bytes.len(),
                            "file": {},
                        }),
                    );
                }
                return MockResp::json(404, json!({ "error": { "code": "itemNotFound" } }));
            }
            // Item versions / content / metadata by id
            if req.method == "GET" && let Some(after) = rest.strip_prefix("/items/") {
                if let Some(id) = after.strip_suffix("/versions") {
                    if let Some((_, (_, bytes, ver))) = s.od_find_by_id(id) {
                        let vers: Vec<Value> = (1..=*ver)
                            .rev()
                            .map(|v| json!({ "id": format!("{v}.0"), "size": bytes.len() }))
                            .collect();
                        return MockResp::json(200, json!({ "value": vers }));
                    }
                    return MockResp::json(404, json!({}));
                }
                if let Some(id) = after.strip_suffix("/content") {
                    if let Some((_, (_, bytes, _))) = s.od_find_by_id(id) {
                        return MockResp::bytes(200, bytes.clone());
                    }
                    return MockResp::json(404, json!({}));
                }
                if let Some((id, _)) = after.split_once("/versions/") {
                    if let Some((_, (_, bytes, _))) = s.od_find_by_id(id) {
                        return MockResp::bytes(200, bytes.clone());
                    }
                    return MockResp::json(404, json!({}));
                }
                if let Some((full_path, (id, bytes, ver))) = s.od_find_by_id(after) {
                    let (dir, name) = full_path.rsplit_once('/').unwrap_or(("", full_path));
                    return MockResp::json(
                        200,
                        json!({
                            "id": id,
                            "name": name,
                            "cTag": format!("ctag-{ver}"),
                            "eTag": format!("etag-{ver}"),
                            "size": bytes.len(),
                            "file": {},
                            "parentReference": { "path": format!("/drive/root:/{dir}") }
                        }),
                    );
                }
                return MockResp::json(404, json!({}));
            }
        }

        // 4. Google Drive v3 + v2 API (`/drive/v3/...`, `/upload/drive/...`, `/drive/v2/...`)
        if req.path == "/drive/v3/changes/startPageToken" && req.method == "GET" {
            return MockResp::json(200, json!({ "startPageToken": "gd-tok-1" }));
        }
        if req.path == "/drive/v3/files/generateIds" && req.method == "GET" {
            s.gd_next_id += 1;
            return MockResp::json(200, json!({ "ids": [format!("gd-file-{}", s.gd_next_id)] }));
        }
        if req.path == "/drive/v3/files" && req.method == "GET" {
            let q = req.query.get("q").cloned().unwrap_or_default();
            let mut files = Vec::new();
            for (id, name, parent) in &s.gd_folders {
                let parent_ok = q.contains(&format!("'{parent}' in parents"));
                let name_ok = !q.contains("name = ") || q.contains(&format!("name = '{name}'"));
                let mime_ok = !q.contains("mimeType = ")
                    || q.contains("application/vnd.google-apps.folder");
                if parent_ok && name_ok && mime_ok {
                    files.push(json!({
                        "id": id,
                        "name": name,
                        "mimeType": "application/vnd.google-apps.folder",
                        "parents": [parent],
                        "trashed": false,
                    }));
                }
            }
            for (id, (name, parent, bytes, rev)) in &s.gd_files {
                let parent_ok = q.contains(&format!("'{parent}' in parents"));
                let name_ok = !q.contains("name = ") || q.contains(&format!("name = '{name}'"));
                let mime_ok = !q.contains("application/vnd.google-apps.folder");
                if parent_ok && name_ok && mime_ok {
                    files.push(json!({
                        "id": id,
                        "name": name,
                        "mimeType": "text/markdown",
                        "parents": [parent],
                        "trashed": false,
                        "headRevisionId": format!("rev-{rev}"),
                        "sha256Checksum": sha256_hex(bytes),
                        "size": bytes.len().to_string(),
                        "createdTime": "2026-12-26T00:00:00Z",
                    }));
                }
            }
            return MockResp::json(200, json!({ "files": files }));
        }
        if req.path == "/drive/v3/files" && req.method == "POST" {
            let meta: Value = serde_json::from_slice(&req.body).unwrap();
            s.gd_next_id += 1;
            let id = format!("gd-folder-{}", s.gd_next_id);
            let name = meta["name"].as_str().unwrap().to_owned();
            let parent = meta["parents"][0].as_str().unwrap().to_owned();
            s.gd_folders.push((id.clone(), name, parent));
            return MockResp::json(200, json!({ "id": id }));
        }
        if req.path == "/upload/drive/v3/files" && req.method == "POST" {
            // Parse multipart/related: first part JSON metadata, second part file body
            let ct = req.headers.get("content-type").cloned().unwrap_or_default();
            let boundary = ct
                .split("boundary=")
                .nth(1)
                .unwrap_or("")
                .trim()
                .to_owned();
            let delim = format!("--{boundary}");
            let body_str = String::from_utf8_lossy(&req.body);
            let parts: Vec<&str> = body_str.split(&delim).collect();
            let meta_raw = parts
                .get(1)
                .and_then(|p| p.split_once("\r\n\r\n"))
                .map(|(_, b)| b.trim())
                .unwrap_or("{}");
            let file_raw = parts
                .get(2)
                .and_then(|p| p.split_once("\r\n\r\n"))
                .map(|(_, b)| b.strip_suffix("\r\n").unwrap_or(b))
                .unwrap_or("");
            let meta: Value = serde_json::from_str(meta_raw).unwrap();
            let id = meta["id"].as_str().unwrap().to_owned();
            let name = meta["name"].as_str().unwrap().to_owned();
            let parent = meta["parents"][0].as_str().unwrap().to_owned();
            let content = file_raw.as_bytes().to_vec();
            let sha = sha256_hex(&content);
            let len = content.len();
            s.gd_files.insert(id.clone(), (name.clone(), parent.clone(), content, 1));
            return MockResp::json(
                200,
                json!({
                    "id": id,
                    "name": name,
                    "mimeType": "text/markdown",
                    "parents": [parent],
                    "trashed": false,
                    "headRevisionId": "rev-1",
                    "sha256Checksum": sha,
                    "size": len.to_string(),
                }),
            );
        }
        if let Some(after) = req.path.strip_prefix("/drive/v3/files/") {
            if let Some((id, rev_part)) = after.split_once("/revisions/") {
                if let Some((_, _, bytes, _)) = s.gd_files.get(id) {
                    if req.query.get("alt").map(String::as_str) == Some("media") {
                        return MockResp::bytes(200, bytes.clone());
                    }
                    return MockResp::json(
                        200,
                        json!({ "id": rev_part, "size": bytes.len().to_string() }),
                    );
                }
                return MockResp::json(404, json!({}));
            }
            if let Some(id) = after.strip_suffix("/revisions") {
                if let Some((_, _, bytes, rev)) = s.gd_files.get(id) {
                    let revs: Vec<Value> = (1..=*rev)
                        .map(|r| json!({ "id": format!("rev-{r}"), "size": bytes.len().to_string() }))
                        .collect();
                    return MockResp::json(200, json!({ "revisions": revs }));
                }
                return MockResp::json(404, json!({}));
            }
            let id = after;
            if req.query.get("alt").map(String::as_str) == Some("media") {
                if let Some((_, _, bytes, _)) = s.gd_files.get(id) {
                    return MockResp::bytes(200, bytes.clone());
                }
                return MockResp::json(404, json!({}));
            }
            if let Some((name, parent, bytes, rev)) = s.gd_files.get(id) {
                return MockResp::json(
                    200,
                    json!({
                        "id": id,
                        "name": name,
                        "mimeType": "text/markdown",
                        "parents": [parent],
                        "trashed": false,
                        "headRevisionId": format!("rev-{rev}"),
                        "sha256Checksum": sha256_hex(bytes),
                        "size": bytes.len().to_string(),
                    }),
                );
            }
            if let Some((fid, name, parent)) = s.gd_folders.iter().find(|(fid, _, _)| fid == id) {
                return MockResp::json(
                    200,
                    json!({
                        "id": fid,
                        "name": name,
                        "mimeType": "application/vnd.google-apps.folder",
                        "parents": [parent],
                        "trashed": false,
                    }),
                );
            }
            return MockResp::json(404, json!({}));
        }
        if let Some(id) = req.path.strip_prefix("/drive/v2/files/") {
            if req.method == "POST" && id.ends_with("/trash") {
                s.gd_delete_calls += 1;
                return MockResp::json(200, json!({}));
            }
            if let Some((_, _, _, rev)) = s.gd_files.get(id) {
                return MockResp::json(
                    200,
                    json!({
                        "etag": format!("\"etag-{rev}\""),
                        "headRevisionId": format!("rev-{rev}"),
                        "mimeType": "text/markdown",
                        "labels": { "trashed": false },
                    }),
                );
            }
            return MockResp::json(404, json!({}));
        }
        if let Some(id) = req.path.strip_prefix("/upload/drive/v2/files/")
            && req.method == "PUT"
        {
            if let Some((_, _, bytes, rev)) = s.gd_files.get_mut(id) {
                *bytes = req.body.clone();
                *rev += 1;
                return MockResp::json(
                    200,
                    json!({
                        "headRevisionId": format!("rev-{rev}"),
                        "fileSize": bytes.len().to_string(),
                    }),
                );
            }
            return MockResp::json(404, json!({}));
        }

        MockResp::json(404, json!({ "unhandled": format!("{} {}", req.method, req.path) }))
    })
    .await;
    let origin = format!("http://{addr}");
    *origin_slot.lock().unwrap() = origin.clone();
    (origin, task)
}

#[test]
fn migration_matrix_local_and_local_folder_keep_move_and_collisions() {
    let cli = IsolatedSyncCli::new();
    cli.init_local("personal");

    // Seed canonical markdown + blob + data/ inside internal local store.
    let tenant = cli.internal_tenant_root("personal");
    std::fs::create_dir_all(tenant.join("markdown/instances/note")).unwrap();
    std::fs::create_dir_all(tenant.join("markdown/skills")).unwrap();
    std::fs::create_dir_all(tenant.join("blobs")).unwrap();
    std::fs::create_dir_all(cli.ws_dir("personal").join("data")).unwrap();

    let note_body = "---\nkind: note\nid: alpha\nsummary: Alpha\n---\n# Alpha\nBody\n";
    let blob_body = b"binary-blob-content-12345";
    let data_body = b"col1,col2\n1,2\n";
    std::fs::write(tenant.join("markdown/instances/note/alpha.md"), note_body).unwrap();
    std::fs::write(
        tenant.join("markdown/skills/note.md"),
        "---\nkind: skill\nid: note\n---\n",
    )
    .unwrap();
    std::fs::write(tenant.join("blobs/abc123"), blob_body).unwrap();
    std::fs::write(cli.ws_dir("personal").join("data/metrics.csv"), data_body).unwrap();

    // 1. Dry-run preview (`local -> local_folder`): human mode must be crisp text (NO raw JSON dump!).
    let folder_a = cli.root.path().join("FolderA");
    let dry_human = cli.cmd(&[
        "sync",
        "set",
        "--workspace",
        "personal",
        "--kind",
        "local_folder",
        "--path",
        folder_a.to_str().unwrap(),
        "--dry-run",
    ]);
    assert!(
        dry_human.status.success(),
        "dry-run human failed: {}",
        String::from_utf8_lossy(&dry_human.stderr)
    );
    let dry_text = String::from_utf8_lossy(&dry_human.stdout);
    assert!(
        !dry_text.trim_start().starts_with('{'),
        "human dry-run must NOT dump raw JSON:\n{dry_text}"
    );
    assert!(
        dry_text.contains("local") && dry_text.contains("FolderA"),
        "expected crisp summary of from/to:\n{dry_text}"
    );
    assert!(
        !folder_a.exists(),
        "--dry-run must not create destination folder"
    );

    // 2. Dry-run `--json` contract check.
    let dry_json = cli.run_json(&[
        "sync",
        "set",
        "--workspace",
        "personal",
        "--kind",
        "local_folder",
        "--path",
        folder_a.to_str().unwrap(),
        "--dry-run",
        "--json",
    ]);
    assert_eq!(dry_json["status"], "dry_run");
    assert_eq!(dry_json["from"]["kind"], "local");
    assert_eq!(dry_json["to"]["kind"], "local_folder");
    assert_eq!(dry_json["canonical_files"], 3);
    assert_eq!(dry_json["data_files"], 1);
    assert_eq!(dry_json["files_total"], 4);

    // 3. Migrate `local -> local_folder` with `--emit-progress-json` NDJSON!
    let mig_out = cli.cmd(&[
        "sync",
        "set",
        "--workspace",
        "personal",
        "--kind",
        "local_folder",
        "--path",
        folder_a.to_str().unwrap(),
        "--emit-progress-json",
    ]);
    assert!(
        mig_out.status.success(),
        "local -> local_folder failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&mig_out.stdout),
        String::from_utf8_lossy(&mig_out.stderr)
    );
    let lines: Vec<Value> = String::from_utf8_lossy(&mig_out.stdout)
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).expect("valid NDJSON line"))
        .collect();
    assert!(
        lines
            .iter()
            .any(|l| l["event"] == "step" && l["step"] == "creating_backup"),
        "expected creating_backup step in NDJSON: {lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l["event"] == "step" && l["step"] == "copying_files"),
        "expected copying_files step in NDJSON: {lines:?}"
    );
    let completed = lines.last().expect("final NDJSON event");
    assert_eq!(completed["event"], "completed");
    let backup_path = PathBuf::from(completed["backup_archive"].as_str().unwrap());
    assert!(
        backup_path.is_file(),
        "pre-migration backup archive must exist"
    );

    // Verify SHA-256 identical files in FolderA + journal cleared!
    assert_eq!(
        sha256_hex(&std::fs::read(folder_a.join("markdown/instances/note/alpha.md")).unwrap()),
        sha256_hex(note_body.as_bytes())
    );
    assert_eq!(
        sha256_hex(&std::fs::read(folder_a.join("blobs/abc123")).unwrap()),
        sha256_hex(blob_body)
    );
    assert_eq!(
        sha256_hex(&std::fs::read(folder_a.join("data/metrics.csv")).unwrap()),
        sha256_hex(data_body)
    );
    assert!(
        !cli.ws_dir("personal")
            .join("sync-migration.journal.json")
            .exists()
    );

    // 4. `local_folder -> local_folder` with user files, `.DS_Store` skip, collision (`keep-both`), and `--source-policy keep` vs `move`.
    std::fs::write(folder_a.join("user-doc.txt"), b"my external file").unwrap();
    std::fs::write(folder_a.join(".DS_Store"), b"ignore-me").unwrap();

    let folder_b = cli.root.path().join("FolderB");
    std::fs::create_dir_all(folder_b.join("markdown/instances/note")).unwrap();
    let conflicting_dst = "---\nkind: note\nid: alpha\nsummary: Existing B\n---\n# Existing B\n";
    std::fs::write(
        folder_b.join("markdown/instances/note/alpha.md"),
        conflicting_dst,
    )
    .unwrap();

    let keep_res = cli.run_json(&[
        "sync",
        "set",
        "--workspace",
        "personal",
        "--kind",
        "local_folder",
        "--path",
        folder_b.to_str().unwrap(),
        "--source-policy",
        "keep",
        "--conflict-policy",
        "keep-both",
        "--device-name",
        "TestMac",
        "--json",
    ]);
    assert_eq!(keep_res["status"], "migrated");
    let conflicts = keep_res["conflicts_created"].as_array().unwrap();
    assert_eq!(
        conflicts.len(),
        1,
        "expected 1 keep-both conflict: {keep_res}"
    );
    assert!(
        conflicts[0]
            .as_str()
            .unwrap()
            .contains(".conflict-testmac-"),
        "expected .conflict-testmac- filename: {conflicts:?}"
    );
    // Destination canonical kept existing B, source alpha preserved in conflict copy, user-doc copied, .DS_Store skipped, source kept!
    assert_eq!(
        std::fs::read_to_string(folder_b.join("markdown/instances/note/alpha.md")).unwrap(),
        conflicting_dst
    );
    assert_eq!(
        std::fs::read_to_string(folder_b.join(conflicts[0].as_str().unwrap())).unwrap(),
        note_body
    );
    assert_eq!(
        std::fs::read(folder_b.join("user-doc.txt")).unwrap(),
        b"my external file"
    );
    assert!(!folder_b.join(".DS_Store").exists());
    assert!(
        folder_a.join("user-doc.txt").exists(),
        "--source-policy keep must keep source"
    );

    // 5. `local_folder -> local_folder` with `--source-policy move` + `--conflict-policy prefer-local`.
    let folder_c = cli.root.path().join("FolderC");
    std::fs::create_dir_all(folder_c.join("markdown/instances/note")).unwrap();
    std::fs::write(folder_c.join("markdown/instances/note/alpha.md"), "old-c").unwrap();
    let move_res = cli.run_json(&[
        "sync",
        "set",
        "--workspace",
        "personal",
        "--kind",
        "local_folder",
        "--path",
        folder_c.to_str().unwrap(),
        "--source-policy",
        "move",
        "--conflict-policy",
        "prefer-local",
        "--json",
    ]);
    assert_eq!(move_res["status"], "migrated");
    assert_eq!(
        std::fs::read_to_string(folder_c.join("markdown/instances/note/alpha.md")).unwrap(),
        conflicting_dst,
        "prefer-local must overwrite destination with source content"
    );
    assert!(
        !folder_b.join("markdown/instances/note/alpha.md").exists(),
        "--source-policy move must remove verified source file after commit"
    );
    assert!(
        !folder_b.join("user-doc.txt").exists(),
        "--source-policy move must move user files too"
    );

    // 6. `local_folder -> local` (back to internal local store) with `--conflict-policy prefer-remote`.
    std::fs::write(
        tenant.join("markdown/instances/note/alpha.md"),
        "kept-internal-version",
    )
    .unwrap();
    let back_local = cli.run_json(&[
        "sync",
        "set",
        "--workspace",
        "personal",
        "--kind",
        "local",
        "--conflict-policy",
        "prefer-remote",
        "--json",
    ]);
    assert_eq!(back_local["status"], "migrated");
    assert_eq!(
        std::fs::read_to_string(tenant.join("markdown/instances/note/alpha.md")).unwrap(),
        "kept-internal-version",
        "prefer-remote must keep destination file untouched"
    );
    let st = cli.run_json(&["sync", "status", "--workspace", "personal", "--json"]);
    assert_eq!(st["sync_health"]["kind"], "local");
    assert_eq!(st["sync_health"]["state"], "local_only");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cloud_migration_onedrive_and_gdrive_never_deletes_remote_and_streams_oauth_ndjson() {
    let state = Arc::new(Mutex::new(MockCloudState {
        expected_token: "cloud-access-tok".to_owned(),
        ..Default::default()
    }));
    let (origin, task) = spawn_mock_cloud_server(Arc::clone(&state)).await;
    let cli = IsolatedSyncCli::new();
    cli.init_local("personal");

    // Seed a local page in internal store.
    let tenant = cli.internal_tenant_root("personal");
    std::fs::create_dir_all(tenant.join("markdown/instances/note")).unwrap();
    let local_note = "---\nkind: note\nid: p1\nsummary: Local P1\n---\n# Local P1\n";
    std::fs::write(tenant.join("markdown/instances/note/p1.md"), local_note).unwrap();

    // 1. `sync set --kind onedrive` BEFORE login fails fast with `auth_required`!
    let unauth = cli.cmd_with_env(
        &[
            "sync",
            "set",
            "--workspace",
            "personal",
            "--kind",
            "onedrive",
            "--api-base",
            &origin,
            "--device-code-url",
            &format!("{origin}/devicecode"),
            "--token-url",
            &format!("{origin}/token"),
        ],
        &[("ESCUREL_ONEDRIVE_CLIENT_ID", "env-od-cid")],
    );
    assert!(!unauth.status.success());
    let unauth_err = String::from_utf8_lossy(&unauth.stderr);
    assert!(
        unauth_err.contains("auth_required"),
        "expected auth_required error, got: {unauth_err}"
    );

    // 2. `sync login onedrive --emit-device-code-json` using env Client ID does NOT mutate config.toml!
    let cfg_before = std::fs::read_to_string(cli.config_path()).unwrap();
    let login_out = cli.cmd_with_env(
        &[
            "sync",
            "login",
            "onedrive",
            "--workspace",
            "personal",
            "--folder",
            "Escurel/personal",
            "--device-code-url",
            &format!("{origin}/devicecode"),
            "--token-url",
            &format!("{origin}/token"),
            "--emit-device-code-json",
        ],
        &[("ESCUREL_ONEDRIVE_CLIENT_ID", "env-od-cid")],
    );
    assert!(
        login_out.status.success(),
        "sync login failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&login_out.stdout),
        String::from_utf8_lossy(&login_out.stderr)
    );
    let login_events: Vec<Value> = String::from_utf8_lossy(&login_out.stdout)
        .lines()
        .map(|l| serde_json::from_str(l).expect("valid login NDJSON"))
        .collect();
    assert_eq!(
        login_events.len(),
        2,
        "expected 2 NDJSON lines: {login_events:?}"
    );
    assert_eq!(login_events[0]["event"], "device_code");
    assert_eq!(login_events[0]["user_code"], "SYNC-4242");
    assert_eq!(
        login_events[0]["verification_uri"],
        "https://login.example.invalid/device"
    );
    assert_eq!(login_events[1]["event"], "authenticated");
    assert_eq!(login_events[1]["client_id"], "env-od-cid");
    assert_eq!(login_events[1]["config_updated"], false);
    assert_eq!(
        std::fs::read_to_string(cli.config_path()).unwrap(),
        cfg_before,
        "sync login without --apply-config must NOT mutate config.toml"
    );

    // 3. Migrate `local -> onedrive` (pushes p1.md + writes peer-state.json).
    let to_od = cli.cmd_with_env(
        &[
            "sync",
            "set",
            "--workspace",
            "personal",
            "--kind",
            "onedrive",
            "--folder",
            "Escurel/personal",
            "--device-code-url",
            &format!("{origin}/devicecode"),
            "--token-url",
            &format!("{origin}/token"),
            "--api-base",
            &origin,
            "--json",
        ],
        &[("ESCUREL_ONEDRIVE_CLIENT_ID", "env-od-cid")],
    );
    assert!(
        to_od.status.success(),
        "local -> onedrive failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&to_od.stdout),
        String::from_utf8_lossy(&to_od.stderr)
    );
    {
        let s = state.lock().unwrap();
        assert!(
            s.od_items.contains_key("Escurel/personal/note/p1.md"),
            "expected note/p1.md pushed to OneDrive: {:?}",
            s.od_items.keys().collect::<Vec<_>>()
        );
    }
    assert!(cli.ws_dir("personal").join("peer-state.json").is_file());

    // 4. Leave OneDrive -> `local_folder`: cloud files MUST NEVER be deleted!
    let folder_out = cli.root.path().join("LeftOneDrive");
    let leave_od = cli.run_json(&[
        "sync",
        "set",
        "--workspace",
        "personal",
        "--kind",
        "local_folder",
        "--path",
        folder_out.to_str().unwrap(),
        "--skip-final-pull",
        "--json",
    ]);
    assert_eq!(leave_od["status"], "migrated");
    assert_eq!(
        state.lock().unwrap().od_delete_calls,
        0,
        "leaving OneDrive must NEVER delete remote cloud files"
    );
    assert!(
        state
            .lock()
            .unwrap()
            .od_items
            .contains_key("Escurel/personal/note/p1.md")
    );

    // 5. Login + migrate `local_folder -> gdrive` -> leave `gdrive -> local` (never deletes cloud files!).
    state.lock().unwrap().poll_count = 0;
    let gd_login = cli.cmd_with_env(
        &[
            "sync",
            "login",
            "gdrive",
            "--workspace",
            "personal",
            "--folder",
            "Escurel/personal",
            "--device-code-url",
            &format!("{origin}/devicecode"),
            "--token-url",
            &format!("{origin}/token"),
            "--api-base",
            &origin,
            "--emit-device-code-json",
        ],
        &[("ESCUREL_GDRIVE_CLIENT_ID", "env-gd-cid")],
    );
    assert!(
        gd_login.status.success(),
        "gdrive login failed: {}",
        String::from_utf8_lossy(&gd_login.stderr)
    );
    let gd_events: Vec<Value> = String::from_utf8_lossy(&gd_login.stdout)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let folder_id = gd_events[1]["folder_id"]
        .as_str()
        .expect("resolved gdrive folder_id");

    let to_gd = cli.cmd_with_env(
        &[
            "sync",
            "set",
            "--workspace",
            "personal",
            "--kind",
            "gdrive",
            "--folder",
            "Escurel/personal",
            "--folder-id",
            folder_id,
            "--device-code-url",
            &format!("{origin}/devicecode"),
            "--token-url",
            &format!("{origin}/token"),
            "--api-base",
            &origin,
            "--json",
        ],
        &[("ESCUREL_GDRIVE_CLIENT_ID", "env-gd-cid")],
    );
    assert!(
        to_gd.status.success(),
        "local_folder -> gdrive failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&to_gd.stdout),
        String::from_utf8_lossy(&to_gd.stderr)
    );
    {
        let s = state.lock().unwrap();
        assert!(
            s.gd_files.values().any(|(name, _, _, _)| name == "p1.md"),
            "expected p1.md uploaded to mock Google Drive: {:?}",
            s.gd_files
        );
    }

    let leave_gd = cli.run_json(&[
        "sync",
        "set",
        "--workspace",
        "personal",
        "--kind",
        "local",
        "--skip-final-pull",
        "--json",
    ]);
    assert_eq!(leave_gd["status"], "migrated");
    assert_eq!(
        state.lock().unwrap().gd_delete_calls,
        0,
        "leaving Google Drive must NEVER delete remote cloud files"
    );

    task.abort();
}

#[test]
fn maintenance_lock_blocks_up_runner_up_sync_now_and_concurrent_sync_set() {
    let cli = IsolatedSyncCli::new();
    cli.init_local("personal");

    // Hold `maintenance://sync-migrate` exclusively.
    let _lock = LocalInstanceLock::acquire_maintenance(
        &cli.data_dir(),
        "sync-migrate",
        &["personal".to_owned()],
    )
    .unwrap();

    // 1. `escurel up` fails closed with `maintenance://sync-migrate`.
    let up = cli.cmd(&["up"]);
    assert!(
        !up.status.success(),
        "escurel up must fail during maintenance"
    );
    let up_err = String::from_utf8_lossy(&up.stderr);
    assert!(
        up_err.contains("maintenance://sync-migrate"),
        "escurel up stderr must cite maintenance://sync-migrate, got: {up_err}"
    );

    // 2. `escurel runner up` fails closed with `maintenance://sync-migrate`.
    let rup = cli.cmd(&["runner", "up"]);
    assert!(
        !rup.status.success(),
        "escurel runner up must fail during maintenance"
    );
    let rup_err = String::from_utf8_lossy(&rup.stderr);
    assert!(
        rup_err.contains("maintenance://sync-migrate"),
        "escurel runner up stderr must cite maintenance://sync-migrate, got: {rup_err}"
    );

    // 3. Second `escurel sync set` fails closed with `maintenance://sync-migrate`.
    let target = cli.root.path().join("BlockedTarget");
    let sset = cli.cmd(&[
        "sync",
        "set",
        "--workspace",
        "personal",
        "--kind",
        "local_folder",
        "--path",
        target.to_str().unwrap(),
    ]);
    assert!(
        !sset.status.success(),
        "concurrent escurel sync set must fail during maintenance"
    );
    let sset_err = String::from_utf8_lossy(&sset.stderr);
    assert!(
        sset_err.contains("maintenance://sync-migrate"),
        "concurrent sync set stderr must cite maintenance://sync-migrate, got: {sset_err}"
    );

    // 4. `escurel sync now` also refuses during maintenance.
    let snow = cli.cmd(&["sync", "now", "--workspace", "personal"]);
    assert!(
        !snow.status.success(),
        "escurel sync now must refuse during maintenance"
    );
    let snow_err = String::from_utf8_lossy(&snow.stderr);
    assert!(
        snow_err.contains("maintenance://sync-migrate"),
        "sync now stderr must cite maintenance://sync-migrate, got: {snow_err}"
    );

    // 5. `escurel sync status` reports migrating + active maintenance lock (human & JSON!).
    let st_json = cli.run_json(&["sync", "status", "--workspace", "personal", "--json"]);
    assert_eq!(st_json["sync_health"]["state"], "migrating");
    assert_eq!(st_json["maintenance_lock"]["active"], true);
    assert_eq!(st_json["maintenance_lock"]["purpose"], "sync-migrate");
    assert_eq!(
        st_json["maintenance_lock"]["url"],
        "maintenance://sync-migrate"
    );

    let st_human = cli.cmd(&["sync", "status", "--workspace", "personal"]);
    assert!(st_human.status.success());
    let human_txt = String::from_utf8_lossy(&st_human.stdout);
    assert!(
        !human_txt.trim_start().starts_with('{'),
        "human sync status must NOT dump raw JSON:\n{human_txt}"
    );
    assert!(
        human_txt.to_ascii_lowercase().contains("migrat"),
        "expected migrating indicator in human status:\n{human_txt}"
    );
}

#[test]
fn crash_recovery_journal_detected_by_doctor_and_recovered_via_rollback_and_resume() {
    let cli = IsolatedSyncCli::new();
    cli.init_local("personal");

    // Seed canonical note.
    let tenant = cli.internal_tenant_root("personal");
    std::fs::create_dir_all(tenant.join("markdown/instances/note")).unwrap();
    let note = "---\nkind: note\nid: crash-test\n---\n# Crash Test\n";
    std::fs::write(tenant.join("markdown/instances/note/crash-test.md"), note).unwrap();

    // Create a real pre-migration backup archive first using `escurel backup`.
    let bkp = cli.run_json(&["backup", "--workspace", "personal"]);
    let archive = bkp["archive"].as_str().unwrap().to_owned();

    let target_dir = cli.root.path().join("RecoveredTarget");
    let journal_path = cli.ws_dir("personal").join("sync-migration.journal.json");

    let write_interrupted_journal = |phase: &str| {
        let j = json!({
            "version": 1,
            "workspace": "personal",
            "phase": phase,
            "source_policy": "keep",
            "conflict_policy": "keep_both",
            "from_sync": { "kind": "local" },
            "to_sync": { "kind": "local_folder", "path": target_dir.display().to_string() },
            "backup_archive": archive,
            "files_total": 1,
            "files_copied": 0,
            "bytes_total": note.len(),
            "bytes_copied": 0,
            "conflicts_created": [],
            "was_server_running": false,
            "was_runner_running": false,
            "started_at": "2026-12-26T06:00:00Z",
            "updated_at": "2026-12-26T06:00:05Z",
            "last_error": "simulated crash during copying_files"
        });
        write_secret_0600(&journal_path, &serde_json::to_string_pretty(&j).unwrap()).unwrap();
    };

    // 1. Simulate interrupted migration -> doctor MUST fail with `migration_pending`, sync status reports `migrating`.
    write_interrupted_journal("copying_files");
    let doc_fail_out = cli.cmd(&["doctor"]);
    assert!(
        !doc_fail_out.status.success(),
        "doctor must exit non-zero on unfinished journal"
    );
    let doc_fail: Value = serde_json::from_slice(&doc_fail_out.stdout).expect("doctor JSON");
    assert_eq!(
        doc_fail["ok"], false,
        "doctor must fail on unfinished journal: {doc_fail}"
    );
    assert!(
        doc_fail["checks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["name"] == "workspace:personal:sync_migration" && c["ok"] == false),
        "expected workspace:personal:sync_migration check in doctor: {doc_fail}"
    );
    let st_mig = cli.run_json(&["sync", "status", "--workspace", "personal", "--json"]);
    assert_eq!(st_mig["sync_health"]["state"], "migrating");
    assert!(st_mig["pending_migration"].is_object());

    // 2. Recover with `--rollback`: restores local files from backup, clears journal.
    std::fs::remove_file(tenant.join("markdown/instances/note/crash-test.md")).unwrap();
    let rb = cli.run_json(&[
        "sync",
        "recover",
        "--workspace",
        "personal",
        "--rollback",
        "--json",
    ]);
    assert_eq!(rb["status"], "recovered");
    assert_eq!(rb["mode"], "rollback");
    assert!(!journal_path.exists(), "rollback must clear journal");
    assert_eq!(
        std::fs::read_to_string(tenant.join("markdown/instances/note/crash-test.md")).unwrap(),
        note,
        "rollback must restore canonical file from pre-migration backup"
    );

    // 3. Simulate interrupted migration again -> recover with `--resume` completes migration cleanly!
    write_interrupted_journal("backup_created");
    let res_human = cli.cmd(&["sync", "recover", "--workspace", "personal", "--resume"]);
    assert!(
        res_human.status.success(),
        "sync recover --resume failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&res_human.stdout),
        String::from_utf8_lossy(&res_human.stderr)
    );
    let res_text = String::from_utf8_lossy(&res_human.stdout);
    assert!(
        !res_text.trim_start().starts_with('{'),
        "human recover output must not dump raw JSON:\n{res_text}"
    );
    assert!(!journal_path.exists(), "resume must clear journal");
    assert_eq!(
        std::fs::read_to_string(target_dir.join("markdown/instances/note/crash-test.md")).unwrap(),
        note
    );
    let st_after = cli.run_json(&["sync", "status", "--workspace", "personal", "--json"]);
    assert_eq!(st_after["sync_health"]["kind"], "local_folder");
    assert_eq!(st_after["sync_health"]["state"], "healthy");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sync_now_triggers_running_daemon_and_merges_live_sync_health() {
    let cli = IsolatedSyncCli::new();
    cli.init_local("personal");
    let token = std::fs::read_to_string(cli.data_dir().join("token"))
        .unwrap()
        .trim()
        .to_owned();
    let expected_auth = format!("Bearer {token}");
    let triggered_count = Arc::new(Mutex::new(0usize));
    let tc = Arc::clone(&triggered_count);

    let (addr, task) = spawn_mock_http(move |req| {
        if req.method == "POST" && req.path == "/w/personal/sync/trigger" {
            if req.headers.get("authorization").map(String::as_str) != Some(expected_auth.as_str())
            {
                return MockResp::json(401, json!({ "error": "unauthorized" }));
            }
            *tc.lock().unwrap() += 1;
            return MockResp::json(
                200,
                json!({
                    "workspace": "personal",
                    "triggered": true,
                    "completed": true,
                    "timed_out": false,
                    "duration_ms": 17,
                    "sync_health": {
                        "kind": "local_folder",
                        "state": "healthy",
                        "target": "/tmp/mock-synced",
                        "syncing": false,
                        "last_sync_at": "2026-12-26T06:30:00Z",
                        "stale": false,
                        "synced_count": 7,
                        "conflict_count": 0,
                        "error_count": 0,
                        "conflicts": [],
                        "errors": [],
                        "notices": []
                    }
                }),
            );
        }
        if req.method == "GET" && req.path == "/w/personal/readyz" {
            return MockResp::json(
                200,
                json!({
                    "ready": true,
                    "workspace": "personal",
                    "notices": [],
                    "sync_health": {
                        "kind": "local_folder",
                        "state": "healthy",
                        "target": "/tmp/mock-synced",
                        "syncing": false,
                        "last_sync_at": "2026-12-26T06:30:00Z",
                        "stale": false,
                        "synced_count": 7,
                        "conflict_count": 0,
                        "error_count": 0,
                        "conflicts": [],
                        "errors": [],
                        "notices": []
                    }
                }),
            );
        }
        MockResp::json(404, json!({}))
    })
    .await;

    let _daemon_lock = LocalInstanceLock::acquire(
        &escurel_local::server_lock_path(&cli.data_dir()),
        &format!("http://{addr}"),
        &["personal".to_owned()],
    )
    .unwrap();

    // 1. `escurel sync now --json` calls POST /w/personal/sync/trigger with bearer token.
    let now_json = cli.run_json(&["sync", "now", "--workspace", "personal", "--json"]);
    assert_eq!(now_json["triggered"], true);
    assert_eq!(now_json["completed"], true);
    assert_eq!(now_json["sync_health"]["synced_count"], 7);
    assert_eq!(*triggered_count.lock().unwrap(), 1);

    // 2. `escurel sync now` human mode renders crisp text (no JSON dump!).
    let now_human = cli.cmd(&["sync", "now", "--workspace", "personal"]);
    assert!(now_human.status.success());
    let now_txt = String::from_utf8_lossy(&now_human.stdout);
    assert!(!now_txt.trim_start().starts_with('{'), "{now_txt}");
    assert!(
        now_txt.contains("7"),
        "expected synced count in human output:\n{now_txt}"
    );

    // 3. `escurel sync status --json` merges live `/w/personal/readyz` `sync_health`.
    let status_json = cli.run_json(&["sync", "status", "--workspace", "personal", "--json"]);
    assert_eq!(status_json["daemon_running"], true);
    assert_eq!(status_json["sync_health"]["synced_count"], 7);
    assert_eq!(
        status_json["sync_health"]["last_sync_at"],
        "2026-12-26T06:30:00Z"
    );

    task.abort();
}

#[test]
fn sync_set_rejects_data_dir_overlap_even_in_dry_run() {
    let cli = IsolatedSyncCli::new();
    cli.init_local("personal");

    let overlap = cli.data_dir().join("inside-data-dir");
    let out = cli.cmd(&[
        "sync",
        "set",
        "--workspace",
        "personal",
        "--kind",
        "local_folder",
        "--path",
        overlap.to_str().unwrap(),
        "--dry-run",
    ]);
    assert!(
        !out.status.success(),
        "overlapping data_dir path must be rejected"
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.to_ascii_lowercase().contains("overlap"),
        "expected overlap error, got: {err}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cloud_initial_sync_handles_keep_both_collision_and_never_loses_either_edit() {
    let state = Arc::new(Mutex::new(MockCloudState {
        expected_token: "conflict-tok".to_owned(),
        ..Default::default()
    }));
    // Pre-populate a conflicting remote note on OneDrive!
    let remote_body = b"---\nkind: note\nid: shared\n---\n# Remote Version\n".to_vec();
    state.lock().unwrap().od_items.insert(
        "Escurel/personal/note/shared.md".to_owned(),
        ("od-existing-1".to_owned(), remote_body.clone(), 1),
    );
    let (origin, task) = spawn_mock_cloud_server(Arc::clone(&state)).await;

    let cli = IsolatedSyncCli::new();
    cli.init_local("personal");
    cli.seed_oauth_token("personal", "onedrive", "conflict-tok");

    let tenant = cli.internal_tenant_root("personal");
    std::fs::create_dir_all(tenant.join("markdown/instances/note")).unwrap();
    let local_body = "---\nkind: note\nid: shared\n---\n# Local Version\n";
    std::fs::write(tenant.join("markdown/instances/note/shared.md"), local_body).unwrap();

    let out = cli.run_json(&[
        "sync",
        "set",
        "--workspace",
        "personal",
        "--kind",
        "onedrive",
        "--folder",
        "Escurel/personal",
        "--client-id",
        "cid-conflict",
        "--device-name",
        "Laptop A",
        "--conflict-policy",
        "keep-both",
        "--device-code-url",
        &format!("{origin}/devicecode"),
        "--token-url",
        &format!("{origin}/token"),
        "--api-base",
        &origin,
        "--json",
    ]);
    assert_eq!(out["status"], "migrated");
    let conflicts = out["conflicts_created"].as_array().unwrap();
    assert_eq!(conflicts.len(), 1, "expected 1 cloud conflict copy: {out}");
    let conflict_rel = conflicts[0].as_str().unwrap();
    assert!(
        conflict_rel.contains(".conflict-laptop-a-"),
        "{conflict_rel}"
    );

    // Canonical local page holds remote version; conflict copy holds local version BOTH locally and on remote!
    assert_eq!(
        std::fs::read(tenant.join("markdown/instances/note/shared.md")).unwrap(),
        remote_body
    );
    assert_eq!(
        std::fs::read_to_string(tenant.join(conflict_rel)).unwrap(),
        local_body
    );
    {
        let s = state.lock().unwrap();
        assert_eq!(
            s.od_items.len(),
            2,
            "remote must contain both canonical and conflict copy"
        );
        assert!(
            s.od_items.keys().any(|k| k.contains(".conflict-laptop-a-")),
            "expected conflict copy uploaded to OneDrive: {:?}",
            s.od_items.keys().collect::<Vec<_>>()
        );
    }

    task.abort();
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
    let workspace_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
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

#[test]
fn live_daemon_sync_set_stops_migrates_restarts_and_verifies_readyz() {
    let server_bin = escurel_server_bin();
    let cli = IsolatedSyncCli::new();
    let env = [("ESCUREL_SERVER_BIN", server_bin.to_str().unwrap())];

    let init_out = cli.cmd_with_env(
        &[
            "init",
            "--workspace",
            "personal",
            "--provider",
            "zero",
            "--pack",
            "personal-kb",
            "--listen",
            "127.0.0.1:0",
        ],
        &env,
    );
    assert!(init_out.status.success(), "init failed");

    let tenant = cli.internal_tenant_root("personal");
    std::fs::create_dir_all(tenant.join("markdown/instances/note")).unwrap();
    let body =
        "---\nkind: instance\nskill: note\nid: live-note\ntitle: Live Note\n---\n# Live Note\n";
    std::fs::write(tenant.join("markdown/instances/note/live-note.md"), body).unwrap();

    // Start real `escurel-server` daemon.
    let up_out = cli.cmd_with_env(&["up"], &env);
    assert!(
        up_out.status.success(),
        "escurel up failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&up_out.stdout),
        String::from_utf8_lossy(&up_out.stderr)
    );
    let up_json: Value = serde_json::from_slice(&up_out.stdout).unwrap();
    let old_pid = up_json["pid"].as_u64().expect("old server pid");

    // Migrate `local -> local_folder` while real daemon is running!
    let dst_folder = cli.root.path().join("LiveSyncedFolder");
    let mig_out = cli.cmd_with_env(
        &[
            "sync",
            "set",
            "--workspace",
            "personal",
            "--kind",
            "local_folder",
            "--path",
            dst_folder.to_str().unwrap(),
            "--json",
        ],
        &env,
    );
    let _cleanup_guard = scopeguard_down(&cli, &env);
    assert!(
        mig_out.status.success(),
        "live sync set failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&mig_out.stdout),
        String::from_utf8_lossy(&mig_out.stderr)
    );
    let mig_json: Value = serde_json::from_slice(&mig_out.stdout).unwrap();
    assert_eq!(mig_json["status"], "migrated");
    assert_eq!(mig_json["restarted_server"], true);
    assert_eq!(mig_json["sync_health"]["kind"], "local_folder");
    assert_eq!(mig_json["sync_health"]["state"], "healthy");
    assert_eq!(
        std::fs::read_to_string(dst_folder.join("markdown/instances/note/live-note.md")).unwrap(),
        body
    );

    // Confirm daemon restarted with a new PID and `escurel doctor` is green!
    let status_out = cli.cmd_with_env(&["status"], &env);
    assert!(status_out.status.success());
    let status_json: Value = serde_json::from_slice(&status_out.stdout).unwrap();
    assert_eq!(status_json["running"], true);
    assert_ne!(status_json["pid"].as_u64(), Some(old_pid));

    let doc_out = cli.cmd_with_env(&["doctor"], &env);
    assert!(doc_out.status.success());
    let doc_json: Value = serde_json::from_slice(&doc_out.stdout).unwrap();
    assert_eq!(
        doc_json["ok"], true,
        "doctor failed after live migration: {doc_json}"
    );

    // Stop daemon cleanly.
    let down = cli.cmd_with_env(&["down"], &env);
    assert!(down.status.success());
}

struct DownGuard<'a> {
    cli: &'a IsolatedSyncCli,
    server_bin: String,
}

impl Drop for DownGuard<'_> {
    fn drop(&mut self) {
        let _ = self.cli.cmd_with_env(
            &["down"],
            &[("ESCUREL_SERVER_BIN", self.server_bin.as_str())],
        );
    }
}

fn scopeguard_down<'a>(cli: &'a IsolatedSyncCli, env: &[(&str, &str)]) -> DownGuard<'a> {
    DownGuard {
        cli,
        server_bin: env[0].1.to_owned(),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn gdrive_sync_login_sends_client_secret_saves_0600_and_never_leaks() {
    let cli = IsolatedSyncCli::new();
    cli.init_local("personal");
    let secret_file = cli.root.path().join("gd-client-secret.txt");
    let secret_value = "gd-test-secret-42";
    std::fs::write(&secret_file, format!(" {secret_value} \n")).unwrap();

    let token_bodies: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let token_bodies_srv = Arc::clone(&token_bodies);
    let (addr, task) = spawn_mock_http(move |req| match (req.method.as_str(), req.path.as_str()) {
        ("POST", "/device/code") => MockResp::json(
            200,
            serde_json::json!({
                "device_code": "dc-gd-1",
                "user_code": "GD-CODE-1",
                "verification_uri": "https://www.google.com/device",
                "expires_in": 300,
                "interval": 0
            }),
        ),
        ("POST", "/token") => {
            token_bodies_srv
                .lock()
                .unwrap()
                .push(String::from_utf8_lossy(&req.body).into_owned());
            MockResp::json(
                200,
                serde_json::json!({
                    "access_token": "gd-access-token",
                    "refresh_token": "gd-refresh-token",
                    "expires_in": 3600,
                    "token_type": "Bearer"
                }),
            )
        }
        ("GET", p) if p.starts_with("/drive/v3/files") => MockResp::json(
            200,
            serde_json::json!({
                "files": [{
                    "id": "folder-gd-123",
                    "name": "Escurel",
                    "mimeType": "application/vnd.google-apps.folder"
                }]
            }),
        ),
        ("POST", "/drive/v3/files") => MockResp::json(
            200,
            serde_json::json!({
                "id": "folder-gd-personal",
                "name": "personal",
                "mimeType": "application/vnd.google-apps.folder"
            }),
        ),
        _ => MockResp::json(404, serde_json::json!({ "error": "not_found" })),
    })
    .await;
    let origin = format!("http://{addr}");

    let cfg_before = std::fs::read_to_string(cli.config_path()).unwrap();
    let out = cli.cmd(&[
        "sync",
        "login",
        "gdrive",
        "--workspace",
        "personal",
        "--client-id",
        "gd-cid-1",
        "--client-secret-file",
        secret_file.to_str().unwrap(),
        "--device-code-url",
        &format!("{origin}/device/code"),
        "--token-url",
        &format!("{origin}/token"),
        "--api-base",
        &origin,
        "--emit-device-code-json",
    ]);
    task.abort();
    assert!(
        out.status.success(),
        "gdrive sync login failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    let stdout_str = String::from_utf8_lossy(&out.stdout);
    let stderr_str = String::from_utf8_lossy(&out.stderr);
    assert!(!stdout_str.contains(secret_value), "stdout leaked secret!");
    assert!(!stderr_str.contains(secret_value), "stderr leaked secret!");
    assert_eq!(
        std::fs::read_to_string(cli.config_path()).unwrap(),
        cfg_before,
        "sync login without --apply-config must not mutate config.toml"
    );

    let bodies = token_bodies.lock().unwrap();
    assert!(!bodies.is_empty(), "expected POST /token request");
    assert!(
        bodies[0].contains(&format!("client_secret={secret_value}")),
        "token request missing client_secret: {}",
        bodies[0]
    );

    let saved_secret = cli.data_dir().join("oauth/personal-gdrive.client-secret");
    assert!(
        saved_secret.is_file(),
        "expected saved secret at {saved_secret:?}"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&saved_secret)
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "secret file mode should be 0600, got {mode:o}");
    }

    // After configuring the workspace for gdrive, `sync status` reports client_secret_configured
    // without ever leaking the secret value.
    let mut cfg_txt = std::fs::read_to_string(cli.config_path()).unwrap();
    cfg_txt.push_str(
        "\n[workspaces.personal.sync]\nkind = \"gdrive\"\nfolder = \"Escurel/personal\"\nfolder_id = \"folder-gd-personal\"\nclient_id = \"gd-cid-1\"\n",
    );
    std::fs::write(cli.config_path(), cfg_txt).unwrap();

    let status_out = cli.cmd(&["sync", "status", "--workspace", "personal", "--json"]);
    assert!(status_out.status.success());
    let status_str = String::from_utf8_lossy(&status_out.stdout);
    assert!(
        !status_str.contains(secret_value),
        "sync status leaked client_secret!"
    );
    let status_json: Value = serde_json::from_str(&status_str).unwrap();
    assert_eq!(status_json["oauth"]["client_secret_configured"], true);
    assert_eq!(status_json["oauth"]["client_secret_source"], "secret_file");
}

#[test]
fn p0_1_move_with_prefer_remote_preserves_differing_source_files_and_reports_them() {
    let cli = IsolatedSyncCli::new();
    cli.init_local("personal");

    // Seed workspace into local_folder `SrcFolder` first.
    let src_folder = cli.root.path().join("SrcFolder");
    std::fs::create_dir_all(src_folder.join("markdown/instances/note")).unwrap();
    std::fs::create_dir_all(src_folder.join("markdown/instances/supplier")).unwrap();
    std::fs::create_dir_all(src_folder.join("data/sub")).unwrap();

    // Differing files (MUST survive intact in SrcFolder under Move + PreferRemote!)
    let src_conflict_note =
        b"---\nkind: instance\nskill: note\nid: conflict\n---\n# Source Conflict\n";
    let src_conflict_data = b"supplier_id,lead_days\nSUP-04,19\n";
    let src_conflict_user = b"important unbacked-up source user file\n";
    std::fs::write(
        src_folder.join("markdown/instances/note/conflict.md"),
        src_conflict_note,
    )
    .unwrap();
    std::fs::write(src_folder.join("data/sub/metrics.csv"), src_conflict_data).unwrap();
    std::fs::write(src_folder.join("scratch-notes.txt"), src_conflict_user).unwrap();

    // Identical files (MUST move cleanly: removed from SrcFolder, intact in DstFolder)
    let identical_note = b"---\nkind: instance\nskill: note\nid: same\n---\n# Identical\n";
    let identical_data = b"k,v\n1,2\n";
    let identical_user = b"identical user readme\n";
    std::fs::write(
        src_folder.join("markdown/instances/note/same.md"),
        identical_note,
    )
    .unwrap();
    std::fs::write(src_folder.join("data/same.csv"), identical_data).unwrap();
    std::fs::write(src_folder.join("same-user.txt"), identical_user).unwrap();

    // Source-only files (MUST move cleanly: copied + verified in DstFolder, removed from SrcFolder)
    let src_only_supplier = b"---\nkind: instance\nskill: supplier\nid: sup-01\n---\n# SUP-01\n";
    let src_only_user = b"source-only user attachment\n";
    std::fs::write(
        src_folder.join("markdown/instances/supplier/sup-01.md"),
        src_only_supplier,
    )
    .unwrap();
    std::fs::write(src_folder.join("only-src.txt"), src_only_user).unwrap();

    // Point workspace config to SrcFolder.
    let mut cfg_txt = std::fs::read_to_string(cli.config_path()).unwrap();
    cfg_txt.push_str(&format!(
        "\n[workspaces.personal.sync]\nkind = \"local_folder\"\npath = {}\n",
        toml::Value::String(src_folder.display().to_string())
    ));
    std::fs::write(cli.config_path(), cfg_txt).unwrap();

    // Prepare DstFolder with conflicting + identical files.
    let dst_folder = cli.root.path().join("DstFolder");
    std::fs::create_dir_all(dst_folder.join("markdown/instances/note")).unwrap();
    std::fs::create_dir_all(dst_folder.join("data/sub")).unwrap();

    let dst_conflict_note =
        b"---\nkind: instance\nskill: note\nid: conflict\n---\n# Destination Wins\n";
    let dst_conflict_data = b"supplier_id,lead_days\nSUP-04,12\n";
    let dst_conflict_user = b"destination user file wins\n";
    std::fs::write(
        dst_folder.join("markdown/instances/note/conflict.md"),
        dst_conflict_note,
    )
    .unwrap();
    std::fs::write(dst_folder.join("data/sub/metrics.csv"), dst_conflict_data).unwrap();
    std::fs::write(dst_folder.join("scratch-notes.txt"), dst_conflict_user).unwrap();

    std::fs::write(
        dst_folder.join("markdown/instances/note/same.md"),
        identical_note,
    )
    .unwrap();
    std::fs::write(dst_folder.join("data/same.csv"), identical_data).unwrap();
    std::fs::write(dst_folder.join("same-user.txt"), identical_user).unwrap();

    // Migrate `SrcFolder -> DstFolder` with `--source-policy move --conflict-policy prefer-remote`.
    let mig_json = cli.run_json(&[
        "sync",
        "set",
        "--workspace",
        "personal",
        "--kind",
        "local_folder",
        "--path",
        dst_folder.to_str().unwrap(),
        "--source-policy",
        "move",
        "--conflict-policy",
        "prefer-remote",
        "--json",
    ]);
    assert_eq!(mig_json["status"], "migrated");

    // 1. Destination differing files remain untouched (PreferRemote).
    assert_eq!(
        std::fs::read(dst_folder.join("markdown/instances/note/conflict.md")).unwrap(),
        dst_conflict_note
    );
    assert_eq!(
        std::fs::read(dst_folder.join("data/sub/metrics.csv")).unwrap(),
        dst_conflict_data
    );
    assert_eq!(
        std::fs::read(dst_folder.join("scratch-notes.txt")).unwrap(),
        dst_conflict_user
    );

    // 2. CRITICAL P0-1 ASSERTION: Differing source files MUST survive intact with exact SHA-256!
    assert_eq!(
        sha256_hex(
            &std::fs::read(src_folder.join("markdown/instances/note/conflict.md"))
                .expect("differing canonical source file must NOT be deleted")
        ),
        sha256_hex(src_conflict_note)
    );
    assert_eq!(
        sha256_hex(
            &std::fs::read(src_folder.join("data/sub/metrics.csv"))
                .expect("differing data/** source file must NOT be deleted")
        ),
        sha256_hex(src_conflict_data)
    );
    assert_eq!(
        sha256_hex(
            &std::fs::read(src_folder.join("scratch-notes.txt"))
                .expect("differing non-canonical user file must NOT be deleted")
        ),
        sha256_hex(src_conflict_user)
    );

    // 3. Identical and newly-copied files moved cleanly out of SrcFolder into DstFolder.
    assert!(!src_folder.join("markdown/instances/note/same.md").exists());
    assert!(!src_folder.join("data/same.csv").exists());
    assert!(!src_folder.join("same-user.txt").exists());
    assert!(
        !src_folder
            .join("markdown/instances/supplier/sup-01.md")
            .exists()
    );
    assert!(!src_folder.join("only-src.txt").exists());
    assert_eq!(
        sha256_hex(
            &std::fs::read(dst_folder.join("markdown/instances/supplier/sup-01.md")).unwrap()
        ),
        sha256_hex(src_only_supplier)
    );
    assert_eq!(
        sha256_hex(&std::fs::read(dst_folder.join("only-src.txt")).unwrap()),
        sha256_hex(src_only_user)
    );

    // 4. Migration summary JSON clearly lists all preserved differing source files.
    let preserved: Vec<String> = mig_json["source_files_preserved"]
        .as_array()
        .expect("expected source_files_preserved array in migration JSON")
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    assert_eq!(
        preserved,
        vec![
            "data/sub/metrics.csv".to_owned(),
            "markdown/instances/note/conflict.md".to_owned(),
            "scratch-notes.txt".to_owned(),
        ]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn p1_13_cloud_sync_mirrors_custom_skills_by_default_and_surfaces_exclusions() {
    let state = Arc::new(Mutex::new(MockCloudState {
        expected_token: "custom-skills-tok".to_owned(),
        ..Default::default()
    }));
    // Pre-populate a remote custom skill page `adr/001-sync.md` to verify pull without local skill file.
    let remote_adr = b"---\nkind: instance\nskill: adr\nid: 001-sync\n---\n# ADR 001\n".to_vec();
    state.lock().unwrap().od_items.insert(
        "Escurel/personal/adr/001-sync.md".to_owned(),
        ("od-adr-1".to_owned(), remote_adr.clone(), 1),
    );
    // Pre-populate a system folder file on remote that must NOT be pulled by default.
    state.lock().unwrap().od_items.insert(
        "Escurel/personal/workflow-run/remote-run.md".to_owned(),
        ("od-wfr-1".to_owned(), b"# run\n".to_vec(), 1),
    );

    let (origin, task) = spawn_mock_cloud_server(Arc::clone(&state)).await;
    let cli = IsolatedSyncCli::new();
    cli.init_local("personal");
    cli.seed_oauth_token("personal", "onedrive", "custom-skills-tok");

    let tenant = cli.internal_tenant_root("personal");
    std::fs::create_dir_all(tenant.join("markdown/skills")).unwrap();
    std::fs::create_dir_all(tenant.join("markdown/instances/note")).unwrap();
    std::fs::create_dir_all(tenant.join("markdown/instances/supplier")).unwrap();
    std::fs::create_dir_all(tenant.join("markdown/instances/invoice")).unwrap();
    std::fs::create_dir_all(tenant.join("markdown/instances/workflow-run")).unwrap();
    std::fs::create_dir_all(tenant.join("markdown/instances/inbox")).unwrap();
    std::fs::create_dir_all(tenant.join("markdown/instances/escurel-agent")).unwrap();
    std::fs::create_dir_all(tenant.join("markdown/instances/erp_order")).unwrap();

    std::fs::write(
        tenant.join("markdown/skills/supplier.md"),
        "---\nkind: skill\nid: supplier\nbackend:\n  kind: sql_view\n  instances: rows\n  linked: true\n---\n# supplier\n",
    )
    .unwrap();
    std::fs::write(
        tenant.join("markdown/skills/invoice.md"),
        "---\nkind: skill\nid: invoice\n---\n# invoice\n",
    )
    .unwrap();
    std::fs::write(
        tenant.join("markdown/skills/erp_order.md"),
        "---\nkind: skill\nid: erp_order\nbackend:\n  kind: sql_view\n  source:\n    connector: json_dir\n    relation: orders\n---\n# erp_order\n",
    )
    .unwrap();
    std::fs::write(
        tenant.join("markdown/skills/escurel-agent.md"),
        "---\nkind: skill\nid: escurel-agent\n---\n# escurel-agent\n",
    )
    .unwrap();

    let note_body = "---\nkind: instance\nskill: note\nid: n1\n---\n# N1\n";
    let supplier_body = "---\nkind: instance\nskill: supplier\nid: acme\n---\n# Acme\n";
    let invoice_body = "---\nkind: instance\nskill: invoice\nid: inv-2027-01\n---\n# INV 1\n";
    std::fs::write(tenant.join("markdown/instances/note/n1.md"), note_body).unwrap();
    std::fs::write(
        tenant.join("markdown/instances/supplier/acme.md"),
        supplier_body,
    )
    .unwrap();
    std::fs::write(
        tenant.join("markdown/instances/invoice/inv-2027-01.md"),
        invoice_body,
    )
    .unwrap();
    std::fs::write(
        tenant.join("markdown/instances/workflow-run/r1.md"),
        "# Run 1\n",
    )
    .unwrap();
    std::fs::write(tenant.join("markdown/instances/inbox/raw.md"), "# Inbox\n").unwrap();
    std::fs::write(
        tenant.join("markdown/instances/escurel-agent/a1.md"),
        "# Agent\n",
    )
    .unwrap();
    std::fs::write(
        tenant.join("markdown/instances/erp_order/so1.md"),
        "# SO1\n",
    )
    .unwrap();

    // 1. Dry-run preflight without `sync.kinds` includes custom skills and surfaces system/read-only exclusions.
    let dry = cli.run_json(&[
        "sync",
        "set",
        "--workspace",
        "personal",
        "--kind",
        "onedrive",
        "--folder",
        "Escurel/personal",
        "--client-id",
        "cid-custom",
        "--device-code-url",
        &format!("{origin}/devicecode"),
        "--token-url",
        &format!("{origin}/token"),
        "--api-base",
        &origin,
        "--dry-run",
        "--json",
    ]);
    assert_eq!(dry["kinds_mode"], "auto", "expected auto kinds_mode: {dry}");
    let mirrored: Vec<&str> = dry["mirrored_kinds"]
        .as_array()
        .expect("mirrored_kinds in preflight")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(mirrored.contains(&"supplier"), "{mirrored:?}");
    assert!(mirrored.contains(&"invoice"), "{mirrored:?}");
    assert!(!mirrored.contains(&"workflow-run"), "{mirrored:?}");
    assert!(!mirrored.contains(&"inbox"), "{mirrored:?}");
    assert!(!mirrored.contains(&"escurel-agent"), "{mirrored:?}");
    assert!(!mirrored.contains(&"erp_order"), "{mirrored:?}");
    let excluded = dry["excluded_kinds"]
        .as_array()
        .expect("excluded_kinds in preflight");
    assert!(
        excluded
            .iter()
            .any(|e| e["kind"] == "workflow-run" && e["reason"] == "system_skill"),
        "{excluded:?}"
    );
    assert!(
        excluded
            .iter()
            .any(|e| e["kind"] == "erp_order" && e["reason"] == "read_only_backend"),
        "{excluded:?}"
    );

    // 2. Live migration to OneDrive pushes custom skills (supplier + invoice) and pulls remote custom skill (adr),
    //    while skipping system & read-only folders!
    let mig = cli.run_json(&[
        "sync",
        "set",
        "--workspace",
        "personal",
        "--kind",
        "onedrive",
        "--folder",
        "Escurel/personal",
        "--client-id",
        "cid-custom",
        "--device-code-url",
        &format!("{origin}/devicecode"),
        "--token-url",
        &format!("{origin}/token"),
        "--api-base",
        &origin,
        "--json",
    ]);
    assert_eq!(mig["status"], "migrated");
    {
        let s = state.lock().unwrap();
        assert!(
            s.od_items.contains_key("Escurel/personal/supplier/acme.md"),
            "custom supplier skill must be mirrored: {:?}",
            s.od_items.keys().collect::<Vec<_>>()
        );
        assert!(
            s.od_items
                .contains_key("Escurel/personal/invoice/inv-2027-01.md"),
            "custom invoice skill must be mirrored: {:?}",
            s.od_items.keys().collect::<Vec<_>>()
        );
        assert!(
            !s.od_items
                .contains_key("Escurel/personal/workflow-run/r1.md"),
            "workflow-run must not be pushed"
        );
        assert!(
            !s.od_items.contains_key("Escurel/personal/inbox/raw.md"),
            "inbox must not be pushed"
        );
        assert!(
            !s.od_items
                .contains_key("Escurel/personal/escurel-agent/a1.md"),
            "escurel-agent must not be pushed"
        );
        assert!(
            !s.od_items.contains_key("Escurel/personal/erp_order/so1.md"),
            "read-only erp_order must not be pushed"
        );
    }
    assert_eq!(
        std::fs::read(tenant.join("markdown/instances/adr/001-sync.md")).unwrap(),
        remote_adr,
        "remote custom skill adr/001-sync.md must be pulled when sync.kinds is omitted"
    );
    assert!(
        !tenant
            .join("markdown/instances/workflow-run/remote-run.md")
            .exists(),
        "remote workflow-run must not be pulled"
    );

    // 3. Explicit `sync.kinds = ["note"]` allowlist is respected and surfaces excluded custom skills in status + preflight!
    let mut cfg = escurel_local::LocalConfig::from_toml_str(
        &std::fs::read_to_string(cli.config_path()).unwrap(),
    )
    .unwrap();
    cfg.workspaces
        .get_mut("personal")
        .unwrap()
        .sync
        .as_mut()
        .unwrap()
        .kinds = Some(vec!["note".to_owned()]);
    std::fs::write(cli.config_path(), cfg.to_toml_pretty().unwrap()).unwrap();

    let st_json = cli.run_json(&["sync", "status", "--workspace", "personal", "--json"]);
    assert_eq!(st_json["sync_health"]["kinds_mode"], "explicit");
    assert_eq!(st_json["sync_health"]["mirrored_kinds"], json!(["note"]));
    let st_excl = st_json["sync_health"]["excluded_kinds"]
        .as_array()
        .expect("excluded_kinds in sync status");
    assert!(
        st_excl
            .iter()
            .any(|e| e["kind"] == "supplier" && e["reason"] == "not_in_allowlist"),
        "{st_excl:?}"
    );
    assert!(
        st_excl
            .iter()
            .any(|e| e["kind"] == "invoice" && e["reason"] == "not_in_allowlist"),
        "{st_excl:?}"
    );

    let st_human = cli.cmd(&["sync", "status", "--workspace", "personal"]);
    assert!(st_human.status.success());
    let st_txt = String::from_utf8_lossy(&st_human.stdout);
    assert!(
        st_txt.contains("supplier") && st_txt.contains("invoice"),
        "human sync status must surface excluded custom skills:\n{st_txt}"
    );
    assert!(
        st_json["sync_health"]["notices"]
            .as_array()
            .is_some_and(|n| n.iter().any(|v| v == "peer_kinds_excluded")),
        "explicit allowlist excluding user skills must emit peer_kinds_excluded notice: {st_json}"
    );

    // Explicit `sync.kinds` dry-run preflight also surfaces excluded skills and warning.
    let dry_explicit = cli.run_json(&[
        "sync",
        "set",
        "--workspace",
        "personal",
        "--kind",
        "onedrive",
        "--folder",
        "Escurel/personal-v2",
        "--client-id",
        "cid-custom",
        "--device-code-url",
        &format!("{origin}/devicecode"),
        "--token-url",
        &format!("{origin}/token"),
        "--api-base",
        &origin,
        "--dry-run",
        "--json",
    ]);
    assert_eq!(dry_explicit["kinds_mode"], "explicit");
    assert_eq!(dry_explicit["mirrored_kinds"], json!(["note"]));
    assert!(
        dry_explicit["warnings"].as_array().is_some_and(|w| w
            .iter()
            .any(|v| v.as_str().is_some_and(|s| s.contains("supplier")))),
        "explicit allowlist preflight must warn about excluded skills: {dry_explicit}"
    );

    task.abort();
}

#[test]
fn sync_set_rejects_overlapping_source_and_target_local_folders() {
    let cli = IsolatedSyncCli::new();
    cli.init_local("personal");

    let src_folder = cli.root.path().join("SyncRoot");
    std::fs::create_dir_all(&src_folder).unwrap();
    let mut cfg_txt = std::fs::read_to_string(cli.config_path()).unwrap();
    cfg_txt.push_str(&format!(
        "\n[workspaces.personal.sync]\nkind = \"local_folder\"\npath = {}\n",
        toml::Value::String(src_folder.display().to_string())
    ));
    std::fs::write(cli.config_path(), cfg_txt).unwrap();

    let nested_target = src_folder.join("nonexistent-nested-target");
    let out = cli.cmd(&[
        "sync",
        "set",
        "--workspace",
        "personal",
        "--kind",
        "local_folder",
        "--path",
        nested_target.to_str().unwrap(),
        "--dry-run",
    ]);
    assert!(
        !out.status.success(),
        "nested local_folder target overlapping source must be rejected"
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.to_ascii_lowercase().contains("overlap"),
        "expected overlap error, got: {err}"
    );
}
