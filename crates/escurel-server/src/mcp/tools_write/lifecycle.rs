//! Page lifecycle tools: `move_page`, `delete_page`, `purge_page`, and `list_snapshots`.

use escurel_crdt::Version;
use escurel_index::{AclCaller, Indexer, IndexerError};
use escurel_md::PageKind;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::mcp::{JsonRpcError, parse_args};

use super::branches::{absorb_lane_drift, sample_branch_fork_for_delete, versioning_unavailable};
use super::gates::{
    refuse_machine_removal, relation_in_use_refusal, removal_refusal, review_refusal_at_commit,
    skill_authority_refusal, skill_defined_elsewhere, skill_page_issue,
};
use super::pages::tool_update_page_branch_overlay;
use super::{publish_durably, refuse_mirrored, write_error};

#[derive(Deserialize)]
struct DeletePageArgs {
    page_id: String,
    /// Optimistic-concurrency guard (#300, symmetric with `update_page`): the
    /// version the client last read. A stale value conflicts.
    #[serde(default)]
    base_version: Option<String>,
    /// Content-hash CAS (symmetric with `update_page`, works on every gateway
    /// without a CRDT backend): hex SHA-256 of the page state the caller expects
    /// to delete. A stale hash conflicts under `update_page_gate`.
    #[serde(default)]
    base_sha256: Option<String>,
    /// Delete on a BRANCH (#512 §3): a tombstone, not a retraction. The base
    /// page is untouched; the branch's overlay for that slug is marked
    /// deleted, so the slug reads as absent ON THE BRANCH and lands as a real
    /// delete when the branch merges.
    #[serde(default)]
    branch: Option<String>,
}

#[derive(serde::Deserialize)]
struct MovePageArgs {
    #[serde(alias = "from_page_id", alias = "from_page")]
    from: String,
    #[serde(alias = "to_page_id", alias = "to_page")]
    to: String,
}

