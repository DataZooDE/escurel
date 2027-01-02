//! A [`RemoteStore`] on a shared drive, reached through the Google Drive API
//! as a service account (feature `drive-store`).
//!
//! # What the store is
//!
//! One folder of one shared drive ([`DriveConfig::drive_id`],
//! [`DriveConfig::folder_id`]). A [`Key`]'s path is relative to that folder;
//! its directories are folders, created on demand. Every call passes
//! `supportsAllDrives=true`; listings are scoped to the drive (`corpora=drive`
//! with `driveId`), which the change feed of a later sync step needs as well
//! ([`DriveStore::drive_id`]).
//!
//! # How the [`RemoteStore`] contract maps
//!
//! * **Versions** are the file's revisions; a version id is a revision id.
//!   [`RemoteStore::versions`] lists them oldest first with the file's head
//!   revision (`headRevisionId`) last: the list can briefly trail the head,
//!   so the head is moved to the end, or fetched and appended.
//! * **SHA-256**: the head's comes from the file's metadata
//!   (`sha256Checksum`); a revision reports only MD5, so its bytes are read
//!   once and hashed, and the hash is kept for the process's lifetime
//!   (revisions are immutable). Our own writes are hashed from the bytes
//!   sent. A revision above [`DriveConfig::max_hash_bytes`] or of unknown
//!   size is not read: its hash is empty, which never equals a real hash.
//! * **Size** from the metadata (`size`); absent → `None`, never `0`.
//! * **Editor**: the revision's `lastModifyingUser`. The account sees the
//!   address of its own revisions and only the `permissionId` of a person's,
//!   which is mapped to an address through the drive's member list (cached,
//!   fetched again on a miss, at most every
//!   [`DriveConfig::member_refresh`]). The editor is the canonical identity
//!   `<namespace>:<lowercased address>`. A revision without author (the web
//!   editor saves some that way) or one whose `permissionId` is not a member
//!   (access through a group) has `editor: None`.
//! * **Conditional writes.** The current API ignores every precondition. The
//!   previous version (v2) honours `If-Match` with the file's `etag` (not
//!   documented; 0 stale writes in 420 contested rounds when measured), so
//!   [`RemoteStore::replace`] and [`RemoteStore::delete`]: read the head
//!   and `etag`; refuse with [`StoreError::Changed`] when the head is not the
//!   expected version; write with `If-Match`; a `412` with an unchanged head
//!   is a metadata change (rename, comment) and is tried again with the new
//!   `etag`. **After** a replace the revisions are read: when another version
//!   sits between the expected one and ours, `If-Match` was not honoured.
//!   That version is not lost (it is in the history), but the call answers
//!   [`StoreError::Slipped`] with our version and the slipped ones (so the
//!   caller records them as a direct edit) and every later write is refused
//!   until an operator calls [`RemoteStore::clear_halt`].
//! * **Change feed**: `changes` with `driveId` (and `includeRemoved`), from
//!   `changes/startPageToken`; a token the API no longer accepts (`400`,
//!   `404`, `410`) is expired. A file's path is found by walking its parents
//!   up to the mirrored folder (folder names cached); a file whose parents
//!   never reach it is outside. [`RemoteStore::list_folder`] walks the
//!   folder tree; [`RemoteStore::rename`] is one update with `addParents`,
//!   `removeParents` and the name.
//! * **Create** uses an id generated beforehand, so a repeated attempt finds
//!   its own file (`409`) instead of making a second one. A file found at the
//!   path refuses the create; two files of the same name after it (a race
//!   with a person) leave the older one and move ours to the trash.
//! * **Delete** moves the file to the trash (conditional, v2): the account,
//!   a content manager, cannot delete permanently.
//! * **Native documents** (the store's own editor formats, folders aside)
//!   are not mirrored files: [`RemoteStore::stat`] and the create check skip
//!   them, reads of one by id answer `Unsupported`, and
//!   [`DriveStore::list_children`] reports them so a caller can count them.
//! * **Errors**: `404` → [`StoreError::NotFound`]; `412`, `409` →
//!   [`StoreError::Changed`]; a rate limit (`429`, `403` with a rate-limit
//!   reason) is retried with our own waiting time (or `Retry-After`) and
//!   then answers [`StoreError::Unavailable`]; `5xx`, timeouts and network
//!   failures are [`StoreError::Unavailable`] (a read is retried like a rate
//!   limit first); another `403` is `PermissionDenied`; `401` signs in again
//!   once.
//!
//! The account's own writes are attributed to it; it must be the mirror's
//! service editor ([`DriveStore::service_editor`]).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::device_oauth::DeviceOAuthTokenProvider;

use async_trait::async_trait;
use bytes::Bytes;
use reqwest::{RequestBuilder, StatusCode};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    Changes, ChangesSince, RemoteEntry, RemoteFile, RemoteMeta, RemoteRef, RemoteStore,
    RemoteVersion, sha256_hex,
};
use crate::{Key, Result, StoreError};

mod auth;
#[cfg(feature = "drive-mock")]
pub mod mock;

use auth::{DriveAuth, ServiceAccount};

/// The API's own base URL.
pub const DEFAULT_API_BASE: &str = "https://www.googleapis.com";

const FOLDER_MIME: &str = "application/vnd.google-apps.folder";
const NATIVE_MIME_PREFIX: &str = "application/vnd.google-apps.";
const FILE_MIME: &str = "text/markdown";
const FILE_FIELDS: &str = "id,name,mimeType,parents,trashed,headRevisionId,sha256Checksum,size,createdTime,lastModifyingUser(permissionId,emailAddress)";
const REVISION_FIELDS: &str = "id,size,lastModifyingUser(permissionId,emailAddress)";
/// Maximum size of Drive JSON metadata/list API replies (16 MiB).
const MAX_API_JSON_BYTES: usize = 16 * 1024 * 1024;
/// Maximum size of Drive `?alt=media` file downloads (128 MiB).
const MAX_MEDIA_DOWNLOAD_BYTES: usize = 128 * 1024 * 1024;

/// The media type of `content_type` without parameters (`; charset=...`),
/// lower case; `application/octet-stream` when it is empty or carries
/// characters a header must not hold.
fn media_type(content_type: &str) -> String {
    let media = content_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let ok = !media.is_empty()
        && media.contains('/')
        && media
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/+-.!#$&^_".contains(&b));
    // The store's own document types would make the upload a converted
    // document, not the file.
    if ok && !is_native(&media) {
        media
    } else {
        "application/octet-stream".to_owned()
    }
}

/// Where the store is and how the client behaves.
#[derive(Debug, Clone)]
pub struct DriveConfig {
    /// The shared drive's id.
    pub drive_id: String,
    /// The folder the mirrored paths are relative to: a folder of the drive,
    /// or the drive's id for its root.
    pub folder_id: String,
    /// The service account's JSON key file (mode 600; never logged).
    pub key_file: PathBuf,
    /// The namespace of the drive's accounts in the canonical identity form
    /// (`<namespace>:<address>`).
    pub identity_namespace: String,
    /// The mirror's configured service editor, if any. It must be the
    /// service account's identity; [`DriveStore::open`] refuses otherwise.
    pub service_editor: Option<String>,
    /// The API's base URL ([`DEFAULT_API_BASE`]; a test server in tests).
    pub api_base: String,
    /// One HTTP request may take this long.
    pub request_timeout: Duration,
    /// How often a rate-limited (or, for a read, failed) request is tried
    /// again before the call answers [`StoreError::Unavailable`].
    pub retries: u32,
    /// The first wait before such a retry; doubles each time. A
    /// `Retry-After` the store sends is honoured instead (up to 30 s).
    pub retry_backoff: Duration,
    /// A revision larger than this is not read to compute its hash.
    pub max_hash_bytes: u64,
    /// The member list is fetched again on a miss at most this often.
    pub member_refresh: Duration,
    /// Optional OAuth 2.0 Device Code token provider (personal My Drive or
    /// delegated Drive sync). When set, `key_file` is ignored.
    pub device_oauth: Option<Arc<DeviceOAuthTokenProvider>>,
    /// Target personal Google Drive ("My Drive"), omitting shared-drive
    /// parameters (`supportsAllDrives`, `driveId`, `corpora=drive`).
    pub my_drive: bool,
}

