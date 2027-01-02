//! Page write tools (`update_page` entrypoints and checked write pipeline) and write notifications.

use escurel_crdt::{Snapshot, Version, snapshot_bytes_from_markdown};
use escurel_index::{AclCaller, EventInfo, Indexer, IndexerError};
use escurel_md::PageKind;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::mcp::tools_read::issue_to_json;
use crate::mcp::{JsonRpcError, parse_args};

use super::branches::{
    Cas, absorb_lane_drift, resolve_base_version, resolve_branch_write_context,
    sample_branch_fork_for_write,
};
use super::gates::{
    HoldBase, blocking_issues, hold_if_review_required, promotion_acl_refusal,
    relation_in_use_refusal, review_refusal_at_commit, skill_authority_refusal,
    skill_defined_elsewhere, write_acl_refusal,
};
use super::{stamped_principal, write_error};

#[derive(Deserialize)]
struct UpdatePageArgs {
    page_id: String,
    content: String,
    /// Optimistic-concurrency guard (#246): the version the client last read.
    /// When the head has advanced past it, the write conflicts.
    ///
    /// The value to send is a page's **`version`**, as published by `expand`
    /// (and, immediately after a write, by this tool's own `new_version` —
    /// they are the same monotonic `v<hlc>` from the single CRDT authority).
    /// `open_session`'s `head_version` is NOT it: that is a live session's head
    /// at open time, and a session does not observe whole-page writes.
    #[serde(default)]
    base_version: Option<String>,
    /// Ask for a **strict** compare-and-swap: on a stale `base_version`,
    /// conflict outright instead of attempting the three-way auto-merge.
    ///
    /// Default `false` — the auto-merge is the right default for a
    /// read-modify-write agent, which wants its edit to land alongside a
    /// concurrent one.
    ///
    /// It is exactly wrong for a **human-in-the-loop approval**, and that is
    /// what this flag is for. A reviewer approved one specific diff against
    /// one specific base; a merge persists a *third* document that neither the
    /// reviewer nor the concurrent author ever saw. `auto_merged: true` tells
    /// the caller after the fact, but the merge has already been written — so
    /// a caller who treats it as a refusal is wrong about the store's state.
    /// With this set, nothing is merged and nothing is persisted: the caller
    /// gets `code: conflict` plus `head_content` and re-drafts.
    #[serde(default)]
    require_exact_base: bool,
    /// Content-hash compare-and-swap — the approval guard that works on
    /// EVERY gateway (`base_version` needs a CRDT backend; without one
    /// it answers `versioning_unavailable`). The hex sha256 of the
    /// stored markdown the held write was drafted against; `""` means
    /// "I expect no page yet" (approve-create). A mismatch refuses
    /// `{code: conflict}` carrying `head_sha256` + `head_content` so
    /// the approver re-diffs — never a silent overwrite. (#354)
    #[serde(default)]
    base_sha256: Option<String>,
    /// Optional provenance passthrough (#246): a runner-orchestrated write
    /// carries its `provenance.workflow`/`runner` block. Its presence suppresses
    /// the opt-in `page-edited` event (the cascade already handles those writes),
    /// so only genuine out-of-band edits trigger the eager improvement pass.
    #[serde(default)]
    provenance: Option<Value>,
    /// Write on a BRANCH rather than on the base timeline (#512 §2).
    ///
    /// The branch is a property of the WRITE, not of the page: the server
    /// derives the overlay page id and stamps `scenario`, so an agent working
    /// on a branch cannot forget to stamp a page and write to production
    /// instead. That failure mode — one missed stamp — is the single most
    /// dangerous property of author-supplied `scenario:` frontmatter, which
    /// this deprecates but does not break.
    ///
    /// A name that is not an OPEN registered branch is refused
    /// (`unknown_branch` / `already_decided`), never created.
    #[serde(default)]
    branch: Option<String>,
}

