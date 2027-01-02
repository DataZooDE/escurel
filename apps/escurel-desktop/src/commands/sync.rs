//! Desktop sync status, OAuth login, migration preview/execute, and recovery commands.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager as _};

use super::{resolve_bin, stop_ws_push_subscription};
use crate::cli_bridge::{self, ProcessEnv, SyncLoginArgs, SyncSetArgs, TargetOs};
use crate::tray;

#[derive(Default)]
pub(crate) struct SyncLoginManager {
    generation: AtomicU64,
    active_cancel: std::sync::Mutex<Option<Arc<AtomicBool>>>,
}

#[derive(Default)]
pub(crate) struct SyncMigrationManager {
    in_progress: AtomicBool,
}

struct MigrationGuard<'a>(&'a AtomicBool);

impl Drop for MigrationGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

#[tauri::command]
pub(crate) async fn get_sync_status_cmd(workspace: Option<String>) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_sync_status(&bin, workspace.as_deref()).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[tauri::command]
pub(crate) async fn trigger_sync_now_cmd(
    workspace: Option<String>,
    timeout_ms: Option<u64>,
) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_sync_now(&bin, workspace.as_deref(), timeout_ms).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn sync_login_start_cmd(
    app: AppHandle,
    login_mgr: tauri::State<'_, SyncLoginManager>,
    provider: String,
    workspace: Option<String>,
    client_id: Option<String>,
    client_secret: Option<String>,
    folder: Option<String>,
    device_name: Option<String>,
    sync_secs: Option<u64>,
    apply_config: Option<bool>,
) -> Result<Value, String> {
    let bin = resolve_bin()?;
    let trimmed_secret = client_secret
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let client_secret_file = if let Some(secret) = trimmed_secret {
        let provider_copy = provider.clone();
        let workspace_copy = workspace.clone();
        let bin_copy = bin.clone();
        let saved = tauri::async_runtime::spawn_blocking(move || {
            let status = cli_bridge::run_status(&bin_copy).ok();
            let ws_name = workspace_copy
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    status
                        .as_ref()
                        .and_then(|st| st.active_workspace.as_deref())
                })
                .unwrap_or("personal");
            let data_dir = status
                .as_ref()
                .and_then(|st| st.data_dir.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|raw| cli_bridge::expand_tilde(raw, &ProcessEnv))
                .or_else(|| cli_bridge::default_data_dir_for(TargetOs::current(), &ProcessEnv))
                .ok_or_else(|| {
                    "cannot resolve OS app data directory for OAuth secret storage".to_owned()
                })?;
            cli_bridge::save_oauth_client_secret_file(&data_dir, ws_name, &provider_copy, &secret)
                .map_err(|e| e.message)
        })
        .await
        .map_err(|e| format!("background task failed: {e}"))??;
        Some(saved.to_string_lossy().into_owned())
    } else {
        None
    };

    let args = SyncLoginArgs {
        provider,
        workspace,
        client_id,
        client_secret_file,
        folder,
        device_name,
        sync_secs,
        apply_config,
    };
    let cli_args = cli_bridge::build_sync_login_args(&args).map_err(|e| e.message)?;
    let provider = args.provider.trim().to_ascii_lowercase();
    let workspace = args.workspace.clone();

    let next_gen = login_mgr.generation.fetch_add(1, Ordering::SeqCst) + 1;
    let cancel_flag = Arc::new(AtomicBool::new(false));
    {
        let mut guard = login_mgr
            .active_cancel
            .lock()
            .map_err(|_| "sync login state lock poisoned".to_owned())?;
        if let Some(prev) = guard.replace(Arc::clone(&cancel_flag)) {
            prev.store(true, Ordering::SeqCst);
        }
    }

    let handle = app.clone();
    let provider_for_thread = provider.clone();
    let workspace_for_thread = workspace.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut emitted_terminal = false;
        let res = cli_bridge::stream_cli_ndjson(
            &bin,
            &cli_args,
            Duration::from_secs(900),
            Some(cancel_flag.as_ref()),
            |ev| {
                if handle
                    .state::<SyncLoginManager>()
                    .generation
                    .load(Ordering::SeqCst)
                    != next_gen
                {
                    return;
                }
                if matches!(
                    ev.get("event").and_then(Value::as_str),
                    Some("authenticated" | "error")
                ) {
                    emitted_terminal = true;
                }
                let _ = handle.emit("escurel://sync-login-event", &ev);
            },
        );
        let mgr = handle.state::<SyncLoginManager>();
        if mgr.generation.load(Ordering::SeqCst) == next_gen {
            if let Ok(mut guard) = mgr.active_cancel.lock() {
                *guard = None;
            }
            if let Err(err) = res
                && !emitted_terminal
            {
                let code = if err.message == "cancelled" {
                    "cancelled"
                } else {
                    "error"
                };
                let _ = handle.emit(
                    "escurel://sync-login-event",
                    serde_json::json!({
                        "event": if code == "cancelled" { "cancelled" } else { "error" },
                        "provider": provider_for_thread,
                        "workspace": workspace_for_thread,
                        "code": code,
                        "error": err.message,
                    }),
                );
            }
        }
    });

    Ok(serde_json::json!({
        "started": true,
        "provider": provider,
        "workspace": workspace,
    }))
}

