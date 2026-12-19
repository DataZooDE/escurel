//! Real local TCP/HTTP integration tests for RFC 8628 Device Authorization
//! Grant (`remote::device_oauth`), personal OneDrive (`/me/drive`) on
//! `GraphStore`, and personal My Drive on `DriveStore`.
#![cfg(all(feature = "graph-store", feature = "drive-store"))]

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use bytes::Bytes;
use escurel_storage::remote::device_oauth::{
    DeviceCodeResponse, DeviceOAuthConfig, DeviceOAuthTokenProvider, GOOGLE_DEVICE_AUTH_URL,
    GOOGLE_DRIVE_SCOPE, GOOGLE_TOKEN_URL, MICROSOFT_DEVICE_AUTH_URL, MICROSOFT_SCOPES,
    MICROSOFT_TOKEN_URL, StoredToken,
};
use escurel_storage::remote::drive::{DriveConfig, DriveStore};
use escurel_storage::remote::graph::{GraphStore, GraphStoreConfig, quick_xor_hash};
use escurel_storage::remote::sha256_hex;
use escurel_storage::{ChangesSince, EntryKind, Key, RemoteStore, SecretString, StoreError};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

fn key(p: &str) -> Key {
    Key::new("local", p).unwrap()
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

// ---------------------------------------------------------------------------
// Minimal real HTTP/1.1 test server over tokio::net::TcpListener
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct HttpRequest {
    method: String,
    path: String,
    query: HashMap<String, String>,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

#[derive(Debug, Clone)]
struct HttpResponse {
    status: u16,
    reason: &'static str,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl HttpResponse {
    fn json(status: u16, value: serde_json::Value) -> Self {
        let reason = match status {
            200 => "OK",
            201 => "Created",
            202 => "Accepted",
            204 => "No Content",
            400 => "Bad Request",
            401 => "Unauthorized",
            403 => "Forbidden",
            404 => "Not Found",
            409 => "Conflict",
            412 => "Precondition Failed",
            _ => "Error",
        };
        let body = serde_json::to_vec(&value).unwrap();
        Self {
            status,
            reason,
            headers: vec![("content-type".into(), "application/json".into())],
            body,
        }
    }

    fn bytes(status: u16, body: Vec<u8>) -> Self {
        let reason = match status {
            200 => "OK",
            _ => "Error",
        };
        Self {
            status,
            reason,
            headers: vec![("content-type".into(), "application/octet-stream".into())],
            body,
        }
    }

    fn empty(status: u16) -> Self {
        let reason = match status {
            204 => "No Content",
            _ => "OK",
        };
        Self {
            status,
            reason,
            headers: Vec::new(),
            body: Vec::new(),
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
    let request_line = lines.next()?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?.to_owned();
    let target = parts.next()?.to_owned();

    let mut headers = HashMap::new();
    let mut content_length = 0usize;
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            let k = name.trim().to_ascii_lowercase();
            let v = value.trim().to_owned();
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
    let query = url::form_urlencoded::parse(query_str.as_bytes())
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();

    Some(HttpRequest {
        method,
        path: path.to_owned(),
        query,
        headers,
        body,
    })
}

async fn write_http_response(stream: &mut TcpStream, resp: HttpResponse) {
    let mut out = format!(
        "HTTP/1.1 {} {}\r\nContent-Length: {}\r\nConnection: close\r\n",
        resp.status,
        resp.reason,
        resp.body.len()
    );
    for (k, v) in resp.headers {
        out.push_str(&format!("{k}: {v}\r\n"));
    }
    out.push_str("\r\n");
    let _ = stream.write_all(out.as_bytes()).await;
    let _ = stream.write_all(&resp.body).await;
    let _ = stream.flush().await;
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
                if let Some(req) = read_http_request(&mut stream).await {
                    let resp = h(req);
                    write_http_response(&mut stream, resp).await;
                }
            });
        }
    });
    (addr, task)
}

fn parse_form(body: &[u8]) -> HashMap<String, String> {
    url::form_urlencoded::parse(body)
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect()
}

// ---------------------------------------------------------------------------
// Tests: Presets, Validation, Redaction, RFC 8628 Flow, Refresh, Persistence
// ---------------------------------------------------------------------------

#[test]
fn presets_and_validation_match_provider_endpoints() {
    let dir = tempfile::tempdir().unwrap();
    let token_path = dir.path().join("oauth.json");

    let ms = DeviceOAuthConfig::microsoft_graph("ms-client-id", &token_path);
    assert_eq!(ms.device_authorization_url, MICROSOFT_DEVICE_AUTH_URL);
    assert_eq!(ms.token_url, MICROSOFT_TOKEN_URL);
    assert_eq!(
        ms.scopes,
        MICROSOFT_SCOPES
            .iter()
            .map(|s| (*s).to_owned())
            .collect::<Vec<_>>()
    );
    assert!(
        ms.device_authorization_url
            .contains("/common/oauth2/v2.0/devicecode")
    );
    assert!(ms.token_url.contains("/common/oauth2/v2.0/token"));

    let gd = DeviceOAuthConfig::google_drive("gd-client-id", &token_path);
    assert_eq!(gd.device_authorization_url, GOOGLE_DEVICE_AUTH_URL);
    assert_eq!(gd.token_url, GOOGLE_TOKEN_URL);
    assert_eq!(gd.scopes, vec![GOOGLE_DRIVE_SCOPE.to_owned()]);

    // Non-loopback plaintext HTTP is refused.
    let mut insecure = ms.clone();
    insecure.token_url = "http://evil.example.com/token".to_owned();
    assert!(DeviceOAuthTokenProvider::new(insecure).is_err());

    let mut insecure_auth = ms;
    insecure_auth.device_authorization_url = "http://evil.example.com/device".to_owned();
    assert!(DeviceOAuthTokenProvider::new(insecure_auth).is_err());
}

#[test]
fn debug_and_errors_redact_tokens_and_secrets() {
    let dir = tempfile::tempdir().unwrap();
    let token_path = dir.path().join("token.json");

    let mut cfg = DeviceOAuthConfig::google_drive("cid", &token_path);
    cfg.client_secret = Some(SecretString::new("super-secret-client-pw"));
    let cfg_dbg = format!("{cfg:?}");
    assert!(!cfg_dbg.contains("super-secret-client-pw"), "{cfg_dbg}");
    assert!(cfg_dbg.contains("<redacted>"), "{cfg_dbg}");

    let flow = DeviceCodeResponse {
        user_code: "ABCD-EFGH".to_owned(),
        verification_uri: "https://example.com/device".to_owned(),
        verification_uri_complete: None,
        device_code: "secret-device-code-999".to_owned(),
        interval_secs: 5,
        expires_in_secs: 600,
        message: None,
    };
    let flow_dbg = format!("{flow:?}");
    assert!(!flow_dbg.contains("secret-device-code-999"), "{flow_dbg}");
    assert!(flow_dbg.contains("ABCD-EFGH"), "{flow_dbg}");

    let stored = StoredToken {
        access_token: SecretString::new("ya29.secret-access-token"),
        refresh_token: Some(SecretString::new("1//secret-refresh-token")),
        expires_at_unix: now_unix() + 3600,
        token_type: Some("Bearer".to_owned()),
        scope: Some("drive.file".to_owned()),
    };
    let tok_dbg = format!("{stored:?}");
    assert!(!tok_dbg.contains("ya29.secret-access-token"), "{tok_dbg}");
    assert!(!tok_dbg.contains("1//secret-refresh-token"), "{tok_dbg}");
    assert!(tok_dbg.contains("<redacted>"), "{tok_dbg}");

    let provider = DeviceOAuthTokenProvider::new(cfg).unwrap();
    let prov_dbg = format!("{provider:?}");
    assert!(!prov_dbg.contains("super-secret-client-pw"), "{prov_dbg}");
}

