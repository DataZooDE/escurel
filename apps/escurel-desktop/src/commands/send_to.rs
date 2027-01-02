//! Desktop OS "Send to Escurel" commands, queued launch-path state, and helpers.

use std::io::Read as _;
use std::path::PathBuf;

use serde_json::Value;
use tauri::AppHandle;

use super::outbox::emit_outbox_changed;
use super::{
    ActiveTargetState, LocalDataDirCache, local_token_override_path, resolve_bin,
    resolve_data_dir_from_cache,
};
use crate::cli_bridge::{self, HttpCaptureSender, OutboxSummary, ProcessEnv};
use crate::outbox::{self, OutboxStore, TextCapture};
use crate::{http_client, send_to};

#[derive(Default)]
pub(crate) struct PendingSendToPaths(std::sync::Mutex<Vec<String>>);

impl PendingSendToPaths {
    pub(crate) fn push_all(&self, paths: Vec<PathBuf>) -> Vec<String> {
        let mut added = Vec::new();
        let Ok(mut guard) = self.0.lock() else {
            return added;
        };
        for p in paths {
            let s = p.to_string_lossy().into_owned();
            if !s.is_empty() && !guard.contains(&s) {
                guard.push(s.clone());
                added.push(s);
            }
        }
        added
    }

    fn take_all(&self) -> Vec<String> {
        let Ok(mut guard) = self.0.lock() else {
            return Vec::new();
        };
        std::mem::take(&mut *guard)
    }
}

#[tauri::command]
pub(crate) fn take_pending_send_to_cmd(
    pending: tauri::State<'_, PendingSendToPaths>,
) -> Result<Vec<String>, String> {
    Ok(pending.take_all())
}

#[tauri::command]
pub(crate) async fn inspect_local_paths_cmd(
    paths: Vec<String>,
) -> Result<Vec<send_to::InspectedPath>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let expanded: Vec<PathBuf> = paths
            .iter()
            .map(String::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| cli_bridge::expand_tilde(s, &ProcessEnv))
            .collect();
        Ok::<_, String>(send_to::inspect_paths(&expanded))
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