/// `move_page`: rename a page id, leaving nothing behind.
///
/// Distinct from `delete_page` on purpose. A delete is a *retraction* and
/// keeps the markdown as the audit record; a move is a *rename* and must not,
/// or every restructure litters the canonical store with husks. Restructuring
/// one tenant's 59 instance ids with update+delete left 59 of them.
pub(in crate::mcp) async fn tool_move_page(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: MovePageArgs = parse_args(args, "move_page")?;
    // Not on the remote store mirror's write sequence yet: refused before
    // anything is written when either end is mirrored, so a move never
    // half-applies (the destination written, the source refused).
    refuse_mirrored(state, "move_page", &[&a.from, &a.to])?;
    // A move writes BOTH ids: it removes `from` and creates `to`, so a machine may not move a page out
    // of a review skill, nor INTO one (that would land bytes in the namespace unreviewed).
    for id in [&a.from, &a.to] {
        if let Some(refused) = refuse_machine_removal(indexer, &caller, id, None, "move").await? {
            return Ok(refused);
        }
    }

    // The gate every page write takes, held from the read of `from` to the move: the checks below
    // (the skill-authority gate among them) judge exactly the bytes that move, and no concurrent
    // write can change them in between.
    let _cas_gate = state.update_page_gate.lock().await;
    let Some(existing) = indexer
        .read_page_markdown(&a.from)
        .await
        .map_err(|e| JsonRpcError::internal(format!("move_page read: {e}")))?
    else {
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "not_found",
                "location": "from",
                "message": format!("no page `{}` to move", a.from),
            }],
        }));
    };

    for (id, incoming) in [(&a.from, None), (&a.to, Some(existing.as_str()))] {
        if let Some(refused) = review_refusal_at_commit(indexer, &caller, id, incoming).await? {
            return Ok(refused);
        }
    }

    // Same gates as delete_page, evaluated against the stored page: a move is
    // a write to both ids, so a backend- or layer-managed page (or moving into
    // a backend-managed skill folder) is off limits.
    if let Some(reason) = indexer
        .backend_read_only_rejection(&a.from, &existing)
        .await
        .map_err(|e| JsonRpcError::internal(format!("move_page backend guard: {e}")))?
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
    if let Some((to_skill, _)) = escurel_index::backend::rows::split_instance_page_id(&a.to) {
        let binding = indexer
            .skill_backend(to_skill)
            .await
            .map_err(|e| JsonRpcError::internal(format!("move_page destination backend: {e}")))?;
        if binding.rows.is_none()
            && !escurel_index::backend::Capabilities::for_kind(binding.kind).writable
        {
            return Ok(json!({
                "ok": false,
                "issues": [{
                    "severity": "error",
                    "code": "backend_read_only",
                    "location": "to",
                    "message": format!(
                        "skill `{to_skill}` is a read-only `{}` backend; instances cannot be moved into it",
                        binding.kind.as_str()
                    ),
                }],
            }));
        }
    }
    if let Some(reason) = indexer
        .layer_read_only_rejection(&a.from, &existing)
        .await
        .map_err(|e| JsonRpcError::internal(format!("move_page layer guard: {e}")))?
    {
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "layer_read_only",
                "location": "frontmatter",
                "message": reason,
            }],
        }));
    }
    // A move removes `from` and creates `to`, so each id gets the write
    // decision a write of these bytes there would: the destination is judged
    // as a create under the skill its path names, for every caller — not only
    // an agent's scope or the admin-only system paths (#823 hardening).
    for (page_id, location) in [(&a.from, "frontmatter"), (&a.to, "to")] {
        if caller.agent_write_denied(page_id) {
            return Ok(json!({
                "ok": false,
                "issues": [{
                    "severity": "error",
                    "code": "agent_scope_denied",
                    "location": location,
                    "message": format!(
                        "move denied: agent `{}` is not scoped to write `{page_id}`",
                        caller.agent.map_or("", |a| a.id.as_str())
                    ),
                }],
            }));
        }
        let write_acl = write_acl.for_page(page_id, &existing);
        if write_acl == crate::server::WriteAclMode::Off
            || indexer
                .may_write_page(&caller, page_id, &existing)
                .await
                .map_err(|e| JsonRpcError::internal(format!("move_page acl: {e}")))?
        {
            continue;
        }
        if write_acl == crate::server::WriteAclMode::Log {
            tracing::warn!(
                subject = %caller.subject,
                page_id = %page_id,
                "write-ACL would deny this move (log mode) — allowing"
            );
            continue;
        }
        if let Some(issue) =
            skill_page_issue(indexer, &caller, page_id, &existing, location).await?
        {
            return Ok(json!({ "ok": false, "issues": [issue] }));
        }
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "forbidden",
                "location": location,
                "message": format!(
                    "move denied: caller `{}` may not write `{page_id}`",
                    caller.subject
                ),
            }],
        }));
    }

    // The skill-authority gate, for the same two writes: removing `from` drops its keys (its stored
    // `acl.update` decides), and `to` is a create carrying them (an admin's, unless `to` is a stored
    // skill whose `acl.update` grants the caller).
    skill_authority_refusal(indexer, &caller, write_acl, &a.from, None).await?;
    skill_authority_refusal(indexer, &caller, write_acl, &a.to, Some(&existing)).await?;
    if let Some(refused) = removal_refusal(indexer, &a.from, "move").await? {
        return Ok(refused);
    }
    if let Some(refused) =
        relation_in_use_refusal(indexer, &a.from, "move", &std::collections::HashMap::new()).await?
    {
        return Ok(refused);
    }

    match indexer.move_page(&a.from, &a.to).await {
        Ok(true) => {
            // Publish the destination (new content) and the source (now
            // vacated — removes any stale copy a prior publish left in
            // the lake under the old id) before this is durable.
            publish_durably(state, indexer, &a.to).await?;
            publish_durably(state, indexer, &a.from).await?;
            state.metrics.inc_write(indexer.tenant(), "human");
            Ok(json!({ "ok": true, "issues": [], "from": a.from, "to": a.to }))
        }
        Ok(false) => Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "not_found",
                "location": "from",
                "message": format!("no page `{}` to move", a.from),
            }],
        })),
        Err(IndexerError::PageExists { page_id }) => Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "conflict",
                "location": "to",
                "message": format!("a live page already exists at `{page_id}`"),
            }],
        })),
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
        Err(e) => Err(write_error("move_page", &e)),
    }
}

