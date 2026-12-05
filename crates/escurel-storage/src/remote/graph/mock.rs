//! An in-process mock of the Graph endpoints [`super::GraphStore`] uses
//! (feature `graph-store-mock`), modelled on what a real document library
//! did in the spike:
//!
//! * sign-in: the token endpoint checks the client assertion (signature,
//!   audience, issuer, `x5t` thumbprint) and issues bearer tokens, which
//!   [`MockGraph::revoke_tokens`] invalidates (the API then answers 401);
//! * items by path and by id with a cTag (moves on content changes) and an
//!   eTag (moves on every change);
//! * versions `"1.0"`, `"2.0"`, …, listed newest first in pages of two with
//!   `@odata.nextLink`; a metadata edit ([`MockGraph::touch_metadata`]) adds
//!   a version with the same bytes and keeps the cTag;
//! * the current version's content is served only through the item, not
//!   through `/versions/{id}/content` (unless
//!   [`MockGraph::serve_current_version`]);
//! * upload sessions: by path with conflict behaviour `fail` (409 when a
//!   file is there, compared without case); by item with `If-Match` (412 when
//!   stale); a commit after the file changed since the session was opened
//!   answers `404 itemNotFound`, as measured; an `Authorization` header on
//!   the upload URL answers 401;
//! * app-only writes carry no user id; a listed version's application is
//!   the newest version's (the measured quirk);
//! * faults ([`MockFault`]): throttling with `Retry-After`, a commit whose
//!   reply is lost (applied, then no answer), a commit that fails without
//!   applying, an edit between opening a session and committing it; reads
//!   that hang ([`MockGraph::hang_reads`]); sizes left out
//!   ([`MockGraph::omit_sizes`]); uploads the store rewrites
//!   ([`MockGraph::rewrite_uploads`]).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::net::SocketAddr;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use axum::body::Body;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{HeaderMap, Method, Uri};
use axum::response::Response;
use base64::Engine;
use bytes::Bytes;
use serde_json::{Value, json};

use super::{GraphCredentials, GraphStoreConfig, quick_xor_hash};

/// The tenant id the mock signs in.
pub const TENANT_ID: &str = "0A1B2C3D-0000-4000-8000-00000000000A";
/// The app the mock knows.
pub const CLIENT_ID: &str = "11111111-2222-4333-8444-555555555555";
/// The drive the mock serves.
pub const DRIVE_ID: &str = "b!mockdrive";
/// The folder [`MockGraph::config`] points the client at.
pub const FOLDER: &str = "mirror/pages";
/// The identity namespace [`MockGraph::config`] sets.
pub const NAMESPACE: &str = "store";
/// Another app that writes to the library (its writes have no user id).
pub const OTHER_APP: &str = "99999999-0000-4000-8000-000000000099";
/// The client secret the mock's sign-in accepts ([`MockGraph::secret_config`]).
pub const CLIENT_SECRET: &str = "mock-client-secret-value";

/// What the next requests answer instead of the normal behaviour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MockFault {
    /// The next `times` API requests (not sign-in, not uploads) answer
    /// `status` (429 or 503) with `Retry-After: retry_after` seconds.
    Throttle {
        status: u16,
        retry_after: Option<u64>,
        times: usize,
    },
    /// The next upload chunk answers 429 with `Retry-After` (not applied).
    ThrottleUpload { retry_after: u64 },
    /// The next commit (last chunk, simple create, delete) is applied, and
    /// its reply never arrives.
    LoseCommitReply,
    /// As [`Self::LoseCommitReply`], and from then on every read hangs
    /// (until [`MockGraph::hang_reads`] clears it): nobody can tell whether
    /// the write landed.
    LoseCommitReplyAndHangReads,
    /// The next commit answers `status` and applies nothing.
    FailCommit(u16),
    /// Before the next commit, the person `user` saves `body` to the file.
    EditBeforeCommit { user: String, body: Bytes },
}

#[derive(Debug, Clone)]
struct MVersion {
    id: String,
    body: Bytes,
    user: Option<String>,
    app: Option<String>,
}

#[derive(Debug, Clone)]
struct MItem {
    path: String,
    versions: Vec<MVersion>,
    next_version: u64,
    ctag: u64,
    etag: u64,
    deleted: bool,
}

#[derive(Debug, Clone)]
enum Target {
    Existing { id: String, ctag: u64 },
    New { path: String },
}

#[derive(Debug, Clone)]
struct Session {
    target: Target,
    data: Vec<u8>,
}

#[derive(Default)]
struct Inner {
    next_item: u64,
    items: BTreeMap<String, MItem>,
    folders: BTreeSet<String>,
    sessions: HashMap<String, Session>,
    next_session: u64,
    tokens: HashSet<String>,
    next_token: u64,
    faults: VecDeque<MockFault>,
    /// The change feed: item ids with the path they had before the change,
    /// in the order they changed.
    changes: Vec<(String, String)>,
    /// Delta tokens below this have expired.
    changes_floor: usize,
}

struct Shared {
    origin: String,
    inner: Mutex<Inner>,
    public_pem: String,
    cert_der: Vec<u8>,
    hang_reads: AtomicBool,
    serve_current: AtomicBool,
    omit_sizes: AtomicBool,
    rewrite_uploads: AtomicBool,
    strict_folders: AtomicBool,
    commits: AtomicUsize,
    token_requests: AtomicUsize,
    api_requests: AtomicUsize,
}