#[tauri::command]
pub(crate) fn sync_login_cancel_cmd(
    login_mgr: tauri::State<'_, SyncLoginManager>,
) -> Result<bool, String> {
    login_mgr.generation.fetch_add(1, Ordering::SeqCst);
    let mut guard = login_mgr
        .active_cancel
        .lock()
        .map_err(|_| "sync login state lock poisoned".to_owned())?;
    if let Some(flag) = guard.take() {
        flag.store(true, Ordering::SeqCst);
        return Ok(true);
    }
    Ok(false)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn preview_sync_migration_cmd(
    workspace: Option<String>,
    kind: String,
    path: Option<String>,
    folder: Option<String>,
    folder_id: Option<String>,
    client_id: Option<String>,
    device_name: Option<String>,
    sync_secs: Option<u64>,
    source_policy: Option<String>,
    conflict_policy: Option<String>,
    skip_final_pull: Option<bool>,
) -> Result<Value, String> {
    let args = SyncSetArgs {
        workspace,
        kind,
        path,
        folder,
        folder_id,
        client_id,
        device_name,
        sync_secs,
        source_policy,
        conflict_policy,
        skip_final_pull,
    };
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_sync_preview(&bin, &args).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn migrate_sync_cmd(
    app: AppHandle,
    migration_mgr: tauri::State<'_, SyncMigrationManager>,
    workspace: Option<String>,
    kind: String,
    path: Option<String>,
    folder: Option<String>,
    folder_id: Option<String>,
    client_id: Option<String>,
    device_name: Option<String>,
    sync_secs: Option<u64>,
    source_policy: Option<String>,
    conflict_policy: Option<String>,
    skip_final_pull: Option<bool>,
) -> Result<Value, String> {
    if migration_mgr
        .in_progress
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("a sync migration is already in progress".to_owned());
    }
    let _guard = MigrationGuard(&migration_mgr.in_progress);
    let args = SyncSetArgs {
        workspace,
        kind,
        path,
        folder,
        folder_id,
        client_id,
        device_name,
        sync_secs,
        source_policy,
        conflict_policy,
        skip_final_pull,
    };
    let cli_args = cli_bridge::build_sync_set_args(&args, false, true).map_err(|e| e.message)?;
    let bin = resolve_bin()?;
    stop_ws_push_subscription(&app);

    let handle = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let mut emitted_error = false;
        let res =
            cli_bridge::stream_cli_ndjson(&bin, &cli_args, Duration::from_secs(900), None, |ev| {
                if ev.get("event").and_then(Value::as_str) == Some("error") {
                    emitted_error = true;
                }
                let _ = handle.emit("escurel://sync-migration-progress", &ev);
            });
        match res {
            Ok(Some(final_ev)) => Ok(final_ev),
            Ok(None) => Ok(serde_json::json!({ "event": "completed" })),
            Err(err) => {
                if !emitted_error {
                    let _ = handle.emit(
                        "escurel://sync-migration-progress",
                        serde_json::json!({
                            "event": "error",
                            "error": err.message,
                        }),
                    );
                }
                Err(err.message)
            }
        }
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?;

    tray::refresh_tray_from_cli(&app).await;
    let _ = app.emit("escurel://status-updated", ());
    result
}

#[tauri::command]
pub(crate) async fn recover_sync_migration_cmd(
    app: AppHandle,
    migration_mgr: tauri::State<'_, SyncMigrationManager>,
    workspace: Option<String>,
    mode: String,
) -> Result<Value, String> {
    if migration_mgr
        .in_progress
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("a sync migration or recovery is already in progress".to_owned());
    }
    let _guard = MigrationGuard(&migration_mgr.in_progress);
    stop_ws_push_subscription(&app);
    let result = tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_sync_recover(&bin, workspace.as_deref(), &mode).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?;

    tray::refresh_tray_from_cli(&app).await;
    let _ = app.emit("escurel://status-updated", ());
    result
}
