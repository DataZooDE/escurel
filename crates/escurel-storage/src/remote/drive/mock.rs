//! A local test server for [`super::DriveStore`] (feature `drive-mock`).
//!
//! It speaks the subset of the Google Drive API the client uses, with the
//! behaviour the client depends on, as measured against the real service:
//!
//! * a token endpoint that verifies the signed assertion (RS256, issuer,
//!   audience, scope) against the key it generated;
//! * files with revisions; v3 reads (`files`, `files.list` with `q`,
//!   `revisions`, `alt=media`, `generateIds`, `permissions`, `drives`);
//!   v3 multipart creates with a given id (`409` when taken); v2 metadata
//!   with an `etag`, v2 `PUT` and `trash` honouring `If-Match` (`412`);
//! * `supportsAllDrives=true` required on every file call, and
//!   `corpora=drive` with `driveId` on listings (`400` otherwise);
//! * revision authors as the service account sees them: its own revisions
//!   with an address, a person's with a `permissionId` only, some with no
//!   author at all;
//! * faults: rate limits (`403 rateLimitExceeded`, `429` with or without
//!   `Retry-After`), server errors, hanging requests, lost replies (the
//!   write is applied, the reply is a `503`), an edit landing right before a
//!   write, a version slipping in although `If-Match` was stale, a metadata
//!   change that moves only the `etag`, revoked tokens (`401`).

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};

use super::DriveConfig;
use crate::remote::sha256_hex;

/// The service account's address.
pub const SERVICE_EMAIL: &str = "mirror@service.example.iam";
/// The service account's permission id in the drive.
pub const SERVICE_PERMISSION: &str = "perm-service";
/// The shared drive's id.
pub const DRIVE_ID: &str = "drive-1";
/// The mirrored folder's id.
pub const FOLDER_ID: &str = "folder-mirror";
/// The identity namespace [`MockDrive::config`] uses.
pub const NAMESPACE: &str = "drive";

const FOLDER_MIME: &str = "application/vnd.google-apps.folder";

/// Who saved a revision, as the store records it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Author {
    /// The service account (its address is visible).
    Service,
    /// A person, by `permissionId` (only that is visible to the account).
    Person(String),
    /// No author recorded (the web editor saves some revisions that way).
    Nobody,
}

/// What the server does instead of answering normally.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MockFault {
    /// The next request: `403` with reason `rateLimitExceeded`.
    RateLimited,
    /// The next request: `429`, with `Retry-After` seconds if given.
    Throttled(Option<u64>),
    /// The next request: `500`.
    ServerError,
    /// The next request waits this long before it is handled.
    Hang(Duration),
    /// The next write is applied, and the reply is a `503`.
    LoseReply,
    /// The next write is not applied, and the reply is a `500`.
    FailWrite,
    /// Right before the next write is checked, a person saves `body`.
    EditBeforeWrite(Vec<u8>, Author),
    /// Right before the next write, a person saves `body`, and the write is
    /// applied anyway although its `If-Match` is now stale: the store did
    /// not honour the precondition.
    SlipBeforeWrite(Vec<u8>, Author),
    /// Right before the next create is applied, a person makes a file of the
    /// same name in the same folder.
    SameNameBeforeCreate,
    /// Right before the next write is checked, the file's metadata changes
    /// (a rename): its `etag` moves, its head does not.
    TouchBeforeWrite,
}

impl MockFault {
    fn on_write(&self) -> bool {
        matches!(
            self,
            Self::LoseReply
                | Self::FailWrite
                | Self::SameNameBeforeCreate
                | Self::EditBeforeWrite(..)
                | Self::SlipBeforeWrite(..)
                | Self::TouchBeforeWrite
        )
    }
}

#[derive(Debug, Clone)]
struct Rev {
    id: String,
    body: Bytes,
    author: Author,
}

#[derive(Debug, Clone)]
struct MockFile {
    name: String,
    parent: String,
    mime: String,
    trashed: bool,
    created: u64,
    revs: Vec<Rev>,
    etag: u64,
    omit_size: bool,
}

