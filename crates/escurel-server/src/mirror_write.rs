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
//! **Store proposals.** A direct edit found in the remote store is filed as a
//! draft of origin `store` ([`IndexerWorkingCopy::file_proposal`]). Accepting
//! it unchanged takes the observed version over without a remote write;
//! accepting it with changes writes the correction back, and
//! [`reject_proposal`] writes the accepted version back, both conditional on
//! the version the reviewer saw.
//!
//! Lock order: `update_page_gate`, then `Indexer::write_lock`. No lock is held
//! across the remote call.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use escurel_index::drafts::{DraftInfo, NewDraft, ORIGIN_STORE, content_hash};
use escurel_index::{Indexer, IndexerError, PreparedPage};
use escurel_mirror::{
    Decided, Filed, JournalEntry, JournalKind, Mirror, MirrorError, Operation, StoreProposal,
    WorkingCopy, WorkingCopyError, WriteRequest,
};
use escurel_storage::StoreError;
use tokio::sync::MutexGuard;

/// The draft status a promotion closes the draft with (as `promote_draft`).
const PROMOTED: &str = "promoted";
/// The draft status a rejection (and a superseded store proposal) closes with.
const DISCARDED: &str = "discarded";

/// The author a store proposal is filed under. Not a subject any token
/// holds: separation of duties for a store proposal is by its editors.
pub(crate) const STORE_AUTHOR: &str = "escurel:remote-store";

/// Why a store proposal was closed when a newer version replaced it.
const SUPERSEDED: &str = "superseded: the file changed again in the remote store";

/// The indexer as the mirror's working copy. `prepared` is the page the
/// online write already parsed and embedded under the gate; recovery (or a
/// different page) falls back to a full `update_page_as`. `state` is the
/// running gateway (for the review events' broadcast and the lint mode);
/// `None` at boot, where recovery runs before anything is served.
pub struct IndexerWorkingCopy<'a> {
    indexer: &'a Indexer,
    prepared: std::sync::Mutex<Option<PreparedPage>>,
    state: Option<&'a crate::server::AppState>,
    /// Announcing a decision failed (the mirror keeps the entry for
    /// recovery); the online write answers `announced: false`.
    announce_failed: AtomicBool,
    /// When `true` (used by `PeerMirror`), applying `archived: true` markdown
    /// delegates to `Indexer::delete_page` so the page is retracted from search/index
    /// while retaining the `archived: true` audit husk in the lane.
    retract_on_archived: bool,
}

impl<'a> IndexerWorkingCopy<'a> {
    pub fn new(indexer: &'a Indexer, prepared: Option<PreparedPage>) -> Self {
        Self {
            indexer,
            prepared: std::sync::Mutex::new(prepared),
            state: None,
            announce_failed: AtomicBool::new(false),
            retract_on_archived: false,
        }
    }

    pub(crate) fn with_state(mut self, state: &'a crate::server::AppState) -> Self {
        self.state = Some(state);
        self
    }

    #[must_use]
    pub fn with_retract_on_archived(mut self, retract: bool) -> Self {
        self.retract_on_archived = retract;
        self
    }

    /// The review event of a decision this working copy recorded, and for an
    /// acceptance the assignment of the draft's inbox event: also when
    /// recovery finished the decision. Both idempotent (the review event's id
    /// names the draft and the transition; assigning to the same page again
    /// is a no-op), so the online `promote_draft` doing the same, or recovery
    /// announcing again, is harmless. A failure to store either is an `Err`
    /// (the journal entry stays and recovery announces again), except an
    /// inbox event that is gone or assigned elsewhere: trying again cannot
    /// change that, so it is logged.
    async fn announce_decision(
        &self,
        draft: &DraftInfo,
        status: &str,
        reviewer: &str,
        reason: &str,
    ) -> Result<(), IndexerError> {
        let title = if status == PROMOTED {
            "draft-promoted"
        } else {
            "draft-discarded"
        };
        crate::mcp::try_draft_review_event(
            self.state.map(|s| &s.events_tx),
            self.indexer,
            title,
            draft,
            reviewer,
            reason,
        )
        .await?;
        if status != PROMOTED {
            return Ok(());
        }
        let Some(event_id) = draft.event_id.as_deref().filter(|e| !e.is_empty()) else {
            return Ok(());
        };
        match self
            .indexer
            .assign_event(event_id, &draft.target_page_id)
            .await
        {
            Ok(()) => {
                if let Some(state) = self.state
                    && let Ok(Some(stored)) = self.indexer.get_event(event_id).await
                {
                    let _ = state.assigned_tx.send(Arc::new(stored));
                }
                Ok(())
            }
            Err(
                e
                @ (IndexerError::EventNotFound { .. } | IndexerError::EventAlreadyAssigned { .. }),
            ) => {
                tracing::warn!(
                    draft_id = %draft.draft_id,
                    event_id,
                    error = %e,
                    "mirror: accepted a draft but could not retire its event"
                );
                Ok(())
            }
            Err(e) => Err(e),
        }
    }

