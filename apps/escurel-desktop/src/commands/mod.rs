//! Shared Tauri command state, push-subscription wiring, and platform helpers.
//!
//! Submodules under `commands/` depend only on this module (plus crate-root
//! library modules), keeping the command hierarchy strictly acyclic.

#[cfg(not(mobile))]
pub(crate) mod dialogs;
#[cfg(not(mobile))]
pub(crate) mod gateway;
pub(crate) mod mobile;
pub(crate) mod outbox;
pub(crate) mod remote_gateway;
#[cfg(not(mobile))]
pub(crate) mod runner;
#[cfg(not(mobile))]
pub(crate) mod send_to;
#[cfg(not(mobile))]
pub(crate) mod sync;
pub(crate) mod sync_delta;
pub(crate) mod workspace;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager as _};

use crate::cli_bridge::{self, EnvLookup as _, ProcessEnv, TargetOs};
use crate::ws_push::{
    self, BackoffConfig, GenerationPushSink, PushEventPayload, PushSink, PushStatePayload,
};

#[derive(Default)]
pub(crate) struct LocalDataDirCache(pub(crate) std::sync::Mutex<Option<PathBuf>>);

pub(crate) struct ActiveTargetState(pub(crate) std::sync::Mutex<String>);

impl Default for ActiveTargetState {
    fn default() -> Self {
        Self(std::sync::Mutex::new("local".to_owned()))
    }
}

pub(crate) fn generate_preview_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

pub(crate) fn platform_os_name() -> &'static str {
    if cfg!(target_os = "android") {
        "android"
    } else if cfg!(target_os = "ios") {
        "ios"
    } else {
        match TargetOs::current() {
            TargetOs::MacOs => "macos",
            TargetOs::Windows => "windows",
            TargetOs::Linux => "linux",
        }
    }
}

pub(crate) fn resolve_data_dir_from_cache(cached_dir: Option<PathBuf>) -> Result<PathBuf, String> {
    cached_dir
        .or_else(|| cli_bridge::default_data_dir_for(TargetOs::current(), &ProcessEnv))
        .ok_or_else(|| "cannot resolve OS app data directory".to_owned())
}

pub(crate) fn local_token_override_path() -> Option<PathBuf> {
    ProcessEnv
        .get_env("ESCUREL_LOCAL_TOKEN_FILE")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .map(|raw| cli_bridge::expand_tilde(&raw, &ProcessEnv))
}

#[cfg(not(mobile))]
pub(crate) const IS_MOBILE_PLATFORM: bool = cfg!(any(target_os = "android", target_os = "ios"));

#[cfg(test)]
const DESKTOP_ONLY_COMMANDS: &[&str] = &[
    "run_init_cmd",
    "run_up_cmd",
    "run_down_cmd",
    "start_runner_cmd",
    "save_runner_config_cmd",
    "stop_runner_cmd",
    "run_workspace_use_cmd",
    "run_workspace_add_cmd",
    "run_ingest_cmd",
    "save_api_key_and_set_embedding_cmd",
    "get_proxy_settings_cmd",
    "save_proxy_settings_cmd",
    "clear_proxy_password_cmd",
    "test_proxy_connection_cmd",
    "run_restore_cmd",
    "run_uninstall_dry_run_cmd",
    "get_runtime_details_cmd",
    "read_log_tail_cmd",
    "reveal_path_cmd",
    "check_update_cmd",
    "run_doctor_cmd",
    "run_backup_cmd",
    "run_connect_cmd",
    "set_autostart_cmd",
    "os_sendto_status_cmd",
    "set_os_sendto_cmd",
    "mobile_status_cmd",
    "mobile_pair_cmd",
    "mobile_unpair_cmd",
];

#[cfg(any(not(mobile), test))]
pub(crate) fn ensure_desktop_command_allowed(command: &str, is_mobile: bool) -> Result<(), String> {
    if is_mobile {
        return Err(format!("Unavailable on mobile: {command}"));
    }
    Ok(())
}

#[cfg(not(mobile))]
pub(crate) fn require_desktop_command(command: &str) -> Result<(), String> {
    ensure_desktop_command_allowed(command, IS_MOBILE_PLATFORM)
}

#[cfg(not(mobile))]
pub(crate) fn current_exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
}

#[cfg(not(mobile))]
pub(crate) fn resolve_home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .or_else(|| std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()))
        .map(PathBuf::from)
}

#[cfg(not(mobile))]
pub(crate) fn resolve_bin() -> Result<PathBuf, String> {
    cli_bridge::find_escurel_binary(&ProcessEnv, current_exe_dir().as_deref()).ok_or_else(|| {
        "escurel CLI binary not found (set ESCUREL_BIN or install escurel)".to_owned()
    })
}

struct WsPushEntry {
    target_id: String,
    workspace: Option<String>,
    shutdown_tx: tokio::sync::watch::Sender<bool>,
    connected: Arc<AtomicBool>,
}

#[derive(Default)]
pub(crate) struct WsPushManager {
    active_generation: Arc<AtomicU64>,
    current: std::sync::Mutex<Option<WsPushEntry>>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct PushSubscriptionStatus {
    pub(crate) subscribed: bool,
    pub(crate) connected: bool,
    pub(crate) workspace: Option<String>,
}

struct TauriPushSink {
    app: AppHandle,
}

impl PushSink for TauriPushSink {
    fn on_state(&self, state: PushStatePayload) {
        #[cfg(not(mobile))]
        if state.connected
            && let Some(nm) = self
                .app
                .try_state::<crate::notifications::NotificationManager>()
        {
            nm.on_ws_connected();
        }
        let _ = self.app.emit("escurel://push-state", &state);
    }