/// `update_page` as a caller reaches it: the autonomy gate first, then the write.
pub(in crate::mcp) async fn tool_update_page(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: UpdatePageArgs = parse_args(args.clone(), "update_page")?;
    if a.branch.is_none() {
        let base = HoldBase {
            sha256: a.base_sha256.as_deref(),
            version: a.base_version.as_deref(),
            require_exact: a.require_exact_base,
        };
        if let Some(held) = hold_if_review_required(
            state, indexer, &caller, write_acl, &a.page_id, &a.content, base,
        )
        .await?
        {
            return Ok(held);
        }
    }
    tool_update_page_ungated(state, indexer, caller, write_acl, args).await
}

pub(in crate::mcp) async fn tool_update_page_ungated(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    args: Value,
) -> Result<Value, JsonRpcError> {
    update_page_checked(state, indexer, caller, write_acl, args, true, false, None).await
}

/// Internal overlay materialisation for `delete_page { branch }`: the caller already passed
/// `require_open_branch` and `record_fork_point`, and the merge is the review gate.
pub(super) async fn tool_update_page_branch_overlay(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    args: Value,
) -> Result<Value, JsonRpcError> {
    update_page_checked(state, indexer, caller, write_acl, args, true, true, None).await
}

/// `update_page` for a write whose archive was already judged as part of a batch (a changeset
/// member after `promote_changeset`'s pre-flight, or a branch merge): the in-use guard is not asked
/// again against the saved corpus, where a member that lands first would see a referrer that a
/// later member of the same batch archives.
pub(in crate::mcp) async fn tool_update_page_batch_judged(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    args: Value,
) -> Result<Value, JsonRpcError> {
    update_page_checked(state, indexer, caller, write_acl, args, false, false, None).await
}