impl DriveConfig {
    /// A configuration with the defaults for everything but the target and
    /// the key.
    #[must_use]
    pub fn new(
        drive_id: impl Into<String>,
        folder_id: impl Into<String>,
        key_file: impl Into<PathBuf>,
        identity_namespace: impl Into<String>,
    ) -> Self {
        Self {
            drive_id: drive_id.into(),
            folder_id: folder_id.into(),
            key_file: key_file.into(),
            identity_namespace: identity_namespace.into(),
            service_editor: None,
            api_base: DEFAULT_API_BASE.to_owned(),
            request_timeout: Duration::from_secs(30),
            retries: 3,
            retry_backoff: Duration::from_millis(500),
            max_hash_bytes: 8 * 1024 * 1024,
            member_refresh: Duration::from_secs(30),
            device_oauth: None,
            my_drive: false,
        }
    }

    /// Configure a Drive store authenticated via a [`DeviceOAuthTokenProvider`].
    #[must_use]
    pub fn with_device_oauth(
        drive_id: impl Into<String>,
        folder_id: impl Into<String>,
        provider: Arc<DeviceOAuthTokenProvider>,
        identity_namespace: impl Into<String>,
    ) -> Self {
        Self {
            device_oauth: Some(provider),
            ..Self::new(drive_id, folder_id, PathBuf::new(), identity_namespace)
        }
    }

    /// Configure a personal Google Drive ("My Drive") store authenticated via
    /// a [`DeviceOAuthTokenProvider`].
    #[must_use]
    pub fn my_drive(
        folder_id: impl Into<String>,
        provider: Arc<DeviceOAuthTokenProvider>,
        identity_namespace: impl Into<String>,
    ) -> Self {
        Self {
            my_drive: true,
            ..Self::with_device_oauth("me", folder_id, provider, identity_namespace)
        }
    }
}

pub use super::EntryKind;

/// One child of a folder ([`DriveStore::list_children`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveEntry {
    pub id: String,
    pub name: String,
    pub kind: EntryKind,
}

/// The drive's members: `permissionId` → address.
#[derive(Default)]
struct Members {
    by_permission: HashMap<String, String>,
    fetched: Option<Instant>,
}

/// See the module documentation.
pub struct DriveStore {
    http: reqwest::Client,
    cfg: DriveConfig,
    auth: DriveAuth,
    service_editor: String,
    /// Folder path (`a/b`) → folder id.
    folders: Mutex<HashMap<String, String>>,
    /// Folder id → (name, parent id): to tell where a file of the change
    /// feed is. Folders below the mirrored one only; renamed folders are
    /// read again when a lookup fails.
    folder_names: Mutex<HashMap<String, (String, Option<String>)>>,
    members: tokio::sync::Mutex<Members>,
    /// (file id, revision id) → SHA-256.
    hashes: Mutex<HashMap<(String, String), String>>,
    /// Why writes are stopped, when an unexplained version was found.
    halted: Mutex<Option<String>>,
    /// Canonical id of `cfg.folder_id` when it is an alias like `"root"`.
    resolved_folder_id: Mutex<Option<String>>,
}

impl std::fmt::Debug for DriveStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DriveStore")
            .field("drive_id", &self.cfg.drive_id)
            .field("folder_id", &self.cfg.folder_id)
            .field("auth", &self.auth)
            .finish_non_exhaustive()
    }
}

/// A reply read to the end.
struct Reply {
    status: StatusCode,
    body: Bytes,
}

impl Reply {
    fn json<T: for<'de> Deserialize<'de>>(&self) -> Result<T> {
        serde_json::from_slice(&self.body)
            .map_err(|e| StoreError::Unavailable(format!("remote store: unreadable reply ({e})")))
    }

