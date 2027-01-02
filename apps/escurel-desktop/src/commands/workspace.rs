//! Workspace CRUD, snapshot, MCP call proxy, settings/proxy, embedding,
//! backup/restore, client connection, update, and autostart commands.

#[cfg(not(mobile))]
use std::path::PathBuf;
#[cfg(not(mobile))]
use std::str::FromStr as _;

use serde::Serialize;
use serde_json::Value;
use tauri::AppHandle;
#[cfg(not(mobile))]
use tauri::Manager as _;
#[cfg(not(mobile))]
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_opener::OpenerExt as _;

#[cfg(not(mobile))]
use super::dialogs::UserPickedPaths;
use super::{
    ActiveTargetState, LocalDataDirCache, local_token_override_path, platform_os_name,
    resolve_data_dir_from_cache,
};
#[cfg(not(mobile))]
use super::{
    IS_MOBILE_PLATFORM, current_exe_dir, ensure_desktop_command_allowed, require_desktop_command,
    resolve_bin, resolve_home_dir,
};
#[cfg(mobile)]
use crate::cli_bridge::GatewayTarget;
use crate::cli_bridge::{
    self, DaemonStatus, DetectedClient, DetectedEnvKey, DetectedHarness, DetectedSyncFolder,
    MaintenanceLockStatus, McpCallError, RemoteGatewayMetadata, RemoteGatewayProfile,
    WorkspaceContentCounts, WorkspaceSyncHealth,
};
#[cfg(not(mobile))]
use crate::cli_bridge::{
    ClientTarget, EmbeddingChange, EnvLookup as _, FileSnapshot, ProcessEnv, TargetOs,
    UpdateCheckResult,
};
#[cfg(not(mobile))]
use crate::{notifications, proxy_settings, tray};

#[derive(Debug, Clone, Serialize)]
pub(crate) struct AppSnapshot {
    app_version: String,
    platform_os: String,
    binary_path: Option<String>,
    status: Option<DaemonStatus>,
    detected_folders: Vec<DetectedSyncFolder>,
    detected_clients: Vec<DetectedClient>,
    detected_env_keys: Vec<DetectedEnvKey>,
    detected_harnesses: Vec<DetectedHarness>,
    content_counts: WorkspaceContentCounts,
    data_dir: Option<String>,
    default_root: Option<String>,
    autostart_enabled: bool,
    remote_gateways: Vec<RemoteGatewayMetadata>,
    active_target: String,
    sync_health: Option<WorkspaceSyncHealth>,
    maintenance_lock: Option<MaintenanceLockStatus>,
    pending_migration: Option<Value>,
    error: Option<String>,
}