/// A running mock. Stops when dropped.
pub struct MockGraph {
    shared: Arc<Shared>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for MockGraph {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// One RSA key per test process: generating it is the slow part.
fn keypair() -> &'static (String, String) {
    static KEY: OnceLock<(String, String)> = OnceLock::new();
    KEY.get_or_init(|| {
        use rsa::pkcs8::{EncodePrivateKey, EncodePublicKey, LineEnding};
        let private = rsa::RsaPrivateKey::new(&mut rand::thread_rng(), 2048).expect("rsa keygen");
        let public = rsa::RsaPublicKey::from(&private);
        (
            private
                .to_pkcs8_pem(LineEnding::LF)
                .expect("pkcs8")
                .to_string(),
            public.to_public_key_pem(LineEnding::LF).expect("spki"),
        )
    })
}

impl MockGraph {
    /// Start a mock on a free local port.
    ///
    /// # Panics
    ///
    /// When no port can be bound.
    pub async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0)))
            .await
            .expect("bind the mock");
        let addr = listener.local_addr().expect("local addr");
        let (_, public_pem) = keypair();
        let shared = Arc::new(Shared {
            origin: format!("http://{addr}"),
            inner: Mutex::new(Inner::default()),
            public_pem: public_pem.clone(),
            cert_der: b"mock certificate: only its thumbprint matters".to_vec(),
            hang_reads: AtomicBool::new(false),
            serve_current: AtomicBool::new(false),
            omit_sizes: AtomicBool::new(false),
            rewrite_uploads: AtomicBool::new(false),
            strict_folders: AtomicBool::new(false),
            commits: AtomicUsize::new(0),
            token_requests: AtomicUsize::new(0),
            api_requests: AtomicUsize::new(0),
        });
        let app = axum::Router::new()
            .fallback(handle)
            .layer(DefaultBodyLimit::disable())
            .with_state(shared.clone());
        let task = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        Self { shared, task }
    }

    /// `http://127.0.0.1:<port>`.
    #[must_use]
    pub fn origin(&self) -> &str {
        &self.shared.origin
    }

    /// Write the app's certificate and key into `dir` (mode 600) and return
    /// a client configuration for this mock: [`FOLDER`], [`NAMESPACE`],
    /// short timeouts and retries.
    ///
    /// # Panics
    ///
    /// When the files cannot be written.
    #[must_use]
    pub fn config(&self, dir: &Path) -> GraphStoreConfig {
        let cert = dir.join("graph-cert.pem");
        let key = dir.join("graph-key.pem");
        let cert_pem = pem::encode(&pem::Pem::new("CERTIFICATE", self.shared.cert_der.clone()));
        std::fs::write(&cert, cert_pem).expect("write cert");
        std::fs::write(&key, &keypair().0).expect("write key");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600))
                .expect("key mode");
            std::fs::set_permissions(&cert, std::fs::Permissions::from_mode(0o600))
                .expect("cert mode");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600));
        }
        let mut cfg = GraphStoreConfig::new(
            GraphCredentials {
                tenant_id: TENANT_ID.to_owned(),
                client_id: CLIENT_ID.to_owned(),
                certificate_file: cert,
                private_key_file: key,
                client_secret_file: None,
            },
            DRIVE_ID.to_owned(),
            FOLDER.to_owned(),
        );
        cfg.graph_url = format!("{}/v1.0", self.shared.origin);
        cfg.login_url = self.shared.origin.clone();
        cfg.identity_namespace = Some(NAMESPACE.to_owned());
        cfg.retry = crate::RetryPolicy {
            attempts: 3,
            initial_backoff: Duration::from_millis(10),
            max_backoff: Duration::from_secs(2),
            total: Duration::from_secs(4),
        };
        cfg.request_timeout = Duration::from_millis(1500);
        cfg.connect_timeout = Duration::from_millis(500);
        cfg
    }

    /// [`Self::config`] signing in with the client secret
    /// ([`CLIENT_SECRET`], in a mode-600 file in `dir`) instead of the
    /// certificate.
    ///
    /// # Panics
    ///
    /// When the secret file cannot be written.
    #[must_use]
    pub fn secret_config(&self, dir: &Path) -> GraphStoreConfig {
        let mut cfg = self.config(dir);
        let secret = dir.join("graph-secret");
        std::fs::write(&secret, format!("{CLIENT_SECRET}\n")).expect("write secret");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o600))
                .expect("secret mode");
        }
        cfg.credentials.certificate_file = std::path::PathBuf::new();
        cfg.credentials.private_key_file = std::path::PathBuf::new();
        cfg.credentials.client_secret_file = Some(secret);
        cfg
    }

    /// The canonical editor identity of a person with object id `oid`.
    #[must_use]
    pub fn identity(oid: &str) -> String {
        format!("{NAMESPACE}:{TENANT_ID}:{oid}").to_lowercase()
    }

    /// The drive path of `path` in [`FOLDER`].
    #[must_use]
    pub fn in_folder(path: &str) -> String {
        format!("{FOLDER}/{path}")
    }

    /// Queue a fault.
    pub fn push_fault(&self, fault: MockFault) {
        self.shared.inner.lock().unwrap().faults.push_back(fault);
    }

    /// While `true`, every GET waits.
    pub fn hang_reads(&self, hang: bool) {
        self.shared.hang_reads.store(hang, Ordering::SeqCst);
    }

    /// Serve the current version through `/versions/{id}/content` too.
    pub fn serve_current_version(&self, serve: bool) {
        self.shared.serve_current.store(serve, Ordering::SeqCst);
    }

    /// Leave `size` out of items and versions.
    pub fn omit_sizes(&self, omit: bool) {
        self.shared.omit_sizes.store(omit, Ordering::SeqCst);
    }

    /// Keep a changed copy of every uploaded body (as the store does with
    /// some file types).
    pub fn rewrite_uploads(&self, rewrite: bool) {
        self.shared.rewrite_uploads.store(rewrite, Ordering::SeqCst);
    }

    /// Refuse an upload by path whose parent folder does not exist (404).
    pub fn strict_folders(&self, strict: bool) {
        self.shared.strict_folders.store(strict, Ordering::SeqCst);
    }

    /// Every issued token stops working (the API answers 401).
    pub fn revoke_tokens(&self) {
        self.shared.inner.lock().unwrap().tokens.clear();
    }

    /// Commits that reached the store (applied or not).
    #[must_use]
    pub fn commits(&self) -> usize {
        self.shared.commits.load(Ordering::SeqCst)
    }

    /// Token requests answered.
    #[must_use]
    pub fn token_requests(&self) -> usize {
        self.shared.token_requests.load(Ordering::SeqCst)
    }

    /// API requests received (not sign-in, not uploads).
    #[must_use]
    pub fn api_requests(&self) -> usize {
        self.shared.api_requests.load(Ordering::SeqCst)
    }

    /// A direct edit: the person `user` (or an app-only client when `None`)
    /// saves `body` at the drive path `path`, creating the file if needed.
    /// Returns the new version id.
    pub fn edit(&self, path: &str, body: impl Into<Bytes>, user: Option<&str>) -> String {
        let mut inner = self.shared.inner.lock().unwrap();
        let app = if user.is_some() {
            None
        } else {
            Some(OTHER_APP)
        };
        let id = match find(&inner, path) {
            Some(id) => id,
            None => new_item(&mut inner, path),
        };
        push_version(&mut inner, &id, body.into(), user, app, true)
    }

    /// A metadata edit by `user`: a new version with the same bytes; the
    /// eTag moves, the cTag does not.
    pub fn touch_metadata(&self, path: &str, user: &str) -> String {
        let mut inner = self.shared.inner.lock().unwrap();
        let id = find(&inner, path).expect("file exists");
        let body = inner.items[&id].versions.last().unwrap().body.clone();
        push_version(&mut inner, &id, body, Some(user), None, false)
    }

    /// Someone deletes the file at `path`.
    pub fn delete(&self, path: &str) {
        let mut inner = self.shared.inner.lock().unwrap();
        if let Some(id) = find(&inner, path) {
            inner.items.get_mut(&id).unwrap().deleted = true;
            inner.changes.push((id, path.to_owned()));
        }
    }

    /// Someone moves or renames the file at the drive path `path` to `to`
    /// (anywhere in the drive). Adds no version.
    pub fn move_item(&self, path: &str, to: &str) {
        let mut inner = self.shared.inner.lock().unwrap();
        if let Some(id) = find(&inner, path) {
            let item = inner.items.get_mut(&id).unwrap();
            to.clone_into(&mut item.path);
            item.etag += 1;
            inner.changes.push((id, path.to_owned()));
        }
    }

    /// Every delta token handed out so far has expired (`410`).
    pub fn expire_delta(&self) {
        let mut inner = self.shared.inner.lock().unwrap();
        inner.changes_floor = inner.changes.len();
    }

    /// The newest bytes at the drive path `path`.
    #[must_use]
    pub fn head_body(&self, path: &str) -> Option<Bytes> {
        let inner = self.shared.inner.lock().unwrap();
        let id = find(&inner, path)?;
        inner.items[&id].versions.last().map(|v| v.body.clone())
    }

    /// How many versions the file at `path` has.
    #[must_use]
    pub fn version_count(&self, path: &str) -> usize {
        let inner = self.shared.inner.lock().unwrap();
        find(&inner, path).map_or(0, |id| inner.items[&id].versions.len())
    }

    /// The live file paths, sorted.
    #[must_use]
    pub fn paths(&self) -> Vec<String> {
        let inner = self.shared.inner.lock().unwrap();
        inner
            .items
            .values()
            .filter(|i| !i.deleted)
            .map(|i| i.path.clone())
            .collect()
    }

    /// The folders created through the API, sorted.
    #[must_use]
    pub fn folders(&self) -> Vec<String> {
        let inner = self.shared.inner.lock().unwrap();
        inner.folders.iter().cloned().collect()
    }
}