    /// The first `reason` of an API error body.
    fn reason(&self) -> String {
        serde_json::from_slice::<Value>(&self.body)
            .ok()
            .and_then(|v| {
                v.pointer("/error/errors/0/reason")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .unwrap_or_default()
    }
}

/// Whether a call may be repeated after a failure that is not a rate limit.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Repeat {
    /// A read: repeated after a server error or a lost connection.
    Read,
    /// A write: only a rate limit (which applied nothing) is repeated.
    Write,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct User {
    #[serde(default)]
    permission_id: Option<String>,
    #[serde(default)]
    email_address: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FileMeta {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    mime_type: String,
    #[serde(default)]
    trashed: bool,
    #[serde(default)]
    head_revision_id: Option<String>,
    #[serde(default)]
    sha256_checksum: Option<String>,
    #[serde(default)]
    size: Option<String>,
    #[serde(default)]
    created_time: Option<String>,
    #[serde(default)]
    parents: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChangeList {
    #[serde(default)]
    changes: Vec<Change>,
    #[serde(default)]
    next_page_token: Option<String>,
    #[serde(default)]
    new_start_page_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Change {
    #[serde(default)]
    file_id: Option<String>,
    #[serde(default)]
    removed: bool,
    #[serde(default)]
    file: Option<FileMeta>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Revision {
    id: String,
    #[serde(default)]
    size: Option<String>,
    #[serde(default)]
    last_modifying_user: Option<User>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FileList {
    #[serde(default)]
    files: Vec<FileMeta>,
    #[serde(default)]
    next_page_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RevisionList {
    #[serde(default)]
    revisions: Vec<Revision>,
    #[serde(default)]
    next_page_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Permission {
    #[serde(default)]
    id: String,
    #[serde(default)]
    email_address: Option<String>,
    #[serde(default)]
    deleted: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PermissionList {
    #[serde(default)]
    permissions: Vec<Permission>,
    #[serde(default)]
    next_page_token: Option<String>,
}

/// The v2 view of a file: its `etag` for `If-Match`.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct V2File {
    etag: String,
    #[serde(default)]
    head_revision_id: Option<String>,
    #[serde(default)]
    mime_type: String,
    #[serde(default)]
    labels: V2Labels,
}

#[derive(Deserialize, Default)]
struct V2Labels {
    #[serde(default)]
    trashed: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct V2Written {
    #[serde(default)]
    head_revision_id: Option<String>,
    #[serde(default)]
    file_size: Option<String>,
}

fn entry_kind(mime: &str) -> EntryKind {
    if mime == FOLDER_MIME {
        EntryKind::Folder
    } else if is_native(mime) {
        EntryKind::Native(mime.to_owned())
    } else {
        EntryKind::File
    }
}

fn is_native(mime: &str) -> bool {
    mime.starts_with(NATIVE_MIME_PREFIX) && mime != FOLDER_MIME
}

fn native_error(key: &Key) -> StoreError {
    StoreError::Io(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        format!(
            "{:?} is a native document of the remote store, not a mirrored file",
            key.path()
        ),
    ))
}

fn parse_size(raw: Option<&str>) -> Option<u64> {
    raw.and_then(|s| s.trim().parse().ok())
}

/// A name in a `files.list` query, quoted.
fn quote(name: &str) -> String {
    format!("'{}'", name.replace('\\', "\\\\").replace('\'', "\\'"))
}

/// The folders and the file name of a remote path.
fn split_path(path: &str) -> (Vec<&str>, &str) {
    let mut parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    let name = parts.pop().unwrap_or_default();
    (parts, name)
}

impl DriveStore {
    /// A client for the drive and folder of `cfg`, signed in with the key in
    /// [`DriveConfig::key_file`]. Nothing is sent yet ([`Self::probe`]
    /// checks the target).
    ///
    /// # Errors
    ///
    /// The key file cannot be read or is not a service account key, the
    /// namespace is empty, or the configured service editor is not the
    /// service account.
    pub fn open(cfg: DriveConfig) -> Result<Self> {
        super::secure_url(&cfg.api_base).map_err(|why| {
            StoreError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("the drive API base: {why}"),
            ))
        })?;
        let namespace = cfg.identity_namespace.trim().to_ascii_lowercase();
        let (auth, service_editor) = match cfg.device_oauth.clone() {
            Some(provider) => {
                let editor = cfg
                    .service_editor
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_lowercase)
                    .unwrap_or_default();
                (DriveAuth::DeviceOAuth(provider), editor)
            }
            None => {
                let account = ServiceAccount::from_key_file(&cfg.key_file)?;
                if namespace.is_empty() {
                    return Err(StoreError::Io(std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        "the remote store's identity namespace is empty",
                    )));
                }
                let service_editor = format!("{namespace}:{}", account.email().to_lowercase());
                if let Some(configured) = cfg.service_editor.as_deref()
                    && !configured.trim().eq_ignore_ascii_case(&service_editor)
                {
                    return Err(StoreError::Io(std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        format!(
                            "the configured service editor {configured:?} is not the service account \
                             ({service_editor:?}): the gateway's own writes would count as a person's edits"
                        ),
                    )));
                }
                (DriveAuth::ServiceAccount(account), service_editor)
            }
        };
        let opts = escurel_net::OutboundClientOptions::from_effective_config(None)
            .map_err(|e| {
                StoreError::Io(std::io::Error::other(format!("drive: proxy config: {e}")))
            })?
            .with_timeout(Some(cfg.request_timeout))
            .with_connect_timeout(cfg.request_timeout.min(Duration::from_secs(10)));
        let http = escurel_net::build_outbound_client(Some(&cfg.api_base), opts)
            .map_err(|e| StoreError::Io(std::io::Error::other(e.to_string())))?;
        Ok(Self {
            http,
            cfg: DriveConfig {
                identity_namespace: namespace,
                ..cfg
            },
            auth,
            service_editor,
            folders: Mutex::new(HashMap::new()),
            members: tokio::sync::Mutex::new(Members::default()),
            hashes: Mutex::new(HashMap::new()),
            halted: Mutex::new(None),
            folder_names: Mutex::new(HashMap::new()),
            resolved_folder_id: Mutex::new(None),
        })
    }

    fn is_my_drive(&self) -> bool {
        self.cfg.my_drive || self.cfg.drive_id.trim().eq_ignore_ascii_case("me")
    }

    fn our_editor(&self) -> Option<String> {
        if self.service_editor.is_empty() {
            None
        } else {
            Some(self.service_editor.clone())
        }
    }

    fn with_shared_drive_flags(&self, req: RequestBuilder) -> RequestBuilder {
        if self.is_my_drive() {
            req
        } else {
            req.query(&[("supportsAllDrives", "true")])
        }
    }

    /// The service account's canonical identity: the editor of every version
    /// this client writes. The mirror's service editor must be this.
    #[must_use]
    pub fn service_editor(&self) -> &str {
        &self.service_editor
    }

    /// The shared drive's id (for a change feed scoped to it).
    #[must_use]
    pub fn drive_id(&self) -> &str {
        &self.cfg.drive_id
    }

    /// The mirrored folder's id.
    #[must_use]
    pub fn folder_id(&self) -> &str {
        &self.cfg.folder_id
    }

    /// Check that the drive and the folder can be read.
    ///
    /// # Errors
    ///
    /// The store cannot be reached, or the account cannot see the drive or
    /// the folder.
    pub async fn probe(&self) -> Result<()> {
        if !self.is_my_drive() {
            let drive = self.v3(&format!("drives/{}", self.cfg.drive_id));
            let reply = self
                .call(Repeat::Read, |c| c.get(&drive).query(&[("fields", "id")]))
                .await?;
            self.ok_or_map(reply, None)?;
        }
        let meta = self.file_meta(&self.cfg.folder_id).await?;
        let reply = meta.ok_or_else(|| {
            StoreError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "the mirrored folder is not visible",
            ))
        })?;
        if reply.mime_type != FOLDER_MIME && reply.id != self.cfg.drive_id {
            return Err(StoreError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "the mirrored folder id is not a folder",
            )));
        }
        *self.resolved_folder_id.lock().unwrap() = Some(reply.id);
        Ok(())
    }

    /// The children of folder `folder_id` (not in the trash), oldest first.
    ///
    /// # Errors
    ///
    /// The store cannot be reached or refused.
    pub async fn list_children(&self, folder_id: &str) -> Result<Vec<DriveEntry>> {
        let q = format!("{} in parents and trashed = false", quote(folder_id));
        Ok(self
            .list(&q)
            .await?
            .into_iter()
            .map(|f| DriveEntry {
                kind: entry_kind(&f.mime_type),
                id: f.id,
                name: f.name,
            })
            .collect())
    }

    fn v3(&self, rest: &str) -> String {
        format!("{}/drive/v3/{rest}", self.cfg.api_base)
    }

    fn v2(&self, rest: &str) -> String {
        format!("{}/drive/v2/{rest}", self.cfg.api_base)
    }

    fn upload(&self, version: &str, rest: &str) -> String {
        format!("{}/upload/drive/{version}/{rest}", self.cfg.api_base)
    }

    fn check_halt(&self) -> Result<()> {
        match self.halted.lock().unwrap().as_ref() {
            Some(why) => Err(StoreError::Unavailable(format!(
                "remote store writes are stopped until an operator clears them: {why}"
            ))),
            None => Ok(()),
        }
    }

    /// Send the request `build` makes, signed in, with the retries described
    /// in the module documentation. Answers every reply that is not a rate
    /// limit (or, for a read, a server error) for the caller to map.
    async fn call(
        &self,
        repeat: Repeat,
        build: impl Fn(&reqwest::Client) -> RequestBuilder,
    ) -> Result<Reply> {
        self.call_limited(repeat, MAX_API_JSON_BYTES, build).await
    }

