//! Held writes: `create_draft`, `list_drafts`, `promote_draft`, `discard_draft`.
//!
//! The third piece of the human-in-the-loop gate. escurel already had the
//! other two — a skill declares `autonomy: auto|review|confirm`
//! (`escurel-index/src/read.rs`), and a write can be approved against exact
//! bytes (`update_page`'s `base_sha256`, #354) — but nothing in between:
//! there was nowhere to put a change that is finished and not yet wanted, so
//! an agent could only write or not write. Consumers filled the gap
//! privately, which put consumer-shaped objects in the knowledge base and
//! made "what is waiting for me?" a question only that consumer could answer.
//!
//! Two rules give this surface its safety, and both are enforced here rather
//! than documented:
//!
//! 1. **A draft may not stage a write its author could never make.** The
//!    write ACL runs at `create_draft`, against the target and the proposed
//!    content, exactly as `update_page` runs it. Deferring the check to
//!    promotion would let an unauthorised author queue work that a
//!    reviewer's authority then lands.
//! 2. **Promotion goes through `update_page`.** It is not a second write
//!    path: `promote_draft` re-enters `tool_update_page` with the draft's
//!    bytes and its `base_sha256`, so the layer/backend/curator guards, the
//!    validation, the CAS, the lake publish and the provenance stamp all
//!    apply at the moment bytes actually land — under the approver's
//!    identity, which is whose authority the write is made on.

use super::*;
use escurel_index::drafts::{DraftInfo, NewDraft};
use escurel_index::{EventKind, NewEvent};

#[derive(Deserialize)]
pub(super) struct CreateDraftArgs {
    target_page_id: String,
    /// The whole proposed markdown. Optional only with `write_back` (the change is then all there is).
    #[serde(default)]
    content: String,
    /// A change to an external row: `{patch: {column: value}, base_etag}`. The server writes it into
    /// the frontmatter of `content` (or builds a minimal row page when there is none); a human's
    /// promotion is what sends it.
    #[serde(default)]
    write_back: Option<Value>,
    /// The target's `content_sha256` when the draft was written, as published
    /// by `expand`; `""` means "no page yet" (the create case). Carried
    /// verbatim into `update_page`'s CAS at promotion, so a target that moved
    /// underneath a pending draft conflicts instead of being clobbered.
    #[serde(default)]
    base_sha256: Option<String>,
    /// The inbox event this draft answers, when it answers one.
    #[serde(default)]
    event_id: Option<String>,
    /// Join an existing changeset (#509 §1) — the id a previous
    /// `create_draft` in this run returned.
    #[serde(default)]
    changeset_id: Option<String>,
    /// Start a changeset: the server mints the id and returns it on the
    /// stored draft. Mutually exclusive with `changeset_id`; a client that
    /// sends both has two different intentions and is told so rather than
    /// having one silently win.
    #[serde(default)]
    new_changeset: bool,
    /// Optional lease fence: the write is stored only while this holder still owns the lease page.
    #[serde(default)]
    lease: Option<LeaseFenceArgs>,
}

/// `lease: {page_id, holder}` — see [`escurel_index::LEASE_FENCE`].
#[derive(Deserialize)]
struct LeaseFenceArgs {
    page_id: String,
    holder: String,
}

/// Take the page-write gate and check the lease, when a fence was sent. The returned guard must
/// be held across the write the fence protects: a takeover updates the lease page through the
/// same gate, so it cannot interleave. `Err(refusal)` is the tool result to return.
async fn lease_gate<'a>(
    state: &'a crate::server::AppState,
    indexer: &Indexer,
    fence: Option<&LeaseFenceArgs>,
) -> Result<Option<tokio::sync::MutexGuard<'a, ()>>, Value> {
    let Some(fence) = fence else {
        return Ok(None);
    };
    let guard = state.update_page_gate.lock().await;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let current = indexer
        .lease_is_current(&fence.page_id, &fence.holder, now)
        .await
        .unwrap_or(false);
    if current {
        Ok(Some(guard))
    } else {
        Err(json!({"ok": false, "issues": [{
            "severity": "error",
            "code": escurel_index::LEASE_FENCE,
            "location": "lease",
            "message": "the holder no longer owns a current lease on that page",
        }]}))
    }
}

#[derive(Deserialize)]
pub(super) struct ListDraftsArgs {
    #[serde(default)]
    limit: Option<usize>,
    #[serde(default)]
    cursor: Option<String>,
    /// Optional RFC 3339 lower bound (`created_at >= since`, UTC).
    #[serde(default)]
    since: Option<String>,
}

/// One page of an already-ACL-filtered list that is ordered NEWEST FIRST by `key` (a string that
/// sorts the way the list does and is unique per row), by an opaque keyset cursor.
///
/// Keyset, not offset: a row decided between two pages cannot make the next page skip or repeat
/// another. `limit` applies AFTER the caller's ACL filter, so a page is as long as asked unless the
/// list ends. No `limit` returns everything, as these tools always have. `next_cursor` is present iff
/// rows follow.
pub(super) fn page_newest_first<T>(
    scope: &str,
    mut items: Vec<T>,
    key: impl Fn(&T) -> String,
    limit: Option<usize>,
    cursor: Option<&str>,
) -> Result<(Vec<T>, Option<String>), JsonRpcError> {
    const PREFIX: &str = "k1.";
    items.sort_by_key(|i| std::cmp::Reverse(key(i)));
    if let Some(token) = cursor {
        let bad = || {
            JsonRpcError::domain(
                "invalid_cursor",
                "cursor",
                "cursor invalid or expired; restart without `cursor`",
                Some("repeat the call without `cursor` to start from the first page"),
            )
        };
        let body = token.strip_prefix(PREFIX).ok_or_else(bad)?;
        let raw = escurel_index::cursor::unseal(scope, body).ok_or_else(bad)?;
        let after = String::from_utf8(raw).map_err(|_| bad())?;
        items.retain(|i| key(i) < after);
    }
    let Some(limit) = limit else {
        return Ok((items, None));
    };
    if items.len() <= limit {
        return Ok((items, None));
    }
    items.truncate(limit);
    let next = items.last().map(|i| {
        format!(
            "{PREFIX}{}",
            escurel_index::cursor::seal(scope, key(i).as_bytes())
        )
    });
    Ok((items, next))
}

#[derive(Deserialize)]
pub(super) struct DiffDraftArgs {
    draft_id: String,
}

#[derive(Deserialize)]
pub(super) struct DecideDraftArgs {
    draft_id: String,
    /// Why it was discarded. Ignored by `promote_draft`.
    #[serde(default)]
    reason: String,
    /// The HUMAN who decided, when the caller is deciding on their behalf.
    ///
    /// A gateway in front of escurel authenticates a person and then writes
    /// with its OWN credential, because escurel's write ACL matches on groups
    /// and a person's minted bearer carries none (heron#100). Without this
    /// field the decision is recorded against that service identity and the
    /// person who actually approved is stored nowhere — which is what heron's
    /// BR-HIL-6 ("every change carries an approver") asks for and what the
    /// draft path silently stopped providing when it replaced the proposal
    /// path. Measured on lab: pages promoted from drafts read
    /// `last_written_by: heron-onbehalf`, and no record named the consultant.
    ///
    /// **Admin only.** The claim is "I verified this person", which is exactly
    /// the claim a caller must not be able to make about itself; a non-admin
    /// sending it is refused rather than ignored, so a client cannot quietly
    /// forge an audit trail and believe it worked.
    ///
    /// `last_written_by` on the page is untouched and still says who WROTE —
    /// the service — because that field is stamped from the verified token and
    /// must keep meaning exactly that (#357).
    #[serde(default)]
    decided_by: Option<String>,
    /// The bytes to write INSTEAD of the stored draft, when the approver
    /// corrected them before deciding.
    ///
    /// "Approve with an edit" is one act, not two: a reviewer who fixes a
    /// wording and then approves has reviewed the fix. Without this the only
    /// way to land a correction is discard → re-draft → promote — three calls
    /// that can half-fail and leave a queue entry nobody meant to create.
    ///
    /// It is NOT a way to write arbitrary bytes through an approval. The
    /// correction is validated exactly as `create_draft` validates one, and it
    /// lands against the DRAFT's own `base_sha256`, so a target that moved
    /// under the reviewer still conflicts. "What you approved is what shipped"
    /// holds because the approver is the one who typed it.
    #[serde(default)]
    content: Option<String>,
}

/// Who to record as having decided: the human the caller vouches for, or the
/// caller itself.
///
/// See [`DecideDraftArgs::decided_by`] for why the field exists. The admin
/// check is the whole of its security: "this person approved it" is a claim
/// about someone else, and a caller that could make it about itself could
/// write any name into the audit trail. Refused rather than ignored — a
/// gateway that silently lost the attribution is how this was missed the
/// first time.
pub(super) fn decided_by_or_caller(
    decided_by: Option<&str>,
    caller: &AclCaller<'_>,
) -> Result<String, JsonRpcError> {
    match decided_by.map(str::trim) {
        None | Some("") => Ok(caller.subject.to_owned()),
        // Naming YOURSELF is not vouching for anyone — it is the same fact the
        // token already carries, and refusing it made the argument unusable by
        // any caller that decides on its own behalf. heron sends it
        // unconditionally (its service credential is optional, and when it is
        // absent the consultant's own bearer does the write), so the strict
        // rule turned every approval in that shape into `invalid_params`.
        // Caught by heron's `draft_verbs` suite the moment the field shipped.
        Some(human) if human == caller.subject => Ok(human.to_owned()),
        Some(_) if !caller.is_admin && caller.service.is_none() => {
            Err(JsonRpcError::invalid_params(
                "`decided_by` names the human a gateway verified, and only an \
             admin or a built-in service credential may vouch for another subject"
                    .to_owned(),
            ))
        }
        Some(human) => Ok(human.to_owned()),
    }
}

/// Whether `caller` may SEE this draft, decided from the proposed content's
/// own frontmatter — the same question, answered the same way, as for the
/// page it would become.
///
/// This is not optional hardening. escurel's own deployment model is one
/// shared tenant with several people in it (heron's D7), so an unfiltered
/// queue would show every consultant every other consultant's held writes,
/// including the content. A draft carries no owner column on purpose: two
/// places answering "who may read this?" from two different sources
/// eventually disagree, and the disagreement is silent.
///
/// Unparseable content fails CLOSED for everyone EXCEPT the draft's own author
/// (and admin): the ACL cannot be determined, so nobody learns anything they
/// could not already read — but the person who wrote it must not lose it.
///
/// That exemption is not a courtesy. A live draft is edited a keystroke at a
/// time (`open_session { draft_id }`), and a document mid-edit is routinely
/// unparseable for a moment — a half-typed frontmatter key is enough. Failing
/// closed on the author made their own draft vanish from `list_drafts` and from
/// review the instant that happened, with no way to see it, diff it, promote it
/// or even discard it until it happened to parse again. The author already has
/// the bytes; the ACL question is about everyone else.
pub(super) async fn may_see(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    draft: &escurel_index::drafts::DraftInfo,
) -> Result<bool, JsonRpcError> {
    // Admin bypasses both `may_read_event` (for improvement requests) and instance ACLs.
    if caller.is_admin {
        return Ok(true);
    }
    if let Some(request) = super::skill_improvement::request_for_draft(
        indexer,
        draft.event_id.as_deref(),
        draft.root_event_id.as_deref(),
    )
    .await?
    {
        return indexer
            .may_read_event(caller, &request)
            .await
            .map_err(|e| JsonRpcError::internal(format!("improvement draft ACL: {e}")));
    }
    // The person's own draft (under any of their subjects): they already have the bytes.
    if caller.is_same_person(&draft.author) {
        return Ok(true);
    }
    // A store proposal is an edit made outside escurel: who may see it is
    // decided from the ACCEPTED page, never from the edit, which could widen
    // its own read ACL. A proposal for a new object has no accepted page: it
    // is seen by whoever may review pages of its kind (author decision
    // 2026-12-05); any other store proposal without one by an admin only.
    let accepted;
    let judged = if draft.is_store_proposal() {
        accepted = indexer
            .read_page_markdown(&draft.target_page_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("draft acl: {e}")))?;
        match accepted.as_deref() {
            Some(page) => page,
            None if draft.is_new_object_proposal() => {
                return indexer
                    .may_review_new_page(caller, &draft.target_page_id, &draft.content)
                    .await
                    .map_err(|e| JsonRpcError::internal(format!("draft acl: {e}")));
            }
            None => return Ok(false),
        }
    } else {
        draft.content.as_str()
    };
    let Ok(parsed) = escurel_md::parse(judged) else {
        return Ok(false);
    };
    let skill = parsed
        .frontmatter
        .fields
        .get("skill")
        .and_then(escurel_md::YamlValue::as_str)
        .unwrap_or_default()
        .to_owned();
    let fm = serde_json::to_value(&parsed.frontmatter.fields).unwrap_or_else(|_| json!({}));
    indexer
        .may_read_instance(caller, &skill, &fm)
        .await
        .map_err(|e| JsonRpcError::internal(format!("draft acl: {e}")))
}

/// Per-batch visibility context for evaluating [`may_see`] across many drafts
/// (`open_draft_count`, `collect_pending_drafts_for_caller`, `tool_list_changesets`,
/// `changeset_members`) in O(1) DuckDB queries:
/// - Batched `IN (...)` lookup for `skill_improvement::request_for_draft`
/// - At most ONE lazily-built [`escurel_index::AclContext`] (preserving `OwnerMemo`
///   and reusing preloaded `skills` from `list_skills` when available).
struct DraftVisibilityContext<'s> {
    event_acl: escurel_index::acl::EventAclContext,
    acl: Option<escurel_index::AclContext>,
    preloaded_skills: Option<&'s [escurel_index::SkillInfo]>,
}

impl<'s> DraftVisibilityContext<'s> {
    async fn prepare(
        indexer: &Indexer,
        caller: &AclCaller<'_>,
        drafts: &[&DraftInfo],
        preloaded_skills: Option<&'s [escurel_index::SkillInfo]>,
    ) -> Result<Self, JsonRpcError> {
        if caller.is_admin || drafts.is_empty() {
            return Ok(Self {
                event_acl: escurel_index::acl::EventAclContext::default(),
                acl: None,
                preloaded_skills,
            });
        }
        let (events, queried) = super::skill_improvement::prefetch_request_events(
            indexer,
            drafts
                .iter()
                .map(|d| (d.event_id.as_deref(), d.root_event_id.as_deref())),
        )
        .await?;
        Ok(Self {
            event_acl: escurel_index::acl::EventAclContext::from_prefetched_events(events, queried),
            acl: None,
            preloaded_skills,
        })
    }

    async fn ensure_acl(
        &mut self,
        indexer: &Indexer,
        caller: &AclCaller<'_>,
    ) -> Result<&escurel_index::AclContext, JsonRpcError> {
        if self.acl.is_none() {
            let owned_skills;
            let skills_slice = match self.preloaded_skills {
                Some(s) => s,
                None => {
                    owned_skills = indexer
                        .list_skills()
                        .await
                        .map_err(|e| JsonRpcError::internal(format!("draft acl skills: {e}")))?;
                    &owned_skills
                }
            };
            let ctx = indexer
                .acl_context(caller, skills_slice)
                .await
                .map_err(|e| JsonRpcError::internal(format!("draft acl context: {e}")))?;
            self.acl = Some(ctx);
        }
        Ok(self.acl.as_ref().expect("initialized above"))
    }

    async fn may_see(
        &mut self,
        indexer: &Indexer,
        caller: &AclCaller<'_>,
        draft: &DraftInfo,
    ) -> Result<bool, JsonRpcError> {
        if caller.is_admin {
            return Ok(true);
        }
        if let Some(request) = super::skill_improvement::request_for_draft_in(
            self.event_acl.prefetched_events(),
            draft.event_id.as_deref(),
            draft.root_event_id.as_deref(),
        ) {
            return indexer
                .may_read_event_in(&self.event_acl, caller, request)
                .await
                .map_err(|e| JsonRpcError::internal(format!("improvement draft ACL: {e}")));
        }
        if caller.is_same_person(&draft.author) {
            return Ok(true);
        }
        let accepted;
        let judged = if draft.is_store_proposal() {
            accepted = indexer
                .read_page_markdown(&draft.target_page_id)
                .await
                .map_err(|e| JsonRpcError::internal(format!("draft acl: {e}")))?;
            match accepted.as_deref() {
                Some(page) => page,
                None if draft.is_new_object_proposal() => {
                    let acl = self.ensure_acl(indexer, caller).await?;
                    return Ok(indexer.may_review_new_page_in(
                        acl,
                        caller,
                        &draft.target_page_id,
                        &draft.content,
                    ));
                }
                None => return Ok(false),
            }
        } else {
            draft.content.as_str()
        };
        let Ok(parsed) = escurel_md::parse(judged) else {
            return Ok(false);
        };
        let skill = parsed
            .frontmatter
            .fields
            .get("skill")
            .and_then(escurel_md::YamlValue::as_str)
            .unwrap_or_default()
            .to_owned();
        let fm = serde_json::to_value(&parsed.frontmatter.fields).unwrap_or_else(|_| json!({}));
        let acl = self.ensure_acl(indexer, caller).await?;
        indexer
            .may_read_instance_in(acl, caller, &skill, &fm)
            .await
            .map_err(|e| JsonRpcError::internal(format!("draft acl: {e}")))
    }
}

