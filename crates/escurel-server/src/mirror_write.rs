//! The page write paths' entry into the remote store mirror.
//!
//! [`write_page`] is what `update_page` (and through it `promote_draft`) and
//! `close_session` call where they used to call `Indexer::update_page_as`.
//! Without a mirror, or for a page the mirror does not cover, it is exactly
//! that call. For a mirrored page it runs the mirror's write sequence:
//! prepare (parse, embed) and reserve under `update_page_gate`, the remote
//! write with the gate released, finalise under the gate again. The caller's
//! guard goes in and a guard comes back, so everything the caller does after
//! the write still runs under the gate.
//!
//! Lock order: `update_page_gate`, then `Indexer::write_lock`. No lock is held
//! across the remote call.

use std::sync::Arc;

use async_trait::async_trait;
use escurel_index::{Indexer, IndexerError, PreparedPage};
use escurel_mirror::{Mirror, Operation, WorkingCopy, WorkingCopyError, WriteRequest};
use tokio::sync::MutexGuard;

/// The indexer as the mirror's working copy. `prepared` is the page the
/// online write already parsed and embedded under the gate; recovery (or a
/// different page) falls back to a full `update_page_as`.
pub(crate) struct IndexerWorkingCopy<'a> {
    indexer: &'a Indexer,
    prepared: std::sync::Mutex<Option<PreparedPage>>,
}

impl<'a> IndexerWorkingCopy<'a> {
    pub(crate) fn new(indexer: &'a Indexer, prepared: Option<PreparedPage>) -> Self {
        Self {
            indexer,
            prepared: std::sync::Mutex::new(prepared),
        }
    }
}

#[async_trait]
impl WorkingCopy for IndexerWorkingCopy<'_> {
    async fn apply(
        &self,
        page_id: &str,
        content: &str,
        principal: Option<&str>,
    ) -> Result<(), WorkingCopyError> {
        let prepared = self
            .prepared
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
            .filter(|p| p.page_id() == page_id && p.content() == content);
        match prepared {
            Some(p) => self.indexer.apply_prepared(&p, principal).await?,
            None => {
                self.indexer
                    .update_page_as(page_id, content, principal)
                    .await?;
            }
        }
        Ok(())
    }
}

/// The mirror, when `page_id` is one of its pages.
pub(crate) fn mirror_for<'a>(
    state: &'a crate::server::AppState,
    page_id: &str,
) -> Option<&'a Arc<Mirror>> {
    state.mirror.as_ref().filter(|m| m.is_mirrored(page_id))
}

/// Write `content` to `page_id` as `principal`. `guard` is the caller's held
/// `update_page_gate`; the returned guard is held again. See the module
/// documentation.
pub(crate) async fn write_page<'g>(
    state: &'g crate::server::AppState,
    indexer: &Indexer,
    guard: MutexGuard<'g, ()>,
    page_id: &str,
    content: &str,
    principal: Option<&str>,
) -> (MutexGuard<'g, ()>, Result<(), IndexerError>) {
    let Some(mirror) = mirror_for(state, page_id) else {
        let written = indexer.update_page_as(page_id, content, principal).await;
        return (guard, written);
    };
    // Everything that can refuse the bytes, before the reservation.
    let prepared = match indexer.prepare_page(page_id, content).await {
        Ok(p) => p,
        Err(e) => return (guard, Err(e)),
    };
    // The page the caller's checks saw: read under the gate it still holds.
    let base = match indexer.read_page_markdown(page_id).await {
        Ok(head) => head.as_deref().map(escurel_index::drafts::content_hash),
        Err(e) => return (guard, Err(e)),
    };
    let wc = IndexerWorkingCopy::new(indexer, Some(prepared));
    let req = WriteRequest {
        page_id,
        content,
        base_sha256: base.as_deref(),
        operation: Some(Operation::Update),
        principal,
        ..WriteRequest::default()
    };
    let (guard, written) = mirror
        .write_sequence(&state.update_page_gate, guard, &req, &wc)
        .await;
    (guard, written.map(|_| ()).map_err(IndexerError::Store))
}

/// Finish or abandon journal entries a crash (or an unknown remote outcome)
/// left behind. Run at boot before serving and periodically while entries are
/// pending.
pub(crate) async fn recover(
    mirror: &Mirror,
    indexer: &Indexer,
    gate: &tokio::sync::Mutex<()>,
) -> Result<escurel_mirror::RecoverySummary, escurel_storage::StoreError> {
    let wc = IndexerWorkingCopy::new(indexer, None);
    mirror.recover(&wc, gate).await
}

/// The sweep's share: settle journal entries whose remote outcome was
/// unknown, once the remote store answers again. A no-op without a mirror or
/// without pending entries.
pub(crate) async fn recover_pending(state: &crate::server::AppState) {
    let (Some(mirror), Some(handle)) = (state.mirror.as_ref(), state.indexer.as_ref()) else {
        return;
    };
    if mirror.pending_count() == 0 {
        return;
    }
    let indexer = handle.current();
    if let Err(e) = recover(mirror, &indexer, &state.update_page_gate).await {
        tracing::warn!(error = %e, "mirror recovery sweep failed; the next tick retries");
    }
}