    async fn call_limited(
        &self,
        repeat: Repeat,
        max_bytes: usize,
        build: impl Fn(&reqwest::Client) -> RequestBuilder,
    ) -> Result<Reply> {
        let mut wait = self.cfg.retry_backoff;
        let mut attempt = 0u32;
        let mut signed_in_again = false;
        loop {
            let token = self.auth.token(&self.http).await?;
            let sent = build(&self.http).bearer_auth(token.expose()).send().await;
            let (status, retry_after, body) = match sent {
                Ok(r) => {
                    let status = r.status();
                    let retry_after = r
                        .headers()
                        .get(reqwest::header::RETRY_AFTER)
                        .and_then(|v| v.to_str().ok())
                        .and_then(|v| v.trim().parse::<u64>().ok())
                        .map(|s| Duration::from_secs(s.min(30)));
                    match escurel_net::read_body_limited(r, max_bytes).await {
                        Ok(body) => (status, retry_after, Bytes::from(body)),
                        Err(escurel_net::BodyReadError::TooLarge { limit, actual }) => {
                            return Err(StoreError::BlobTooLarge {
                                limit: limit as u64,
                                actual,
                            });
                        }
                        Err(escurel_net::BodyReadError::Transport(e))
                            if repeat == Repeat::Read && attempt < self.cfg.retries =>
                        {
                            tracing::debug!(error = %e.without_url(), "remote store: reply cut off; retrying the read");
                            attempt += 1;
                            tokio::time::sleep(wait).await;
                            wait = wait.saturating_mul(2);
                            continue;
                        }
                        Err(escurel_net::BodyReadError::Transport(e)) => {
                            return Err(StoreError::Unavailable(format!(
                                "remote store: reply cut off ({})",
                                e.without_url()
                            )));
                        }
                        Err(e) => {
                            return Err(StoreError::Unavailable(format!(
                                "remote store: reply invalid ({e})"
                            )));
                        }
                    }
                }
                Err(e) => {
                    if repeat == Repeat::Read && attempt < self.cfg.retries {
                        attempt += 1;
                        tokio::time::sleep(wait).await;
                        wait = wait.saturating_mul(2);
                        continue;
                    }
                    let what = if e.is_timeout() {
                        "no answer in time"
                    } else {
                        "cannot be reached"
                    };
                    return Err(StoreError::Unavailable(format!(
                        "remote store {what} ({})",
                        e.without_url()
                    )));
                }
            };
            let reply = Reply { status, body };
            if status == StatusCode::UNAUTHORIZED && !signed_in_again {
                signed_in_again = true;
                self.auth.invalidate().await;
                continue;
            }
            let rate_limited = status == StatusCode::TOO_MANY_REQUESTS
                || (status == StatusCode::FORBIDDEN
                    && matches!(
                        reply.reason().as_str(),
                        "rateLimitExceeded" | "userRateLimitExceeded"
                    ));
            let retry = rate_limited || (repeat == Repeat::Read && status.is_server_error());
            if !retry {
                return Ok(reply);
            }
            if attempt >= self.cfg.retries {
                return Err(StoreError::Unavailable(if rate_limited {
                    format!("remote store: throttled ({status}), retry later")
                } else {
                    format!("remote store: {status}")
                }));
            }
            attempt += 1;
            let pause = retry_after.unwrap_or(wait);
            tracing::debug!(%status, ?pause, attempt, "remote store: retrying");
            tokio::time::sleep(pause).await;
            wait = wait.saturating_mul(2);
        }
    }

