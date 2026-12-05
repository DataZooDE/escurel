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
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use escurel_index::{Indexer, IndexerError, PreparedPage};
use escurel_mirror::{
    Decided, JournalEntry, Mirror, MirrorError, Operation, WorkingCopy, WorkingCopyError,
    WriteRequest,
};
use escurel_storage::StoreError;
use tokio::sync::MutexGuard;

/// The draft status a promotion closes the draft with (as `promote_draft`).
const PROMOTED: &str = "promoted";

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

    /// Close the accepted draft, exactly the one the reviewer accepted: still
    /// open and with the content hash the entry journalled. Idempotent, so
    /// recovery can run it again (a draft already closed as promoted is
    /// fine); `promote_draft` closes the same draft after the write and finds
    /// it closed. A draft closed any other way (discarded) while its
    /// promotion landed is a [`Decided::Conflict`]: the online write is not
    /// answered as a clean promotion; recovery then finalises the landed
    /// bytes and logs the conflict. A failing indexer call is an `Err`:
    /// recovery keeps the journal entry and tries again.
    async fn decide(&self, entry: &JournalEntry) -> Result<Decided, WorkingCopyError> {
        let Some(draft_id) = entry.draft_id.as_deref() else {
            return Ok(Decided::Recorded);
        };
        if !matches!(
            entry.operation,
            Operation::Accept | Operation::AcceptWithChanges
        ) {
            return Ok(Decided::Recorded);
        }
        let Some(draft) = self.indexer.get_draft(draft_id).await? else {
            tracing::warn!(draft_id, page_id = %entry.page_id, "mirror: the accepted draft is gone; nothing to close");
            return Ok(Decided::Recorded);
        };
        match draft.status.as_str() {
            "open" => {}
            PROMOTED => return Ok(Decided::Recorded),
            other => return Ok(draft_conflict(draft_id, &entry.page_id, other)),
        }
        if entry
            .draft_sha256
            .as_deref()
            .is_some_and(|sha| sha != draft.content_sha256)
        {
            tracing::warn!(draft_id, page_id = %entry.page_id, "mirror: the draft changed after it was accepted; left as it is");
            return Ok(Decided::Recorded);
        }
        let closed = self
            .indexer
            .close_draft(
                draft_id,
                PROMOTED,
                entry.reviewer.as_deref().unwrap_or_default(),
                entry.reason.as_deref().unwrap_or_default(),
            )
            .await?;
        if !closed {
            let now = self
                .indexer
                .get_draft(draft_id)
                .await?
                .map_or_else(|| "gone".to_owned(), |d| d.status);
            if now != PROMOTED {
                return Ok(draft_conflict(draft_id, &entry.page_id, &now));
            }
        }
        Ok(Decided::Recorded)
    }

    async fn draft_open(&self, draft_id: &str) -> Result<bool, WorkingCopyError> {
        Ok(self
            .indexer
            .get_draft(draft_id)
            .await?
            .is_some_and(|d| d.status == "open"))
    }
}

/// A promotion landed for a draft that was closed another way meanwhile.
fn draft_conflict(draft_id: &str, page_id: &str, status: &str) -> Decided {
    tracing::error!(
        draft_id,
        page_id,
        status,
        "mirror: a promotion landed for a draft that is no longer open"
    );
    Decided::Conflict {
        status: status.to_owned(),
    }
}

/// The mirror, when `page_id` is one of its pages.
pub(crate) fn mirror_for<'a>(
    state: &'a crate::server::AppState,
    page_id: &str,
) -> Option<&'a Arc<Mirror>> {
    state.mirror.as_ref().filter(|m| m.is_mirrored(page_id))
}

/// The draft a write accepts, for the journal and the finalise step.
pub(crate) struct DraftDecision<'a> {
    pub(crate) draft: &'a escurel_index::drafts::DraftInfo,
    /// Who accepted it (`promote_draft`'s deciding subject).
    pub(crate) reviewer: &'a str,
}

fn mirror_error(e: MirrorError) -> IndexerError {
    match e {
        MirrorError::Store(e) => IndexerError::Store(e),
        other => IndexerError::Store(StoreError::Io(std::io::Error::other(other.to_string()))),
    }
}

