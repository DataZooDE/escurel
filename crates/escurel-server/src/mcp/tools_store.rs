//! The remote store mirror's operator tools (admin scope): `store_status`,
//! `store_sync`, `store_seed`, `store_resume`, `store_adopt`,
//! `store_take_over`, `store_detach` and `store_original_ack`; and
//! `store_restore_page` (an admin,
//! or whoever may review the page). See `docs/spec/storage.md` §"Remote store
//! mirror" (sync job, ownership, start check, the first copy).

use super::*;
use escurel_mirror::{Mirror, MirrorError};

/// A mirror tool's refusal: the store's typed answers keep their codes
/// (`store_changed`, `store_unavailable`, ...); a refused start condition is
/// `store_refused`.
fn store_error(tool: &str, e: MirrorError) -> JsonRpcError {
    match e {
        MirrorError::Store(e) => {
            super::tools_write::write_error(tool, &escurel_index::IndexerError::Store(e))
        }
        MirrorError::StartRefused(why) => JsonRpcError {
            code: -32000,
            message: format!("{tool}: {why}"),
            data: None,
        }
        .with_code("store_refused", false),
        other => JsonRpcError::internal(format!("{tool}: {other}")),
    }
}

fn mirror<'a>(state: &'a crate::server::AppState, tool: &str) -> Result<&'a Mirror, JsonRpcError> {
    state.mirror.as_deref().ok_or_else(|| {
        JsonRpcError {
            code: -32000,
            message: format!("{tool}: this gateway mirrors nothing to a remote store"),
            data: None,
        }
        .with_code("store_not_configured", false)
    })
}

/// `store_status`: last sync, reachability, direct edits waiting, the
/// problem list, ignored files. `{mirrored: false}` without a mirror.
pub(super) fn tool_store_status(state: &crate::server::AppState) -> Result<Value, JsonRpcError> {
    let Some(m) = state.mirror.as_deref() else {
        return Ok(json!({ "mirrored": false }));
    };
    let status = m.status().map_err(|e| store_error("store_status", e))?;
    let mut out = serde_json::to_value(status)
        .map_err(|e| JsonRpcError::internal(format!("store_status: {e}")))?;
    out["mirrored"] = json!(true);
    Ok(out)
}

/// `store_sync`: one run of the sync job now.
pub(super) async fn tool_store_sync(
    state: &crate::server::AppState,
) -> Result<Value, JsonRpcError> {
    mirror(state, "store_sync")?;
    let report = crate::mirror_write::sync_now(state)
        .await
        .map_err(|e| store_error("store_sync", e))?;
    serde_json::to_value(report).map_err(|e| JsonRpcError::internal(format!("store_sync: {e}")))
}

/// `store_seed`: run (or resume) the first copy of the working copy's pages
/// into an empty remote folder now, and wait for it.
pub(super) async fn tool_store_seed(
    state: &crate::server::AppState,
) -> Result<Value, JsonRpcError> {
    mirror(state, "store_seed")?;
    let report = crate::mirror_write::seed_now(state)
        .await
        .map_err(|e| store_error("store_seed", e))?;
    serde_json::to_value(report).map_err(|e| JsonRpcError::internal(format!("store_seed: {e}")))
}

/// `store_resume`: the paused sync runs again, and the store client writes
/// again after it stopped on its own (a version slipped in before a write).
#[derive(Deserialize, Default)]
pub(super) struct ResumeArgs {
    #[serde(default)]
    accept_deletions: bool,
}

pub(super) fn tool_store_resume(
    state: &crate::server::AppState,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: ResumeArgs = if args.is_null() {
        ResumeArgs::default()
    } else {
        parse_args(args, "store_resume")?
    };
    let (paused, halted) = mirror(state, "store_resume")?
        .resume(a.accept_deletions)
        .map_err(|e| store_error("store_resume", e))?;
    Ok(json!({ "resumed_sync": paused, "resumed_writes": halted }))
}

#[derive(Deserialize)]
pub(super) struct RestoreArgs {
    page_id: String,
}

