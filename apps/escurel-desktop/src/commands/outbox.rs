//! Cross-platform offline capture outbox & Android staged-share file commands.

use std::io::Read as _;
use std::path::Path;

use serde_json::Value;
use tauri::{AppHandle, Emitter};

use super::{
    ActiveTargetState, LocalDataDirCache, local_token_override_path, resolve_data_dir_from_cache,
};
use crate::cli_bridge::{self, HttpCaptureSender, OutboxSummary};
use crate::http_client;
use crate::outbox::{self, OutboxStore, TextCapture};

/// Subdirectory under `<data_dir>` where Android's `ShareIntentHandler` stages incoming
/// `content://` share streams before handing them off to Rust.
pub const SHARE_STAGING_DIR_NAME: &str = "share-staging";

fn validate_staged_share_filename(raw: &str) -> Result<&str, String> {
    let name = raw.trim();
    if name.is_empty() || name.len() > 128 {
        return Err("invalid staged file name".to_owned());
    }
    if name.contains('/') || name.contains('\\') || name.contains("..") {
        return Err("invalid staged file path".to_owned());
    }
    if !name.ends_with(".bin")
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
    {
        return Err("invalid staged file name characters".to_owned());
    }
    Ok(name)
}

/// Read a staged share file created strictly inside `<data_dir>/share-staging/`,
/// pass its bytes to `op`, and remove the staged file **only if `op` returns `Ok`**.
/// Enforces flat filename validation, symlink rejection, and a strict byte cap without
/// prematurely deleting staged files on validation/size failures (explicit discard cleans up).
pub fn with_staged_share_file<T, F>(
    data_dir: &Path,
    staging_name: &str,
    max_bytes: usize,
    op: F,
) -> Result<T, String>
where
    F: FnOnce(Vec<u8>) -> Result<T, String>,
{
    let safe_name = validate_staged_share_filename(staging_name)?;
    let staging_dir = data_dir.join(SHARE_STAGING_DIR_NAME);
    let staging_dir_canon = std::fs::canonicalize(&staging_dir)
        .map_err(|_| "share staging directory unavailable".to_owned())?;
    let candidate = staging_dir.join(safe_name);
    let meta = std::fs::symlink_metadata(&candidate)
        .map_err(|_| "staged share file not found".to_owned())?;
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return Err("staged share entry is not a regular file".to_owned());
    }
    let candidate_canon = std::fs::canonicalize(&candidate)
        .map_err(|_| "staged share file unavailable".to_owned())?;
    if candidate_canon.parent() != Some(staging_dir_canon.as_path()) {
        return Err("staged share file escaped staging directory".to_owned());
    }
    if meta.len() > max_bytes as u64 {
        return Err(outbox::format_file_too_large_error(
            Some(meta.len()),
            max_bytes as u64,
        ));
    }

    let file = std::fs::File::open(&candidate_canon)
        .map_err(|_| "failed to open staged share file".to_owned())?;
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    let cap = (max_bytes as u64).saturating_add(1);
    file.take(cap)
        .read_to_end(&mut bytes)
        .map_err(|_| "failed to read staged share file".to_owned())?;
    if bytes.len() > max_bytes {
        return Err(outbox::format_file_too_large_error(None, max_bytes as u64));
    }
    let result = op(bytes)?;
    let _ = std::fs::remove_file(&candidate_canon);
    Ok(result)
}

pub fn discard_staged_share_file(data_dir: &Path, staging_name: &str) -> Result<(), String> {
    let safe_name = validate_staged_share_filename(staging_name)?;
    let staging_dir = data_dir.join(SHARE_STAGING_DIR_NAME);
    let Ok(staging_dir_canon) = std::fs::canonicalize(&staging_dir) else {
        return Ok(());
    };
    let candidate = staging_dir.join(safe_name);
    let Ok(meta) = std::fs::symlink_metadata(&candidate) else {
        return Ok(());
    };
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return Err("staged share entry is not a regular file".to_owned());
    }
    let candidate_canon = std::fs::canonicalize(&candidate)
        .map_err(|_| "staged share file unavailable".to_owned())?;
    if candidate_canon.parent() != Some(staging_dir_canon.as_path()) {
        return Err("staged share file escaped staging directory".to_owned());
    }
    let _ = std::fs::remove_file(&candidate_canon);
    Ok(())
}

/// Consume a staged share file created strictly inside `<data_dir>/share-staging/`.
/// Enforces flat filename validation, symlink rejection, and a strict byte cap, and
/// removes the staged file once read.
pub fn consume_staged_share_file(
    data_dir: &Path,
    staging_name: &str,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    with_staged_share_file(data_dir, staging_name, max_bytes, Ok)
}