/// #300 `delete_page`: soft-delete (archive) a markdown page/instance. Mirrors
/// `update_page`'s gates — backend/layer read-only, write-ACL, meta-skill — but
/// evaluates them against the STORED page, since a delete carries no new draft.
/// The page is retracted from discovery (index rows + link edges dropped) while
/// its canonical markdown is retained, re-stamped `archived: true`, for audit.
pub(in crate::mcp) async fn tool_delete_page(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: DeletePageArgs = parse_args(args, "delete_page")?;
    if a.branch.is_none()
        && let Some(refused) =
            refuse_machine_removal(indexer, &caller, &a.page_id, None, "delete").await?
    {
        return Ok(refused);
    }

    // ── A branch delete is a TOMBSTONE, not a retraction (#512 §3). ──
    //
    // The base page is untouched. The branch's overlay for that slug is
    // written (from the base content, if the branch had not touched the slug
    // yet) and marked deleted, so the slug reads as ABSENT on the branch —
    // and the delete lands for real when the branch merges.
    //
    // The overlay row is marked rather than removed on purpose: a tombstone
    // IS the branch's statement about the slug, and deleting the row would
    // make the branch fall back to the base twin instead of hiding it.
    if let Some(branch) = a.branch.clone() {
        match crate::mcp::tools_branches::require_open_branch(indexer, &caller, &branch).await? {
            Ok(_) => {}
            Err(refusal) => return Ok(refusal),
        }
        let overlay = crate::mcp::tools_branches::overlay_page_id(&a.page_id, &branch);
        let (sampled_fork, base_for_materialise) = match sample_branch_fork_for_delete(
            state,
            indexer,
            &branch,
            &a.page_id,
            &overlay,
            a.base_sha256.as_deref(),
        )
        .await?
        {
            Ok(pair) => pair,
            Err(refusal) => return Ok(refusal),
        };
        if indexer
            .read_page_markdown(&overlay)
            .await
            .map_err(|e| JsonRpcError::internal(format!("delete_page branch read: {e}")))?
            .is_none()
        {
            // Materialise the overlay from the base so the tombstone has a
            // row to mark — and so it WINS the per-slug override, which is
            // what makes the base twin invisible.
            let Some(base) = base_for_materialise else {
                return Ok(json!({
                    "ok": false,
                    "issues": [{
                        "severity": "error",
                        "code": "not_found",
                        "location": "page_id",
                        "message": format!("no page `{}` to tombstone", a.page_id),
                    }],
                }));
            };
            let stamped = crate::mcp::tools_branches::stamp_scenario(&base, &branch);
            let mut mat_args = json!({ "page_id": overlay, "content": stamped });
            // Carry the verified base hash into the nested materialisation write so any base
            // change between releasing `update_page_gate` above and creating the overlay is
            // refused with `conflict` instead of recording a newer baseline.
            if let Some(sampled) = sampled_fork.as_ref() {
                mat_args["base_sha256"] = json!(sampled.base_sha256);
            }
            let wrote =
                tool_update_page_branch_overlay(state, indexer, caller, write_acl, mat_args)
                    .await?;
            if wrote.get("ok").and_then(Value::as_bool) == Some(false) {
                return Ok(wrote);
            }
        }
        indexer
            .tombstone_page(&overlay)
            .await
            .map_err(|e| JsonRpcError::internal(format!("delete_page tombstone: {e}")))?;
        if let Some(sampled) = sampled_fork.as_ref() {
            crate::mcp::tools_branches::persist_fork_point(indexer, sampled).await?;
        }
        return Ok(json!({
            "ok": true,
            "page_id": overlay,
            "branch": branch,
            "tombstoned": true,
        }));
    }

    // Fetch the stored markdown; a missing page is a typed `not_found`, not a
    // 500. Idempotent: a second delete (page already retracted) also
    // reports `not_found`.
    let Some(existing) = indexer
        .read_page_markdown(&a.page_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("delete_page read: {e}")))?
    else {
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "not_found",
                "location": "page_id",
                "message": format!("no page `{}` to delete", a.page_id),
            }],
        }));
    };

    // Read-only-backend guard: a sql_view/document instance is managed by its
    // backend, not the markdown write surface — deleting the overlay here
    // would desync it. Evaluated against the stored content.
    let allow_admin_invalid_cleanup = caller.is_admin
        && indexer
            .has_invalid_backend_ref(&a.page_id, &existing)
            .await
            .map_err(|e| JsonRpcError::internal(format!("delete_page backend check: {e}")))?;
    if !allow_admin_invalid_cleanup
        && let Some(reason) = indexer
            .backend_delete_rejection(&a.page_id, &existing)
            .await
            .map_err(|e| JsonRpcError::internal(format!("delete_page backend guard: {e}")))?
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

    // Base-layer guard: a page imported from a subscribed pack is read-only at
    // this node — it cannot be deleted here (unsubscribe the pack instead).
    if let Some(reason) = indexer
        .layer_read_only_rejection(&a.page_id, &existing)
        .await
        .map_err(|e| JsonRpcError::internal(format!("delete_page layer guard: {e}")))?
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

    // Write ACL: a delete is an overwrite of the existing page, so the caller
    // must own it (or be admin). Passing the stored content as the write
    // content yields the own-the-existing-page (Verb::Update) decision.
    let write_acl = write_acl.for_page(&a.page_id, &existing);
    if write_acl != crate::server::WriteAclMode::Off {
        let allowed = indexer
            .may_write_page(&caller, &a.page_id, &existing)
            .await
            .map_err(|e| JsonRpcError::internal(format!("delete_page acl: {e}")))?;
        if !allowed {
            if write_acl == crate::server::WriteAclMode::Log {
                tracing::warn!(
                    subject = %caller.subject,
                    page_id = %a.page_id,
                    "write-ACL would deny this delete (log mode) — allowing"
                );
            } else {
                if let Some(issue) =
                    skill_page_issue(indexer, &caller, &a.page_id, &existing, "page_id").await?
                {
                    return Ok(json!({ "ok": false, "issues": [issue] }));
                }
                return Ok(json!({
                    "ok": false,
                    "issues": [{
                        "severity": "error",
                        "code": "forbidden",
                        "location": "frontmatter",
                        "message": format!(
                            "delete denied: caller `{}` does not own instance `{}`",
                            caller.subject, a.page_id
                        ),
                    }],
                }));
            }
        }
    }

    // Optimistic concurrency (#300, symmetric with update_page): a stale
    // `base_version` means the page changed since the caller read it — refuse
    // rather than retract a page they have not seen. Held under the same CAS
    // gate so the check-then-delete cannot interleave with an update_page.
    let _cas_gate = state.update_page_gate.lock().await;
    // Deleting a skill page removes its authority keys, its ACL among them; judged on the head
    // read under the gate.
    skill_authority_refusal(indexer, &caller, write_acl, &a.page_id, None).await?;
    // Content-hash CAS (symmetric with `update_page`): checked under the same
    // gate so a concurrent update between pre-flight and delete is rejected.
    if let Some(want) = a.base_sha256.as_deref() {
        let current = indexer
            .read_page_markdown(&a.page_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("delete_page hash guard: {e}")))?;
        let head_sha256 = current
            .as_deref()
            .map(escurel_index::drafts::content_hash)
            .unwrap_or_default();
        if want != head_sha256 {
            return Ok(json!({
                "ok": false,
                "issues": [{
                    "severity": "error",
                    "code": "conflict",
                    "location": "base_sha256",
                    "message": "base_sha256 is stale — the page changed since you read it; \
                                re-read before deleting",
                }],
                "head_sha256": head_sha256,
                "head_content": current,
            }));
        }
    }
    if a.branch.is_none()
        && let Some(refused) = review_refusal_at_commit(indexer, &caller, &a.page_id, None).await?
    {
        return Ok(refused);
    }
    if a.base_version.is_some() && state.crdt_backend.is_none() {
        // Symmetric with update_page: a guard this gateway cannot honour is
        // refused, never silently dropped. See `versioning_unavailable`.
        return Ok(versioning_unavailable("base_version"));
    }
    absorb_lane_drift(state, indexer, "delete_page", &a.page_id, None).await?;
    if let (Some(backend), Some(base)) = (state.crdt_backend.as_ref(), a.base_version.as_deref()) {
        let head_hlc = u64::try_from(backend.max_hlc(&a.page_id).await.unwrap_or(0)).unwrap_or(0);
        let head = Version::from_op_count(head_hlc);
        if base != head.as_str() {
            return Ok(json!({
                "ok": false,
                "issues": [{
                    "severity": "error",
                    "code": "conflict",
                    "location": "base_version",
                    "message": format!(
                        "base_version {base} is stale (head is {}); re-read before deleting",
                        head.as_str()
                    ),
                }],
            }));
        }
    }

    if let Some(refused) = removal_refusal(indexer, &a.page_id, "archive").await? {
        return Ok(refused);
    }
    if let Some(refused) = relation_in_use_refusal(
        indexer,
        &a.page_id,
        "archive",
        &std::collections::HashMap::new(),
    )
    .await?
    {
        return Ok(refused);
    }

    match crate::mirror_write::delete_page(state, indexer, &a.page_id).await {
        Ok(true) => {
            // The index rows are gone locally; publish that removal to
            // the lake before this retraction is durable.
            publish_durably(state, indexer, &a.page_id).await?;
            state.metrics.inc_write(indexer.tenant(), "human");
            Ok(json!({ "ok": true, "issues": [], "page_id": a.page_id }))
        }
        // The page vanished between the read above and here (racing delete).
        Ok(false) => Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "not_found",
                "location": "page_id",
                "message": format!("no page `{}` to delete", a.page_id),
            }],
        })),
        Err(IndexerError::MetaSkillProtected { reason }) => Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "meta_skill_protected",
                "location": "frontmatter",
                "message": reason,
            }],
        })),
        Err(e) => Err(write_error("delete_page", &e)),
    }
}