/// Promotion uses the same write gate to recheck the evaluated bytes and suite.
pub(in crate::mcp) async fn tool_update_page_promoting_draft(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    args: Value,
    draft: &escurel_index::drafts::DraftInfo,
    reviewer: &str,
) -> Result<Value, JsonRpcError> {
    update_page_checked(
        state,
        indexer,
        caller,
        write_acl,
        args,
        false,
        false,
        Some((draft, reviewer)),
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn update_page_checked(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    args: Value,
    relation_guard: bool,
    branch_overlay: bool,
    // The draft this write promotes, with the subject that accepted it.
    promoting_draft: Option<(&escurel_index::drafts::DraftInfo, &str)>,
) -> Result<Value, JsonRpcError> {
    let mut a: UpdatePageArgs = parse_args(args, "update_page")?;

    let pending_branch_fork = match resolve_branch_write_context(
        indexer,
        &caller,
        &mut a.page_id,
        &mut a.content,
        a.branch.as_deref(),
        &mut a.base_sha256,
    )
    .await?
    {
        Ok(pending) => pending,
        Err(refusal) => return Ok(refusal),
    };

    // A page mirrored to a remote store is written conditionally on the
    // version the writer read: a write without a base is refused, never
    // guessed (`base_sha256`, `""` for a page that does not exist yet, or
    // `base_version`).
    if a.base_sha256.is_none()
        && a.base_version.is_none()
        && crate::mirror_write::mirror_for(state, &a.page_id).is_some()
    {
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "base_required",
                "location": "base_sha256",
                "message": format!(
                    "`{}` is mirrored to a remote store: a write must name the page it is based on",
                    a.page_id
                ),
                "suggestion": "pass the `content_sha256` `expand` returned as `base_sha256` \
                               (`\"\"` to create the page)",
            }],
        }));
    }

    // `require_exact_base` without a base is a caller bug, and the harmless
    // reading of it — ignore the flag — is the one that loses data: the caller
    // asked for a strict CAS and would get an unguarded write. Rejected as
    // invalid params so a retry cannot help and the mistake is loud.
    if a.require_exact_base && a.base_version.is_none() {
        return Err(JsonRpcError::invalid_params(
            "update_page: `require_exact_base` needs a `base_version` to be exact about".to_owned(),
        ));
    }

    // Read-only-backend guard (REQ-BK-03): reject an attempt to write backend
    // data for a non-writable backend (creating a sql_view/document instance
    // via update_page, or stripping its backend_ref) with a typed
    // `backend_read_only` Issue. Overlay co-authoring stays allowed.
    if let Some(reason) = indexer
        .backend_read_only_rejection(&a.page_id, &a.content)
        .await
        .map_err(|e| JsonRpcError::internal(format!("update_page backend guard: {e}")))?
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

    // A `write_back` intent is not a direct write: it must be a draft.
    if let Some(r) = crate::sql_rows::write_rejection(indexer, &a.page_id, &a.content, false)
        .await
        .map_err(|e| JsonRpcError::internal(format!("update_page rows guard: {e}")))?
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
    // `instances: rows` guard (stage 3): a row page is the row's linked markdown. The write may not
    // touch a source column, smuggle a `backend_ref`, or invent a row.
    if let Some(r) = indexer
        .rows_write_rejection(&a.page_id, &a.content)
        .await
        .map_err(|e| JsonRpcError::internal(format!("update_page rows guard: {e}")))?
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
    if let Some(r) =
        crate::remote_rows::write_rejection(indexer, &state.egress, &a.page_id, &a.content, false)
            .await
            .map_err(|e| JsonRpcError::internal(format!("update_page rows guard: {e}")))?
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

    // Base-layer guard (REQ-LAYER-02): a page imported from a subscribed
    // pack (`layer: base@<pack>@<version>`) is read-only at this node, and
    // `update_page` may not fabricate one. Same dispatch seam as the
    // backend guard above, lifted from per-backend-kind to per-page-layer.
    if let Some(reason) = indexer
        .layer_read_only_rejection(&a.page_id, &a.content)
        .await
        .map_err(|e| JsonRpcError::internal(format!("update_page layer guard: {e}")))?
    {
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "layer_read_only",
                "location": "frontmatter.layer",
                "message": reason,
            }],
        }));
    }

    // Curator marker guard (REQ-PROMO-01 / AT-PROMO-2): `promotable:
    // true` gates what may leave this node through the promotion
    // harvest, so only a curator (admin in the v1 two-role model) may
    // write it. Fail-closed: any non-admin draft carrying a truthy
    // `promotable` refuses — an agent can neither self-promote a page
    // nor keep the marker alive by re-writing a curated page.
    if !caller.is_admin
        && escurel_md::parse(&a.content).is_ok_and(|p| {
            p.frontmatter
                .fields
                .get("promotable")
                .and_then(escurel_md::YamlValue::as_bool)
                == Some(true)
        })
    {
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "promotable_requires_curator",
                "location": "frontmatter.promotable",
                "message": "`promotable: true` marks content eligible to leave this \
                            node through the promotion harvest; only a curator \
                            (admin role) may set or keep it",
            }],
        }));
    }

    // Shadow-creation gate (REQ-LAYER-03 / agy review): an overlay skill
    // page with a base skill's id changes which DEFINITION governs that
    // id's instances — backend binding, ACL, required_frontmatter. That
    // is curator work; an unprivileged agent authoring one would hijack
    // pack governance. Keyed on the draft's own skill id vs the indexed
    // base pages, so it also holds for the auto-merge path (the id is
    // identical on every side of a merge).
    if !caller.is_admin
        && let Ok(parsed) = escurel_md::parse(&a.content)
        && parsed.frontmatter.page_kind == PageKind::Skill
    {
        let skill_id = parsed
            .frontmatter
            .fields
            .get("id")
            .and_then(escurel_md::YamlValue::as_str)
            .unwrap_or_default()
            .to_owned();
        if !skill_id.is_empty()
            && indexer
                .skill_page_conflict(&skill_id, &a.page_id)
                .await
                .map_err(|e| JsonRpcError::internal(format!("update_page shadow gate: {e}")))?
                .is_some()
        {
            return Ok(json!({
                "ok": false,
                "issues": [{
                    "severity": "error",
                    "code": "shadow_requires_curator",
                    "location": "frontmatter.id",
                    "message": format!(
                        "skill `{skill_id}` is provided by a subscribed pack; authoring \
                         an overlay that shadows it changes which definition governs \
                         its instances — only a curator (admin role) may do that"
                    ),
                }],
            }));
        }
    }

    // Deterministic per-instance WRITE ACL (symmetric to the read ACL):
    // only the resolved owner (or admin) may mutate an owner-private
    // instance; public/no-owner instances are admin-write-only. `Off`
    // skips; `Log` records a would-be denial but allows; `Enforce` rejects.
    let refused = match promoting_draft {
        Some((draft, _)) if draft.is_new_object_proposal() => {
            promotion_acl_refusal(indexer, &caller, write_acl, &a.page_id, &a.content, draft)
                .await?
        }
        _ => write_acl_refusal(indexer, &caller, write_acl, &a.page_id, &a.content).await?,
    };
    if let Some(refused) = refused {
        return Ok(refused);
    }

    // #246 optimistic concurrency + monotonic versions + CRDT auto-merge. The
    // page version is `v<max_hlc>` from the CRDT backend (shared with the
    // apply_op session space). When a client sends a stale `base_version` the
    // head has advanced concurrently; rather than clobber or immediately
    // reject, attempt a Loro three-way auto-merge of (base → head) and
    // (base → incoming). A clean merge is persisted (`auto_merged: true`); an
    // unmergeable one falls back to `{ok:false, code:conflict, head_content}`
    // for the client to re-draft. Enforced only when a CRDT backend is wired;
    // otherwise behaviour is unchanged.
    //
    // The gate makes check-then-write atomic: the staleness decision, the
    // indexed write, and the `new_version` assignment must not interleave
    // with another `update_page`, or N simultaneous writes carrying the
    // same stale base all pass validation and silently last-write-win
    // (observed downstream: 20 racing read-modify-writes converged to one
    // survivor). Held to the end of the version bump below; every early
    // return releases it on drop. A page mirrored to a remote store releases it
    // for the remote call only (`crate::mirror_write`).
    let cas_gate = state.update_page_gate.lock().await;

    // A store proposal's one four-eyes rule, again under the gate, on the
    // draft as it is now (filing adds editors and filers; a newer version
    // replaces it).
    if let Some((draft, reviewer)) = promoting_draft
        && draft.is_store_proposal()
    {
        let current = indexer
            .get_draft(&draft.draft_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("promote_draft current proposal: {e}")))?
            .filter(|d| d.status == "open" && d.content_sha256 == draft.content_sha256);
        let Some(current) = current else {
            return Err(write_error(
                "promote_draft",
                &IndexerError::Store(escurel_storage::StoreError::Changed(
                    crate::mirror_write::mirror_for(state, &draft.target_page_id)
                        .and_then(|m| m.remote_key_of(&draft.target_page_id))
                        .ok_or_else(|| {
                            JsonRpcError::internal(
                                "a store proposal of an unmirrored page".to_owned(),
                            )
                        })?,
                )),
            ));
        };
        // Every person involved, as the draft is now: a member who filed it
        // meanwhile is one of them.
        if let Some(refused) =
            crate::mcp::tools_drafts::store_acceptance_refusal(state, &caller, reviewer, &current)
        {
            return Ok(refused);
        }
    }

    if let Some((draft, _)) = promoting_draft {
        if let Some(refused) =
            crate::mcp::skill_improvement::promotion_refusal(indexer, draft, &a.content).await?
        {
            return Ok(refused);
        }
        if crate::mcp::skill_improvement::request_for_draft(
            indexer,
            draft.event_id.as_deref(),
            draft.root_event_id.as_deref(),
        )
        .await?
        .is_some()
        {
            // A CRDT draft edit also takes this gate. Re-read after acquiring it:
            // the draft snapshot loaded before waiting may no longer be current.
            let current = indexer.get_draft(&draft.draft_id).await.map_err(|e| {
                JsonRpcError::internal(format!("promote_draft current candidate: {e}"))
            })?;
            if current
                .as_ref()
                .is_none_or(|current| current.status != "open" || current.content != draft.content)
            {
                return Ok(crate::mcp::skill_improvement::refusal(
                    "improvement_evaluation_stale",
                    "The candidate changed while approval was waiting. Review and evaluate its current bytes.",
                ));
            }
            // Evaluation authorizes only these exact bytes; an automatic merge is a new candidate.
            a.base_version = None;
            a.base_sha256 = draft.base_sha256.clone();
        }
    }

    // Content-hash CAS (#354): checked under the same gate as the
    // version CAS so the read-compare-write cannot interleave with a
    // concurrent update. Absent page hashes to the "" sentinel.
    let sampled_branch_fork = match pending_branch_fork.as_ref() {
        Some(pending) => match sample_branch_fork_for_write(state, indexer, pending).await? {
            Ok(sampled) => Some(sampled),
            Err(refusal) => return Ok(refusal),
        },
        None => None,
    };

    if let Some(want) = a.base_sha256.as_deref() {
        let current = indexer
            .read_page_markdown(&a.page_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("update_page hash guard: {e}")))?;
        let head_sha256 = current
            .as_deref()
            .map(|c| {
                use sha2::{Digest, Sha256};
                format!("{:x}", Sha256::digest(c.as_bytes()))
            })
            .unwrap_or_default();
        if want != head_sha256 {
            return Ok(json!({
                "ok": false,
                "issues": [{
                    "severity": "error",
                    "code": "conflict",
                    "location": "base_sha256",
                    "message": if current.is_none() {
                        "base_sha256 names a page state, but no page exists yet \
                         (send an empty base_sha256 to approve a create)"
                            .to_owned()
                    } else {
                        "base_sha256 is stale — the page changed since the \
                         held write was drafted; re-diff against head_content"
                            .to_owned()
                    },
                }],
                "head_sha256": head_sha256,
                "head_content": current,
            }));
        }
    }

    absorb_lane_drift(state, indexer, "update_page", &a.page_id, Some(&a.content)).await?;
    let head_hlc = match state.crdt_backend.as_ref() {
        Some(b) => u64::try_from(b.max_hlc(&a.page_id).await.unwrap_or(0)).unwrap_or(0),
        None => 0,
    };
    // The content we ultimately persist — an auto-merge may replace the raw
    // incoming draft with the merged result.
    let (content_to_write, auto_merged) = match resolve_base_version(
        state,
        &a.page_id,
        a.base_version.as_deref(),
        a.require_exact_base,
        &a.content,
        head_hlc,
    )
    .await
    {
        Cas::Conflict(issue) => return Ok(issue),
        Cas::Clean => (a.content.clone(), false),
        Cas::Merged(merged) => (merged, true),
    };

    // Re-run the write guards on the MERGED artifact (agy review): the
    // draft-side checks above saw `a.content`, but a clean auto-merge
    // persists `content_to_write`, whose frontmatter can carry keys the
    // head gained since the caller's base — including a laundered
    // `layer: base@…` or `promotable: true`. Whatever produced the
    // final content, what persists must pass the same gates.
    if auto_merged {
        if let Some(reason) = indexer
            .backend_read_only_rejection(&a.page_id, &content_to_write)
            .await
            .map_err(|e| JsonRpcError::internal(format!("update_page merged backend guard: {e}")))?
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
        if let Some(reason) = indexer
            .layer_read_only_rejection(&a.page_id, &content_to_write)
            .await
            .map_err(|e| JsonRpcError::internal(format!("update_page merged layer guard: {e}")))?
        {
            return Ok(json!({
                "ok": false,
                "issues": [{
                    "severity": "error",
                    "code": "layer_read_only",
                    "location": "frontmatter.layer",
                    "message": reason,
                }],
            }));
        }
        if !caller.is_admin
            && escurel_md::parse(&content_to_write).is_ok_and(|p| {
                p.frontmatter
                    .fields
                    .get("promotable")
                    .and_then(escurel_md::YamlValue::as_bool)
                    == Some(true)
            })
        {
            return Ok(json!({
                "ok": false,
                "issues": [{
                    "severity": "error",
                    "code": "promotable_requires_curator",
                    "location": "frontmatter.promotable",
                    "message": "the auto-merged result would persist `promotable: true`; \
                                only a curator (admin role) may write the marker — \
                                re-draft against the current head",
                }],
            }));
        }
    }

    // The skill-authority gate, under the gate and on what persists: the stored page is the head
    // read inside the lock (an admin's concurrent change cannot be reverted by a write judged
    // against an older head), and `content_to_write` is the auto-merge result, which can carry
    // keys the caller never sent (a refused session's ops live on in the CRDT head). Asked after
    // the ordinary write ACL, so a write that ACL refuses keeps that refusal's shape.
    skill_authority_refusal(
        indexer,
        &caller,
        write_acl,
        &a.page_id,
        Some(&content_to_write),
    )
    .await?;

    // Refuse a write the dry run would have rejected. `update_page` did not
    // validate at all, so `page validate` and `page update` disagreed — and
    // agents call `update`. That is how an instance with no `id:` and links
    // to non-existent customers got into a real tenant.
    //
    // Error severity only: warnings (a forward reference to a page not
    // written yet) stay writable, which is what makes seeding and multi-part
    // `continues:` chains work.
    let issues = indexer
        .validate(Some(&a.page_id), &content_to_write)
        .await
        .map_err(|e| JsonRpcError::internal(format!("update_page validate: {e}")))?;
    // Enforce LINK INTEGRITY and PAGE IDENTITY only — the checks that decide
    // whether a page is reachable and whether its graph edges are real.
    //
    // Deliberately NOT `required_frontmatter` completeness. Enforcing that
    // here immediately broke escurel's own `distill` workflow: the echo
    // harness writes a `distill-claim` with no `target_page`, which its skill
    // requires. That violation is real and predates this change — it was
    // invisible because `update_page` never validated at all — but fixing it
    // is a separate migration with its own blast radius, and it must not
    // gate closing the link-integrity hole. `page validate` still reports it,
    // as it always has.
    let blocking = blocking_issues(state, &issues);

    // Log mode: tell the operator, allow the write, and leave the response
    // identical to an unlinted server's — the point of the middle rung is to
    // measure the blast radius without any client observing a change.
    if state.autonomy_lint == crate::server::AutonomyLintMode::Log
        && let Some(i) = issues
            .iter()
            .find(|i| i.code == "frontmatter_autonomy_unknown")
    {
        tracing::warn!(
            page_id = %a.page_id,
            message = %i.message,
            "autonomy lint (log mode): unrecognised `autonomy:` value written",
        );
    }

    if !blocking.is_empty() {
        // Log it: a refused write is otherwise invisible to the operator —
        // the tool call succeeds and only the `ok:false` payload carries the
        // reason, which an agent may swallow.
        tracing::warn!(
            page_id = %a.page_id,
            issues = %blocking
                .iter()
                .map(|i| format!("{}@{}: {}", i.code, i.location, i.message))
                .collect::<Vec<_>>()
                .join("; "),
            "update_page rejected by validation"
        );
        return Ok(json!({
            "ok": false,
            "issues": issues.iter().map(issue_to_json).collect::<Vec<_>>(),
        }));
    }
    // The in-use guard for an archive that arrives as a write (`archived: true` on a live page),
    // judged against the saved corpus under the same gate as the write. A page that is already
    // archived, a page created archived, and a branch overlay are not archives of a live page.
    if relation_guard
        && a.branch.is_none()
        && escurel_index::drafts::content_is_archived(&content_to_write)
        && indexer
            .read_page_markdown(&a.page_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("update_page archive guard: {e}")))?
            .is_some_and(|stored| !escurel_index::drafts::content_is_archived(&stored))
        && let Some(refused) = relation_in_use_refusal(
            indexer,
            &a.page_id,
            "archive",
            &std::collections::HashMap::new(),
        )
        .await?
    {
        return Ok(refused);
    }
    if !branch_overlay
        && a.branch.is_none()
        && promoting_draft.is_none()
        && let Some(refused) =
            review_refusal_at_commit(indexer, &caller, &a.page_id, Some(&content_to_write)).await?
    {
        return Ok(refused);
    }
    // The write, attributed. `stamped_principal` reads ONLY the verified
    // token subject — nothing from `a`, so no argument, frontmatter key or
    // `provenance` block the caller sent can reach the column (#357).
    let (_cas_gate, written) = crate::mirror_write::write_page(
        state,
        indexer,
        cas_gate,
        &a.page_id,
        &content_to_write,
        stamped_principal(caller.subject),
        promoting_draft
            .map(|(draft, reviewer)| crate::mirror_write::DraftDecision { draft, reviewer }),
    )
    .await;
    match written {
        Ok(written) => {
            // Persist the branch fork point as soon as the local overlay write succeeds, BEFORE
            // `publish_page_sync`: if lake publication fails transiently, retrying the branch
            // write must not leave an untracked overlay with no fork row.
            if let Some(sampled) = sampled_branch_fork.as_ref() {
                crate::mcp::tools_branches::persist_fork_point(indexer, sampled).await?;
            }
            // #558: the write above is only durable in the local DuckDB,
            // which `SingleFileStore::Always` wipes on every writer
            // boot. Publish this page's rows into the lake NOW, still
            // inside this handler, so a client cannot observe `ok:true`
            // before the write survives a restart. Scoped to this one
            // page (`Indexer::publish_page_sync`, O(page)) — the
            // corpus-wide `publish_lake` on its 5-minute timer would be
            // far too expensive to call per write. If this fails, the
            // page content is NOT considered durable: refuse the
            // response rather than returning `ok:true` for a write that
            // only local-DuckDB-deep, matching every other writer path.
            if let Some(cfg) = state.lake.as_ref() {
                indexer
                    .publish_page_sync(cfg, &a.page_id)
                    .await
                    .map_err(|e| {
                        JsonRpcError::internal(format!(
                            "update_page: wrote locally but failed to publish durably to the \
                             lake: {e}"
                        ))
                    })?;
            }
            // Advance the monotonic version: snapshot the new whole-page content
            // at the next hlc so `max_hlc` (and any later `base_version` read)
            // reflects this write. The apply_op session path reads the same
            // space, so co-authoring and whole-page writes share versions.
            let new_version = if let Some(backend) = state.crdt_backend.as_ref() {
                let bytes = snapshot_bytes_from_markdown(&content_to_write)
                    .map_err(|e| JsonRpcError::internal(format!("update_page crdt: {e}")))?;
                // Allocate through the backend rather than stamping
                // `head_hlc + 1` read earlier under the gate: a live session
                // on this page allocates from the same space and does not
                // take that gate, so `head_hlc + 1` could already be spoken
                // for. The backend is the single authority (F1.3).
                let next = backend
                    .snapshot_next(&a.page_id, &Snapshot::new(bytes))
                    .await
                    .map(|h| u64::try_from(h).unwrap_or(head_hlc + 1))
                    .unwrap_or(head_hlc + 1);
                Version::from_op_count(next).as_str().to_owned()
            } else {
                "v1".to_owned()
            };

            // WI-6 absorption instrumentation: count the CONFIRMED write by
            // origin — the same runner/workflow-provenance discriminator the
            // page-edited suppression below uses. The runner/human ratio over
            // time is the interlocked-loops convergence curve.
            let origin = if a
                .provenance
                .as_ref()
                .is_some_and(|p| p.get("workflow").is_some() || p.get("runner").is_some())
            {
                "runner"
            } else {
                "human"
            };
            state.metrics.inc_write(indexer.tenant(), origin);

            // #246 eager per-edit improvement: an OUT-OF-BAND edit (no runner
            // provenance) optionally emits a `page-edited` inbox event so the
            // reactive loop re-lints/re-verifies the touched page. Runner-
            // orchestrated writes carry provenance → suppressed (the cascade
            // already handles them), so there is no loop storm.
            maybe_emit_page_edited(
                state.emit_edit_events,
                indexer,
                &state.events_tx,
                &a.page_id,
                a.provenance.as_ref(),
            )
            .await;

            // Announce the confirmed write as an inbox event, so a consumer
            // can be woken by a write instead of polling for it.
            emit_page_event(indexer, state.webhook.as_ref(), &a, &new_version);
            let mut out = json!({
                "ok": true,
                "issues": [],
                "new_version": new_version,
                "auto_merged": auto_merged,
            });
            // The page and the decision landed, but the decision's review
            // event or inbox assignment could not be stored yet: not an
            // error (nothing to retry for the caller), and recovery
            // announces it from the mirror's journal.
            if !written.announced {
                out["announced"] = json!(false);
            }
            Ok(out)
        }
        // The protected meta-skill rejects the write as an
        // error-severity issue rather than an opaque server error.
        Err(IndexerError::MetaSkillProtected { reason }) => Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "meta_skill_protected",
                "location": "frontmatter",
                "message": reason,
            }],
        })),
        Err(IndexerError::SkillDefinedElsewhere { reason }) => Ok(skill_defined_elsewhere(reason)),
        Err(e) => Err(write_error("update_page", &e)),
    }
}