pub(super) fn draft_to_json(d: &escurel_index::drafts::DraftInfo) -> Value {
    let mut out = draft_json_fields(d);
    if d.is_store_proposal() {
        // The reviewer is told before deciding: rejecting is not a local
        // discard, it writes to the remote store.
        out["on_discard"] = json!(if d.base_sha256.as_deref() == Some("") {
            STORE_REJECT_NEW_NOTICE
        } else {
            STORE_REJECT_NOTICE
        });
    }
    out
}

/// What `discard_draft` does to a store proposal, as `list_drafts` and
/// `get_draft` show it before the reviewer decides.
/// What `discard_draft` does to a proposal for a new object (a store
/// proposal based on no page: `base_sha256` is the create sentinel `""`).
pub(super) const STORE_REJECT_NEW_NOTICE: &str = "rejects the new object: its file is moved to \
     `archive/` in the remote store (or trashed where the store cannot move it), and the \
     proposal is closed";

pub(super) const STORE_REJECT_NOTICE: &str = "rejects the edit: the accepted version is written \
     back to the remote store over it, and the proposal is closed";

fn draft_json_fields(d: &escurel_index::drafts::DraftInfo) -> Value {
    json!({
        "draft_id": d.draft_id,
        "target_page_id": d.target_page_id,
        "content": d.content,
        "content_sha256": d.content_sha256,
        "base_sha256": d.base_sha256,
        "author": d.author,
        "event_id": d.event_id,
        "status": d.status,
        "reason": d.reason,
        "decided_by": d.decided_by,
        "created_at": d.created_at,
        "changeset_id": d.changeset_id,
        "base_version": d.base_version,
        "run_id": d.run_id,
        "root_event_id": d.root_event_id,
        "minted_by": d.minted_by,
        "requested_by": d.requested_by,
        "origin": d.origin,
        "editors": d.editors,
        "editors_complete": d.editors_complete,
        "filed_by": d.filed_by,
        "authors": d.authors,
        "notices": d.notices,
    })
}

/// One draft or changeset transition, as the bus carries it (workbench
/// backend P1, BRD FR-W-2): an `escurel:review` system event on the
/// target page, so a review queue and a lineage tree update live.
struct ReviewTransition<'a> {
    /// `draft-created` | `draft-promoted` | `draft-discarded` |
    /// `changeset-promoted` | `changeset-discarded` | `changeset-already_decided`.
    title: &'a str,
    /// The draft the transition is about; `None` for a changeset-level one.
    draft: Option<&'a DraftInfo>,
    /// The row the run lineage and the target page come from — the draft
    /// itself, or a changeset's first member. Always the ROW, never the
    /// caller: the lineage a transition claims is the lineage the runner
    /// signed into the draft.
    lineage: &'a DraftInfo,
    changeset_id: Option<&'a str>,
    decided_by: &'a str,
    already_decided: bool,
    reason: &'a str,
}

/// Publish a review transition. Best-effort: a held write changing state
/// must never fail because the bus could not be told — same rule as the
/// event retirement on promotion. Idempotent per transition (the event id
/// names the row and the transition), so a retried decision is one event.
async fn publish_review_event(
    state: &crate::server::AppState,
    indexer: &Indexer,
    t: ReviewTransition<'_>,
) {
    record_review_event(Some(&state.events_tx), indexer, t).await;
}

/// A single draft's review transition (`draft-promoted`, `draft-discarded`,
/// `draft-created`), for a decision the mirror's finalise step recorded, also
/// when recovery finished it (no `AppState` at boot: then nothing is
/// broadcast, the event is stored). Idempotent like every review event.
pub(crate) async fn draft_review_event(
    events_tx: Option<&tokio::sync::broadcast::Sender<std::sync::Arc<escurel_index::EventInfo>>>,
    indexer: &Indexer,
    title: &str,
    draft: &DraftInfo,
    decided_by: &str,
    reason: &str,
) {
    record_review_event(
        events_tx,
        indexer,
        ReviewTransition {
            title,
            draft: Some(draft),
            lineage: draft,
            changeset_id: None,
            decided_by,
            already_decided: false,
            reason,
        },
    )
    .await;
}

/// [`draft_review_event`] that answers whether the event is stored, for a
/// caller that keeps its own retry (the mirror's journal entry stays until the
/// decision is announced).
pub(crate) async fn try_draft_review_event(
    events_tx: Option<&tokio::sync::broadcast::Sender<std::sync::Arc<escurel_index::EventInfo>>>,
    indexer: &Indexer,
    title: &str,
    draft: &DraftInfo,
    decided_by: &str,
    reason: &str,
) -> Result<(), IndexerError> {
    store_review_event(
        events_tx,
        indexer,
        ReviewTransition {
            title,
            draft: Some(draft),
            lineage: draft,
            changeset_id: None,
            decided_by,
            already_decided: false,
            reason,
        },
    )
    .await
}

async fn record_review_event(
    events_tx: Option<&tokio::sync::broadcast::Sender<std::sync::Arc<escurel_index::EventInfo>>>,
    indexer: &Indexer,
    t: ReviewTransition<'_>,
) {
    let title = t.title;
    let key = t
        .draft
        .map(|d| d.draft_id.clone())
        .or(t.changeset_id.map(str::to_owned))
        .unwrap_or_else(|| "-".to_owned());
    if let Err(e) = store_review_event(events_tx, indexer, t).await {
        tracing::warn!(
            transition = title,
            key,
            error = %e,
            "review event not recorded (best-effort); the decision stands"
        );
    }
}

async fn store_review_event(
    events_tx: Option<&tokio::sync::broadcast::Sender<std::sync::Arc<escurel_index::EventInfo>>>,
    indexer: &Indexer,
    t: ReviewTransition<'_>,
) -> Result<(), IndexerError> {
    let key = t
        .draft
        .map(|d| d.draft_id.as_str())
        .or(t.changeset_id)
        .unwrap_or("-");
    let changeset_id = t
        .changeset_id
        .map(str::to_owned)
        .or_else(|| t.draft.and_then(|d| d.changeset_id.clone()));
    let draft_id = t.draft.map(|d| d.draft_id.clone());
    let review = json!({
        "draft_id": draft_id,
        "changeset_id": changeset_id,
        "run_id": t.lineage.run_id,
        "root_event_id": t.lineage.root_event_id,
        "decided_by": t.decided_by,
        "already_decided": t.already_decided,
        // The draft's TRIGGER event: what the runner's promotion subscriber
        // looks the run up by (`(tenant, event_id)` is the ledger's key).
        "event_id": t.lineage.event_id,
    });
    let body = json!({
        "transition": t.title,
        "draft_id": draft_id,
        "changeset_id": changeset_id,
        "target_page_id": t.lineage.target_page_id,
        "event_id": t.lineage.event_id,
        "decided_by": t.decided_by,
        "reason": t.reason,
    });
    let stored = indexer
        .capture_event(NewEvent {
            event_id: Some(format!("review:{key}:{}", t.title)),
            at: Some(escurel_index::now_rfc3339_micros()),
            source: "escurel".to_owned(),
            mime: "application/json".to_owned(),
            label_skill: "escurel:review".to_owned(),
            instance_page_id: Some(t.lineage.target_page_id.clone()),
            title: t.title.to_owned(),
            body: body.to_string(),
            provenance: Some(json!({ "review": review, "captured_by": "escurel" })),
            kind: EventKind::System,
            root_event_id: t.lineage.root_event_id.clone(),
            run_id: t.lineage.run_id.clone(),
        })
        .await?;
    if let Some(tx) = events_tx {
        let _ = tx.send(std::sync::Arc::new(stored));
    }
    Ok(())
}