/// `store_restore_page`: the accepted version of a page on the problem list
/// written back over its file (or as a new file when it is gone). Whoever
/// may review the page may restore it (its write ACL as it stands; an admin
/// always); a machine caller only with the admin role.
pub(super) async fn tool_store_restore_page(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: RestoreArgs = parse_args(args, "store_restore_page")?;
    mirror(state, "store_restore_page")?;
    // Checked under the write gate, which the restore takes over: an ACL
    // change cannot land between the check and the restore's reservation of
    // the page. The remote write itself runs without the gate, as every
    // mirrored write does; it writes only the accepted version.
    let gate = state.update_page_gate.lock().await;
    let may = caller.is_admin
        || (!caller.is_machine()
            && super::tools_drafts::may_review_page(indexer, caller, write_acl, &a.page_id)
                .await?);
    if !may {
        return Err(JsonRpcError::forbidden(format!(
            "store_restore_page: restoring `{}` needs review authority on the page (the right to \
             write it) or the admin role",
            a.page_id
        )));
    }
    crate::mirror_write::restore_page(state, indexer, &a.page_id, Some(caller.subject), gate)
        .await
        .map_err(|e| super::tools_write::write_error("store_restore_page", &e))?;
    Ok(json!({ "page_id": a.page_id, "restored": true }))
}

/// `store_adopt`: attach a folder that already holds files (first start).
pub(super) async fn tool_store_adopt(
    state: &crate::server::AppState,
    indexer: &Indexer,
) -> Result<Value, JsonRpcError> {
    let m = mirror(state, "store_adopt")?;
    let wc = crate::mirror_write::IndexerWorkingCopy::new(indexer, None).with_state(state);
    let report = m
        .adopt(&wc, &state.update_page_gate)
        .await
        .map_err(|e| store_error("store_adopt", e))?;
    serde_json::to_value(report).map_err(|e| JsonRpcError::internal(format!("store_adopt: {e}")))
}

#[derive(Deserialize)]
pub(super) struct TakeOverArgs {
    #[serde(default)]
    confirm_stopped: bool,
}

/// `store_take_over`: claim a folder another deployment owns. The operator
/// confirms that the other process is stopped.
pub(super) async fn tool_store_take_over(
    state: &crate::server::AppState,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: TakeOverArgs = parse_args(args, "store_take_over")?;
    if !a.confirm_stopped {
        return Err(JsonRpcError::invalid_params(
            "store_take_over: set `confirm_stopped: true` once the deployment that owned the \
             folder is stopped (a write it issued before may still land)"
                .to_owned(),
        ));
    }
    let report = mirror(state, "store_take_over")?
        .take_over()
        .await
        .map_err(|e| store_error("store_take_over", e))?;
    Ok(json!({ "access": report.access.as_str(), "notices": report.notices }))
}

#[derive(Deserialize)]
pub(super) struct DetachArgs {
    #[serde(default)]
    confirm: String,
}

/// `store_detach`: release the folder once nothing is undecided.
pub(super) async fn tool_store_detach(
    state: &crate::server::AppState,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: DetachArgs = parse_args(args, "store_detach")?;
    if a.confirm != "detach" {
        return Err(JsonRpcError::invalid_params(
            "store_detach: set `confirm: \"detach\"`; afterwards every change of a mirrored page \
             is refused until the gateway restarts without the mirror"
                .to_owned(),
        ));
    }
    mirror(state, "store_detach")?
        .detach(&state.update_page_gate)
        .await
        .map_err(|e| store_error("store_detach", e))?;
    Ok(json!({ "detached": true }))
}

#[derive(Deserialize)]
pub(super) struct OriginalAckArgs {
    page_id: String,
}

/// `store_original_ack`: a change found in the remote store to an original
/// file is acknowledged; its notice is cleared. Nothing is written.
pub(super) async fn tool_store_original_ack(
    state: &crate::server::AppState,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: OriginalAckArgs = parse_args(args, "store_original_ack")?;
    let notice = mirror(state, "store_original_ack")?
        .ack_original(&state.update_page_gate, &a.page_id)
        .await
        .map_err(|e| store_error("store_original_ack", e))?;
    let mut out = json!({ "page_id": a.page_id, "acknowledged": notice.is_some() });
    if let Some(n) = notice {
        out["notice"] = json!(n.as_str());
    }
    Ok(out)
}