/// #246 eager per-edit improvement. When `ESCUREL_EMIT_EDIT_EVENTS` is enabled
/// and the write carries NO runner/workflow provenance (a genuine out-of-band
/// edit), capture a `page-edited` inbox event for the touched page so the
/// runner re-lints/re-verifies it. A provenance-carrying (runner-orchestrated)
/// write is suppressed — the cascade already handles it — so the improvement
/// loop's own writes can't storm. Best-effort: a failure is logged, not fatal.
async fn maybe_emit_page_edited(
    enabled: bool,
    indexer: &Indexer,
    events_tx: &tokio::sync::broadcast::Sender<std::sync::Arc<EventInfo>>,
    page_id: &str,
    provenance: Option<&Value>,
) {
    let runner_write =
        provenance.is_some_and(|p| p.get("workflow").is_some() || p.get("runner").is_some());
    if !enabled || runner_write {
        return;
    }
    match indexer
        .capture_event(escurel_index::events::NewEvent {
            event_id: None,
            at: None,
            source: "page-edited".to_owned(),
            mime: "text/plain".to_owned(),
            label_skill: "page-edited".to_owned(),
            instance_page_id: Some(page_id.to_owned()),
            title: format!("edited {page_id}"),
            body: format!("Page {page_id} was edited out of band; re-verify."),
            provenance: Some(json!({ "edit": { "page": page_id } })),
            ..Default::default()
        })
        .await
    {
        Ok(stored) => {
            let _ = events_tx.send(std::sync::Arc::new(stored));
        }
        Err(e) => {
            tracing::warn!(page_id, error = %e, "page-edited event capture failed");
        }
    }
}