/// Hold a finished write for a human.
pub(super) async fn tool_create_draft(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    event_acl: crate::server::EventAclMode,
    write_acl: crate::server::WriteAclMode,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let content_given = args.get("content").is_some_and(|c| !c.is_null());
    let mut a: CreateDraftArgs = parse_args(args, "create_draft")?;
    if let Some(ev_id) = a.event_id.as_deref().filter(|e| !e.trim().is_empty())
        && let Ok(Some(ev)) = indexer.get_event(ev_id).await
    {
        let private = indexer
            .requires_private_event_acl(&ev)
            .await
            .unwrap_or(true);
        if (event_acl == crate::server::EventAclMode::Enforce || private)
            && !indexer.may_read_event(&caller, &ev).await.unwrap_or(false)
        {
            return Ok(json!({
                "ok": false,
                "issues": [{
                    "severity": "error",
                    "code": "event_not_found",
                    "location": "event_id",
                    "message": format!("no event `{ev_id}`"),
                }],
            }));
        }
    }
    if caller.run_id.is_none() && state.role_tools.requires_run(caller.token_groups) {
        return Ok(json!({"ok": false, "issues": [{
            "severity": "error", "code": "run_required", "location": "run_id",
            "message": "this role must use a signed run token to create a draft"
        }]}));
    }
    // Only the stored event lineage and signed token can bind a proposal to a request.
    // Use one refusal for absent, unrelated and missing-root events (no existence oracle).
    if caller.run_id.is_some()
        && let Some(event_id) = a.event_id.as_deref()
    {
        let belongs = if let Some(root) = caller.root_event_id.filter(|r| !r.is_empty()) {
            indexer
                .get_event(event_id)
                .await
                .map_err(|e| JsonRpcError::internal(format!("create_draft event lineage: {e}")))?
                .is_some_and(|e| e.event_id == root || e.root_event_id.as_deref() == Some(root))
        } else {
            false
        };
        if !belongs {
            return Ok(json!({"ok": false, "issues": [{
                "severity": "error", "code": "event_outside_run", "location": "event_id",
                "message": "the event is not in this run's lineage"
            }]}));
        }
    }
    let _lease_gate = match lease_gate(state, indexer, a.lease.as_ref()).await {
        Ok(g) => g,
        Err(refusal) => return Ok(refusal),
    };
    if let Some(intent) = a.write_back.take() {
        match crate::write_back::inject_intent(
            &a.target_page_id,
            content_given.then_some(a.content.as_str()),
            &intent,
        ) {
            Ok(c) => a.content = c,
            Err(m) => {
                return Ok(crate::write_back::refusal(
                    crate::write_back::intent_error_code(&m),
                    m,
                ));
            }
        }
    } else if !content_given {
        return Err(JsonRpcError::invalid_params(
            "create_draft: missing `content` (the whole proposed page), or give `write_back` for \
             a change to an external row"
                .to_owned(),
        ));
    }

    let improvement = super::skill_improvement::request_for_draft(
        indexer,
        a.event_id.as_deref(),
        caller.root_event_id,
    )
    .await?;
    if let Some(request) = &improvement {
        if caller.run_id.is_some() && caller.root_event_id != Some(request.event_id.as_str()) {
            return Err(JsonRpcError::forbidden(
                "The improvement request must be the signed run root.".to_owned(),
            )
            .with_code("event_outside_run", false));
        }
        if !indexer
            .may_read_event(&caller, request)
            .await
            .map_err(|e| JsonRpcError::internal(format!("create_draft improvement ACL: {e}")))?
        {
            return Err(JsonRpcError::forbidden(
                "Improvement request unavailable".to_owned(),
            ));
        }
        if let Some(refused) = super::skill_improvement::candidate_refusal(
            indexer,
            request,
            &a.target_page_id,
            &a.content,
            a.base_sha256.as_deref(),
        )
        .await?
        {
            return Ok(refused);
        }
        a.event_id = Some(request.event_id.clone());
    }

    // Rule 1. Same call, same arguments and same three modes as
    // `update_page`'s — a draft is a write in waiting, and the authority to
    // make it is checked when it is written, not when it is approved.
    let write_acl = write_acl.for_page(&a.target_page_id, &a.content);
    if write_acl != crate::server::WriteAclMode::Off {
        // A write grant, or an `acl.propose` grant: a draft is a proposal, not a write. The
        // skill-page rule is not asked here: anyone may PROPOSE a skill change, and only its
        // promotion needs the skill administrators (`promote_draft` / `promote_changeset`).
        let allowed = indexer
            .may_draft_page(&caller, &a.target_page_id, &a.content)
            .await
            .map_err(|e| JsonRpcError::internal(format!("create_draft acl: {e}")))?
            || indexer
                .may_propose_page(&caller, &a.target_page_id, &a.content)
                .await
                .map_err(|e| JsonRpcError::internal(format!("create_draft acl: {e}")))?;
        if !allowed {
            if write_acl == crate::server::WriteAclMode::Log {
                tracing::warn!(
                    subject = %caller.subject,
                    page_id = %a.target_page_id,
                    "write-ACL would deny this draft (log mode) — allowing"
                );
            } else {
                return Ok(json!({
                    "ok": false,
                    "issues": [{
                        "severity": "error",
                        "code": "forbidden",
                        "location": "target_page_id",
                        "message": format!(
                            "draft denied: caller `{}` does not own instance `{}`",
                            caller.subject, a.target_page_id
                        ),
                    }],
                }));
            }
        }
    }

    // Read-only-backend / server-managed `backend_ref` guard (symmetric with
    // `update_page`): a draft that carries `backend_ref` or targets a
    // read-only backend could never be promoted.
    if let Some(reason) = indexer
        .backend_read_only_rejection(&a.target_page_id, &a.content)
        .await
        .map_err(|e| JsonRpcError::internal(format!("create_draft backend guard: {e}")))?
    {
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "backend_read_only",
                "location": "frontmatter.backend_ref",
                "message": reason,
            }],
        }));
    }

    // A `write_back` intent against a row of a DATABASE `rows` skill: only a draft may carry it, only
    // for writable columns.
    if let Some(r) = crate::sql_rows::write_rejection(indexer, &a.target_page_id, &a.content, true)
        .await
        .map_err(|e| JsonRpcError::internal(format!("create_draft rows guard: {e}")))?
    {
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": r.code,
                "location": r.location,
                "message": r.message,
            }],
        }));
    }
    // `instances: rows` guard (stage 3): an agent's proposal against a row page is refused when it is
    // MADE — a draft that touches a source column could never be promoted.
    if let Some(r) = indexer
        .rows_write_rejection(&a.target_page_id, &a.content)
        .await
        .map_err(|e| JsonRpcError::internal(format!("create_draft rows guard: {e}")))?
    {
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": r.code,
                "location": r.location,
                "message": r.message,
            }],
        }));
    }
    // The same guard for a row of a REMOTE `rows` skill (REST/MCP).
    if let Some(r) = crate::remote_rows::write_rejection(
        indexer,
        &state.egress,
        &a.target_page_id,
        &a.content,
        true,
    )
    .await
    .map_err(|e| JsonRpcError::internal(format!("create_draft rows guard: {e}")))?
    {
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": r.code,
                "location": r.location,
                "message": r.message,
            }],
        }));
    }

    // A `write_back` value the skill's field cannot hold (an enum outside its values, text for an
    // int) is refused HERE: otherwise only the upstream's refusal at promotion would say so, and the
    // dead draft would block the next proposal on this page.
    if let Ok(parsed) = escurel_md::parse(&a.content)
        && let Ok(Some(intent)) = crate::write_back::parse_intent(
            &crate::write_back::frontmatter_json(&parsed.frontmatter.fields),
        )
        && let Some((skill, _)) =
            escurel_index::backend::rows::split_instance_page_id(&a.target_page_id)
    {
        for (field, value) in &intent.patch {
            if let Some(problem) = indexer
                .field_value_problem(skill, field, value)
                .await
                .map_err(|e| JsonRpcError::internal(format!("create_draft value check: {e}")))?
            {
                return Ok(json!({
                    "ok": false,
                    "issues": [{
                        "severity": "error",
                        "code": "write_back_invalid_value",
                        "location": format!("write_back.patch.{field}"),
                        "message": problem,
                        "suggestion": "`list_skills` shows each field's kind and allowed values",
                    }],
                }));
            }
        }
    }

    // Validate at DRAFT time, FIRST: the content is judged before any conflict question, and before a
    // stale predecessor is superseded (a refused draft must not have cost the open one its place).
    // Same blocking set promotion will
    // apply. A draft that cannot be promoted is worse than a refused write:
    // it costs a human a review before anyone finds out.
    //
    // A draft that joins a changeset is judged together with its siblings: a
    // link to a page another open member creates is not dangling, and a link a
    // skill declares must resolve in the saved set or in the batch. Only the
    // caller's own open members count; any other changeset reads as absent.
    let mut pending_targets = std::collections::HashMap::new();
    if let Some(changeset_id) = a.changeset_id.as_deref().filter(|id| !id.trim().is_empty()) {
        let members = indexer
            .drafts_in_changeset(changeset_id.trim())
            .await
            .map_err(|e| JsonRpcError::internal(format!("create_draft changeset: {e}")))?;
        if members.is_empty()
            || members.iter().any(|m| {
                m.status != "open"
                    || m.author != caller.subject
                    || m.run_id.as_deref() != caller.run_id
            })
        {
            return Ok(not_found_changeset(changeset_id.trim()));
        }
        pending_targets.extend(
            members
                .into_iter()
                .filter(|m| m.target_page_id != a.target_page_id)
                .map(|m| (m.target_page_id, m.content)),
        );
    }
    let issues = indexer
        .validate_batch_member(Some(&a.target_page_id), &a.content, &pending_targets)
        .await
        .map_err(|e| JsonRpcError::internal(format!("create_draft validate: {e}")))?;
    let blocking = draft_blocking_issues(state, &issues);
    if !blocking.is_empty() {
        return Ok(json!({
            "ok": false,
            "issues": issues.iter().map(issue_to_json).collect::<Vec<_>>(),
        }));
    }

    // **An empty base means "no page here yet". Check that it is true.**
    //
    // `base_sha256: ""` is the approve-CREATE sentinel: promotion passes it
    // to `update_page`, which lands only if the target still does not exist.
    // Against a page that DOES exist it can never promote — it is a draft
    // born un-approvable, and the only place that shows up is a human tapping
    // Approve and watching nothing happen.
    //
    // Measured in the lab on 2026-09-09: seven runs, seven drafts, every one
    // with an empty base against a page written days earlier. Every approve
    // refused `conflict`, correctly, and the review feed just sat there. The
    // agent had taken the escape hatch in its instructions ("an empty string
    // when no page exists yet") without reading the target first.
    //
    // So refuse it HERE, while the agent is still running and can fix it: the
    // message names `expand` and the field to carry. This is the same rule as
    // the validation below, one field earlier — a draft that cannot be
    // promoted is worse than a refused write, because it costs a human a
    // review before anyone finds out.
    if a.base_sha256.as_deref() == Some("")
        && indexer
            .expand(&a.target_page_id, None, None)
            .await
            .map_err(|e| JsonRpcError::internal(format!("create_draft head: {e}")))?
            .is_some()
    {
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "conflict",
                "location": "base_sha256",
                "message": format!(
                    "`{}` already exists, so an empty `base_sha256` (the \
                     create sentinel) can never promote. Call `expand` on it \
                     and pass its `content_sha256` as `base_sha256` — that is \
                     what makes the approval refuse if the page moves under \
                     your draft, and it is the base a reviewer approves \
                     against.",
                    a.target_page_id
                ),
            }],
        }));
    }

    // ONE LIVE draft per page.
    //
    // Two live drafts against one target are two cards a human cannot both
    // apply: promoting either moves the page, and from that moment the other's
    // `base_sha256` is stale for ever. The second is then unapprovable — it
    // can only be discarded, and only after a reviewer has spent the attention
    // the queue exists to ration.
    //
    // Observed on lab, 2026-09-12: one Gmail thread produced two drafts
    // against `markdown/instances/email/1a05cfc4ab1cca02.md` from two events.
    // The consultant approved one, pressed Approve on its twin, and got "this
    // page changed after the draft was made" on a card that had looked exactly
    // as ready as the one before it.
    //
    // LIVE, not merely open, and the distinction is load-bearing. A draft
    // whose base no longer matches the page is already dead — a conflicted
    // promotion leaves exactly that, deliberately, so the work can be
    // re-drafted against the new head. Refusing the re-draft would strand the
    // recovery path this store documents. So a stale predecessor is
    // SUPERSEDED rather than protected: it is discarded with a reason, which
    // also takes the unapprovable card off the reviewer's screen.
    let head_sha256 = indexer
        .read_page_markdown(&a.target_page_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("create_draft head: {e}")))?
        .map(|stored| {
            use sha2::{Digest, Sha256};
            format!("{:x}", Sha256::digest(stored.as_bytes()))
        });
    if let Some(open) = indexer
        .open_draft_for_page(&a.target_page_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("create_draft open check: {e}")))?
    {
        // Superseding requires POSITIVE evidence that the predecessor is
        // dead: a base that names a head the page no longer has. Anything
        // else is live, and that includes a draft with NO base at all.
        //
        // Not a detail. `base_sha256: None` means "drafted as a create", but
        // a caller may simply not have sent one — escurel's own runner
        // harness drafts that way — and such a draft against an existing page
        // would compare unequal to the head and be discarded as stale. The
        // first version of this did exactly that: escurel-runner's
        // `a_draft_that_landed_outlives_the_harness_saying_it_failed` went
        // red, because the agent's SECOND tool call silently destroyed the
        // good draft its first call had made, and the run was then recorded
        // failed for work that had landed.
        // An empty base is the "create" sentinel, so it names no head and the
        // page not existing yet is exactly what it expects: still live.
        let predecessor_is_dead = open.base_sha256.is_some()
            && escurel_index::drafts::base_moved(
                head_sha256.as_deref(),
                open.base_sha256.as_deref(),
            );
        // Superseding closes the predecessor: with an asserted person (`same_person`) it takes the same right as a
        // discard of another person's draft (`may_discard`), else the predecessor stays open (a conflict).
        if !predecessor_is_dead || !may_discard(indexer, &caller, write_acl, &open).await? {
            return Ok(json!({
                "ok": false,
                "issues": [{
                    "severity": "error",
                    "code": "conflict",
                    "location": "target_page_id",
                    "message": format!(
                        "draft `{}` is already open for `{}` and nobody has \
                         decided it yet. A second draft against the same page \
                         could never be applied after the first one is: decide \
                         that one, then draft against the head it leaves.",
                        open.draft_id, a.target_page_id
                    ),
                    "suggestion": format!(
                        "`discard_draft` `{}` (your own proposal) or wait for its reviewer, then \
                         draft again",
                        open.draft_id
                    ),
                }],
            }));
        }
        indexer
            .close_draft(
                &open.draft_id,
                "discarded",
                caller.subject,
                "superseded: the target moved, and this draft was drafted \
                 against the old head",
            )
            .await
            .map_err(|e| JsonRpcError::internal(format!("create_draft supersede: {e}")))?;
        tracing::info!(
            superseded = %open.draft_id,
            page_id = %a.target_page_id,
            "create_draft: discarded a stale draft the new one replaces"
        );
        publish_review_event(
            state,
            indexer,
            ReviewTransition {
                title: "draft-discarded",
                draft: Some(&open),
                lineage: &open,
                changeset_id: None,
                decided_by: caller.subject,
                already_decided: false,
                reason: "superseded: the target moved",
            },
        )
        .await;
    }

    // The changeset this draft joins, if any (#509 §1). The id is minted
    // SERVER-side on first use, for the same reason `event_id` is: a
    // client-chosen grouping key collides across runs, and a collision here
    // merges two agents' proposals into one decision.
    let changeset_id = match (&a.changeset_id, a.new_changeset) {
        (Some(id), true) if !id.trim().is_empty() => {
            return Err(JsonRpcError::invalid_params(
                "create_draft: pass `changeset_id` to JOIN a changeset or \
                 `new_changeset` to START one, not both"
                    .to_owned(),
            ));
        }
        (Some(id), _) if !id.trim().is_empty() => Some(id.trim().to_owned()),
        (_, true) => Some(ulid::Ulid::new().to_string()),
        _ => None,
    };

    // The target's CRDT version right now (#509 §2). Recorded so promotion
    // can three-way-merge a head that moved on OTHER keys rather than
    // refusing on the byte CAS — which made the review path worse at merging
    // than the unreviewed one. `None` with no CRDT backend: there is then no
    // base snapshot to merge against, and promotion keeps the byte CAS.
    //
    // Also `None` for a draft BORN stale (its hash names another head): the live
    // version is not the one it was written against, and recording it would let
    // promotion swap a guard that conflicts for one that passes, and overwrite
    // the head. A draft that names no base keeps the version, its only guard.
    let born_stale = a.base_sha256.as_deref().is_some_and(|b| !b.is_empty())
        && escurel_index::drafts::base_moved(head_sha256.as_deref(), a.base_sha256.as_deref());
    let base_version = match state.crdt_backend.as_ref() {
        Some(_) if born_stale => None,
        Some(backend) => {
            let hlc =
                u64::try_from(backend.max_hlc(&a.target_page_id).await.unwrap_or(0)).unwrap_or(0);
            Some(Version::from_op_count(hlc).as_str().to_owned())
        }
        None => None,
    };

    let stored = indexer
        .create_draft(NewDraft {
            target_page_id: a.target_page_id,
            content: a.content,
            base_sha256: a.base_sha256,
            // The author is the verified token subject, never an argument:
            // "who proposed this?" is the first thing a reviewer asks, and a
            // caller-supplied answer to it is not evidence.
            author: caller.subject.to_owned(),
            event_id: a.event_id,
            changeset_id,
            base_version,
            // Likewise the run: the lineage a draft claims is the lineage
            // the runner signed into the caller's token, never an argument
            // — a forged `run_id` would file a human's draft under an
            // agent's run.
            run_id: caller.run_id.map(str::to_owned),
            root_event_id: caller.root_event_id.map(str::to_owned),
            // Who an agent author acts for, an author too for separation of duties (`minter_of`).
            minted_by: minter_of(&caller),
            requested_by: match improvement.as_ref() {
                Some(request) => request.provenance["skill_improvement"]["requested_by"]
                    .as_str()
                    .map(str::to_owned),
                None => requester_of_run(indexer, &caller, "create_draft").await?,
            },
            ..NewDraft::default()
        })
        .await
        .map_err(|e| JsonRpcError::internal(format!("create_draft: {e}")))?;
    publish_review_event(
        state,
        indexer,
        ReviewTransition {
            title: "draft-created",
            draft: Some(&stored),
            lineage: &stored,
            changeset_id: None,
            decided_by: caller.subject,
            already_decided: false,
            reason: "",
        },
    )
    .await;

    Ok(json!({ "ok": true, "draft": draft_to_json(&stored) }))
}

/// Count open drafts visible to `caller` (best-effort summary hint for
/// `list_skills`, so even narrow tool profiles surface pending held drafts).
/// Accepts `preloaded_skills` when the caller already fetched `list_skills()`,
/// avoiding a duplicate catalogue query.
pub(super) async fn open_draft_count(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    preloaded_skills: Option<&[escurel_index::SkillInfo]>,
) -> usize {
    let Ok(drafts) = indexer.list_drafts(None).await else {
        return 0;
    };
    if drafts.is_empty() || caller.is_admin {
        return drafts.len();
    }
    let refs: Vec<&DraftInfo> = drafts.iter().collect();
    let Ok(mut vis) =
        DraftVisibilityContext::prepare(indexer, caller, &refs, preloaded_skills).await
    else {
        return 0;
    };
    let mut count = 0usize;
    for d in &drafts {
        if vis.may_see(indexer, caller, d).await.unwrap_or(false) {
            count += 1;
        }
    }
    count
}

/// Collect open drafts visible to `caller`, optionally filtered to
/// `created_at >= since` (RFC 3339, UTC). Shared by `list_drafts`,
/// `list_inbox(include_drafts: true)`, and `escurel://inbox/{pending,drafts}`.
pub(super) async fn collect_pending_drafts_for_caller(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    since: Option<&str>,
) -> Result<Vec<DraftInfo>, JsonRpcError> {
    let since_ts = match since {
        Some(raw) => Some(
            escurel_index::parse_rfc3339_utc(raw, "since").map_err(JsonRpcError::invalid_params)?,
        ),
        None => None,
    };
    let drafts = indexer
        .list_drafts(None)
        .await
        .map_err(|e| JsonRpcError::internal(format!("list_drafts: {e}")))?;
    let candidates: Vec<DraftInfo> = if let Some(bound) = since_ts {
        drafts
            .into_iter()
            .filter(|d| {
                chrono::DateTime::parse_from_rfc3339(&d.created_at)
                    .is_ok_and(|created| created.with_timezone(&chrono::Utc) >= bound)
            })
            .collect()
    } else {
        drafts
    };
    if candidates.is_empty() || caller.is_admin {
        return Ok(candidates);
    }
    let refs: Vec<&DraftInfo> = candidates.iter().collect();
    let mut vis = DraftVisibilityContext::prepare(indexer, caller, &refs, None).await?;
    let mut visible = Vec::with_capacity(candidates.len());
    for d in candidates {
        if vis.may_see(indexer, caller, &d).await? {
            visible.push(d);
        }
    }
    Ok(visible)
}

/// Everything still waiting, newest first.
pub(super) async fn tool_list_drafts(
    indexer: &Indexer,
    caller: AclCaller<'_>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: ListDraftsArgs = parse_args(args, "list_drafts")?;
    let checked_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    // Fetch every open draft, filter by `since` + what the caller may see, THEN page: a limit
    // applied before the ACL filter made a page shorter than asked for no reason a caller could see.
    let visible = collect_pending_drafts_for_caller(indexer, &caller, a.since.as_deref()).await?;
    let (page, next) = page_newest_first(
        &format!("drafts:{}", indexer.tenant()),
        visible,
        |d| format!("{}|{}", d.created_at, d.draft_id),
        a.limit,
        a.cursor.as_deref(),
    )?;
    let mut out = json!({
        "drafts": page.iter().map(draft_to_json).collect::<Vec<_>>(),
        "checked_at": checked_at,
    });
    if let Some(c) = next {
        out["next_cursor"] = json!(c);
    }
    Ok(out)
}

/// Read one stored review decision, including a promoted draft's approved bytes.
/// A hidden draft is indistinguishable from an absent one.
pub(super) async fn tool_get_draft(
    indexer: &Indexer,
    caller: AclCaller<'_>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: DiffDraftArgs = parse_args(args, "get_draft")?;
    let Some(draft) = indexer
        .get_draft(&a.draft_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("get_draft: {e}")))?
    else {
        return Ok(not_found(&a.draft_id));
    };
    if !may_see(indexer, &caller, &draft).await? {
        return Ok(not_found(&a.draft_id));
    }
    // A decided draft keeps its bytes after the page moved on; a non-admin
    // may read them only while they could read the page as it is now, so an
    // owner transfer closes the old owner's view of the history.
    if draft.status != "open" && !caller.is_admin {
        let current = indexer
            .read_page_markdown(&draft.target_page_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("get_draft current page: {e}")))?;
        let Some(parsed) = current.as_deref().and_then(|c| escurel_md::parse(c).ok()) else {
            return Ok(not_found(&a.draft_id));
        };
        let skill = parsed
            .frontmatter
            .fields
            .get("skill")
            .and_then(escurel_md::YamlValue::as_str)
            .unwrap_or_default();
        let fields = serde_json::to_value(&parsed.frontmatter.fields).unwrap_or_else(|_| json!({}));
        if !indexer
            .may_read_instance(&caller, skill, &fields)
            .await
            .map_err(|e| JsonRpcError::internal(format!("get_draft current ACL: {e}")))?
        {
            return Ok(not_found(&a.draft_id));
        }
    }
    Ok(json!({ "draft": draft_to_json(&draft) }))
}