fn validate_send_to_mode_for_target(mode: &str, target_id: &str) -> Result<(), String> {
    if mode.trim() == "extract_index" && target_id.trim() != "local" {
        return Err(
            "Extract & Index is only available for your local knowledge base. Choose Convert to Markdown or Attach Original for remote targets."
                .to_owned(),
        );
    }
    Ok(())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn execute_send_to_cmd(
    app: AppHandle,
    data_dir_cache: tauri::State<'_, LocalDataDirCache>,
    target_state: tauri::State<'_, ActiveTargetState>,
    paths: Vec<String>,
    workspace: String,
    mode: String,
    title: Option<String>,
    label_skill: Option<String>,
) -> Result<Value, String> {
    let cached_dir = data_dir_cache.0.lock().ok().and_then(|g| g.clone());
    let target_id = target_state
        .0
        .lock()
        .ok()
        .map(|g| g.clone())
        .unwrap_or_else(|| "local".to_owned());

    let (result, maybe_summaries) = tauri::async_runtime::spawn_blocking(move || {
        validate_send_to_mode_for_target(&mode, &target_id)?;
        let ws = workspace.trim().to_owned();
        if ws.is_empty() {
            return Err("choose a target knowledge base".to_owned());
        }
        cli_bridge::validate_workspace_name(&ws)?;

        let expanded: Vec<PathBuf> = paths
            .iter()
            .map(String::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| cli_bridge::expand_tilde(s, &ProcessEnv))
            .collect();
        if expanded.is_empty() {
            return Err("no local files or folders provided".to_owned());
        }

        let clean_title = title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let clean_skill = label_skill
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);

        match mode.trim() {
            "extract_index" => {
                let bin = resolve_bin()?;
                let staging_root = std::env::temp_dir().join("escurel-send-to-staging");
                let mut guards: Vec<send_to::StagingDirGuard> = Vec::new();
                let mut ingest_targets: Vec<PathBuf> = Vec::with_capacity(expanded.len());

                for p in &expanded {
                    if !p.exists() {
                        return Err(format!("path not found: {}", p.display()));
                    }
                    let is_zip = p.is_file()
                        && p.extension()
                            .and_then(|e| e.to_str())
                            .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
                    if is_zip {
                        let extracted = send_to::extract_zip_to_staging(p, &staging_root)?;
                        guards.push(send_to::StagingDirGuard::wrap(extracted.clone()));
                        ingest_targets.push(extracted);
                    } else {
                        ingest_targets.push(p.clone());
                    }
                }

                let details =
                    cli_bridge::run_ingest_for_workspace(&bin, Some(&ws), &ingest_targets)
                        .map_err(|e| e.message)?;
                drop(guards);

                let count = expanded.len();
                let noun = if count == 1 { "item" } else { "items" };
                Ok((
                    serde_json::json!({
                        "delivered": true,
                        "mode": "extract_index",
                        "workspace": ws,
                        "count": count,
                        "queued_remaining": 0,
                        "summary": format!("Extracted and indexed {count} {noun} into {ws}."),
                        "details": details,
                    }),
                    None,
                ))
            }
            "convert_markdown" => {
                let data_dir = resolve_data_dir_from_cache(cached_dir)?;
                let store = OutboxStore::new(data_dir.clone())?;
                let mut details = Vec::with_capacity(expanded.len());
                let mut enqueued_ids = Vec::with_capacity(expanded.len());
                let single = expanded.len() == 1;

                for p in &expanded {
                    let note = send_to::convert_to_markdown(p)?;
                    let note_title = if single {
                        clean_title.clone().unwrap_or_else(|| note.title.clone())
                    } else {
                        note.title.clone()
                    };
                    let item = store.enqueue_text(TextCapture {
                        event_id: None,
                        workspace: Some(ws.clone()),
                        target_id: Some(target_id.clone()),
                        title: Some(note_title),
                        body: note.markdown,
                        mime: Some("text/markdown".to_owned()),
                        label_skill: clean_skill.clone(),
                        conversation: None,
                    })?;
                    enqueued_ids.push(item.event_id.clone());
                    details.push(serde_json::json!({
                        "event_id": item.event_id,
                        "filename": note.filename,
                        "source_mime": note.source_mime,
                        "encoding": note.encoding,
                        "truncated": note.truncated,
                    }));
                }

                let token_override = local_token_override_path();
                let sender = HttpCaptureSender::new(data_dir, token_override, target_id);
                let report = store.flush_with_receipts(&sender, |it| sender.pinned_target(it));
                let summaries: Vec<OutboxSummary> =
                    store.list()?.iter().map(OutboxSummary::from_item).collect();
                let delivered = !enqueued_ids.is_empty()
                    && enqueued_ids
                        .iter()
                        .all(|id| report.delivered.iter().any(|d| d.event_id == *id));
                let count = details.len();
                let noun = if count == 1 { "note" } else { "notes" };
                let summary = if delivered {
                    format!("Converted and delivered {count} Markdown {noun} to {ws}.")
                } else {
                    format!(
                        "Converted {count} Markdown {noun}; queued for {ws} ({} pending).",
                        report.remaining
                    )
                };
                Ok((
                    serde_json::json!({
                        "delivered": delivered,
                        "mode": "convert_markdown",
                        "workspace": ws,
                        "count": count,
                        "queued_remaining": report.remaining,
                        "summary": summary,
                        "details": {
                            "items": details,
                            "errors": report
                                .errors
                                .into_iter()
                                .map(|e| outbox::FlushItemError {
                                    event_id: e.event_id,
                                    error: outbox::humanize_outbox_error(&e.error),
                                })
                                .collect::<Vec<_>>(),
                        },
                    }),
                    Some(summaries),
                ))
            }
            "attach_raw" => {
                let data_dir = resolve_data_dir_from_cache(cached_dir)?;
                let store = OutboxStore::new(data_dir.clone())?;
                let mut details = Vec::with_capacity(expanded.len());
                let mut enqueued_ids = Vec::with_capacity(expanded.len());
                let single = expanded.len() == 1;

                for p in &expanded {
                    if p.is_dir() {
                        return Err(format!(
                            "cannot attach folder {} directly; choose Extract & Index instead",
                            p.display()
                        ));
                    }
                    let meta = std::fs::metadata(p)
                        .map_err(|e| format!("failed to inspect {}: {e}", p.display()))?;
                    if meta.len() > send_to::MAX_RAW_ATTACH_BYTES {
                        return Err(outbox::format_file_too_large_error(
                            Some(meta.len()),
                            send_to::MAX_RAW_ATTACH_BYTES,
                        ));
                    }
                    let file = std::fs::File::open(p)
                        .map_err(|e| format!("failed to open {}: {e}", p.display()))?;
                    let raw_name = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("attachment.bin");
                    let safe_filename = http_client::sanitize_filename(raw_name);
                    let mime = send_to::mime_for_path(p).to_owned();
                    let attach_title = if single {
                        clean_title.clone()
                    } else {
                        Some(safe_filename.clone())
                    };
                    let item = store.enqueue_blob_reader(
                        None,
                        Some(ws.clone()),
                        Some(target_id.clone()),
                        safe_filename.clone(),
                        mime.clone(),
                        file.take(send_to::MAX_RAW_ATTACH_BYTES.saturating_add(1)),
                        attach_title,
                        clean_skill.clone(),
                        None,
                    )?;
                    enqueued_ids.push(item.event_id.clone());
                    details.push(serde_json::json!({
                        "event_id": item.event_id,
                        "filename": safe_filename,
                        "mime": mime,
                    }));
                }

                let token_override = local_token_override_path();
                let sender = HttpCaptureSender::new(data_dir, token_override, target_id);
                let report = store.flush_with_receipts(&sender, |it| sender.pinned_target(it));
                let summaries: Vec<OutboxSummary> =
                    store.list()?.iter().map(OutboxSummary::from_item).collect();
                let delivered = !enqueued_ids.is_empty()
                    && enqueued_ids
                        .iter()
                        .all(|id| report.delivered.iter().any(|d| d.event_id == *id));
                let count = details.len();
                let noun = if count == 1 { "file" } else { "files" };
                let summary = if delivered {
                    format!("Attached and delivered {count} original {noun} to {ws}.")
                } else {
                    format!(
                        "Saved {count} original {noun} in outbox for {ws} ({} pending).",
                        report.remaining
                    )
                };
                Ok((
                    serde_json::json!({
                        "delivered": delivered,
                        "mode": "attach_raw",
                        "workspace": ws,
                        "count": count,
                        "queued_remaining": report.remaining,
                        "summary": summary,
                        "details": {
                            "items": details,
                            "errors": report
                                .errors
                                .into_iter()
                                .map(|e| outbox::FlushItemError {
                                    event_id: e.event_id,
                                    error: outbox::humanize_outbox_error(&e.error),
                                })
                                .collect::<Vec<_>>(),
                        },
                    }),
                    Some(summaries),
                ))
            }
            other => Err(format!("unsupported send-to mode: {other}")),
        }
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))??;

    if let Some(summaries) = maybe_summaries {
        emit_outbox_changed(&app, &summaries);
    }
    Ok(result)
}

