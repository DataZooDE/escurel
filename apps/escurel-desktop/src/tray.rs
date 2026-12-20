//! Native system tray / menu-bar controller for Escurel Desktop.

use std::path::PathBuf;

use tauri::image::Image;
use tauri::menu::{CheckMenuItemBuilder, MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_opener::OpenerExt as _;

use crate::cli_bridge::{
    self, DaemonState, DaemonStatus, ProcessEnv, resolve_workspace_folder,
};

pub const TRAY_ID: &str = "escurel-main-tray";

const ICON_RUNNING: &[u8] = include_bytes!("../icons/tray-running.png");
const ICON_WARNING: &[u8] = include_bytes!("../icons/tray-warning.png");
const ICON_STOPPED: &[u8] = include_bytes!("../icons/tray-stopped.png");

fn pick_tray_icon(status: Option<&DaemonStatus>) -> &'static [u8] {
    match status {
        Some(st) if st.state == DaemonState::Stale || st.sync_conflict_count > 0 => ICON_WARNING,
        Some(st) if st.state == DaemonState::Running => ICON_RUNNING,
        _ => ICON_STOPPED,
    }
}

fn status_label(status: Option<&DaemonStatus>) -> String {
    let Some(st) = status else {
        return "Status: CLI not found".to_owned();
    };
    if !st.initialized {
        return "Status: Setup required".to_owned();
    }
    match st.state {
        DaemonState::Running => {
            let mode = st.retrieval_mode.as_deref().unwrap_or("ready");
            format!("Status: Running ({mode})")
        }
        DaemonState::Stale => "Status: Stale lock".to_owned(),
        DaemonState::Stopped => "Status: Stopped".to_owned(),
    }
}

/// Show and focus the main Escurel Desktop window.
pub fn show_main_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Build the initial tray icon and attach menu / click handlers.
pub fn setup_tray<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let initial_icon = Image::from_bytes(ICON_STOPPED)?;
    let menu = build_menu(app, None, false)?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(initial_icon)
        .tooltip("Escurel Desktop")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        })
        .on_menu_event(|app, event| {
            handle_menu_event(app, event.id().as_ref());
        })
        .build(app)?;

    Ok(())
}

/// Refresh the tray icon dot and menu contents from current daemon status.
pub fn refresh_tray<R: Runtime>(
    app: &AppHandle<R>,
    status: Option<&DaemonStatus>,
    autostart_enabled: bool,
) {
    let Ok(menu) = build_menu(app, status, autostart_enabled) else {
        return;
    };
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_menu(Some(menu));
        if let Ok(icon) = Image::from_bytes(pick_tray_icon(status)) {
            let _ = tray.set_icon(Some(icon));
        }
        let tip = match status {
            Some(st) if st.sync_conflict_count > 0 => format!(
                "Escurel — {} ({} conflict{})",
                status_label(status),
                st.sync_conflict_count,
                if st.sync_conflict_count == 1 { "" } else { "s" }
            ),
            _ => format!("Escurel — {}", status_label(status)),
        };
        let _ = tray.set_tooltip(Some(tip));
    }
}

fn build_menu<R: Runtime>(
    app: &AppHandle<R>,
    status: Option<&DaemonStatus>,
    autostart_enabled: bool,
) -> tauri::Result<tauri::menu::Menu<R>> {
    let mut builder = MenuBuilder::new(app);

    let status_item = MenuItemBuilder::with_id("status", status_label(status))
        .enabled(false)
        .build(app)?;
    builder = builder.item(&status_item);

    if let Some(st) = status
        && st.sync_conflict_count > 0
    {
        let conflict_item = MenuItemBuilder::with_id(
            "conflicts",
            format!(
                "{} sync conflict{}",
                st.sync_conflict_count,
                if st.sync_conflict_count == 1 { "" } else { "s" }
            ),
        )
        .build(app)?;
        builder = builder.item(&conflict_item);
    }

    builder = builder.separator();

    let open_item = MenuItemBuilder::with_id("open", "Open Escurel").build(app)?;
    builder = builder.item(&open_item);

    // Workspace switcher submenu
    let mut ws_sub = SubmenuBuilder::new(app, "Workspaces");
    if let Some(st) = status
        && !st.workspaces.is_empty()
    {
        for ws in &st.workspaces {
            let is_active =
                ws.is_default || st.active_workspace.as_deref() == Some(ws.name.as_str());
            let item = CheckMenuItemBuilder::with_id(format!("ws:{}", ws.name), &ws.name)
                .checked(is_active)
                .build(app)?;
            ws_sub = ws_sub.item(&item);
        }
    } else {
        let none_item = MenuItemBuilder::with_id("ws_none", "No workspaces yet")
            .enabled(false)
            .build(app)?;
        ws_sub = ws_sub.item(&none_item);
    }
    builder = builder.item(&ws_sub.build()?);

    let open_folder_enabled = status
        .and_then(|st| resolve_workspace_folder(st, None))
        .is_some();
    let open_folder_item =
        MenuItemBuilder::with_id("open_folder", "Open Workspace Folder")
            .enabled(open_folder_enabled)
            .build(app)?;
    builder = builder.item(&open_folder_item);

    builder = builder.separator();

    let is_running = status.is_some_and(|st| st.running);
    let is_initialized = status.is_some_and(|st| st.initialized);
    let toggle_label = if is_running {
        "Stop Daemon"
    } else {
        "Start Daemon"
    };
    let toggle_item = MenuItemBuilder::with_id(
        if is_running { "down" } else { "up" },
        toggle_label,
    )
    .enabled(is_initialized)
    .build(app)?;
    builder = builder.item(&toggle_item);

    let doctor_item = MenuItemBuilder::with_id("doctor", "Run Doctor").build(app)?;
    let backup_item = MenuItemBuilder::with_id("backup", "Create Backup")
        .enabled(is_initialized)
        .build(app)?;
    builder = builder.item(&doctor_item).item(&backup_item);

    builder = builder.separator();

    let autostart_item = CheckMenuItemBuilder::with_id("autostart", "Launch at Login")
        .checked(autostart_enabled)
        .build(app)?;
    builder = builder.item(&autostart_item);

    builder = builder.separator();

    let quit_item = MenuItemBuilder::with_id("quit", "Quit Escurel").build(app)?;
    builder = builder.item(&quit_item);

    builder.build()
}

