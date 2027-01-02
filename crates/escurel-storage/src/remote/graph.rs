//! A [`RemoteStore`] for a document library reached through Microsoft Graph
//! (feature `graph-store`).
//!
//! The client signs in as an app with a certificate ([`GraphCredentials`])
//! and works in one folder of one drive ([`GraphStoreConfig`]). A
//! [`Key`]'s path maps to `<folder>/<path>` in that drive.
//!
//! # How the trait maps to Graph
//!
//! Measured against a real library (a spike with contended writes), not
//! taken from the documentation alone:
//!
//! * **Versions.** [`RemoteVersion`] is Graph's version id of the file
//!   (`"3.0"`), the id `GET /items/{id}/versions` lists. Version ids only
//!   grow; a metadata edit in the library (a column, sometimes a rename) also
//!   adds a version, with the same bytes. A cTag or eTag is not a version: the
//!   version list does not carry them.
//! * **Conditional replace** is an upload session created with
//!   `If-Match: <cTag>` on the item, after the client checked that the newest
//!   version id is still the expected one. A simple `PUT …/content` with
//!   `If-Match` is **not** atomic (it let up to 11 % of stale writes through
//!   under contention) and is never used to replace; the upload session let
//!   none through in 510 contested rounds. A commit refused because the file
//!   changed after the session was created answers `404 itemNotFound`
//!   (sometimes 409 or 412): the client reads the item to tell *changed*
//!   from *gone*. A metadata-only version added between the version check and
//!   the session keeps the cTag, so the write goes through on top of it; no
//!   content is lost in that case.
//! * **Create** is an upload session by path with
//!   `@microsoft.graph.conflictBehavior: fail` (`409 nameAlreadyExists` when
//!   a file is there, also with other case); an empty body is created with a
//!   simple `PUT` with the same conflict behaviour (an upload session cannot
//!   carry zero bytes). Never `If-Match` by path: on a missing file that
//!   creates one.
//! * **Which version is ours.** After a create, the file's oldest version;
//!   after a replace, the one version that follows the expected one. When
//!   none or more than one follows (a metadata version can slip in between
//!   the check and the session, or someone saved right after us), the write
//!   is answered [`StoreError::Unavailable`], ambiguous, and the mirror
//!   resolves it from the versions.
//! * **SHA-256.** Graph reports only a `quickXorHash`, so a version's
//!   SHA-256 is computed from its bytes, once per (file id, version id) and
//!   cached (versions do not change). For our own write the client hashes
//!   what it sent when the store's `quickXorHash` and size show the bytes
//!   were kept (the store rewrites some file types). A version larger than
//!   [`GraphStoreConfig::max_read_bytes`] is not downloaded: its `sha256` is
//!   [`UNREAD_SHA256`], which equals no real hash.
//! * **Size**: the version's `size`; absent stays `None`, never `0`.
//! * **Editor**: the version's `lastModifiedBy.user.id` (the person's
//!   directory object id) as the canonical identity
//!   `<namespace>:<tenant id>:<object id>`, lowercase. A version without a
//!   user id has `editor: None`. **App-only writes, ours included, carry no
//!   user id** (only a display name), so the gateway's own versions come back
//!   with `editor: None`, which the mirror treats exactly like the configured
//!   service editor: nobody's edit, a version with no author. The
//!   `lastModifiedBy.application` of a listed version is not used: the list
//!   reports the newest version's application for every version.
//! * **Errors.** 412 and 409 → [`StoreError::Changed`]; 404 →
//!   [`StoreError::NotFound`] (or *changed*, see above); 429 and 503 are
//!   retried after their `Retry-After` within [`GraphStoreConfig::retry`],
//!   then [`StoreError::Unavailable`]; timeouts and connection errors →
//!   [`StoreError::Unavailable`]. A request that commits a write (the last
//!   chunk, a delete) is never repeated after an unclear answer.
//!
//! * **Change feed**: `delta` on the mirrored folder (by path); the token
//!   is the delta link's `token` parameter, `token=latest` the position now,
//!   a delta without a token the full listing. `410` (resync required) is an
//!   expired token. A path comes from the item's `parentReference.path`;
//!   a deleted item, or one no longer below the folder, has none.
//!   [`RemoteStore::rename`] is a `PATCH` of name and parent by id with
//!   conflict behaviour `fail`.
//!
//! [`mock`] (feature `graph-store-mock`) is an in-process server with the
//! same behaviour, for tests.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::device_oauth::DeviceOAuthTokenProvider;

use async_trait::async_trait;
use bytes::Bytes;
use reqwest::{Method, StatusCode};
use serde::Deserialize;

use super::{
    Changes, ChangesSince, EntryKind, RemoteEntry, RemoteFile, RemoteMeta, RemoteRef, RemoteStore,
    RemoteVersion, sha256_hex,
};
use crate::{Key, Result, RetryPolicy, StoreError};

mod auth;
#[cfg(feature = "graph-store-mock")]
pub mod mock;
mod quickxor;

pub use auth::GraphCredentials;
pub use quickxor::quick_xor_hash;

/// The `sha256` of a version that was not downloaded because it is larger
/// than [`GraphStoreConfig::max_read_bytes`]. Not a hex digest, so it equals
/// no content's hash.
pub const UNREAD_SHA256: &str = "unread:larger-than-limit";

/// The public Graph endpoint.
pub const DEFAULT_GRAPH_URL: &str = "https://graph.microsoft.com/v1.0";
/// The public sign-in authority; the token URL is
/// `<authority>/<tenant id>/oauth2/v2.0/token`.
pub const DEFAULT_LOGIN_URL: &str = "https://login.microsoftonline.com";

/// Upload chunk size: a multiple of 320 KiB, as upload sessions require.
const CHUNK: usize = 10 * 320 * 1024;
/// Maximum size of Graph JSON metadata/list/delta replies (16 MiB).
const MAX_GRAPH_JSON_BYTES: usize = 16 * 1024 * 1024;
/// Maximum size of Graph error bodies (1 MiB).
const MAX_GRAPH_ERROR_BYTES: usize = 1024 * 1024;

/// Where and how the client works.
#[derive(Debug, Clone)]
pub struct GraphStoreConfig {
    /// Graph base URL without a trailing slash ([`DEFAULT_GRAPH_URL`]).
    pub graph_url: String,
    /// Sign-in authority without a trailing slash ([`DEFAULT_LOGIN_URL`]).
    pub login_url: String,
    /// The app and its certificate.
    pub credentials: GraphCredentials,
    /// Optional OAuth 2.0 Device Code token provider (personal OneDrive or
    /// delegated M365 sync). When set, `credentials` is ignored.
    pub device_oauth: Option<Arc<DeviceOAuthTokenProvider>>,
    /// The drive (document library) id, or `"me"` for personal OneDrive.
    pub drive_id: String,
    /// The folder in the drive that holds the mirrored files, `/`-separated,
    /// without leading or trailing `/`. Empty: the drive's root.
    pub folder: String,
    /// The namespace of editor identities (`<namespace>:<tenant>:<oid>`).
    /// `None`: every version has `editor: None`.
    pub identity_namespace: Option<String>,
    /// A version above this size is not downloaded for hashing, and a read
    /// of more bytes than this fails.
    pub max_read_bytes: u64,
    /// Retries of throttled (429, 503) and failed idempotent requests.
    pub retry: RetryPolicy,
    /// Timeout of one HTTP request.
    pub request_timeout: Duration,
    /// Timeout of establishing a connection.
    pub connect_timeout: Duration,
}