fn find(inner: &Inner, path: &str) -> Option<String> {
    let lower = path.to_lowercase();
    inner
        .items
        .iter()
        .find(|(_, i)| !i.deleted && i.path.to_lowercase() == lower)
        .map(|(id, _)| id.clone())
}

fn new_item(inner: &mut Inner, path: &str) -> String {
    inner.next_item += 1;
    let id = format!("01MOCK{:06}", inner.next_item);
    inner.items.insert(
        id.clone(),
        MItem {
            path: path.to_owned(),
            versions: Vec::new(),
            next_version: 1,
            ctag: 0,
            etag: 0,
            deleted: false,
        },
    );
    id
}

fn push_version(
    inner: &mut Inner,
    id: &str,
    body: Bytes,
    user: Option<&str>,
    app: Option<&str>,
    content: bool,
) -> String {
    let before = inner.items[id].path.clone();
    inner.changes.push((id.to_owned(), before));
    let item = inner.items.get_mut(id).expect("item");
    let vid = format!("{}.0", item.next_version);
    item.next_version += 1;
    if content {
        item.ctag += 1;
    }
    item.etag += 1;
    item.versions.push(MVersion {
        id: vid.clone(),
        body,
        user: user.map(str::to_owned),
        app: app.map(str::to_owned),
    });
    vid
}