/// Write `content` to `page_id` as `principal`. `guard` is the caller's held
/// `update_page_gate`; the returned guard is held again. `draft` is the draft
/// the write accepts, if any: the journal carries it, and the finalise step
/// closes it. See the module documentation.
///
/// The base the remote write expects is the page the working copy holds now,
/// read under the gate the caller has held since its own base check
/// (`update_page`'s `base_sha256` / `base_version`, `close_session`'s
/// open-time hash). So it is the page the caller's checks judged.
pub(crate) async fn write_page<'g>(
    state: &'g crate::server::AppState,
    indexer: &Indexer,
    guard: MutexGuard<'g, ()>,
    page_id: &str,
    content: &str,
    principal: Option<&str>,
    draft: Option<DraftDecision<'_>>,
) -> (MutexGuard<'g, ()>, Result<(), IndexerError>) {
    let Some(mirror) = mirror_for(state, page_id) else {
        let written = indexer.update_page_as(page_id, content, principal).await;
        return (guard, written);
    };
    // A promotion decides a draft that must still be open: the write
    // sequence checks it under the gate before every reservation
    // (`WorkingCopy::draft_open`), so a discard that ran first wins and the
    // write is refused. While the write holds the page, a discard is refused
    // instead (`Mirror::draft_in_flight`).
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
    let operation = match &draft {
        None => Operation::Update,
        Some(d) if escurel_index::drafts::content_hash(content) == d.draft.content_sha256 => {
            Operation::Accept
        }
        Some(_) => Operation::AcceptWithChanges,
    };
    let req = WriteRequest {
        page_id,
        content,
        base_sha256: base.as_deref(),
        operation: Some(operation),
        principal,
        draft_id: draft.as_ref().map(|d| d.draft.draft_id.as_str()),
        draft_sha256: draft.as_ref().map(|d| d.draft.content_sha256.as_str()),
        reviewer: draft.as_ref().map(|d| d.reviewer),
        ..WriteRequest::default()
    };
    let (guard, written) = mirror
        .write_sequence(&state.update_page_gate, guard, &req, &wc)
        .await;
    (guard, written.map(|_| ()).map_err(mirror_error))
}

/// Finish or abandon journal entries a crash (or an unknown remote outcome)
/// left behind. Run at boot before serving and periodically while entries are
/// pending.
pub(crate) async fn recover(
    mirror: &Mirror,
    indexer: &Indexer,
    gate: &tokio::sync::Mutex<()>,
) -> Result<escurel_mirror::RecoverySummary, MirrorError> {
    let wc = IndexerWorkingCopy::new(indexer, None);
    mirror.recover(&wc, gate).await
}

/// The sweep's share: settle journal entries whose remote outcome was
/// unknown, once the remote store answers again, and finalise abandoned
/// writes that landed late. A no-op without a mirror or without pending
/// entries. Runs in a task of its own, one at a time, so a slow remote store
/// never holds up the other work of the shared tick.
pub(crate) fn recover_pending(state: &crate::server::AppState) {
    let Some(mirror) = state.mirror.as_ref() else {
        return;
    };
    if state.indexer.is_none() {
        return;
    }
    match mirror.pending_count() {
        Ok(0) => return,
        Ok(_) => {}
        // Run recovery anyway: it reads the same journal and reports the
        // error itself; a sweep that silently stopped would hide it.
        Err(e) => {
            tracing::warn!(error = %e, "mirror: the journal cannot be counted; running recovery");
        }
    }
    if state.mirror_sweep.swap(true, Ordering::SeqCst) {
        return; // the previous tick's recovery still runs
    }
    let state = state.clone();
    tokio::spawn(async move {
        let running = SweepRunning(Arc::clone(&state.mirror_sweep));
        if let (Some(mirror), Some(handle)) = (state.mirror.as_ref(), state.indexer.as_ref()) {
            let indexer = handle.current();
            if let Err(e) = recover(mirror, &indexer, &state.update_page_gate).await {
                tracing::warn!(error = %e, "mirror recovery sweep failed; the next tick retries");
            }
        }
        drop(running);
    });
}

/// Clears the sweep's running flag when its task ends, panics included.
struct SweepRunning(Arc<AtomicBool>);

impl Drop for SweepRunning {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}
