//! A remote document store that a tenant's accepted pages are mirrored to.
//!
//! [`crate::LaneStore`] is the working copy: it holds every page, and writes to
//! it are unconditional. A [`RemoteStore`] is a store someone else also edits,
//! so every change to it is **conditional** on the version the writer last
//! saw, and every file carries a version history. The mirror (crate
//! `escurel-mirror`) is its only caller; see `docs/spec/storage.md`
//! §"Remote store mirror".
//!
//! Files are addressed by their remote path ([`RemoteRef::key`]) when they are
//! created or looked up, and by the store's own file id ([`RemoteRef::id`])
//! afterwards, so that a rename in the remote store does not lose the file.
//!
//! Errors use [`StoreError`]:
//!
//! * [`StoreError::Changed`]: the precondition failed (the file is not at the
//!   expected version, or a create found a file at the path). Nothing was
//!   written. Permanent for that call.
//! * [`StoreError::NotFound`]: the file is gone.
//! * [`StoreError::Unavailable`]: the store could not be reached, refused for
//!   now (throttling) or did not answer in time. **Ambiguous for a write**: the
//!   write may or may not have been applied, so the caller reads the file's
//!   versions to find out (the mirror's recovery does exactly that).

use async_trait::async_trait;
use bytes::Bytes;

use crate::{Key, Result, StoreError};

#[cfg(any(feature = "graph-store", feature = "drive-store"))]
pub mod device_oauth;
#[cfg(feature = "drive-store")]
pub mod drive;
pub mod fake;
#[cfg(feature = "graph-store")]
pub mod graph;

/// The remote store's version of one file: a cTag, a revision id, a counter.
/// Opaque; only equality and the order of [`RemoteStore::versions`] matter.
pub type RemoteVersion = String;

/// A file in the remote store: its path (for creation and display) and its
/// stable file id (for every later operation).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteRef {
    /// The path, tenant-scoped like any [`Key`]. Its tenant is the tenant whose
    /// pages are mirrored; its path is relative to the mirrored folder.
    pub key: Key,
    /// The store's id of the file. Survives renames and moves.
    pub id: String,
}

/// What the store reports about one version of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteMeta {
    pub file: RemoteRef,
    pub version: RemoteVersion,
    /// Lower-case hex SHA-256 of the version's bytes, or the **empty
    /// string** when the client did not hash this version (above its read
    /// limit, or of unknown size; a client may use another marker that is
    /// not a hex digest either). Such a value equals no real hash, so the
    /// version never counts as matching any bytes: the mirror treats it as
    /// unknown content (a problem when it is the head), never as ours.
    pub sha256: String,
    /// The version's size in bytes, as the store reports it, so that a
    /// caller can refuse to read a version above its limit. `None` when the
    /// store does not report one (some stores leave it out for some files).
    /// A client maps an absent size to `None`, never to `0`: the mirror
    /// treats `None` as above every limit (fail closed), so the version is
    /// not read and its page is recorded as a problem.
    pub size: Option<u64>,
    /// Who saved this version, as the store names them; `None` when the store
    /// recorded no author.
    pub editor: Option<String>,
}

/// The newest version of a file and its bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteFile {
    pub meta: RemoteMeta,
    pub body: Bytes,
}

/// What a file found in the mirrored folder is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryKind {
    /// A folder. Listings leave folders out; the change feed may report one.
    Folder,
    /// A file with bytes: what the mirror holds.
    File,
    /// A document in one of the store's own formats (its type, e.g. a MIME
    /// type): not a mirrored file; a caller ignores it and counts it.
    Native(String),
}

/// A file the folder listing, the change feed or a lookup by id reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteEntry {
    /// The store's file id.
    pub id: String,
    /// The path relative to the mirrored folder; `None` when the file is
    /// deleted, in the trash, or no longer below the mirrored folder (moved
    /// out).
    pub path: Option<String>,
    pub kind: EntryKind,
}

/// One page of the change feed ([`RemoteStore::changes`]).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Changes {
    /// Files that changed since the token: content, name, place, deletion.
    /// A file can appear more than once; the last entry counts. Entries
    /// outside the mirrored folder that were never in it may be left out.
    pub entries: Vec<RemoteEntry>,
    /// Where the feed continues.
    pub token: String,
}

/// What [`RemoteStore::changes`] answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangesSince {
    Changes(Changes),
    /// The token is too old (or unknown) for the store: the caller lists the
    /// folder in full and starts again from [`RemoteStore::change_token`].
    Expired,
}

/// The answer of an operation a store client does not offer.
fn unsupported(backend: &str, what: &str) -> StoreError {
    StoreError::Io(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        format!("remote store {backend}: {what} is not supported"),
    ))
}

