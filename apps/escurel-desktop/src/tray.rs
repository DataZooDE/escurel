//! Native system tray / menu-bar controller for Escurel Desktop.

use std::path::PathBuf;

use tauri::image::Image;
use tauri::menu::{CheckMenuItemBuilder, MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_opener::OpenerExt as _;

#[cfg(any(target_os = "macos", test))]
use crate::cli_bridge::TargetOs;
use crate::cli_bridge::{self, DaemonState, DaemonStatus, ProcessEnv, resolve_workspace_folder};
use crate::notifications::{NotificationManager, is_main_window_focused};

pub const TRAY_ID: &str = "escurel-main-tray";

/// Managed cached phone-reachability label rendered in the tray menu (`Phone: …`).
pub struct TrayPhoneStatus(pub std::sync::Mutex<String>);

impl Default for TrayPhoneStatus {
    fn default() -> Self {
        Self(std::sync::Mutex::new("Not connected".to_owned()))
    }
}

pub fn format_phone_menu_label(label: &str) -> String {
    let clean = label.trim();
    if clean.is_empty() {
        "Phone: Not connected".to_owned()
    } else {
        format!("Phone: {clean}")
    }
}

/// Update the cached tray phone status label and refresh the menu immediately.
pub fn set_phone_status_label<R: Runtime>(app: &AppHandle<R>, label: &str) {
    if let Some(state) = app.try_state::<TrayPhoneStatus>()
        && let Ok(mut guard) = state.0.lock()
    {
        if *guard == label {
            return;
        }
        *guard = label.to_owned();
    }
    let app_clone = app.clone();
    tauri::async_runtime::spawn(async move {
        refresh_tray_from_cli(&app_clone).await;
    });
}

const ICON_RUNNING: &[u8] = include_bytes!("../icons/tray-running.png");
const ICON_WARNING: &[u8] = include_bytes!("../icons/tray-warning.png");
const ICON_STOPPED: &[u8] = include_bytes!("../icons/tray-stopped.png");
#[cfg(any(target_os = "macos", test))]
const ICON_TEMPLATE: &[u8] = include_bytes!("../icons/tray-template.png");

fn is_warning_status(status: Option<&DaemonStatus>) -> bool {
    matches!(
        status,
        Some(st) if st.state == DaemonState::Stale || st.sync_conflict_count > 0
    )
}

#[cfg(any(target_os = "macos", test))]
fn tray_icon_spec(os: TargetOs, status: Option<&DaemonStatus>) -> (&'static [u8], bool) {
    match os {
        TargetOs::MacOs => {
            if is_warning_status(status) {
                (ICON_WARNING, false)
            } else {
                (ICON_TEMPLATE, true)
            }
        }
        TargetOs::Linux | TargetOs::Windows => (pick_tray_icon(status), false),
    }
}

fn pick_tray_icon(status: Option<&DaemonStatus>) -> &'static [u8] {
    match status {
        Some(st) if is_warning_status(Some(st)) => ICON_WARNING,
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
            let mode = match st.retrieval_mode.as_deref() {
                Some("hybrid") => "Semantic + keyword search",
                Some("fts_only") => "Offline keyword search",
                Some(other) => other,
                None => "ready",
            };
            format!("Status: Running ({mode})")
        }
        DaemonState::Stale => "Status: Needs restart".to_owned(),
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
    #[cfg(target_os = "macos")]
    let (initial_bytes, initial_template) = tray_icon_spec(TargetOs::current(), None);
    #[cfg(not(target_os = "macos"))]
    let initial_bytes = pick_tray_icon(None);

    let initial_icon = Image::from_bytes(initial_bytes)?;
    let notifications_enabled = app
        .try_state::<NotificationManager>()
        .is_none_or(|m| m.prefs().enabled);
    let menu = build_menu(app, None, false, notifications_enabled)?;

    let builder = TrayIconBuilder::with_id(TRAY_ID)
        .icon(initial_icon)
        .tooltip("Escurel Desktop")
        .menu(&menu)
        .show_menu_on_left_click(false);
    #[cfg(target_os = "macos")]
    let builder = builder.icon_as_template(initial_template);

    builder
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
    notifications_enabled: bool,
) {
    let Ok(menu) = build_menu(app, status, autostart_enabled, notifications_enabled) else {
        return;
    };
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_menu(Some(menu));
        #[cfg(target_os = "macos")]
        {
            let (icon_bytes, is_template) = tray_icon_spec(TargetOs::MacOs, status);
            if let Ok(icon) = Image::from_bytes(icon_bytes) {
                let _ = tray.set_icon(Some(icon));
                let _ = tray.set_icon_as_template(is_template);
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            if let Ok(icon) = Image::from_bytes(pick_tray_icon(status)) {
                let _ = tray.set_icon(Some(icon));
            }
        }
        let mut tip = match status {
            Some(st) if st.sync_conflict_count > 0 => format!(
                "Escurel — {} ({} conflict{})",
                status_label(status),
                st.sync_conflict_count,
                if st.sync_conflict_count == 1 { "" } else { "s" }
            ),
            _ => format!("Escurel — {}", status_label(status)),
        };
        if !notifications_enabled {
            tip.push_str(" (notifications muted)");
        }
        let _ = tray.set_tooltip(Some(tip));
    }
}