#[tokio::test]
async fn device_flow_handles_pending_and_slow_down_and_persists_0600_atomically() {
    #[derive(Default)]
    struct AuthState {
        poll_times: Vec<Instant>,
        responses: VecDeque<HttpResponse>,
    }

    let state = Arc::new(Mutex::new(AuthState::default()));
    {
        let mut s = state.lock().unwrap();
        s.responses.push_back(HttpResponse::json(
            400,
            serde_json::json!({ "error": "authorization_pending" }),
        ));
        s.responses.push_back(HttpResponse::json(
            400,
            serde_json::json!({ "error": "slow_down" }),
        ));
        s.responses.push_back(HttpResponse::json(
            200,
            serde_json::json!({
                "access_token": "ms-access-token-1",
                "refresh_token": "ms-refresh-token-1",
                "expires_in": 3600,
                "token_type": "Bearer",
                "scope": "Files.ReadWrite offline_access User.Read"
            }),
        ));
    }

    let st = Arc::clone(&state);
    let (addr, server) =
        spawn_http_server(move |req| match (req.method.as_str(), req.path.as_str()) {
            ("POST", "/common/oauth2/v2.0/devicecode") => {
                let form = parse_form(&req.body);
                assert_eq!(form.get("client_id").map(String::as_str), Some("cid-ms"));
                assert_eq!(
                    form.get("scope").map(String::as_str),
                    Some("Files.ReadWrite offline_access User.Read")
                );
                HttpResponse::json(
                    200,
                    serde_json::json!({
                        "device_code": "dev-code-xyz",
                        "user_code": "WXYZ-1234",
                        "verification_uri": "https://microsoft.com/devicelogin",
                        "expires_in": 600,
                        "interval": 0
                    }),
                )
            }
            ("POST", "/common/oauth2/v2.0/token") => {
                let form = parse_form(&req.body);
                assert_eq!(
                    form.get("grant_type").map(String::as_str),
                    Some("urn:ietf:params:oauth:grant-type:device_code")
                );
                assert_eq!(
                    form.get("device_code").map(String::as_str),
                    Some("dev-code-xyz")
                );
                assert_eq!(form.get("client_id").map(String::as_str), Some("cid-ms"));

                let mut s = st.lock().unwrap();
                s.poll_times.push(Instant::now());
                s.responses.pop_front().unwrap()
            }
            _ => HttpResponse::json(404, serde_json::json!({ "error": "not_found" })),
        })
        .await;

    let dir = tempfile::tempdir().unwrap();
    let token_path = dir.path().join("nested/oauth/ms.json");
    let mut cfg = DeviceOAuthConfig::new(
        format!("http://{addr}/common/oauth2/v2.0/devicecode"),
        format!("http://{addr}/common/oauth2/v2.0/token"),
        "cid-ms",
        MICROSOFT_SCOPES.iter().map(|s| (*s).to_owned()).collect(),
        &token_path,
    );
    // Keep slow_down observable (>= 150ms) without making tests sluggish,
    // while verifying the interval strictly increased after `slow_down`.
    cfg.slow_down_increment = Duration::from_millis(150);

    let provider = DeviceOAuthTokenProvider::new(cfg.clone()).unwrap();
    let flow = provider.start_device_flow().await.unwrap();
    assert_eq!(flow.user_code, "WXYZ-1234");
    assert_eq!(flow.verification_uri, "https://microsoft.com/devicelogin");
    assert_eq!(flow.device_code, "dev-code-xyz");
    assert_eq!(flow.interval_secs, 0);
    assert_eq!(flow.expires_in_secs, 600);

    let token = provider.poll_for_token(&flow).await.unwrap();
    assert_eq!(token.access_token.expose(), "ms-access-token-1");
    assert_eq!(
        token.refresh_token.as_ref().map(SecretString::expose),
        Some("ms-refresh-token-1")
    );

    // Check poll timing: 3 polls; gap between poll 2 (slow_down) and poll 3 >= 150ms.
    let poll_times = state.lock().unwrap().poll_times.clone();
    assert_eq!(poll_times.len(), 3);
    assert!(
        poll_times[2].duration_since(poll_times[1]) >= Duration::from_millis(140),
        "slow_down did not increase polling interval"
    );

    // Check file exists, mode 0600 on Unix, and contains persisted JSON.
    assert!(token_path.exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&token_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "token file must be mode 0600, got {mode:o}");
    }

    // A fresh provider instance loads the persisted token without hitting /token.
    let provider2 = DeviceOAuthTokenProvider::new(cfg).unwrap();
    let tok2 = provider2.access_token().await.unwrap();
    assert_eq!(tok2.expose(), "ms-access-token-1");
    assert_eq!(state.lock().unwrap().poll_times.len(), 3);

    server.abort();
}

#[tokio::test]
async fn device_flow_stops_on_expired_token_and_access_denied() {
    for (oauth_err, expected_fragment) in
        [("expired_token", "expired"), ("access_denied", "denied")]
    {
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_c = Arc::clone(&calls);
        let err_str = oauth_err.to_owned();
        let (addr, server) =
            spawn_http_server(move |req| match (req.method.as_str(), req.path.as_str()) {
                ("POST", "/device/code") => HttpResponse::json(
                    200,
                    serde_json::json!({
                        "device_code": "dc-1",
                        "user_code": "UC-1",
                        "verification_url": "https://www.google.com/device",
                        "expires_in": 600,
                        "interval": 1
                    }),
                ),
                ("POST", "/token") => {
                    calls_c.fetch_add(1, Ordering::SeqCst);
                    HttpResponse::json(400, serde_json::json!({ "error": err_str }))
                }
                _ => HttpResponse::json(404, serde_json::json!({})),
            })
            .await;

        let dir = tempfile::tempdir().unwrap();
        let cfg = DeviceOAuthConfig::new(
            format!("http://{addr}/device/code"),
            format!("http://{addr}/token"),
            "cid-gd",
            vec![GOOGLE_DRIVE_SCOPE.to_owned()],
            dir.path().join("gd.json"),
        );
        let provider = DeviceOAuthTokenProvider::new(cfg).unwrap();
        let flow = provider.start_device_flow().await.unwrap();
        assert_eq!(flow.verification_uri, "https://www.google.com/device");

        let err = provider.poll_for_token(&flow).await.unwrap_err();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let msg = err.to_string().to_ascii_lowercase();
        assert!(msg.contains(expected_fragment), "err={err}");
        assert!(!msg.contains("dc-1"), "must not leak device_code: {err}");

        server.abort();
    }
}

