//! The guard that keeps mirrored pages on the mirror's write sequence.
//!
//! When a tenant's pages are mirrored to a remote store, a mirrored page may
//! only change in the working copy as the last step of the sequence
//! reserve → remote write → finalise. Any other writer (an operation that was
//! not ported to the sequence, an admin tool writing the lane directly) would
//! leave the working copy ahead of the remote store, which nothing repairs.
//!
//! [`SequencedLaneStore`] wraps the working copy's [`LaneStore`] and refuses a
//! `write`, `create_if_absent` or `delete` of a mirrored key with
//! [`StoreError::Unsequenced`], unless the call runs inside
//! [`sequenced`] for exactly that key. Reads and keys that are not mirrored
//! pass through unchanged. Without a mirror the gateway does not install the
//! wrapper at all.
//!
//! It fails closed for aliases: a key the filesystem would resolve to a
//! mirrored key (a trailing `/`; an empty segment, which [`Key::new`] already
//! refuses) counts as mirrored, and is refused even inside the sequence of the
//! key it names, because only the exact key is let through.

use std::future::Future;
use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use url::Url;

use crate::{BlobId, Key, LaneStore, Result, StoreError, Version};

tokio::task_local! {
    static SEQUENCED: Arc<str>;
}

/// Run `fut` as the finalise step of a sequenced write of `path`: inside it,
/// [`SequencedLaneStore`] lets writes of `path` (and only `path`) through.
pub async fn sequenced<F: Future>(path: &str, fut: F) -> F::Output {
    SEQUENCED.scope(Arc::from(path), fut).await
}

/// Decides whether a lane path (`markdown/instances/<kind>/<id>.md`, ...) is
/// mirrored.
pub type MirroredPredicate = Arc<dyn Fn(&str) -> bool + Send + Sync>;

/// See the module documentation.
pub struct SequencedLaneStore {
    inner: Arc<dyn LaneStore>,
    mirrored: MirroredPredicate,
}

impl SequencedLaneStore {
    #[must_use]
    pub fn new(inner: Arc<dyn LaneStore>, mirrored: MirroredPredicate) -> Self {
        Self { inner, mirrored }
    }

    fn check(&self, key: &Key) -> Result<()> {
        let path = key.path();
        if !(self.mirrored)(path) && !(self.mirrored)(&resolved(path)) {
            return Ok(());
        }
        let inside = SEQUENCED
            .try_with(|p| p.as_ref() == key.path())
            .unwrap_or(false);
        if inside {
            Ok(())
        } else {
            tracing::warn!(key = %key, "refused a write of a mirrored page outside the mirror's write sequence");
            Err(StoreError::Unsequenced(key.clone()))
        }
    }
}

/// `path` as a filesystem resolves it: empty segments and a trailing `/`
/// dropped.
fn resolved(path: &str) -> String {
    path.split('/')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("/")
}

#[async_trait]
impl LaneStore for SequencedLaneStore {
    async fn read(&self, key: &Key) -> Result<Bytes> {
        self.inner.read(key).await
    }

    async fn write(&self, key: &Key, body: Bytes) -> Result<Version> {
        self.check(key)?;
        self.inner.write(key, body).await
    }

    async fn create_if_absent(&self, key: &Key, body: Bytes) -> Result<bool> {
        self.check(key)?;
        self.inner.create_if_absent(key, body).await
    }

    async fn list(&self, prefix: &Key) -> Result<Vec<Key>> {
        self.inner.list(prefix).await
    }

    async fn delete(&self, key: &Key) -> Result<()> {
        self.check(key)?;
        self.inner.delete(key).await
    }

    fn url(&self, key: &Key) -> Result<Url> {
        self.inner.url(key)
    }

    fn backend(&self) -> &'static str {
        self.inner.backend()
    }

    async fn size(&self, key: &Key) -> Result<u64> {
        self.inner.size(key).await
    }

    async fn put_blob(&self, tenant: &str, body: Bytes, max_bytes: Option<u64>) -> Result<BlobId> {
        self.inner.put_blob(tenant, body, max_bytes).await
    }

    async fn put_inbox_blob(
        &self,
        tenant: &str,
        body: Bytes,
        max_bytes: Option<u64>,
    ) -> Result<BlobId> {
        self.inner.put_inbox_blob(tenant, body, max_bytes).await
    }

    async fn get_blob(&self, tenant: &str, id: &BlobId) -> Result<Bytes> {
        self.inner.get_blob(tenant, id).await
    }

    async fn get_inbox_blob(&self, tenant: &str, id: &BlobId) -> Result<Bytes> {
        self.inner.get_inbox_blob(tenant, id).await
    }

    async fn promote_inbox_blob(&self, tenant: &str, id: &BlobId) -> Result<()> {
        self.inner.promote_inbox_blob(tenant, id).await
    }

    async fn delete_blob(&self, tenant: &str, id: &BlobId) -> Result<()> {
        self.inner.delete_blob(tenant, id).await
    }

    async fn list_blobs(&self, tenant: &str) -> Result<Vec<BlobId>> {
        self.inner.list_blobs(tenant).await
    }
}