/// Land a held write, under the approver's identity.
pub(super) async fn tool_promote_draft(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    event_acl: crate::server::EventAclMode,
    write_acl: crate::server::WriteAclMode,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: DecideDraftArgs = parse_args(args, "promote_draft")?;
    let Some(draft) = indexer
        .get_draft(&a.draft_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("promote_draft: {e}")))?
    else {
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "not_found",
                "location": "draft_id",
                "message": format!("no draft `{}`", a.draft_id),
            }],
        }));
    };
    if !may_see(indexer, &caller, &draft).await? {
        // Denial reads as absence, as it does for every other scoped read
        // here: "there is a draft you may not see" is itself information.
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "not_found",
                "location": "draft_id",
                "message": format!("no draft `{}`", a.draft_id),
            }],
        }));
    }
    if draft.status != "open" {
        // Not an error the caller can retry away: the decision was already
        // taken, and the honest answer is which one.
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "already_decided",
                "location": "draft_id",
                "message": format!(
                    "draft `{}` was already {} by `{}`",
                    draft.draft_id, draft.status, draft.decided_by
                ),
            }],
            "draft": draft_to_json(&draft),
        }));
    }

    if let Some(refused) = super::skill_improvement::promotion_refusal(
        indexer,
        &draft,
        a.content
            .as_deref()
            .filter(|c| !c.trim().is_empty())
            .unwrap_or(&draft.content),
    )
    .await?
    {
        return Ok(refused);
    }

    // Rule 2. `update_page` is the only write path; this is a call into it,
    // not a copy of it. `base_sha256` travels as the draft recorded it — a
    // target that moved since drafting conflicts here rather than silently
    // overwriting what the reviewer never saw.
    let subject = if draft.is_store_proposal() {
        match store_decider(a.decided_by.as_deref(), &caller, &draft.draft_id)? {
            Ok(s) => s,
            Err(refused) => return Ok(refused),
        }
    } else {
        decided_by_or_caller(a.decided_by.as_deref(), &caller)?
    };
    let target_page_id = draft.target_page_id.clone();
    // The approver's correction wins over the stored bytes, when there is one.
    // Validated first, with the same blocking set `create_draft` applies — an
    // approval is not a way past the gate a draft had to pass.
    let corrected = a.content.as_deref().filter(|c| !c.trim().is_empty());
    if let Some(content) = corrected {
        let issues = indexer
            .validate(Some(&draft.target_page_id), content)
            .await
            .map_err(|e| JsonRpcError::internal(format!("promote_draft validate: {e}")))?;
        if !draft_blocking_issues(state, &issues).is_empty() {
            return Ok(json!({
                "ok": false,
                "issues": issues.iter().map(issue_to_json).collect::<Vec<_>>(),
            }));
        }
    }
    // **Write-back (stage 4c).** A draft against a row of a remote `rows` skill may carry a
    // `write_back` intent. The human's promotion is the gate: only now does the change reach the
    // upstream (etag check, audit-first, idempotent apply, durable outcome), and what is committed
    // as the row's notes is the draft WITHOUT the intent. A draft with no intent passes through.
    // The human gate is a RULE, for EVERY draft. A machine (a per-run agent token: it carries
    // `run_id` / `act`, minted by the runner or by `mint_agent_token`) may PROPOSE a change but never
    // approve one: otherwise an agent steered by injected text could be held for review, promote its
    // own draft, and the review would be a formality (and, for a write-back draft, the upstream would
    // change on no human's say-so). A person's token carries neither claim.
    if crate::mcp::tools_write::is_machine_caller(&caller) {
        return Ok(promote_requires_human(&draft.draft_id));
    }
    // The page's WRITE ACL, asked BEFORE anything reaches the source. Promotion only used to check
    // that the caller may SEE the draft, and the ACL was asked later by the page write: after
    // `write_back::run` had already changed the upstream. A person who may read a row but not write it
    // must not be able to cause a change in the system behind it.
    if let Some(refused) = crate::mcp::tools_write::promotion_acl_refusal(
        indexer,
        &caller,
        write_acl,
        &draft.target_page_id,
        corrected.unwrap_or(draft.content.as_str()),
        &draft,
    )
    .await?
    {
        return Ok(refused);
    }
    // The skill-authority gate, asked here too so a refused promoter changes nothing upstream; the
    // page write re-judges it under the gate, on what actually lands.
    crate::mcp::tools_write::skill_authority_refusal(
        indexer,
        &caller,
        write_acl,
        &draft.target_page_id,
        Some(corrected.unwrap_or(draft.content.as_str())),
    )
    .await?;
    // Separation of duties, after the authority checks (so a caller who may not make the write hears that
    // first) and before anything reaches a source.
    if service_needs_human(&caller, &subject) {
        return Ok(service_needs_human_refusal(&draft.draft_id));
    }
    if self_review(&caller, &subject, &draft.author, &sod_people(&draft)) {
        return Ok(self_review_refusal(&draft.draft_id));
    }
    // The one four-eyes rule of a store proposal; asked again under the gate
    // at the write (`update_page`), on the draft as it is then.
    if let Some(refused) = store_review_refusal(&caller, &draft, store_namespace(state).as_deref())
    {
        return Ok(refused);
    }
    // The identity directory, when configured: an edit nobody filed is
    // accepted only when every editor is a member. Asked once, here, not
    // under the gate (a filing meanwhile only adds people who vouch for it).
    if let Some(refused) = store_directory_refusal(state, &draft).await {
        return Ok(refused);
    }
    let landing = match crate::write_back::run(
        state,
        indexer,
        &draft.draft_id,
        &draft.target_page_id,
        &subject,
        corrected.unwrap_or(draft.content.as_str()),
    )
    .await
    {
        Ok(c) => c,
        Err(refusal) => return Ok(refusal),
    };
    // A lone draft that archives a page is judged against the saved corpus.
    // A changeset member is judged once, against the whole batch, before any
    // member lands (`promote_changeset`).
    if draft.changeset_id.is_none()
        && escurel_index::drafts::content_is_archived(landing.as_str())
        && let Some(refused) = crate::mcp::tools_write::relation_in_use_refusal(
            indexer,
            &draft.target_page_id,
            "archive",
            &std::collections::HashMap::new(),
        )
        .await?
    {
        return Ok(refused);
    }
    let mut write_args = json!({
        "page_id": draft.target_page_id,
        "content": landing.as_str(),
    });
    let promoted = landing.clone();

    // **Which guard travels (#509 §2).**
    //
    // `base_sha256` is a BYTE CAS: it refuses the moment the target changes at
    // all, even when the two changes touched different frontmatter keys. The
    // same content sent straight through `update_page` with a `base_version`
    // would have been three-way-merged and answered `auto_merged: true`, so
    // the review path was strictly worse at merging than the unreviewed one —
    // and an approval could fail for a reason that has nothing to do with the
    // review.
    //
    // So: while the target still hashes to what the drafter saw, send the byte
    // CAS (exact, cheap, and it needs no snapshot). Once it has moved, send
    // the recorded `base_version` instead, which is the guard that can merge —
    // and which still CONFLICTS when both sides changed the same key, or the
    // merged document no longer parses. Sending both would be pointless: the
    // byte CAS would refuse before the merge was ever attempted.
    let head_markdown = indexer
        .read_page_markdown(&draft.target_page_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("promote_draft head: {e}")))?;
    let head_sha = head_markdown
        .as_deref()
        .map(escurel_index::drafts::content_hash);
    let moved =
        escurel_index::drafts::base_moved(head_sha.as_deref(), draft.base_sha256.as_deref());
    // A page mirrored to a remote store is never merged on `base_version`: the
    // remote write must be the bytes the reviewer accepted, against the page
    // the draft was based on, so an older draft is out of date, not merged.
    let mirrored = crate::mirror_write::mirror_for(state, &draft.target_page_id).is_some();
    match (&draft.base_version, moved) {
        (Some(version), true) if !mirrored => {
            write_args["base_version"] = json!(version);
        }
        _ => {
            if let Some(base) = &draft.base_sha256 {
                write_args["base_sha256"] = json!(base);
            }
        }
    }

    // The interrupted promotion, detected BEFORE the write rather than from
    // the refusal it would produce (#489). The page already holding exactly
    // the bytes being promoted is not a conflict — nobody else changed
    // anything and there is nothing to re-review; what remains is the second
    // half of a promotion that never ran. Decided here because the merge path
    // answers with `head_version`, not the `head_sha256` the old detection
    // read off the refusal.
    let already_landed = head_markdown.as_deref() == Some(promoted.as_str());
    // A changeset member was judged with its batch before anything landed; a lone draft's archive
    // was judged above, before the upstream write-back.
    let mut result = crate::mcp::tools_write::tool_update_page_promoting_draft(
        state, indexer, caller, write_acl, write_args, &draft, &subject,
    )
    .await?;

    // **The interrupted promotion.**
    //
    // A promotion is two writes: the page, then the draft's own row. Between
    // them the process can die, or the client's connection can drop — and on
    // the deployed gateway the gap is not theoretical, because the markdown
    // lane and the lake both live on Google Drive and a promotion takes about
    // twelve seconds.
    //
    // What that leaves is a page carrying this draft's bytes and a draft that
    // is still `open`. The retry then CONFLICTS: `base_sha256` names the
    // pre-promotion head, the page has moved — to exactly this draft's
    // content — and the CAS refuses, correctly, for the wrong reason. The
    // draft can then never be promoted. It can only be discarded, by a human
    // who first has to work out that the write already landed, and since #481
    // it blocks any re-draft of that page until they do.
    //
    // So: a conflict whose `head_sha256` equals the hash of the bytes being
    // promoted is not a conflict at all. Nobody else changed anything, there
    // is nothing to re-review, and what remains is the second half that never
    // ran. Finish it and report success.
    //
    // Deliberately narrow, because every widening is a hole in the CAS:
    //
    //  - the code must be `conflict`. A `forbidden` or a validation refusal
    //    is never "already applied", whatever the page happens to contain.
    //  - `head_sha256` must be present and NON-EMPTY. Absent is ignorance
    //    rather than agreement; empty means no page exists, which cannot be
    //    an applied write.
    //  - it is compared against the bytes THIS call would write — the
    //    correction when there is one, the stored draft otherwise — so an
    //    approval carrying a correction is never absorbed by a page holding
    //    the uncorrected original.
    //
    // Heron carried this fix on its proposal path, where it works; this is
    // the same rule on the path that is actually live (#489).
    let already_applied = already_landed
        && result.get("ok").and_then(Value::as_bool) == Some(false)
        && result["issues"].as_array().is_some_and(|issues| {
            issues
                .iter()
                .any(|i| i["code"].as_str() == Some("conflict"))
        });
    if already_applied {
        tracing::info!(
            draft_id = %draft.draft_id,
            page_id = %target_page_id,
            "promote_draft: the write had already landed; completing the \
             decision instead of refusing it"
        );
        // The landed bytes may never have reached the index: the lane write
        // and the index transaction are separate steps, and the attempt that
        // died between them is exactly the one this branch completes. Bring
        // the index (and the lake copy) up to the lane, or search would serve
        // the old text until a full rebuild. A no-op when the index already
        // matches.
        let reindexed = indexer
            .reindex_if_stale(
                &target_page_id,
                crate::mcp::tools_write::stamped_principal(caller.subject),
            )
            .await
            .map_err(|e| crate::mcp::tools_write::write_error("promote_draft re-index", &e))?;
        if reindexed {
            crate::mcp::tools_write::publish_durably(state, indexer, &target_page_id).await?;
        }
        result = json!({ "ok": true, "already_applied": true });
    }

    // Close the draft ONLY on a landed write. An `ok:false` (a stale CAS, a
    // validation refusal) leaves it open, which is what makes a re-drafted
    // proposal the answer rather than a lost queue entry.
    if result.get("ok").and_then(Value::as_bool) == Some(true) {
        indexer
            .close_draft(&draft.draft_id, "promoted", &subject, "")
            .await
            .map_err(|e| JsonRpcError::internal(format!("promote_draft close: {e}")))?;
        publish_review_event(
            state,
            indexer,
            ReviewTransition {
                title: "draft-promoted",
                draft: Some(&draft),
                lineage: &draft,
                changeset_id: None,
                decided_by: &subject,
                already_decided: already_applied,
                reason: "",
            },
        )
        .await;

        // **The event is absorbed the moment the write lands.**
        //
        // A draft made under `autonomy: review` deliberately leaves its event
        // in the inbox: the run produced no state, so the event is still
        // waiting on a human. Promotion IS that human, and until now nothing
        // said so — the event stayed unassigned for ever, and every restart
        // of a runner with an ephemeral ledger re-dispatched it and drafted
        // the same page again. Measured in the lab on 2026-09-10: seven
        // approved emails came back as seven fresh drafts, several
        // byte-identical to the page that had just landed, and a review queue
        // that refills itself is one nobody can trust to be finished.
        //
        // Best effort, and deliberately so. The write has landed; the draft
        // is closed; a failure to retire the event must not turn a successful
        // promotion into an error the reviewer sees. It is logged, and the
        // worst case is the state this replaces.
        if let Some(event_id) = draft.event_id.as_deref().filter(|e| !e.is_empty()) {
            let assigned = crate::mcp::tools_write::tool_assign_event(
                indexer,
                caller,
                event_acl,
                &state.assigned_tx,
                json!({
                    "event_id": event_id,
                    "instance_page_id": &target_page_id,
                }),
            )
            .await;
            match assigned {
                Ok(out) if out.get("ok").and_then(Value::as_bool) != Some(false) => {}
                other => tracing::warn!(
                    draft_id = %draft.draft_id,
                    event_id = %event_id,
                    page_id = %target_page_id,
                    outcome = ?other,
                    "promoted a draft but could not retire its event; it will \
                     be dispatched again"
                ),
            }
        }
    }
    // Name the decider back to the caller. A gateway that vouched for a human
    // can log what the store recorded rather than what it hoped the store
    // recorded — and a test can assert it without a second read path.
    if let Some(obj) = result.as_object_mut() {
        obj.insert("decided_by".to_owned(), json!(subject));
    }
    Ok(result)
}

/// Refuse a held write. Nothing is written to the page.
pub(super) async fn tool_discard_draft(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: DecideDraftArgs = parse_args(args, "discard_draft")?;
    let not_found = || {
        json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "not_found",
                "location": "draft_id",
                "message": format!("no OPEN draft `{}`", a.draft_id),
            }],
        })
    };
    // Refusing someone else's held write is a decision on their work, so it
    // takes the same visibility check promotion does. Without it the cheapest
    // attack on this surface is to discard every draft in the tenant.
    let draft = indexer
        .get_draft(&a.draft_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("discard_draft: {e}")))?;
    if let Some(d) = &draft
        && !may_see(indexer, &caller, d).await?
    {
        return Ok(not_found());
    }
    // A machine may withdraw what ITS OWN run proposed (it must, to re-draft a page that already has
    // an open draft), never another run's or a person's: that is a decision on someone else's work.
    if let Some(d) = &draft
        && crate::mcp::tools_write::is_machine_caller(&caller)
        && (d.run_id.is_none() || d.run_id.as_deref() != caller.run_id)
    {
        return Ok(promote_requires_human(&d.draft_id));
    }
    if let Some(d) = &draft
        && d.status == "open"
        && d.is_store_proposal()
    {
        return reject_store_proposal(state, indexer, caller, write_acl, d, &a).await;
    }
    if let Some(d) = &draft
        && d.status == "open"
        && !may_discard(indexer, &caller, write_acl, d).await?
    {
        return Ok(discard_refusal(&d.draft_id));
    }
    let decided_by = decided_by_or_caller(a.decided_by.as_deref(), &caller)?;
    // With a remote store mirror, a promotion's remote step runs without the
    // write gate and can take seconds: while a write carrying this draft
    // holds its page, the draft is reserved and the discard is answered
    // `store_changed`. Decided under the gate, so a promotion cannot reserve
    // between this check and the close (it re-reads the draft under the gate).
    let mirror_gate = match state.mirror.as_ref() {
        Some(m) => {
            let gate = state.update_page_gate.lock().await;
            if let Some(reserved) = m.draft_in_flight(&a.draft_id) {
                return Err(crate::mcp::tools_write::write_error(
                    "discard_draft",
                    &IndexerError::Store(reserved),
                ));
            }
            Some(gate)
        }
        None => None,
    };
    let closed = indexer
        .close_draft(&a.draft_id, "discarded", &decided_by, &a.reason)
        .await
        .map_err(|e| JsonRpcError::internal(format!("discard_draft: {e}")))?;
    drop(mirror_gate);
    if !closed {
        return Ok(not_found());
    }
    if let Some(d) = &draft {
        publish_review_event(
            state,
            indexer,
            ReviewTransition {
                title: "draft-discarded",
                draft: Some(d),
                lineage: d,
                changeset_id: None,
                decided_by: &decided_by,
                already_decided: false,
                reason: &a.reason,
            },
        )
        .await;
    }
    Ok(json!({ "ok": true, "draft_id": a.draft_id }))
}

/// `discard_draft` of an open store proposal: a **rejection**. It needs review
/// authority on the page (the write ACL on the page as it stands, whatever
/// the token asserts): anyone who may review the page may restore its
/// accepted version, the editor too. The accepted version is written back to
/// the remote store, conditional on the version the reviewer saw; the
/// proposal is closed as discarded and the page unlocked. If the write back
/// fails the proposal stays open.
async fn reject_store_proposal(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    draft: &DraftInfo,
    a: &DecideDraftArgs,
) -> Result<Value, JsonRpcError> {
    if crate::mcp::tools_write::is_machine_caller(&caller) {
        return Ok(promote_requires_human(&draft.draft_id));
    }
    if !may_review_store_proposal(indexer, &caller, write_acl, draft).await? {
        return Ok(not_reviewer_refusal(&draft.draft_id));
    }
    let decided_by = match store_decider(a.decided_by.as_deref(), &caller, &draft.draft_id)? {
        Ok(s) => s,
        Err(refused) => return Ok(refused),
    };
    if service_needs_human(&caller, &decided_by) {
        return Ok(service_needs_human_refusal(&draft.draft_id));
    }
    crate::mirror_write::reject_proposal(
        state,
        indexer,
        draft,
        &decided_by,
        &a.reason,
        crate::mcp::tools_write::stamped_principal(caller.subject),
    )
    .await
    .map_err(|e| crate::mcp::tools_write::write_error("discard_draft", &e))?;
    Ok(json!({
        "ok": true,
        "draft_id": draft.draft_id,
        "rejected": true,
        // A proposal for a new object has nothing to write back: its file
        // left the remote folder instead.
        "written_back": draft.base_sha256.as_deref() != Some(""),
        "file_archived": draft.base_sha256.as_deref() == Some(""),
        "decided_by": decided_by,
    }))
}

/// Whether `caller` may decide (reject, file) the store proposal `draft`: the
/// review right on its page ([`may_review_page`]); for a proposal for a new
/// object, which has no page, the review right on its kind.
async fn may_review_store_proposal(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    draft: &DraftInfo,
) -> Result<bool, JsonRpcError> {
    if draft.is_new_object_proposal()
        && indexer
            .read_page_markdown(&draft.target_page_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("review acl: {e}")))?
            .is_none()
    {
        return Ok(crate::mcp::tools_write::promotion_acl_refusal(
            indexer,
            caller,
            write_acl,
            &draft.target_page_id,
            &draft.content,
            draft,
        )
        .await?
        .is_none());
    }
    may_review_page(indexer, caller, write_acl, &draft.target_page_id).await
}