fn build_menu<R: Runtime>(
    app: &AppHandle<R>,
    status: Option<&DaemonStatus>,
    autostart_enabled: bool,
    notifications_enabled: bool,
) -> tauri::Result<tauri::menu::Menu<R>> {
    let mut builder = MenuBuilder::new(app);

    let status_item = MenuItemBuilder::with_id("status", status_label(status))
        .enabled(false)
        .build(app)?;
    builder = builder.item(&status_item);

    let phone_label = app
        .try_state::<TrayPhoneStatus>()
        .and_then(|s| s.0.lock().ok().map(|g| g.clone()))
        .unwrap_or_else(|| "Not connected".to_owned());
    let phone_item =
        MenuItemBuilder::with_id("phone_status", format_phone_menu_label(&phone_label))
            .enabled(false)
            .build(app)?;
    builder = builder.item(&phone_item);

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
    let quick_capture_item =
        MenuItemBuilder::with_id("quick_capture", "Quick Capture…").build(app)?;
    builder = builder.item(&open_item).item(&quick_capture_item);

    // Knowledge Base switcher submenu
    let mut ws_sub = SubmenuBuilder::new(app, "Knowledge Bases");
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
        let none_item = MenuItemBuilder::with_id("ws_none", "No knowledge bases yet")
            .enabled(false)
            .build(app)?;
        ws_sub = ws_sub.item(&none_item);
    }
    builder = builder.item(&ws_sub.build()?);

    let open_folder_enabled = status
        .and_then(|st| resolve_workspace_folder(st, None))
        .is_some();
    let open_folder_item = MenuItemBuilder::with_id("open_folder", "Open Knowledge Base Folder")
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
    let toggle_item =
        MenuItemBuilder::with_id(if is_running { "down" } else { "up" }, toggle_label)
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
    let notifications_item = CheckMenuItemBuilder::with_id("notifications", "Notifications")
        .checked(notifications_enabled)
        .build(app)?;
    builder = builder.item(&autostart_item).item(&notifications_item);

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
        "open" => show_main_window(app),
        "quick_capture" => {
            show_main_window(app);
            let _ = app.emit("escurel://open-quick-capture", ());
        }
        "conflicts" => {
            show_main_window(app);
            let _ = app.emit("escurel://navigate", "overview");
        }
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
        "notifications" => {
            let app_clone = app.clone();
            tauri::async_runtime::spawn(async move {
                let cached_dir = app_clone
                    .try_state::<crate::LocalDataDirCache>()
                    .and_then(|c| c.0.lock().ok().and_then(|g| g.clone()));
                if let Ok(data_dir) = crate::resolve_data_dir_from_cache(cached_dir)
                    && let Some(nm) = app_clone.try_state::<NotificationManager>()
                {
                    nm.init_if_needed(&data_dir);
                    if let Ok(updated) = nm.toggle_enabled(&data_dir) {
                        let _ = app_clone.emit("escurel://notification-prefs-updated", &updated);
                    }
                }
                refresh_tray_from_cli(&app_clone).await;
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
            if id == "down"
                && let Some(nm) = app.try_state::<NotificationManager>()
            {
                nm.mark_user_stop();
            }
            if matches!(id, "doctor" | "backup") {
                show_main_window(app);
                let _ = app.emit("escurel://navigate", "health");
            }
            tauri::async_runtime::spawn(async move {
                if action == "down" {
                    crate::pause_gateway_link_for_daemon_stop(&app_clone).await;
                }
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
                if action == "up" && matches!(res, Ok(Ok(_))) {
                    crate::resume_gateway_link_after_daemon_start(&app_clone).await;
                }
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
    let notifications_enabled = if let Some(nm) = app.try_state::<NotificationManager>() {
        if let Some(dd) = status
            .as_ref()
            .and_then(|st| st.data_dir.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|raw| cli_bridge::expand_tilde(raw, &ProcessEnv))
        {
            nm.init_if_needed(&dd);
        }
        nm.handle_daemon_status(app, status.as_ref(), is_main_window_focused(app));
        nm.prefs().enabled
    } else {
        true
    };
    refresh_tray(
        app,
        status.as_ref(),
        autostart_enabled,
        notifications_enabled,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_status(state: DaemonState, conflicts: usize) -> DaemonStatus {
        DaemonStatus {
            state,
            running: state == DaemonState::Running,
            stale_lock: state == DaemonState::Stale,
            listen_url: None,
            pid: None,
            active_workspace: None,
            retrieval_mode: None,
            sync_conflict_count: conflicts,
            sync_conflict_paths: Vec::new(),
            embedding_provider: None,
            version: None,
            config_path: None,
            data_dir: None,
            config_exists: false,
            initialized: true,
            workspaces: Vec::new(),
            runner: None,
        }
    }

    #[test]
    fn tray_icon_spec_uses_template_on_macos_normal_and_clears_on_warning() {
        let running = sample_status(DaemonState::Running, 0);
        let stopped = sample_status(DaemonState::Stopped, 0);
        let stale = sample_status(DaemonState::Stale, 0);
        let conflict = sample_status(DaemonState::Running, 2);

        assert_eq!(
            tray_icon_spec(TargetOs::MacOs, Some(&running)),
            (ICON_TEMPLATE, true)
        );
        assert_eq!(
            tray_icon_spec(TargetOs::MacOs, Some(&stopped)),
            (ICON_TEMPLATE, true)
        );
        assert_eq!(tray_icon_spec(TargetOs::MacOs, None), (ICON_TEMPLATE, true));
        assert_eq!(
            tray_icon_spec(TargetOs::MacOs, Some(&stale)),
            (ICON_WARNING, false)
        );
        assert_eq!(
            tray_icon_spec(TargetOs::MacOs, Some(&conflict)),
            (ICON_WARNING, false)
        );

        // Linux & Windows retain colored dots with template=false.
        assert_eq!(
            tray_icon_spec(TargetOs::Linux, Some(&running)),
            (ICON_RUNNING, false)
        );
        assert_eq!(
            tray_icon_spec(TargetOs::Linux, Some(&stopped)),
            (ICON_STOPPED, false)
        );
        assert_eq!(
            tray_icon_spec(TargetOs::Linux, Some(&conflict)),
            (ICON_WARNING, false)
        );
        assert_eq!(
            tray_icon_spec(TargetOs::Windows, Some(&running)),
            (ICON_RUNNING, false)
        );
        assert_eq!(
            tray_icon_spec(TargetOs::Windows, Some(&stale)),
            (ICON_WARNING, false)
        );

        // Template PNG starts with valid PNG magic signature.
        assert!(ICON_TEMPLATE.starts_with(b"\x89PNG\r\n\x1a\n"));
    }

    #[test]
    fn phone_menu_label_formats_plain_states_without_relay() {
        for lbl in ["Connected", "Connecting…", "Off", "Error: timed out"] {
            let formatted = format_phone_menu_label(lbl);
            assert_eq!(formatted, format!("Phone: {lbl}"));
            assert!(!formatted.to_lowercase().contains("relay"));
        }
        assert_eq!(format_phone_menu_label(""), "Phone: Not connected");
    }
}