    /// Why `content` cannot be a store proposal for `page_id` (the problem
    /// list's reason), or `None`.
    async fn proposal_problem(
        &self,
        page_id: &str,
        content: &str,
    ) -> Result<Option<String>, IndexerError> {
        let proposed = match escurel_md::parse(content) {
            Ok(d) => d,
            Err(e) => return Ok(Some(format!("the header cannot be read: {e}"))),
        };
        // The page is identified by the remote file, not by what the file
        // says: a changed id or kind is not this page any more.
        if let Some(current) = self.indexer.read_page_markdown(page_id).await?
            && let Ok(accepted) = escurel_md::parse(&current)
        {
            for key in ["id", "skill"] {
                let was = accepted
                    .frontmatter
                    .fields
                    .get(key)
                    .and_then(escurel_md::YamlValue::as_str);
                let now = proposed
                    .frontmatter
                    .fields
                    .get(key)
                    .and_then(escurel_md::YamlValue::as_str);
                if was != now {
                    return Ok(Some(format!("`{key}` changed from {was:?} to {now:?}")));
                }
            }
        }
        let issues = self.indexer.validate(Some(page_id), content).await?;
        let lint = self.state.map(|s| s.autonomy_lint).unwrap_or_default();
        let mut blocking: Vec<String> = crate::mcp::blocking_issues_in(lint, &issues)
            .into_iter()
            .map(|i| format!("{}@{}: {}", i.code, i.location, i.message))
            .collect();
        // A required field deleted: the draft path's stricter line.
        blocking.extend(
            issues
                .iter()
                .filter(|i| {
                    i.severity == escurel_index::Severity::Error
                        && i.code == "frontmatter_required_key_missing"
                })
                .map(|i| format!("{}@{}: {}", i.code, i.location, i.message)),
        );
        blocking.dedup();
        Ok((!blocking.is_empty()).then(|| blocking.join("; ")))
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
        if prepared.is_none()
            && self.retract_on_archived
            && escurel_index::drafts::content_is_archived(content)
        {
            let _ = self.indexer.delete_page(page_id).await?;
            return Ok(());
        }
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

    /// Close the decided draft, exactly the one the reviewer decided: still
    /// open and with the content hash the entry journalled. An acceptance
    /// closes it `promoted`; a rejection of a store proposal closes it
    /// `discarded` with the reviewer's reason. Idempotent, so recovery can
    /// run it again (a draft already closed that way is fine); `promote_draft`
    /// closes the same draft after the write and finds it closed. A draft
    /// closed any other way while its decision landed is a
    /// [`Decided::Conflict`]: the online write is not answered as a clean
    /// decision; recovery then finalises the landed bytes and logs the
    /// conflict. A failing indexer call is an `Err`: recovery keeps the
    /// journal entry and tries again. The decision is announced by
    /// [`WorkingCopy::announce`], which the mirror calls next.
    async fn decide(&self, entry: &JournalEntry) -> Result<Decided, WorkingCopyError> {
        let Some(draft_id) = entry.draft_id.as_deref() else {
            return Ok(Decided::Recorded);
        };
        let (status, reason) = match entry.operation {
            Operation::Accept | Operation::AcceptWithChanges => (PROMOTED, ""),
            Operation::Reject => (DISCARDED, entry.reason.as_deref().unwrap_or_default()),
            _ => return Ok(Decided::Recorded),
        };
        let Some(draft) = self.indexer.get_draft(draft_id).await? else {
            tracing::warn!(draft_id, page_id = %entry.page_id, "mirror: the decided draft is gone; nothing to close");
            return Ok(Decided::Recorded);
        };
        match draft.status.as_str() {
            "open" => {}
            s if s == status => return Ok(Decided::Recorded),
            other => return Ok(draft_conflict(draft_id, &entry.page_id, other)),
        }
        if entry
            .draft_sha256
            .as_deref()
            .is_some_and(|sha| sha != draft.content_sha256)
        {
            tracing::warn!(draft_id, page_id = %entry.page_id, "mirror: the draft changed after it was decided; left as it is");
            return Ok(Decided::Recorded);
        }
        let reviewer = entry.reviewer.as_deref().unwrap_or_default();
        let closed = self
            .indexer
            .close_draft(draft_id, status, reviewer, reason)
            .await?;
        if !closed {
            let now = self
                .indexer
                .get_draft(draft_id)
                .await?
                .map_or_else(|| "gone".to_owned(), |d| d.status);
            if now != status {
                return Ok(draft_conflict(draft_id, &entry.page_id, &now));
            }
        }
        Ok(Decided::Recorded)
    }

    /// Announce the decision `entry` carries (review event, inbox
    /// assignment), when the draft holds it: also when it was recorded before
    /// a crash and not announced. Idempotent.
    async fn announce(&self, entry: &JournalEntry) -> Result<(), WorkingCopyError> {
        let Some(draft_id) = entry.draft_id.as_deref() else {
            return Ok(());
        };
        let status = match entry.operation {
            Operation::Accept | Operation::AcceptWithChanges => PROMOTED,
            Operation::Reject => DISCARDED,
            _ => return Ok(()),
        };
        let Some(draft) = self.indexer.get_draft(draft_id).await? else {
            return Ok(());
        };
        let reviewer = entry.reviewer.as_deref().unwrap_or_default();
        // Only the decision this entry recorded: the draft closed with this
        // status by this reviewer.
        if draft.status != status || draft.decided_by != reviewer {
            return Ok(());
        }
        let reason = entry.reason.as_deref().unwrap_or_default();
        if let Err(e) = self
            .announce_decision(&draft, status, reviewer, reason)
            .await
        {
            self.announce_failed.store(true, Ordering::SeqCst);
            return Err(e.into());
        }
        Ok(())
    }

    async fn accepted(&self, page_id: &str) -> Result<Option<String>, WorkingCopyError> {
        Ok(self.indexer.read_page_markdown(page_id).await?)
    }

    /// Every instance page in the lane; the mirror keeps those it covers.
    async fn mirrored_pages(&self) -> Result<Vec<String>, WorkingCopyError> {
        let prefix = escurel_storage::Key::new(self.indexer.tenant(), "markdown/instances/")?;
        match self.indexer.lane_store().list(&prefix).await {
            Ok(keys) => Ok(keys.into_iter().map(|k| k.path().to_owned()).collect()),
            Err(StoreError::NotFound(_)) => Ok(Vec::new()),
            Err(e) => Err(e.into()),
        }
    }

    /// The accepted page stamped `archived: true`, as `delete_page` stamps it.
    async fn archived(&self, content: &str) -> Result<Option<String>, WorkingCopyError> {
        Ok(Some(escurel_md::set_frontmatter_bool(
            content, "archived", true,
        )?))
    }

    async fn draft_open(&self, draft_id: &str) -> Result<bool, WorkingCopyError> {
        Ok(self
            .indexer
            .get_draft(draft_id)
            .await?
            .is_some_and(|d| d.status == "open"))
    }

    /// The draft's author, whoever an agent author acted for, the requester
    /// of its run, every member who filed it and its further authors.
    async fn draft_people(&self, draft_id: &str) -> Result<Vec<String>, WorkingCopyError> {
        let Some(d) = self.indexer.get_draft(draft_id).await? else {
            return Ok(Vec::new());
        };
        let mut people: Vec<String> = Vec::new();
        for p in std::iter::once(d.author.as_str())
            .chain(d.minted_by.as_deref())
            .chain(d.requested_by.as_deref())
            .chain(d.filed_by.iter().map(String::as_str))
            .chain(d.authors.iter().map(String::as_str))
        {
            let p = p.trim();
            if !p.is_empty() && p != STORE_AUTHOR && !people.iter().any(|x| x == p) {
                people.push(p.to_owned());
            }
        }
        Ok(people)
    }

    /// File the observed version as the page's store proposal: a draft of
    /// origin `store` by [`STORE_AUTHOR`], based on the accepted page.
    ///
    /// Everyone involved is carried forward, nobody is dropped: the editors
    /// of every open store proposal of the page (normally one; two after a
    /// crash between filing a replacement and closing the replaced one) and
    /// the ledger's; their further authors, and whoever filed them. A
    /// proposal that already holds these bytes and these people is answered
    /// again (idempotent). Otherwise a new one is created FIRST and the open
    /// ones are closed as superseded after, so a crash in between leaves two
    /// open proposals (the next filing settles them), never none with the
    /// people only in memory. Whoever filed a replaced proposal stays
    /// `filed_by` when the bytes did not change, and becomes one of the
    /// further `authors` when they did (they took on other bytes). Bytes that
    /// cannot be a page (an unreadable header, a changed `id` or `skill`, a
    /// blocking validation issue) are a problem instead.
    async fn file_proposal(&self, p: &StoreProposal<'_>) -> Result<Filed, WorkingCopyError> {
        let open = self
            .indexer
            .open_drafts_for_page_of(p.page_id, ORIGIN_STORE)
            .await?;
        let sha = content_hash(p.content);
        let push = |into: &mut Vec<String>, from: &[String]| {
            for e in from {
                if !into.contains(e) {
                    into.push(e.clone());
                }
            }
        };
        let mut editors: Vec<String> = Vec::new();
        let mut authors: Vec<String> = Vec::new();
        let mut filed_by: Vec<String> = Vec::new();
        let mut complete = p.editors_complete;
        for o in &open {
            push(&mut editors, &o.editors);
            push(&mut authors, &o.authors);
            complete = complete && o.editors_complete;
            if o.content_sha256 == sha {
                push(&mut filed_by, &o.filed_by);
            } else {
                push(&mut authors, &o.filed_by);
            }
        }
        push(&mut editors, p.editors);
        push(&mut authors, p.authors);
        // The newest open proposal stands when it already holds all of it.
        if let [current, ..] = open.as_slice()
            && current.content_sha256 == sha
            && open.len() == 1
            && editors.iter().all(|e| current.editors.contains(e))
            && authors.iter().all(|a| current.authors.contains(a))
            && current.editors_complete == complete
            && current.notices == p.notices
        {
            return Ok(Filed::Draft(current.draft_id.clone()));
        }
        if let Some(problem) = self.proposal_problem(p.page_id, p.content).await? {
            return Ok(Filed::Problem(problem));
        }
        let stored = self
            .indexer
            .create_draft(NewDraft {
                target_page_id: p.page_id.to_owned(),
                content: p.content.to_owned(),
                // A new object has no accepted page: `""` is the create
                // sentinel (promoting it creates the page).
                base_sha256: Some(if p.new_object {
                    String::new()
                } else {
                    p.base_sha256.to_owned()
                }),
                author: STORE_AUTHOR.to_owned(),
                origin: Some(ORIGIN_STORE.to_owned()),
                editors,
                editors_complete: complete,
                filed_by,
                authors,
                notices: p.notices.to_vec(),
                ..NewDraft::default()
            })
            .await?;
        crate::mcp::draft_review_event(
            self.state.map(|s| &s.events_tx),
            self.indexer,
            "draft-created",
            &stored,
            STORE_AUTHOR,
            "",
        )
        .await;
        for o in &open {
            if self
                .indexer
                .close_draft(&o.draft_id, DISCARDED, STORE_AUTHOR, SUPERSEDED)
                .await?
            {
                crate::mcp::draft_review_event(
                    self.state.map(|s| &s.events_tx),
                    self.indexer,
                    "draft-discarded",
                    o,
                    STORE_AUTHOR,
                    SUPERSEDED,
                )
                .await;
            }
        }
        tracing::info!(page_id = %p.page_id, draft_id = %stored.draft_id, new_object = p.new_object, replaced = ?open.iter().map(|o| o.draft_id.as_str()).collect::<Vec<_>>(), notices = ?p.notices, "mirror: a direct edit is filed as a store proposal");
        Ok(Filed::Draft(stored.draft_id))
    }

    /// Close a proposal for a new object whose file left the remote folder
    /// before a decision, as discarded by [`STORE_AUTHOR`]. Idempotent.
    async fn withdraw_proposal(
        &self,
        draft_id: &str,
        reason: &str,
    ) -> Result<(), WorkingCopyError> {
        let Some(draft) = self.indexer.get_draft(draft_id).await? else {
            return Ok(());
        };
        if draft.status == "open"
            && self
                .indexer
                .close_draft(draft_id, DISCARDED, STORE_AUTHOR, reason)
                .await?
        {
            crate::mcp::draft_review_event(
                self.state.map(|s| &s.events_tx),
                self.indexer,
                "draft-discarded",
                &draft,
                STORE_AUTHOR,
                reason,
            )
            .await;
        }
        Ok(())
    }
}

/// A decision landed for a draft that was closed another way meanwhile.
fn draft_conflict(draft_id: &str, page_id: &str, status: &str) -> Decided {
    tracing::error!(
        draft_id,
        page_id,
        status,
        "mirror: a draft decision landed for a draft that is no longer open"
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

/// A page write that landed.
pub(crate) struct Written {
    /// The decision the write carried is announced (review event, inbox
    /// assignment). `false` when announcing failed after the page and the
    /// decision landed: the mirror keeps its journal entry and recovery
    /// announces it. Always `true` for a write that decides nothing.
    pub(crate) announced: bool,
}

/// The draft a write accepts, for the journal and the finalise step.
pub(crate) struct DraftDecision<'a> {
    pub(crate) draft: &'a DraftInfo,
    /// Who accepted it (`promote_draft`'s deciding subject).
    pub(crate) reviewer: &'a str,
}

fn mirror_error(e: MirrorError) -> IndexerError {
    match e {
        MirrorError::Store(e) => IndexerError::Store(e),
        // The caller's mistake, not the gateway's: a typed answer
        // (`store_codec`), not an internal error.
        MirrorError::Codec(c) => IndexerError::Store(StoreError::Codec(match c {
            escurel_mirror::CodecError::NoFields => {
                "the page has no front matter, and the remote store holds a page's fields in a \
                 field block made from it"
                    .to_owned()
            }
            other => other.to_string(),
        })),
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
///
/// Accepting a store proposal unchanged writes nothing to the remote store
/// (it holds those bytes); accepting it with changes writes them conditional
/// on the observed version the reviewer saw.
pub(crate) async fn write_page<'g>(
    state: &'g crate::server::AppState,
    indexer: &Indexer,
    guard: MutexGuard<'g, ()>,
    page_id: &str,
    content: &str,
    principal: Option<&str>,
    draft: Option<DraftDecision<'_>>,
) -> (MutexGuard<'g, ()>, Result<Written, IndexerError>) {
    let Some(mirror) = mirror_for(state, page_id) else {
        if let Some(peer) = state
            .peer_mirror
            .as_ref()
            .filter(|p| p.scope().is_mirrored(page_id))
        {
            let prepared = match indexer.prepare_page(page_id, content).await {
                Ok(p) => p,
                Err(e) => return (guard, Err(e)),
            };
            let wc = IndexerWorkingCopy::new(indexer, Some(prepared))
                .with_state(state)
                .with_retract_on_archived(true);
            drop(guard);
            let push_res = peer.push_page(&wc, page_id, content, principal).await;
            let guard = state.update_page_gate.lock().await;
            match push_res {
                Ok(_) => {
                    crate::local_mode::refresh_peer_sync_status(
                        state.peer_sync_status.as_ref(),
                        peer,
                        page_id,
                        None,
                    )
                    .await;
                    return (guard, Ok(Written { announced: true }));
                }
                Err(MirrorError::Store(StoreError::Unavailable(why))) => {
                    tracing::warn!(
                        page_id,
                        error = %why,
                        "peer mirror offline during update_page; saving locally for later reconciliation"
                    );
                    crate::local_mode::refresh_peer_sync_status(
                        state.peer_sync_status.as_ref(),
                        peer,
                        page_id,
                        Some(why),
                    )
                    .await;
                    let written = indexer.update_page_as(page_id, content, principal).await;
                    return (guard, written.map(|()| Written { announced: true }));
                }
                Err(e) => {
                    crate::local_mode::refresh_peer_sync_status(
                        state.peer_sync_status.as_ref(),
                        peer,
                        page_id,
                        Some(e.to_string()),
                    )
                    .await;
                    return (guard, Err(mirror_error(e)));
                }
            }
        }
        let written = indexer.update_page_as(page_id, content, principal).await;
        return (guard, written.map(|()| Written { announced: true }));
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
        Ok(head) => head.as_deref().map(content_hash),
        Err(e) => return (guard, Err(e)),
    };
    let wc = IndexerWorkingCopy::new(indexer, Some(prepared)).with_state(state);
    let unchanged = draft
        .as_ref()
        .is_some_and(|d| content_hash(content) == d.draft.content_sha256);
    let operation = match &draft {
        None => Operation::Update,
        Some(_) if unchanged => Operation::Accept,
        Some(_) => Operation::AcceptWithChanges,
    };
    let kind = match &draft {
        Some(d) if d.draft.is_store_proposal() && unchanged => JournalKind::Adopt,
        Some(d) if d.draft.is_store_proposal() => JournalKind::Proposal,
        _ => JournalKind::Write,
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
        editors: draft
            .as_ref()
            .map(|d| d.draft.editors.clone())
            .unwrap_or_default(),
        kind,
        ..WriteRequest::default()
    };
    let (guard, written) = mirror
        .write_sequence(&state.update_page_gate, guard, &req, &wc)
        .await;
    let announced = !wc.announce_failed.load(Ordering::SeqCst);
    (
        guard,
        written.map(|_| Written { announced }).map_err(mirror_error),
    )
}

/// Soft-delete `page_id` in the local indexer and propagate deletion to
/// `state.peer_mirror` when active for `page_id`.
pub(crate) async fn delete_page(
    state: &crate::server::AppState,
    indexer: &Indexer,
    page_id: &str,
) -> Result<bool, IndexerError> {
    let deleted = indexer.delete_page(page_id).await?;
    if deleted
        && let Some(peer) = state
            .peer_mirror
            .as_ref()
            .filter(|p| p.scope().is_mirrored(page_id))
    {
        let wc = IndexerWorkingCopy::new(indexer, None)
            .with_state(state)
            .with_retract_on_archived(true);
        match peer.push_delete(&wc, page_id).await {
            Ok(_) => {
                crate::local_mode::refresh_peer_sync_status(
                    state.peer_sync_status.as_ref(),
                    peer,
                    page_id,
                    None,
                )
                .await;
            }
            Err(e) => {
                tracing::warn!(
                    page_id,
                    error = %e,
                    "peer mirror push_delete failed; local soft-archive kept"
                );
                crate::local_mode::refresh_peer_sync_status(
                    state.peer_sync_status.as_ref(),
                    peer,
                    page_id,
                    Some(e.to_string()),
                )
                .await;
            }
        }
    }
    Ok(deleted)
}

/// Reject the store proposal `draft` of a mirrored page: write the accepted
/// version (what the working copy holds) back to the remote store through
/// the write sequence, conditional on the observed version the reviewer saw,
/// then close the proposal as discarded with `reason` and unlock the page.
/// If the write back fails, the proposal stays open (and the page locked);
/// a newer version found instead replaces the proposal (`store_changed`).
/// The caller has checked that `reviewer` may review the page.
pub(crate) async fn reject_proposal(
    state: &crate::server::AppState,
    indexer: &Indexer,
    draft: &DraftInfo,
    reviewer: &str,
    reason: &str,
    principal: Option<&str>,
) -> Result<(), IndexerError> {
    let page_id = draft.target_page_id.as_str();
    let mirror = mirror_for(state, page_id).ok_or_else(|| {
        IndexerError::Store(StoreError::Io(std::io::Error::other(format!(
            "{page_id} is not a mirrored page"
        ))))
    })?;
    let guard = state.update_page_gate.lock().await;
    let wc = IndexerWorkingCopy::new(indexer, None).with_state(state);
    let Some(accepted) = indexer.read_page_markdown(page_id).await? else {
        // A proposal for a new object: its file leaves the remote folder
        // (moved to `archive/`, or trashed where the store cannot move it).
        let req = WriteRequest {
            page_id,
            content: "",
            base_sha256: None,
            operation: Some(Operation::Reject),
            principal,
            draft_id: Some(&draft.draft_id),
            draft_sha256: Some(&draft.content_sha256),
            reviewer: Some(reviewer),
            reason: Some(reason),
            editors: draft.editors.clone(),
            kind: JournalKind::Dismiss,
        };
        let (guard, written) = mirror
            .write_sequence(&state.update_page_gate, guard, &req, &wc)
            .await;
        drop(guard);
        return written.map(|_| ()).map_err(mirror_error);
    };
    let base = content_hash(&accepted);
    let req = WriteRequest {
        page_id,
        content: &accepted,
        base_sha256: Some(&base),
        operation: Some(Operation::Reject),
        principal,
        draft_id: Some(&draft.draft_id),
        draft_sha256: Some(&draft.content_sha256),
        reviewer: Some(reviewer),
        reason: Some(reason),
        editors: draft.editors.clone(),
        kind: JournalKind::Proposal,
    };
    let (guard, written) = mirror
        .write_sequence(&state.update_page_gate, guard, &req, &wc)
        .await;
    drop(guard);
    written.map(|_| ()).map_err(mirror_error)
}

/// Why a store proposal is closed when the accepted version was restored
/// over its file.
const RESTORED: &str = "superseded: the accepted version was restored in the remote store";

/// Write the accepted version of a mirrored page that is a problem (an
/// unreadable file, a changed header) back over its file, conditional on its
/// observed version, or as a new file when it is gone; then close any store
/// proposal of the page that is still open (it held the problem's bytes).
/// The caller holds `guard` (`update_page_gate`) and has checked under it
/// that `principal` may do this; the page is reserved under that guard, and
/// the gate is released for the remote write as for every mirrored write.
pub(crate) async fn restore_page<'g>(
    state: &'g crate::server::AppState,
    indexer: &Indexer,
    page_id: &str,
    principal: Option<&str>,
    guard: tokio::sync::MutexGuard<'g, ()>,
) -> Result<(), IndexerError> {
    let mirror = mirror_for(state, page_id).ok_or_else(|| {
        IndexerError::Store(StoreError::Io(std::io::Error::other(format!(
            "{page_id} is not a mirrored page"
        ))))
    })?;
    let Some(accepted) = indexer.read_page_markdown(page_id).await? else {
        let key = mirror
            .remote_key_of(page_id)
            .ok_or_else(|| mirror_error(MirrorError::NotMirrored(page_id.to_owned())))?;
        return Err(IndexerError::Store(StoreError::Changed(key)));
    };
    let wc = IndexerWorkingCopy::new(indexer, None).with_state(state);
    let (guard, restored) = mirror
        .restore(
            &state.update_page_gate,
            guard,
            page_id,
            &accepted,
            principal,
            &wc,
        )
        .await;
    restored.map_err(mirror_error)?;
    for open in indexer
        .open_drafts_for_page_of(page_id, ORIGIN_STORE)
        .await?
    {
        if indexer
            .close_draft(&open.draft_id, DISCARDED, STORE_AUTHOR, RESTORED)
            .await?
        {
            crate::mcp::draft_review_event(
                Some(&state.events_tx),
                indexer,
                "draft-discarded",
                &open,
                STORE_AUTHOR,
                RESTORED,
            )
            .await;
        }
    }
    drop(guard);
    Ok(())
}

/// One run of the sync job, now (the `store_sync` tool, and the timer).
pub(crate) async fn sync_now(
    state: &crate::server::AppState,
) -> Result<escurel_mirror::SyncReport, MirrorError> {
    let (Some(mirror), Some(handle)) = (state.mirror.as_ref(), state.indexer.as_ref()) else {
        return Err(MirrorError::StartRefused(
            "this gateway mirrors nothing".to_owned(),
        ));
    };
    let indexer = handle.current();
    let wc = IndexerWorkingCopy::new(&indexer, None).with_state(state);
    mirror.sync(&wc, &state.update_page_gate).await
}

/// Run (or resume) the first copy of the working copy's pages into the
/// remote folder now (the `store_seed` tool, and the task spawned at boot).
pub(crate) async fn seed_now(
    state: &crate::server::AppState,
) -> Result<escurel_mirror::SeedReport, MirrorError> {
    let (Some(mirror), Some(handle)) = (state.mirror.as_ref(), state.indexer.as_ref()) else {
        return Err(MirrorError::StartRefused(
            "this gateway mirrors nothing".to_owned(),
        ));
    };
    let indexer = handle.current();
    let wc = IndexerWorkingCopy::new(&indexer, None).with_state(state);
    mirror.seed(&wc, &state.update_page_gate).await
}

/// At boot, once serving: a first copy into the folder that has not
/// finished runs on a task of its own, so readiness does not wait for it.
/// A copy that stops is resumed by the sync job (and `store_seed`).
pub(crate) fn spawn_seed(state: &crate::server::AppState) {
    let Some(mirror) = state.mirror.as_ref() else {
        return;
    };
    match mirror.seeding() {
        Ok(Some(_)) => {}
        Ok(None) => return,
        Err(e) => {
            tracing::warn!(error = %e, "mirror: cannot tell whether a first copy is unfinished");
            return;
        }
    }
    let state = state.clone();
    tokio::spawn(async move {
        match seed_now(&state).await {
            Ok(report) if report.finished => {
                tracing::info!(
                    pages = report.done,
                    "mirror: the first copy into the remote folder is done"
                );
            }
            Ok(report) => {
                tracing::warn!(done = report.done, total = report.total, stopped = ?report.stopped, "mirror: the first copy into the remote folder is not finished; the sync job resumes it");
            }
            Err(e) => {
                tracing::warn!(error = %e, "mirror: the first copy into the remote folder failed; the sync job resumes it");
            }
        }
    });
}

/// The timer's run of the sync job: failures are logged, the next tick
/// tries again.
pub(crate) async fn sync_tick(state: &crate::server::AppState) {
    match sync_now(state).await {
        Ok(report) => {
            if let Some(why) = &report.paused {
                tracing::error!(reason = %why, "mirror: the sync job is paused until an operator resumes it (store_resume)");
            }
        }
        Err(e) => {
            tracing::warn!(error = %e, "mirror: the sync run failed; the next tick tries again")
        }
    }
}

/// Finish or abandon journal entries a crash (or an unknown remote outcome)
/// left behind. Run at boot before serving (no `state`) and periodically
/// while entries are pending.
pub(crate) async fn recover(
    mirror: &Mirror,
    indexer: &Indexer,
    gate: &tokio::sync::Mutex<()>,
    state: Option<&crate::server::AppState>,
) -> Result<escurel_mirror::RecoverySummary, MirrorError> {
    let mut wc = IndexerWorkingCopy::new(indexer, None);
    if let Some(state) = state {
        wc = wc.with_state(state);
    }
    mirror.recover(&wc, gate).await
}

/// The sweep's share: settle journal entries whose remote outcome was
/// unknown, once the remote store answers again, finalise abandoned writes
/// that landed late, and file direct edits that have no store proposal. A
/// no-op without a mirror, or with nothing pending and nothing unfiled. Runs
/// in a task of its own, one at a time, so a slow remote store never holds up
/// the other work of the shared tick.
pub(crate) fn recover_pending(state: &crate::server::AppState) {
    let Some(mirror) = state.mirror.as_ref() else {
        return;
    };
    if state.indexer.is_none() {
        return;
    }
    // Recovery runs only once the folder is ours: not for a folder another
    // deployment owns, one not attached yet, or a start that found the store
    // down before it could claim the marker.
    if !matches!(
        mirror.access(),
        escurel_mirror::Access::Writable
            | escurel_mirror::Access::Unavailable { claimed: true, .. }
    ) {
        return;
    }
    // Pending journal entries, or a direct edit whose store proposal was
    // never filed: recovery settles the one and files the other.
    match mirror
        .pending_count()
        .and_then(|n| Ok(n + mirror.unfiled_count()?))
    {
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
            if let Err(e) = recover(mirror, &indexer, &state.update_page_gate, Some(&state)).await {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A page the remote store's codec cannot hold is the caller's mistake:
    /// `store_codec`, not an internal error.
    #[test]
    fn a_codec_refusal_is_a_typed_caller_error() {
        let e = mirror_error(MirrorError::Codec(escurel_mirror::CodecError::NoFields));
        assert!(
            matches!(&e, IndexerError::Store(StoreError::Codec(why)) if why.contains("front matter")),
            "{e:?}"
        );
        let rpc = crate::mcp::write_error_for_tests("update_page", &e);
        assert_eq!(
            rpc["data"]["code"],
            serde_json::json!("store_codec"),
            "{rpc}"
        );
        assert_eq!(rpc["data"]["retryable"], serde_json::json!(false), "{rpc}");
    }
}
