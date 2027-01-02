//! Agent-facing write tools: page updates, moves, deletes, chat messages, operations, and event capture.
//!
//! Split out of `mcp.rs` (R1 of `docs/notes/complexity-reduction-plan.md`) and decomposed into
//! cohesive domain submodules (P2-38). Everything here takes the per-tenant write lock or emits an
//! event, which is the property that separates it from the read group.

use escurel_index::{Indexer, IndexerError};

use crate::mcp::JsonRpcError;

mod branches;
mod capture;
mod chat;
mod events;
mod gates;
mod lifecycle;
mod operations;
mod pages;

pub(crate) use branches::snapshot_if_new;
pub(super) use branches::try_auto_merge;

pub(super) use capture::tool_capture_event;

pub(crate) use chat::chat_message_to_json;
pub(super) use chat::{tool_append_message, tool_list_messages};

pub(super) use events::{
    acl_filter_events, lineage_from_provenance, stamp_captured_by, stamp_run_lineage, time_arg,
    tool_assign_event, tool_dismiss_event, tool_list_events, tool_list_inbox,
};
pub(crate) use events::{announce_captured, event_to_json, reserved_event_id_refusal};

pub(super) use gates::{
    HoldBase, batch_skill_place_issue, blocking_issues, hold_if_review_required, is_machine_caller,
    promotion_acl_refusal, refuse_machine_removal, relation_in_use_refusal,
    skill_authority_refusal, skill_defined_elsewhere, skill_page_batch_issue,
    skill_requires_review, write_acl_refusal, write_review_asked,
};
pub(crate) use gates::{blocking_issues_in, review_refusal_at_commit};

pub(super) use lifecycle::{
    tool_delete_page, tool_list_snapshots, tool_move_page, tool_purge_page,
};

pub(super) use operations::tool_start_operation;

pub(super) use pages::{
    tool_update_page, tool_update_page_batch_judged, tool_update_page_promoting_draft,
    tool_update_page_ungated,
};

/// #558 fast-follow: `update_page` already holds `ok:true` for a scoped,
/// synchronous lake publish (`Indexer::publish_page_sync`) so a caller
/// never observes a write that only survives in the local DuckDB
/// `SingleFileStore::Always` wipes on every writer boot. delete/purge/move
/// share that same gap — this is the one-line hook each uses to close it.
/// `page_id`'s local rows may be present (a fresh archive/rename target)
/// or absent (a delete/purge/vacated move source, which correctly
/// publishes zero rows and removes any stale lake copy) — both are valid
/// inputs to the scoped publish.
pub(super) async fn publish_durably(
    state: &crate::server::AppState,
    indexer: &Indexer,
    page_id: &str,
) -> Result<(), JsonRpcError> {
    if let Some(cfg) = state.lake.as_ref() {
        indexer.publish_page_sync(cfg, page_id).await.map_err(|e| {
            JsonRpcError::internal(format!(
                "wrote locally but failed to publish durably to the lake: {e}"
            ))
        })?;
    }
    Ok(())
}

/// The principal to persist for a write by `subject` (escurel#357 / CR-6):
/// `pages.last_written_by`, `crdt_ops.principal`.
///
/// The value is the verified token subject and nothing else — no tool
/// argument, frontmatter key or `provenance` block is an input here, which
/// is what makes the stamp unforgeable. Same discipline as
/// [`stamp_captured_by`], one layer down.
///
/// An empty subject becomes `None`. That only arises on a gateway with no
/// verifier wired (the WS dev path), where there is no principal to record
/// and `""` would read as an attributed write by a zero-length name. The
/// HTTP path never produces it: `mcp.rs` substitutes `"anonymous"`, which is
/// itself an honest answer — an open gateway really was written to by
/// someone unidentified, and recording that is more useful than NULL.
pub(crate) fn stamped_principal(subject: &str) -> Option<&str> {
    (!subject.is_empty()).then_some(subject)
}

/// A write bound to a page revision lost the race: the page changed or is gone.
/// The caller re-reads the page and retries against the new revision.
pub(super) fn revision_changed_error(tool: &str, page_id: &str) -> JsonRpcError {
    JsonRpcError::invalid_params(format!(
        "{tool}: page `{page_id}` changed since it was read"
    ))
    .with_code("revision_changed", false)
}

/// `store_unsequenced` for an operation that is not on the remote store
/// mirror's write sequence yet, when any of `page_ids` is mirrored. Answered
/// before the operation writes anything.
pub(super) fn refuse_mirrored(
    state: &crate::server::AppState,
    tool: &str,
    page_ids: &[&str],
) -> Result<(), JsonRpcError> {
    match page_ids
        .iter()
        .find(|p| crate::mirror_write::mirror_for(state, p).is_some())
    {
        Some(p) => Err(unsequenced(state, tool, p)),
        None => Ok(()),
    }
}

/// `store_unsequenced` for `tool`, naming `path`.
pub(super) fn unsequenced(state: &crate::server::AppState, tool: &str, path: &str) -> JsonRpcError {
    let tenant = state.served_tenant.as_deref().unwrap_or("default");
    match escurel_storage::Key::new(tenant.to_owned(), path.to_owned()) {
        Ok(key) => write_error(
            tool,
            &IndexerError::Store(escurel_storage::StoreError::Unsequenced(key)),
        ),
        Err(e) => JsonRpcError::internal(format!("{tool}: {e}")),
    }
}

/// A page write's indexer error as a JSON-RPC error.
///
/// The lane store's typed answers keep their meaning on the wire instead of
/// collapsing into an unclassified internal error (`protocol.md` §Error
/// `data`): `store_changed` (`-32000`, not retryable: the stored value moved
/// under a conditional write, so read again and decide again) and
/// `store_unavailable` (`-32000`, retryable: the store could not be reached;
/// the same call may succeed later) and `store_codec` (`-32000`, not
/// retryable: the page cannot be held in the remote store's form, e.g. it
/// has no front matter). Everything else stays `-32603`.
pub(crate) fn write_error(tool: &str, e: &IndexerError) -> JsonRpcError {
    let (code, retryable) = match e {
        IndexerError::Store(
            escurel_storage::StoreError::Changed(_) | escurel_storage::StoreError::Reserved { .. },
        ) => ("store_changed", false),
        IndexerError::Store(escurel_storage::StoreError::Unsequenced(_)) => {
            ("store_unsequenced", false)
        }
        IndexerError::Store(escurel_storage::StoreError::Unavailable(_)) => {
            ("store_unavailable", true)
        }
        IndexerError::Store(escurel_storage::StoreError::Codec(_)) => ("store_codec", false),
        IndexerError::SkillDefinedElsewhere { .. } => ("skill_defined_elsewhere", false),
        _ => return JsonRpcError::internal(format!("{tool}: {e}")),
    };
    JsonRpcError {
        code: -32000,
        message: format!("{tool}: {e}"),
        data: None,
    }
    .with_code(code, retryable)
}

/// An undecodable cursor is the caller's mistake (`invalid_params`),
/// not a server fault.
pub(super) fn cursor_aware_error(tool: &str, e: IndexerError) -> JsonRpcError {
    match e {
        // The same typed refusal every paged list gives (it used to be a bare -32602 carrying a
        // decoder message such as "utf-8: invalid utf-8 sequence").
        IndexerError::InvalidCursor(_) => JsonRpcError::domain(
            "invalid_cursor",
            "cursor",
            format!("{tool}: cursor invalid or expired; restart without `cursor`"),
            Some("repeat the call without `cursor` to start from the first page"),
        ),
        e => JsonRpcError::internal(format!("{tool}: {e}")),
    }
}