struct State {
    files: BTreeMap<String, MockFile>,
    next: u64,
    members: Vec<(String, String)>,
    request_faults: VecDeque<MockFault>,
    write_faults: VecDeque<MockFault>,
    tokens: HashSet<String>,
    token_requests: usize,
    public_pem: String,
    token_url: String,
    /// While set, revision lists leave out the newest revision (the list
    /// trails the head, as it can for a moment).
    trail_revisions: bool,
    /// The change feed: file ids in the order they changed.
    changes: Vec<String>,
    /// Tokens below this have expired.
    changes_floor: usize,
}

impl State {
    fn bump(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    fn add_revision(&mut self, id: &str, body: Bytes, author: Author) -> String {
        let n = self.bump();
        let rev = format!("rev-{n}");
        let f = self.files.get_mut(id).expect("file exists");
        f.revs.push(Rev {
            id: rev.clone(),
            body,
            author,
        });
        f.etag += 1;
        self.changes.push(id.to_owned());
        rev
    }
}

/// See the module documentation.
pub struct MockDrive {
    addr: SocketAddr,
    state: Arc<Mutex<State>>,
    key_file: PathBuf,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for MockDrive {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl MockDrive {
    /// Start a server on a free local port, with a fresh service account key
    /// written to `dir` (mode 600).
    ///
    /// # Panics
    ///
    /// When the port cannot be bound or the key cannot be written.
    pub async fn start(dir: &Path) -> Self {
        use rsa::pkcs1::EncodeRsaPublicKey;
        use rsa::pkcs8::EncodePrivateKey;
        let private = rsa::RsaPrivateKey::new(&mut rand::thread_rng(), 2048).expect("rsa key");
        let private_pem = private
            .to_pkcs8_pem(rsa::pkcs8::LineEnding::LF)
            .expect("pem")
            .to_string();
        let public_pem = private
            .to_public_key()
            .to_pkcs1_pem(rsa::pkcs1::LineEnding::LF)
            .expect("pem");
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr = listener.local_addr().expect("addr");
        let token_url = format!("http://{addr}/token");
        let key_file = dir.join("service-account.json");
        let key = json!({
            "type": "service_account",
            "client_email": SERVICE_EMAIL,
            "private_key": private_pem,
            "private_key_id": "key-1",
            "token_uri": token_url,
        });
        std::fs::write(&key_file, serde_json::to_vec(&key).expect("json")).expect("key file");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&key_file, std::fs::Permissions::from_mode(0o600))
                .expect("mode");
        }
        let mut files = BTreeMap::new();
        files.insert(
            FOLDER_ID.to_owned(),
            MockFile {
                name: "mirror".to_owned(),
                parent: DRIVE_ID.to_owned(),
                mime: FOLDER_MIME.to_owned(),
                trashed: false,
                created: 0,
                revs: Vec::new(),
                etag: 1,
                omit_size: false,
            },
        );
        let state = Arc::new(Mutex::new(State {
            files,
            next: 0,
            members: vec![(SERVICE_PERMISSION.to_owned(), SERVICE_EMAIL.to_owned())],
            request_faults: VecDeque::new(),
            write_faults: VecDeque::new(),
            tokens: HashSet::new(),
            token_requests: 0,
            public_pem,
            token_url,
            trail_revisions: false,
            changes: Vec::new(),
            changes_floor: 0,
        }));
        let app_state = state.clone();
        let app = Router::new().fallback(
            move |method: Method, uri: Uri, headers: HeaderMap, body: Bytes| {
                let state = app_state.clone();
                async move { handle(&state, method, &uri, &headers, body).await }
            },
        );
        let task = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        Self {
            addr,
            state,
            key_file,
            task,
        }
    }

    /// A client configuration for this server: fast retries, a short request
    /// timeout.
    #[must_use]
    pub fn config(&self) -> DriveConfig {
        DriveConfig {
            api_base: format!("http://{}", self.addr),
            request_timeout: Duration::from_secs(2),
            retries: 2,
            retry_backoff: Duration::from_millis(10),
            member_refresh: Duration::ZERO,
            ..DriveConfig::new(DRIVE_ID, FOLDER_ID, &self.key_file, NAMESPACE)
        }
    }

    /// The service account key file.
    #[must_use]
    pub fn key_file(&self) -> &Path {
        &self.key_file
    }