fn current_exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
}

fn handle_menu_event<R: Runtime>(app: &AppHandle<R>, id: &str) {
    match id {
        "open" | "conflicts" => show_main_window(app),
        "quit" => app.exit(0),
        "autostart" => {
            let mgr = app.autolaunch();
            let current = mgr.is_enabled().unwrap_or(false);
            let _ = if current { mgr.disable() } else { mgr.enable() };
            let app_clone = app.clone();
            tauri::async_runtime::spawn(async move {
                refresh_tray_from_cli(&app_clone).await;
                let _ = app_clone.emit("escurel://status-updated", ());
            });
        }
        "open_folder" => {
            let app_clone = app.clone();
            tauri::async_runtime::spawn(async move {
                let exe_dir = current_exe_dir();
                let folder = tauri::async_runtime::spawn_blocking(move || {
                    let bin = cli_bridge::find_escurel_binary(&ProcessEnv, exe_dir.as_deref())?;
                    let status = cli_bridge::run_status(&bin).ok()?;
                    resolve_workspace_folder(&status, None)
                })
                .await
                .ok()
                .flatten();
                if let Some(path) = folder {
                    let _ = app_clone
                        .opener()
                        .open_path(path.to_string_lossy().into_owned(), None::<&str>);
                }
            });
        }
        "up" | "down" | "doctor" | "backup" => {
            let action = id.to_owned();
            let app_clone = app.clone();
            if matches!(id, "doctor" | "backup") {
                show_main_window(app);
            }
            tauri::async_runtime::spawn(async move {
                let exe_dir = current_exe_dir();
                let action_clone = action.clone();
                let res = tauri::async_runtime::spawn_blocking(move || {
                    let bin = cli_bridge::find_escurel_binary(&ProcessEnv, exe_dir.as_deref())
                        .ok_or_else(|| cli_bridge::CliError::new("escurel CLI not found"))?;
                    match action_clone.as_str() {
                        "up" => cli_bridge::run_up(&bin),
                        "down" => cli_bridge::run_down(&bin),
                        "doctor" => cli_bridge::run_doctor(&bin),
                        "backup" => cli_bridge::run_backup(&bin, None),
                        _ => Err(cli_bridge::CliError::new("unknown action")),
                    }
                })
                .await;
                if matches!(action.as_str(), "doctor" | "backup") {
                    let payload = match res {
                        Ok(Ok(data)) => serde_json::json!({
                            "label": format!("escurel {action}"),
                            "data": data,
                        }),
                        Ok(Err(err)) => serde_json::json!({
                            "label": format!("escurel {action} (error)"),
                            "data": err.message,
                        }),
                        Err(join_err) => serde_json::json!({
                            "label": format!("escurel {action} (error)"),
                            "data": format!("background task failed: {join_err}"),
                        }),
                    };
                    let _ = app_clone.emit("escurel://diagnostic", payload);
                }
                refresh_tray_from_cli(&app_clone).await;
                let _ = app_clone.emit("escurel://status-updated", ());
            });
        }
        other if other.starts_with("ws:") => {
            let name = other.trim_start_matches("ws:").to_owned();
            let app_clone = app.clone();
            tauri::async_runtime::spawn(async move {
                let exe_dir = current_exe_dir();
                let _ = tauri::async_runtime::spawn_blocking(move || {
                    let bin = cli_bridge::find_escurel_binary(&ProcessEnv, exe_dir.as_deref())?;
                    cli_bridge::run_workspace_use(&bin, &name).ok()
                })
                .await;
                refresh_tray_from_cli(&app_clone).await;
                let _ = app_clone.emit("escurel://status-updated", ());
            });
        }
        _ => {}
    }
}

/// Query the CLI in a blocking task and update the system tray icon/menu.
pub async fn refresh_tray_from_cli<R: Runtime>(app: &AppHandle<R>) {
    let exe_dir = current_exe_dir();
    let status = tauri::async_runtime::spawn_blocking(move || {
        let bin = cli_bridge::find_escurel_binary(&ProcessEnv, exe_dir.as_deref())?;
        let mut st = cli_bridge::run_status(&bin).ok()?;
        cli_bridge::enrich_status_with_readyz(&mut st);
        Some(st)
    })
    .await
    .ok()
    .flatten();

    let autostart_enabled = app.autolaunch().is_enabled().unwrap_or(false);
    refresh_tray(app, status.as_ref(), autostart_enabled);
}