/// Announce a confirmed `update_page` write to the outbound webhook.
///
/// ## Notification, not work
///
/// This does **not** capture an inbox item. The inbox is a work queue: the
/// runner drains it and dispatches each entry. Turning every write into an
/// inbox entry makes a write into work, and then
///
///   * a write announces itself,
///   * the runner dispatches the announcement,
///   * processing it writes again,
///
/// which is unbounded — a page-write carries no cascade lineage for #157's
/// depth and budget caps to bite on. Measured, not theorised: with writes
/// enqueued, one demo run produced 122 announcements for a single skill and
/// starved the real workflow behind a quota gate.
///
/// So a page write is delivered as a **notification only**. Consumers that
/// want to be woken by a write subscribe to the webhook; the work queue
/// keeps its meaning. This is also what makes workflow completion
/// observable at all: a runner-authored write is exactly the interesting
/// one, and any inbox-based scheme has to suppress it to avoid the loop.
///
/// Best-effort and fire-and-forget, like the capture webhook: a failure
/// never touches the write, which already succeeded.
fn emit_page_event(
    indexer: &Indexer,
    webhook: Option<&crate::webhook::Webhook>,
    a: &UpdatePageArgs,
    new_version: &str,
) {
    let Some(hook) = webhook else { return };
    // Instance pages only: the skill lives in the path
    // (`markdown/instances/<skill>/<id>.md`). A skill-page write is not an
    // instance change and is not announced.
    let Some(skill) = a
        .page_id
        .split('/')
        .nth(2)
        .filter(|_| a.page_id.starts_with("markdown/instances/"))
        .map(str::to_string)
    else {
        return;
    };
    hook.notify(
        json!({
            "kind": "page_write",
            "label_skill": skill,
            "instance_page_id": a.page_id,
            "new_version": new_version,
        }),
        indexer.tenant(),
    );
}