impl GraphStoreConfig {
    /// The defaults around the required settings.
    #[must_use]
    pub fn new(credentials: GraphCredentials, drive_id: String, folder: String) -> Self {
        Self {
            graph_url: DEFAULT_GRAPH_URL.to_owned(),
            login_url: DEFAULT_LOGIN_URL.to_owned(),
            credentials,
            device_oauth: None,
            drive_id,
            folder,
            identity_namespace: None,
            max_read_bytes: 8 * 1024 * 1024,
            retry: Self::default_retry(),
            request_timeout: Duration::from_secs(30),
            connect_timeout: Duration::from_secs(10),
        }
    }

    /// Configure a Graph store authenticated via a [`DeviceOAuthTokenProvider`].
    #[must_use]
    pub fn with_device_oauth(
        provider: Arc<DeviceOAuthTokenProvider>,
        drive_id: impl Into<String>,
        folder: impl Into<String>,
    ) -> Self {
        Self {
            device_oauth: Some(provider),
            ..Self::new(GraphCredentials::default(), drive_id.into(), folder.into())
        }
    }

    /// Configure a personal / consumer OneDrive store (`/me/drive`)
    /// authenticated via a [`DeviceOAuthTokenProvider`].
    #[must_use]
    pub fn personal_onedrive(
        provider: Arc<DeviceOAuthTokenProvider>,
        folder: impl Into<String>,
    ) -> Self {
        Self::with_device_oauth(provider, "me", folder)
    }

    /// Short enough to answer within the mirror's 10 s per call.
    #[must_use]
    pub const fn default_retry() -> RetryPolicy {
        RetryPolicy {
            attempts: 4,
            initial_backoff: Duration::from_millis(250),
            max_backoff: Duration::from_secs(4),
            total: Duration::from_secs(8),
        }
    }
}

/// The Graph client. See the module documentation.
pub struct GraphStore {
    http: reqwest::Client,
    auth: auth::TokenSource,
    drive: String,
    /// The drive id alone, for [`RemoteStore::target`].
    drive_id: String,
    graph_origin: String,
    folder: Vec<String>,
    identity_namespace: Option<String>,
    max_read_bytes: u64,
    retry: RetryPolicy,
    /// SHA-256 by (file id, version id); `None` for a version not read
    /// because it is too large.
    hashes: Mutex<HashMap<(String, String), String>>,
    /// Files the change feed reported with and without
    /// `parentReference.path` (those without are read by id).
    delta_paths: [std::sync::atomic::AtomicUsize; 2],
}

/// Bounded cache; cleared when full (a version is cheap to hash again).
const HASH_CACHE_MAX: usize = 20_000;

impl std::fmt::Debug for GraphStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GraphStore")
            .field("drive", &self.drive)
            .field("folder", &self.folder)
            .finish_non_exhaustive()
    }
}

