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

use crate::{Key, Result};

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
    /// Lower-case hex SHA-256 of the version's bytes.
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
}

/// Lower-case hex SHA-256 of `body`, the hash [`RemoteMeta::sha256`] carries.
#[must_use]
pub fn sha256_hex(body: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(body))
}