#[tokio::test]
async fn expired_token_refreshes_automatically_and_persists_rotated_refresh_token() {
    let refresh_calls = Arc::new(AtomicUsize::new(0));
    let seen_refresh_tokens = Arc::new(Mutex::new(Vec::<String>::new()));

    let rc = Arc::clone(&refresh_calls);
    let srt = Arc::clone(&seen_refresh_tokens);
    let (addr, server) = spawn_http_server(move |req| {
        if req.method == "POST" && req.path == "/token" {
            let form = parse_form(&req.body);
            assert_eq!(
                form.get("grant_type").map(String::as_str),
                Some("refresh_token")
            );
            let rt = form.get("refresh_token").cloned().unwrap_or_default();
            srt.lock().unwrap().push(rt);
            let n = rc.fetch_add(1, Ordering::SeqCst) + 1;
            if n == 1 {
                HttpResponse::json(
                    200,
                    serde_json::json!({
                        "access_token": "fresh-access-1",
                        "refresh_token": "rotated-refresh-2",
                        "expires_in": 3600,
                        "token_type": "Bearer"
                    }),
                )
            } else {
                // Simulate a provider that omits refresh_token on subsequent refresh:
                // existing rotated refresh token must be preserved.
                HttpResponse::json(
                    200,
                    serde_json::json!({
                        "access_token": "fresh-access-2",
                        "expires_in": 3600,
                        "token_type": "Bearer"
                    }),
                )
            }
        } else {
            HttpResponse::json(404, serde_json::json!({}))
        }
    })
    .await;

    let dir = tempfile::tempdir().unwrap();
    let token_path = dir.path().join("tok.json");

    // Seed an expired token on disk with mode 0600.
    let expired = StoredToken {
        access_token: SecretString::new("stale-access-0"),
        refresh_token: Some(SecretString::new("initial-refresh-1")),
        expires_at_unix: now_unix().saturating_sub(60),
        token_type: Some("Bearer".to_owned()),
        scope: None,
    };
    std::fs::write(&token_path, serde_json::to_vec(&expired).unwrap()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&token_path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }

    let cfg = DeviceOAuthConfig::new(
        format!("http://{addr}/device"),
        format!("http://{addr}/token"),
        "cid",
        vec!["Files.ReadWrite".into()],
        &token_path,
    );
    let provider = DeviceOAuthTokenProvider::new(cfg.clone()).unwrap();

    // First call triggers automatic refresh.
    let tok1 = provider.access_token().await.unwrap();
    assert_eq!(tok1.expose(), "fresh-access-1");
    // Second call uses in-memory cache (no second HTTP call).
    let tok1_cached = provider.access_token().await.unwrap();
    assert_eq!(tok1_cached.expose(), "fresh-access-1");
    assert_eq!(refresh_calls.load(Ordering::SeqCst), 1);

    // Check rotated refresh token was persisted atomically with mode 0600.
    let on_disk: StoredToken =
        serde_json::from_slice(&std::fs::read(&token_path).unwrap()).unwrap();
    assert_eq!(on_disk.access_token.expose(), "fresh-access-1");
    assert_eq!(
        on_disk.refresh_token.as_ref().map(SecretString::expose),
        Some("rotated-refresh-2")
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&token_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    // Simulate 401 invalidation -> refreshes using rotated-refresh-2!
    provider.invalidate().await;
    let tok2 = provider.access_token().await.unwrap();
    assert_eq!(tok2.expose(), "fresh-access-2");
    assert_eq!(
        *seen_refresh_tokens.lock().unwrap(),
        vec![
            "initial-refresh-1".to_owned(),
            "rotated-refresh-2".to_owned()
        ]
    );

    // rotated-refresh-2 must still be preserved on disk even when server omitted it.
    let on_disk2: StoredToken =
        serde_json::from_slice(&std::fs::read(&token_path).unwrap()).unwrap();
    assert_eq!(on_disk2.access_token.expose(), "fresh-access-2");
    assert_eq!(
        on_disk2.refresh_token.as_ref().map(SecretString::expose),
        Some("rotated-refresh-2")
    );

    server.abort();
}

#[tokio::test]
async fn concurrent_access_token_calls_only_refresh_once() {
    let refresh_calls = Arc::new(AtomicUsize::new(0));
    let rc = Arc::clone(&refresh_calls);
    let (addr, server) = spawn_http_server(move |req| {
        if req.method == "POST" && req.path == "/token" {
            rc.fetch_add(1, Ordering::SeqCst);
            HttpResponse::json(
                200,
                serde_json::json!({
                    "access_token": "single-flight-access",
                    "refresh_token": "single-flight-refresh",
                    "expires_in": 3600
                }),
            )
        } else {
            HttpResponse::json(404, serde_json::json!({}))
        }
    })
    .await;

    let dir = tempfile::tempdir().unwrap();
    let token_path = dir.path().join("tok.json");
    let expired = StoredToken {
        access_token: SecretString::new("old-access"),
        refresh_token: Some(SecretString::new("old-refresh")),
        expires_at_unix: 1,
        token_type: Some("Bearer".to_owned()),
        scope: None,
    };
    std::fs::write(&token_path, serde_json::to_vec(&expired).unwrap()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&token_path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }

    let cfg = DeviceOAuthConfig::new(
        format!("http://{addr}/device"),
        format!("http://{addr}/token"),
        "cid",
        vec![],
        &token_path,
    );
    let provider = Arc::new(DeviceOAuthTokenProvider::new(cfg).unwrap());
    let mut handles = Vec::new();
    for _ in 0..8 {
        let p = Arc::clone(&provider);
        handles.push(tokio::spawn(async move { p.access_token().await.unwrap() }));
    }
    for h in handles {
        assert_eq!(h.await.unwrap().expose(), "single-flight-access");
    }
    assert_eq!(refresh_calls.load(Ordering::SeqCst), 1);

    server.abort();
}

#[cfg(unix)]
#[tokio::test]
async fn refuses_token_file_with_non_0600_permissions_without_leaking_tokens() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let token_path = dir.path().join("exposed.json");
    let stored = StoredToken {
        access_token: SecretString::new("secret-access-should-not-leak"),
        refresh_token: Some(SecretString::new("secret-refresh-should-not-leak")),
        expires_at_unix: now_unix() + 3600,
        token_type: None,
        scope: None,
    };
    std::fs::write(&token_path, serde_json::to_vec(&stored).unwrap()).unwrap();
    std::fs::set_permissions(&token_path, std::fs::Permissions::from_mode(0o644)).unwrap();

    let cfg = DeviceOAuthConfig::new(
        "https://login.example.com/device",
        "https://login.example.com/token",
        "cid",
        vec![],
        &token_path,
    );
    let provider = DeviceOAuthTokenProvider::new(cfg).unwrap();
    let err = provider.access_token().await.unwrap_err().to_string();
    assert!(err.contains("mode 600"), "{err}");
    assert!(!err.contains("secret-access-should-not-leak"), "{err}");
    assert!(!err.contains("secret-refresh-should-not-leak"), "{err}");
}

// ---------------------------------------------------------------------------
// Real HTTP Integration: GraphStore (/me/drive) via DeviceOAuthTokenProvider
// ---------------------------------------------------------------------------