/// How a request may be repeated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Retry {
    /// Applies nothing, or nothing twice: repeat on throttling, 5xx and
    /// transport errors.
    Safe,
    /// May commit a write: repeat only on 429 (refused before processing).
    Commit,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    id: String,
    c_tag: Option<String>,
    e_tag: Option<String>,
    size: Option<u64>,
    file: Option<FileFacet>,
    folder: Option<serde_json::Value>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    parent_reference: Option<ParentReference>,
    #[serde(default)]
    deleted: Option<serde_json::Value>,
    #[serde(default)]
    package: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct ParentReference {
    #[serde(default)]
    path: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DeltaPage {
    #[serde(default)]
    value: Vec<Item>,
    #[serde(rename = "@odata.nextLink")]
    next_link: Option<String>,
    #[serde(rename = "@odata.deltaLink")]
    delta_link: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FileFacet {
    hashes: Option<Hashes>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Hashes {
    quick_xor_hash: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Version {
    id: String,
    size: Option<u64>,
    last_modified_by: Option<IdentitySet>,
}

#[derive(Debug, Clone, Deserialize)]
struct IdentitySet {
    user: Option<UserIdentity>,
}

#[derive(Debug, Clone, Deserialize)]
struct UserIdentity {
    id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct VersionPage {
    value: Vec<Version>,
    #[serde(rename = "@odata.nextLink")]
    next_link: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UploadSession {
    upload_url: String,
}

#[derive(Debug, Default, Deserialize)]
struct ErrorBody {
    error: Option<ErrorDetail>,
}

#[derive(Debug, Default, Deserialize)]
struct ErrorDetail {
    code: Option<String>,
}

/// A response kept for its status and body.
struct Reply {
    status: StatusCode,
    body: Bytes,
}

impl Reply {
    fn code(&self) -> String {
        serde_json::from_slice::<ErrorBody>(&self.body)
            .ok()
            .and_then(|b| b.error)
            .and_then(|e| e.code)
            .unwrap_or_default()
    }

    fn json<T: for<'de> Deserialize<'de>>(&self, what: &str) -> Result<T> {
        serde_json::from_slice(&self.body).map_err(|e| {
            StoreError::Io(std::io::Error::other(format!(
                "graph: unexpected {what} reply: {e}"
            )))
        })
    }

    fn describe(&self) -> String {
        let code = self.code();
        if code.is_empty() {
            self.status.to_string()
        } else {
            format!("{} {code}", self.status)
        }
    }
}

/// A short, secret-free description of a transport error.
pub(crate) fn transport_kind(e: &reqwest::Error) -> &'static str {
    if e.is_timeout() {
        "timed out"
    } else if e.is_connect() {
        "connection failed"
    } else if e.is_body() || e.is_decode() {
        "the reply broke off"
    } else {
        "request failed"
    }
}

/// Percent-encode one path segment.
fn enc(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for b in segment.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Undo percent-encoding in one path segment.
fn percent_decode(segment: &str) -> String {
    url::form_urlencoded::parse(format!("x={}", segment.replace('+', "%2B")).as_bytes())
        .next()
        .map_or_else(|| segment.to_owned(), |(_, v)| v.into_owned())
}

/// The `token` parameter of a delta link.
fn delta_token(link: &str) -> Option<String> {
    let parsed = url::Url::parse(link).ok()?;
    parsed
        .query_pairs()
        .find(|(k, _)| k == "token")
        .map(|(_, v)| v.into_owned())
}

fn other(msg: String) -> StoreError {
    StoreError::Io(std::io::Error::other(msg))
}

impl GraphStore {
    /// A client for `cfg`. Signs in lazily, on the first call.
    ///
    /// # Errors
    ///
    /// The HTTP client cannot be built, or a setting is empty.
    pub fn new(cfg: GraphStoreConfig) -> Result<Self> {
        let drive_id_trimmed = cfg.drive_id.trim();
        if drive_id_trimmed.is_empty() {
            return Err(other("graph: drive id is required".to_owned()));
        }
        let graph_url = cfg.graph_url.trim_end_matches('/').to_owned();
        super::secure_url(&graph_url)
            .map_err(|why| other(format!("graph: the Graph URL: {why}")))?;
        let graph_origin = url::Url::parse(&graph_url)
            .map(|u| u.origin().ascii_serialization())
            .map_err(|e| other(format!("graph: bad Graph URL: {e}")))?;
        let opts = escurel_net::OutboundClientOptions::from_effective_config(None)
            .map_err(|e| other(format!("graph: proxy config: {e}")))?
            .with_timeout(Some(cfg.request_timeout))
            .with_connect_timeout(cfg.connect_timeout);
        let http = escurel_net::build_outbound_client(Some(&graph_url), opts)
            .map_err(|e| other(format!("graph: HTTP client: {e}")))?;

        let auth = match cfg.device_oauth {
            Some(provider) => {
                auth::TokenSource::from_device_oauth(provider, cfg.credentials.tenant_id)
            }
            None => {
                let c = &cfg.credentials;
                if c.tenant_id.trim().is_empty() || c.client_id.trim().is_empty() {
                    return Err(other(
                        "graph: tenant id, client id and drive id are required".to_owned(),
                    ));
                }
                if !c.one_way_to_sign_in() {
                    return Err(other(
                        "graph: configure exactly one way to sign in: a certificate and its key, \
                         or a client secret file"
                            .to_owned(),
                    ));
                }
                super::secure_url(&cfg.login_url)
                    .map_err(|why| other(format!("graph: the login URL: {why}")))?;
                let token_url = format!(
                    "{}/{}/oauth2/v2.0/token",
                    cfg.login_url.trim_end_matches('/'),
                    enc(c.tenant_id.trim())
                );
                let scope = format!("{graph_origin}/.default");
                auth::TokenSource::new(http.clone(), token_url, scope, cfg.credentials)
            }
        };

        let (drive, drive_id) = if drive_id_trimmed.eq_ignore_ascii_case("me") {
            (format!("{graph_url}/me/drive"), "me".to_owned())
        } else {
            (
                format!("{graph_url}/drives/{}", enc(drive_id_trimmed)),
                drive_id_trimmed.to_owned(),
            )
        };

        Ok(Self {
            drive,
            drive_id,
            graph_origin,
            folder: cfg
                .folder
                .split('/')
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect(),
            identity_namespace: cfg
                .identity_namespace
                .map(|n| n.trim().to_ascii_lowercase())
                .filter(|n| !n.is_empty()),
            max_read_bytes: cfg.max_read_bytes,
            retry: cfg.retry,
            auth,
            http,
            hashes: Mutex::new(HashMap::new()),
            delta_paths: Default::default(),
        })
    }

    /// How many files the change feed reported with a parent path, and how
    /// many without one (read by id instead), since the client was made.
    /// For the live tests and diagnostics.
    #[must_use]
    pub fn delta_path_counts(&self) -> (usize, usize) {
        use std::sync::atomic::Ordering;
        (
            self.delta_paths[0].load(Ordering::Relaxed),
            self.delta_paths[1].load(Ordering::Relaxed),
        )
    }

    // ---- addressing -------------------------------------------------------

    fn segments(&self, path: &Key) -> Vec<String> {
        self.folder
            .iter()
            .cloned()
            .chain(path.path().split('/').map(str::to_owned))
            .collect()
    }

    fn by_path(&self, segments: &[String]) -> String {
        if segments.is_empty() {
            return format!("{}/root", self.drive);
        }
        let joined: Vec<String> = segments.iter().map(|s| enc(s)).collect();
        format!("{}/root:/{}:", self.drive, joined.join("/"))
    }

    fn item_url(&self, id: &str) -> String {
        format!("{}/items/{}", self.drive, enc(id))
    }

    // ---- HTTP -------------------------------------------------------------

    /// Send one request with retries per `retry`. `auth`: send the access
    /// token (not to upload URLs, which are pre-authorised). Answers every
    /// status except those retried away; transport errors and exhausted
    /// retries are [`StoreError::Unavailable`].
    async fn send(
        &self,
        method: Method,
        url: &str,
        auth: bool,
        retry: Retry,
        build: &(dyn Fn(reqwest::RequestBuilder) -> reqwest::RequestBuilder + Sync),
    ) -> Result<Reply> {
        let started = Instant::now();
        let mut attempt: u32 = 1;
        let mut reauthed = false;
        loop {
            let mut req = build(self.http.request(method.clone(), url));
            if auth {
                req = req.bearer_auth(self.auth.token().await?.expose());
            }
            let outcome = match req.send().await {
                Ok(resp) => {
                    let status = resp.status();
                    let retry_after = resp
                        .headers()
                        .get(reqwest::header::RETRY_AFTER)
                        .and_then(|v| v.to_str().ok())
                        .and_then(|v| v.trim().parse::<u64>().ok())
                        .map(Duration::from_secs);
                    match escurel_net::read_body_limited(resp, MAX_GRAPH_JSON_BYTES).await {
                        Ok(body) => Ok((
                            Reply {
                                status,
                                body: Bytes::from(body),
                            },
                            retry_after,
                        )),
                        Err(escurel_net::BodyReadError::TooLarge { limit, actual }) => {
                            return Err(StoreError::BlobTooLarge {
                                limit: limit as u64,
                                actual,
                            });
                        }
                        Err(escurel_net::BodyReadError::Transport(e)) => Err(transport_kind(&e)),
                        Err(_) => Err("the reply broke off"),
                    }
                }
                Err(e) => Err(transport_kind(&e)),
            };
            let (why, wait) = match outcome {
                Ok((reply, _)) if reply.status == StatusCode::UNAUTHORIZED && auth && !reauthed => {
                    // An expired or revoked token: sign in again once.
                    self.auth.invalidate().await;
                    reauthed = true;
                    continue;
                }
                Ok((reply, retry_after)) => {
                    let s = reply.status.as_u16();
                    let throttled = s == 429 || (s == 503 && retry == Retry::Safe);
                    let transient = retry == Retry::Safe && matches!(s, 500 | 502 | 503 | 504);
                    if !(throttled || transient) {
                        return Ok(reply);
                    }
                    let why = if s == 429 || s == 503 {
                        format!("throttled ({})", reply.describe())
                    } else {
                        format!("server error ({})", reply.describe())
                    };
                    (why, retry_after)
                }
                Err(kind) => {
                    if retry == Retry::Commit {
                        return Err(StoreError::Unavailable(format!(
                            "graph: {method} {kind}; the write may have been applied"
                        )));
                    }
                    (kind.to_owned(), None)
                }
            };
            let backoff = wait.unwrap_or_else(|| {
                let exp = attempt.saturating_sub(1).min(16);
                self.retry
                    .initial_backoff
                    .saturating_mul(1u32 << exp)
                    .min(self.retry.max_backoff)
            });
            let elapsed = started.elapsed();
            if attempt >= self.retry.attempts
                || backoff > self.retry.max_backoff
                || elapsed + backoff > self.retry.total
            {
                let after =
                    wait.map_or(String::new(), |w| format!(", retry after {}s", w.as_secs()));
                return Err(StoreError::Unavailable(format!(
                    "graph: {why} after {attempt} attempt(s){after}"
                )));
            }
            tracing::debug!(attempt, wait_ms = backoff.as_millis() as u64, reason = %why, "graph: retrying");
            tokio::time::sleep(backoff).await;
            attempt += 1;
        }
    }

    async fn get(&self, url: &str) -> Result<Reply> {
        self.send(Method::GET, url, true, Retry::Safe, &|r| r).await
    }

    /// Download `url` (handling Graph's single-hop `302` to a pre-authenticated
    /// content URL without forwarding the bearer token), at most `limit` bytes
    /// (more is [`StoreError::BlobTooLarge`]). `Ok(Err(reply))`: the store
    /// answered a status that is not retried.
    async fn download(&self, url: &str, limit: u64) -> Result<std::result::Result<Bytes, Reply>> {
        let started = Instant::now();
        let mut attempt: u32 = 1;
        let limit_usize = usize::try_from(limit).unwrap_or(usize::MAX);
        loop {
            let token = self.auth.token().await?;
            let sent = self.http.get(url).bearer_auth(token.expose()).send().await;
            let resp = match sent {
                Ok(resp) if resp.status().is_redirection() => {
                    let status = resp.status();
                    let Some(location) = resp
                        .headers()
                        .get(reqwest::header::LOCATION)
                        .and_then(|v| v.to_str().ok())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                    else {
                        return Ok(Err(Reply {
                            status,
                            body: Bytes::new(),
                        }));
                    };
                    // Validate redirect target (https or loopback in tests) and
                    // follow WITHOUT sending `Authorization` to the CDN host.
                    super::secure_url(&location).map_err(|why| {
                        other(format!("graph: the content download redirect URL: {why}"))
                    })?;
                    self.http.get(&location).send().await
                }
                other_resp => other_resp,
            };
            let why = match resp {
                Ok(resp) => {
                    let status = resp.status();
                    if status.is_redirection() {
                        return Err(other(
                            "graph: content download redirected more than once".to_owned(),
                        ));
                    }
                    if status.is_success() {
                        match escurel_net::read_body_limited(resp, limit_usize).await {
                            Ok(buf) => return Ok(Ok(Bytes::from(buf))),
                            Err(escurel_net::BodyReadError::TooLarge { limit, actual }) => {
                                return Err(StoreError::BlobTooLarge {
                                    limit: limit as u64,
                                    actual,
                                });
                            }
                            Err(escurel_net::BodyReadError::Transport(e)) => {
                                transport_kind(&e).to_owned()
                            }
                            Err(_) => "the reply broke off".to_owned(),
                        }
                    } else {
                        let s = status.as_u16();
                        let body = escurel_net::read_body_limited(resp, MAX_GRAPH_ERROR_BYTES)
                            .await
                            .map(Bytes::from)
                            .unwrap_or_default();
                        let reply = Reply { status, body };
                        if s == 401 && attempt == 1 {
                            self.auth.invalidate().await;
                            attempt += 1;
                            continue;
                        }
                        if !matches!(s, 429 | 500 | 502 | 503 | 504) {
                            return Ok(Err(reply));
                        }
                        format!("throttled or failing ({})", reply.describe())
                    }
                }
                Err(e) => transport_kind(&e).to_owned(),
            };
            let backoff = self
                .retry
                .initial_backoff
                .saturating_mul(1u32 << attempt.saturating_sub(1).min(16))
                .min(self.retry.max_backoff);
            if attempt >= self.retry.attempts || started.elapsed() + backoff > self.retry.total {
                return Err(StoreError::Unavailable(format!(
                    "graph: download {why} after {attempt} attempt(s)"
                )));
            }
            tokio::time::sleep(backoff).await;
            attempt += 1;
        }
    }

    // ---- items and versions ----------------------------------------------

    async fn item_by_path(&self, path: &Key) -> Result<Option<Item>> {
        let url = self.by_path(&self.segments(path));
        let reply = self.get(&url).await?;
        match reply.status.as_u16() {
            200 => {
                let item: Item = reply.json("item")?;
                if item.folder.is_some() {
                    return Err(other(format!(
                        "graph: {:?} is a folder, not a file",
                        path.path()
                    )));
                }
                Ok(Some(item))
            }
            404 => Ok(None),
            _ => Err(self.unexpected("read the item", &reply)),
        }
    }

    async fn item(&self, file: &RemoteRef) -> Result<Item> {
        let reply = self.get(&self.item_url(&file.id)).await?;
        match reply.status.as_u16() {
            200 => reply.json("item"),
            404 => Err(StoreError::NotFound(file.key.clone())),
            _ => Err(self.unexpected("read the item", &reply)),
        }
    }

    /// Every version, oldest first.
    async fn versions_of(&self, file: &RemoteRef) -> Result<Vec<Version>> {
        let mut out = Vec::new();
        let mut url = format!("{}/versions", self.item_url(&file.id));
        loop {
            let reply = self.get(&url).await?;
            match reply.status.as_u16() {
                200 => {}
                404 => return Err(StoreError::NotFound(file.key.clone())),
                _ => return Err(self.unexpected("list the versions", &reply)),
            }
            let page: VersionPage = reply.json("version list")?;
            out.extend(page.value);
            match page.next_link {
                // Never send the token anywhere but to the Graph origin.
                Some(next) if next.starts_with(&format!("{}/", self.graph_origin)) => url = next,
                Some(_) => {
                    return Err(other(
                        "graph: the version list continues on another host".to_owned(),
                    ));
                }
                None => break,
            }
        }
        if out.is_empty() {
            return Err(StoreError::NotFound(file.key.clone()));
        }
        // Graph lists the newest first.
        out.reverse();
        Ok(out)
    }

    fn unexpected(&self, what: &str, reply: &Reply) -> StoreError {
        match reply.status.as_u16() {
            401 | 403 => other(format!(
                "graph: not allowed to {what} ({}); check the app's access to the site",
                reply.describe()
            )),
            _ => other(format!("graph: could not {what} ({})", reply.describe())),
        }
    }

    fn editor(&self, v: &Version) -> Option<String> {
        let ns = self.identity_namespace.as_deref()?;
        let oid = v
            .last_modified_by
            .as_ref()?
            .user
            .as_ref()?
            .id
            .as_deref()?
            .trim();
        if oid.is_empty() {
            return None;
        }
        let tenant = self.auth.tenant_id();
        if tenant.is_empty() {
            Some(format!("{ns}:{oid}").to_lowercase())
        } else {
            Some(format!("{ns}:{tenant}:{oid}").to_lowercase())
        }
    }

    fn meta(&self, file: &RemoteRef, v: &Version, sha256: String) -> RemoteMeta {
        RemoteMeta {
            file: file.clone(),
            version: v.id.clone(),
            sha256,
            size: v.size,
            editor: self.editor(v),
        }
    }

    fn cached_hash(&self, id: &str, version: &str) -> Option<String> {
        self.hashes
            .lock()
            .unwrap()
            .get(&(id.to_owned(), version.to_owned()))
            .cloned()
    }

    fn remember_hash(&self, id: &str, version: &str, sha: &str) {
        let mut map = self.hashes.lock().unwrap();
        if map.len() >= HASH_CACHE_MAX {
            map.clear();
        }
        map.insert((id.to_owned(), version.to_owned()), sha.to_owned());
    }

    /// The bytes of a version that is not the newest. `Ok(None)`: the store
    /// does not serve that version's content through the version (some
    /// stores serve the current version only through the item).
    async fn version_bytes(&self, file: &RemoteRef, version: &str) -> Result<Option<Bytes>> {
        let url = format!(
            "{}/versions/{}/content",
            self.item_url(&file.id),
            enc(version)
        );
        match self.download(&url, self.max_read_bytes).await? {
            Ok(b) => Ok(Some(b)),
            Err(r) if matches!(r.status.as_u16(), 404 | 400) => Ok(None),
            Err(r) => Err(self.unexpected("read a version", &r)),
        }
    }

    /// The newest version and its bytes, consistent with each other: read
    /// through the version, or through the item with the version list
    /// unchanged before and after.
    async fn head(&self, file: &RemoteRef) -> Result<(Vec<Version>, Bytes)> {
        let mut versions = self.versions_of(file).await?;
        for _ in 0..3 {
            let head = versions.last().expect("non-empty").id.clone();
            if let Some(bytes) = self.version_bytes(file, &head).await? {
                return Ok((versions, bytes));
            }
            let url = format!("{}/content", self.item_url(&file.id));
            let bytes = match self.download(&url, self.max_read_bytes).await? {
                Ok(b) => b,
                Err(r) if r.status == StatusCode::NOT_FOUND => {
                    return Err(StoreError::NotFound(file.key.clone()));
                }
                Err(r) => return Err(self.unexpected("read the file", &r)),
            };
            let again = self.versions_of(file).await?;
            if again.last().map(|v| v.id.as_str()) == Some(head.as_str()) {
                return Ok((again, bytes));
            }
            versions = again;
        }
        Err(StoreError::Unavailable(
            "graph: the file kept changing while it was read".to_owned(),
        ))
    }

    /// SHA-256 of `v`, from the cache or its bytes; [`UNREAD_SHA256`] above
    /// the limit. `newest`: `v` is the newest of `versions`.
    async fn hash_of(&self, file: &RemoteRef, v: &Version, newest: bool) -> Result<HashOutcome> {
        if let Some(sha) = self.cached_hash(&file.id, &v.id) {
            return Ok(HashOutcome::Hash(sha));
        }
        if v.size.is_some_and(|s| s > self.max_read_bytes) {
            return Ok(HashOutcome::Hash(UNREAD_SHA256.to_owned()));
        }
        let bytes = match self.version_bytes(file, &v.id).await {
            Ok(Some(b)) => b,
            Ok(None) if newest => match self.head(file).await {
                Ok((versions, bytes)) => {
                    let head = versions.last().expect("non-empty");
                    let sha = sha256_hex(&bytes);
                    self.remember_hash(&file.id, &head.id, &sha);
                    if head.id != v.id {
                        return Ok(HashOutcome::Moved);
                    }
                    return Ok(HashOutcome::Hash(sha));
                }
                Err(StoreError::BlobTooLarge { .. }) => {
                    return Ok(HashOutcome::Hash(UNREAD_SHA256.to_owned()));
                }
                Err(e) => return Err(e),
            },
            Ok(None) => {
                return Err(other(format!(
                    "graph: version {} of {:?} cannot be read",
                    v.id,
                    file.key.path()
                )));
            }
            Err(StoreError::BlobTooLarge { .. }) => {
                return Ok(HashOutcome::Hash(UNREAD_SHA256.to_owned()));
            }
            Err(e) => return Err(e),
        };
        let sha = sha256_hex(&bytes);
        self.remember_hash(&file.id, &v.id, &sha);
        Ok(HashOutcome::Hash(sha))
    }

    /// Every version with its hash, oldest first. Starts over when a new
    /// version appears while the newest is hashed.
    async fn metas(&self, file: &RemoteRef) -> Result<Vec<RemoteMeta>> {
        'again: for _ in 0..3 {
            let versions = self.versions_of(file).await?;
            let mut out = Vec::with_capacity(versions.len());
            for (i, v) in versions.iter().enumerate() {
                match self.hash_of(file, v, i + 1 == versions.len()).await? {
                    HashOutcome::Hash(sha) => out.push(self.meta(file, v, sha)),
                    HashOutcome::Moved => continue 'again,
                }
            }
            return Ok(out);
        }
        Err(StoreError::Unavailable(
            "graph: the file kept changing while its versions were read".to_owned(),
        ))
    }

    // ---- change feed ------------------------------------------------------

    /// The `delta` URL of the mirrored folder.
    fn delta_url(&self) -> String {
        format!("{}/delta", self.by_path(&self.folder))
    }

    /// The path of an item below the mirrored folder, from its parent's
    /// drive path (`/drive(s/<id>)/root:/<folders>`) and its name; `None`
    /// when it is not below the folder.
    fn relative_path(&self, item: &Item) -> Option<String> {
        let name = item.name.as_deref().filter(|n| !n.is_empty())?;
        let parent = item.parent_reference.as_ref()?.path.as_deref()?;
        let (_, under_root) = parent.split_once("root:")?;
        let parts: Vec<String> = under_root
            .split('/')
            .filter(|p| !p.is_empty())
            .map(percent_decode)
            .collect();
        let n = self.folder.len();
        if parts.len() < n
            || !parts[..n]
                .iter()
                .zip(&self.folder)
                .all(|(a, b)| a.eq_ignore_ascii_case(b))
        {
            return None;
        }
        let mut rel: Vec<String> = parts[n..].to_vec();
        rel.push(name.to_owned());
        Some(rel.join("/"))
    }

    fn entry_of(&self, item: &Item) -> RemoteEntry {
        let kind = if item.folder.is_some() {
            EntryKind::Folder
        } else if item.package.is_some() || item.file.is_none() {
            EntryKind::Native("package".to_owned())
        } else {
            EntryKind::File
        };
        RemoteEntry {
            id: item.id.clone(),
            path: if item.deleted.is_some() {
                None
            } else {
                self.relative_path(item)
            },
            kind,
        }
    }

    /// Follow a delta query from `url` to its delta link. `Ok(None)`: the
    /// token has expired (410, or 400/404 for a token Graph no longer knows).
    async fn delta(&self, mut url: String) -> Result<Option<(Vec<RemoteEntry>, String)>> {
        let mut entries = Vec::new();
        loop {
            let reply = self.get(&url).await?;
            match reply.status.as_u16() {
                200 => {}
                410 | 400 | 404 if url.contains("token=") => {
                    tracing::info!(status = %reply.status, "graph: the delta token has expired; a full listing follows");
                    return Ok(None);
                }
                _ => return Err(self.unexpected("read the change feed", &reply)),
            }
            let page: DeltaPage = reply.json("delta")?;
            for item in &page.value {
                if item.folder.is_none() && item.deleted.is_none() {
                    let has_path = item
                        .parent_reference
                        .as_ref()
                        .is_some_and(|p| p.path.is_some());
                    self.delta_paths[usize::from(!has_path)]
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                if item.deleted.is_some() || self.relative_path(item).is_some() {
                    entries.push(self.entry_of(item));
                } else if item.folder.is_none() {
                    // Delta replies leave `parentReference.path` out: the
                    // item is read by id, which carries it.
                    match self.lookup(&item.id).await? {
                        Some(e) => entries.push(e),
                        None => entries.push(RemoteEntry {
                            id: item.id.clone(),
                            path: None,
                            kind: EntryKind::File,
                        }),
                    }
                }
            }
            let origin = format!("{}/", self.graph_origin);
            match (page.next_link, page.delta_link) {
                // Never send the token anywhere but to the Graph origin.
                (Some(next), _) if next.starts_with(&origin) => url = next,
                (None, Some(delta)) if delta.starts_with(&origin) => {
                    let token = delta_token(&delta).ok_or_else(|| {
                        other("graph: the delta link carries no token".to_owned())
                    })?;
                    return Ok(Some((entries, token)));
                }
                _ => {
                    return Err(other(
                        "graph: the change feed continues on another host or has no end".to_owned(),
                    ));
                }
            }
        }
    }

    // ---- writes -----------------------------------------------------------

    /// Create the folders of `segments` (all but the last) that are missing.
    async fn ensure_parents(&self, segments: &[String]) -> Result<()> {
        for depth in 1..segments.len() {
            let parent = &segments[..depth - 1];
            let url = if parent.is_empty() {
                format!("{}/root/children", self.drive)
            } else {
                format!("{}/children", self.by_path(parent))
            };
            let body = serde_json::json!({
                "name": segments[depth - 1],
                "folder": {},
                "@microsoft.graph.conflictBehavior": "fail",
            });
            let reply = self
                .send(Method::POST, &url, true, Retry::Safe, &|r| r.json(&body))
                .await?;
            match reply.status.as_u16() {
                200 | 201 | 409 => {}
                _ => return Err(self.unexpected("create a folder", &reply)),
            }
        }
        Ok(())
    }

    /// Open an upload session. `Ok(Err(reply))`: refused (status kept).
    async fn open_session(
        &self,
        url: &str,
        if_match: Option<&str>,
        conflict: &str,
    ) -> Result<std::result::Result<String, Reply>> {
        let body = serde_json::json!({ "item": { "@microsoft.graph.conflictBehavior": conflict } });
        let reply = self
            .send(Method::POST, url, true, Retry::Safe, &|r| {
                let r = r.json(&body);
                match if_match {
                    Some(tag) => r.header(reqwest::header::IF_MATCH, tag),
                    None => r,
                }
            })
            .await?;
        if reply.status.is_success() {
            let s: UploadSession = reply.json("upload session")?;
            // Document bytes go to the upload URL Graph names: https only
            // (or a loopback test server).
            super::secure_url(&s.upload_url)
                .map_err(|why| other(format!("graph: the upload URL: {why}")))?;
            Ok(Ok(s.upload_url))
        } else {
            Ok(Err(reply))
        }
    }

    /// Send `body` through the session; the last chunk commits.
    /// `Ok(Err(reply))`: the commit was refused (status kept).
    async fn upload(
        &self,
        upload_url: &str,
        body: &Bytes,
    ) -> Result<std::result::Result<Item, Reply>> {
        let total = body.len();
        let mut start = 0;
        loop {
            let end = (start + CHUNK).min(total);
            let last = end == total;
            let chunk = body.slice(start..end);
            let range = format!("bytes {start}-{}/{total}", end - 1);
            let reply = self
                .send(
                    Method::PUT,
                    upload_url,
                    false,
                    if last { Retry::Commit } else { Retry::Safe },
                    &|r| {
                        r.header(reqwest::header::CONTENT_RANGE, range.as_str())
                            .header(reqwest::header::CONTENT_LENGTH, chunk.len())
                            .body(chunk.clone())
                    },
                )
                .await?;
            if !last {
                if reply.status != StatusCode::ACCEPTED {
                    return Ok(Err(reply));
                }
                start = end;
                continue;
            }
            if reply.status.is_success() {
                return Ok(Ok(reply.json("committed item")?));
            }
            return Ok(Err(reply));
        }
    }

    /// Best effort: drop an upload session that will not be committed.
    async fn cancel_session(&self, upload_url: &str) {
        let _ = self
            .send(Method::DELETE, upload_url, false, Retry::Safe, &|r| r)
            .await;
    }

    /// The SHA-256 of what the store kept from our write `body` as `v`:
    /// the hash of `body` when the store's hash and size show it kept the
    /// bytes, else of the version downloaded.
    async fn our_hash(
        &self,
        file: &RemoteRef,
        item: &Item,
        v: &Version,
        newest: bool,
        body: &Bytes,
    ) -> Result<String> {
        let kept = item.size == Some(body.len() as u64)
            && item
                .file
                .as_ref()
                .and_then(|f| f.hashes.as_ref())
                .and_then(|h| h.quick_xor_hash.as_deref())
                .is_some_and(|h| h == quick_xor_hash(body));
        if kept {
            let sha = sha256_hex(body);
            self.remember_hash(&file.id, &v.id, &sha);
            return Ok(sha);
        }
        match self.hash_of(file, v, newest).await? {
            HashOutcome::Hash(sha) => Ok(sha),
            HashOutcome::Moved => Err(StoreError::Unavailable(
                "graph: the file changed right after our write".to_owned(),
            )),
        }
    }

    /// After a refused commit: *gone* when the item is gone, else *changed*.
    async fn refused(&self, file: &RemoteRef) -> StoreError {
        match self.item(file).await {
            Err(StoreError::NotFound(k)) => StoreError::NotFound(k),
            Err(e @ StoreError::Unavailable(_)) => e,
            _ => StoreError::Changed(file.key.clone()),
        }
    }
}

enum HashOutcome {
    Hash(String),
    /// A newer version appeared while the newest was read.
    Moved,
}

#[async_trait]
impl RemoteStore for GraphStore {
    fn backend(&self) -> &'static str {
        "graph"
    }

    async fn stat(&self, path: &Key) -> Result<Option<RemoteMeta>> {
        let Some(item) = self.item_by_path(path).await? else {
            return Ok(None);
        };
        let file = RemoteRef {
            key: path.clone(),
            id: item.id,
        };
        for _ in 0..3 {
            let versions = match self.versions_of(&file).await {
                Err(StoreError::NotFound(_)) => return Ok(None),
                other => other?,
            };
            let head = versions.last().expect("non-empty");
            match self.hash_of(&file, head, true).await? {
                HashOutcome::Hash(sha) => return Ok(Some(self.meta(&file, head, sha))),
                HashOutcome::Moved => {}
            }
        }
        Err(StoreError::Unavailable(
            "graph: the file kept changing while it was read".to_owned(),
        ))
    }

    async fn create(&self, path: &Key, body: Bytes) -> Result<RemoteMeta> {
        let segments = self.segments(path);
        let target = self.by_path(&segments);
        let item = if body.is_empty() {
            // An upload session cannot carry zero bytes; a simple create
            // with conflict behaviour `fail` is atomic for a create.
            let url = format!("{target}/content?@microsoft.graph.conflictBehavior=fail");
            let mut reply = None;
            for _ in 0..2 {
                let r = self
                    .send(Method::PUT, &url, true, Retry::Commit, &|r| {
                        r.header(reqwest::header::CONTENT_LENGTH, 0)
                            .body(Bytes::new())
                    })
                    .await?;
                if r.status == StatusCode::NOT_FOUND && reply.is_none() {
                    self.ensure_parents(&segments).await?;
                    reply = Some(r);
                    continue;
                }
                reply = Some(r);
                break;
            }
            let r = reply.expect("sent");
            match r.status.as_u16() {
                200 | 201 => r.json::<Item>("created item")?,
                409 => return Err(StoreError::Changed(path.clone())),
                _ => return Err(self.unexpected("create the file", &r)),
            }
        } else {
            let session_url = format!("{target}/createUploadSession");
            let mut opened = self.open_session(&session_url, None, "fail").await?;
            if let Err(r) = &opened
                && r.status == StatusCode::NOT_FOUND
            {
                self.ensure_parents(&segments).await?;
                opened = self.open_session(&session_url, None, "fail").await?;
            }
            let upload_url = match opened {
                Ok(u) => u,
                Err(r) if r.status == StatusCode::CONFLICT => {
                    return Err(StoreError::Changed(path.clone()));
                }
                Err(r) => return Err(self.unexpected("start the upload", &r)),
            };
            match self.upload(&upload_url, &body).await? {
                Ok(item) => item,
                Err(r) => {
                    self.cancel_session(&upload_url).await;
                    if matches!(r.status.as_u16(), 409 | 412) {
                        return Err(StoreError::Changed(path.clone()));
                    }
                    return Err(StoreError::Unavailable(format!(
                        "graph: the upload was not committed ({})",
                        r.describe()
                    )));
                }
            }
        };
        let file = RemoteRef {
            key: path.clone(),
            id: item.id.clone(),
        };
        // Ours is the file's first version.
        let versions = self.versions_of(&file).await.map_err(|e| {
            StoreError::Unavailable(format!(
                "graph: created, but its versions could not be read: {e}"
            ))
        })?;
        let ours = versions.first().expect("non-empty").clone();
        let sha = self
            .our_hash(&file, &item, &ours, versions.len() == 1, &body)
            .await?;
        Ok(self.meta(&file, &ours, sha))
    }

    async fn replace(
        &self,
        file: &RemoteRef,
        body: Bytes,
        expected: &RemoteVersion,
    ) -> Result<RemoteMeta> {
        if body.is_empty() {
            return Err(other(
                "graph: an empty body cannot be written conditionally".to_owned(),
            ));
        }
        // The cTag first, then the version check: a content change after
        // the check moves the cTag and the session is refused.
        let item = self.item(file).await?;
        let versions = self.versions_of(file).await?;
        if versions.last().map(|v| &v.id) != Some(expected) {
            return Err(StoreError::Changed(file.key.clone()));
        }
        let Some(ctag) = item.c_tag.as_deref() else {
            return Err(other("graph: the item has no cTag".to_owned()));
        };
        let session_url = format!("{}/createUploadSession", self.item_url(&file.id));
        let upload_url = match self
            .open_session(&session_url, Some(ctag), "replace")
            .await?
        {
            Ok(u) => u,
            Err(r) => {
                return Err(match r.status.as_u16() {
                    412 | 409 => StoreError::Changed(file.key.clone()),
                    404 => StoreError::NotFound(file.key.clone()),
                    _ => self.unexpected("start the upload", &r),
                });
            }
        };
        let committed = match self.upload(&upload_url, &body).await? {
            Ok(item) => item,
            Err(r) => {
                self.cancel_session(&upload_url).await;
                if matches!(r.status.as_u16(), 404 | 409 | 412) {
                    return Err(self.refused(file).await);
                }
                return Err(StoreError::Unavailable(format!(
                    "graph: the upload was not committed ({})",
                    r.describe()
                )));
            }
        };
        let versions = self.versions_of(file).await.map_err(|e| {
            StoreError::Unavailable(format!(
                "graph: written, but its versions could not be read: {e}"
            ))
        })?;
        let Some(at) = versions.iter().position(|v| &v.id == expected) else {
            return Err(StoreError::Unavailable(
                "graph: written, but the expected version is no longer listed".to_owned(),
            ));
        };
        let Some(ours) = versions.get(at + 1).cloned() else {
            return Err(StoreError::Unavailable(
                "graph: written, but no version follows the expected one".to_owned(),
            ));
        };
        if at + 2 != versions.len() {
            // More than one version follows the expected one: a metadata
            // edit between the version check and the session keeps the
            // cTag, so ours need not be the first of them. Ambiguous; the
            // caller resolves it from the versions.
            return Err(StoreError::Unavailable(
                "graph: written, but more than one version follows the expected one".to_owned(),
            ));
        }
        let sha = self.our_hash(file, &committed, &ours, true, &body).await?;
        Ok(self.meta(file, &ours, sha))
    }

    async fn read(&self, file: &RemoteRef) -> Result<RemoteFile> {
        let (versions, body) = self.head(file).await?;
        let head = versions.last().expect("non-empty");
        let sha = sha256_hex(&body);
        self.remember_hash(&file.id, &head.id, &sha);
        Ok(RemoteFile {
            meta: self.meta(file, head, sha),
            body,
        })
    }

    async fn versions(&self, file: &RemoteRef) -> Result<Vec<RemoteMeta>> {
        self.metas(file).await
    }

    async fn read_version(&self, file: &RemoteRef, version: &RemoteVersion) -> Result<Bytes> {
        if let Some(bytes) = self.version_bytes(file, version).await? {
            return Ok(bytes);
        }
        let (versions, body) = self.head(file).await?;
        if versions.last().map(|v| &v.id) == Some(version) {
            return Ok(body);
        }
        Err(StoreError::NotFound(file.key.clone()))
    }

    async fn delete(&self, file: &RemoteRef, expected: &RemoteVersion) -> Result<()> {
        let item = self.item(file).await?;
        let versions = self.versions_of(file).await?;
        if versions.last().map(|v| &v.id) != Some(expected) {
            return Err(StoreError::Changed(file.key.clone()));
        }
        let Some(etag) = item.e_tag.as_deref() else {
            return Err(other("graph: the item has no eTag".to_owned()));
        };
        let reply = self
            .send(
                Method::DELETE,
                &self.item_url(&file.id),
                true,
                Retry::Commit,
                &|r| r.header(reqwest::header::IF_MATCH, etag),
            )
            .await?;
        match reply.status.as_u16() {
            200 | 204 => Ok(()),
            412 | 409 => Err(StoreError::Changed(file.key.clone())),
            404 => Err(StoreError::NotFound(file.key.clone())),
            _ => Err(self.unexpected("delete the file", &reply)),
        }
    }

    fn target(&self) -> String {
        format!("graph:{}/{}", self.drive_id, self.folder.join("/"))
    }

    /// `delta?token=latest` on the folder: the position now.
    async fn change_token(&self) -> Result<String> {
        let url = format!("{}?token=latest", self.delta_url());
        match self.delta(url).await? {
            Some((_, token)) => Ok(token),
            None => Err(other("graph: no delta token for the folder".to_owned())),
        }
    }

    /// `delta?token=<token>` on the folder, all pages.
    async fn changes(&self, token: &str) -> Result<ChangesSince> {
        let url = format!("{}?token={}", self.delta_url(), enc(token));
        Ok(match self.delta(url).await? {
            Some((entries, token)) => ChangesSince::Changes(Changes { entries, token }),
            None => ChangesSince::Expired,
        })
    }

    /// The folder's tree by `children` listings, paths made from the names.
    async fn list_folder(&self) -> Result<Vec<RemoteEntry>> {
        let mut out = Vec::new();
        let mut queue: Vec<Vec<String>> = vec![Vec::new()];
        let origin = format!("{}/", self.graph_origin);
        while let Some(rel) = queue.pop() {
            let segments: Vec<String> = self.folder.iter().chain(&rel).cloned().collect();
            let mut url = format!("{}/children", self.by_path(&segments));
            loop {
                let reply = self.get(&url).await?;
                // A folder that does not exist yet (nothing was ever put
                // in it, measured: 404 itemNotFound) holds nothing; a
                // sub-folder removed while it was listed, likewise.
                if reply.status.as_u16() == 404 {
                    break;
                }
                if reply.status.as_u16() != 200 {
                    return Err(self.unexpected("list the folder", &reply));
                }
                let page: DeltaPage = reply.json("children")?;
                for item in page.value {
                    let Some(name) = item.name.clone().filter(|n| !n.is_empty()) else {
                        continue;
                    };
                    let mut path = rel.clone();
                    path.push(name);
                    if item.folder.is_some() {
                        queue.push(path);
                        continue;
                    }
                    let mut e = self.entry_of(&item);
                    e.path = Some(path.join("/"));
                    out.push(e);
                }
                match page.next_link {
                    // Never send the token anywhere but to the Graph origin.
                    Some(next) if next.starts_with(&origin) => url = next,
                    Some(_) => {
                        return Err(other(
                            "graph: the listing continues on another host".to_owned(),
                        ));
                    }
                    None => break,
                }
            }
        }
        Ok(out)
    }

    async fn lookup(&self, id: &str) -> Result<Option<RemoteEntry>> {
        let reply = self.get(&self.item_url(id)).await?;
        match reply.status.as_u16() {
            200 => {
                let item: Item = reply.json("item")?;
                Ok(Some(self.entry_of(&item)))
            }
            404 => Ok(None),
            _ => Err(self.unexpected("read the item", &reply)),
        }
    }

    /// `PATCH` of the item's name and parent, by id, with conflict
    /// behaviour `fail`.
    async fn rename(&self, file: &RemoteRef, to: &Key) -> Result<()> {
        let segments = self.segments(to);
        self.ensure_parents(&segments).await?;
        let (name, parents) = segments.split_last().expect("a key has a name");
        // The new parent by id (a move by path is not accepted everywhere).
        let reply = self.get(&self.by_path(parents)).await?;
        let parent: Item = match reply.status.as_u16() {
            200 => reply.json("folder")?,
            _ => return Err(self.unexpected("read the target folder", &reply)),
        };
        let body = serde_json::json!({
            "name": name,
            "parentReference": { "id": parent.id },
        });
        let url = format!(
            "{}?@microsoft.graph.conflictBehavior=fail",
            self.item_url(&file.id)
        );
        let reply = self
            .send(Method::PATCH, &url, true, Retry::Commit, &|r| r.json(&body))
            .await?;
        match reply.status.as_u16() {
            200 | 201 => Ok(()),
            409 | 412 => Err(StoreError::Changed(to.clone())),
            404 => Err(StoreError::NotFound(file.key.clone())),
            _ => Err(self.unexpected("move the file", &reply)),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;
    use crate::remote::device_oauth::{DeviceOAuthConfig, StoredToken};

    #[tokio::test]
    async fn graph_download_follows_single_302_without_forwarding_bearer_and_api_refuses_302() {
        // CDN server: verifies ZERO Authorization header on redirected download.
        let cdn = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let cdn_addr = cdn.local_addr().unwrap();
        let cdn_req = Arc::new(tokio::sync::Mutex::new(String::new()));
        let cdn_req_task = Arc::clone(&cdn_req);
        let cdn_handle = tokio::spawn(async move {
            let (mut sock, _) = cdn.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let n = sock.read(&mut buf).await.unwrap_or(0);
            *cdn_req_task.lock().await = String::from_utf8_lossy(&buf[..n]).into_owned();
            let _ = sock
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 11\r\nConnection: close\r\n\r\nhello-graph")
                .await;
        });

        // Primary Graph server:
        // Req 1 (/content): 302 to CDN pre-signed URL.
        // Req 2 (/items/id): 302 to CDN (must NOT be followed by API `send()`).
        let graph_srv = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let graph_addr = graph_srv.local_addr().unwrap();
        let graph_handle = tokio::spawn(async move {
            for _ in 0..2 {
                let (mut sock, _) = graph_srv.accept().await.unwrap();
                let mut buf = [0u8; 4096];
                let _ = sock.read(&mut buf).await;
                let resp = format!(
                    "HTTP/1.1 302 Found\r\nLocation: http://{cdn_addr}/presigned?sig=abc\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            }
        });

        let dir = tempfile::TempDir::new().unwrap();
        let tok_path = dir.path().join("oauth.json");
        let stored = StoredToken {
            access_token: crate::SecretString::new("SECRET_GRAPH_BEARER".to_owned()),
            refresh_token: None,
            expires_at_unix: u64::MAX / 2,
            token_type: Some("Bearer".to_owned()),
            scope: None,
        };
        std::fs::write(&tok_path, serde_json::to_vec(&stored).unwrap()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&tok_path, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        let oauth = Arc::new(
            DeviceOAuthTokenProvider::new(DeviceOAuthConfig::new(
                format!("http://{graph_addr}/device"),
                format!("http://{graph_addr}/token"),
                "cid",
                vec![],
                tok_path,
            ))
            .unwrap(),
        );
        let mut cfg = GraphStoreConfig::personal_onedrive(oauth, "notes");
        cfg.graph_url = format!("http://{graph_addr}/v1.0");
        let store = GraphStore::new(cfg).unwrap();

        // 1. Content download follows the single 302 hop WITHOUT Authorization.
        let dl = store
            .download(
                &format!("http://{graph_addr}/v1.0/me/drive/items/i1/content"),
                1024,
            )
            .await
            .unwrap()
            .ok()
            .expect("download succeeds");
        assert_eq!(dl, Bytes::from_static(b"hello-graph"));
        cdn_handle.await.unwrap();
        let raw_cdn_req = cdn_req.lock().await.clone();
        assert!(
            !raw_cdn_req.to_ascii_lowercase().contains("authorization:")
                && !raw_cdn_req.contains("SECRET_GRAPH_BEARER"),
            "CDN redirect MUST NOT receive Authorization header: {raw_cdn_req}"
        );

        // 2. Metadata API call refuses 302 (never follows redirects).
        let api_reply = store
            .get(&format!("http://{graph_addr}/v1.0/me/drive/items/i1"))
            .await
            .unwrap();
        assert_eq!(api_reply.status, StatusCode::FOUND);
        graph_handle.await.unwrap();
    }
}
