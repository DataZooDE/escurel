#![forbid(unsafe_code)]
// Hide console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod tray;

use std::path::PathBuf;
use std::str::FromStr as _;

use escurel_desktop_lib::cli_bridge::{
    self, ClientTarget, DaemonStatus, DetectedSyncFolder, ProcessEnv, TargetOs, UpdateCheckResult,
};
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt as _};
use tauri_plugin_opener::OpenerExt as _;

#[derive(Debug, Clone, Serialize)]
struct AppSnapshot {
    app_version: String,
    platform_os: String,
    binary_path: Option<String>,
    status: Option<DaemonStatus>,
    detected_folders: Vec<DetectedSyncFolder>,
    default_root: Option<String>,
    autostart_enabled: bool,
    error: Option<String>,
}

fn platform_os_name() -> &'static str {
    match TargetOs::current() {
        TargetOs::MacOs => "macos",
        TargetOs::Windows => "windows",
        TargetOs::Linux => "linux",
    }
}

fn current_exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
}

fn resolve_home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .or_else(|| std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()))
        .map(PathBuf::from)
}

fn resolve_bin() -> Result<PathBuf, String> {
    cli_bridge::find_escurel_binary(&ProcessEnv, current_exe_dir().as_deref())
        .ok_or_else(|| "escurel CLI binary not found (set ESCUREL_BIN or install escurel)".to_owned())
}

#[tauri::command]
async fn get_snapshot(app: AppHandle) -> Result<AppSnapshot, String> {
    let autostart_enabled = app.autolaunch().is_enabled().unwrap_or(false);
    let exe_dir = current_exe_dir();

    let snap = tauri::async_runtime::spawn_blocking(move || {
        let default_root = cli_bridge::default_escurel_root(&ProcessEnv)
            .map(|p| p.to_string_lossy().into_owned());
        let detected_folders = resolve_home_dir()
            .map(|home| cli_bridge::detect_sync_folders(&home))
            .unwrap_or_default();

        let Some(bin) = cli_bridge::find_escurel_binary(&ProcessEnv, exe_dir.as_deref()) else {
            return AppSnapshot {
                app_version: cli_bridge::CURRENT_VERSION.to_owned(),
                platform_os: platform_os_name().to_owned(),
                binary_path: None,
                status: None,
                detected_folders,
                default_root,
                autostart_enabled,
                error: Some(
                    "escurel CLI binary not found. Set ESCUREL_BIN or install escurel first."
                        .to_owned(),
                ),
            };
        };

        let (status, error) = match cli_bridge::run_status(&bin) {
            Ok(mut st) => {
                cli_bridge::enrich_status_with_readyz(&mut st);
                (Some(st), None)
            }
            Err(e) => (None, Some(e.message)),
        };

        AppSnapshot {
            app_version: cli_bridge::CURRENT_VERSION.to_owned(),
            platform_os: platform_os_name().to_owned(),
            binary_path: Some(bin.to_string_lossy().into_owned()),
            status,
            detected_folders,
            default_root,
            autostart_enabled,
            error,
        }
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?;

    tray::refresh_tray(&app, snap.status.as_ref(), snap.autostart_enabled);
    Ok(snap)
}

#[tauri::command]
async fn run_init_cmd(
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
        cli_bridge::run_init(&bin, &workspace, &pack, sync_path.as_deref())
            .map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[tauri::command]
async fn run_up_cmd() -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_up(&bin).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[tauri::command]
async fn run_down_cmd() -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_down(&bin).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[tauri::command]
async fn run_workspace_use_cmd(name: String) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_workspace_use(&bin, &name).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[tauri::command]
async fn run_workspace_add_cmd(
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

#[tauri::command]
async fn run_ingest_cmd(paths: Vec<String>) -> Result<Value, String> {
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

#[tauri::command]
async fn run_embedding_set_cmd(
    provider: String,
    model: Option<String>,
) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_embedding_set(&bin, &provider, model.as_deref())
            .map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[tauri::command]
async fn check_update_cmd() -> Result<UpdateCheckResult, String> {
    tauri::async_runtime::spawn_blocking(move || cli_bridge::check_latest_release_version(None))
        .await
        .map_err(|e| format!("background task failed: {e}"))
}

#[tauri::command]
async fn run_doctor_cmd() -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_doctor(&bin).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[tauri::command]
async fn run_backup_cmd(workspace: Option<String>) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_backup(&bin, workspace.as_deref()).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[tauri::command]
async fn run_connect_cmd(client: String) -> Result<Value, String> {
    let target = ClientTarget::from_str(&client).map_err(|e| e.message)?;
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_connect(&bin, target).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[tauri::command]
fn open_workspace_folder_cmd(app: AppHandle, path: String) -> Result<(), String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("workspace folder path is empty".to_owned());
    }
    let expanded = cli_bridge::expand_tilde(trimmed, &ProcessEnv);
    app.opener()
        .open_path(expanded.to_string_lossy().into_owned(), None::<&str>)
        .map_err(|e| format!("failed to open folder: {e}"))
}

#[tauri::command]
fn set_autostart_cmd(app: AppHandle, enabled: bool) -> Result<bool, String> {
    let mgr = app.autolaunch();
    if enabled {
        mgr.enable().map_err(|e| format!("enable autostart: {e}"))?;
    } else {
        mgr.disable()
            .map_err(|e| format!("disable autostart: {e}"))?;
    }
    mgr.is_enabled()
        .map_err(|e| format!("query autostart: {e}"))
}

fn main() {
    let os = TargetOs::current();
    if cli_bridge::should_skip_gui(os, &ProcessEnv) {
        let reason = cli_bridge::skip_gui_reason(os, &ProcessEnv).unwrap_or("headless environment");
        eprintln!(
            "escurel-desktop: skipping GUI ({reason}). Run `escurel up` / `escurel status` or `escurel ui` instead."
        );
        return;
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::show_main_window(app);
        }))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec![]),
        ))
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            tray::setup_tray(app.handle())?;
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let autostart_enabled = handle.autolaunch().is_enabled().unwrap_or(false);
                let exe_dir = current_exe_dir();
                let maybe_started = tauri::async_runtime::spawn_blocking(move || {
                    let bin = cli_bridge::find_escurel_binary(&ProcessEnv, exe_dir.as_deref())?;
                    let st = cli_bridge::run_status(&bin).ok()?;
                    if cli_bridge::should_autostart_daemon(Some(&st), autostart_enabled) {
                        let _ = cli_bridge::run_up(&bin);
                        return Some(true);
                    }
                    Some(false)
                })
                .await
                .ok()
                .flatten()
                .unwrap_or(false);
                tray::refresh_tray_from_cli(&handle).await;
                if maybe_started {
                    let _ = handle.emit("escurel://status-updated", ());
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
                let _ = window.emit("escurel://minimized-to-tray", ());
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            run_init_cmd,
            run_up_cmd,
            run_down_cmd,
            run_workspace_use_cmd,
            run_workspace_add_cmd,
            run_ingest_cmd,
            run_embedding_set_cmd,
            check_update_cmd,
            run_doctor_cmd,
            run_backup_cmd,
            run_connect_cmd,
            open_workspace_folder_cmd,
            set_autostart_cmd,
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|err| {
            eprintln!("escurel-desktop: failed to start Tauri runtime: {err}");
            std::process::exit(1);
        });
}
