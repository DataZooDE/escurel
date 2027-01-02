//! Desktop daemon lifecycle (`init`/`up`/`down`), runner control, runtime diagnostics/logs,
//! doctor checks, and desktop notification preference commands.

use serde_json::Value;
use tauri::{AppHandle, Emitter as _, Manager as _};

use crate::cli_bridge::{self, LogTailResponse, ProcessEnv, RuntimeDetails};
use crate::gateway_link_supervisor::{
    pause_gateway_link_for_daemon_stop, resume_gateway_link_after_daemon_start,
};
use crate::{notifications, tray};

use super::{
    LocalDataDirCache, current_exe_dir, local_token_override_path, resolve_bin,
    resolve_data_dir_from_cache, stop_ws_push_subscription,
};

#[tauri::command]
pub(crate) async fn run_init_cmd(
    workspace: String,
    pack: String,
    sync_dir: Option<String>,
) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        let sync_path = sync_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| cli_bridge::expand_tilde(s, &ProcessEnv));
        cli_bridge::run_init(&bin, &workspace, &pack, sync_path.as_deref()).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[tauri::command]
pub(crate) async fn run_up_cmd(app: AppHandle) -> Result<Value, String> {
    let res = tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_up(&bin).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))??;
    resume_gateway_link_after_daemon_start(&app).await;
    Ok(res)
}