#[derive(Deserialize)]
struct ListSnapshotsArgs {
    page_id: String,
}

/// `list_snapshots` follows the page's own read ACL — the same
/// `may_read_instance` gate as `list_op_authors`, for the same reason:
/// snapshot history is metadata ABOUT the page, and a shared tenant must
/// not let a non-owner enumerate the history of an owner-private page.
/// Denial is **absence, not error**: a denied caller gets the empty list a
/// page with no history returns, byte-identical to a page that is not
/// there — no existence oracle. Skill pages (the public catalogue) and
/// unindexed page ids are never gated, exactly as in `tool_list_op_authors`.
pub(in crate::mcp) async fn tool_list_snapshots(
    indexer: &Indexer,
    caller: AclCaller<'_>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: ListSnapshotsArgs = parse_args(args, "list_snapshots")?;
    let readable = match indexer
        .expand(&a.page_id, None, None)
        .await
        .map_err(|e| JsonRpcError::internal(format!("list_snapshots acl: {e}")))?
    {
        Some(e) if e.page.page_kind == PageKind::Instance => indexer
            .may_read_instance(&caller, &e.page.skill, &e.frontmatter)
            .await
            .map_err(|e| JsonRpcError::internal(format!("list_snapshots acl: {e}")))?,
        _ => true,
    };
    let snapshots = if readable {
        indexer
            .list_snapshots(&a.page_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("list_snapshots: {e}")))?
    } else {
        Vec::new()
    };
    Ok(json!({ "snapshots": snapshots }))
}