fn reply(status: u16, body: Value) -> Response {
    Response::builder()
        .status(status)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn error(status: u16, code: &str) -> Response {
    reply(
        status,
        json!({ "error": { "code": code, "message": "mock" } }),
    )
}

fn bytes_reply(body: Bytes) -> Response {
    Response::builder()
        .status(200)
        .header("content-type", "application/octet-stream")
        .body(Body::from(body))
        .unwrap()
}

fn decode(segment: &str) -> String {
    let mut out = Vec::new();
    let b = segment.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(v) = u8::from_str_radix(&segment[i + 1..i + 3], 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl Shared {
    /// Whether `fault` loses the commit's reply; starts hanging reads when
    /// it says so.
    fn loses(&self, fault: Option<&MockFault>) -> bool {
        match fault {
            Some(MockFault::LoseCommitReply) => true,
            Some(MockFault::LoseCommitReplyAndHangReads) => {
                self.hang_reads.store(true, Ordering::SeqCst);
                true
            }
            _ => false,
        }
    }

    fn identity_set(&self, v: &MVersion, app_shown: Option<&str>) -> Value {
        let application = json!({
            "id": app_shown.unwrap_or(CLIENT_ID),
            "displayName": "app",
        });
        match &v.user {
            Some(oid) => json!({
                "user": { "id": oid, "email": format!("{oid}@example.test"), "displayName": "Person" },
                "application": application,
            }),
            None => json!({
                "user": { "displayName": "an app" },
                "application": application,
            }),
        }
    }

    fn item_json(&self, id: &str, item: &MItem) -> Value {
        let head = item.versions.last().expect("a live item has a version");
        let name = item.path.rsplit('/').next().unwrap_or_default();
        let mut v = json!({
            "id": id,
            "name": name,
            "cTag": format!("\"c:{{{id}}},{}\"", item.ctag),
            "eTag": format!("\"{{{id}}},{}\"", item.etag),
            "file": { "mimeType": "text/markdown", "hashes": { "quickXorHash": quick_xor_hash(&head.body) } },
            "lastModifiedBy": self.identity_set(head, head.app.as_deref()),
            "parentReference": {
                "driveId": DRIVE_ID,
                "path": format!("/drives/{DRIVE_ID}/root:/{}", item.path.rsplit_once('/').map_or("", |(p, _)| p)),
            },
        });
        if !self.omit_sizes.load(Ordering::SeqCst) {
            v["size"] = json!(head.body.len());
        }
        v
    }

    fn version_json(&self, item: &MItem, v: &MVersion) -> Value {
        // The measured quirk: every listed version shows the newest
        // version's application.
        let newest_app = item.versions.last().and_then(|h| h.app.clone());
        let mut out = json!({
            "id": v.id,
            "lastModifiedDateTime": "2026-12-04T00:00:00Z",
            "lastModifiedBy": self.identity_set(v, newest_app.as_deref()),
        });
        if !self.omit_sizes.load(Ordering::SeqCst) {
            out["size"] = json!(v.body.len());
        }
        out
    }

    fn token_ok(&self, headers: &HeaderMap) -> bool {
        let Some(token) = headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
        else {
            return false;
        };
        self.inner.lock().unwrap().tokens.contains(token)
    }

    fn take_fault(&self, pred: impl Fn(&MockFault) -> bool) -> Option<MockFault> {
        let mut inner = self.inner.lock().unwrap();
        let at = inner.faults.iter().position(pred)?;
        let f = inner.faults.remove(at)?;
        if let MockFault::Throttle {
            status,
            retry_after,
            times,
        } = &f
            && *times > 1
        {
            inner.faults.insert(
                at,
                MockFault::Throttle {
                    status: *status,
                    retry_after: *retry_after,
                    times: times - 1,
                },
            );
        }
        Some(f)
    }

    fn stored(&self, body: Vec<u8>) -> Bytes {
        if self.rewrite_uploads.load(Ordering::SeqCst) {
            let mut b = body;
            b.extend_from_slice(b"\n<!-- rewritten by the store -->\n");
            Bytes::from(b)
        } else {
            Bytes::from(body)
        }
    }

    fn sign_in(&self, body: &Bytes) -> Response {
        self.token_requests.fetch_add(1, Ordering::SeqCst);
        let form: HashMap<String, String> =
            url::form_urlencoded::parse(body).into_owned().collect();
        let expect = |k: &str, v: &str| form.get(k).map(String::as_str) == Some(v);
        // Sign-in with the client secret.
        if form.contains_key("client_secret") {
            if !expect("grant_type", "client_credentials")
                || !expect("client_id", CLIENT_ID)
                || form.contains_key("client_assertion")
            {
                return reply(400, json!({ "error": "invalid_request" }));
            }
            if !expect("client_secret", CLIENT_SECRET) {
                return reply(401, json!({ "error": "invalid_client" }));
            }
            return self.issue_token();
        }
        if !expect("grant_type", "client_credentials")
            || !expect("client_id", CLIENT_ID)
            || !expect(
                "client_assertion_type",
                "urn:ietf:params:oauth:client-assertion-type:jwt-bearer",
            )
            || !form.get("scope").is_some_and(|s| s.ends_with("/.default"))
        {
            return reply(400, json!({ "error": "invalid_request" }));
        }
        let Some(assertion) = form.get("client_assertion") else {
            return reply(400, json!({ "error": "invalid_request" }));
        };
        let aud = format!("{}/{TENANT_ID}/oauth2/v2.0/token", self.origin);
        let Ok(header) = jsonwebtoken::decode_header(assertion) else {
            return reply(401, json!({ "error": "invalid_client" }));
        };
        let thumb = {
            use sha1::Digest;
            base64::engine::general_purpose::URL_SAFE_NO_PAD
                .encode(sha1::Sha1::digest(&self.cert_der))
        };
        if header.x5t.as_deref() != Some(thumb.as_str()) {
            return reply(401, json!({ "error": "invalid_client" }));
        }
        let mut validation = jsonwebtoken::Validation::new(jsonwebtoken::Algorithm::RS256);
        validation.set_audience(&[aud]);
        validation.set_issuer(&[CLIENT_ID]);
        validation.sub = Some(CLIENT_ID.to_owned());
        let key = jsonwebtoken::DecodingKey::from_rsa_pem(self.public_pem.as_bytes()).unwrap();
        if jsonwebtoken::decode::<Value>(assertion, &key, &validation).is_err() {
            return reply(401, json!({ "error": "invalid_client" }));
        }
        self.issue_token()
    }

    fn issue_token(&self) -> Response {
        let mut inner = self.inner.lock().unwrap();
        inner.next_token += 1;
        let token = format!("mock-token-{}", inner.next_token);
        inner.tokens.insert(token.clone());
        reply(
            200,
            json!({ "token_type": "Bearer", "expires_in": 3600, "access_token": token }),
        )
    }
}

async fn handle(
    State(s): State<Arc<Shared>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let path = uri.path().to_owned();
    if method == Method::POST && path == format!("/{TENANT_ID}/oauth2/v2.0/token") {
        return s.sign_in(&body);
    }
    if let Some(sid) = path.strip_prefix("/upload/") {
        return upload(&s, &method, sid, &headers, body).await;
    }
    let prefix = format!("/v1.0/drives/{}", DRIVE_ID.replace('!', "%21"));
    let Some(rest) = path.strip_prefix(&prefix) else {
        return error(404, "invalidRequest");
    };
    s.api_requests.fetch_add(1, Ordering::SeqCst);
    if !s.token_ok(&headers) {
        return error(401, "InvalidAuthenticationToken");
    }
    if let Some(MockFault::Throttle {
        status,
        retry_after,
        ..
    }) = s.take_fault(|f| matches!(f, MockFault::Throttle { .. }))
    {
        let mut r = error(
            status,
            if status == 429 {
                "activityLimitReached"
            } else {
                "serviceNotAvailable"
            },
        );
        if let Some(secs) = retry_after {
            r.headers_mut()
                .insert("retry-after", secs.to_string().parse().unwrap());
        }
        return r;
    }
    if method == Method::GET {
        while s.hang_reads.load(Ordering::SeqCst) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
    let query = uri.query().unwrap_or_default().to_owned();
    if let Some(p) = rest.strip_prefix("/root:/") {
        let (raw, suffix) = p.split_once(':').unwrap_or((p, ""));
        let full = raw.split('/').map(decode).collect::<Vec<_>>().join("/");
        return by_path(&s, &method, &full, suffix, &query, &headers, body).await;
    }
    if rest == "/root/children" && method == Method::POST {
        return children(&s, "", &body);
    }
    if let Some(p) = rest.strip_prefix("/items/") {
        let mut parts = p.splitn(2, '/');
        let id = decode(parts.next().unwrap_or_default());
        let tail = parts.next().unwrap_or_default().to_owned();
        return by_id(&s, &method, &id, &tail, &query, &headers, &body).await;
    }
    error(404, "invalidRequest")
}

fn children(s: &Shared, parent: &str, body: &Bytes) -> Response {
    let Ok(v) = serde_json::from_slice::<Value>(body) else {
        return error(400, "invalidRequest");
    };
    let Some(name) = v.get("name").and_then(Value::as_str) else {
        return error(400, "invalidRequest");
    };
    let full = if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}/{name}")
    };
    let mut inner = s.inner.lock().unwrap();
    if !inner.folders.insert(full.clone()) {
        return error(409, "nameAlreadyExists");
    }
    reply(
        201,
        json!({ "id": format!("folder:{full}"), "name": name, "folder": {} }),
    )
}

fn parent_ok(s: &Shared, inner: &Inner, path: &str) -> bool {
    if !s.strict_folders.load(Ordering::SeqCst) {
        return true;
    }
    match path.rsplit_once('/') {
        None => true,
        Some((parent, _)) => inner.folders.contains(parent),
    }
}

async fn by_path(
    s: &Arc<Shared>,
    method: &Method,
    full: &str,
    suffix: &str,
    query: &str,
    headers: &HeaderMap,
    body: Bytes,
) -> Response {
    match (method.as_str(), suffix) {
        ("GET", "") => {
            let inner = s.inner.lock().unwrap();
            match find(&inner, full) {
                Some(id) => reply(200, s.item_json(&id, &inner.items[&id])),
                None if inner.folders.contains(full) => {
                    reply(200, json!({ "id": format!("folder:{full}"), "folder": {} }))
                }
                None => error(404, "itemNotFound"),
            }
        }
        ("POST", "/children") => children(s, full, &body),
        ("GET", "/delta") => delta(s, full, query),
        ("GET", "/children") => {
            let inner = s.inner.lock().unwrap();
            let prefix = format!("{}/", full.to_lowercase());
            let mut value: Vec<Value> = Vec::new();
            let mut sub: BTreeSet<String> = BTreeSet::new();
            for (id, item) in &inner.items {
                let lower = item.path.to_lowercase();
                if item.deleted || !lower.starts_with(&prefix) {
                    continue;
                }
                let rest = &item.path[prefix.len()..];
                match rest.split_once('/') {
                    None => value.push(s.item_json(id, item)),
                    Some((dir, _)) => {
                        sub.insert(dir.to_owned());
                    }
                }
            }
            for f in &inner.folders {
                if let Some(rest) = f.to_lowercase().strip_prefix(&prefix)
                    && !rest.is_empty()
                    && !rest.contains('/')
                {
                    sub.insert(f[prefix.len()..].to_owned());
                }
            }
            // A folder nothing was ever put in does not exist: 404, as the
            // real service answers (with strict folders).
            let exists = !value.is_empty()
                || !sub.is_empty()
                || inner.folders.iter().any(|f| f.eq_ignore_ascii_case(full));
            if !exists && s.strict_folders.load(Ordering::SeqCst) {
                return reply(404, json!({ "error": { "code": "itemNotFound" } }));
            }
            for dir in sub {
                value.push(
                    json!({ "id": format!("folder:{full}/{dir}"), "name": dir, "folder": {} }),
                );
            }
            reply(200, json!({ "value": value }))
        }
        ("POST", "/createUploadSession") => {
            let fail = serde_json::from_slice::<Value>(&body)
                .ok()
                .and_then(|v| {
                    v.pointer("/item/@microsoft.graph.conflictBehavior")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                })
                .is_some_and(|c| c == "fail");
            if headers.contains_key("if-match") {
                // By path with If-Match: not used by the client; refuse so
                // a test notices.
                return error(400, "invalidRequest");
            }
            let mut inner = s.inner.lock().unwrap();
            if find(&inner, full).is_some() && fail {
                return error(409, "nameAlreadyExists");
            }
            if !parent_ok(s, &inner, full) {
                return error(404, "itemNotFound");
            }
            if !fail {
                return error(400, "invalidRequest");
            }
            open(
                s,
                &mut inner,
                Target::New {
                    path: full.to_owned(),
                },
            )
        }
        ("PUT", "/content") => {
            s.commits.fetch_add(1, Ordering::SeqCst);
            if !query.contains("conflictBehavior=fail") {
                return error(400, "invalidRequest");
            }
            let lose = {
                let inner = s.inner.lock().unwrap();
                if find(&inner, full).is_some() {
                    return error(409, "nameAlreadyExists");
                }
                if !parent_ok(s, &inner, full) {
                    return error(404, "itemNotFound");
                }
                drop(inner);
                let fault = s.take_fault(|f| {
                    matches!(
                        f,
                        MockFault::LoseCommitReply
                            | MockFault::LoseCommitReplyAndHangReads
                            | MockFault::FailCommit(_)
                    )
                });
                if let Some(MockFault::FailCommit(st)) = fault {
                    return error(st, "generalException");
                }
                let mut inner = s.inner.lock().unwrap();
                let id = new_item(&mut inner, full);
                let stored = s.stored(body.to_vec());
                push_version(&mut inner, &id, stored, None, Some(CLIENT_ID), true);
                let r = s.item_json(&id, &inner.items[&id]);
                (s.loses(fault.as_ref()), r)
            };
            if lose.0 {
                std::future::pending::<()>().await;
            }
            reply(201, lose.1)
        }
        _ => error(400, "invalidRequest"),
    }
}

/// `delta` on the folder `folder`: without a token every live item below
/// it (and the folder), with `token=latest` nothing, with `token=<n>` the
/// items changed since position `n` (deleted, or moved out of the folder:
/// with a `deleted` facet). `410` for an expired token.
fn delta(s: &Shared, folder: &str, query: &str) -> Response {
    let inner = s.inner.lock().unwrap();
    let token = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("token="))
        .map(decode);
    let under = |p: &str| {
        p.to_lowercase()
            .starts_with(&format!("{}/", folder.to_lowercase()))
    };
    let mut value: Vec<Value> = Vec::new();
    let emit = |value: &mut Vec<Value>, id: &str, item: &MItem| {
        if !item.deleted && under(&item.path) {
            // As measured on SharePoint: delta items carry no
            // `parentReference.path`.
            let mut v = s.item_json(id, item);
            if let Some(p) = v.get_mut("parentReference").and_then(Value::as_object_mut) {
                p.remove("path");
            }
            value.push(v);
        } else {
            value.push(json!({ "id": id, "deleted": { "state": "deleted" } }));
        }
    };
    match token.as_deref() {
        None => {
            value.push(json!({ "id": format!("folder:{folder}"), "name": folder.rsplit('/').next().unwrap_or_default(), "folder": {}, "parentReference": { "path": format!("/drives/{DRIVE_ID}/root:/{}", folder.rsplit_once('/').map_or("", |(p, _)| p)) } }));
            for (id, item) in &inner.items {
                if !item.deleted && under(&item.path) {
                    emit(&mut value, id, item);
                }
            }
        }
        Some("latest") => {}
        Some(t) => {
            let Some(from) = t
                .parse::<usize>()
                .ok()
                .filter(|n| *n >= inner.changes_floor && *n <= inner.changes.len())
            else {
                return error(410, "resyncRequired");
            };
            for (id, before) in &inner.changes[from..] {
                let item = &inner.items[id];
                if under(before) || under(&item.path) {
                    emit(&mut value, id, item);
                }
            }
        }
    }
    reply(
        200,
        json!({
            "value": value,
            "@odata.deltaLink": format!(
                "{}/v1.0/drives/{}/root:/{folder}:/delta?token={}",
                s.origin,
                DRIVE_ID.replace('!', "%21"),
                inner.changes.len()
            ),
        }),
    )
}

fn open(s: &Shared, inner: &mut Inner, target: Target) -> Response {
    inner.next_session += 1;
    let sid = format!("s{}", inner.next_session);
    inner.sessions.insert(
        sid.clone(),
        Session {
            target,
            data: Vec::new(),
        },
    );
    reply(
        200,
        json!({
            "uploadUrl": format!("{}/upload/{sid}", s.origin),
            "expirationDateTime": "2026-12-31T00:00:00Z",
        }),
    )
}

fn tag_matches(item: &MItem, id: &str, tag: &str) -> bool {
    tag == format!("\"c:{{{id}}},{}\"", item.ctag) || tag == format!("\"{{{id}}},{}\"", item.etag)
}

async fn by_id(
    s: &Arc<Shared>,
    method: &Method,
    id: &str,
    tail: &str,
    query: &str,
    headers: &HeaderMap,
    body: &Bytes,
) -> Response {
    let if_match = headers
        .get("if-match")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let live = |inner: &Inner| inner.items.get(id).filter(|i| !i.deleted).cloned();
    match (method.as_str(), tail) {
        ("GET", "") => {
            let inner = s.inner.lock().unwrap();
            match live(&inner) {
                Some(item) => reply(200, s.item_json(id, &item)),
                None => error(404, "itemNotFound"),
            }
        }
        ("GET", "content") => {
            let inner = s.inner.lock().unwrap();
            match live(&inner) {
                Some(item) => bytes_reply(item.versions.last().unwrap().body.clone()),
                None => error(404, "itemNotFound"),
            }
        }
        ("GET", "versions") => {
            let inner = s.inner.lock().unwrap();
            let Some(item) = live(&inner) else {
                return error(404, "itemNotFound");
            };
            let skip: usize = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("skip="))
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
            const PAGE: usize = 2;
            let newest_first: Vec<&MVersion> = item.versions.iter().rev().collect();
            let page: Vec<Value> = newest_first
                .iter()
                .skip(skip)
                .take(PAGE)
                .map(|v| s.version_json(&item, v))
                .collect();
            let mut out = json!({ "value": page });
            if skip + PAGE < newest_first.len() {
                out["@odata.nextLink"] = json!(format!(
                    "{}/v1.0/drives/{}/items/{id}/versions?skip={}",
                    s.origin,
                    DRIVE_ID.replace('!', "%21"),
                    skip + PAGE
                ));
            }
            reply(200, out)
        }
        ("DELETE", "") => {
            s.commits.fetch_add(1, Ordering::SeqCst);
            let fault = s.take_fault(|f| {
                matches!(
                    f,
                    MockFault::LoseCommitReply
                        | MockFault::LoseCommitReplyAndHangReads
                        | MockFault::FailCommit(_)
                )
            });
            if let Some(MockFault::FailCommit(st)) = fault {
                return error(st, "generalException");
            }
            {
                let mut inner = s.inner.lock().unwrap();
                let Some(item) = live(&inner) else {
                    return error(404, "itemNotFound");
                };
                if let Some(tag) = &if_match
                    && !tag_matches(&item, id, tag)
                {
                    return error(412, "resourceModified");
                }
                inner.items.get_mut(id).unwrap().deleted = true;
                let before = inner.items[id].path.clone();
                inner.changes.push((id.to_owned(), before));
            }
            if s.loses(fault.as_ref()) {
                std::future::pending::<()>().await;
            }
            Response::builder().status(204).body(Body::empty()).unwrap()
        }
        ("PATCH", "") => {
            s.commits.fetch_add(1, Ordering::SeqCst);
            if !query.contains("conflictBehavior=fail") {
                return error(400, "invalidRequest");
            }
            let Ok(v) = serde_json::from_slice::<Value>(body) else {
                return error(400, "invalidRequest");
            };
            let mut inner = s.inner.lock().unwrap();
            let Some(item) = live(&inner) else {
                return error(404, "itemNotFound");
            };
            let name = v
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_else(|| item.path.rsplit('/').next().unwrap_or_default())
                .to_owned();
            let by_id = v
                .pointer("/parentReference/id")
                .and_then(Value::as_str)
                .and_then(|id| id.strip_prefix("folder:"))
                .map(str::to_owned);
            let parent = match (
                by_id,
                v.pointer("/parentReference/path").and_then(Value::as_str),
            ) {
                (Some(folder), _) => folder,
                (None, Some(p)) => p
                    .split_once("root:")
                    .map(|(_, rest)| {
                        rest.split('/')
                            .filter(|x| !x.is_empty())
                            .map(decode)
                            .collect::<Vec<_>>()
                            .join("/")
                    })
                    .unwrap_or_default(),
                (None, None) => item
                    .path
                    .rsplit_once('/')
                    .map_or(String::new(), |(p, _)| p.to_owned()),
            };
            let to = if parent.is_empty() {
                name
            } else {
                format!("{parent}/{name}")
            };
            if find(&inner, &to).is_some_and(|other| other != id) {
                return error(409, "nameAlreadyExists");
            }
            let before = item.path.clone();
            let it = inner.items.get_mut(id).unwrap();
            it.path = to;
            it.etag += 1;
            inner.changes.push((id.to_owned(), before));
            let item = inner.items[id].clone();
            reply(200, s.item_json(id, &item))
        }
        ("POST", "createUploadSession") => {
            let mut inner = s.inner.lock().unwrap();
            let Some(item) = live(&inner) else {
                return error(404, "itemNotFound");
            };
            if let Some(tag) = &if_match
                && !tag_matches(&item, id, tag)
            {
                return error(412, "notAllowed");
            }
            open(
                s,
                &mut inner,
                Target::Existing {
                    id: id.to_owned(),
                    ctag: item.ctag,
                },
            )
        }
        ("GET", t) if t.starts_with("versions/") => {
            let rest = &t["versions/".len()..];
            let Some(vid) = rest.strip_suffix("/content").map(decode) else {
                return error(400, "invalidRequest");
            };
            let inner = s.inner.lock().unwrap();
            let Some(item) = live(&inner) else {
                return error(404, "itemNotFound");
            };
            let current = item.versions.last().map(|v| v.id.clone());
            if current.as_deref() == Some(vid.as_str()) && !s.serve_current.load(Ordering::SeqCst) {
                return error(404, "itemNotFound");
            }
            match item.versions.iter().find(|v| v.id == vid) {
                Some(v) => bytes_reply(v.body.clone()),
                None => error(404, "itemNotFound"),
            }
        }
        _ => error(400, "invalidRequest"),
    }
}