    /// `reply` when it is a success, else the error its status means.
    fn ok_or_map(&self, reply: Reply, key: Option<&Key>) -> Result<Reply> {
        if reply.status.is_success() {
            return Ok(reply);
        }
        let not_found = || match key {
            Some(k) => StoreError::NotFound(k.clone()),
            None => StoreError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "remote store: not found",
            )),
        };
        Err(match reply.status.as_u16() {
            404 => not_found(),
            409 | 412 => match key {
                Some(k) => StoreError::Changed(k.clone()),
                None => StoreError::Unavailable(format!("remote store: {}", reply.status)),
            },
            401 | 403 => StoreError::Io(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("remote store refused ({} {})", reply.status, reply.reason()),
            )),
            400 => StoreError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("remote store: bad request ({})", reply.reason()),
            )),
            _ => StoreError::Unavailable(format!("remote store: {}", reply.status)),
        })
    }

    /// Every file `q` matches in the drive, oldest first.
    async fn list(&self, q: &str) -> Result<Vec<FileMeta>> {
        let url = self.v3("files");
        let fields = format!("nextPageToken,files({FILE_FIELDS})");
        let mut out = Vec::new();
        let mut page: Option<String> = None;
        loop {
            let reply = self
                .call(Repeat::Read, |c| {
                    let mut r = c.get(&url).query(&[
                        ("q", q),
                        ("orderBy", "createdTime"),
                        ("pageSize", "100"),
                        ("fields", fields.as_str()),
                    ]);
                    if !self.is_my_drive() {
                        r = r.query(&[
                            ("corpora", "drive"),
                            ("driveId", self.cfg.drive_id.as_str()),
                            ("includeItemsFromAllDrives", "true"),
                            ("supportsAllDrives", "true"),
                        ]);
                    }
                    if let Some(p) = &page {
                        r = r.query(&[("pageToken", p.as_str())]);
                    }
                    r
                })
                .await?;
            let list: FileList = self.ok_or_map(reply, None)?.json()?;
            out.extend(list.files);
            match list.next_page_token {
                Some(t) if !t.is_empty() => page = Some(t),
                _ => break,
            }
        }
        // The order the store answers is by creation; ties by id, so every
        // caller picks the same file among equals.
        out.sort_by(|a, b| {
            a.created_time
                .cmp(&b.created_time)
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(out)
    }

    /// The file's metadata, `None` when it does not exist.
    async fn file_meta(&self, id: &str) -> Result<Option<FileMeta>> {
        let url = self.v3(&format!("files/{id}"));
        let reply = self
            .call(Repeat::Read, |c| {
                self.with_shared_drive_flags(c.get(&url).query(&[("fields", FILE_FIELDS)]))
            })
            .await?;
        if reply.status == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        Ok(Some(self.ok_or_map(reply, None)?.json()?))
    }

    /// The live file behind `file`: gone or trashed → `NotFound`, a native
    /// document → `Unsupported`.
    async fn live_file(&self, file: &RemoteRef) -> Result<FileMeta> {
        let meta = self
            .file_meta(&file.id)
            .await?
            .filter(|m| !m.trashed)
            .ok_or_else(|| StoreError::NotFound(file.key.clone()))?;
        if is_native(&meta.mime_type) || meta.mime_type == FOLDER_MIME {
            return Err(native_error(&file.key));
        }
        Ok(meta)
    }

    /// Create a file of media type `mime` at `path` (a multipart upload with
    /// a file id generated first, so a repeated request is recognised).
    async fn create_typed(&self, path: &Key, body: Bytes, mime: &str) -> Result<RemoteMeta> {
        self.check_halt()?;
        let (dirs, name) = split_path(path.path());
        if name.is_empty() {
            return Err(StoreError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "an empty remote path",
            )));
        }
        let parent = self
            .folder(&dirs, true)
            .await?
            .ok_or_else(|| StoreError::Unavailable("remote store: folder not made".to_owned()))?;
        if !self.files_named(&parent, name).await?.is_empty() {
            return Err(StoreError::Changed(path.clone()));
        }
        let ids_url = self.v3("files/generateIds");
        let reply = self
            .call(Repeat::Read, |c| {
                c.get(&ids_url)
                    .query(&[("count", "1"), ("space", "drive"), ("type", "files")])
            })
            .await?;
        let ids: Value = self.ok_or_map(reply, None)?.json()?;
        let id = ids
            .pointer("/ids/0")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                StoreError::Unavailable("remote store: no file id generated".to_owned())
            })?
            .to_owned();
        let boundary = format!("escurel-{}", &sha256_hex(id.as_bytes())[..16]);
        let metadata = json!({"id": id, "name": name, "parents": [parent], "mimeType": mime});
        let mut multipart = Vec::with_capacity(body.len() + 512);
        multipart.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{metadata}\r\n--{boundary}\r\nContent-Type: {mime}\r\n\r\n"
            )
            .as_bytes(),
        );
        multipart.extend_from_slice(&body);
        multipart.extend_from_slice(format!("\r\n--{boundary}--").as_bytes());
        let multipart = Bytes::from(multipart);
        let url = self.upload("v3", "files");
        let reply = self
            .call(Repeat::Write, |c| {
                self.with_shared_drive_flags(
                    c.post(&url)
                        .query(&[("uploadType", "multipart"), ("fields", FILE_FIELDS)])
                        .header(
                            reqwest::header::CONTENT_TYPE,
                            format!("multipart/related; boundary={boundary}"),
                        )
                        .body(multipart.clone()),
                )
            })
            .await?;
        let sha256 = sha256_hex(&body);
        let made: FileMeta = if reply.status == StatusCode::CONFLICT {
            // The id is taken: an earlier attempt of this very call landed.
            let found = self
                .file_meta(&id)
                .await?
                .ok_or_else(|| StoreError::Changed(path.clone()))?;
            if found.sha256_checksum.as_deref() != Some(sha256.as_str()) {
                return Err(StoreError::Changed(path.clone()));
            }
            found
        } else {
            self.ok_or_map(reply, Some(path))?.json()?
        };
        let file = RemoteRef {
            key: path.clone(),
            id: made.id.clone(),
        };
        let version = made.head_revision_id.clone().ok_or_else(|| {
            StoreError::Unavailable("remote store: no version in the reply".to_owned())
        })?;
        self.remember_hash(&file.id, &version, &sha256);
        self.settle_duplicate(path, &parent, &made.id).await?;
        Ok(RemoteMeta {
            file,
            version,
            sha256,
            size: parse_size(made.size.as_deref()),
            editor: self.our_editor(),
        })
    }

    fn base_folder_id(&self) -> &str {
        let trimmed = self.cfg.folder_id.trim();
        if !trimmed.is_empty() {
            trimmed
        } else if self.is_my_drive() {
            "root"
        } else {
            &self.cfg.drive_id
        }
    }

    /// Resolve or create a `/`-separated folder path under My Drive `"root"` or
    /// the configured base folder (`DriveConfig::folder_id`), returning the leaf
    /// folder's opaque Drive ID.
    ///
    /// Note on `drive.file` scope: when authenticated with the narrow
    /// `https://www.googleapis.com/auth/drive.file` scope, Google Drive only
    /// makes folders created by (or explicitly opened with) this app visible to
    /// `files.list`. Existing segments created by this app are reused; missing
    /// or non-visible segments are created as app-owned folders (whereas full
    /// `drive` scope can resolve pre-existing user-created folders).
    ///
    /// # Errors
    ///
    /// Returns `InvalidInput` if `path` contains `.` or `..` segments, or a
    /// store error if Google Drive cannot be read or written.
    pub async fn resolve_or_create_folder_path(&self, path: &str) -> Result<String> {
        let mut dirs = Vec::new();
        for seg in path.split('/').filter(|d| !d.is_empty()) {
            if seg == "." || seg == ".." || seg.contains('\0') {
                return Err(StoreError::Io(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    format!("invalid Drive folder path segment {seg:?}"),
                )));
            }
            dirs.push(seg);
        }
        self.folder(&dirs, true)
            .await?
            .ok_or_else(|| StoreError::Unavailable("remote store: folder not made".to_owned()))
    }

    /// The id of the folder at `path` (`/`-separated) below the configured
    /// folder, made when missing. For an operator or a test that needs a
    /// fresh folder to mirror into.
    ///
    /// # Errors
    ///
    /// The drive cannot be read or written.
    pub async fn ensure_folder(&self, path: &str) -> Result<String> {
        self.resolve_or_create_folder_path(path).await
    }

    /// The id of the folder at `dirs` below the mirrored folder; created
    /// when `create` (else `None` when missing).
    async fn folder(&self, dirs: &[&str], create: bool) -> Result<Option<String>> {
        let mut parent = self.base_folder_id().to_owned();
        let mut path = String::new();
        for dir in dirs {
            if !path.is_empty() {
                path.push('/');
            }
            path.push_str(dir);
            if let Some(id) = self.folders.lock().unwrap().get(&path).cloned() {
                parent = id;
                continue;
            }
            let q = format!(
                "{} in parents and name = {} and mimeType = '{FOLDER_MIME}' and trashed = false",
                quote(&parent),
                quote(dir)
            );
            let id = match self.list(&q).await?.into_iter().next() {
                Some(f) => f.id,
                None if create => {
                    let url = self.v3("files");
                    let body = json!({"name": dir, "parents": [parent], "mimeType": FOLDER_MIME});
                    let reply = self
                        .call(Repeat::Write, |c| {
                            self.with_shared_drive_flags(
                                c.post(&url).query(&[("fields", "id")]).json(&body),
                            )
                        })
                        .await?;
                    let made: FileMeta = self.ok_or_map(reply, None)?.json()?;
                    made.id
                }
                None => return Ok(None),
            };
            self.folders
                .lock()
                .unwrap()
                .insert(path.clone(), id.clone());
            parent = id;
        }
        Ok(Some(parent))
    }

    /// The mirrored files named `name` in folder `parent`, oldest first.
    async fn files_named(&self, parent: &str, name: &str) -> Result<Vec<FileMeta>> {
        let q = format!(
            "{} in parents and name = {} and trashed = false",
            quote(parent),
            quote(name)
        );
        Ok(self
            .list(&q)
            .await?
            .into_iter()
            .filter(|f| f.mime_type != FOLDER_MIME && !is_native(&f.mime_type))
            .collect())
    }

    /// The address of a drive member, by `permissionId`.
    async fn member_address(&self, permission_id: &str) -> Option<String> {
        let mut members = self.members.lock().await;
        if let Some(a) = members.by_permission.get(permission_id) {
            return Some(a.clone());
        }
        if members
            .fetched
            .is_some_and(|t| t.elapsed() < self.cfg.member_refresh)
        {
            return None;
        }
        match self.fetch_members().await {
            Ok(by_permission) => {
                members.by_permission = by_permission;
                members.fetched = Some(Instant::now());
            }
            Err(e) => {
                tracing::warn!(error = %e, "remote store: the drive's member list cannot be read; the version counts as one without author");
                return None;
            }
        }
        members.by_permission.get(permission_id).cloned()
    }

    async fn fetch_members(&self) -> Result<HashMap<String, String>> {
        if self.is_my_drive() {
            return Ok(HashMap::new());
        }
        let url = self.v3(&format!("files/{}/permissions", self.cfg.drive_id));
        let mut out = HashMap::new();
        let mut page: Option<String> = None;
        loop {
            let reply = self
                .call(Repeat::Read, |c| {
                    let mut r = c.get(&url).query(&[
                        ("supportsAllDrives", "true"),
                        ("pageSize", "100"),
                        (
                            "fields",
                            "nextPageToken,permissions(id,type,emailAddress,deleted)",
                        ),
                    ]);
                    if let Some(p) = &page {
                        r = r.query(&[("pageToken", p.as_str())]);
                    }
                    r
                })
                .await?;
            let list: PermissionList = self.ok_or_map(reply, None)?.json()?;
            for p in list.permissions {
                if let Some(address) = p.email_address.filter(|a| !a.is_empty() && !p.deleted) {
                    out.insert(p.id, address);
                }
            }
            match list.next_page_token {
                Some(t) if !t.is_empty() => page = Some(t),
                _ => break,
            }
        }
        Ok(out)
    }

    /// The canonical identity of a revision's author, if it names one the
    /// drive knows.
    async fn editor(&self, user: Option<&User>) -> Option<String> {
        if self.cfg.identity_namespace.is_empty() {
            return None;
        }
        let user = user?;
        let address = match user.email_address.as_deref().filter(|a| !a.is_empty()) {
            Some(a) => a.to_owned(),
            None => {
                let pid = user.permission_id.as_deref().filter(|p| !p.is_empty())?;
                self.member_address(pid).await?
            }
        };
        Some(format!(
            "{}:{}",
            self.cfg.identity_namespace,
            address.trim().to_lowercase()
        ))
    }

    fn cached_hash(&self, file_id: &str, rev: &str) -> Option<String> {
        self.hashes
            .lock()
            .unwrap()
            .get(&(file_id.to_owned(), rev.to_owned()))
            .cloned()
    }

    fn remember_hash(&self, file_id: &str, rev: &str, sha: &str) {
        self.hashes
            .lock()
            .unwrap()
            .insert((file_id.to_owned(), rev.to_owned()), sha.to_owned());
    }

    /// One revision's bytes.
    async fn revision_body(&self, file: &RemoteRef, rev: &str) -> Result<Bytes> {
        let url = self.v3(&format!("files/{}/revisions/{rev}", file.id));
        let max_bytes = usize::try_from(self.cfg.max_hash_bytes)
            .unwrap_or(MAX_MEDIA_DOWNLOAD_BYTES)
            .max(MAX_MEDIA_DOWNLOAD_BYTES);
        let reply = self
            .call_limited(Repeat::Read, max_bytes, |c| {
                c.get(&url).query(&[("alt", "media")])
            })
            .await?;
        let body = self.ok_or_map(reply, Some(&file.key))?.body;
        self.remember_hash(&file.id, rev, &sha256_hex(&body));
        Ok(body)
    }

    /// One revision's metadata.
    async fn revision(&self, file: &RemoteRef, rev: &str) -> Result<Revision> {
        let url = self.v3(&format!("files/{}/revisions/{rev}", file.id));
        let reply = self
            .call(Repeat::Read, |c| {
                c.get(&url).query(&[("fields", REVISION_FIELDS)])
            })
            .await?;
        self.ok_or_map(reply, Some(&file.key))?.json()
    }

    /// The revision's SHA-256: cached, or read and hashed when it is not too
    /// large; empty otherwise (it never equals a real hash).
    async fn revision_hash(
        &self,
        file: &RemoteRef,
        rev: &str,
        size: Option<u64>,
    ) -> Result<String> {
        if let Some(h) = self.cached_hash(&file.id, rev) {
            return Ok(h);
        }
        if size.is_none_or(|s| s > self.cfg.max_hash_bytes) {
            return Ok(String::new());
        }
        let body = self.revision_body(file, rev).await?;
        Ok(sha256_hex(&body))
    }

    async fn meta_of(&self, file: &RemoteRef, rev: &Revision) -> Result<RemoteMeta> {
        let size = parse_size(rev.size.as_deref());
        Ok(RemoteMeta {
            file: file.clone(),
            version: rev.id.clone(),
            sha256: self.revision_hash(file, &rev.id, size).await?,
            size,
            editor: self.editor(rev.last_modifying_user.as_ref()).await,
        })
    }

    /// The head version of the live file `meta`.
    async fn head_of(&self, file: &RemoteRef, meta: &FileMeta) -> Result<RemoteMeta> {
        let head = meta
            .head_revision_id
            .clone()
            .ok_or_else(|| native_error(&file.key))?;
        if let Some(sha) = meta.sha256_checksum.as_deref().filter(|s| !s.is_empty()) {
            self.remember_hash(&file.id, &head, &sha.to_ascii_lowercase());
        }
        let rev = self.revision(file, &head).await?;
        let mut out = self.meta_of(file, &rev).await?;
        if out.size.is_none() {
            out.size = parse_size(meta.size.as_deref());
        }
        Ok(out)
    }

    /// The v2 view of a live file.
    async fn v2_file(&self, file: &RemoteRef) -> Result<V2File> {
        let url = self.v2(&format!("files/{}", file.id));
        let reply = self
            .call(Repeat::Read, |c| {
                self.with_shared_drive_flags(
                    c.get(&url)
                        .query(&[("fields", "etag,headRevisionId,mimeType,labels/trashed")]),
                )
            })
            .await?;
        let v: V2File = self.ok_or_map(reply, Some(&file.key))?.json()?;
        if v.labels.trashed {
            return Err(StoreError::NotFound(file.key.clone()));
        }
        if is_native(&v.mime_type) || v.mime_type == FOLDER_MIME {
            return Err(native_error(&file.key));
        }
        Ok(v)
    }

    /// The v2 view, refused as changed unless the head is `expected`.
    async fn v2_at(&self, file: &RemoteRef, expected: &RemoteVersion) -> Result<V2File> {
        let v = self.v2_file(file).await?;
        if v.head_revision_id.as_deref() != Some(expected.as_str()) {
            return Err(StoreError::Changed(file.key.clone()));
        }
        Ok(v)
    }

    /// After our replace landed as `ours`: is the version right before it the
    /// expected one? Other versions there mean the precondition was not
    /// honoured: writes stop, and the call answers [`StoreError::Slipped`]
    /// with those versions, so that the caller records them as a direct
    /// edit (their bytes are in the history).
    async fn check_after_replace(
        &self,
        file: &RemoteRef,
        expected: &RemoteVersion,
        ours: RemoteMeta,
    ) -> Result<RemoteMeta> {
        let revs = match self.revision_list(file).await {
            Ok(revs) => revs,
            Err(e) => {
                tracing::warn!(file_id = %file.id, error = %e, "remote store: the versions after a write cannot be read; not checked (the sync job checks the version set again)");
                return Ok(ours);
            }
        };
        let Some(pos) = revs.iter().position(|r| r.id == ours.version) else {
            // The list trails the head: nothing to compare yet. A version
            // that slipped in shows up for the sync job's check.
            return Ok(ours);
        };
        let Some(before) = pos.checked_sub(1).map(|i| &revs[i]) else {
            return Ok(ours);
        };
        if &before.id == expected {
            return Ok(ours);
        }
        let start = revs.iter().position(|r| &r.id == expected);
        let slipped_revs: Vec<&Revision> = match start {
            Some(s) if s < pos => revs[s + 1..pos].iter().collect(),
            _ => vec![before],
        };
        let ids: Vec<&str> = slipped_revs.iter().map(|r| r.id.as_str()).collect();
        let why = format!(
            "an unexplained version ({ids:?}) of file {} lies between the expected version \
             {expected} and our write {}: the store did not honour the precondition",
            file.id, ours.version
        );
        tracing::error!(file_id = %file.id, expected = %expected, ours = %ours.version, slipped = ?ids, "remote store: a version slipped in before our write; remote writes are stopped");
        *self.halted.lock().unwrap() = Some(why);
        let mut slipped = Vec::with_capacity(slipped_revs.len());
        for r in slipped_revs {
            match self.meta_of(file, r).await {
                Ok(m) => slipped.push(m),
                Err(e) => {
                    tracing::warn!(file_id = %file.id, version = %r.id, error = %e, "remote store: a slipped version cannot be read; reported without its hash");
                    slipped.push(RemoteMeta {
                        file: file.clone(),
                        version: r.id.clone(),
                        sha256: String::new(),
                        size: parse_size(r.size.as_deref()),
                        editor: None,
                    });
                }
            }
        }
        Err(StoreError::Slipped {
            key: file.key.clone(),
            ours: Box::new(ours),
            slipped,
        })
    }

    /// The path of `meta` relative to the mirrored folder, `None` when it is
    /// not below it (or in the trash).
    async fn path_of(&self, meta: &FileMeta) -> Result<Option<String>> {
        if meta.trashed {
            return Ok(None);
        }
        let mut parts = vec![meta.name.clone()];
        let mut parent = meta.parents.first().cloned();
        for _ in 0..64 {
            let Some(p) = parent else {
                return Ok(None);
            };
            let resolved = self.resolved_folder_id.lock().unwrap().clone();
            if p == self.cfg.folder_id || resolved.as_deref() == Some(p.as_str()) {
                parts.reverse();
                return Ok(Some(parts.join("/")));
            }
            if !self.is_my_drive() && p == self.cfg.drive_id {
                return Ok(None);
            }
            let known = self.folder_names.lock().unwrap().get(&p).cloned();
            let (name, up) = match known {
                Some(k) => k,
                None => {
                    let Some(f) = self.file_meta(&p).await? else {
                        return Ok(None);
                    };
                    if f.trashed {
                        return Ok(None);
                    }
                    let k = (f.name.clone(), f.parents.first().cloned());
                    self.folder_names
                        .lock()
                        .unwrap()
                        .insert(p.clone(), k.clone());
                    k
                }
            };
            parts.push(name);
            parent = up;
        }
        Ok(None)
    }

    /// A [`RemoteEntry`] for `meta`.
    async fn entry_of(&self, meta: &FileMeta) -> Result<RemoteEntry> {
        Ok(RemoteEntry {
            id: meta.id.clone(),
            path: self.path_of(meta).await?,
            kind: entry_kind(&meta.mime_type),
        })
    }

    async fn revision_list(&self, file: &RemoteRef) -> Result<Vec<Revision>> {
        let url = self.v3(&format!("files/{}/revisions", file.id));
        let fields = format!("nextPageToken,revisions({REVISION_FIELDS})");
        let mut out = Vec::new();
        let mut page: Option<String> = None;
        loop {
            let reply = self
                .call(Repeat::Read, |c| {
                    let mut r = c
                        .get(&url)
                        .query(&[("pageSize", "1000"), ("fields", fields.as_str())]);
                    if let Some(p) = &page {
                        r = r.query(&[("pageToken", p.as_str())]);
                    }
                    r
                })
                .await?;
            let list: RevisionList = self.ok_or_map(reply, Some(&file.key))?.json()?;
            out.extend(list.revisions);
            match list.next_page_token {
                Some(t) if !t.is_empty() => page = Some(t),
                _ => break,
            }
        }
        Ok(out)
    }

    /// Our create of `name` in `parent` landed as `made`; if an older file of
    /// the same name exists (a person's, made at the same time), ours goes to
    /// the trash and the create counts as refused.
    async fn settle_duplicate(&self, path: &Key, parent: &str, made: &str) -> Result<()> {
        let (_, name) = split_path(path.path());
        let same = self.files_named(parent, name).await?;
        match same.first() {
            Some(oldest) if oldest.id != made => {
                tracing::warn!(remote_path = %path.path(), ours = made, theirs = %oldest.id, "remote store: a file of the same name was made at the same time; ours goes to the trash");
                let url = self.v3(&format!("files/{made}"));
                let reply = self
                    .call(Repeat::Write, |c| {
                        self.with_shared_drive_flags(
                            c.patch(&url)
                                .query(&[("fields", "id")])
                                .json(&json!({"trashed": true})),
                        )
                    })
                    .await?;
                self.ok_or_map(reply, Some(path))?;
                Err(StoreError::Changed(path.clone()))
            }
            _ => Ok(()),
        }
    }
}