#[tokio::test]
async fn graph_personal_onedrive_roundtrip_with_device_oauth_and_401_refresh() {
    #[derive(Clone)]
    struct ItemState {
        id: String,
        path: String, // relative to root, e.g. "EscurelKB/notes/hello.md"
        versions: Vec<(String, Bytes)>,
        ctag: u64,
        etag: u64,
        deleted: bool,
    }

    #[derive(Clone)]
    struct SessionState {
        existing_id: Option<String>,
        new_path: Option<String>,
        data: Vec<u8>,
    }

    #[derive(Default)]
    struct GraphState {
        active_token: String,
        token_refreshes: usize,
        next_id: u64,
        next_session: u64,
        items: BTreeMap<String, ItemState>,
        sessions: HashMap<String, SessionState>,
        requests: Vec<String>,
        force_401_once: bool,
    }

    let state = Arc::new(Mutex::new(GraphState {
        active_token: "graph-tok-1".to_owned(),
        force_401_once: false,
        ..Default::default()
    }));

    let st = Arc::clone(&state);
    let addr_holder = Arc::new(Mutex::new(String::new()));
    let ah = Arc::clone(&addr_holder);

    let (addr, server) = spawn_http_server(move |req| {
        let mut s = st.lock().unwrap();
        let origin = ah.lock().unwrap().clone();

        if req.method == "POST" && req.path == "/oauth/token" {
            s.token_refreshes += 1;
            s.active_token = format!("graph-tok-{}", s.token_refreshes + 1);
            return HttpResponse::json(
                200,
                serde_json::json!({
                    "access_token": s.active_token,
                    "refresh_token": format!("graph-ref-{}", s.token_refreshes + 1),
                    "expires_in": 3600
                }),
            );
        }

        // Upload sessions are pre-authorized (no bearer auth).
        if let Some(sess_id) = req.path.strip_prefix("/upload/") {
            assert!(
                !req.headers.contains_key("authorization"),
                "upload URL must not receive Authorization"
            );
            let Some(SessionState {
                existing_id,
                new_path,
                mut data,
            }) = s.sessions.remove(sess_id)
            else {
                return HttpResponse::json(
                    404,
                    serde_json::json!({"error":{"code":"itemNotFound"}}),
                );
            };
            data.extend_from_slice(&req.body);
            let bytes = Bytes::from(data);
            if let Some(id) = existing_id {
                let item = s.items.get_mut(&id).unwrap();
                let next_v = format!("{}.0", item.versions.len() + 1);
                item.versions.push((next_v, bytes.clone()));
                item.ctag += 1;
                item.etag += 1;
                return HttpResponse::json(
                    200,
                    serde_json::json!({
                        "id": item.id,
                        "cTag": format!("c:{}", item.ctag),
                        "eTag": format!("e:{}", item.etag),
                        "size": bytes.len(),
                        "file": { "hashes": { "quickXorHash": quick_xor_hash(&bytes) } }
                    }),
                );
            } else {
                let path = new_path.unwrap();
                if s.items
                    .values()
                    .any(|it| !it.deleted && it.path.eq_ignore_ascii_case(&path))
                {
                    return HttpResponse::json(
                        409,
                        serde_json::json!({"error":{"code":"nameAlreadyExists"}}),
                    );
                }
                s.next_id += 1;
                let id = format!("item-{}", s.next_id);
                let item = ItemState {
                    id: id.clone(),
                    path,
                    versions: vec![("1.0".to_owned(), bytes.clone())],
                    ctag: 1,
                    etag: 1,
                    deleted: false,
                };
                s.items.insert(id.clone(), item);
                return HttpResponse::json(
                    201,
                    serde_json::json!({
                        "id": id,
                        "cTag": "c:1",
                        "eTag": "e:1",
                        "size": bytes.len(),
                        "file": { "hashes": { "quickXorHash": quick_xor_hash(&bytes) } }
                    }),
                );
            }
        }

        // All Graph API calls MUST use /v1.0/me/drive/... and carry valid Bearer token.
        s.requests.push(format!("{} {}", req.method, req.path));
        assert!(
            req.path.starts_with("/v1.0/me/drive/"),
            "expected /v1.0/me/drive/... path, got {}",
            req.path
        );
        let auth_hdr = req
            .headers
            .get("authorization")
            .cloned()
            .unwrap_or_default();
        if s.force_401_once || auth_hdr != format!("Bearer {}", s.active_token) {
            s.force_401_once = false;
            return HttpResponse::json(
                401,
                serde_json::json!({"error":{"code":"InvalidAuthenticationToken"}}),
            );
        }

        let rest = req.path.strip_prefix("/v1.0/me/drive").unwrap();

        // /root:/<path>:/createUploadSession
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
                    serde_json::json!({"error":{"code":"nameAlreadyExists"}}),
                );
            }
            s.next_session += 1;
            let sid = format!("s-{}", s.next_session);
            s.sessions.insert(
                sid.clone(),
                SessionState {
                    existing_id: None,
                    new_path: Some(mid.to_owned()),
                    data: Vec::new(),
                },
            );
            return HttpResponse::json(
                200,
                serde_json::json!({ "uploadUrl": format!("{origin}/upload/{sid}") }),
            );
        }

        // /root:/<path>:/children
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
                        val.push(serde_json::json!({
                            "id": it.id,
                            "name": sub,
                            "file": {}
                        }));
                    }
                }
            }
            for f in folders {
                val.push(serde_json::json!({
                    "id": format!("folder-{f}"),
                    "name": f,
                    "folder": {}
                }));
            }
            return HttpResponse::json(200, serde_json::json!({ "value": val }));
        }

        // /root:/<path>:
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
                    serde_json::json!({
                        "id": it.id,
                        "cTag": format!("c:{}", it.ctag),
                        "eTag": format!("e:{}", it.etag),
                        "size": latest.1.len(),
                        "file": { "hashes": { "quickXorHash": quick_xor_hash(&latest.1) } }
                    }),
                );
            }
            return HttpResponse::json(404, serde_json::json!({"error":{"code":"itemNotFound"}}));
        }

        // /items/<id>/versions/<vid>/content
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
                return HttpResponse::json(
                    404,
                    serde_json::json!({"error":{"code":"itemNotFound"}}),
                );
            }

            if let Some(id) = after.strip_suffix("/versions")
                && req.method == "GET"
            {
                let Some(it) = s.items.get(id).filter(|it| !it.deleted) else {
                    return HttpResponse::json(
                        404,
                        serde_json::json!({"error":{"code":"itemNotFound"}}),
                    );
                };
                let vals: Vec<_> = it
                    .versions
                    .iter()
                    .rev()
                    .map(|(v, b)| serde_json::json!({ "id": v, "size": b.len() }))
                    .collect();
                return HttpResponse::json(200, serde_json::json!({ "value": vals }));
            }

            if let Some(id) = after.strip_suffix("/content")
                && req.method == "GET"
            {
                let Some(it) = s.items.get(id).filter(|it| !it.deleted) else {
                    return HttpResponse::json(
                        404,
                        serde_json::json!({"error":{"code":"itemNotFound"}}),
                    );
                };
                return HttpResponse::bytes(200, it.versions.last().unwrap().1.to_vec());
            }

            if let Some(id) = after.strip_suffix("/createUploadSession")
                && req.method == "POST"
            {
                let Some(it) = s.items.get(id).filter(|it| !it.deleted) else {
                    return HttpResponse::json(
                        404,
                        serde_json::json!({"error":{"code":"itemNotFound"}}),
                    );
                };
                let expected_ctag = format!("c:{}", it.ctag);
                if req.headers.get("if-match").map(String::as_str) != Some(expected_ctag.as_str()) {
                    return HttpResponse::json(
                        412,
                        serde_json::json!({"error":{"code":"preconditionFailed"}}),
                    );
                }
                s.next_session += 1;
                let sid = format!("s-{}", s.next_session);
                s.sessions.insert(
                    sid.clone(),
                    SessionState {
                        existing_id: Some(id.to_owned()),
                        new_path: None,
                        data: Vec::new(),
                    },
                );
                return HttpResponse::json(
                    200,
                    serde_json::json!({ "uploadUrl": format!("{origin}/upload/{sid}") }),
                );
            }

            if !after.contains('/') {
                let id = after;
                let Some(it) = s.items.get_mut(id).filter(|it| !it.deleted) else {
                    return HttpResponse::json(
                        404,
                        serde_json::json!({"error":{"code":"itemNotFound"}}),
                    );
                };
                if req.method == "GET" {
                    let latest = it.versions.last().unwrap();
                    return HttpResponse::json(
                        200,
                        serde_json::json!({
                            "id": it.id,
                            "cTag": format!("c:{}", it.ctag),
                            "eTag": format!("e:{}", it.etag),
                            "size": latest.1.len(),
                            "file": { "hashes": { "quickXorHash": quick_xor_hash(&latest.1) } }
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
                            serde_json::json!({"error":{"code":"preconditionFailed"}}),
                        );
                    }
                    it.deleted = true;
                    return HttpResponse::empty(204);
                }
            }
        }

        HttpResponse::json(404, serde_json::json!({ "error": { "code": "notFound" } }))
    })
    .await;
    *addr_holder.lock().unwrap() = format!("http://{addr}");

    let dir = tempfile::tempdir().unwrap();
    let token_path = dir.path().join("ms_token.json");
    let seeded = StoredToken {
        access_token: SecretString::new("graph-tok-1"),
        refresh_token: Some(SecretString::new("graph-ref-1")),
        expires_at_unix: now_unix() + 3600,
        token_type: Some("Bearer".to_owned()),
        scope: Some("Files.ReadWrite offline_access".to_owned()),
    };
    std::fs::write(&token_path, serde_json::to_vec(&seeded).unwrap()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&token_path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }

    let oauth_cfg = DeviceOAuthConfig::new(
        format!("http://{addr}/oauth/devicecode"),
        format!("http://{addr}/oauth/token"),
        "cid-personal",
        MICROSOFT_SCOPES.iter().map(|s| (*s).to_owned()).collect(),
        &token_path,
    );
    let provider = Arc::new(DeviceOAuthTokenProvider::new(oauth_cfg).unwrap());
    let mut cfg = GraphStoreConfig::personal_onedrive(Arc::clone(&provider), "EscurelKB");
    cfg.graph_url = format!("http://{addr}/v1.0");

    let store = GraphStore::new(cfg).unwrap();
    assert_eq!(store.target(), "graph:me/EscurelKB");

    // Create -> Read -> Replace -> Stale Replace -> Versions -> List -> Delete
    assert!(store.stat(&key("notes/hello.md")).await.unwrap().is_none());
    let v1 = store
        .create(
            &key("notes/hello.md"),
            Bytes::from_static(b"# Hello OneDrive"),
        )
        .await
        .unwrap();
    assert_eq!(v1.version, "1.0");
    assert_eq!(v1.sha256, sha256_hex(b"# Hello OneDrive"));

    let read1 = store.read(&v1.file).await.unwrap();
    assert_eq!(read1.body, Bytes::from_static(b"# Hello OneDrive"));

    let v2 = store
        .replace(
            &v1.file,
            Bytes::from_static(b"# Updated OneDrive"),
            &v1.version,
        )
        .await
        .unwrap();
    assert_eq!(v2.version, "2.0");

    // Stale conditional replace must fail with Changed.
    let stale = store
        .replace(&v1.file, Bytes::from_static(b"stale"), &v1.version)
        .await;
    assert!(matches!(stale, Err(StoreError::Changed(_))), "{stale:?}");

    let listed = store.list_folder().await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].path.as_deref(), Some("notes/hello.md"));
    assert_eq!(listed[0].kind, EntryKind::File);

    // Trigger 401 once -> GraphStore invalidates provider, refreshes token, retries read!
    state.lock().unwrap().force_401_once = true;
    let read2 = store.read(&v1.file).await.unwrap();
    assert_eq!(read2.body, Bytes::from_static(b"# Updated OneDrive"));
    assert_eq!(state.lock().unwrap().token_refreshes, 1);

    let on_disk: StoredToken =
        serde_json::from_slice(&std::fs::read(&token_path).unwrap()).unwrap();
    assert_eq!(on_disk.access_token.expose(), "graph-tok-2");
    assert_eq!(
        on_disk.refresh_token.as_ref().map(SecretString::expose),
        Some("graph-ref-2")
    );

    store.delete(&v1.file, &v2.version).await.unwrap();
    assert!(store.stat(&key("notes/hello.md")).await.unwrap().is_none());

    server.abort();
}