/// Whether `caller` may review `page_id`: the write ACL on the page as it
/// stands (an admin, or whoever may write it). A page that is gone or whose
/// ACL cannot be read answers no. Follows `ESCUREL_WRITE_ACL`.
pub(super) async fn may_review_page(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    page_id: &str,
) -> Result<bool, JsonRpcError> {
    if caller.is_admin {
        return Ok(true);
    }
    let Some(stored) = indexer
        .read_page_markdown(page_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("review acl: {e}")))?
    else {
        return Ok(false);
    };
    if escurel_md::parse(&stored).is_err() {
        return Ok(false);
    }
    Ok(
        crate::mcp::tools_write::write_acl_refusal(indexer, caller, write_acl, page_id, &stored)
            .await
            .is_ok_and(|refused| refused.is_none()),
    )
}

fn not_reviewer_refusal(id: &str) -> Value {
    json!({
        "ok": false,
        "issues": [{
            "severity": "error",
            "code": "not_reviewer",
            "location": "draft_id",
            "message": format!(
                "`{id}` is a store proposal: deciding it needs review authority on its page \
                 (the right to write the page)"
            ),
        }],
    })
}

/// The people separation of duties treats as authors of `draft` besides its
/// `author`: whoever an agent author acted for, the requester of its run,
/// every member who filed it, and its further authors (a store proposal's).
pub(super) fn sod_people(draft: &DraftInfo) -> Vec<Option<&str>> {
    [draft.minted_by.as_deref(), draft.requested_by.as_deref()]
        .into_iter()
        .chain(draft.filed_by.iter().map(|f| Some(f.as_str())))
        .chain(draft.authors.iter().map(|a| Some(a.as_str())))
        .collect()
}

/// The namespace of the remote store's accounts, when a mirror is configured
/// with one (`ESCUREL_MIRROR_IDENTITY_NAMESPACE`).
pub(super) fn store_namespace(state: &crate::server::AppState) -> Option<String> {
    state.mirror.as_ref().and_then(|m| m.identity_namespace())
}

/// The caller's verified identities in the remote store's namespace. The
/// claim was canonicalised when the token was read (`mcp.rs`), so a plain
/// comparison is a comparison of canonical forms. Empty without a namespace.
fn store_identities<'a>(caller: &AclCaller<'a>, namespace: Option<&str>) -> Vec<&'a str> {
    let Some(ns) = namespace else {
        return Vec::new();
    };
    caller
        .verified_identities
        .unwrap_or_default()
        .iter()
        .map(String::as_str)
        .filter(|id| id.split_once(':').is_some_and(|(n, _)| n == ns))
        .collect()
}

fn identities_required(draft_id: &str, namespace: Option<&str>) -> Value {
    let message = match namespace {
        Some(ns) => format!(
            "`{draft_id}` is a store proposal: deciding it needs your verified identity in the \
             remote store (namespace `{ns}`), and the token carries none"
        ),
        None => format!(
            "`{draft_id}` is a store proposal, and the gateway has no namespace for the remote \
             store's accounts configured (ESCUREL_MIRROR_IDENTITY_NAMESPACE): nobody can be \
             matched against its editors"
        ),
    };
    json!({
        "ok": false,
        "issues": [{
            "severity": "error",
            "code": "identities_required",
            "location": "draft_id",
            "message": message,
            "suggestion": "sign in with a token that carries the verified-identities claim",
        }],
    })
}

/// Who decides (or files) a store proposal: the caller itself. Only a
/// built-in service credential may name someone else in `decided_by`, and
/// then the token's verified identities must be that person's (the four-eyes
/// rule compares the token's identities, so they must belong to the person
/// credited with the decision). An admin vouching for someone else is
/// refused (`decided_by_not_caller`): the identities checked would be the
/// admin's, the decision credited to another person.
pub(super) fn store_decider(
    decided_by: Option<&str>,
    caller: &AclCaller<'_>,
    draft_id: &str,
) -> Result<Result<String, Value>, JsonRpcError> {
    let named = decided_by.map(str::trim).filter(|d| !d.is_empty());
    if let Some(named) = named
        && named != caller.subject
        && caller.service.is_none()
        && !caller.unauthenticated
    {
        return Ok(Err(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "decided_by_not_caller",
                "location": "decided_by",
                "message": format!(
                    "`{draft_id}` is a store proposal: it is decided under the caller's own \
                     verified identities, so `decided_by` may name only the caller (a service \
                     credential may name the person whose identities it carries)"
                ),
            }],
        })));
    }
    decided_by_or_caller(decided_by, caller).map(Ok)
}

/// The one four-eyes rule of a store proposal (separation of duties by
/// verified identity): whoever edited the file in the remote store may not
/// accept that edit. The caller must present a verified identity in the
/// remote store's namespace (the signed claim `ESCUREL_AUTH_IDENTITIES_CLAIM`,
/// in canonical form; a service credential carries those of the person it
/// acts for), none of the caller's identities may be one of the proposal's
/// editors, and an edit whose editors are not all known is accepted only
/// after a member filed it under their own name (`file_store_proposal`) — by
/// someone else. `None` for a member's draft.
pub(super) fn store_review_refusal(
    caller: &AclCaller<'_>,
    draft: &DraftInfo,
    namespace: Option<&str>,
) -> Option<Value> {
    if !draft.is_store_proposal() {
        return None;
    }
    let refusal = |code: &str, message: String, suggestion: &str| {
        json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": code,
                "location": "draft_id",
                "message": message,
                "suggestion": suggestion,
            }],
        })
    };
    if store_identities(caller, namespace).is_empty() {
        return Some(identities_required(&draft.draft_id, namespace));
    }
    let ids = caller.verified_identities.unwrap_or_default();
    if ids.iter().any(|id| {
        draft
            .editors
            .iter()
            .any(|e| e == id || e.to_lowercase() == id.to_lowercase())
    }) {
        return Some(refusal(
            "store_editor",
            format!(
                "`{}` is an edit you made in the remote store: another person has to accept it",
                draft.draft_id
            ),
            "ask a reviewer who did not edit the file; `discard_draft` rejects it",
        ));
    }
    if !draft.editors_complete && draft.filed_by.is_empty() {
        return Some(refusal(
            "store_editors_incomplete",
            format!(
                "`{}`: not every version of this edit names who saved it, so nobody can be sure \
                 not to be accepting their own edit",
                draft.draft_id
            ),
            "a member files it under their own name (`file_store_proposal`), then another \
             member accepts it",
        ));
    }
    None
}

/// The identity directory's rule (`ESCUREL_MIRROR_DIRECTORY_*`, see
/// [`crate::store_directory`]): a store proposal nobody filed (`filed_by`
/// empty) is accepted only when the directory says every editor is a
/// member (`store_editor_not_member` otherwise), and not at all while it
/// cannot say (`store_directory_unavailable`, retryable). `None` without a
/// directory, for a member's draft, and for a filed proposal.
pub(super) async fn store_directory_refusal(
    state: &crate::server::AppState,
    draft: &DraftInfo,
) -> Option<Value> {
    let directory = state.mirror_directory.as_ref()?;
    if !draft.is_store_proposal() || !draft.filed_by.is_empty() {
        return None;
    }
    let issue = |code: &str, message: String, suggestion: &str, retryable: bool| {
        json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": code,
                "location": "draft_id",
                "message": message,
                "suggestion": suggestion,
                "retryable": retryable,
            }],
        })
    };
    // Nobody named as an editor: the directory cannot vouch for anyone, so
    // the edit is not accepted directly (fail closed).
    if draft.editors.is_empty() {
        return Some(issue(
            "store_editors_incomplete",
            format!(
                "`{}` names nobody who edited it in the remote store, so the directory of \
                 members cannot confirm its editors; it cannot be accepted directly",
                draft.draft_id
            ),
            "a member files it under their own name (`file_store_proposal`), then another \
             member accepts it",
            false,
        ));
    }
    match directory.members(&draft.editors).await {
        Ok(members) => {
            let outside: Vec<&str> = draft
                .editors
                .iter()
                .filter(|e| !members.get(*e).copied().unwrap_or(false))
                .map(String::as_str)
                .collect();
            if outside.is_empty() {
                return None;
            }
            tracing::info!(draft_id = %draft.draft_id, editors = ?outside, "a store proposal edited by non-members is refused until a member files it");
            Some(issue(
                "store_editor_not_member",
                format!(
                    "`{}` was edited in the remote store by {} who {} not a member here, so it \
                     cannot be accepted directly",
                    draft.draft_id,
                    if outside.len() == 1 {
                        "someone"
                    } else {
                        "people"
                    },
                    if outside.len() == 1 { "is" } else { "are" },
                ),
                "a member files it under their own name (`file_store_proposal`), then another \
                 member accepts it",
                false,
            ))
        }
        Err(why) => {
            tracing::warn!(draft_id = %draft.draft_id, reason = %why, "the identity directory could not tell whether the editors are members; the acceptance is refused");
            Some(issue(
                "store_directory_unavailable",
                format!(
                    "`{}`: the directory of members cannot be asked whether the people who \
                     edited it are members ({why}); try again shortly",
                    draft.draft_id
                ),
                "try again shortly; if it persists, an operator checks the identity directory",
                true,
            ))
        }
    }
}

/// Whether `decider` may accept the store proposal `draft` as it is now: the
/// self-review rule over every person involved, then the one four-eyes rule.
/// Asked again under the write gate, where filing may have added people.
pub(crate) fn store_acceptance_refusal(
    state: &crate::server::AppState,
    caller: &AclCaller<'_>,
    decider: &str,
    draft: &DraftInfo,
) -> Option<Value> {
    if self_review(caller, decider, &draft.author, &sod_people(draft)) {
        return Some(self_review_refusal(&draft.draft_id));
    }
    store_review_refusal(caller, draft, store_namespace(state).as_deref())
}

#[derive(Deserialize)]
pub(super) struct FileStoreProposalArgs {
    draft_id: String,
    /// As `promote_draft`'s: the human a gateway verified.
    #[serde(default)]
    decided_by: Option<String>,
}

/// A member files an open store proposal under their own name: they take it
/// on as their edit (their verified identities join its editors, nobody is
/// removed, and they join `filed_by`, which only grows), so that an edit
/// whose editors are not all known can be accepted by another member. Needs a
/// verified identity in the remote store's namespace (`identities_required`).
pub(super) async fn tool_file_store_proposal(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: FileStoreProposalArgs = parse_args(args, "file_store_proposal")?;
    let draft = indexer
        .get_draft(&a.draft_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("file_store_proposal: {e}")))?;
    let Some(draft) = draft else {
        return Ok(not_found(&a.draft_id));
    };
    if !may_see(indexer, &caller, &draft).await? {
        return Ok(not_found(&a.draft_id));
    }
    if !draft.is_store_proposal() || draft.status != "open" {
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "not_a_store_proposal",
                "location": "draft_id",
                "message": format!("`{}` is not an open store proposal", a.draft_id),
            }],
        }));
    }
    if crate::mcp::tools_write::is_machine_caller(&caller) {
        return Ok(promote_requires_human(&draft.draft_id));
    }
    if !may_review_store_proposal(indexer, &caller, write_acl, &draft).await? {
        return Ok(not_reviewer_refusal(&draft.draft_id));
    }
    let filed_by = match store_decider(a.decided_by.as_deref(), &caller, &draft.draft_id)? {
        Ok(s) => s,
        Err(refused) => return Ok(refused),
    };
    if service_needs_human(&caller, &filed_by) {
        return Ok(service_needs_human_refusal(&draft.draft_id));
    }
    // Filing takes the edit on as one's own: it needs the verified identities
    // that then join the editors, or the filer could accept it under another
    // subject.
    let namespace = store_namespace(state);
    if store_identities(&caller, namespace.as_deref()).is_empty() {
        return Ok(identities_required(&draft.draft_id, namespace.as_deref()));
    }
    // Under the write gate, like the decisions it enables: an acceptance in
    // flight holds the draft.
    let _gate = state.update_page_gate.lock().await;
    if let Some(mirror) = state.mirror.as_ref()
        && let Some(reserved) = mirror.draft_in_flight(&draft.draft_id)
    {
        return Err(crate::mcp::tools_write::write_error(
            "file_store_proposal",
            &IndexerError::Store(reserved),
        ));
    }
    let ids = caller.verified_identities.unwrap_or_default();
    let Some(filed) = indexer
        .file_store_draft(&draft.draft_id, &filed_by, ids)
        .await
        .map_err(|e| JsonRpcError::internal(format!("file_store_proposal: {e}")))?
    else {
        return Ok(not_found(&a.draft_id));
    };
    Ok(json!({ "ok": true, "draft": draft_to_json(&filed) }))
}

/// The blocking set for a DRAFT, which is the shared one plus every key the
/// skill itself declares required.
///
/// `update_page` deliberately blocks only `id` and `skill` among the
/// `required_frontmatter` keys, because a bulk seed or an older corpus may
/// legitimately lack the rest and breaking those writes is a migration, not a
/// fix. The draft path carries none of that history — it shipped in
/// 2026-09 — so it can hold the stricter line, and it is the path where the
/// looser one does real damage.
///
/// Measured on 2026-09-06, end to end with a real model: a Gemini run drafted
/// a page with no `engagement:`, `create_draft` answered `ok`, and the draft
/// was then invisible to every consultant — Heron scopes the review queue by
/// exactly that field and fails closed on its absence. The run had turns left
/// and could have acted on a refusal; instead it succeeded into a black hole,
/// and the phone said "Nothing waiting. Everything captured has been filed or
/// decided."
///
/// A draft is content proposed for a HUMAN to approve. One that cannot be
/// attributed cannot be shown to the person who would approve it, and in a
/// shared tenant an unattributable record about a customer is precisely what
/// the attribution rule exists to prevent. Refusing it while an agent is
/// still running is the recoverable failure.
fn draft_blocking_issues<'a>(
    state: &crate::server::AppState,
    issues: &'a [escurel_index::Issue],
) -> Vec<&'a escurel_index::Issue> {
    let mut blocking = crate::mcp::tools_write::blocking_issues(state, issues);
    for i in issues {
        if i.severity == escurel_index::Severity::Error
            && i.code == "frontmatter_required_key_missing"
            && !blocking.iter().any(|b| std::ptr::eq(*b, i))
        {
            blocking.push(i);
        }
    }
    blocking
}

/// What approving this draft would change (#509 §3).
///
/// Reviewing used to mean reading two markdown files against each other by
/// eye. The reviewer's question is narrower than that — *which keys move, to
/// what, and has the target shifted underneath since this was drafted?* — and
/// that question has a structured answer, which is also what a review UI needs
/// in order to render anything at all.
///
/// Read-only: it takes no decision and changes no row. It is gated by the same
/// [`may_see`] the queue is, so it cannot become a way to read a draft you are
/// not allowed to see; denial reads as absence, as everywhere else here.
pub(super) async fn tool_diff_draft(
    indexer: &Indexer,
    caller: AclCaller<'_>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: DiffDraftArgs = parse_args(args, "diff_draft")?;
    let Some(draft) = indexer
        .get_draft(&a.draft_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("diff_draft: {e}")))?
        .filter(|_| true)
    else {
        return Ok(not_found(&a.draft_id));
    };
    if !may_see(indexer, &caller, &draft).await? {
        return Ok(not_found(&a.draft_id));
    }

    // The target's CURRENT stored bytes — the same source `expand` publishes
    // `content_sha256` from, so `base_moved` is decided against exactly what
    // promotion's CAS will compare.
    let head = indexer
        .read_page_markdown(&draft.target_page_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("diff_draft: {e}")))?;

    let exists = head.is_some();
    let head_sha = head.as_deref().map(escurel_index::drafts::content_hash);
    // Moved = the target is not the base the draft expects, INCLUDING a page
    // that has appeared under a create-draft. A create with the empty-base
    // sentinel whose page is still absent has not moved. Which guard promotion
    // then uses is `promote_draft`'s decision, not this flag's.
    let base_moved =
        escurel_index::drafts::base_moved(head_sha.as_deref(), draft.base_sha256.as_deref());

    let head_fm = head
        .as_deref()
        .and_then(|h| escurel_md::parse(h).ok())
        .map(|p| p.frontmatter.fields);
    let Ok(proposed) = escurel_md::parse(&draft.content) else {
        // A draft whose own bytes do not parse cannot be diffed. It also
        // cannot be promoted (`create_draft` refuses it), so this is a
        // legacy/imported row, and saying so beats a misleading empty diff.
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "unparseable",
                "location": "content",
                "message": format!("draft `{}` does not parse as markdown with frontmatter", draft.draft_id),
            }],
        }));
    };

    let mut result = json!({
        "ok": true,
        "draft_id": draft.draft_id,
        "target_page_id": draft.target_page_id,
        "exists": exists,
        "base_moved": base_moved,
        "run_id": draft.run_id,
        "root_event_id": draft.root_event_id,
        "frontmatter_changes": frontmatter_changes(head_fm.as_ref(), &proposed.frontmatter.fields),
        "block_changes": block_changes(head.as_deref(), proposed.body),
    });
    if let Some(evaluation) =
        super::skill_improvement::evaluation_state(indexer, &draft, &draft.content).await?
    {
        result["skill_improvement"] = evaluation;
    }
    Ok(result)
}