#[async_trait]
impl RemoteStore for DriveStore {
    fn backend(&self) -> &'static str {
        "drive"
    }

    async fn stat(&self, path: &Key) -> Result<Option<RemoteMeta>> {
        let (dirs, name) = split_path(path.path());
        let Some(parent) = self.folder(&dirs, false).await? else {
            return Ok(None);
        };
        let files = self.files_named(&parent, name).await?;
        let Some(first) = files.first() else {
            return Ok(None);
        };
        if files.len() > 1 {
            tracing::warn!(remote_path = %path.path(), count = files.len(), "remote store: several files of the same name; the oldest counts");
        }
        let file = RemoteRef {
            key: path.clone(),
            id: first.id.clone(),
        };
        self.head_of(&file, first).await.map(Some)
    }

    async fn create(&self, path: &Key, body: Bytes) -> Result<RemoteMeta> {
        self.create_typed(path, body, FILE_MIME).await
    }

    async fn create_file(&self, path: &Key, body: Bytes, content_type: &str) -> Result<RemoteMeta> {
        self.create_typed(path, body, &media_type(content_type))
            .await
    }

    async fn replace(
        &self,
        file: &RemoteRef,
        body: Bytes,
        expected: &RemoteVersion,
    ) -> Result<RemoteMeta> {
        self.check_halt()?;
        let url = self.upload("v2", &format!("files/{}", file.id));
        let sha256 = sha256_hex(&body);
        // A 412 with the head unchanged is a metadata change: try again.
        for _ in 0..3 {
            let v = self.v2_at(file, expected).await?;
            let reply = self
                .call(Repeat::Write, |c| {
                    self.with_shared_drive_flags(
                        c.put(&url)
                            .query(&[
                                ("uploadType", "media"),
                                ("fields", "etag,headRevisionId,fileSize"),
                            ])
                            .header(reqwest::header::IF_MATCH, v.etag.as_str())
                            .header(reqwest::header::CONTENT_TYPE, FILE_MIME)
                            .body(body.clone()),
                    )
                })
                .await?;
            if reply.status == StatusCode::PRECONDITION_FAILED {
                continue;
            }
            let written: V2Written = self.ok_or_map(reply, Some(&file.key))?.json()?;
            let ours = written.head_revision_id.ok_or_else(|| {
                StoreError::Unavailable("remote store: no version in the reply".to_owned())
            })?;
            self.remember_hash(&file.id, &ours, &sha256);
            let ours = RemoteMeta {
                file: file.clone(),
                version: ours,
                sha256,
                size: parse_size(written.file_size.as_deref()),
                editor: self.our_editor(),
            };
            return self.check_after_replace(file, expected, ours).await;
        }
        // The etag kept moving although the head did not: answer changed,
        // nothing was written.
        Err(StoreError::Changed(file.key.clone()))
    }

    async fn read(&self, file: &RemoteRef) -> Result<RemoteFile> {
        let meta = self.live_file(file).await?;
        let head = self.head_of(file, &meta).await?;
        let body = self.revision_body(file, &head.version).await?;
        let sha256 = sha256_hex(&body);
        Ok(RemoteFile {
            meta: RemoteMeta { sha256, ..head },
            body,
        })
    }

    async fn versions(&self, file: &RemoteRef) -> Result<Vec<RemoteMeta>> {
        let meta = self.live_file(file).await?;
        let head = meta.head_revision_id.clone();
        if let (Some(h), Some(sha)) = (&head, meta.sha256_checksum.as_deref()) {
            self.remember_hash(&file.id, h, &sha.to_ascii_lowercase());
        }
        let mut revs = self.revision_list(file).await?;
        if let Some(h) = &head {
            match revs.iter().position(|r| &r.id == h) {
                Some(i) if i + 1 == revs.len() => {}
                Some(i) => {
                    let r = revs.remove(i);
                    revs.push(r);
                }
                None => revs.push(self.revision(file, h).await?),
            }
        }
        let mut out = Vec::with_capacity(revs.len());
        for r in &revs {
            out.push(self.meta_of(file, r).await?);
        }
        Ok(out)
    }

    async fn read_version(&self, file: &RemoteRef, version: &RemoteVersion) -> Result<Bytes> {
        self.revision_body(file, version).await
    }

    async fn delete(&self, file: &RemoteRef, expected: &RemoteVersion) -> Result<()> {
        self.check_halt()?;
        let url = self.v2(&format!("files/{}/trash", file.id));
        for _ in 0..3 {
            let v = self.v2_at(file, expected).await?;
            let reply = self
                .call(Repeat::Write, |c| {
                    self.with_shared_drive_flags(
                        c.post(&url)
                            .query(&[("fields", "id")])
                            .header(reqwest::header::IF_MATCH, v.etag.as_str())
                            // No body, but a length: the service answers
                            // `411 Length Required` to a POST without one.
                            .header(reqwest::header::CONTENT_LENGTH, "0"),
                    )
                })
                .await?;
            if reply.status == StatusCode::PRECONDITION_FAILED {
                continue;
            }
            self.ok_or_map(reply, Some(&file.key))?;
            return Ok(());
        }
        Err(StoreError::Changed(file.key.clone()))
    }

    fn target(&self) -> String {
        if self.is_my_drive() {
            format!("drive:me/{}", self.cfg.folder_id)
        } else {
            format!("drive:{}/{}", self.cfg.drive_id, self.cfg.folder_id)
        }
    }

    async fn change_token(&self) -> Result<String> {
        let url = self.v3("changes/startPageToken");
        let reply = self
            .call(Repeat::Read, |c| {
                let r = c.get(&url);
                if self.is_my_drive() {
                    r
                } else {
                    r.query(&[
                        ("driveId", self.cfg.drive_id.as_str()),
                        ("supportsAllDrives", "true"),
                    ])
                }
            })
            .await?;
        let v: Value = self.ok_or_map(reply, None)?.json()?;
        v.get("startPageToken")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| StoreError::Unavailable("remote store: no change token".to_owned()))
    }

    /// The drive's change feed (`changes` with `driveId`), all pages; a
    /// token the API no longer knows (400, 404 or 410) has expired.
    async fn changes(&self, token: &str) -> Result<ChangesSince> {
        let url = self.v3("changes");
        let fields =
            format!("nextPageToken,newStartPageToken,changes(fileId,removed,file({FILE_FIELDS}))");
        let mut entries = Vec::new();
        let mut page = token.to_owned();
        loop {
            let reply = self
                .call(Repeat::Read, |c| {
                    let mut r = c.get(&url).query(&[
                        ("pageToken", page.as_str()),
                        ("includeRemoved", "true"),
                        ("pageSize", "1000"),
                        ("fields", fields.as_str()),
                    ]);
                    if !self.is_my_drive() {
                        r = r.query(&[
                            ("driveId", self.cfg.drive_id.as_str()),
                            ("includeItemsFromAllDrives", "true"),
                            ("supportsAllDrives", "true"),
                        ]);
                    }
                    r
                })
                .await?;
            if matches!(reply.status.as_u16(), 400 | 404 | 410) {
                tracing::info!(status = %reply.status, "remote store: the change token has expired; a full listing follows");
                return Ok(ChangesSince::Expired);
            }
            let list: ChangeList = self.ok_or_map(reply, None)?.json()?;
            for c in list.changes {
                let entry = match (c.file, c.file_id) {
                    (Some(f), _) if !c.removed => {
                        if f.mime_type == FOLDER_MIME {
                            // A renamed or moved folder: forget what is known
                            // of it, the files below it are looked up again.
                            self.folder_names.lock().unwrap().remove(&f.id);
                            self.folders.lock().unwrap().clear();
                        }
                        self.entry_of(&f).await?
                    }
                    (Some(f), _) => RemoteEntry {
                        id: f.id,
                        path: None,
                        kind: entry_kind(&f.mime_type),
                    },
                    (None, Some(id)) => RemoteEntry {
                        id,
                        path: None,
                        kind: EntryKind::File,
                    },
                    (None, None) => continue,
                };
                entries.push(entry);
            }
            match (list.next_page_token, list.new_start_page_token) {
                (Some(next), _) if !next.is_empty() => page = next,
                (_, Some(start)) if !start.is_empty() => {
                    return Ok(ChangesSince::Changes(Changes {
                        entries,
                        token: start,
                    }));
                }
                _ => {
                    return Err(StoreError::Unavailable(
                        "remote store: the change feed ended without a token".to_owned(),
                    ));
                }
            }
        }
    }

    async fn list_folder(&self) -> Result<Vec<RemoteEntry>> {
        let mut out = Vec::new();
        let mut queue = vec![(self.cfg.folder_id.clone(), String::new())];
        while let Some((folder, prefix)) = queue.pop() {
            for child in self.list_children(&folder).await? {
                let path = if prefix.is_empty() {
                    child.name.clone()
                } else {
                    format!("{prefix}/{}", child.name)
                };
                match child.kind {
                    EntryKind::Folder => {
                        self.folder_names
                            .lock()
                            .unwrap()
                            .insert(child.id.clone(), (child.name.clone(), Some(folder.clone())));
                        queue.push((child.id, path));
                    }
                    kind => out.push(RemoteEntry {
                        id: child.id,
                        path: Some(path),
                        kind,
                    }),
                }
            }
        }
        Ok(out)
    }

    async fn lookup(&self, id: &str) -> Result<Option<RemoteEntry>> {
        match self.file_meta(id).await? {
            Some(meta) if !meta.trashed => Ok(Some(self.entry_of(&meta).await?)),
            _ => Ok(None),
        }
    }

    /// A move and rename by id (`addParents` / `removeParents` and the name
    /// in one update): the file keeps its id and its revisions.
    async fn rename(&self, file: &RemoteRef, to: &Key) -> Result<()> {
        self.check_halt()?;
        let (dirs, name) = split_path(to.path());
        let parent = self
            .folder(&dirs, true)
            .await?
            .ok_or_else(|| StoreError::Unavailable("remote store: folder not made".to_owned()))?;
        if self
            .files_named(&parent, name)
            .await?
            .iter()
            .any(|f| f.id != file.id)
        {
            return Err(StoreError::Changed(to.clone()));
        }
        let meta = self.live_file(file).await?;
        let old: Vec<String> = meta.parents.clone();
        let url = self.v3(&format!("files/{}", file.id));
        let remove = old.join(",");
        let reply = self
            .call(Repeat::Write, |c| {
                let mut r = self.with_shared_drive_flags(
                    c.patch(&url)
                        .query(&[("fields", "id"), ("addParents", parent.as_str())]),
                );
                if !remove.is_empty() && old.iter().all(|p| p != &parent) {
                    r = r.query(&[("removeParents", remove.as_str())]);
                }
                r.json(&json!({"name": name}))
            })
            .await?;
        self.ok_or_map(reply, Some(&file.key))?;
        Ok(())
    }

    fn halted(&self) -> Option<String> {
        self.halted.lock().unwrap().clone()
    }

    fn halt(&self, why: String) {
        tracing::error!(reason = %why, "remote store: writes stopped");
        *self.halted.lock().unwrap() = Some(why);
    }

    fn clear_halt(&self) -> bool {
        match self.halted.lock().unwrap().take() {
            Some(why) => {
                tracing::warn!(reason = %why, "remote store: writes resumed by an operator");
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_quoted_for_queries() {
        assert_eq!(quote("a'b\\c"), "'a\\'b\\\\c'");
    }

    #[test]
    fn paths_split_into_folders_and_a_name() {
        assert_eq!(split_path("agent/a.md"), (vec!["agent"], "a.md"));
        assert_eq!(split_path("a.md"), (vec![], "a.md"));
    }

    #[test]
    fn native_documents_are_told_apart_from_folders() {
        assert!(is_native("application/vnd.google-apps.document"));
        assert!(!is_native(FOLDER_MIME));
        assert!(!is_native("text/markdown"));
        assert_eq!(media_type("application/PDF; x=y"), "application/pdf");
        assert_eq!(media_type("bad\r\ntype"), "application/octet-stream");
        assert_eq!(media_type(""), "application/octet-stream");
        assert_eq!(
            media_type("application/vnd.google-apps.document"),
            "application/octet-stream"
        );
    }
}