#[tauri::command]
pub(crate) fn os_sendto_status_cmd() -> send_to::OsSendToStatus {
    send_to::os_sendto_status()
}

#[tauri::command]
pub(crate) async fn set_os_sendto_cmd(
    data_dir_cache: tauri::State<'_, LocalDataDirCache>,
    enabled: bool,
) -> Result<send_to::OsSendToStatus, String> {
    let cached_dir = data_dir_cache.0.lock().ok().and_then(|g| g.clone());
    tauri::async_runtime::spawn_blocking(move || {
        let data_dir = resolve_data_dir_from_cache(cached_dir)?;
        let marker = send_to::os_sendto_disabled_marker(&data_dir);
        if enabled {
            let exe = std::env::current_exe()
                .map_err(|e| format!("cannot determine executable path: {e}"))?;
            send_to::install_os_sendto(&exe)?;
            if marker.exists() {
                let _ = std::fs::remove_file(&marker);
            }
        } else {
            let _ = std::fs::create_dir_all(&data_dir);
            std::fs::write(&marker, b"1")
                .map_err(|e| format!("failed to write opt-out marker: {e}"))?;
            send_to::remove_os_sendto()?;
        }
        Ok::<_, String>(send_to::os_sendto_status())
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[cfg(test)]
mod tests {
    #[test]
    fn validate_send_to_mode_for_target_rejects_extract_index_on_remote_targets() {
        assert!(super::validate_send_to_mode_for_target("extract_index", "local").is_ok());
        assert!(super::validate_send_to_mode_for_target("convert_markdown", "remote:gw-1").is_ok());
        assert!(super::validate_send_to_mode_for_target("attach_raw", "remote:gw-1").is_ok());

        let err = super::validate_send_to_mode_for_target("extract_index", "remote:gw-1")
            .expect_err("extract_index must be rejected for remote targets");
        assert!(
            err.contains("local knowledge base"),
            "unexpected guard error: {err}"
        );
    }
}