/// The scoped-read denial shape shared by every draft verb: absence, never a
/// refusal — "there is a draft you may not see" is itself information.
fn not_found(draft_id: &str) -> Value {
    json!({
        "ok": false,
        "issues": [{
            "severity": "error",
            "code": "not_found",
            "location": "draft_id",
            "message": format!("no draft `{draft_id}`"),
        }],
    })
}

/// Frontmatter keys that MOVE, and only those.
///
/// A diff that lists every key is the read-two-files problem with extra
/// steps. A removed key reports `to: null`, an added one `from: null` — the
/// asymmetry is the information.
fn frontmatter_changes(
    head: Option<&escurel_md::YamlMapping>,
    proposed: &escurel_md::YamlMapping,
) -> Vec<Value> {
    let as_json = |v: &escurel_md::YamlValue| serde_json::to_value(v).unwrap_or(Value::Null);
    let mut out = Vec::new();
    for (key, new) in proposed {
        let key = match key.as_str() {
            Some(k) => k,
            None => continue,
        };
        let old = head.and_then(|h| h.get(key));
        match old {
            Some(old) if old == new => {}
            _ => out.push(json!({
                "key": key,
                "from": old.map_or(Value::Null, as_json),
                "to": as_json(new),
            })),
        }
    }
    if let Some(head) = head {
        for (key, old) in head {
            let Some(key) = key.as_str() else { continue };
            if proposed.get(key).is_none() {
                out.push(json!({ "key": key, "from": as_json(old), "to": Value::Null }));
            }
        }
    }
    out
}

/// What happens to the body.
///
/// Today the indexer stores one block per page (`blk-0`; anchor splitting is
/// still ahead), so this reports at that granularity rather than inventing an
/// anchor scheme the rest of the system does not share — the shape is the
/// multi-block one, the content is what exists. The preview is the PROPOSED
/// text, because that is what a reviewer is approving.
fn block_changes(head: Option<&str>, proposed_body: &str) -> Vec<Value> {
    const ANCHOR: &str = "blk-0";
    const PREVIEW_CHARS: usize = 280;

    let head_body = head
        .and_then(|h| escurel_md::parse(h).ok())
        .map(|p| p.body.trim().to_owned())
        .unwrap_or_default();
    let new_body = proposed_body.trim();
    if head_body == new_body {
        return Vec::new();
    }
    let kind = if head_body.is_empty() {
        "insert"
    } else if new_body.is_empty() {
        "delete"
    } else {
        "replace"
    };
    let preview: String = new_body.chars().take(PREVIEW_CHARS).collect();
    vec![json!({ "anchor": ANCHOR, "kind": kind, "preview": preview })]
}

#[derive(Deserialize)]
pub(super) struct ListChangesetsArgs {
    #[serde(default)]
    limit: Option<usize>,
    #[serde(default)]
    cursor: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct DecideChangesetArgs {
    changeset_id: String,
    /// Why it was refused. `discard_changeset` only.
    #[serde(default)]
    reason: String,
    /// The HUMAN who decided, when the caller decides on their behalf.
    /// Admin-only, exactly as on [`DecideDraftArgs`].
    #[serde(default)]
    decided_by: Option<String>,
    /// Optional lease fence (`discard_changeset` only); see [`CreateDraftArgs::lease`].
    #[serde(default)]
    lease: Option<LeaseFenceArgs>,
}

/// The queue, one row per RUN rather than one per page (#509 §1).
pub(super) async fn tool_list_changesets(
    indexer: &Indexer,
    caller: AclCaller<'_>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: ListChangesetsArgs = parse_args(args, "list_changesets")?;
    // Every changeset first, then the caller's visibility, THEN the page (same reason as list_drafts).
    let rows = indexer
        .list_changesets(None)
        .await
        .map_err(|e| JsonRpcError::internal(format!("list_changesets: {e}")))?;
    let mut row_members: Vec<(escurel_index::drafts::ChangesetInfo, Vec<DraftInfo>)> =
        Vec::with_capacity(rows.len());
    for row in rows {
        let members = indexer
            .drafts_in_changeset(&row.changeset_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("list_changesets: {e}")))?;
        row_members.push((row, members));
    }
    let all_member_refs: Vec<&DraftInfo> = row_members
        .iter()
        .flat_map(|(_, members)| members.iter())
        .collect();
    let mut vis = DraftVisibilityContext::prepare(indexer, &caller, &all_member_refs, None).await?;
    let mut out: Vec<(String, Value)> = Vec::new();
    for (row, members) in row_members {
        // Scoped the same way the draft queue is, and for the same reason:
        // one tenant holds several people. A changeset is visible when its
        // members are — and a caller who may see only SOME of them sees
        // none of it, because a changeset is decided whole and a partial
        // view would invite deciding on a partial reading.
        let mut visible = true;
        for m in &members {
            if !vis.may_see(indexer, &caller, m).await? {
                visible = false;
                break;
            }
        }
        if !visible {
            continue;
        }
        let key = format!("{}|{}", row.created_at, row.changeset_id);
        out.push((
            key,
            json!({
                "changeset_id": row.changeset_id,
                "drafts": row.drafts,
                "status": row.status,
                "author": row.author,
                "created_at": row.created_at,
                "run_id": row.run_id,
                "root_event_id": row.root_event_id,
                "event_ids": members
                    .iter()
                    .filter_map(|m| m.event_id.clone())
                    .collect::<Vec<_>>(),
                "target_page_ids": members
                    .iter()
                    .map(|m| m.target_page_id.clone())
                    .collect::<Vec<_>>(),
                "members": members
                    .iter()
                    .map(|m| json!({
                        "draft_id": m.draft_id,
                        "target_page_id": m.target_page_id,
                        "status": m.status,
                    }))
                    .collect::<Vec<_>>(),
            }),
        ));
    }
    let (page, next) = page_newest_first(
        &format!("changesets:{}", indexer.tenant()),
        out,
        |(k, _)| k.clone(),
        a.limit,
        a.cursor.as_deref(),
    )?;
    let mut res = json!({ "changesets": page.into_iter().map(|(_, v)| v).collect::<Vec<_>>() });
    if let Some(c) = next {
        res["next_cursor"] = json!(c);
    }
    Ok(res)
}

/// Every member of a changeset the caller may fully see, or the refusal that
/// stops the whole decision. Absence and partial visibility read the same —
/// a changeset you cannot see all of is a changeset you cannot decide.
async fn changeset_members(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    changeset_id: &str,
) -> Result<Result<Vec<escurel_index::drafts::DraftInfo>, Value>, JsonRpcError> {
    let members = indexer
        .drafts_in_changeset(changeset_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("changeset: {e}")))?;
    if members.is_empty() {
        return Ok(Err(not_found_changeset(changeset_id)));
    }
    if !caller.is_admin {
        let member_refs: Vec<&DraftInfo> = members.iter().collect();
        let mut vis = DraftVisibilityContext::prepare(indexer, caller, &member_refs, None).await?;
        for m in &members {
            if !vis.may_see(indexer, caller, m).await? {
                return Ok(Err(not_found_changeset(changeset_id)));
            }
        }
    }
    // An open store proposal is decided on its own (`promote_draft` /
    // `discard_draft`): the four-eyes rule, the identity directory and the
    // write-back on rejection apply there, not to a changeset's members.
    // Once decided, it no longer holds the changeset up.
    if let Some(store) = members
        .iter()
        .find(|m| m.is_store_proposal() && m.status == "open")
    {
        return Ok(Err(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "store_proposal_in_changeset",
                "location": "changeset_id",
                "message": format!(
                    "changeset `{changeset_id}` holds the store proposal `{}`, which is decided \
                     on its own",
                    store.draft_id
                ),
                "suggestion": "decide it with promote_draft or discard_draft",
            }],
        })));
    }
    Ok(Ok(members))
}

fn not_found_changeset(changeset_id: &str) -> Value {
    json!({
        "ok": false,
        "issues": [{
            "severity": "error",
            "code": "not_found",
            "location": "changeset_id",
            "message": format!("no changeset `{changeset_id}`"),
        }],
    })
}

/// Land a run's held writes as ONE decision (#509 §1).
///
/// **All-or-nothing, by pre-flight.** Every member is checked first — it is
/// still open, its bytes still validate, and its target still hashes to the
/// `base_sha256` it was drafted against — and only then is anything written.
/// A member that would refuse blocks the whole changeset and NOTHING lands,
/// because a half-promoted changeset leaves the corpus in a state no agent
/// proposed, which is the failure this verb exists to prevent.
///
/// The honest limit: the markdown lane and the index are two stores, so this
/// is checked-then-applied rather than one transaction spanning both. A
/// process that dies mid-apply can leave some members landed — and that is
/// exactly what the retry path handles: a promotion whose page already holds
/// the bytes being promoted is `already_applied` (#489's rule, per member),
/// so re-running the same `promote_changeset` finishes it instead of
/// conflicting against its own writes.
pub(super) async fn tool_promote_changeset(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    event_acl: crate::server::EventAclMode,
    write_acl: crate::server::WriteAclMode,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: DecideChangesetArgs = parse_args(args, "promote_changeset")?;
    let members = match changeset_members(indexer, &caller, &a.changeset_id).await? {
        Ok(m) => m,
        Err(refusal) => return Ok(refusal),
    };
    if crate::mcp::tools_write::is_machine_caller(&caller) {
        return Ok(promote_requires_human(&a.changeset_id));
    }
    let subject = decided_by_or_caller(a.decided_by.as_deref(), &caller)?;

    // Already decided: a retry after a timeout the client never saw an answer
    // to. The transport warns that a mid-flight failure may already have
    // applied, so this is a success with a flag, not an error to untangle.
    if members.iter().all(|m| m.status != "open") {
        publish_review_event(
            state,
            indexer,
            ReviewTransition {
                title: "changeset-already_decided",
                draft: None,
                lineage: &members[0],
                changeset_id: Some(&a.changeset_id),
                decided_by: &subject,
                already_decided: true,
                reason: "",
            },
        )
        .await;
        return Ok(json!({
            "ok": true,
            "already_decided": true,
            "changeset_id": a.changeset_id,
            "results": members
                .iter()
                .map(|m| json!({
                    "draft_id": m.draft_id,
                    "page_id": m.target_page_id,
                    "status": m.status,
                }))
                .collect::<Vec<_>>(),
        }));
    }

    // ── Pre-flight. Nothing is written until every member could be. ──
    let open: Vec<&escurel_index::drafts::DraftInfo> =
        members.iter().filter(|m| m.status == "open").collect();
    let pending_targets: std::collections::HashMap<String, String> = open
        .iter()
        .map(|m| (m.target_page_id.clone(), m.content.clone()))
        .collect();
    let mut issues = Vec::new();
    let declared: Vec<(&str, &str)> = open
        .iter()
        .map(|m| (m.target_page_id.as_str(), m.content.as_str()))
        .collect();
    issues.extend(crate::mcp::tools_write::batch_skill_place_issue(&declared));
    for m in &open {
        if let Some(refused) =
            super::skill_improvement::promotion_refusal(indexer, m, &m.content).await?
        {
            return Ok(refused);
        }
        // A skill-page member the promoter may not write refuses the batch as a whole, before any
        // member lands (`ESCUREL_SKILL_ADMIN_GROUPS`): half a release is not a smaller release.
        if let Some(issue) = crate::mcp::tools_write::skill_page_batch_issue(
            indexer,
            &caller,
            write_acl,
            &m.target_page_id,
            &m.content,
        )
        .await?
        {
            issues.push(issue);
            continue;
        }
        if let Some(reason) = indexer
            .backend_read_only_rejection(&m.target_page_id, &m.content)
            .await
            .map_err(|e| JsonRpcError::internal(format!("promote_changeset backend guard: {e}")))?
        {
            issues.push(json!({
                "severity": "error",
                "code": "backend_read_only",
                "location": m.target_page_id,
                "message": reason,
            }));
            continue;
        }
        // A member that changes a skill's authority keys refuses the batch before any member lands.
        crate::mcp::tools_write::skill_authority_refusal(
            indexer,
            &caller,
            write_acl,
            &m.target_page_id,
            Some(&m.content),
        )
        .await?;
        let head = indexer
            .read_page_markdown(&m.target_page_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("promote_changeset: {e}")))?;
        let head_sha = head.as_deref().map(escurel_index::drafts::content_hash);
        // The same CAS promotion will apply, asked before anything lands. An
        // `already_applied` member (the page already holds these bytes) is
        // NOT a conflict — that is the interrupted-promotion retry.
        if escurel_index::drafts::base_moved(head_sha.as_deref(), m.base_sha256.as_deref())
            && head_sha.as_deref() != Some(&m.content_sha256)
        {
            issues.push(json!({
                "severity": "error",
                "code": "conflict",
                "location": m.target_page_id,
                "message": format!(
                    "`{}` moved since draft `{}` was taken; the changeset lands nothing",
                    m.target_page_id, m.draft_id
                ),
            }));
            continue;
        }
        let siblings: std::collections::HashMap<String, String> = pending_targets
            .iter()
            .filter(|(page, _)| **page != m.target_page_id)
            .map(|(page, content)| (page.clone(), content.clone()))
            .collect();
        let validation = indexer
            .validate_batch_member(Some(&m.target_page_id), &m.content, &siblings)
            .await
            .map_err(|e| JsonRpcError::internal(format!("promote_changeset validate: {e}")))?;
        for issue in draft_blocking_issues(state, &validation) {
            issues.push(issue_to_json(issue));
        }
        // A member that archives a page is judged against the batch: a
        // referrer the same changeset archives or re-points does not block.
        if escurel_index::drafts::content_is_archived(&m.content)
            && head.is_some()
            && let Some(refused) = crate::mcp::tools_write::relation_in_use_refusal(
                indexer,
                &m.target_page_id,
                "archive",
                &siblings,
            )
            .await?
            && let Some(found) = refused.get("issues").and_then(Value::as_array)
        {
            issues.extend(found.iter().cloned());
        }
    }
    if !issues.is_empty() {
        return Ok(json!({
            "ok": false,
            "changeset_id": a.changeset_id,
            "issues": issues,
        }));
    }
    // The write ACL of every open member, so a caller who may not make a write hears that first (and
    // before any member lands).
    for m in &open {
        if let Some(refused) = crate::mcp::tools_write::write_acl_refusal(
            indexer,
            &caller,
            write_acl,
            &m.target_page_id,
            &m.content,
        )
        .await?
        {
            return Ok(refused);
        }
    }
    // Separation of duties for every open member, after the preflight and before anything lands.
    if service_needs_human(&caller, &subject) {
        return Ok(service_needs_human_refusal(&a.changeset_id));
    }
    for m in &open {
        if self_review(&caller, &subject, &m.author, &sod_people(m)) {
            return Ok(self_review_refusal(&a.changeset_id));
        }
    }

    // Each member lands through the ordinary single-write path, which wants a
    // linked target to exist. Order the members so a page the batch creates
    // lands before every page whose declared relation points at it.
    let new_targets: std::collections::HashSet<&str> = open
        .iter()
        .filter(|m| m.base_sha256.as_deref() == Some(""))
        .map(|m| m.target_page_id.as_str())
        .collect();
    let mut remaining: Vec<&escurel_index::drafts::DraftInfo> = open;
    let mut ordered = Vec::with_capacity(remaining.len());
    let mut landed: std::collections::HashSet<String> = std::collections::HashSet::new();
    while !remaining.is_empty() {
        let mut ready = None;
        for (i, m) in remaining.iter().enumerate() {
            let waits = indexer
                .declared_relation_targets(&m.content)
                .await
                .map_err(|e| JsonRpcError::internal(format!("promote_changeset order: {e}")))?
                .into_iter()
                .any(|t| {
                    t != m.target_page_id
                        && new_targets.contains(t.as_str())
                        && !landed.contains(&t)
                });
            if !waits {
                ready = Some(i);
                break;
            }
        }
        let Some(i) = ready else {
            return Ok(json!({
                "ok": false,
                "changeset_id": a.changeset_id,
                "issues": [{
                    "severity": "error",
                    "code": "relation_cycle",
                    "location": "changeset_id",
                    "message": "relations between the open members of this changeset form a cycle; \
                                none of them could land first",
                }],
            }));
        };
        let member = remaining.remove(i);
        landed.insert(member.target_page_id.clone());
        ordered.push(member);
    }

    // ── Apply. Each member goes through `promote_draft`, so the layer,
    // backend, curator and validation guards, the CAS, the lake publish, the
    // provenance stamp and the event retirement all run exactly as they do
    // for a single held write. This is not a second write path.
    let mut results = Vec::new();
    for m in &ordered {
        let mut args = json!({ "draft_id": m.draft_id });
        if let Some(human) = &a.decided_by {
            args["decided_by"] = json!(human);
        }
        let out = tool_promote_draft(state, indexer, caller, event_acl, write_acl, args).await?;
        let landed = out.get("ok").and_then(Value::as_bool) == Some(true);
        results.push(json!({
            "draft_id": m.draft_id,
            "page_id": m.target_page_id,
            "ok": landed,
            "already_applied": out.get("already_applied").cloned().unwrap_or(json!(false)),
        }));
        if !landed {
            // Pre-flight said every member could land, so this is a genuine
            // race or an I/O fault — not a reviewable refusal. Stop rather
            // than pressing on: the members already landed stay landed and
            // their drafts are closed, so re-running this same call completes
            // the rest (each landed member is then `already_applied`).
            tracing::warn!(
                changeset_id = %a.changeset_id,
                draft_id = %m.draft_id,
                outcome = %out,
                "promote_changeset: a pre-flighted member refused mid-apply; \
                 stopping. Re-running the promotion completes it."
            );
            return Ok(json!({
                "ok": false,
                "changeset_id": a.changeset_id,
                "partial": true,
                "results": results,
                "issues": out.get("issues").cloned().unwrap_or(json!([])),
            }));
        }
    }

    publish_review_event(
        state,
        indexer,
        ReviewTransition {
            title: "changeset-promoted",
            draft: None,
            lineage: &members[0],
            changeset_id: Some(&a.changeset_id),
            decided_by: &subject,
            already_decided: false,
            reason: "",
        },
    )
    .await;
    Ok(json!({
        "ok": true,
        "changeset_id": a.changeset_id,
        "decided_by": subject,
        "results": results,
    }))
}