/// The narrow surface the mirror needs from a remote store. Implementations
/// must be safe to share across tasks.
#[async_trait]
pub trait RemoteStore: Send + Sync + 'static {
    /// Human-readable backend kind (`"fake"`, ...), for logs and status.
    fn backend(&self) -> &'static str;

    /// The newest version of the file at `path`, or `None` when there is none.
    async fn stat(&self, path: &Key) -> Result<Option<RemoteMeta>>;

    /// Create a file at `path`. Fails with [`StoreError::Changed`] when a file
    /// already exists there; never replaces one.
    async fn create(&self, path: &Key, body: Bytes) -> Result<RemoteMeta>;

    /// [`Self::create`] of a file of media type `content_type` (an original
    /// file: a PDF, a document, a picture), with the same answers. A client
    /// whose store takes the type from the file's name (a document library)
    /// may leave it to the name; the default does exactly that.
    async fn create_file(&self, path: &Key, body: Bytes, content_type: &str) -> Result<RemoteMeta> {
        let _ = content_type;
        self.create(path, body).await
    }

    /// Replace the file's content, only if its newest version is still
    /// `expected`. Fails with [`StoreError::Changed`] otherwise and with
    /// [`StoreError::NotFound`] when the file is gone.
    async fn replace(
        &self,
        file: &RemoteRef,
        body: Bytes,
        expected: &RemoteVersion,
    ) -> Result<RemoteMeta>;

    /// The newest version of the file with its bytes.
    async fn read(&self, file: &RemoteRef) -> Result<RemoteFile>;

    /// Every version the store still keeps, oldest first.
    async fn versions(&self, file: &RemoteRef) -> Result<Vec<RemoteMeta>>;

    /// The bytes of one kept version.
    async fn read_version(&self, file: &RemoteRef, version: &RemoteVersion) -> Result<Bytes>;

    /// Delete the file, only if its newest version is still `expected`.
    async fn delete(&self, file: &RemoteRef, expected: &RemoteVersion) -> Result<()>;

    /// What the client is attached to (backend, drive, folder), stable
    /// across restarts and free of secrets: the mirror refuses to start
    /// when it differs from the one its ledger was written for.
    fn target(&self) -> String {
        self.backend().to_owned()
    }

    /// The change feed's current position. Taken **before** a full listing,
    /// so that nothing changed during the listing is missed.
    async fn change_token(&self) -> Result<String> {
        Err(unsupported(self.backend(), "the change feed"))
    }

    /// What changed below the mirrored folder since `token`.
    async fn changes(&self, token: &str) -> Result<ChangesSince> {
        let _ = token;
        Err(unsupported(self.backend(), "the change feed"))
    }

    /// Every file below the mirrored folder (sub-folders included; folders
    /// themselves are left out), native documents as [`EntryKind::Native`].
    async fn list_folder(&self) -> Result<Vec<RemoteEntry>> {
        Err(unsupported(self.backend(), "listing the folder"))
    }

    /// The file with id `id`: `None` when it is gone or in the trash; a
    /// `path` of `None` when it exists outside the mirrored folder.
    async fn lookup(&self, id: &str) -> Result<Option<RemoteEntry>> {
        let _ = id;
        Err(unsupported(self.backend(), "a lookup by id"))
    }

    /// Move or rename the file to `to` (inside the mirrored folder), by id,
    /// so its history stays. [`StoreError::Changed`] when a file is already
    /// at `to`; [`StoreError::NotFound`] when the file is gone. Adds no
    /// content version.
    async fn rename(&self, file: &RemoteRef, to: &Key) -> Result<()> {
        let _ = (file, to);
        Err(unsupported(self.backend(), "renaming"))
    }

    /// Why the client stopped writing on its own, if it did (a store that
    /// did not honour a precondition). Every write answers
    /// [`StoreError::Unavailable`] until [`Self::clear_halt`].
    fn halted(&self) -> Option<String> {
        None
    }

    /// Stop every write of the client until [`Self::clear_halt`] (the
    /// mirror found a version that slipped in before one of its writes).
    fn halt(&self, why: String) {
        let _ = why;
    }

    /// Let writes go on after an operator looked; `true` when the client
    /// was halted.
    fn clear_halt(&self) -> bool {
        false
    }
}

/// Whether `url` may carry tokens, signed assertions or document bytes:
/// `https`, or plain `http` to a loopback host (test servers only).
///
/// # Errors
///
/// Why it may not, never quoting more than the scheme and host.
pub fn secure_url(url: &str) -> std::result::Result<(), String> {
    let parsed = url::Url::parse(url).map_err(|_| "not a URL".to_owned())?;
    match parsed.scheme() {
        "https" => Ok(()),
        "http" => {
            let loopback = match parsed.host() {
                Some(url::Host::Domain(d)) => d.eq_ignore_ascii_case("localhost"),
                Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
                Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
                None => false,
            };
            if loopback {
                Ok(())
            } else {
                Err(format!(
                    "plain http to {} is refused; use https",
                    parsed.host_str().unwrap_or("?")
                ))
            }
        }
        other => Err(format!("the scheme {other:?} is refused; use https")),
    }
}

/// Refuse a secret file (a private key) that other users can read: the
/// spec keeps secrets in files of mode 600.
///
/// # Errors
///
/// [`StoreError::Io`] (`PermissionDenied`) naming the file, never its
/// content.
pub fn check_secret_mode(path: &std::path::Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(path)
            && meta.permissions().mode() & 0o077 != 0
        {
            return Err(StoreError::Io(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!(
                    "the secret file {} can be read by other users; give it mode 600",
                    path.display()
                ),
            )));
        }
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

/// Lower-case hex SHA-256 of `body`, the hash [`RemoteMeta::sha256`] carries.
#[must_use]
pub fn sha256_hex(body: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_or_loopback_http_carries_secrets() {
        assert!(secure_url("https://graph.example/v1.0").is_ok());
        assert!(secure_url("http://127.0.0.1:9/x").is_ok());
        assert!(secure_url("http://[::1]:9/x").is_ok());
        assert!(secure_url("http://localhost:9/x").is_ok());
        assert!(secure_url("http://graph.example/v1.0").is_err());
        assert!(secure_url("ftp://graph.example/").is_err());
        assert!(secure_url("not a url").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_secret_file_readable_by_others_is_refused() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("key.pem");
        std::fs::write(&path, "-----BEGIN PRIVATE KEY-----secret").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        let e = check_secret_mode(&path).unwrap_err().to_string();
        assert!(e.contains("mode 600") && !e.contains("BEGIN"), "{e}");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        check_secret_mode(&path).unwrap();
    }
}