pub(crate) fn emit_outbox_changed(app: &AppHandle, items: &[OutboxSummary]) {
    let _ = app.emit(
        "escurel://outbox-changed",
        serde_json::json!({
            "queued_count": items.len(),
            "items": items,
        }),
    );
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn outbox_enqueue_text_cmd(
    app: AppHandle,
    data_dir_cache: tauri::State<'_, LocalDataDirCache>,
    target_state: tauri::State<'_, ActiveTargetState>,
    workspace: String,
    title: Option<String>,
    body: String,
    mime: Option<String>,
    label_skill: Option<String>,
    conversation: Option<String>,
    event_id: Option<String>,
) -> Result<Value, String> {
    let cached_dir = data_dir_cache.0.lock().ok().and_then(|g| g.clone());
    let target_id = target_state
        .0
        .lock()
        .ok()
        .map(|g| g.clone())
        .unwrap_or_else(|| "local".to_owned());
    let (item_id, summaries) = tauri::async_runtime::spawn_blocking(move || {
        let ws = workspace.trim();
        if !ws.is_empty() {
            cli_bridge::validate_workspace_name(ws)?;
        }
        let data_dir = resolve_data_dir_from_cache(cached_dir)?;
        let store = OutboxStore::new(data_dir)?;
        let item = store.enqueue_text(TextCapture {
            event_id,
            workspace: if ws.is_empty() {
                None
            } else {
                Some(ws.to_owned())
            },
            target_id: Some(target_id),
            title,
            body,
            mime,
            label_skill,
            conversation,
        })?;
        let summaries: Vec<OutboxSummary> =
            store.list()?.iter().map(OutboxSummary::from_item).collect();
        Ok::<_, String>((item.event_id, summaries))
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))??;

    emit_outbox_changed(&app, &summaries);
    Ok(serde_json::json!({
        "event_id": item_id,
        "queued_count": summaries.len(),
    }))
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn outbox_enqueue_file_cmd(
    app: AppHandle,
    data_dir_cache: tauri::State<'_, LocalDataDirCache>,
    target_state: tauri::State<'_, ActiveTargetState>,
    workspace: String,
    filename: String,
    mime: String,
    bytes_b64: String,
    title: Option<String>,
    label_skill: Option<String>,
    conversation: Option<String>,
    event_id: Option<String>,
) -> Result<Value, String> {
    let cached_dir = data_dir_cache.0.lock().ok().and_then(|g| g.clone());
    let target_id = target_state
        .0
        .lock()
        .ok()
        .map(|g| g.clone())
        .unwrap_or_else(|| "local".to_owned());
    let (item_id, summaries) = tauri::async_runtime::spawn_blocking(move || {
        let ws = workspace.trim();
        if !ws.is_empty() {
            cli_bridge::validate_workspace_name(ws)?;
        }
        let bytes = cli_bridge::decode_base64_bounded(&bytes_b64, outbox::DEFAULT_MAX_BLOB_BYTES)?;
        let safe_filename = http_client::sanitize_filename(&filename);
        let data_dir = resolve_data_dir_from_cache(cached_dir)?;
        let store = OutboxStore::new(data_dir)?;
        let item = store.enqueue_blob_reader(
            event_id,
            if ws.is_empty() {
                None
            } else {
                Some(ws.to_owned())
            },
            Some(target_id),
            safe_filename,
            mime,
            std::io::Cursor::new(bytes),
            title,
            label_skill,
            conversation,
        )?;
        let summaries: Vec<OutboxSummary> =
            store.list()?.iter().map(OutboxSummary::from_item).collect();
        Ok::<_, String>((item.event_id, summaries))
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))??;

    emit_outbox_changed(&app, &summaries);
    Ok(serde_json::json!({
        "event_id": item_id,
        "queued_count": summaries.len(),
    }))
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn outbox_enqueue_staged_file_cmd(
    app: AppHandle,
    data_dir_cache: tauri::State<'_, LocalDataDirCache>,
    target_state: tauri::State<'_, ActiveTargetState>,
    workspace: Option<String>,
    staging_name: String,
    filename: String,
    mime: String,
    title: Option<String>,
    label_skill: Option<String>,
    conversation: Option<String>,
    event_id: Option<String>,
) -> Result<Value, String> {
    let cached_dir = data_dir_cache.0.lock().ok().and_then(|g| g.clone());
    let target_id = target_state
        .0
        .lock()
        .ok()
        .map(|g| g.clone())
        .unwrap_or_else(|| "local".to_owned());
    let (item_id, summaries) = tauri::async_runtime::spawn_blocking(move || {
        let ws = workspace.as_deref().map(str::trim).unwrap_or("");
        if !ws.is_empty() {
            cli_bridge::validate_workspace_name(ws)?;
        }
        let data_dir = resolve_data_dir_from_cache(cached_dir)?;
        let safe_filename = http_client::sanitize_filename(&filename);
        let store = OutboxStore::new(data_dir.clone())?;
        let item = with_staged_share_file(
            &data_dir,
            &staging_name,
            outbox::DEFAULT_MAX_BLOB_BYTES,
            |bytes| {
                store.enqueue_blob_reader(
                    event_id,
                    if ws.is_empty() {
                        None
                    } else {
                        Some(ws.to_owned())
                    },
                    Some(target_id),
                    safe_filename,
                    mime,
                    std::io::Cursor::new(bytes),
                    title,
                    label_skill,
                    conversation,
                )
            },
        )?;
        let summaries: Vec<OutboxSummary> =
            store.list()?.iter().map(OutboxSummary::from_item).collect();
        Ok::<_, String>((item.event_id, summaries))
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))??;

    emit_outbox_changed(&app, &summaries);
    Ok(serde_json::json!({
        "event_id": item_id,
        "queued_count": summaries.len(),
    }))
}

#[tauri::command]
pub(crate) async fn outbox_discard_staged_file_cmd(
    data_dir_cache: tauri::State<'_, LocalDataDirCache>,
    staging_name: String,
) -> Result<(), String> {
    let cached_dir = data_dir_cache.0.lock().ok().and_then(|g| g.clone());
    tauri::async_runtime::spawn_blocking(move || {
        let data_dir = resolve_data_dir_from_cache(cached_dir)?;
        discard_staged_share_file(&data_dir, &staging_name)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[tauri::command]
pub(crate) async fn outbox_list_cmd(
    data_dir_cache: tauri::State<'_, LocalDataDirCache>,
) -> Result<Vec<OutboxSummary>, String> {
    let cached_dir = data_dir_cache.0.lock().ok().and_then(|g| g.clone());
    tauri::async_runtime::spawn_blocking(move || {
        let data_dir = resolve_data_dir_from_cache(cached_dir)?;
        let store = OutboxStore::new(data_dir)?;
        let summaries = store.list()?.iter().map(OutboxSummary::from_item).collect();
        Ok::<_, String>(summaries)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[tauri::command]
pub(crate) async fn outbox_flush_cmd(
    app: AppHandle,
    data_dir_cache: tauri::State<'_, LocalDataDirCache>,
    target_state: tauri::State<'_, ActiveTargetState>,
    include_needs_attention: Option<bool>,
) -> Result<Value, String> {
    let cached_dir = data_dir_cache.0.lock().ok().and_then(|g| g.clone());
    let target_id = target_state
        .0
        .lock()
        .ok()
        .map(|g| g.clone())
        .unwrap_or_else(|| "local".to_owned());
    let retry_needs_attention = include_needs_attention.unwrap_or(false);
    let (report, summaries) = tauri::async_runtime::spawn_blocking(move || {
        let data_dir = resolve_data_dir_from_cache(cached_dir)?;
        let store = OutboxStore::new(data_dir.clone())?;
        let token_override = local_token_override_path();
        let sender = HttpCaptureSender::new(data_dir, token_override, target_id);
        let report = store.flush_with_receipts_opts(&sender, retry_needs_attention, |it| {
            sender.pinned_target(it)
        });
        let summaries: Vec<OutboxSummary> =
            store.list()?.iter().map(OutboxSummary::from_item).collect();
        Ok::<_, String>((report, summaries))
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))??;

    let humanized_errors: Vec<outbox::FlushItemError> = report
        .errors
        .into_iter()
        .map(|e| outbox::FlushItemError {
            event_id: e.event_id,
            error: outbox::humanize_outbox_error(&e.error),
        })
        .collect();
    emit_outbox_changed(&app, &summaries);
    Ok(serde_json::json!({
        "delivered": report.sent,
        "failed": report.failed,
        "remaining": report.remaining,
        "errors": humanized_errors,
        "delivered_items": report.delivered,
    }))
}

#[cfg(test)]
mod tests {
    use super::{
        SHARE_STAGING_DIR_NAME, consume_staged_share_file, discard_staged_share_file,
        validate_staged_share_filename, with_staged_share_file,
    };

    #[test]
    fn staged_share_filename_rejects_traversal_and_bad_names() {
        assert!(validate_staged_share_filename("abc-123.bin").is_ok());
        assert!(validate_staged_share_filename("../secret.bin").is_err());
        assert!(validate_staged_share_filename("sub/file.bin").is_err());
        assert!(validate_staged_share_filename("a\\b.bin").is_err());
        assert!(validate_staged_share_filename("file.txt").is_err());
        assert!(validate_staged_share_filename("").is_err());
    }

    #[test]
    fn consume_staged_share_file_reads_deletes_and_enforces_cap() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(SHARE_STAGING_DIR_NAME);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("11111111-2222-3333-4444-555555555555.bin");
        std::fs::write(&file, b"hello share").unwrap();

        let bytes =
            consume_staged_share_file(tmp.path(), "11111111-2222-3333-4444-555555555555.bin", 64)
                .unwrap();
        assert_eq!(bytes, b"hello share");
        assert!(!file.exists());

        let big = dir.join("big-file.bin");
        std::fs::write(&big, vec![0u8; 65]).unwrap();
        let big_err = consume_staged_share_file(tmp.path(), "big-file.bin", 64).unwrap_err();
        assert!(
            big_err.starts_with("File is too large"),
            "unexpected size error: {big_err}"
        );
        assert!(
            big.exists(),
            "oversized staged file must not be deleted on validation error before explicit discard"
        );
        discard_staged_share_file(tmp.path(), "big-file.bin").unwrap();
        assert!(!big.exists());

        #[cfg(unix)]
        {
            let outside = tmp.path().join("outside.bin");
            std::fs::write(&outside, b"nope").unwrap();
            let link = dir.join("link.bin");
            std::os::unix::fs::symlink(&outside, &link).unwrap();
            assert!(consume_staged_share_file(tmp.path(), "link.bin", 64).is_err());
            assert!(outside.exists());
        }
    }

    #[test]
    fn staged_share_file_preserved_on_enqueue_error_and_deleted_on_success() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(SHARE_STAGING_DIR_NAME);
        std::fs::create_dir_all(&dir).unwrap();
        let name = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee.bin";
        let file = dir.join(name);
        std::fs::write(&file, b"keep until enqueued").unwrap();

        let err = with_staged_share_file(tmp.path(), name, 64, |_bytes| {
            Err::<(), String>("simulated outbox failure".to_owned())
        });
        assert!(err.is_err());
        assert!(file.exists(), "staged file must survive enqueue failure");
        assert_eq!(std::fs::read(&file).unwrap(), b"keep until enqueued");

        let ok = with_staged_share_file(tmp.path(), name, 64, |bytes| Ok(bytes.len()));
        assert_eq!(ok.unwrap(), b"keep until enqueued".len());
        assert!(
            !file.exists(),
            "staged file must be deleted after enqueue succeeds"
        );
    }

    #[test]
    fn discard_staged_share_file_deletes_safely_and_rejects_symlinks() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(SHARE_STAGING_DIR_NAME);
        std::fs::create_dir_all(&dir).unwrap();
        let name = "bbbbbbbb-cccc-dddd-eeee-ffffffffffff.bin";
        let file = dir.join(name);
        std::fs::write(&file, b"temp").unwrap();

        discard_staged_share_file(tmp.path(), name).unwrap();
        assert!(!file.exists());
        // Discarding a missing file is idempotent.
        discard_staged_share_file(tmp.path(), name).unwrap();
        assert!(discard_staged_share_file(tmp.path(), "../escape.bin").is_err());

        #[cfg(unix)]
        {
            let outside = tmp.path().join("keep.bin");
            std::fs::write(&outside, b"safe").unwrap();
            let link = dir.join("sym.bin");
            std::os::unix::fs::symlink(&outside, &link).unwrap();
            assert!(discard_staged_share_file(tmp.path(), "sym.bin").is_err());
            assert!(outside.exists());
        }
    }

    #[test]
    fn with_staged_share_file_oversized_returns_plain_english_mb_and_preserves_file() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(SHARE_STAGING_DIR_NAME);
        std::fs::create_dir_all(&dir).unwrap();
        let name = "oversized-staged.bin";
        let file = dir.join(name);
        let oversized_len = (14.2 * 1024.0 * 1024.0) as usize;
        std::fs::write(&file, vec![0u8; oversized_len]).unwrap();

        let err = with_staged_share_file(
            tmp.path(),
            name,
            crate::outbox::DEFAULT_MAX_BLOB_BYTES,
            |_bytes| Ok(()),
        )
        .expect_err("oversized staged file must fail");

        assert_eq!(err, "File is too large (14.2 MB). Maximum size is 11 MB.");
        assert!(
            file.exists(),
            "staged file must NOT be deleted on size/metadata validation failure before explicit discard"
        );
    }
}