    fn on_event(&self, event: PushEventPayload) {
        let is_sync = event.label_skill.as_deref() == Some("escurel:sync");
        #[cfg(not(mobile))]
        if let Some(nm) = self
            .app
            .try_state::<crate::notifications::NotificationManager>()
        {
            let focused = crate::notifications::is_main_window_focused(&self.app);
            nm.handle_push_event(&self.app, &event, focused);
        }
        let _ = self.app.emit("escurel://push-event", &event);
        if is_sync {
            let _ = self.app.emit("escurel://sync-updated", &event);
        }
    }
}

pub(crate) fn start_ws_push_subscription(
    app: &AppHandle,
    workspace: Option<String>,
    force_restart: bool,
) -> Result<PushSubscriptionStatus, String> {
    let normalized_ws = ws_push::normalize_workspace_name(workspace.as_deref())?;
    let target_id = app
        .state::<ActiveTargetState>()
        .0
        .lock()
        .ok()
        .map(|g| g.clone())
        .unwrap_or_else(|| "local".to_owned());

    let mgr = app.state::<WsPushManager>();
    let mut guard = mgr
        .current
        .lock()
        .map_err(|_| "push subscription state lock poisoned".to_owned())?;

    if !force_restart
        && let Some(existing) = guard.as_ref()
        && existing.target_id == target_id
        && existing.workspace == normalized_ws
    {
        return Ok(PushSubscriptionStatus {
            subscribed: true,
            connected: existing.connected.load(Ordering::SeqCst),
            workspace: existing.workspace.clone(),
        });
    }

    let next_gen = mgr.active_generation.fetch_add(1, Ordering::SeqCst) + 1;
    let active_generation = Arc::clone(&mgr.active_generation);

    if let Some(prev) = guard.take() {
        prev.connected.store(false, Ordering::SeqCst);
        let _ = prev.shutdown_tx.send(true);
    }

    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let connected = Arc::new(AtomicBool::new(false));
    let connected_for_status = Arc::clone(&connected);
    *guard = Some(WsPushEntry {
        target_id: target_id.clone(),
        workspace: normalized_ws.clone(),
        shutdown_tx,
        connected: Arc::clone(&connected),
    });
    drop(guard);

    let handle = app.clone();
    let resolve_handle = app.clone();
    let resolve_ws = normalized_ws.clone();
    let cleanup_handle = app.clone();
    let cleanup_gen = next_gen;
    let sink = Arc::new(GenerationPushSink::new(
        TauriPushSink { app: handle },
        next_gen,
        Arc::clone(&active_generation),
        connected,
    ));

    tauri::async_runtime::spawn(async move {
        ws_push::run_push_loop(
            move || {
                let cached_dir = resolve_handle
                    .state::<LocalDataDirCache>()
                    .0
                    .lock()
                    .ok()
                    .and_then(|g| g.clone());
                let data_dir = resolve_data_dir_from_cache(cached_dir)?;
                let profiles = cli_bridge::load_remote_gateways(&data_dir).unwrap_or_default();
                let target = cli_bridge::resolve_gateway_target(&target_id, &profiles)?;
                let token_override = local_token_override_path();
                ws_push::resolve_ws_connection(
                    &data_dir,
                    token_override.as_deref(),
                    &target,
                    resolve_ws.as_deref(),
                )
            },
            sink,
            BackoffConfig::default(),
            shutdown_rx,
        )
        .await;
        // Clear stale subscription entry if this generation is still active when the loop exits.
        if active_generation.load(Ordering::SeqCst) == cleanup_gen
            && let Ok(mut g) = cleanup_handle.state::<WsPushManager>().current.lock()
        {
            *g = None;
        }
    });

    Ok(PushSubscriptionStatus {
        subscribed: true,
        connected: connected_for_status.load(Ordering::SeqCst),
        workspace: normalized_ws,
    })
}

pub(crate) fn stop_ws_push_subscription(app: &AppHandle) -> bool {
    let mgr = app.state::<WsPushManager>();
    let prev = {
        let Ok(mut guard) = mgr.current.lock() else {
            return false;
        };
        let entry = guard.take();
        if entry.is_some() {
            mgr.active_generation.fetch_add(1, Ordering::SeqCst);
        }
        entry
    };
    if let Some(prev) = prev {
        let was_connected = prev.connected.swap(false, Ordering::SeqCst);
        let _ = prev.shutdown_tx.send(true);
        if was_connected {
            let _ = app.emit(
                "escurel://push-state",
                PushStatePayload {
                    connected: false,
                    workspace: prev.workspace,
                },
            );
        }
        return true;
    }
    false
}

#[tauri::command]
pub(crate) fn subscribe_push_cmd(
    app: AppHandle,
    workspace: Option<String>,
) -> Result<PushSubscriptionStatus, String> {
    start_ws_push_subscription(&app, workspace, false)
}

#[tauri::command]
pub(crate) fn unsubscribe_push_cmd(app: AppHandle) -> Result<bool, String> {
    Ok(stop_ws_push_subscription(&app))
}

#[cfg(test)]
mod tests {
    #[test]
    fn desktop_only_commands_are_rejected_on_mobile() {
        for cmd in super::DESKTOP_ONLY_COMMANDS {
            let err = super::ensure_desktop_command_allowed(cmd, true)
                .expect_err("desktop-only command must be rejected on mobile");
            assert_eq!(err, format!("Unavailable on mobile: {cmd}"));
            assert!(
                super::ensure_desktop_command_allowed(cmd, false).is_ok(),
                "desktop-only command {cmd} must stay allowed on desktop"
            );
        }
    }
}
