//! End-to-end integration tests for strict `TomlWorkspaceSync` validation,
//! `watch_degraded` readiness, real `IndexerWorkingCopy` conflict isolation, and
//! TWO real `escurel-server --local` instances syncing through real local HTTP
//! OneDrive (Graph) and Google Drive (My Drive) servers.

use std::collections::HashMap;
use std::sync::Arc;

use escurel_server::EscurelConfig;
use serde_json::json;
use tempfile::TempDir;

fn env_map(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

fn source(map: HashMap<String, String>) -> impl Fn(&str) -> Option<String> {
    move |k: &str| map.get(k).cloned()
}

#[test]
fn toml_workspace_sync_denies_unknown_fields_and_invalid_kinds_or_peer_config() {
    let dir = TempDir::new().unwrap();
    let data_dir = dir.path().join("data");

    // 1. Unknown field inside `[workspaces.acme.sync]` fails closed (`deny_unknown_fields`).
    let unknown_field_cfg = dir.path().join("unknown-field.toml");
    std::fs::write(
        &unknown_field_cfg,
        format!(
            r#"
[server]
mode = "local"
data_dir = "{}"
default_workspace = "acme"

[workspaces.acme]
pack = "personal-kb"

[workspaces.acme.sync]
kind = "onedrive"
client_id = "cid"
mystery_field = "nope"
"#,
            data_dir.display()
        ),
    )
    .unwrap();
    let err = EscurelConfig::from_source(&source(env_map(&[
        ("ESCUREL_MODE", "local"),
        ("ESCUREL_CONFIG", unknown_field_cfg.to_str().unwrap()),
    ])))
    .unwrap_err();
    assert!(
        err.to_string().contains("mystery_field") || err.to_string().contains("unknown field"),
        "expected deny_unknown_fields error, got: {err}"
    );

    // 2. Unknown `sync.kind` fails closed instead of silently no-oping.
    let bad_kind_cfg = dir.path().join("bad-kind.toml");
    std::fs::write(
        &bad_kind_cfg,
        format!(
            r#"
[server]
mode = "local"
data_dir = "{}"
default_workspace = "acme"

[workspaces.acme]
pack = "personal-kb"

[workspaces.acme.sync]
kind = "dropbox"
"#,
            data_dir.display()
        ),
    )
    .unwrap();
    let err_kind = EscurelConfig::from_source(&source(env_map(&[
        ("ESCUREL_MODE", "local"),
        ("ESCUREL_CONFIG", bad_kind_cfg.to_str().unwrap()),
    ])))
    .unwrap_err();
    assert!(
        err_kind.to_string().contains("dropbox") || err_kind.to_string().contains("sync.kind"),
        "expected unsupported sync.kind error, got: {err_kind}"
    );

    // 3. `gdrive` without resolved `folder_id` fails closed.
    let missing_fid_cfg = dir.path().join("missing-fid.toml");
    std::fs::write(
        &missing_fid_cfg,
        format!(
            r#"
[server]
mode = "local"
data_dir = "{}"
default_workspace = "acme"

[workspaces.acme]
pack = "personal-kb"

[workspaces.acme.sync]
kind = "gdrive"
folder = "Escurel/Acme"
client_id = "cid"
"#,
            data_dir.display()
        ),
    )
    .unwrap();
    let err_fid = EscurelConfig::from_source(&source(env_map(&[
        ("ESCUREL_MODE", "local"),
        ("ESCUREL_CONFIG", missing_fid_cfg.to_str().unwrap()),
    ])))
    .unwrap_err();
    assert!(
        err_fid.to_string().contains("folder_id"),
        "expected folder_id requirement error, got: {err_fid}"
    );

    // 4. `graph` / `drive` aliases canonicalize cleanly to `onedrive` / `gdrive`.
    let alias_cfg = dir.path().join("aliases.toml");
    std::fs::write(
        &alias_cfg,
        format!(
            r#"
[server]
mode = "local"
data_dir = "{}"
default_workspace = "od"

[workspaces.od]
pack = "personal-kb"

[workspaces.od.sync]
kind = "graph"
folder = "Escurel/OD"
client_id = "cid-od"

[workspaces.gd]
pack = "personal-kb"

[workspaces.gd.sync]
kind = "drive"
folder = "Escurel/GD"
folder_id = "gd-folder-99"
client_id = "cid-gd"
sync_secs = 12
"#,
            data_dir.display()
        ),
    )
    .unwrap();
    let parsed = EscurelConfig::from_source(&source(env_map(&[
        ("ESCUREL_MODE", "local"),
        ("ESCUREL_CONFIG", alias_cfg.to_str().unwrap()),
    ])))
    .unwrap();
    let od = parsed.workspaces.iter().find(|w| w.name == "od").unwrap();
    assert_eq!(od.sync_kind.as_deref(), Some("onedrive"));
    assert_eq!(od.peer_sync.as_ref().map(|p| p.sync_secs), Some(30));
    let gd = parsed.workspaces.iter().find(|w| w.name == "gd").unwrap();
    assert_eq!(gd.sync_kind.as_deref(), Some("gdrive"));
    assert_eq!(
        gd.peer_sync.as_ref().and_then(|p| p.folder_id.as_deref()),
        Some("gd-folder-99")
    );
    assert_eq!(gd.peer_sync.as_ref().map(|p| p.sync_secs), Some(12));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn watcher_init_failure_degrades_readyz_and_sets_watch_degraded() {
    use escurel_server::local_mode::workspace_readyz_status_for_test;
    use escurel_server::{WatchError, WatchStatus};

    let status = WatchStatus {
        path: "/tmp/watched".to_owned(),
        indexed_files: 0,
        last_sync_at: None,
        conflicts: Vec::new(),
        errors: vec![WatchError {
            path: "watcher".to_owned(),
            message: "inotify watch limit reached".to_owned(),
            at: "2026-12-19T12:00:00Z".to_owned(),
        }],
        syncing: false,
        auth_state: None,
    };
    let (ready, body) = workspace_readyz_status_for_test(Some(status), None).await;
    assert!(
        !ready,
        "dead debouncer / watcher error must mark workspace ready=false: {body}"
    );
    assert_eq!(body["ready"], json!(false));
    assert_eq!(body["watch_degraded"], json!(true));
    assert!(
        body["notices"]
            .as_array()
            .is_some_and(|n| n.iter().any(|v| v == "watch_degraded")),
        "expected watch_degraded notice: {body}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn peer_mirror_conflict_copy_does_not_clobber_canonical_duckdb_row_via_real_working_copy() {
    use duckdb::Connection;
    use escurel_embed::{Embedder, ZeroEmbedder};
    use escurel_index::{Indexer, Migrator};
    use escurel_mirror::MirrorScope;
    use escurel_mirror::peer::{PeerMirror, PeerOptions, PushOutcome};
    use escurel_server::IndexerWorkingCopy;
    use escurel_storage::remote::fake::FakeRemoteStore;
    use escurel_storage::{FsStore, Key, LaneStore, RemoteStore};
    use sha2::{Digest as _, Sha256};

    let dir = TempDir::new().unwrap();
    let remote = Arc::new(FakeRemoteStore::new());
    let scope = MirrorScope::new(["note"]);

    let setup_device = |name: &str| {
        let base = dir.path().join(name);
        std::fs::create_dir_all(&base).unwrap();
        let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(base.join("lane")));
        let conn = Connection::open(base.join("escurel.duckdb")).unwrap();
        Migrator::up(&conn).unwrap();
        let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
        let indexer = Arc::new(Indexer::new(store, embedder, conn, "acme-team").unwrap());
        let peer = PeerMirror::open(
            &base.join("peer-state"),
            "acme-team",
            name,
            scope.clone(),
            Arc::clone(&remote) as Arc<dyn RemoteStore>,
            PeerOptions::default(),
        )
        .unwrap();
        (base, indexer, peer)
    };

    let (_dir_a, idx_a, peer_a) = setup_device("device-a");
    let (dir_b, idx_b, peer_b) = setup_device("device-b");

    let skill_md = "---\nkind: skill\nid: note\ndescription: Note.\n---\n# note\n";
    idx_a
        .update_page("markdown/skills/note.md", skill_md)
        .await
        .unwrap();
    idx_b
        .update_page("markdown/skills/note.md", skill_md)
        .await
        .unwrap();

    let page_id = "markdown/instances/note/geschaeftsbericht-q4.md";
    let base_md = "---\nkind: instance\nskill: note\nid: geschaeftsbericht-q4\ntitle: Geschäftsbericht Q4\n---\n# Geschäftsbericht Q4\n\nBasisversion.\n";
    let wc_a = IndexerWorkingCopy::new(&idx_a, None).with_retract_on_archived(true);
    let wc_b = IndexerWorkingCopy::new(&idx_b, None).with_retract_on_archived(true);

    peer_a
        .push_page(&wc_a, page_id, base_md, None)
        .await
        .unwrap();
    peer_b.pull_changes(&wc_b).await.unwrap();

    // Device A writes canonical v2 first.
    let v2_a = "---\nkind: instance\nskill: note\nid: geschaeftsbericht-q4\ntitle: Geschäftsbericht Q4\n---\n# Geschäftsbericht Q4\n\nDevice A Umsatz +18%.\n";
    peer_a.push_page(&wc_a, page_id, v2_a, None).await.unwrap();

    // Device B pushes concurrent conflicting edit carrying the SAME frontmatter `id: geschaeftsbericht-q4`!
    let v2_b = "---\nkind: instance\nskill: note\nid: geschaeftsbericht-q4\ntitle: Geschäftsbericht Q4\n---\n# Geschäftsbericht Q4\n\nDevice B Marge +22%.\n";
    let outcome = peer_b.push_page(&wc_b, page_id, v2_b, None).await.unwrap();
    let conflict_page_id = match outcome {
        PushOutcome::Conflict {
            conflict_page_id, ..
        } => conflict_page_id,
        other => panic!("expected Conflict outcome, got {other:?}"),
    };

    // Verify canonical page on Device B holds Device A's head, and conflict copy holds Device B's edit.
    let canonical_disk = idx_b.read_page_markdown(page_id).await.unwrap().unwrap();
    assert!(canonical_disk.contains("Device A Umsatz +18%"));
    let conflict_disk = idx_b
        .read_page_markdown(&conflict_page_id)
        .await
        .unwrap()
        .unwrap();
    assert!(conflict_disk.contains("Device B Marge +22%"));

    // Query real DuckDB `pages` table directly: canonical row MUST keep canonical `body_hash`!
    let expected_canonical_hash = format!("{:x}", Sha256::digest(v2_a.as_bytes()));
    let expected_conflict_hash = format!("{:x}", Sha256::digest(v2_b.as_bytes()));
    let verify_conn = Connection::open(dir_b.join("escurel.duckdb")).unwrap();
    let canonical_row_hash: String = verify_conn
        .query_row(
            "SELECT body_hash FROM pages WHERE page_id = ?",
            duckdb::params![page_id],
            |r| r.get(0),
        )
        .unwrap();
    let conflict_row_hash: String = verify_conn
        .query_row(
            "SELECT body_hash FROM pages WHERE page_id = ?",
            duckdb::params![conflict_page_id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(canonical_row_hash, expected_canonical_hash);
    assert_eq!(conflict_row_hash, expected_conflict_hash);

    // Also verify remote key for conflict copy exists cleanly.
    let conflict_remote = conflict_page_id
        .strip_prefix("markdown/instances/")
        .unwrap();
    assert!(
        remote
            .stat(&Key::new("acme-team", conflict_remote).unwrap())
            .await
            .unwrap()
            .is_some()
    );
}

#[cfg(any(feature = "graph-store", feature = "drive-store"))]
mod http_e2e {
    use std::collections::BTreeMap;
    use std::net::SocketAddr;
    use std::path::Path;
    use std::sync::Mutex;
    use std::time::Duration;

    use super::*;
    use bytes::Bytes;
    use escurel_storage::SecretString;
    use escurel_storage::remote::device_oauth::StoredToken;
    use escurel_storage::remote::sha256_hex;
    use serde_json::Value;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use tokio::net::{TcpListener, TcpStream};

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
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    }

    impl HttpResponse {
        fn json(status: u16, value: Value) -> Self {
            let reason = match status {
                200 => "OK",
                201 => "Created",
                204 => "No Content",
                400 => "Bad Request",
                401 => "Unauthorized",
                404 => "Not Found",
                409 => "Conflict",
                410 => "Gone",
                412 => "Precondition Failed",
                _ => "Error",
            };
            Self {
                status,
                reason,
                headers: vec![("content-type".into(), "application/json".into())],
                body: serde_json::to_vec(&value).unwrap(),
            }
        }

        fn bytes(status: u16, body: Vec<u8>) -> Self {
            Self {
                status,
                reason: "OK",
                headers: vec![("content-type".into(), "application/octet-stream".into())],
                body,
            }
        }

        fn empty(status: u16) -> Self {
            Self {
                status,
                reason: "No Content",
                headers: Vec::new(),
                body: Vec::new(),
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
        let (path, q) = target.split_once('?').unwrap_or((&target, ""));
        Some(HttpRequest {
            method,
            path: path.to_owned(),
            query: parse_query(q),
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
                        let mut head = format!(
                            "HTTP/1.1 {} {}\r\ncontent-length: {}\r\nconnection: keep-alive\r\n",
                            resp.status,
                            resp.reason,
                            resp.body.len()
                        );
                        for (k, v) in &resp.headers {
                            head.push_str(&format!("{k}: {v}\r\n"));
                        }
                        head.push_str("\r\n");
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

    fn write_0600_oauth_token(data_dir: &Path, ws: &str, provider: &str, access_token: &str) {
        let oauth_dir = data_dir.join("oauth");
        std::fs::create_dir_all(&oauth_dir).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&oauth_dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let path = oauth_dir.join(format!("{ws}-{provider}.json"));
        let token = StoredToken {
            access_token: SecretString::new(access_token),
            refresh_token: Some(SecretString::new("refresh-tok")),
            expires_at_unix: u64::MAX / 2,
            token_type: Some("Bearer".to_owned()),
            scope: None,
        };
        std::fs::write(&path, serde_json::to_vec_pretty(&token).unwrap()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
    }

    fn write_0600_bearer_token(path: &Path, token: &str) {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p).unwrap();
        }
        std::fs::write(path, format!("{token}\n")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
    }

    async fn mcp_call(
        http: &reqwest::Client,
        mcp_url: &str,
        token: &str,
        tool: &str,
        arguments: Value,
    ) -> Value {
        let resp = http
            .post(mcp_url)
            .bearer_auth(token)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": {
                    "name": tool,
                    "arguments": arguments,
                }
            }))
            .send()
            .await
            .expect("POST /mcp");
        assert_eq!(resp.status(), 200, "unexpected HTTP status calling {tool}");
        let body: Value = resp.json().await.expect("decode JSON-RPC");
        assert!(
            body.get("error").is_none(),
            "unexpected JSON-RPC error calling {tool}: {body}"
        );
        assert_ne!(
            body["result"]["isError"],
            json!(true),
            "tool {tool} returned error: {body}"
        );
        body["result"]["structuredContent"].clone()
    }

    #[cfg(feature = "graph-store")]
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn two_local_servers_sync_conflict_and_delete_over_real_http_onedrive() {
        use escurel_storage::remote::graph::quick_xor_hash;

        #[derive(Clone)]
        struct GraphItem {
            id: String,
            path: String,
            versions: Vec<(String, Bytes)>,
            ctag: u64,
            etag: u64,
            deleted: bool,
        }

        #[derive(Clone)]
        struct Session {
            existing_id: Option<String>,
            new_path: Option<String>,
            data: Vec<u8>,
        }

        #[derive(Default)]
        struct GraphState {
            next_id: u64,
            next_session: u64,
            items: BTreeMap<String, GraphItem>,
            sessions: HashMap<String, Session>,
            changes: Vec<String>,
            pause_b_delta: bool,
        }

        let state = Arc::new(Mutex::new(GraphState::default()));
        let st = Arc::clone(&state);
        let origin_holder = Arc::new(Mutex::new(String::new()));
        let oh = Arc::clone(&origin_holder);

        let (addr, remote_task) = spawn_http_server(move |req| {
            let mut s = st.lock().unwrap();
            let origin = oh.lock().unwrap().clone();

            if let Some(sid) = req.path.strip_prefix("/upload/") {
                let Some(sess) = s.sessions.remove(sid) else {
                    return HttpResponse::json(404, json!({"error":{"code":"itemNotFound"}}));
                };
                let mut data = sess.data;
                data.extend_from_slice(&req.body);
                let bytes = Bytes::from(data);
                if let Some(id) = sess.existing_id {
                    let item = s.items.get_mut(&id).unwrap();
                    let next_v = format!("{}.0", item.versions.len() + 1);
                    item.versions.push((next_v, bytes.clone()));
                    item.ctag += 1;
                    item.etag += 1;
                    let ctag = item.ctag;
                    let etag = item.etag;
                    s.changes.push(id.clone());
                    return HttpResponse::json(
                        200,
                        json!({
                            "id": id,
                            "cTag": format!("c:{ctag}"),
                            "eTag": format!("e:{etag}"),
                            "size": bytes.len(),
                            "file": { "hashes": { "quickXorHash": quick_xor_hash(&bytes) } }
                        }),
                    );
                } else {
                    let path = sess.new_path.unwrap();
                    if s.items
                        .values()
                        .any(|it| !it.deleted && it.path.eq_ignore_ascii_case(&path))
                    {
                        return HttpResponse::json(
                            409,
                            json!({"error":{"code":"nameAlreadyExists"}}),
                        );
                    }
                    s.next_id += 1;
                    let id = format!("item-{}", s.next_id);
                    s.items.insert(
                        id.clone(),
                        GraphItem {
                            id: id.clone(),
                            path,
                            versions: vec![("1.0".to_owned(), bytes.clone())],
                            ctag: 1,
                            etag: 1,
                            deleted: false,
                        },
                    );
                    s.changes.push(id.clone());
                    return HttpResponse::json(
                        201,
                        json!({
                            "id": id,
                            "cTag": "c:1",
                            "eTag": "e:1",
                            "size": bytes.len(),
                            "file": { "hashes": { "quickXorHash": quick_xor_hash(&bytes) } }
                        }),
                    );
                }
            }

            let auth = req
                .headers
                .get("authorization")
                .cloned()
                .unwrap_or_default();
            if auth != "Bearer tok-device-a" && auth != "Bearer tok-device-b" {
                return HttpResponse::json(401, json!({"error":{"code":"InvalidAuthenticationToken"}}));
            }
            let rest = req.path.strip_prefix("/v1.0/me/drive").unwrap_or("");

            // Folder creation from ensure_parents
            if (rest == "/root/children" || rest.ends_with(":/children")) && req.method == "POST" {
                return HttpResponse::json(201, json!({ "id": "folder-ok", "folder": {} }));
            }

            if let Some(mid) = rest
                .strip_prefix("/root:/")
                .and_then(|r| r.strip_suffix(":/createUploadSession"))
                && req.method == "POST"
            {
                if s.items
                    .values()
                    .any(|it| !it.deleted && it.path.eq_ignore_ascii_case(mid))
                {
                    return HttpResponse::json(
                        409,
                        json!({"error":{"code":"nameAlreadyExists"}}),
                    );
                }
                s.next_session += 1;
                let sid = format!("s-{}", s.next_session);
                s.sessions.insert(
                    sid.clone(),
                    Session {
                        existing_id: None,
                        new_path: Some(mid.to_owned()),
                        data: Vec::new(),
                    },
                );
                return HttpResponse::json(
                    200,
                    json!({ "uploadUrl": format!("{origin}/upload/{sid}") }),
                );
            }

            if let Some(mid) = rest
                .strip_prefix("/root:/")
                .and_then(|r| r.strip_suffix(":/delta"))
                && req.method == "GET"
            {
                if s.pause_b_delta && auth == "Bearer tok-device-b" {
                    // Return empty delta without advancing token while test stages conflict.
                    let cur_tok = req.query.get("token").cloned().unwrap_or_else(|| "0".to_owned());
                    return HttpResponse::json(
                        200,
                        json!({
                            "value": [],
                            "@odata.deltaLink": format!("{origin}/v1.0/me/drive/root:/{mid}:/delta?token={cur_tok}")
                        }),
                    );
                }
                let prefix = format!("{mid}/");
                let token = req.query.get("token").map(String::as_str);
                let mut value = Vec::new();
                match token {
                    Some("latest") => {}
                    None => {
                        for it in s.items.values().filter(|it| !it.deleted) {
                            if let Some(rel) = it.path.strip_prefix(&prefix) {
                                let name = rel.rsplit('/').next().unwrap_or(rel);
                                let parent = it.path.rsplit_once('/').map_or("", |(p, _)| p);
                                value.push(json!({
                                    "id": it.id,
                                    "name": name,
                                    "file": {},
                                    "parentReference": { "path": format!("/drive/root:/{parent}") }
                                }));
                            }
                        }
                    }
                    Some(t) => {
                        let from = t.parse::<usize>().unwrap_or(0);
                        for id in s.changes.iter().skip(from) {
                            let it = &s.items[id];
                            if it.deleted {
                                value.push(json!({ "id": it.id, "deleted": { "state": "deleted" } }));
                            } else if it.path.starts_with(&prefix) {
                                let name = it.path.rsplit('/').next().unwrap_or(&it.path);
                                let parent = it.path.rsplit_once('/').map_or("", |(p, _)| p);
                                value.push(json!({
                                    "id": it.id,
                                    "name": name,
                                    "file": {},
                                    "parentReference": { "path": format!("/drive/root:/{parent}") }
                                }));
                            }
                        }
                    }
                }
                return HttpResponse::json(
                    200,
                    json!({
                        "value": value,
                        "@odata.deltaLink": format!("{origin}/v1.0/me/drive/root:/{mid}:/delta?token={}", s.changes.len())
                    }),
                );
            }

            if let Some(mid) = rest
                .strip_prefix("/root:/")
                .and_then(|r| r.strip_suffix(":/children"))
                && req.method == "GET"
            {
                let prefix = format!("{mid}/");
                let mut val = Vec::new();
                let mut folders = std::collections::BTreeSet::new();
                for it in s.items.values().filter(|it| !it.deleted) {
                    if let Some(sub) = it.path.strip_prefix(&prefix) {
                        if let Some((dir, _)) = sub.split_once('/') {
                            folders.insert(dir.to_owned());
                        } else {
                            val.push(json!({ "id": it.id, "name": sub, "file": {} }));
                        }
                    }
                }
                for f in folders {
                    val.push(json!({ "id": format!("folder-{f}"), "name": f, "folder": {} }));
                }
                return HttpResponse::json(200, json!({ "value": val }));
            }

            if let Some(mid) = rest
                .strip_prefix("/root:/")
                .and_then(|r| r.strip_suffix(':'))
                && req.method == "GET"
            {
                if let Some(it) = s
                    .items
                    .values()
                    .find(|it| !it.deleted && it.path.eq_ignore_ascii_case(mid))
                {
                    let latest = it.versions.last().unwrap();
                    return HttpResponse::json(
                        200,
                        json!({
                            "id": it.id,
                            "cTag": format!("c:{}", it.ctag),
                            "eTag": format!("e:{}", it.etag),
                            "size": latest.1.len(),
                            "file": { "hashes": { "quickXorHash": quick_xor_hash(&latest.1) } }
                        }),
                    );
                }
                return HttpResponse::json(404, json!({"error":{"code":"itemNotFound"}}));
            }

            if let Some(after) = rest.strip_prefix("/items/") {
                if let Some((id, ver_rest)) = after.split_once("/versions/")
                    && let Some(vid) = ver_rest.strip_suffix("/content")
                    && req.method == "GET"
                {
                    if let Some(it) = s.items.get(id).filter(|it| !it.deleted)
                        && let Some((_, body)) = it.versions.iter().find(|(v, _)| v == vid)
                    {
                        return HttpResponse::bytes(200, body.to_vec());
                    }
                    return HttpResponse::json(404, json!({"error":{"code":"itemNotFound"}}));
                }
                if let Some(id) = after.strip_suffix("/versions")
                    && req.method == "GET"
                {
                    let Some(it) = s.items.get(id).filter(|it| !it.deleted) else {
                        return HttpResponse::json(404, json!({"error":{"code":"itemNotFound"}}));
                    };
                    let vals: Vec<_> = it
                        .versions
                        .iter()
                        .rev()
                        .map(|(v, b)| json!({ "id": v, "size": b.len() }))
                        .collect();
                    return HttpResponse::json(200, json!({ "value": vals }));
                }
                if let Some(id) = after.strip_suffix("/content")
                    && req.method == "GET"
                {
                    let Some(it) = s.items.get(id).filter(|it| !it.deleted) else {
                        return HttpResponse::json(404, json!({"error":{"code":"itemNotFound"}}));
                    };
                    return HttpResponse::bytes(200, it.versions.last().unwrap().1.to_vec());
                }
                if let Some(id) = after.strip_suffix("/createUploadSession")
                    && req.method == "POST"
                {
                    let Some(it) = s.items.get(id).filter(|it| !it.deleted) else {
                        return HttpResponse::json(404, json!({"error":{"code":"itemNotFound"}}));
                    };
                    let expected_ctag = format!("c:{}", it.ctag);
                    if req.headers.get("if-match").map(String::as_str) != Some(expected_ctag.as_str())
                    {
                        return HttpResponse::json(
                            412,
                            json!({"error":{"code":"preconditionFailed"}}),
                        );
                    }
                    s.next_session += 1;
                    let sid = format!("s-{}", s.next_session);
                    s.sessions.insert(
                        sid.clone(),
                        Session {
                            existing_id: Some(id.to_owned()),
                            new_path: None,
                            data: Vec::new(),
                        },
                    );
                    return HttpResponse::json(
                        200,
                        json!({ "uploadUrl": format!("{origin}/upload/{sid}") }),
                    );
                }
                if !after.contains('/') {
                    let id = after;
                    let Some(it) = s.items.get_mut(id).filter(|it| !it.deleted) else {
                        return HttpResponse::json(404, json!({"error":{"code":"itemNotFound"}}));
                    };
                    if req.method == "GET" {
                        let latest = it.versions.last().unwrap();
                        let name = it.path.rsplit('/').next().unwrap_or(&it.path);
                        let parent = it.path.rsplit_once('/').map_or("", |(p, _)| p);
                        return HttpResponse::json(
                            200,
                            json!({
                                "id": it.id,
                                "name": name,
                                "cTag": format!("c:{}", it.ctag),
                                "eTag": format!("e:{}", it.etag),
                                "size": latest.1.len(),
                                "file": { "hashes": { "quickXorHash": quick_xor_hash(&latest.1) } },
                                "parentReference": { "path": format!("/drive/root:/{parent}") }
                            }),
                        );
                    }
                    if req.method == "DELETE" {
                        let expected_etag = format!("e:{}", it.etag);
                        if req.headers.get("if-match").map(String::as_str)
                            != Some(expected_etag.as_str())
                        {
                            return HttpResponse::json(
                                412,
                                json!({"error":{"code":"preconditionFailed"}}),
                            );
                        }
                        it.deleted = true;
                        let did = it.id.clone();
                        s.changes.push(did);
                        return HttpResponse::empty(204);
                    }
                }
            }
            HttpResponse::json(404, json!({"error":{"code":"notFound"}}))
        })
        .await;
        *origin_holder.lock().unwrap() = format!("http://{addr}");

        let root = TempDir::new().unwrap();
        let setup_server_cfg = |name: &str, device_name: &str, oauth_tok: &str, bearer: &str| {
            let dev_dir = root.path().join(name);
            let data_dir = dev_dir.join("data");
            let tok_path = dev_dir.join("token");
            let cfg_path = dev_dir.join("config.toml");
            write_0600_bearer_token(&tok_path, bearer);
            write_0600_oauth_token(&data_dir, "acme-team", "onedrive", oauth_tok);
            std::fs::write(
                &cfg_path,
                format!(
                    r#"
[server]
mode = "local"
data_dir = "{data}"
listen = "127.0.0.1:0"
default_workspace = "acme-team"

[embedding]
provider = "zero"

[workspaces.acme-team]
pack = "personal-kb"

[workspaces.acme-team.sync]
kind = "graph"
folder = "Escurel/AcmeTeam"
mode = "peer"
client_id = "cid-onedrive-e2e"
device_name = "{device_name}"
sync_secs = 1
kinds = ["note"]
api_base = "http://{addr}/v1.0"
token_url = "http://{addr}/oauth/token"
device_code_url = "http://{addr}/oauth/devicecode"
"#,
                    data = data_dir.display(),
                ),
            )
            .unwrap();
            (data_dir, tok_path, cfg_path)
        };

        let (_data_a, tok_a_path, cfg_a_path) =
            setup_server_cfg("device-a", "macbook-a", "tok-device-a", "bearer-a");
        let (data_b, tok_b_path, cfg_b_path) =
            setup_server_cfg("device-b", "thinkpad-b", "tok-device-b", "bearer-b");

        let cfg_a = EscurelConfig::from_source(&source(env_map(&[
            ("ESCUREL_MODE", "local"),
            ("ESCUREL_CONFIG", cfg_a_path.to_str().unwrap()),
            ("ESCUREL_LOCAL_TOKEN_FILE", tok_a_path.to_str().unwrap()),
        ])))
        .unwrap();
        let cfg_b = EscurelConfig::from_source(&source(env_map(&[
            ("ESCUREL_MODE", "local"),
            ("ESCUREL_CONFIG", cfg_b_path.to_str().unwrap()),
            ("ESCUREL_LOCAL_TOKEN_FILE", tok_b_path.to_str().unwrap()),
        ])))
        .unwrap();

        let srv_a = cfg_a.build().await.unwrap();
        let srv_b = cfg_b.build().await.unwrap();
        let base_a = format!("http://{}", srv_a.handle.local_addr);
        let base_b = format!("http://{}", srv_b.handle.local_addr);
        let mcp_a = format!("{base_a}/w/acme-team/mcp");
        let mcp_b = format!("{base_b}/w/acme-team/mcp");
        let http = reqwest::Client::new();

        // Seed `note` skill on both servers.
        let skill_md = "---\nkind: skill\nid: note\ndescription: Note.\n---\n# note\n";
        mcp_call(
            &http,
            &mcp_a,
            "bearer-a",
            "update_page",
            json!({ "page_id": "markdown/skills/note.md", "content": skill_md }),
        )
        .await;
        mcp_call(
            &http,
            &mcp_b,
            "bearer-b",
            "update_page",
            json!({ "page_id": "markdown/skills/note.md", "content": skill_md }),
        )
        .await;

        // 1. Write realistic German+English page on Device A via `/w/acme-team/mcp`.
        let page_id = "markdown/instances/note/geschaeftsbericht-q4.md";
        let page_v1 = "---\nkind: instance\nskill: note\nid: geschaeftsbericht-q4\ntitle: Geschäftsbericht Q4\n---\n# Geschäftsbericht Q4\n\nUmsatzwachstum im Cloud-Geschäft bei stabiler Marge (Q4 summary).\n";
        mcp_call(
            &http,
            &mcp_a,
            "bearer-a",
            "update_page",
            json!({ "page_id": page_id, "content": page_v1 }),
        )
        .await;

        // 2. Wait for Device B background pull loop to pull and make it searchable!
        let mut pulled_to_b = false;
        for _ in 0..50 {
            let hits = mcp_call(
                &http,
                &mcp_b,
                "bearer-b",
                "search",
                json!({ "q": "Geschäftsbericht Umsatzwachstum", "k": 10 }),
            )
            .await;
            if hits["hits"]
                .as_array()
                .is_some_and(|arr| arr.iter().any(|h| h["page_id"] == page_id))
            {
                pulled_to_b = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        assert!(
            pulled_to_b,
            "Device B must pull Geschäftsbericht Q4 from remote OneDrive and index it for search"
        );

        // Verify `/w/acme-team/readyz` and `/readyz` surface `peer_sync`.
        let ws_ready_b: Value = http
            .get(format!("{base_b}/w/acme-team/readyz"))
            .bearer_auth("bearer-b")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(ws_ready_b["peer_sync"]["provider"], "onedrive");
        assert_eq!(ws_ready_b["peer_sync"]["folder"], "Escurel/AcmeTeam");
        assert!(ws_ready_b["peer_sync"]["synced_pages"].as_u64().unwrap() >= 1);
        assert!(ws_ready_b["peer_sync"]["last_sync_at"].as_str().is_some());
        assert_eq!(ws_ready_b["peer_sync"]["errors"], json!([]));

        let root_ready_b: Value = http
            .get(format!("{base_b}/readyz"))
            .bearer_auth("bearer-b")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(
            root_ready_b["workspaces"]["acme-team"]["peer_sync"]["provider"],
            "onedrive"
        );

        // 3. Concurrent conflicting edits on Device A & Device B.
        state.lock().unwrap().pause_b_delta = true;
        let page_v2_a = "---\nkind: instance\nskill: note\nid: geschaeftsbericht-q4\ntitle: Geschäftsbericht Q4\n---\n# Geschäftsbericht Q4\n\nDeviceAUpdateToken: Umsatz +18%.\n";
        mcp_call(
            &http,
            &mcp_a,
            "bearer-a",
            "update_page",
            json!({ "page_id": page_id, "content": page_v2_a }),
        )
        .await;

        let page_v2_b = "---\nkind: instance\nskill: note\nid: geschaeftsbericht-q4\ntitle: Geschäftsbericht Q4\n---\n# Geschäftsbericht Q4\n\nDeviceBConflictToken: Marge +22%.\n";
        mcp_call(
            &http,
            &mcp_b,
            "bearer-b",
            "update_page",
            json!({ "page_id": page_id, "content": page_v2_b }),
        )
        .await;
        state.lock().unwrap().pause_b_delta = false;

        // Device B's `/w/acme-team/readyz` must surface the conflict, canonical stays DeviceA, conflict copy preserves DeviceB!
        let ws_ready_conflict: Value = http
            .get(format!("{base_b}/w/acme-team/readyz"))
            .bearer_auth("bearer-b")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let conflicts = ws_ready_conflict["peer_sync"]["conflicts"]
            .as_array()
            .expect("peer_sync.conflicts array");
        assert!(
            !conflicts.is_empty(),
            "expected surfaced conflict in readyz: {ws_ready_conflict}"
        );
        let conflict_page_id = conflicts[0]["conflict_page_id"]
            .as_str()
            .expect("conflict_page_id");
        assert!(conflict_page_id.contains(".conflict-thinkpad-b-"));

        // Verify canonical page on Device B holds DeviceAUpdateToken (not clobbered!) and conflict copy holds DeviceBConflictToken!
        let canon_b = mcp_call(
            &http,
            &mcp_b,
            "bearer-b",
            "expand",
            json!({ "page_id": page_id }),
        )
        .await;
        assert!(
            canon_b["body"]
                .as_str()
                .is_some_and(|b| b.contains("DeviceAUpdateToken")),
            "canonical page must hold Device A's head: {canon_b}"
        );
        let conflict_b = mcp_call(
            &http,
            &mcp_b,
            "bearer-b",
            "expand",
            json!({ "page_id": conflict_page_id }),
        )
        .await;
        assert!(
            conflict_b["body"]
                .as_str()
                .is_some_and(|b| b.contains("DeviceBConflictToken")),
            "conflict copy must preserve Device B's edit: {conflict_b}"
        );

        // 4. Delete page on Device A -> soft-archives cleanly on Device B!
        mcp_call(
            &http,
            &mcp_a,
            "bearer-a",
            "delete_page",
            json!({ "page_id": page_id }),
        )
        .await;

        let mut archived_on_b = false;
        for _ in 0..50 {
            let hits = mcp_call(
                &http,
                &mcp_b,
                "bearer-b",
                "search",
                json!({ "q": "DeviceAUpdateToken", "k": 10 }),
            )
            .await;
            let still_present = hits["hits"]
                .as_array()
                .is_some_and(|arr| arr.iter().any(|h| h["page_id"] == page_id));
            if !still_present {
                archived_on_b = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        assert!(
            archived_on_b,
            "deleting page on Device A must soft-archive it out of Device B search"
        );
        let lane_file_b = std::fs::read_to_string(
            data_b
                .join("workspaces/acme-team/tenants/acme-team")
                .join(page_id),
        )
        .unwrap();
        assert!(
            lane_file_b.contains("archived: true"),
            "soft-archived lane markdown on Device B must retain archived: true, got:\n{lane_file_b}"
        );

        srv_a.handle.shutdown().await;
        srv_b.handle.shutdown().await;
        remote_task.abort();
    }

    #[cfg(feature = "drive-store")]
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn two_local_servers_sync_and_delete_over_real_http_gdrive() {
        #[derive(Clone)]
        struct DriveFile {
            id: String,
            name: String,
            parent: String,
            mime: String,
            trashed: bool,
            revs: Vec<(String, Bytes)>,
            etag: u64,
        }

        struct DriveState {
            next_id: u64,
            next_rev: u64,
            files: BTreeMap<String, DriveFile>,
            changes: Vec<String>,
        }

        let mut files = BTreeMap::new();
        files.insert(
            "gd-kb-folder".to_owned(),
            DriveFile {
                id: "gd-kb-folder".to_owned(),
                name: "AcmeDriveKB".to_owned(),
                parent: "root".to_owned(),
                mime: "application/vnd.google-apps.folder".to_owned(),
                trashed: false,
                revs: Vec::new(),
                etag: 1,
            },
        );
        let state = Arc::new(Mutex::new(DriveState {
            next_id: 1,
            next_rev: 1,
            files,
            changes: Vec::new(),
        }));

        let st = Arc::clone(&state);
        let (addr, remote_task) = spawn_http_server(move |req| {
            let mut s = st.lock().unwrap();
            let auth = req
                .headers
                .get("authorization")
                .cloned()
                .unwrap_or_default();
            if auth != "Bearer gd-tok-a" && auth != "Bearer gd-tok-b" {
                return HttpResponse::json(401, json!({}));
            }
            if req.method == "GET" && req.path == "/drive/v3/files/generateIds" {
                s.next_id += 1;
                return HttpResponse::json(200, json!({ "ids": [format!("gd-f-{}", s.next_id)] }));
            }
            if req.method == "POST" && req.path == "/upload/drive/v3/files" {
                let ct = req.headers.get("content-type").cloned().unwrap_or_default();
                let boundary = ct.split("boundary=").nth(1).unwrap().trim();
                let marker = format!("--{boundary}\r\n").into_bytes();
                let raw = &req.body;
                let first = raw
                    .windows(marker.len())
                    .position(|w| w == marker.as_slice())
                    .unwrap()
                    + marker.len();
                let second_rel = raw[first..]
                    .windows(marker.len())
                    .position(|w| w == marker.as_slice())
                    .unwrap();
                let part1 = std::str::from_utf8(&raw[first..first + second_rel]).unwrap();
                let json_str = part1.split("\r\n\r\n").nth(1).unwrap().trim();
                let meta: Value = serde_json::from_str(json_str).unwrap();
                let rest = &raw[first + second_rel + marker.len()..];
                let body_start = rest.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
                let end_marker = format!("\r\n--{boundary}--").into_bytes();
                let body_end = rest[body_start..]
                    .windows(end_marker.len())
                    .position(|w| w == end_marker.as_slice())
                    .unwrap();
                let file_bytes = Bytes::copy_from_slice(&rest[body_start..body_start + body_end]);

                let id = meta["id"].as_str().unwrap().to_owned();
                if s.files.contains_key(&id) {
                    return HttpResponse::json(409, json!({}));
                }
                s.next_rev += 1;
                let rev_id = format!("r-{}", s.next_rev);
                let f = DriveFile {
                    id: id.clone(),
                    name: meta["name"].as_str().unwrap().to_owned(),
                    parent: meta["parents"][0].as_str().unwrap().to_owned(),
                    mime: meta["mimeType"].as_str().unwrap().to_owned(),
                    trashed: false,
                    revs: vec![(rev_id.clone(), file_bytes.clone())],
                    etag: 1,
                };
                let sha = sha256_hex(&file_bytes);
                s.files.insert(id.clone(), f.clone());
                s.changes.push(id);
                return HttpResponse::json(
                    200,
                    json!({
                        "id": f.id,
                        "name": f.name,
                        "mimeType": f.mime,
                        "parents": [f.parent],
                        "trashed": false,
                        "headRevisionId": rev_id,
                        "sha256Checksum": sha,
                        "size": file_bytes.len().to_string(),
                        "createdTime": "2026-12-19T00:00:00Z"
                    }),
                );
            }
            if req.path == "/drive/v3/files" {
                if req.method == "POST" {
                    let meta: Value = serde_json::from_slice(&req.body).unwrap();
                    s.next_id += 1;
                    let id = format!("gd-folder-{}", s.next_id);
                    let f = DriveFile {
                        id: id.clone(),
                        name: meta["name"].as_str().unwrap().to_owned(),
                        parent: meta["parents"][0].as_str().unwrap().to_owned(),
                        mime: meta["mimeType"].as_str().unwrap().to_owned(),
                        trashed: false,
                        revs: Vec::new(),
                        etag: 1,
                    };
                    s.files.insert(id.clone(), f);
                    return HttpResponse::json(200, json!({ "id": id }));
                }
                if req.method == "GET" {
                    let q = req.query.get("q").cloned().unwrap_or_default();
                    let mut matched = Vec::new();
                    for f in s.files.values().filter(|f| !f.trashed) {
                        if !q.contains(&format!("'{}' in parents", f.parent)) {
                            continue;
                        }
                        if q.contains("mimeType = 'application/vnd.google-apps.folder'")
                            && f.mime != "application/vnd.google-apps.folder"
                        {
                            continue;
                        }
                        if let Some((_, rest)) = q.split_once("name = '")
                            && let Some((wanted, _)) = rest.split_once('\'')
                            && f.name != wanted
                        {
                            continue;
                        }
                        let head = f.revs.last();
                        matched.push(json!({
                            "id": f.id,
                            "name": f.name,
                            "mimeType": f.mime,
                            "parents": [f.parent],
                            "trashed": false,
                            "headRevisionId": head.map(|(r, _)| r.clone()),
                            "sha256Checksum": head.map(|(_, b)| sha256_hex(b)),
                            "size": head.map(|(_, b)| b.len().to_string()),
                            "createdTime": "2026-12-19T00:00:00Z"
                        }));
                    }
                    return HttpResponse::json(200, json!({ "files": matched }));
                }
            }
            if let Some(after) = req.path.strip_prefix("/drive/v3/files/") {
                if let Some((id, rev_id)) = after.split_once("/revisions/") {
                    let Some(f) = s.files.get(id) else {
                        return HttpResponse::json(404, json!({}));
                    };
                    let Some((rid, body)) = f.revs.iter().find(|(r, _)| r == rev_id) else {
                        return HttpResponse::json(404, json!({}));
                    };
                    if req.query.get("alt").map(String::as_str) == Some("media") {
                        return HttpResponse::bytes(200, body.to_vec());
                    }
                    return HttpResponse::json(
                        200,
                        json!({ "id": rid, "size": body.len().to_string() }),
                    );
                }
                if let Some(id) = after.strip_suffix("/revisions") {
                    let Some(f) = s.files.get(id) else {
                        return HttpResponse::json(404, json!({}));
                    };
                    let revs: Vec<_> = f
                        .revs
                        .iter()
                        .map(|(r, b)| json!({ "id": r, "size": b.len().to_string() }))
                        .collect();
                    return HttpResponse::json(200, json!({ "revisions": revs }));
                }
                if !after.contains('/') && req.method == "GET" {
                    let Some(f) = s.files.get(after) else {
                        return HttpResponse::json(404, json!({}));
                    };
                    let head = f.revs.last();
                    return HttpResponse::json(
                        200,
                        json!({
                            "id": f.id,
                            "name": f.name,
                            "mimeType": f.mime,
                            "parents": [f.parent],
                            "trashed": f.trashed,
                            "headRevisionId": head.map(|(r, _)| r.clone()),
                            "sha256Checksum": head.map(|(_, b)| sha256_hex(b)),
                            "size": head.map(|(_, b)| b.len().to_string()),
                            "createdTime": "2026-12-19T00:00:00Z"
                        }),
                    );
                }
            }
            if let Some(after) = req.path.strip_prefix("/drive/v2/files/") {
                if let Some(id) = after.strip_suffix("/trash")
                    && req.method == "POST"
                {
                    let Some(f) = s.files.get_mut(id) else {
                        return HttpResponse::json(404, json!({}));
                    };
                    if req.headers.get("if-match").map(String::as_str)
                        != Some(format!("e:{}", f.etag).as_str())
                    {
                        return HttpResponse::json(412, json!({}));
                    }
                    f.trashed = true;
                    f.etag += 1;
                    let fid = f.id.clone();
                    s.changes.push(id.to_owned());
                    return HttpResponse::json(200, json!({ "id": fid }));
                }
                if !after.contains('/') && req.method == "GET" {
                    let Some(f) = s.files.get(after) else {
                        return HttpResponse::json(404, json!({}));
                    };
                    return HttpResponse::json(
                        200,
                        json!({
                            "etag": format!("e:{}", f.etag),
                            "headRevisionId": f.revs.last().map(|(r, _)| r.clone()),
                            "mimeType": f.mime,
                            "labels": { "trashed": f.trashed }
                        }),
                    );
                }
            }
            if req.method == "GET" && req.path == "/drive/v3/changes/startPageToken" {
                return HttpResponse::json(
                    200,
                    json!({ "startPageToken": s.changes.len().to_string() }),
                );
            }
            if req.method == "GET" && req.path == "/drive/v3/changes" {
                let from: usize = req
                    .query
                    .get("pageToken")
                    .and_then(|t| t.parse().ok())
                    .unwrap_or(0);
                let mut changes = Vec::new();
                for id in s.changes.iter().skip(from) {
                    let f = &s.files[id];
                    if f.trashed {
                        changes.push(json!({ "fileId": f.id, "removed": true }));
                    } else {
                        let head = f.revs.last();
                        changes.push(json!({
                            "fileId": f.id,
                            "removed": false,
                            "file": {
                                "id": f.id,
                                "name": f.name,
                                "mimeType": f.mime,
                                "parents": [f.parent],
                                "trashed": false,
                                "headRevisionId": head.map(|(r, _)| r.clone()),
                                "sha256Checksum": head.map(|(_, b)| sha256_hex(b)),
                                "size": head.map(|(_, b)| b.len().to_string()),
                                "createdTime": "2026-12-19T00:00:00Z"
                            }
                        }));
                    }
                }
                return HttpResponse::json(
                    200,
                    json!({
                        "changes": changes,
                        "newStartPageToken": s.changes.len().to_string()
                    }),
                );
            }
            HttpResponse::json(404, json!({}))
        })
        .await;

        let root = TempDir::new().unwrap();
        let setup_cfg = |name: &str, device_name: &str, oauth_tok: &str, bearer: &str| {
            let dev_dir = root.path().join(name);
            let data_dir = dev_dir.join("data");
            let tok_path = dev_dir.join("token");
            let cfg_path = dev_dir.join("config.toml");
            write_0600_bearer_token(&tok_path, bearer);
            write_0600_oauth_token(&data_dir, "acme-team", "gdrive", oauth_tok);
            std::fs::write(
                &cfg_path,
                format!(
                    r#"
[server]
mode = "local"
data_dir = "{data}"
listen = "127.0.0.1:0"
default_workspace = "acme-team"

[embedding]
provider = "zero"

[workspaces.acme-team]
pack = "personal-kb"

[workspaces.acme-team.sync]
kind = "drive"
folder = "AcmeDriveKB"
folder_id = "gd-kb-folder"
mode = "peer"
client_id = "cid-gdrive-e2e"
device_name = "{device_name}"
sync_secs = 1
kinds = ["note"]
api_base = "http://{addr}"
token_url = "http://{addr}/oauth/token"
device_code_url = "http://{addr}/oauth/devicecode"
"#,
                    data = data_dir.display(),
                ),
            )
            .unwrap();
            (tok_path, cfg_path)
        };

        let (tok_a_path, cfg_a_path) = setup_cfg("gd-a", "linux-a", "gd-tok-a", "bearer-a");
        let (tok_b_path, cfg_b_path) = setup_cfg("gd-b", "linux-b", "gd-tok-b", "bearer-b");

        let cfg_a = EscurelConfig::from_source(&source(env_map(&[
            ("ESCUREL_MODE", "local"),
            ("ESCUREL_CONFIG", cfg_a_path.to_str().unwrap()),
            ("ESCUREL_LOCAL_TOKEN_FILE", tok_a_path.to_str().unwrap()),
        ])))
        .unwrap();
        let cfg_b = EscurelConfig::from_source(&source(env_map(&[
            ("ESCUREL_MODE", "local"),
            ("ESCUREL_CONFIG", cfg_b_path.to_str().unwrap()),
            ("ESCUREL_LOCAL_TOKEN_FILE", tok_b_path.to_str().unwrap()),
        ])))
        .unwrap();

        let srv_a = cfg_a.build().await.unwrap();
        let srv_b = cfg_b.build().await.unwrap();
        let base_a = format!("http://{}", srv_a.handle.local_addr);
        let base_b = format!("http://{}", srv_b.handle.local_addr);
        let mcp_a = format!("{base_a}/w/acme-team/mcp");
        let mcp_b = format!("{base_b}/w/acme-team/mcp");
        let http = reqwest::Client::new();

        let skill_md = "---\nkind: skill\nid: note\ndescription: Note.\n---\n# note\n";
        mcp_call(
            &http,
            &mcp_a,
            "bearer-a",
            "update_page",
            json!({ "page_id": "markdown/skills/note.md", "content": skill_md }),
        )
        .await;
        mcp_call(
            &http,
            &mcp_b,
            "bearer-b",
            "update_page",
            json!({ "page_id": "markdown/skills/note.md", "content": skill_md }),
        )
        .await;

        let page_id = "markdown/instances/note/steuererklaerung-2026.md";
        let page_md = "---\nkind: instance\nskill: note\nid: steuererklaerung-2026\ntitle: Steuererklärung 2026\n---\n# Steuererklärung 2026\n\nGDriveSyncCheckToken: Belege und Abschreibungen.\n";
        mcp_call(
            &http,
            &mcp_a,
            "bearer-a",
            "update_page",
            json!({ "page_id": page_id, "content": page_md }),
        )
        .await;

        let mut synced = false;
        for _ in 0..50 {
            let hits = mcp_call(
                &http,
                &mcp_b,
                "bearer-b",
                "search",
                json!({ "q": "GDriveSyncCheckToken", "k": 10 }),
            )
            .await;
            if hits["hits"]
                .as_array()
                .is_some_and(|arr| arr.iter().any(|h| h["page_id"] == page_id))
            {
                synced = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        assert!(synced, "Drive page must sync from Device A to Device B");

        let ready_b: Value = http
            .get(format!("{base_b}/w/acme-team/readyz"))
            .bearer_auth("bearer-b")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(ready_b["peer_sync"]["provider"], "gdrive");
        assert_eq!(ready_b["peer_sync"]["folder"], "AcmeDriveKB");
        assert_eq!(ready_b["peer_sync"]["folder_id"], "gd-kb-folder");

        // Delete on Device A -> soft-archives cleanly on Device B over Google Drive.
        mcp_call(
            &http,
            &mcp_a,
            "bearer-a",
            "delete_page",
            json!({ "page_id": page_id }),
        )
        .await;

        let mut gd_archived = false;
        for _ in 0..50 {
            let hits = mcp_call(
                &http,
                &mcp_b,
                "bearer-b",
                "search",
                json!({ "q": "GDriveSyncCheckToken", "k": 10 }),
            )
            .await;
            let still_present = hits["hits"]
                .as_array()
                .is_some_and(|arr| arr.iter().any(|h| h["page_id"] == page_id));
            if !still_present {
                gd_archived = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        assert!(
            gd_archived,
            "deleting page on Device A must soft-archive it out of Device B search over Google Drive"
        );

        srv_a.handle.shutdown().await;
        srv_b.handle.shutdown().await;
        remote_task.abort();
    }
}