async fn upload(
    s: &Arc<Shared>,
    method: &Method,
    sid: &str,
    headers: &HeaderMap,
    body: Bytes,
) -> Response {
    if headers.contains_key("authorization") {
        return error(401, "unauthenticated");
    }
    if *method == Method::DELETE {
        s.inner.lock().unwrap().sessions.remove(sid);
        return Response::builder().status(204).body(Body::empty()).unwrap();
    }
    if *method != Method::PUT {
        return error(400, "invalidRequest");
    }
    if let Some(MockFault::ThrottleUpload { retry_after }) =
        s.take_fault(|f| matches!(f, MockFault::ThrottleUpload { .. }))
    {
        let mut r = error(429, "activityLimitReached");
        r.headers_mut()
            .insert("retry-after", retry_after.to_string().parse().unwrap());
        return r;
    }
    let Some((start, end, total)) = headers
        .get("content-range")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("bytes "))
        .and_then(|v| {
            let (range, total) = v.split_once('/')?;
            let (a, b) = range.split_once('-')?;
            Some((
                a.parse::<usize>().ok()?,
                b.parse::<usize>().ok()?,
                total.parse::<usize>().ok()?,
            ))
        })
    else {
        return error(400, "invalidRange");
    };
    let session = {
        let mut inner = s.inner.lock().unwrap();
        let Some(sess) = inner.sessions.get_mut(sid) else {
            return error(404, "itemNotFound");
        };
        if start != sess.data.len() || end + 1 - start != body.len() || end >= total {
            return error(416, "invalidRange");
        }
        sess.data.extend_from_slice(&body);
        if end + 1 < total {
            return reply(
                202,
                json!({ "nextExpectedRanges": [format!("{}-", end + 1)] }),
            );
        }
        inner.sessions.remove(sid).expect("session")
    };
    // The last chunk: the commit.
    s.commits.fetch_add(1, Ordering::SeqCst);
    let fault = s.take_fault(|f| {
        matches!(
            f,
            MockFault::LoseCommitReply
                | MockFault::LoseCommitReplyAndHangReads
                | MockFault::FailCommit(_)
                | MockFault::EditBeforeCommit { .. }
        )
    });
    let (lose, out) = {
        let mut inner = s.inner.lock().unwrap();
        match &fault {
            Some(MockFault::FailCommit(st)) => return error(*st, "generalException"),
            Some(MockFault::EditBeforeCommit { user, body }) => {
                if let Target::Existing { id, .. } = &session.target {
                    push_version(&mut inner, id, body.clone(), Some(user), None, true);
                }
            }
            _ => {}
        }
        let stored = s.stored(session.data);
        match session.target {
            Target::Existing { id, ctag } => {
                let Some(item) = inner.items.get(&id).filter(|i| !i.deleted) else {
                    return error(404, "itemNotFound");
                };
                if item.ctag != ctag {
                    // As measured: a commit after a change answers 404.
                    return error(404, "itemNotFound");
                }
                push_version(&mut inner, &id, stored, None, Some(CLIENT_ID), true);
                (
                    s.loses(fault.as_ref()),
                    (200, s.item_json(&id, &inner.items[&id])),
                )
            }
            Target::New { path } => {
                if find(&inner, &path).is_some() {
                    return error(409, "nameAlreadyExists");
                }
                let id = new_item(&mut inner, &path);
                push_version(&mut inner, &id, stored, None, Some(CLIENT_ID), true);
                (
                    s.loses(fault.as_ref()),
                    (201, s.item_json(&id, &inner.items[&id])),
                )
            }
        }
    };
    if lose {
        std::future::pending::<()>().await;
    }
    reply(out.0, out.1)
}