    /// Make `email` a member of the drive under `permission_id`.
    pub fn add_member(&self, permission_id: &str, email: &str) {
        self.state
            .lock()
            .unwrap()
            .members
            .push((permission_id.to_owned(), email.to_owned()));
    }

    /// Queue a fault (see [`MockFault`]).
    pub fn push_fault(&self, fault: MockFault) {
        let mut st = self.state.lock().unwrap();
        if fault.on_write() {
            st.write_faults.push_back(fault);
        } else {
            st.request_faults.push_back(fault);
        }
    }

    /// The id of the live file or folder at `path` below the mirrored folder.
    #[must_use]
    pub fn find(&self, path: &str) -> Option<String> {
        let st = self.state.lock().unwrap();
        let mut parent = FOLDER_ID.to_owned();
        for part in path.split('/') {
            parent = st
                .files
                .iter()
                .filter(|(_, f)| !f.trashed && f.parent == parent && f.name == part)
                .min_by_key(|(_, f)| f.created)
                .map(|(id, _)| id.clone())?;
        }
        Some(parent)
    }

    /// A person saves `body` in file `id`. Returns the new revision's id.
    ///
    /// # Panics
    ///
    /// When there is no such file.
    pub fn edit(&self, id: &str, body: impl Into<Bytes>, author: Author) -> String {
        self.state
            .lock()
            .unwrap()
            .add_revision(id, body.into(), author)
    }

    /// A person makes a file `name` in folder `parent` (a mirrored file when
    /// `mime` is `text/markdown`, a native document for the store's own
    /// formats). Returns its id.
    pub fn make_file(
        &self,
        parent: &str,
        name: &str,
        mime: &str,
        body: impl Into<Bytes>,
        author: Author,
    ) -> String {
        let mut st = self.state.lock().unwrap();
        let n = st.bump();
        let id = format!("file-{n}");
        st.files.insert(
            id.clone(),
            MockFile {
                name: name.to_owned(),
                parent: parent.to_owned(),
                mime: mime.to_owned(),
                trashed: false,
                created: n,
                revs: Vec::new(),
                etag: 1,
                omit_size: false,
            },
        );
        st.add_revision(&id, body.into(), author);
        id
    }

    /// Change file `id`'s metadata (a rename): its `etag` moves, its head
    /// does not.
    pub fn touch(&self, id: &str) {
        if let Some(f) = self.state.lock().unwrap().files.get_mut(id) {
            f.etag += 1;
        }
    }

    /// Leave out the sizes of file `id` and its revisions.
    pub fn omit_size(&self, id: &str) {
        if let Some(f) = self.state.lock().unwrap().files.get_mut(id) {
            f.omit_size = true;
        }
    }

    /// While `true`, revision lists leave out the newest revision.
    pub fn trail_revisions(&self, on: bool) {
        self.state.lock().unwrap().trail_revisions = on;
    }

    /// Every token handed out so far is refused from now on (`401`).
    pub fn revoke_tokens(&self) {
        self.state.lock().unwrap().tokens.clear();
    }

    /// How many tokens were requested.
    #[must_use]
    pub fn token_requests(&self) -> usize {
        self.state.lock().unwrap().token_requests
    }

    /// File `id`'s revisions, oldest first: id, bytes, author.
    #[must_use]
    pub fn revisions(&self, id: &str) -> Vec<(String, Bytes, Author)> {
        self.state
            .lock()
            .unwrap()
            .files
            .get(id)
            .map_or_else(Vec::new, |f| {
                f.revs
                    .iter()
                    .map(|r| (r.id.clone(), r.body.clone(), r.author.clone()))
                    .collect()
            })
    }

    /// Forget the change feed so far: every token handed out has expired.
    pub fn expire_changes(&self) {
        let mut st = self.state.lock().unwrap();
        st.changes_floor = st.changes.len();
    }

    /// A person moves file `id` to folder `parent` under `name` (no new
    /// revision). `parent` may be outside the mirrored folder.
    pub fn move_file(&self, id: &str, parent: &str, name: &str) {
        let mut st = self.state.lock().unwrap();
        if let Some(f) = st.files.get_mut(id) {
            parent.clone_into(&mut f.parent);
            name.clone_into(&mut f.name);
            f.etag += 1;
        }
        st.changes.push(id.to_owned());
    }