/// Refuse a run's proposal whole. Nothing is written to any target.
pub(super) async fn tool_discard_changeset(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: DecideChangesetArgs = parse_args(args, "discard_changeset")?;
    let lease_guard = match lease_gate(state, indexer, a.lease.as_ref()).await {
        Ok(g) => g,
        Err(refusal) => return Ok(refusal),
    };
    let members = match changeset_members(indexer, &caller, &a.changeset_id).await? {
        Ok(m) => m,
        Err(refusal) => return Ok(refusal),
    };
    if crate::mcp::tools_write::is_machine_caller(&caller)
        && members
            .iter()
            .any(|m| m.run_id.is_none() || m.run_id.as_deref() != caller.run_id)
    {
        return Ok(promote_requires_human(&a.changeset_id));
    }
    for m in members.iter().filter(|m| m.status == "open") {
        if !may_discard(indexer, &caller, write_acl, m).await? {
            return Ok(discard_refusal(&a.changeset_id));
        }
    }
    let subject = decided_by_or_caller(a.decided_by.as_deref(), &caller)?;
    // A member whose promotion is in its remote step is reserved (see
    // `tool_discard_draft`): refused before any member is discarded. The
    // lease fence's guard already is `update_page_gate` (not reentrant):
    // reused, never taken a second time.
    let mut gate_guard = lease_guard;
    if let Some(mirror) = state.mirror.as_ref() {
        if gate_guard.is_none() {
            gate_guard = Some(state.update_page_gate.lock().await);
        }
        if let Some(reserved) = members
            .iter()
            .filter(|m| m.status == "open")
            .find_map(|m| mirror.draft_in_flight(&m.draft_id))
        {
            return Err(crate::mcp::tools_write::write_error(
                "discard_changeset",
                &IndexerError::Store(reserved),
            ));
        }
    }
    let mut closed = Vec::new();
    for m in members.iter().filter(|m| m.status == "open") {
        if indexer
            .close_draft(&m.draft_id, "discarded", &subject, &a.reason)
            .await
            .map_err(|e| JsonRpcError::internal(format!("discard_changeset: {e}")))?
        {
            closed.push(m);
        }
    }
    // The decisions are made; the events are published without the write
    // gate, so page writes do not wait for event publication.
    drop(gate_guard);
    let discarded = closed.len();
    for m in closed {
        publish_review_event(
            state,
            indexer,
            ReviewTransition {
                title: "draft-discarded",
                draft: Some(m),
                lineage: m,
                changeset_id: Some(&a.changeset_id),
                decided_by: &subject,
                already_decided: false,
                reason: &a.reason,
            },
        )
        .await;
    }
    publish_review_event(
        state,
        indexer,
        ReviewTransition {
            title: "changeset-discarded",
            draft: None,
            lineage: &members[0],
            changeset_id: Some(&a.changeset_id),
            decided_by: &subject,
            already_decided: discarded == 0,
            reason: &a.reason,
        },
    )
    .await;
    Ok(json!({
        "ok": true,
        "changeset_id": a.changeset_id,
        "discarded": discarded,
        "decided_by": subject,
    }))
}

/// Separation of duties: nobody accepts their own proposal. Refused when the draft's author is the
/// human the caller names in `decided_by`, or the caller itself (its subject, or any subject its
/// `same_person` claim lists) — whatever `decided_by` says, so naming someone else is no way round it.
/// There is no admin break-glass. A built-in service credential (`escurel:runner` / bridge role) is not
/// a person: it may file a draft and record the human who decided it, as long as that human is not the
/// author. A gateway without a verifier has no identities to separate (dev / on-host mode).
pub(super) fn self_review(
    caller: &AclCaller<'_>,
    decided_by: &str,
    author: &str,
    also: &[Option<&str>],
) -> bool {
    // Without a verifier there are no people to separate (dev / on-host mode).
    if caller.unauthenticated {
        return false;
    }
    // The author, and whoever an agent author acted for (`minted_by`, a run's requester), are all authors.
    std::iter::once(author)
        .chain(also.iter().flatten().copied().filter(|m| !m.is_empty()))
        .any(|a| decided_by == a || (caller.service.is_none() && caller.is_same_person(a)))
}

/// Who an agent author's token was minted by (`act.sub`), recorded as the draft's or branch's `minted_by`.
/// `None` unless the subject is an `agent:<id>` token (a workbench agent token already carries the person as
/// its subject, so the person is the author). From the verified token, never an argument.
pub(super) fn minter_of(caller: &AclCaller<'_>) -> Option<String> {
    caller
        .actor
        .filter(|_| caller.subject.starts_with("agent:"))
        .map(str::to_owned)
}

/// The person an event names as having asked for it: the gateway-stamped `asked_by` (a bridge turn), else
/// `captured_by`, unless that is a machine or group subject (`agent:*`, `group:*`, `escurel`, `escurel:*`).
pub(super) fn requester_in(provenance: &Value) -> Option<&str> {
    [
        provenance
            .get(crate::bridge_gate::ASKED_BY_FIELD)
            .and_then(Value::as_str),
        escurel_index::captured_by(provenance),
    ]
    .into_iter()
    .flatten()
    .map(str::trim)
    .find(|s| {
        !s.is_empty()
            && !s.starts_with("agent:")
            && !s.starts_with("group:")
            && *s != "escurel"
            && !s.starts_with("escurel:")
    })
}

/// The person who asked for the run a per-run agent token works in, resolved once, when the token's work is
/// filed (`create_draft`, `create_branch`, and every capture: `capture_event`, `start_operation`, `/ingest`) and
/// stored with it. Read from the run's root event: its `run_requester` stamp when the gateway could have written
/// it (a per-run capture: `captured_by` an `agent:` subject, rooted at another event), else [`requester_in`]. `None`
/// for a person's own token, a write outside a run, a run with no root event (`root_event_id` = `run_id`) or one
/// no person asked for (a schedule). A named root the gateway does not hold (purged, or never captured) is
/// refused (`run_root_unavailable`): separation of duties does not fail open.
pub(super) async fn requester_of_run(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    tool: &str,
) -> Result<Option<String>, JsonRpcError> {
    if !caller.subject.starts_with("agent:") {
        return Ok(None);
    }
    let Some(root) = caller.root_event_id.filter(|r| !r.is_empty()) else {
        return Ok(None);
    };
    let Some(event) = indexer
        .get_event(root)
        .await
        .map_err(|e| JsonRpcError::internal(format!("{tool}: the run's root event: {e}")))?
    else {
        if caller.run_id == Some(root) {
            return Ok(None);
        }
        return Err(JsonRpcError::forbidden(format!(
            "{tool}: the run's root event `{root}` is not held, so the person who asked for the run is unknown"
        ))
        .with_code("run_root_unavailable", false));
    };
    let p = &event.provenance;
    // A stored event's root defaults to its own id, so only a root that is ANOTHER event marks a capture made
    // inside a run. (A stamp a caller wrote before the gateway owned it, on a row that also forged its lineage,
    // can only name the wrong person and so refuse them; it never frees the requester.)
    let stamped = escurel_index::captured_by(p).is_some_and(|by| by.starts_with("agent:"))
        && event
            .root_event_id
            .as_deref()
            .is_some_and(|r| !r.is_empty() && r != event.event_id);
    Ok(p.get(RUN_REQUESTER_FIELD)
        .and_then(Value::as_str)
        .filter(|s| stamped && !s.trim().is_empty())
        .or_else(|| requester_in(p))
        .map(str::to_owned))
}

/// Stamp [`RUN_REQUESTER_FIELD`] on a per-run token's capture (gateway-owned; see [`requester_of_run`]).
pub(crate) async fn stamp_run_requester(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    tool: &str,
    provenance: &mut Value,
) -> Result<(), JsonRpcError> {
    if let (Some(requester), Some(map)) = (
        requester_of_run(indexer, caller, tool).await?,
        provenance.as_object_mut(),
    ) {
        map.insert(RUN_REQUESTER_FIELD.to_owned(), json!(requester));
    }
    Ok(())
}

/// The gateway-owned provenance stamp on a per-run token's capture naming the person who asked for the run, so
/// a run rooted at that capture keeps the same requester. Removed from every caller-supplied provenance.
pub(crate) const RUN_REQUESTER_FIELD: &str = "run_requester";

/// A built-in service credential decides only for a named human (`decided_by`, someone other than itself):
/// a service is not a person, so a decision it makes without one would record no one who decided.
pub(super) fn service_needs_human(caller: &AclCaller<'_>, decided_by: &str) -> bool {
    !caller.unauthenticated
        && caller.service.is_some()
        && (decided_by == caller.subject
            || decided_by.trim().is_empty()
            || decided_by.starts_with("agent:"))
}

pub(super) fn service_needs_human_refusal(id: &str) -> Value {
    json!({
        "ok": false,
        "issues": [{
            "severity": "error",
            "code": "decided_by_required",
            "location": "decided_by",
            "message": format!(
                "`{id}`: a service credential decides only for a named human; pass `decided_by` with the person \
                 who decided (not the author)"
            ),
        }],
    })
}

pub(super) fn self_review_refusal(id: &str) -> Value {
    json!({
        "ok": false,
        "issues": [{
            "severity": "error",
            "code": "self_review",
            "location": "draft_id",
            "message": format!(
                "`{id}` was proposed by you (or by a subject the token names as the same person): \
                 another person has to accept it"
            ),
            "suggestion": "ask a reviewer; `discard_draft` withdraws your own proposal",
        }],
    })
}

/// Whether `caller` may discard a draft `draft` that is not its person's own, when its issuer asserts the person: an
/// admin, or a reviewer — whoever may write the target page as it stands (or, while there is no page yet, the page the
/// draft would create). The right is read from the stored page, not from the draft's bytes, so an author cannot write a
/// draft only an admin could reject. A draft or page whose ACL cannot be read answers no (a refusal, never an error).
/// Without the claim every caller that may see the draft may discard it, as before. Follows `ESCUREL_WRITE_ACL`: under
/// `off` or `log` every caller may.
async fn may_discard(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    draft: &escurel_index::drafts::DraftInfo,
) -> Result<bool, JsonRpcError> {
    if !caller.asserts_person() || caller.is_admin || caller.is_same_person(&draft.author) {
        return Ok(true);
    }
    let stored = indexer
        .read_page_markdown(&draft.target_page_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("discard acl: {e}")))?;
    let judged = stored.as_deref().unwrap_or(draft.content.as_str());
    if escurel_md::parse(judged).is_err() {
        return Ok(false);
    }
    Ok(crate::mcp::tools_write::write_acl_refusal(
        indexer,
        caller,
        write_acl,
        &draft.target_page_id,
        judged,
    )
    .await
    .is_ok_and(|refused| refused.is_none()))
}

fn discard_refusal(id: &str) -> Value {
    json!({
        "ok": false,
        "issues": [{
            "severity": "error",
            "code": "not_author",
            "location": "draft_id",
            "message": format!(
                "`{id}` is another person's proposal and you may not make the write it proposes: \
                 only its author withdraws it, and a reviewer rejects it"
            ),
        }],
    })
}

/// Does this draft content carry a `write_back` intent (or a malformed one: refused the same way)?
/// The refusal a machine gets when it tries to promote: the decision is a person's.
fn promote_requires_human(id: &str) -> Value {
    json!({
        "ok": false,
        "issues": [{
            "severity": "error",
            "code": "promote_requires_human",
            "location": "draft_id",
            "message": format!(
                "`{id}` is waiting for a person: an agent run may propose a change but never approve \
                 one, whatever it changes"
            ),
            "suggestion": "leave it open: it appears in Awaiting You for a person to approve",
        }],
    })
}

#[cfg(test)]
mod requester_tests {
    use super::requester_in;
    use serde_json::json;

    #[test]
    fn a_bridge_turns_asker_wins_over_the_capturing_principal() {
        let p = json!({ "captured_by": "group:sales", "asked_by": "entra:t:jr" });
        assert_eq!(requester_in(&p), Some("entra:t:jr"));
    }

    #[test]
    fn a_person_who_captured_is_the_requester() {
        assert_eq!(
            requester_in(&json!({ "captured_by": "google:jr" })),
            Some("google:jr")
        );
    }

    #[test]
    fn machine_captures_name_no_requester() {
        for by in ["agent:note", "escurel", "escurel:schedule-webhook", " "] {
            assert_eq!(requester_in(&json!({ "captured_by": by })), None, "{by}");
        }
        assert_eq!(requester_in(&json!({})), None);
    }
}

#[cfg(test)]
mod perf_and_acl_parity_tests {
    use std::sync::Arc;
    use std::time::Instant;

    use escurel_embed::{Embedder, ZeroEmbedder};
    use escurel_index::drafts::NewDraft;
    use escurel_index::{AclCaller, EventKind, Indexer, Migrator, NewEvent};
    use escurel_storage::{FsStore, LaneStore};
    use serde_json::json;

    use super::{collect_pending_drafts_for_caller, open_draft_count};
    use crate::mcp::tools_write::acl_filter_events;
    use crate::server::EventAclMode;