#[derive(Deserialize)]
struct PurgePageArgs {
    page_id: String,
}

/// `purge_page`: hard-remove an archived husk. Admin-shaped rather than
/// agent-shaped — it destroys the audit record a soft delete kept, so the
/// dispatch arm gates it on the admin role and it refuses anything still
/// live.
pub(in crate::mcp) async fn tool_purge_page(
    state: &crate::server::AppState,
    indexer: &Indexer,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: PurgePageArgs = serde_json::from_value(args)
        .map_err(|e| JsonRpcError::invalid_params(format!("purge_page: {e}")))?;

    match indexer.purge_page(&a.page_id).await {
        Ok(true) => {
            // Defensive, same spirit as purge_page's own local re-delete
            // of a half-retracted page's index rows: make sure the lake
            // agrees nothing is left under this id.
            publish_durably(state, indexer, &a.page_id).await?;
            state.metrics.inc_write(indexer.tenant(), "human");
            Ok(json!({ "ok": true, "issues": [], "page_id": a.page_id }))
        }
        Ok(false) => Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "not_found",
                "location": "page_id",
                "message": format!("no page `{}` to purge", a.page_id),
            }],
        })),
        Err(IndexerError::NotArchived { page_id }) => Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "not_archived",
                "location": "page_id",
                "message": format!(
                    "`{page_id}` is live; retract it with delete_page before purging"
                ),
            }],
        })),
        Err(IndexerError::MetaSkillProtected { reason }) => Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "meta_skill_protected",
                "location": "frontmatter",
                "message": reason,
            }],
        })),
        Err(e) => Err(write_error("purge_page", &e)),
    }
}