    /// A person moves file `id` to the trash.
    pub fn trash(&self, id: &str) {
        let mut st = self.state.lock().unwrap();
        if let Some(f) = st.files.get_mut(id) {
            f.trashed = true;
            f.etag += 1;
        }
        st.changes.push(id.to_owned());
    }

    /// The live file's current name and parent.
    #[must_use]
    pub fn place(&self, id: &str) -> Option<(String, String)> {
        let st = self.state.lock().unwrap();
        st.files
            .get(id)
            .filter(|f| !f.trashed)
            .map(|f| (f.parent.clone(), f.name.clone()))
    }

    /// The media type file `id` was made with.
    #[must_use]
    pub fn mime(&self, id: &str) -> Option<String> {
        self.state
            .lock()
            .unwrap()
            .files
            .get(id)
            .map(|f| f.mime.clone())
    }

    /// Whether file `id` is in the trash.
    #[must_use]
    pub fn trashed(&self, id: &str) -> bool {
        self.state
            .lock()
            .unwrap()
            .files
            .get(id)
            .is_some_and(|f| f.trashed)
    }
}

fn error(status: StatusCode, reason: &str) -> Response {
    (
        status,
        axum::Json(json!({"error": {"code": status.as_u16(), "message": reason, "errors": [{"reason": reason}]}})),
    )
        .into_response()
}

fn ok(v: Value) -> Response {
    (StatusCode::OK, axum::Json(v)).into_response()
}

fn query(uri: &Uri) -> HashMap<String, String> {
    uri.query()
        .map(|q| {
            url::form_urlencoded::parse(q.as_bytes())
                .into_owned()
                .collect()
        })
        .unwrap_or_default()
}

fn user(author: &Author) -> Value {
    match author {
        Author::Service => {
            json!({"permissionId": SERVICE_PERMISSION, "emailAddress": SERVICE_EMAIL, "me": true})
        }
        Author::Person(pid) => json!({"permissionId": pid, "displayName": "someone", "me": false}),
        Author::Nobody => json!({"displayName": "someone", "me": false}),
    }
}

fn file_json(id: &str, f: &MockFile) -> Value {
    let mut v = json!({
        "id": id,
        "name": f.name,
        "mimeType": f.mime,
        "parents": [f.parent],
        "trashed": f.trashed,
        "createdTime": format!("2026-01-01T00:00:00.{:06}Z", f.created),
    });
    let native = f.mime.starts_with("application/vnd.google-apps.");
    if let Some(head) = f.revs.last() {
        v["lastModifyingUser"] = user(&head.author);
        if !native {
            v["headRevisionId"] = json!(head.id);
            v["sha256Checksum"] = json!(sha256_hex(&head.body));
            if !f.omit_size {
                v["size"] = json!(head.body.len().to_string());
            }
        }
    }
    v
}

fn rev_json(f: &MockFile, r: &Rev) -> Value {
    let mut v = json!({
        "id": r.id,
        "lastModifyingUser": user(&r.author),
        "md5Checksum": "not-checked",
    });
    if !f.omit_size {
        v["size"] = json!(r.body.len().to_string());
    }
    v
}

/// `'<parent>' in parents and name = '<name>' ...`: the parent and the name.
fn parse_q(q: &str) -> (Option<String>, Option<String>, bool) {
    fn quoted(s: &str) -> Option<(String, &str)> {
        let s = s.trim_start().strip_prefix('\'')?;
        let mut out = String::new();
        let mut chars = s.char_indices();
        while let Some((i, c)) = chars.next() {
            match c {
                '\\' => out.push(chars.next()?.1),
                '\'' => return Some((out, &s[i + 1..])),
                c => out.push(c),
            }
        }
        None
    }
    let parent =
        quoted(q).and_then(|(p, rest)| rest.trim_start().starts_with("in parents").then_some(p));
    let name = q
        .find("name = ")
        .and_then(|i| quoted(&q[i + "name = ".len()..]).map(|(n, _)| n));
    (
        parent,
        name,
        q.contains(&format!("mimeType = '{FOLDER_MIME}'")),
    )
}

/// The JSON part and the content part of a `multipart/related` body.
fn multipart(headers: &HeaderMap, body: &[u8]) -> Option<(Value, Bytes)> {
    let ct = headers.get("content-type")?.to_str().ok()?;
    let boundary = ct.split("boundary=").nth(1)?.trim();
    let sep = format!("--{boundary}");
    let text = body;
    let find = |hay: &[u8], needle: &[u8], from: usize| {
        hay[from..]
            .windows(needle.len())
            .position(|w| w == needle)
            .map(|p| p + from)
    };
    let p1 = find(text, sep.as_bytes(), 0)?;
    let h1 = find(text, b"\r\n\r\n", p1)? + 4;
    let p2 = find(text, sep.as_bytes(), h1)?;
    let meta: Value = serde_json::from_slice(&text[h1..p2 - 2]).ok()?;
    let h2 = find(text, b"\r\n\r\n", p2)? + 4;
    let end = find(text, format!("\r\n{sep}--").as_bytes(), h2)?;
    Some((meta, Bytes::copy_from_slice(&text[h2..end])))
}

async fn handle(
    state: &Arc<Mutex<State>>,
    method: Method,
    uri: &Uri,
    headers: &HeaderMap,
    body: Bytes,
) -> Response {
    let path = uri.path().to_owned();
    if path == "/token" {
        return token(state, &body);
    }
    let fault = {
        let mut st = state.lock().unwrap();
        let bearer = headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .unwrap_or_default();
        if !st.tokens.contains(bearer) {
            return error(StatusCode::UNAUTHORIZED, "authError");
        }
        st.request_faults.pop_front()
    };
    match fault {
        Some(MockFault::RateLimited) => {
            return error(StatusCode::FORBIDDEN, "rateLimitExceeded");
        }
        Some(MockFault::Throttled(after)) => {
            let mut r = error(StatusCode::TOO_MANY_REQUESTS, "rateLimitExceeded");
            if let Some(s) = after {
                r.headers_mut()
                    .insert("retry-after", s.to_string().parse().expect("header"));
            }
            return r;
        }
        Some(MockFault::ServerError) => {
            return error(StatusCode::INTERNAL_SERVER_ERROR, "backendError");
        }
        Some(MockFault::Hang(d)) => tokio::time::sleep(d).await,
        _ => {}
    }
    // The service's front end refuses a POST, PUT or PATCH that names no
    // length (measured: `411 Length Required` on a body-less trash call).
    if matches!(method.as_str(), "POST" | "PUT" | "PATCH")
        && !headers.contains_key("content-length")
        && !headers.contains_key("transfer-encoding")
    {
        return error(StatusCode::LENGTH_REQUIRED, "lengthRequired");
    }
    let q = query(uri);
    let all_drives = q.get("supportsAllDrives").map(String::as_str) == Some("true");
    let segs: Vec<&str> = path.trim_matches('/').split('/').collect();
    let mut st = state.lock().unwrap();
    match (method.as_str(), segs.as_slice()) {
        ("GET", ["drive", "v3", "drives", id]) => {
            if *id == DRIVE_ID {
                ok(json!({"id": id}))
            } else {
                error(StatusCode::NOT_FOUND, "notFound")
            }
        }
        ("GET", ["drive", "v3", "changes", "startPageToken"]) => {
            if !all_drives || q.get("driveId").map(String::as_str) != Some(DRIVE_ID) {
                return error(StatusCode::BAD_REQUEST, "notScopedToTheDrive");
            }
            ok(json!({"startPageToken": st.changes.len().to_string()}))
        }
        ("GET", ["drive", "v3", "changes"]) => {
            if !all_drives
                || q.get("driveId").map(String::as_str) != Some(DRIVE_ID)
                || q.get("includeItemsFromAllDrives").map(String::as_str) != Some("true")
            {
                return error(StatusCode::BAD_REQUEST, "notScopedToTheDrive");
            }
            let Some(from) = q
                .get("pageToken")
                .and_then(|t| t.parse::<usize>().ok())
                .filter(|t| *t >= st.changes_floor && *t <= st.changes.len())
            else {
                return error(StatusCode::BAD_REQUEST, "invalid");
            };
            let changes: Vec<Value> = st.changes[from..]
                .iter()
                .filter_map(|id| {
                    st.files
                        .get(id)
                        .map(|f| json!({"fileId": id, "removed": false, "file": file_json(id, f)}))
                })
                .collect();
            ok(json!({"changes": changes, "newStartPageToken": st.changes.len().to_string()}))
        }
        ("GET", ["drive", "v3", "files"]) => {
            if !all_drives
                || q.get("corpora").map(String::as_str) != Some("drive")
                || q.get("driveId").map(String::as_str) != Some(DRIVE_ID)
                || q.get("includeItemsFromAllDrives").map(String::as_str) != Some("true")
            {
                return error(StatusCode::BAD_REQUEST, "notScopedToTheDrive");
            }
            let (parent, name, folders) = parse_q(q.get("q").map_or("", String::as_str));
            let mut files: Vec<(&String, &MockFile)> = st
                .files
                .iter()
                .filter(|(_, f)| {
                    !f.trashed
                        && parent.as_ref().is_none_or(|p| &f.parent == p)
                        && name.as_ref().is_none_or(|n| &f.name == n)
                        && (!folders || f.mime == FOLDER_MIME)
                })
                .collect();
            files.sort_by_key(|(_, f)| f.created);
            ok(json!({"files": files.iter().map(|(id, f)| file_json(id, f)).collect::<Vec<_>>()}))
        }
        ("POST", ["drive", "v3", "files"]) => {
            if !all_drives {
                return error(StatusCode::BAD_REQUEST, "supportsAllDrives");
            }
            let Ok(meta) = serde_json::from_slice::<Value>(&body) else {
                return error(StatusCode::BAD_REQUEST, "badJson");
            };
            let n = st.bump();
            let id = format!("folder-{n}");
            st.files.insert(
                id.clone(),
                MockFile {
                    name: meta["name"].as_str().unwrap_or_default().to_owned(),
                    parent: meta["parents"][0].as_str().unwrap_or_default().to_owned(),
                    mime: meta["mimeType"].as_str().unwrap_or_default().to_owned(),
                    trashed: false,
                    created: n,
                    revs: Vec::new(),
                    etag: 1,
                    omit_size: false,
                },
            );
            st.changes.push(id.clone());
            ok(json!({"id": id}))
        }
        ("GET", ["drive", "v3", "files", "generateIds"]) => {
            let n = st.bump();
            ok(json!({"ids": [format!("gen-{n}")]}))
        }
        ("GET", ["drive", "v3", "files", id]) => {
            if !all_drives {
                return error(StatusCode::BAD_REQUEST, "supportsAllDrives");
            }
            let Some(f) = st.files.get(*id) else {
                return error(StatusCode::NOT_FOUND, "notFound");
            };
            if q.get("alt").map(String::as_str) == Some("media") {
                return match f.revs.last() {
                    Some(r) => (StatusCode::OK, r.body.clone()).into_response(),
                    None => error(StatusCode::NOT_FOUND, "notFound"),
                };
            }
            ok(file_json(id, f))
        }
        ("PATCH", ["drive", "v3", "files", id]) => {
            if !all_drives {
                return error(StatusCode::BAD_REQUEST, "supportsAllDrives");
            }
            let patch = serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null);
            let trash = patch["trashed"].as_bool();
            let name = patch["name"].as_str().map(str::to_owned);
            let add = q.get("addParents").cloned();
            let remove = q.get("removeParents").cloned();
            if st.write_faults.front() == Some(&MockFault::FailWrite) {
                st.write_faults.pop_front();
                return error(StatusCode::INTERNAL_SERVER_ERROR, "backendError");
            }
            let id = (*id).to_owned();
            match st.files.get_mut(&id) {
                Some(f) => {
                    if let Some(t) = trash {
                        f.trashed = t;
                    }
                    if let Some(n) = name {
                        f.name = n;
                    }
                    if let Some(a) = add {
                        if remove
                            .as_deref()
                            .is_some_and(|r| r.split(',').any(|p| p == f.parent))
                            || f.parent == a
                        {
                            f.parent = a;
                        } else {
                            return error(StatusCode::BAD_REQUEST, "multipleParents");
                        }
                    }
                    f.etag += 1;
                    st.changes.push(id.clone());
                    ok(json!({"id": id}))
                }
                None => error(StatusCode::NOT_FOUND, "notFound"),
            }
        }
        ("GET", ["drive", "v3", "files", id, "revisions"]) => {
            let trail = st.trail_revisions;
            let Some(f) = st.files.get(*id) else {
                return error(StatusCode::NOT_FOUND, "notFound");
            };
            let n = if trail {
                f.revs.len().saturating_sub(1)
            } else {
                f.revs.len()
            };
            ok(json!({"revisions": f.revs[..n].iter().map(|r| rev_json(f, r)).collect::<Vec<_>>()}))
        }
        ("GET", ["drive", "v3", "files", id, "revisions", rev]) => {
            let Some(f) = st.files.get(*id) else {
                return error(StatusCode::NOT_FOUND, "notFound");
            };
            let Some(r) = f.revs.iter().find(|r| r.id == *rev) else {
                return error(StatusCode::NOT_FOUND, "notFound");
            };
            if q.get("alt").map(String::as_str) == Some("media") {
                (StatusCode::OK, r.body.clone()).into_response()
            } else {
                ok(rev_json(f, r))
            }
        }
        ("GET", ["drive", "v3", "files", id, "permissions"]) => {
            if !all_drives || *id != DRIVE_ID {
                return error(StatusCode::BAD_REQUEST, "supportsAllDrives");
            }
            ok(
                json!({"permissions": st.members.iter().map(|(p, e)| json!({"id": p, "type": "user", "emailAddress": e})).collect::<Vec<_>>()}),
            )
        }
        ("POST", ["upload", "drive", "v3", "files"]) => {
            if !all_drives || q.get("uploadType").map(String::as_str) != Some("multipart") {
                return error(StatusCode::BAD_REQUEST, "supportsAllDrives");
            }
            let Some((meta, content)) = multipart(headers, &body) else {
                return error(StatusCode::BAD_REQUEST, "badMultipart");
            };
            let fault = st.write_faults.pop_front();
            if fault == Some(MockFault::FailWrite) {
                return error(StatusCode::INTERNAL_SERVER_ERROR, "backendError");
            }
            if fault == Some(MockFault::SameNameBeforeCreate) {
                let n = st.bump();
                let theirs = format!("file-{n}");
                st.files.insert(
                    theirs.clone(),
                    MockFile {
                        name: meta["name"].as_str().unwrap_or_default().to_owned(),
                        parent: meta["parents"][0].as_str().unwrap_or_default().to_owned(),
                        mime: "text/markdown".to_owned(),
                        trashed: false,
                        created: n,
                        revs: Vec::new(),
                        etag: 1,
                        omit_size: false,
                    },
                );
                st.add_revision(&theirs, Bytes::from_static(b"theirs"), Author::Nobody);
            }
            let n = st.bump();
            let id = meta["id"]
                .as_str()
                .map_or_else(|| format!("file-{n}"), str::to_owned);
            if st.files.contains_key(&id) {
                return error(StatusCode::CONFLICT, "fileIdInUse");
            }
            st.files.insert(
                id.clone(),
                MockFile {
                    name: meta["name"].as_str().unwrap_or_default().to_owned(),
                    parent: meta["parents"][0].as_str().unwrap_or_default().to_owned(),
                    mime: meta["mimeType"]
                        .as_str()
                        .unwrap_or("text/markdown")
                        .to_owned(),
                    trashed: false,
                    created: n,
                    revs: Vec::new(),
                    etag: 1,
                    omit_size: false,
                },
            );
            st.add_revision(&id, content, Author::Service);
            if fault == Some(MockFault::LoseReply) {
                return error(StatusCode::SERVICE_UNAVAILABLE, "lostReply");
            }
            ok(file_json(&id, &st.files[&id]))
        }
        ("GET", ["drive", "v2", "files", id]) => {
            if !all_drives {
                return error(StatusCode::BAD_REQUEST, "supportsAllDrives");
            }
            let Some(f) = st.files.get(*id) else {
                return error(StatusCode::NOT_FOUND, "notFound");
            };
            ok(json!({
                "etag": format!("\"{id}-{}\"", f.etag),
                "headRevisionId": f.revs.last().map(|r| r.id.clone()),
                "mimeType": f.mime,
                "labels": {"trashed": f.trashed},
            }))
        }
        ("PUT", ["upload", "drive", "v2", "files", id]) => {
            if !all_drives || q.get("uploadType").map(String::as_str) != Some("media") {
                return error(StatusCode::BAD_REQUEST, "supportsAllDrives");
            }
            let id = (*id).to_owned();
            if !st.files.contains_key(&id) {
                return error(StatusCode::NOT_FOUND, "notFound");
            }
            let fault = st.write_faults.pop_front();
            if fault == Some(MockFault::FailWrite) {
                return error(StatusCode::INTERNAL_SERVER_ERROR, "backendError");
            }
            let mut honour = true;
            match &fault {
                Some(MockFault::EditBeforeWrite(b, a)) => {
                    st.add_revision(&id, Bytes::from(b.clone()), a.clone());
                }
                Some(MockFault::SlipBeforeWrite(b, a)) => {
                    st.add_revision(&id, Bytes::from(b.clone()), a.clone());
                    honour = false;
                }
                Some(MockFault::TouchBeforeWrite) => {
                    st.files.get_mut(&id).expect("exists").etag += 1;
                }
                _ => {}
            }
            let etag = format!("\"{id}-{}\"", st.files[&id].etag);
            let if_match = headers
                .get("if-match")
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default();
            if honour && if_match != etag {
                return error(StatusCode::PRECONDITION_FAILED, "conditionNotMet");
            }
            let rev = st.add_revision(&id, body.clone(), Author::Service);
            if fault == Some(MockFault::LoseReply) {
                return error(StatusCode::SERVICE_UNAVAILABLE, "lostReply");
            }
            let f = &st.files[&id];
            ok(json!({
                "etag": format!("\"{id}-{}\"", f.etag),
                "headRevisionId": rev,
                "fileSize": body.len().to_string(),
            }))
        }
        ("POST", ["drive", "v2", "files", id, "trash"]) => {
            if !all_drives {
                return error(StatusCode::BAD_REQUEST, "supportsAllDrives");
            }
            let id = (*id).to_owned();
            let fault = st.write_faults.pop_front();
            if fault == Some(MockFault::FailWrite) {
                return error(StatusCode::INTERNAL_SERVER_ERROR, "backendError");
            }
            if fault == Some(MockFault::TouchBeforeWrite)
                && let Some(f) = st.files.get_mut(&id)
            {
                f.etag += 1;
            }
            let Some(f) = st.files.get_mut(&id) else {
                return error(StatusCode::NOT_FOUND, "notFound");
            };
            let etag = format!("\"{id}-{}\"", f.etag);
            if headers.get("if-match").and_then(|v| v.to_str().ok()) != Some(etag.as_str()) {
                return error(StatusCode::PRECONDITION_FAILED, "conditionNotMet");
            }
            f.trashed = true;
            f.etag += 1;
            st.changes.push(id.clone());
            ok(json!({"id": id}))
        }
        _ => error(StatusCode::NOT_FOUND, "noSuchEndpoint"),
    }
}