#[cfg(mobile)]
#[tauri::command]
pub(crate) async fn get_snapshot(
    data_dir_cache: tauri::State<'_, LocalDataDirCache>,
    target_state: tauri::State<'_, ActiveTargetState>,
) -> Result<AppSnapshot, String> {
    let cached_dir = data_dir_cache.0.lock().ok().and_then(|g| g.clone());
    let current_target = target_state
        .0
        .lock()
        .ok()
        .map(|g| g.clone())
        .unwrap_or_else(|| "local".to_owned());

    let snap = tauri::async_runtime::spawn_blocking(move || {
        let data_dir_path = resolve_data_dir_from_cache(cached_dir).ok();
        let (remote_gateways, active_target) = match data_dir_path.as_deref() {
            Some(dd) => {
                let profiles = cli_bridge::load_remote_gateways(dd).unwrap_or_default();
                let active = if current_target != "local"
                    && cli_bridge::resolve_gateway_target(&current_target, &profiles).is_ok()
                {
                    current_target
                } else if let Some(first) = profiles.first() {
                    format!("remote:{}", first.name)
                } else {
                    "local".to_owned()
                };
                let meta = profiles
                    .iter()
                    .map(RemoteGatewayProfile::to_metadata)
                    .collect();
                (meta, active)
            }
            None => (Vec::new(), "local".to_owned()),
        };

        AppSnapshot {
            app_version: cli_bridge::CURRENT_VERSION.to_owned(),
            platform_os: platform_os_name().to_owned(),
            binary_path: None,
            status: None,
            detected_folders: Vec::new(),
            detected_clients: Vec::new(),
            detected_env_keys: Vec::new(),
            detected_harnesses: Vec::new(),
            content_counts: WorkspaceContentCounts::default(),
            data_dir: data_dir_path.map(|p| p.to_string_lossy().into_owned()),
            default_root: None,
            autostart_enabled: false,
            remote_gateways,
            active_target,
            sync_health: None,
            maintenance_lock: None,
            pending_migration: None,
            error: None,
        }
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?;

    if let Ok(mut t_guard) = target_state.0.lock()
        && *t_guard != snap.active_target
    {
        *t_guard = snap.active_target.clone();
    }

    Ok(snap)
}

#[cfg(not(mobile))]
#[tauri::command]
pub(crate) async fn get_snapshot(
    app: AppHandle,
    data_dir_cache: tauri::State<'_, LocalDataDirCache>,
    target_state: tauri::State<'_, ActiveTargetState>,
) -> Result<AppSnapshot, String> {
    let autostart_enabled = app.autolaunch().is_enabled().unwrap_or(false);
    let exe_dir = current_exe_dir();
    let current_target = target_state
        .0
        .lock()
        .ok()
        .map(|g| g.clone())
        .unwrap_or_else(|| "local".to_owned());

    let snap = tauri::async_runtime::spawn_blocking(move || {
        let os = TargetOs::current();
        let default_root =
            cli_bridge::default_escurel_root(&ProcessEnv).map(|p| p.to_string_lossy().into_owned());
        let fallback_data_dir = cli_bridge::default_data_dir_for(os, &ProcessEnv)
            .map(|p| p.to_string_lossy().into_owned());
        let home_dir = resolve_home_dir();
        let detected_folders = home_dir
            .as_deref()
            .map(cli_bridge::detect_sync_folders)
            .unwrap_or_default();
        let detected_clients = home_dir
            .as_deref()
            .map(|home| cli_bridge::detect_ai_clients_for(os, &ProcessEnv, home))
            .unwrap_or_default();
        let detected_env_keys = cli_bridge::detect_provider_env_keys(&ProcessEnv);

        let load_remote_meta = |dd: Option<&str>| -> (Vec<RemoteGatewayMetadata>, String) {
            let Some(dd_path) = dd
                .filter(|s| !s.trim().is_empty())
                .map(|s| cli_bridge::expand_tilde(s, &ProcessEnv))
            else {
                return (Vec::new(), "local".to_owned());
            };
            let profiles = cli_bridge::load_remote_gateways(&dd_path).unwrap_or_default();
            let active = if cli_bridge::resolve_gateway_target(&current_target, &profiles).is_ok() {
                current_target.clone()
            } else {
                "local".to_owned()
            };
            let meta = profiles
                .iter()
                .map(RemoteGatewayProfile::to_metadata)
                .collect();
            (meta, active)
        };

        let Some(bin) = cli_bridge::find_escurel_binary(&ProcessEnv, exe_dir.as_deref()) else {
            let (remote_gateways, active_target) = load_remote_meta(fallback_data_dir.as_deref());
            let maintenance_lock = fallback_data_dir
                .as_deref()
                .map(|dd| cli_bridge::expand_tilde(dd, &ProcessEnv))
                .and_then(|dd| cli_bridge::inspect_maintenance_lock(&dd));
            return AppSnapshot {
                app_version: cli_bridge::CURRENT_VERSION.to_owned(),
                platform_os: platform_os_name().to_owned(),
                binary_path: None,
                status: None,
                detected_folders,
                detected_clients,
                detected_env_keys,
                detected_harnesses: Vec::new(),
                content_counts: WorkspaceContentCounts::default(),
                data_dir: fallback_data_dir,
                default_root,
                autostart_enabled,
                remote_gateways,
                active_target,
                sync_health: None,
                maintenance_lock,
                pending_migration: None,
                error: Some(
                    "escurel CLI binary not found. Set ESCUREL_BIN or install escurel first."
                        .to_owned(),
                ),
            };
        };

        let (mut status, error) = match cli_bridge::run_status(&bin) {
            Ok(mut st) => {
                cli_bridge::enrich_status_with_readyz(&mut st);
                (Some(st), None)
            }
            Err(e) => (None, Some(e.message)),
        };

        let mut detected_harnesses = status
            .as_ref()
            .and_then(|st| st.runner.as_ref())
            .filter(|r| !r.detected_harnesses.is_empty())
            .map(|r| r.detected_harnesses.clone())
            .unwrap_or_else(|| cli_bridge::run_runner_detect(&bin).unwrap_or_default());
        let echo_bin = cli_bridge::find_echo_harness_binary(&ProcessEnv, exe_dir.as_deref());
        cli_bridge::ensure_echo_harness_detected(
            &mut detected_harnesses,
            status.as_ref().and_then(|st| st.runner.as_ref()),
            echo_bin.as_deref(),
        );

        if let Some(st) = status.as_mut()
            && !detected_harnesses.is_empty()
        {
            if let Some(runner) = st.runner.as_mut() {
                if runner.detected_harnesses.is_empty() {
                    runner.detected_harnesses = detected_harnesses.clone();
                } else {
                    cli_bridge::ensure_echo_harness_detected(
                        &mut runner.detected_harnesses,
                        None,
                        echo_bin.as_deref(),
                    );
                }
            } else {
                st.runner = Some(cli_bridge::RunnerStatus {
                    detected_harnesses: detected_harnesses.clone(),
                    ..Default::default()
                });
            }
        }

        let content_counts = status
            .as_ref()
            .and_then(|st| cli_bridge::resolve_workspace_folder(st, None))
            .map(|dir| cli_bridge::count_workspace_content(&dir))
            .unwrap_or_default();
        let data_dir = status
            .as_ref()
            .and_then(|st| st.data_dir.clone())
            .filter(|s| !s.trim().is_empty())
            .or(fallback_data_dir);
        let data_dir_path = data_dir
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|s| cli_bridge::expand_tilde(s, &ProcessEnv));
        let maintenance_lock = data_dir_path
            .as_deref()
            .and_then(cli_bridge::inspect_maintenance_lock)
            .or_else(|| {
                status
                    .as_ref()
                    .and_then(cli_bridge::maintenance_lock_from_status)
            });
        if let (Some(st), Some(dd)) = (status.as_mut(), data_dir_path.as_deref()) {
            for ws in &mut st.workspaces {
                if ws.pending_migration.is_none() {
                    ws.pending_migration =
                        cli_bridge::inspect_pending_migration_journal(dd, &ws.name);
                }
            }
        }
        let active_ws_summary = status.as_ref().and_then(|st| {
            let target = st.active_workspace.as_deref();
            target
                .and_then(|name| st.workspaces.iter().find(|w| w.name == name))
                .or_else(|| st.workspaces.iter().find(|w| w.is_default))
                .or_else(|| st.workspaces.first())
        });
        let sync_health = active_ws_summary.and_then(|w| w.sync_health.clone());
        let pending_migration = active_ws_summary
            .and_then(|w| w.pending_migration.clone())
            .or_else(|| {
                status.as_ref().and_then(|st| {
                    st.workspaces
                        .iter()
                        .find_map(|w| w.pending_migration.clone())
                })
            });
        let (remote_gateways, active_target) = load_remote_meta(data_dir.as_deref());

        AppSnapshot {
            app_version: cli_bridge::CURRENT_VERSION.to_owned(),
            platform_os: platform_os_name().to_owned(),
            binary_path: Some(bin.to_string_lossy().into_owned()),
            status,
            detected_folders,
            detected_clients,
            detected_env_keys,
            detected_harnesses,
            content_counts,
            data_dir,
            default_root,
            autostart_enabled,
            remote_gateways,
            active_target,
            sync_health,
            maintenance_lock,
            pending_migration,
            error,
        }
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?;

    if let Some(ref dd) = snap.data_dir
        && let Ok(mut guard) = data_dir_cache.0.lock()
    {
        *guard = Some(cli_bridge::expand_tilde(dd, &ProcessEnv));
    }
    if let Ok(mut t_guard) = target_state.0.lock()
        && *t_guard != snap.active_target
    {
        *t_guard = snap.active_target.clone();
    }

    let notifications_enabled = {
        let nm = app.state::<notifications::NotificationManager>();
        if let Some(ref dd) = snap.data_dir {
            nm.init_if_needed(&cli_bridge::expand_tilde(dd, &ProcessEnv));
        }
        nm.handle_daemon_status(
            &app,
            snap.status.as_ref(),
            notifications::is_main_window_focused(&app),
        );
        nm.prefs().enabled
    };
    tray::refresh_tray(
        &app,
        snap.status.as_ref(),
        snap.autostart_enabled,
        notifications_enabled,
    );
    Ok(snap)
}

#[tauri::command]
pub(crate) async fn mcp_call_cmd(
    data_dir_cache: tauri::State<'_, LocalDataDirCache>,
    target_state: tauri::State<'_, ActiveTargetState>,
    workspace: Option<String>,
    method: String,
    params: Option<Value>,
) -> Result<Value, McpCallError> {
    let cached_dir = data_dir_cache.0.lock().ok().and_then(|g| g.clone());
    let target_id = target_state
        .0
        .lock()
        .ok()
        .map(|g| g.clone())
        .unwrap_or_else(|| "local".to_owned());
    tauri::async_runtime::spawn_blocking(move || {
        let data_dir = resolve_data_dir_from_cache(cached_dir)?;
        let token_override = local_token_override_path();
        let profiles = cli_bridge::load_remote_gateways(&data_dir).unwrap_or_default();
        let target = cli_bridge::resolve_gateway_target(&target_id, &profiles)?;
        #[cfg(mobile)]
        if matches!(target, GatewayTarget::Local) {
            return Err(McpCallError::from(
                "No desktop or Cloud Gateway connected yet. Tap Pair & Settings to pair or sign in."
                    .to_owned(),
            ));
        }
        cli_bridge::call_mcp_for_target(
            &data_dir,
            token_override.as_deref(),
            &target,
            workspace.as_deref(),
            &method,
            params,
        )
    })
    .await
    .map_err(|e| McpCallError::from(format!("background task failed: {e}")))?
}

#[tauri::command]
pub(crate) async fn open_external_url_cmd(app: AppHandle, url: String) -> Result<(), String> {
    let validated = cli_bridge::validate_https_verification_url(&url)?;
    app.opener()
        .open_url(validated, None::<&str>)
        .map_err(|e| format!("failed to open verification URL: {e}"))
}

#[cfg(not(mobile))]
#[tauri::command]
pub(crate) fn get_proxy_settings_cmd() -> Result<proxy_settings::ProxySettingsView, String> {
    require_desktop_command("get_proxy_settings_cmd")?;
    proxy_settings::get_proxy_settings()
}

#[cfg(not(mobile))]
#[tauri::command]
pub(crate) fn save_proxy_settings_cmd(
    input: proxy_settings::ProxySettingsInput,
) -> Result<proxy_settings::ProxySettingsView, String> {
    require_desktop_command("save_proxy_settings_cmd")?;
    proxy_settings::save_proxy_settings(input)
}

#[cfg(not(mobile))]
#[tauri::command]
pub(crate) fn clear_proxy_password_cmd() -> Result<proxy_settings::ProxySettingsView, String> {
    require_desktop_command("clear_proxy_password_cmd")?;
    proxy_settings::clear_proxy_password()
}

#[cfg(not(mobile))]
#[tauri::command]
pub(crate) async fn test_proxy_connection_cmd(
    input: Option<proxy_settings::ProxySettingsInput>,
) -> proxy_settings::ProxyTestResult {
    if let Err(msg) =
        ensure_desktop_command_allowed("test_proxy_connection_cmd", IS_MOBILE_PLATFORM)
    {
        return proxy_settings::ProxyTestResult {
            ok: false,
            status: "unavailable",
            headline: msg.clone(),
            detail: msg,
            source_label: "Mobile".to_owned(),
            endpoint: None,
            latency_ms: 0,
        };
    }
    proxy_settings::test_proxy_connection(input, None).await
}

#[cfg(not(mobile))]
#[tauri::command]
pub(crate) async fn run_workspace_use_cmd(name: String) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_workspace_use(&bin, &name).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[cfg(not(mobile))]
#[tauri::command]
pub(crate) async fn run_workspace_add_cmd(
    name: String,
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
        cli_bridge::run_workspace_add(&bin, &name, &pack, sync_path.as_deref())
            .map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[cfg(not(mobile))]
#[tauri::command]
pub(crate) async fn run_ingest_cmd(paths: Vec<String>) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        let expanded: Vec<PathBuf> = paths
            .iter()
            .map(String::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| cli_bridge::expand_tilde(s, &ProcessEnv))
            .collect();
        cli_bridge::run_ingest(&bin, &expanded).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[cfg(not(mobile))]
#[tauri::command]
pub(crate) async fn save_api_key_and_set_embedding_cmd(
    provider: String,
    model: Option<String>,
    api_key: Option<String>,
    api_key_file: Option<String>,
    use_env_var: Option<String>,
    restart_daemon: bool,
) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        let status = cli_bridge::run_status(&bin).ok();
        let was_running = status.as_ref().is_some_and(|st| st.running);

        let mut sync_dirs: Vec<PathBuf> = status
            .as_ref()
            .map(|st| {
                st.workspaces
                    .iter()
                    .filter_map(|ws| {
                        ws.sync_path
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(|raw| cli_bridge::expand_tilde(raw, &ProcessEnv))
                    })
                    .collect()
            })
            .unwrap_or_default();
        if let Some(default_root) = cli_bridge::default_escurel_root(&ProcessEnv)
            && !sync_dirs.iter().any(|p| p == &default_root)
        {
            sync_dirs.push(default_root);
        }

        let resolve_data_dir = || -> Result<PathBuf, String> {
            status
                .as_ref()
                .and_then(|st| st.data_dir.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|raw| cli_bridge::expand_tilde(raw, &ProcessEnv))
                .or_else(|| cli_bridge::default_data_dir_for(TargetOs::current(), &ProcessEnv))
                .ok_or_else(|| "cannot resolve OS app data directory for secret storage".to_owned())
        };

        let trimmed_key = api_key.as_deref().map(str::trim).filter(|s| !s.is_empty());
        let trimmed_file = api_key_file
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let trimmed_env = use_env_var
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let provider_key_path = resolve_data_dir()
            .map(|dir| cli_bridge::provider_api_key_path(&dir, &provider))
            .ok();
        let key_snapshot = match provider_key_path.as_deref() {
            Some(path) if trimmed_key.is_some() || trimmed_env.is_some() => {
                Some(FileSnapshot::capture(path).map_err(|e| e.message)?)
            }
            _ => None,
        };
        let config_path = status
            .as_ref()
            .and_then(|st| st.config_path.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|raw| cli_bridge::expand_tilde(raw, &ProcessEnv))
            .map_or_else(|| resolve_data_dir().map(|dir| dir.join("config.toml")), Ok)?;

        let (key_path, saved_key_file, imported_env_var) = if let Some(secret) = trimmed_key {
            let data_dir = resolve_data_dir()?;
            let saved =
                cli_bridge::save_provider_api_key_file(&data_dir, &provider, secret, &sync_dirs)
                    .map_err(|e| e.message)?;
            (Some(saved.clone()), Some(saved), None)
        } else if let Some(raw_file) = trimmed_file {
            (
                Some(cli_bridge::expand_tilde(raw_file, &ProcessEnv)),
                None,
                None,
            )
        } else if let Some(env_var) = trimmed_env {
            if !cli_bridge::is_allowed_provider_env_var(&provider, env_var) {
                return Err(format!(
                    "environment variable '{env_var}' is not allowed for provider '{provider}'"
                ));
            }
            let secret = ProcessEnv
                .get_env(env_var)
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| format!("environment variable '{env_var}' is unset or empty"))?;
            let data_dir = resolve_data_dir()?;
            let saved =
                cli_bridge::save_provider_api_key_file(&data_dir, &provider, &secret, &sync_dirs)
                    .map_err(|e| e.message)?;
            (Some(saved.clone()), Some(saved), Some(env_var.to_owned()))
        } else {
            (None, None, None)
        };

        let mut res = cli_bridge::apply_embedding_change(
            &EmbeddingChange {
                bin: &bin,
                provider: &provider,
                model: model.as_deref(),
                api_key_file: key_path.as_deref(),
                config_path: &config_path,
                was_running,
                restart_daemon,
            },
            key_snapshot.into_iter().collect(),
        )
        .map_err(|e| e.message)?;

        if let Some(obj) = res.as_object_mut() {
            if let Some(saved) = saved_key_file {
                obj.insert(
                    "saved_key_file".to_owned(),
                    Value::String(saved.to_string_lossy().into_owned()),
                );
            }
            if let Some(env_var) = imported_env_var {
                obj.insert("imported_env_var".to_owned(), Value::String(env_var));
            }
        }
        Ok(res)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[cfg(not(mobile))]
#[tauri::command]
pub(crate) async fn run_restore_cmd(
    archive_path: String,
    workspace: Option<String>,
    force: bool,
) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let trimmed = archive_path.trim();
        if trimmed.is_empty() {
            return Err("backup archive path is empty".to_owned());
        }
        let bin = resolve_bin()?;
        let expanded = cli_bridge::expand_tilde(trimmed, &ProcessEnv);
        cli_bridge::run_restore(&bin, &expanded, workspace.as_deref(), force).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[cfg(not(mobile))]
#[tauri::command]
pub(crate) async fn run_uninstall_dry_run_cmd() -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_uninstall_dry_run(&bin).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[cfg(not(mobile))]
#[tauri::command]
pub(crate) async fn check_update_cmd() -> Result<UpdateCheckResult, String> {
    tauri::async_runtime::spawn_blocking(move || cli_bridge::check_latest_release_version(None))
        .await
        .map_err(|e| format!("background task failed: {e}"))
}

#[cfg(not(mobile))]
#[tauri::command]
pub(crate) async fn run_backup_cmd(
    app: AppHandle,
    workspace: Option<String>,
) -> Result<Value, String> {
    let res = tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_backup(&bin, workspace.as_deref()).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))??;
    if let Some(archive) = res.get("archive").and_then(Value::as_str) {
        app.state::<UserPickedPaths>()
            .remember(cli_bridge::expand_tilde(archive, &ProcessEnv));
    }
    Ok(res)
}

#[cfg(not(mobile))]
#[tauri::command]
pub(crate) async fn run_connect_cmd(client: String) -> Result<Value, String> {
    let target = ClientTarget::from_str(&client).map_err(|e| e.message)?;
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_connect(&bin, target).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[cfg(not(mobile))]
#[tauri::command]
pub(crate) async fn set_autostart_cmd(app: AppHandle, enabled: bool) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mgr = app.autolaunch();
        if enabled {
            mgr.enable().map_err(|e| format!("enable autostart: {e}"))?;
        } else {
            mgr.disable()
                .map_err(|e| format!("disable autostart: {e}"))?;
        }
        mgr.is_enabled()
            .map_err(|e| format!("query autostart: {e}"))
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}