// ---------------------------------------------------------------------------
// Real HTTP Integration: DriveStore (My Drive) via DeviceOAuthTokenProvider
// ---------------------------------------------------------------------------

#[tokio::test]
async fn drive_my_drive_roundtrip_omits_shared_drive_params_and_uses_device_oauth() {
    #[derive(Clone)]
    struct DriveFileState {
        id: String,
        name: String,
        parent: String,
        mime: String,
        trashed: bool,
        revs: Vec<(String, Bytes)>,
        etag: u64,
    }

    struct DriveState {
        active_token: String,
        next_id: u64,
        next_rev: u64,
        files: BTreeMap<String, DriveFileState>,
        changes: Vec<String>,
    }

    let mut files = BTreeMap::new();
    files.insert(
        "my-kb-folder".to_owned(),
        DriveFileState {
            id: "my-kb-folder".to_owned(),
            name: "EscurelKB".to_owned(),
            parent: "root".to_owned(),
            mime: "application/vnd.google-apps.folder".to_owned(),
            trashed: false,
            revs: Vec::new(),
            etag: 1,
        },
    );

    let state = Arc::new(Mutex::new(DriveState {
        active_token: "gd-tok-1".to_owned(),
        next_id: 1,
        next_rev: 1,
        files,
        changes: Vec::new(),
    }));

    let st = Arc::clone(&state);
    let (addr, server) = spawn_http_server(move |req| {
        // Strictly reject shared-drive parameters/paths in My Drive mode!
        for forbidden_param in [
            "supportsAllDrives",
            "includeItemsFromAllDrives",
            "driveId",
            "corpora",
        ] {
            if req.query.contains_key(forbidden_param) {
                return HttpResponse::json(
                    400,
                    serde_json::json!({
                        "error": {
                            "errors": [{ "reason": format!("forbiddenParam:{forbidden_param}") }]
                        }
                    }),
                );
            }
        }
        assert!(
            !req.path.starts_with("/drive/v3/drives"),
            "My Drive mode must not call /drive/v3/drives: {}",
            req.path
        );

        let mut s = st.lock().unwrap();
        let auth_hdr = req
            .headers
            .get("authorization")
            .cloned()
            .unwrap_or_default();
        if auth_hdr != format!("Bearer {}", s.active_token) {
            return HttpResponse::json(401, serde_json::json!({}));
        }

        // generateIds
        if req.method == "GET" && req.path == "/drive/v3/files/generateIds" {
            s.next_id += 1;
            return HttpResponse::json(
                200,
                serde_json::json!({ "ids": [format!("gd-file-{}", s.next_id)] }),
            );
        }

        // multipart create (/upload/drive/v3/files)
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
            let meta: serde_json::Value = serde_json::from_str(json_str).unwrap();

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
                return HttpResponse::json(409, serde_json::json!({}));
            }
            s.next_rev += 1;
            let rev_id = format!("r-{}", s.next_rev);
            let f = DriveFileState {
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
            s.changes.push(id.clone());
            return HttpResponse::json(
                200,
                serde_json::json!({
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

        // files.list or create folder (/drive/v3/files)
        if req.path == "/drive/v3/files" {
            if req.method == "POST" {
                let meta: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
                s.next_id += 1;
                let id = format!("gd-folder-{}", s.next_id);
                let f = DriveFileState {
                    id: id.clone(),
                    name: meta["name"].as_str().unwrap().to_owned(),
                    parent: meta["parents"][0].as_str().unwrap().to_owned(),
                    mime: meta["mimeType"].as_str().unwrap().to_owned(),
                    trashed: false,
                    revs: Vec::new(),
                    etag: 1,
                };
                s.files.insert(id.clone(), f);
                return HttpResponse::json(200, serde_json::json!({ "id": id }));
            }
            if req.method == "GET" {
                let q = req.query.get("q").cloned().unwrap_or_default();
                let mut matched = Vec::new();
                for f in s.files.values().filter(|f| !f.trashed) {
                    let parent_match = q.contains(&format!("'{}' in parents", f.parent));
                    if !parent_match {
                        continue;
                    }
                    if q.contains("mimeType = 'application/vnd.google-apps.folder'")
                        && f.mime != "application/vnd.google-apps.folder"
                    {
                        continue;
                    }
                    if let Some((_, rest)) = q.split_once("name = '")
                        && let Some((wanted_name, _)) = rest.split_once('\'')
                        && f.name != wanted_name
                    {
                        continue;
                    }
                    let head = f.revs.last();
                    matched.push(serde_json::json!({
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
                return HttpResponse::json(200, serde_json::json!({ "files": matched }));
            }
        }

        // revisions / file metadata (/drive/v3/files/{id}...)
        if let Some(after) = req.path.strip_prefix("/drive/v3/files/") {
            if let Some((id, rev_id)) = after.split_once("/revisions/") {
                let Some(f) = s.files.get(id) else {
                    return HttpResponse::json(404, serde_json::json!({}));
                };
                let Some((rid, body)) = f.revs.iter().find(|(r, _)| r == rev_id) else {
                    return HttpResponse::json(404, serde_json::json!({}));
                };
                if req.query.get("alt").map(String::as_str) == Some("media") {
                    return HttpResponse::bytes(200, body.to_vec());
                }
                return HttpResponse::json(
                    200,
                    serde_json::json!({ "id": rid, "size": body.len().to_string() }),
                );
            }
            if let Some(id) = after.strip_suffix("/revisions") {
                let Some(f) = s.files.get(id) else {
                    return HttpResponse::json(404, serde_json::json!({}));
                };
                let revs: Vec<_> = f
                    .revs
                    .iter()
                    .map(|(r, b)| serde_json::json!({ "id": r, "size": b.len().to_string() }))
                    .collect();
                return HttpResponse::json(200, serde_json::json!({ "revisions": revs }));
            }
            if !after.contains('/') && req.method == "GET" {
                let Some(f) = s.files.get(after) else {
                    return HttpResponse::json(404, serde_json::json!({}));
                };
                let head = f.revs.last();
                return HttpResponse::json(
                    200,
                    serde_json::json!({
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

        // v2 file metadata & trash
        if let Some(after) = req.path.strip_prefix("/drive/v2/files/") {
            if let Some(id) = after.strip_suffix("/trash")
                && req.method == "POST"
            {
                let Some(f) = s.files.get_mut(id) else {
                    return HttpResponse::json(404, serde_json::json!({}));
                };
                let expected = format!("e:{}", f.etag);
                if req.headers.get("if-match").map(String::as_str) != Some(expected.as_str()) {
                    return HttpResponse::json(412, serde_json::json!({}));
                }
                f.trashed = true;
                f.etag += 1;
                let fid = f.id.clone();
                s.changes.push(id.to_owned());
                return HttpResponse::json(200, serde_json::json!({ "id": fid }));
            }
            if !after.contains('/') && req.method == "GET" {
                let Some(f) = s.files.get(after) else {
                    return HttpResponse::json(404, serde_json::json!({}));
                };
                return HttpResponse::json(
                    200,
                    serde_json::json!({
                        "etag": format!("e:{}", f.etag),
                        "headRevisionId": f.revs.last().map(|(r, _)| r.clone()),
                        "mimeType": f.mime,
                        "labels": { "trashed": f.trashed }
                    }),
                );
            }
        }

        // v2 upload replace
        if let Some(id) = req.path.strip_prefix("/upload/drive/v2/files/")
            && req.method == "PUT"
        {
            let Some(f) = s.files.get(id) else {
                return HttpResponse::json(404, serde_json::json!({}));
            };
            let expected = format!("e:{}", f.etag);
            if req.headers.get("if-match").map(String::as_str) != Some(expected.as_str()) {
                return HttpResponse::json(412, serde_json::json!({}));
            }
            s.next_rev += 1;
            let rev_id = format!("r-{}", s.next_rev);
            let body = Bytes::from(req.body.clone());
            let f_mut = s.files.get_mut(id).unwrap();
            f_mut.revs.push((rev_id.clone(), body.clone()));
            f_mut.etag += 1;
            let etag = format!("e:{}", f_mut.etag);
            s.changes.push(id.to_owned());
            return HttpResponse::json(
                200,
                serde_json::json!({
                    "etag": etag,
                    "headRevisionId": rev_id,
                    "fileSize": body.len().to_string()
                }),
            );
        }

        // change feed
        if req.method == "GET" && req.path == "/drive/v3/changes/startPageToken" {
            return HttpResponse::json(
                200,
                serde_json::json!({ "startPageToken": s.changes.len().to_string() }),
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
                    changes.push(serde_json::json!({
                        "fileId": f.id,
                        "removed": true
                    }));
                } else {
                    let head = f.revs.last();
                    changes.push(serde_json::json!({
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
                serde_json::json!({
                    "changes": changes,
                    "newStartPageToken": s.changes.len().to_string()
                }),
            );
        }

        HttpResponse::json(404, serde_json::json!({}))
    })
    .await;

    let dir = tempfile::tempdir().unwrap();
    let token_path = dir.path().join("gd_token.json");
    let seeded = StoredToken {
        access_token: SecretString::new("gd-tok-1"),
        refresh_token: Some(SecretString::new("gd-ref-1")),
        expires_at_unix: now_unix() + 3600,
        token_type: Some("Bearer".to_owned()),
        scope: Some(GOOGLE_DRIVE_SCOPE.to_owned()),
    };
    std::fs::write(&token_path, serde_json::to_vec(&seeded).unwrap()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&token_path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }

    let oauth_cfg = DeviceOAuthConfig::new(
        format!("http://{addr}/device/code"),
        format!("http://{addr}/token"),
        "cid-gd",
        vec![GOOGLE_DRIVE_SCOPE.to_owned()],
        &token_path,
    );
    let provider = Arc::new(DeviceOAuthTokenProvider::new(oauth_cfg).unwrap());
    let mut cfg = DriveConfig::my_drive("my-kb-folder", provider, "drive");
    cfg.api_base = format!("http://{addr}");

    let store = DriveStore::open(cfg).unwrap();
    assert_eq!(store.target(), "drive:me/my-kb-folder");
    store.probe().await.unwrap();

    let token = store.change_token().await.unwrap();
    let v1 = store
        .create(&key("notes/plan.md"), Bytes::from_static(b"Plan v1"))
        .await
        .unwrap();
    assert_eq!(v1.sha256, sha256_hex(b"Plan v1"));

    let read1 = store.read(&v1.file).await.unwrap();
    assert_eq!(read1.body, Bytes::from_static(b"Plan v1"));

    let v2 = store
        .replace(&v1.file, Bytes::from_static(b"Plan v2"), &v1.version)
        .await
        .unwrap();
    assert_ne!(v2.version, v1.version);

    let stale = store
        .replace(&v1.file, Bytes::from_static(b"stale"), &v1.version)
        .await;
    assert!(matches!(stale, Err(StoreError::Changed(_))), "{stale:?}");

    let listed = store.list_folder().await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].path.as_deref(), Some("notes/plan.md"));

    let ChangesSince::Changes(changes) = store.changes(&token).await.unwrap() else {
        panic!("expected changes");
    };
    assert!(
        changes
            .entries
            .iter()
            .any(|e| e.id == v1.file.id && e.path.as_deref() == Some("notes/plan.md"))
    );

    store.delete(&v1.file, &v2.version).await.unwrap();
    assert!(store.stat(&key("notes/plan.md")).await.unwrap().is_none());

    server.abort();
}

#[tokio::test]
async fn drive_resolve_or_create_folder_path_walks_and_creates_segments_under_my_drive_root() {
    #[derive(Clone)]
    struct Item {
        id: String,
        name: String,
        parent: String,
        mime: String,
        revs: Vec<(String, Bytes)>,
    }

    struct DriveState {
        next_id: u64,
        next_rev: u64,
        folder_creates: usize,
        items: BTreeMap<String, Item>,
    }

    let mut items = BTreeMap::new();
    items.insert(
        "root".to_owned(),
        Item {
            id: "root".to_owned(),
            name: "My Drive".to_owned(),
            parent: String::new(),
            mime: "application/vnd.google-apps.folder".to_owned(),
            revs: Vec::new(),
        },
    );

    let state = Arc::new(Mutex::new(DriveState {
        next_id: 0,
        next_rev: 0,
        folder_creates: 0,
        items,
    }));

    let st = Arc::clone(&state);
    let (addr, server) = spawn_http_server(move |req| {
        for forbidden_param in [
            "supportsAllDrives",
            "includeItemsFromAllDrives",
            "driveId",
            "corpora",
        ] {
            assert!(
                !req.query.contains_key(forbidden_param),
                "My Drive must omit {forbidden_param}"
            );
        }
        let mut s = st.lock().unwrap();
        if req.method == "GET" && req.path == "/drive/v3/files/generateIds" {
            s.next_id += 1;
            return HttpResponse::json(
                200,
                serde_json::json!({ "ids": [format!("gd-file-{}", s.next_id)] }),
            );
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
            let meta: serde_json::Value = serde_json::from_str(json_str).unwrap();
            let rest = &raw[first + second_rel + marker.len()..];
            let body_start = rest.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
            let end_marker = format!("\r\n--{boundary}--").into_bytes();
            let body_end = rest[body_start..]
                .windows(end_marker.len())
                .position(|w| w == end_marker.as_slice())
                .unwrap();
            let file_bytes = Bytes::copy_from_slice(&rest[body_start..body_start + body_end]);

            let id = meta["id"].as_str().unwrap().to_owned();
            s.next_rev += 1;
            let rev_id = format!("r-{}", s.next_rev);
            let item = Item {
                id: id.clone(),
                name: meta["name"].as_str().unwrap().to_owned(),
                parent: meta["parents"][0].as_str().unwrap().to_owned(),
                mime: meta["mimeType"].as_str().unwrap().to_owned(),
                revs: vec![(rev_id.clone(), file_bytes.clone())],
            };
            s.items.insert(id.clone(), item.clone());
            return HttpResponse::json(
                200,
                serde_json::json!({
                    "id": item.id,
                    "name": item.name,
                    "mimeType": item.mime,
                    "parents": [item.parent],
                    "trashed": false,
                    "headRevisionId": rev_id,
                    "sha256Checksum": sha256_hex(&file_bytes),
                    "size": file_bytes.len().to_string(),
                    "createdTime": "2026-12-19T00:00:00Z"
                }),
            );
        }
        if req.path == "/drive/v3/files" {
            if req.method == "POST" {
                let meta: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
                s.next_id += 1;
                s.folder_creates += 1;
                let id = format!("gd-folder-{}", s.next_id);
                let item = Item {
                    id: id.clone(),
                    name: meta["name"].as_str().unwrap().to_owned(),
                    parent: meta["parents"][0].as_str().unwrap().to_owned(),
                    mime: meta["mimeType"].as_str().unwrap().to_owned(),
                    revs: Vec::new(),
                };
                s.items.insert(id.clone(), item);
                return HttpResponse::json(200, serde_json::json!({ "id": id }));
            }
            if req.method == "GET" {
                let q = req.query.get("q").cloned().unwrap_or_default();
                let mut matched = Vec::new();
                for it in s.items.values() {
                    if !q.contains(&format!("'{}' in parents", it.parent)) {
                        continue;
                    }
                    if q.contains("mimeType = 'application/vnd.google-apps.folder'")
                        && it.mime != "application/vnd.google-apps.folder"
                    {
                        continue;
                    }
                    if let Some((_, rest)) = q.split_once("name = '")
                        && let Some((wanted, _)) = rest.split_once('\'')
                        && it.name != wanted
                    {
                        continue;
                    }
                    let head = it.revs.last();
                    matched.push(serde_json::json!({
                        "id": it.id,
                        "name": it.name,
                        "mimeType": it.mime,
                        "parents": [it.parent],
                        "trashed": false,
                        "headRevisionId": head.map(|(r, _)| r.clone()),
                        "sha256Checksum": head.map(|(_, b)| sha256_hex(b)),
                        "size": head.map(|(_, b)| b.len().to_string()),
                        "createdTime": "2026-12-19T00:00:00Z"
                    }));
                }
                return HttpResponse::json(200, serde_json::json!({ "files": matched }));
            }
        }
        if let Some(id) = req.path.strip_prefix("/drive/v3/files/")
            && !id.contains('/')
            && req.method == "GET"
            && let Some(it) = s.items.get(id)
        {
            let head = it.revs.last();
            return HttpResponse::json(
                200,
                serde_json::json!({
                    "id": it.id,
                    "name": it.name,
                    "mimeType": it.mime,
                    "parents": [it.parent],
                    "trashed": false,
                    "headRevisionId": head.map(|(r, _)| r.clone()),
                    "sha256Checksum": head.map(|(_, b)| sha256_hex(b)),
                    "size": head.map(|(_, b)| b.len().to_string()),
                    "createdTime": "2026-12-19T00:00:00Z"
                }),
            );
        }
        HttpResponse::json(404, serde_json::json!({}))
    })
    .await;

    let dir = tempfile::tempdir().unwrap();
    let token_path = dir.path().join("gd_token.json");
    let seeded = StoredToken {
        access_token: SecretString::new("gd-tok-1"),
        refresh_token: Some(SecretString::new("gd-ref-1")),
        expires_at_unix: now_unix() + 3600,
        token_type: Some("Bearer".to_owned()),
        scope: Some(GOOGLE_DRIVE_SCOPE.to_owned()),
    };
    std::fs::write(&token_path, serde_json::to_vec(&seeded).unwrap()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&token_path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }

    let oauth_cfg = DeviceOAuthConfig::new(
        format!("http://{addr}/device/code"),
        format!("http://{addr}/token"),
        "cid-gd",
        vec![GOOGLE_DRIVE_SCOPE.to_owned()],
        &token_path,
    );
    let provider = Arc::new(DeviceOAuthTokenProvider::new(oauth_cfg).unwrap());

    let mut root_cfg = DriveConfig::my_drive("root", Arc::clone(&provider), "drive");
    root_cfg.api_base = format!("http://{addr}");
    let root_store = DriveStore::open(root_cfg.clone()).unwrap();

    // Traversal segment must be refused.
    let bad = root_store
        .resolve_or_create_folder_path("Escurel/../evil")
        .await;
    assert!(bad.is_err(), "expected traversal path to be rejected");

    // First call creates Escurel -> personal under root.
    let folder_id = root_store
        .resolve_or_create_folder_path("/Escurel/personal/")
        .await
        .unwrap();
    assert_eq!(state.lock().unwrap().folder_creates, 2);

    // Second call on a fresh DriveStore (empty cache) reuses existing folders.
    let fresh_store = DriveStore::open(root_cfg).unwrap();
    let resolved_again = fresh_store
        .resolve_or_create_folder_path("Escurel/personal")
        .await
        .unwrap();
    assert_eq!(resolved_again, folder_id);
    assert_eq!(state.lock().unwrap().folder_creates, 2);

    // Store opened directly against the resolved folder_id probes & writes inside it.
    let mut target_cfg = DriveConfig::my_drive(&folder_id, provider, "drive");
    target_cfg.api_base = format!("http://{addr}");
    let target_store = DriveStore::open(target_cfg).unwrap();
    target_store.probe().await.unwrap();
    target_store
        .create(&key("notes/welcome.md"), Bytes::from_static(b"# Welcome"))
        .await
        .unwrap();
    let listed = target_store.list_folder().await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].path.as_deref(), Some("notes/welcome.md"));

    server.abort();
}

#[tokio::test]
async fn oauth_persist_creates_0700_dirs_and_preserves_error_description() {
    let (addr, server) =
        spawn_http_server(move |req| match (req.method.as_str(), req.path.as_str()) {
            ("POST", "/device/ok") => HttpResponse::json(
                200,
                serde_json::json!({
                    "device_code": "dc-1",
                    "user_code": "UC-1",
                    "verification_uri": "https://example.com/device",
                    "expires_in": 60,
                    "interval": 0
                }),
            ),
            ("POST", "/device/fail") => HttpResponse::json(
                400,
                serde_json::json!({
                    "error": "invalid_client",
                    "error_description": "Client registration could not be verified"
                }),
            ),
            ("POST", "/token/ok") => HttpResponse::json(
                200,
                serde_json::json!({
                    "access_token": "tok-ok",
                    "refresh_token": "ref-ok",
                    "expires_in": 3600
                }),
            ),
            ("POST", "/token/fail") => HttpResponse::json(
                400,
                serde_json::json!({
                    "error": "invalid_grant",
                    "error_description": "The refresh token was revoked by user"
                }),
            ),
            _ => HttpResponse::json(404, serde_json::json!({})),
        })
        .await;

    // 1. start_device_flow preserves error_description.
    let dir = tempfile::tempdir().unwrap();
    let fail_cfg = DeviceOAuthConfig::new(
        format!("http://{addr}/device/fail"),
        format!("http://{addr}/token/ok"),
        "cid",
        vec![],
        dir.path().join("unused.json"),
    );
    let fail_provider = DeviceOAuthTokenProvider::new(fail_cfg).unwrap();
    let err = fail_provider
        .start_device_flow()
        .await
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("invalid_client") && err.contains("Client registration could not be verified"),
        "missing error_description in start_device_flow error: {err}"
    );

    // 2. poll_for_token creates nested parent directories with 0700 on Unix.
    let nested_token_path = dir.path().join("deep/secret-dir/token.json");
    let ok_cfg = DeviceOAuthConfig::new(
        format!("http://{addr}/device/ok"),
        format!("http://{addr}/token/ok"),
        "cid",
        vec![],
        &nested_token_path,
    );
    let ok_provider = DeviceOAuthTokenProvider::new(ok_cfg).unwrap();
    let flow = ok_provider.start_device_flow().await.unwrap();
    ok_provider.poll_for_token(&flow).await.unwrap();

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let deep_mode = std::fs::metadata(dir.path().join("deep"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        let parent_mode = std::fs::metadata(nested_token_path.parent().unwrap())
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(
            deep_mode, 0o700,
            "parent dir must be 0700, got {deep_mode:o}"
        );
        assert_eq!(
            parent_mode, 0o700,
            "leaf dir must be 0700, got {parent_mode:o}"
        );
    }

    // 3. Refresh failure preserves error_description.
    let refresh_token_path = dir.path().join("refresh.json");
    let expired = StoredToken {
        access_token: SecretString::new("old-tok"),
        refresh_token: Some(SecretString::new("revoked-ref")),
        expires_at_unix: 1,
        token_type: None,
        scope: None,
    };
    std::fs::write(&refresh_token_path, serde_json::to_vec(&expired).unwrap()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&refresh_token_path, std::fs::Permissions::from_mode(0o600))
            .unwrap();
    }
    let refresh_cfg = DeviceOAuthConfig::new(
        format!("http://{addr}/device/ok"),
        format!("http://{addr}/token/fail"),
        "cid",
        vec![],
        &refresh_token_path,
    );
    let refresh_provider = DeviceOAuthTokenProvider::new(refresh_cfg).unwrap();
    let refresh_err = refresh_provider
        .access_token()
        .await
        .unwrap_err()
        .to_string();
    assert!(
        refresh_err.contains("invalid_grant")
            && refresh_err.contains("The refresh token was revoked by user"),
        "missing error_description in refresh error: {refresh_err}"
    );
    assert!(!refresh_err.contains("revoked-ref"), "{refresh_err}");

    // 4. Non-regular file (directory) at token_path is refused cleanly on open-once check.
    let dir_as_token = dir.path().join("dir-as-token.json");
    std::fs::create_dir_all(&dir_as_token).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&dir_as_token, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let bad_cfg = DeviceOAuthConfig::new(
        format!("http://{addr}/device/ok"),
        format!("http://{addr}/token/ok"),
        "cid",
        vec![],
        &dir_as_token,
    );
    let bad_provider = DeviceOAuthTokenProvider::new(bad_cfg).unwrap();
    assert!(bad_provider.access_token().await.is_err());

    server.abort();
}