    async fn seed_realistic_workspace() -> (
        Indexer,
        Vec<tempfile::TempDir>,
        Vec<escurel_index::EventInfo>,
    ) {
        let store_dir = tempfile::TempDir::new().unwrap();
        let db_dir = tempfile::TempDir::new().unwrap();
        let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
        let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
        let conn = duckdb::Connection::open(db_dir.path().join("escurel.duckdb")).unwrap();
        Migrator::up(&conn).unwrap();
        let idx = Indexer::new(store, embedder, conn, "acme").unwrap();

        // Skills: public note, owner-private secret_note, group-restricted eng_note, skill-improvement.
        for (id, md) in [
            (
                "note",
                "---\nkind: skill\nid: note\nvisibility: public\n---\n# note\nPublic notes.\n",
            ),
            (
                "secret_note",
                "---\nkind: skill\nid: secret_note\nvisibility: owner\nowner_field: owner\n---\n# secret_note\nPrivate notes.\n",
            ),
            (
                "eng_note",
                "---\nkind: skill\nid: eng_note\nacl:\n  read: [eng]\n  create: [eng]\n  update: [eng]\n---\n# eng_note\nEng notes.\n",
            ),
            (
                "escurel-skill-improvement",
                "---\nkind: skill\nid: escurel-skill-improvement\n---\n# improvement\n",
            ),
        ] {
            idx.update_page(&format!("markdown/skills/{id}.md"), md)
                .await
                .unwrap();
        }

        // Seed target pages for events.
        for i in 0..30 {
            let pid = format!("markdown/instances/note/pub-{i}.md");
            let md = format!("---\nkind: instance\nskill: note\nid: pub-{i}\n---\nPublic {i}\n");
            idx.update_page(&pid, &md).await.unwrap();
        }
        for i in 0..25 {
            let pid = format!("markdown/instances/secret_note/alice-{i}.md");
            let md = format!(
                "---\nkind: instance\nskill: secret_note\nid: alice-{i}\nowner: alice\n---\nAlice {i}\n"
            );
            idx.update_page(&pid, &md).await.unwrap();
        }
        for i in 0..20 {
            let pid = format!("markdown/instances/secret_note/bob-{i}.md");
            let md = format!(
                "---\nkind: instance\nskill: secret_note\nid: bob-{i}\nowner: bob\n---\nBob {i}\n"
            );
            idx.update_page(&pid, &md).await.unwrap();
        }

        // Carol's private skill-improvement request + 2-hop child event.
        idx.capture_event(NewEvent {
            event_id: Some("imp-req-carol".to_owned()),
            source: "mcp".to_owned(),
            mime: "text/plain".to_owned(),
            label_skill: "escurel-skill-improvement".to_owned(),
            instance_page_id: Some("markdown/skills/note.md".to_owned()),
            title: "Improve note".to_owned(),
            body: "carol private improvement request".to_owned(),
            provenance: Some(json!({ "captured_by": "carol" })),
            ..Default::default()
        })
        .await
        .unwrap();

        idx.capture_event(NewEvent {
            event_id: Some("imp-child-carol".to_owned()),
            source: "escurel-runner".to_owned(),
            mime: "application/json".to_owned(),
            label_skill: "escurel:run".to_owned(),
            instance_page_id: Some("markdown/skills/note.md".to_owned()),
            title: "run-started".to_owned(),
            body: "{}".to_owned(),
            kind: EventKind::System,
            root_event_id: Some("imp-req-carol".to_owned()),
            run_id: Some("imp-run-1".to_owned()),
            provenance: Some(json!({ "captured_by": "runner" })),
            ..Default::default()
        })
        .await
        .unwrap();

        // Seed 100 open drafts with realistic event links:
        //  - 30 public note drafts (linked to ordinary user events)
        //  - 25 Alice owner-private drafts
        //  - 20 Bob owner-private drafts
        //  - 15 eng group-restricted drafts
        //  - 5 direct skill-improvement drafts (event_id = imp-req-carol)
        //  - 5 2-hop skill-improvement drafts (event_id = imp-child-carol, root_event_id = None)
        for i in 0..30 {
            let ev_id = format!("ev-pub-{i}");
            idx.capture_event(NewEvent {
                event_id: Some(ev_id.clone()),
                source: "mcp".to_owned(),
                mime: "text/plain".to_owned(),
                label_skill: "note".to_owned(),
                instance_page_id: Some(format!("markdown/instances/note/pub-{i}.md")),
                title: format!("Pub {i}"),
                body: format!("body {i}"),
                provenance: Some(json!({ "captured_by": "other" })),
                ..Default::default()
            })
            .await
            .unwrap();
            idx.create_draft(NewDraft {
                target_page_id: format!("markdown/instances/note/draft-pub-{i}.md"),
                content: format!(
                    "---\nkind: instance\nskill: note\nid: draft-pub-{i}\n---\nPublic draft {i}\n"
                ),
                author: "other".to_owned(),
                event_id: Some(ev_id.clone()),
                root_event_id: Some(ev_id),
                ..Default::default()
            })
            .await
            .unwrap();
        }
        for i in 0..25 {
            let ev_id = format!("ev-alice-{i}");
            idx.capture_event(NewEvent {
                event_id: Some(ev_id.clone()),
                source: "mcp".to_owned(),
                mime: "text/plain".to_owned(),
                label_skill: "secret_note".to_owned(),
                instance_page_id: Some(format!("markdown/instances/secret_note/alice-{i}.md")),
                title: format!("Alice {i}"),
                body: format!("alice body {i}"),
                provenance: Some(json!({ "captured_by": "alice" })),
                ..Default::default()
            })
            .await
            .unwrap();
            idx.create_draft(NewDraft {
                target_page_id: format!("markdown/instances/secret_note/draft-alice-{i}.md"),
                content: format!(
                    "---\nkind: instance\nskill: secret_note\nid: draft-alice-{i}\nowner: alice\n---\nAlice draft {i}\n"
                ),
                author: "agent:writer".to_owned(),
                event_id: Some(ev_id.clone()),
                root_event_id: Some(ev_id),
                ..Default::default()
            })
            .await
            .unwrap();
        }
        for i in 0..20 {
            let ev_id = format!("ev-bob-{i}");
            idx.capture_event(NewEvent {
                event_id: Some(ev_id.clone()),
                source: "mcp".to_owned(),
                mime: "text/plain".to_owned(),
                label_skill: "secret_note".to_owned(),
                instance_page_id: Some(format!("markdown/instances/secret_note/bob-{i}.md")),
                title: format!("Bob {i}"),
                body: format!("bob body {i}"),
                provenance: Some(json!({ "captured_by": "bob" })),
                ..Default::default()
            })
            .await
            .unwrap();
            idx.create_draft(NewDraft {
                target_page_id: format!("markdown/instances/secret_note/draft-bob-{i}.md"),
                content: format!(
                    "---\nkind: instance\nskill: secret_note\nid: draft-bob-{i}\nowner: bob\n---\nBob draft {i}\n"
                ),
                author: "agent:writer".to_owned(),
                event_id: Some(ev_id.clone()),
                root_event_id: Some(ev_id),
                ..Default::default()
            })
            .await
            .unwrap();
        }
        for i in 0..15 {
            idx.create_draft(NewDraft {
                target_page_id: format!("markdown/instances/eng_note/draft-eng-{i}.md"),
                content: format!(
                    "---\nkind: instance\nskill: eng_note\nid: draft-eng-{i}\n---\nEng draft {i}\n"
                ),
                author: "agent:writer".to_owned(),
                ..Default::default()
            })
            .await
            .unwrap();
        }
        for i in 0..5 {
            idx.create_draft(NewDraft {
                target_page_id: format!("markdown/skills/note-imp-a-{i}.md"),
                content: "---\nkind: skill\nid: note\n---\nImproved direct\n".to_owned(),
                author: "agent:improver".to_owned(),
                event_id: Some("imp-req-carol".to_owned()),
                root_event_id: Some("imp-req-carol".to_owned()),
                ..Default::default()
            })
            .await
            .unwrap();
        }
        for i in 0..5 {
            idx.create_draft(NewDraft {
                target_page_id: format!("markdown/skills/note-imp-b-{i}.md"),
                content: "---\nkind: skill\nid: note\n---\nImproved 2-hop\n".to_owned(),
                author: "agent:improver".to_owned(),
                event_id: Some("imp-child-carol".to_owned()),
                root_event_id: None,
                ..Default::default()
            })
            .await
            .unwrap();
        }

        // Additional 25 events to total 100 events for acl_filter_events testing:
        // 10 unassigned inbox events (5 Alice, 5 Bob) + 10 Carol improvement descendants + 5 unassigned Carol.
        for i in 0..5 {
            idx.capture_event(NewEvent {
                event_id: Some(format!("ev-inbox-alice-{i}")),
                source: "mcp".to_owned(),
                mime: "text/plain".to_owned(),
                label_skill: "note".to_owned(),
                title: format!("Inbox Alice {i}"),
                body: "alice inbox".to_owned(),
                provenance: Some(json!({ "captured_by": "alice" })),
                ..Default::default()
            })
            .await
            .unwrap();
            idx.capture_event(NewEvent {
                event_id: Some(format!("ev-inbox-bob-{i}")),
                source: "mcp".to_owned(),
                mime: "text/plain".to_owned(),
                label_skill: "note".to_owned(),
                title: format!("Inbox Bob {i}"),
                body: "bob inbox".to_owned(),
                provenance: Some(json!({ "captured_by": "bob" })),
                ..Default::default()
            })
            .await
            .unwrap();
        }
        for i in 0..10 {
            idx.capture_event(NewEvent {
                event_id: Some(format!("ev-imp-desc-{i}")),
                source: "escurel-runner".to_owned(),
                mime: "application/json".to_owned(),
                label_skill: "escurel:run".to_owned(),
                instance_page_id: Some("markdown/skills/note.md".to_owned()),
                title: "run-finished".to_owned(),
                body: "{}".to_owned(),
                kind: EventKind::System,
                root_event_id: Some("imp-req-carol".to_owned()),
                run_id: Some(format!("imp-run-desc-{i}")),
                provenance: Some(json!({ "captured_by": "runner" })),
                ..Default::default()
            })
            .await
            .unwrap();
        }
        for i in 0..5 {
            idx.capture_event(NewEvent {
                event_id: Some(format!("ev-inbox-carol-{i}")),
                source: "mcp".to_owned(),
                mime: "text/plain".to_owned(),
                label_skill: "note".to_owned(),
                title: format!("Inbox Carol {i}"),
                body: "carol inbox".to_owned(),
                provenance: Some(json!({ "captured_by": "carol" })),
                ..Default::default()
            })
            .await
            .unwrap();
        }

        let mut all_events = idx
            .list_events_filtered_page(
                &escurel_index::EventListFilter {
                    include_system: true,
                    ..Default::default()
                },
                false,
                200,
                None,
            )
            .await
            .unwrap()
            .events;
        // Take deterministic 100 events (we seeded 30+25+20+2+10+10+5 = 102 events).
        all_events.truncate(100);
        (idx, vec![store_dir, db_dir], all_events)
    }

    #[tokio::test]
    async fn n100_drafts_and_events_avoid_n_plus_1_and_preserve_acl_parity() {
        let (idx, _dirs, events) = seed_realistic_workspace().await;
        assert_eq!(events.len(), 100);

        let eng_groups = vec!["eng".to_owned()];
        let admin = AclCaller {
            subject: "admin",
            is_admin: true,
            ..Default::default()
        };
        let alice = AclCaller {
            subject: "alice",
            token_groups: &eng_groups,
            ..Default::default()
        };
        let bob = AclCaller {
            subject: "bob",
            ..Default::default()
        };
        let carol = AclCaller {
            subject: "carol",
            ..Default::default()
        };
        let runner = AclCaller {
            subject: "runner",
            service: Some(escurel_types::service_role::ServiceRole::Runner),
            ..Default::default()
        };
        let improver_agent = AclCaller {
            subject: "agent:improver",
            run_id: Some("imp-run-1"),
            ..Default::default()
        };

        // 1. Admin: sees all 100 drafts with ZERO ACL context builds and ZERO event lookups.
        idx.reset_acl_query_metrics();
        let t0 = Instant::now();
        let admin_count = open_draft_count(&idx, &admin, None).await;
        let admin_drafts = collect_pending_drafts_for_caller(&idx, &admin, None)
            .await
            .unwrap();
        let admin_elapsed = t0.elapsed();
        let admin_m = idx.acl_query_metrics();
        eprintln!(
            "ADMIN drafts: count={admin_count} elapsed={admin_elapsed:?} metrics={admin_m:?}"
        );
        assert_eq!(admin_count, 100);
        assert_eq!(admin_drafts.len(), 100);
        assert_eq!(
            admin_m.acl_context_builds, 0,
            "admin must not build AclContext: {admin_m:?}"
        );
        assert_eq!(
            admin_m.event_lookup_queries, 0,
            "admin must not run request_for_draft queries: {admin_m:?}"
        );

        // 2. Alice (owner of 25 secret_note + group eng for 15 + 30 public = 70 drafts; must NOT see Bob's 20 or Carol's 10 improvement drafts).
        idx.reset_acl_query_metrics();
        let t0 = Instant::now();
        let alice_count = open_draft_count(&idx, &alice, None).await;
        let alice_count_elapsed = t0.elapsed();
        let alice_count_m = idx.acl_query_metrics();
        eprintln!(
            "ALICE open_draft_count: count={alice_count} elapsed={alice_count_elapsed:?} metrics={alice_count_m:?}"
        );
        assert_eq!(alice_count, 70);
        assert!(
            alice_count_m.acl_context_builds <= 1,
            "open_draft_count rebuilt AclContext {} times: {alice_count_m:?}",
            alice_count_m.acl_context_builds
        );
        assert!(
            alice_count_m.caller_groups_queries <= 1,
            "open_draft_count queried caller_groups {} times: {alice_count_m:?}",
            alice_count_m.caller_groups_queries
        );
        assert!(
            alice_count_m.event_lookup_queries <= 2,
            "open_draft_count ran {} event lookup queries for N=100 drafts: {alice_count_m:?}",
            alice_count_m.event_lookup_queries
        );

        idx.reset_acl_query_metrics();
        let t0 = Instant::now();
        let alice_drafts = collect_pending_drafts_for_caller(&idx, &alice, None)
            .await
            .unwrap();
        let alice_list_elapsed = t0.elapsed();
        let alice_list_m = idx.acl_query_metrics();
        eprintln!(
            "ALICE collect_pending_drafts: len={} elapsed={alice_list_elapsed:?} metrics={alice_list_m:?}",
            alice_drafts.len()
        );
        assert_eq!(alice_drafts.len(), 70);
        assert!(alice_list_m.acl_context_builds <= 1, "{alice_list_m:?}");
        assert!(alice_list_m.event_lookup_queries <= 2, "{alice_list_m:?}");

        // 3. Bob (owner of 20 secret_note + 30 public = 50 drafts; no eng, no Carol improvement drafts).
        idx.reset_acl_query_metrics();
        let bob_drafts = collect_pending_drafts_for_caller(&idx, &bob, None)
            .await
            .unwrap();
        let bob_m = idx.acl_query_metrics();
        assert_eq!(bob_drafts.len(), 50);
        assert!(bob_m.acl_context_builds <= 1, "{bob_m:?}");
        assert!(bob_m.event_lookup_queries <= 2, "{bob_m:?}");

        // 4. Carol (non-admin skill-improvement requester: 30 public + 10 Carol improvement drafts = 40).
        idx.reset_acl_query_metrics();
        let carol_drafts = collect_pending_drafts_for_caller(&idx, &carol, None)
            .await
            .unwrap();
        let carol_m = idx.acl_query_metrics();
        assert_eq!(carol_drafts.len(), 40);
        assert!(carol_m.acl_context_builds <= 1, "{carol_m:?}");
        assert!(carol_m.event_lookup_queries <= 2, "{carol_m:?}");

        // 5. Runner (may_keep_books): sees 30 public + 10 improvement drafts = 40 (NOT private Alice/Bob/eng drafts).
        idx.reset_acl_query_metrics();
        let runner_drafts = collect_pending_drafts_for_caller(&idx, &runner, None)
            .await
            .unwrap();
        assert_eq!(runner_drafts.len(), 40);

        // 6. Security edge case: `agent:improver` authored the 10 improvement drafts,
        //    but is NOT Carol and NOT admin/runner — MUST NOT see Carol's improvement drafts!
        //    Only sees the 30 public drafts.
        let improver_drafts = collect_pending_drafts_for_caller(&idx, &improver_agent, None)
            .await
            .unwrap();
        assert_eq!(improver_drafts.len(), 30);

        // 7. acl_filter_events on 100 events: O(1) context builds + O(1) event/page lookups!
        idx.reset_acl_query_metrics();
        let t0 = Instant::now();
        let alice_events = acl_filter_events(
            &idx,
            &alice,
            EventAclMode::Enforce,
            "list_events",
            events.clone(),
        )
        .await
        .unwrap();
        let alice_ev_elapsed = t0.elapsed();
        let alice_ev_m = idx.acl_query_metrics();
        eprintln!(
            "ALICE acl_filter_events: len={} elapsed={alice_ev_elapsed:?} metrics={alice_ev_m:?}",
            alice_events.len()
        );
        // Alice sees 30 pub + 25 alice filed + 5 alice inbox = 60 (depends on truncation of last 2, verify exact parity below).
        let mut expected_alice = 0usize;
        for ev in &events {
            if idx.may_read_event(&alice, ev).await.unwrap() {
                expected_alice += 1;
            }
        }
        assert_eq!(alice_events.len(), expected_alice);
        assert!(
            alice_ev_m.acl_context_builds <= 1,
            "acl_filter_events rebuilt AclContext {} times: {alice_ev_m:?}",
            alice_ev_m.acl_context_builds
        );
        assert!(
            alice_ev_m.caller_groups_queries <= 1,
            "acl_filter_events queried caller_groups {} times: {alice_ev_m:?}",
            alice_ev_m.caller_groups_queries
        );
        assert!(
            alice_ev_m.skill_acl_queries == 0,
            "acl_filter_events ran {} unhoisted skill_acl queries: {alice_ev_m:?}",
            alice_ev_m.skill_acl_queries
        );
        assert!(
            alice_ev_m.event_lookup_queries <= 2,
            "acl_filter_events ran {} event lookup queries: {alice_ev_m:?}",
            alice_ev_m.event_lookup_queries
        );
        assert!(
            alice_ev_m.page_acl_queries <= 1,
            "acl_filter_events ran {} page lookup queries: {alice_ev_m:?}",
            alice_ev_m.page_acl_queries
        );

        // 8. Admin acl_filter_events: 0 queries!
        idx.reset_acl_query_metrics();
        let admin_events = acl_filter_events(
            &idx,
            &admin,
            EventAclMode::Enforce,
            "list_events",
            events.clone(),
        )
        .await
        .unwrap();
        let admin_ev_m = idx.acl_query_metrics();
        assert_eq!(admin_events.len(), 100);
        assert_eq!(admin_ev_m.acl_context_builds, 0);
        assert_eq!(admin_ev_m.event_lookup_queries, 0);
        assert_eq!(admin_ev_m.page_acl_queries, 0);

        // 9. EventAclMode::Off still hides private improvement events from Alice, shows them to Carol, with O(1) queries!
        idx.reset_acl_query_metrics();
        let alice_off = acl_filter_events(
            &idx,
            &alice,
            EventAclMode::Off,
            "list_events",
            events.clone(),
        )
        .await
        .unwrap();
        let alice_off_m = idx.acl_query_metrics();
        let carol_off = acl_filter_events(
            &idx,
            &carol,
            EventAclMode::Off,
            "list_events",
            events.clone(),
        )
        .await
        .unwrap();
        assert_eq!(carol_off.len(), 100);
        assert!(
            alice_off.len() < 100,
            "private improvement events must stay hidden in Off mode"
        );
        assert_eq!(
            alice_off_m.acl_context_builds, 0,
            "Off mode must not build full AclContext: {alice_off_m:?}"
        );
        assert!(
            alice_off_m.event_lookup_queries <= 1,
            "Off mode must batch root lookups: {alice_off_m:?}"
        );
    }
}