fn token(state: &Arc<Mutex<State>>, body: &[u8]) -> Response {
    let form: HashMap<String, String> = url::form_urlencoded::parse(body).into_owned().collect();
    let mut st = state.lock().unwrap();
    st.token_requests += 1;
    if form.get("grant_type").map(String::as_str)
        != Some("urn:ietf:params:oauth:grant-type:jwt-bearer")
    {
        return error(StatusCode::BAD_REQUEST, "unsupported_grant_type");
    }
    let Ok(key) = jsonwebtoken::DecodingKey::from_rsa_pem(st.public_pem.as_bytes()) else {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "badKey");
    };
    let mut validation = jsonwebtoken::Validation::new(jsonwebtoken::Algorithm::RS256);
    validation.set_audience(&[st.token_url.as_str()]);
    validation.set_issuer(&[SERVICE_EMAIL]);
    let Some(assertion) = form.get("assertion") else {
        return error(StatusCode::BAD_REQUEST, "invalid_grant");
    };
    match jsonwebtoken::decode::<Value>(assertion, &key, &validation) {
        Ok(data) if data.claims["scope"].as_str() == Some(super::auth::SCOPE) => {
            let n = st.bump();
            let token = format!("token-{n}");
            st.tokens.insert(token.clone());
            ok(json!({"access_token": token, "expires_in": 3600, "token_type": "Bearer"}))
        }
        _ => error(StatusCode::BAD_REQUEST, "invalid_grant"),
    }
}