#[tauri::command]
pub(crate) async fn run_down_cmd(app: AppHandle) -> Result<Value, String> {
    if let Some(nm) = app.try_state::<notifications::NotificationManager>() {
        nm.mark_user_stop();
    }
    stop_ws_push_subscription(&app);
    pause_gateway_link_for_daemon_stop(&app).await;
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_down(&bin).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[tauri::command]
pub(crate) async fn notify_desktop_cmd(
    app: AppHandle,
    title: String,
    body: String,
) -> Result<(), String> {
    if let Some(nm) = app.try_state::<notifications::NotificationManager>() {
        nm.notify_runner_fallback(&app, &title, &body);
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn get_notification_prefs_cmd(
    app: AppHandle,
    data_dir_cache: tauri::State<'_, LocalDataDirCache>,
) -> Result<notifications::NotificationPrefs, String> {
    let cached_dir = data_dir_cache.0.lock().ok().and_then(|g| g.clone());
    let data_dir = resolve_data_dir_from_cache(cached_dir)?;
    let nm = app.state::<notifications::NotificationManager>();
    nm.init_if_needed(&data_dir);
    Ok(nm.prefs())
}

#[tauri::command]
pub(crate) async fn set_notification_prefs_cmd(
    app: AppHandle,
    data_dir_cache: tauri::State<'_, LocalDataDirCache>,
    prefs: notifications::NotificationPrefs,
) -> Result<notifications::NotificationPrefs, String> {
    let cached_dir = data_dir_cache.0.lock().ok().and_then(|g| g.clone());
    let data_dir = resolve_data_dir_from_cache(cached_dir)?;
    let nm = app.state::<notifications::NotificationManager>();
    let saved = nm.set_prefs(&data_dir, prefs)?;
    let _ = app.emit("escurel://notification-prefs-updated", &saved);
    let app_clone = app.clone();
    tauri::async_runtime::spawn(async move {
        tray::refresh_tray_from_cli(&app_clone).await;
    });
    Ok(saved)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn start_runner_cmd(
    workspace: Option<String>,
    harness: Option<String>,
    allowed: Option<Vec<String>>,
    name: Option<String>,
    model: Option<String>,
    thinking: Option<String>,
    labels: Option<Vec<String>>,
    exclusive: Option<bool>,
    allowed_models: Option<Vec<String>>,
) -> Result<Value, String> {
    let exe_dir = current_exe_dir();
    let profile = cli_bridge::RunnerProfileArgs {
        name,
        harness,
        allowed,
        model,
        thinking,
        labels,
        exclusive,
        allowed_models,
    };
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        let runner_bin = cli_bridge::find_runner_binary(&ProcessEnv, exe_dir.as_deref());
        cli_bridge::run_runner_start_with_profile(
            &bin,
            runner_bin.as_deref(),
            workspace.as_deref(),
            &profile,
        )
        .map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn save_runner_config_cmd(
    name: Option<String>,
    harness: Option<String>,
    allowed: Option<Vec<String>>,
    model: Option<String>,
    thinking: Option<String>,
    labels: Option<Vec<String>>,
    exclusive: Option<bool>,
    allowed_models: Option<Vec<String>>,
) -> Result<Value, String> {
    let profile = cli_bridge::RunnerProfileArgs {
        name,
        harness,
        allowed,
        model,
        thinking,
        labels,
        exclusive,
        allowed_models,
    };
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_runner_config(&bin, &profile).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[tauri::command]
pub(crate) async fn stop_runner_cmd(force: Option<bool>) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_runner_stop(&bin, force.unwrap_or(false)).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[tauri::command]
pub(crate) async fn get_runtime_details_cmd(
    data_dir_cache: tauri::State<'_, LocalDataDirCache>,
    workspace: Option<String>,
) -> Result<RuntimeDetails, String> {
    if let Some(ws) = workspace
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        cli_bridge::validate_workspace_name(ws)?;
    }
    let cached_dir = data_dir_cache.0.lock().ok().and_then(|g| g.clone());
    let exe_dir = current_exe_dir();
    tauri::async_runtime::spawn_blocking(move || {
        let cli_bin = cli_bridge::find_escurel_binary(&ProcessEnv, exe_dir.as_deref());
        let server_bin = cli_bridge::find_server_binary(&ProcessEnv, exe_dir.as_deref());
        let runner_bin = cli_bridge::find_runner_binary(&ProcessEnv, exe_dir.as_deref());
        let status = cli_bin.as_deref().and_then(|bin| {
            let mut st = cli_bridge::run_status(bin).ok()?;
            cli_bridge::enrich_status_with_readyz(&mut st);
            Some(st)
        });
        let data_dir = status
            .as_ref()
            .and_then(|st| st.data_dir.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|raw| cli_bridge::expand_tilde(raw, &ProcessEnv))
            .or_else(|| resolve_data_dir_from_cache(cached_dir).ok())
            .ok_or_else(|| "cannot resolve OS app data directory".to_owned())?;
        let mut details = cli_bridge::collect_runtime_details(
            &data_dir,
            status.as_ref(),
            workspace.as_deref(),
            server_bin.as_deref(),
            runner_bin.as_deref(),
        );
        let server_running = details.processes.first().is_some_and(|p| p.running);
        if server_running {
            let token_override = local_token_override_path();
            let mut errors = Vec::new();
            match cli_bridge::call_local_mcp(
                &data_dir,
                token_override.as_deref(),
                details.workspace.as_deref(),
                "tools/list",
                None,
            ) {
                Ok(val) => {
                    if let Some(arr) = val.get("tools").and_then(Value::as_array) {
                        details.mcp_tools = arr.clone();
                    }
                }
                Err(err) => errors.push(format!("tools/list: {err}")),
            }
            match cli_bridge::call_local_mcp(
                &data_dir,
                token_override.as_deref(),
                details.workspace.as_deref(),
                "resources/list",
                None,
            ) {
                Ok(val) => {
                    if let Some(arr) = val.get("resources").and_then(Value::as_array) {
                        details.mcp_resources = arr.clone();
                    }
                }
                Err(err) => errors.push(format!("resources/list: {err}")),
            }
            if !errors.is_empty() {
                details.mcp_error = Some(errors.join(" · "));
            }
        }
        Ok(details)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[tauri::command]
pub(crate) async fn read_log_tail_cmd(
    data_dir_cache: tauri::State<'_, LocalDataDirCache>,
    kind: String,
    max_lines: Option<usize>,
) -> Result<LogTailResponse, String> {
    let cached_dir = data_dir_cache.0.lock().ok().and_then(|g| g.clone());
    tauri::async_runtime::spawn_blocking(move || {
        let data_dir = resolve_data_dir_from_cache(cached_dir)?;
        let token_override = local_token_override_path();
        cli_bridge::read_plain_log_tail(&data_dir, token_override.as_deref(), &kind, max_lines)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[tauri::command]
pub(crate) async fn run_doctor_cmd() -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_doctor(&bin).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}
