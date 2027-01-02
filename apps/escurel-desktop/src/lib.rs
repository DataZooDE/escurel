#![forbid(unsafe_code)]

pub mod cli_bridge;
pub mod device_keys;
pub mod gateway_client;
pub mod gateway_supervisor;
pub mod http_client;
pub mod outbox;
pub mod profiles;
pub mod proxy_settings;
pub mod read_cache;
pub mod sanitize;
pub mod ws_push;

#[cfg(not(mobile))]
pub mod notifications;
#[cfg(not(mobile))]
pub mod send_to;
#[cfg(not(mobile))]
mod tray;

mod commands;
#[cfg(not(mobile))]
mod gateway_link_supervisor;

pub use commands::outbox::{
    SHARE_STAGING_DIR_NAME, consume_staged_share_file, discard_staged_share_file,
    with_staged_share_file,
};
pub(crate) use commands::{ActiveTargetState, LocalDataDirCache};
#[cfg(not(mobile))]
pub(crate) use commands::{platform_os_name, resolve_data_dir_from_cache};
#[cfg(not(mobile))]
pub(crate) use gateway_link_supervisor::{
    pause_gateway_link_for_daemon_stop, resume_gateway_link_after_daemon_start,
};

#[cfg(not(mobile))]
use std::path::Path;
#[cfg(all(not(mobile), any(target_os = "macos", test)))]
use std::path::PathBuf;

#[cfg(not(mobile))]
use serde_json::Value;
use tauri::Manager as _;
#[cfg(not(mobile))]
use tauri::{Emitter, WindowEvent};
#[cfg(not(mobile))]
use tauri_plugin_autostart::{MacosLauncher, ManagerExt as _};

#[cfg(not(mobile))]
use crate::cli_bridge::{ProcessEnv, TargetOs};
#[cfg(not(mobile))]
use crate::commands::current_exe_dir;
#[cfg(not(mobile))]
use crate::gateway_link_supervisor::{
    desktop_data_dir, query_gateway_status_raw, start_gateway_supervisor, stop_gateway_supervisor,
    update_phone_reachability_state,
};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(not(mobile))]
    {
        let os = TargetOs::current();
        if cli_bridge::should_skip_gui(os, &ProcessEnv) {
            let reason =
                cli_bridge::skip_gui_reason(os, &ProcessEnv).unwrap_or("headless environment");
            eprintln!(
                "escurel-desktop: skipping GUI ({reason}). Run `escurel up` / `escurel status` or `escurel ui` instead."
            );
            return;
        }
    }

    let builder = tauri::Builder::default()
        .manage(LocalDataDirCache::default())
        .manage(ActiveTargetState::default())
        .manage(commands::mobile::PendingPairState::default())
        .manage(commands::WsPushManager::default())
        .plugin(tauri_plugin_opener::init());

    #[cfg(not(mobile))]
    let builder = builder
        .manage(commands::gateway::PendingGatewaySasState::default())
        .manage(gateway_supervisor::GatewaySupervisorState::default())
        .manage(tray::TrayPhoneStatus::default())
        .manage(commands::dialogs::UserPickedPaths::default())
        .manage(commands::send_to::PendingSendToPaths::default())
        .manage(commands::sync::SyncLoginManager::default())
        .manage(commands::sync::SyncMigrationManager::default())
        .manage(notifications::NotificationManager::default())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            tray::show_main_window(app);
            let paths = send_to::extract_launch_file_paths(&args, Some(Path::new(&cwd)));
            if !paths.is_empty() {
                let added = app
                    .state::<commands::send_to::PendingSendToPaths>()
                    .push_all(paths);
                if !added.is_empty() {
                    let _ = app.emit("escurel://send-to-files", added);
                }
            }
        }))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec![]),
        ))
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_background_color(Some(tauri::window::Color(255, 255, 255, 255)));
            }
            let cached_dir_for_prefs = app
                .state::<LocalDataDirCache>()
                .0
                .lock()
                .ok()
                .and_then(|g| g.clone());
            if let Ok(data_dir) = resolve_data_dir_from_cache(cached_dir_for_prefs) {
                app.state::<notifications::NotificationManager>()
                    .init_if_needed(&data_dir);
            }
            tray::setup_tray(app.handle())?;

            let launch_args: Vec<String> = std::env::args().collect();
            let launch_cwd = std::env::current_dir().ok();
            let launch_paths =
                send_to::extract_launch_file_paths(&launch_args, launch_cwd.as_deref());
            if !launch_paths.is_empty() {
                let _ = app
                    .state::<commands::send_to::PendingSendToPaths>()
                    .push_all(launch_paths);
                tray::show_main_window(app.handle());
            }

            // Best-effort background OS "Send to Escurel" registration (respects opt-out marker).
            let cached_dir_for_sendto = app
                .state::<LocalDataDirCache>()
                .0
                .lock()
                .ok()
                .and_then(|g| g.clone());
            std::thread::spawn(move || {
                if let Ok(data_dir) = resolve_data_dir_from_cache(cached_dir_for_sendto)
                    && send_to::should_auto_install_os_sendto(&data_dir)
                    && let Ok(exe) = std::env::current_exe()
                {
                    let _ = send_to::install_os_sendto(&exe);
                }
            });

            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let autostart_enabled = handle.autolaunch().is_enabled().unwrap_or(false);
                let exe_dir = current_exe_dir();
                let (maybe_started, status_data_dir) =
                    tauri::async_runtime::spawn_blocking(move || {
                        let bin = cli_bridge::find_escurel_binary(&ProcessEnv, exe_dir.as_deref())?;
                        let st = cli_bridge::run_status(&bin).ok()?;
                        let dd = st
                            .data_dir
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(|raw| cli_bridge::expand_tilde(raw, &ProcessEnv));
                        if cli_bridge::should_autostart_daemon(Some(&st), autostart_enabled) {
                            let _ = cli_bridge::run_up(&bin);
                            return Some((true, dd));
                        }
                        Some((false, dd))
                    })
                    .await
                    .ok()
                    .flatten()
                    .unwrap_or((false, None));
                if let Some(dd) = status_data_dir
                    && let Ok(mut guard) = handle.state::<LocalDataDirCache>().0.lock()
                {
                    *guard = Some(dd);
                }
                tray::refresh_tray_from_cli(&handle).await;
                if maybe_started {
                    let _ = handle.emit("escurel://status-updated", ());
                }

                // Auto-connect to Cloud Gateway when paired and "Reachable from my phone" is on.
                // If an unmanaged external `gateway/link.pid` is running while reachable == true,
                // cleanly take it over under supervision so crashes auto-recover and toggling OFF stops it!
                let gw_raw = tauri::async_runtime::spawn_blocking(query_gateway_status_raw)
                    .await
                    .ok()
                    .and_then(Result::ok);
                if let Some(st) = gw_raw {
                    let paired = st.get("paired").and_then(Value::as_bool).unwrap_or(false);
                    let cli_running = st
                        .get("link_running")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let reachable = desktop_data_dir(&handle)
                        .map(|d| {
                            gateway_supervisor::ReachabilityPrefs::load(&d).reachable_from_phone
                        })
                        .unwrap_or(true);
                    match gateway_supervisor::plan_startup_reachability(
                        paired,
                        reachable,
                        cli_running,
                    ) {
                        gateway_supervisor::StartupReachabilityAction::NotPaired => {
                            update_phone_reachability_state(
                                &handle,
                                gateway_supervisor::ReachabilityState::NotPaired,
                            );
                        }
                        gateway_supervisor::StartupReachabilityAction::Off => {
                            stop_gateway_supervisor(
                                &handle,
                                gateway_supervisor::ReachabilityState::Off,
                            )
                            .await;
                        }
                        gateway_supervisor::StartupReachabilityAction::StartSupervised {
                            take_over_external,
                        } => {
                            if take_over_external && let Ok(dd) = desktop_data_dir(&handle) {
                                let _ = tauri::async_runtime::spawn_blocking(move || {
                                    gateway_supervisor::stop_external_link_pid(&dd)
                                })
                                .await;
                            }
                            let _ = start_gateway_supervisor(&handle, None);
                        }
                    }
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
            commands::workspace::get_snapshot,
            commands::workspace::mcp_call_cmd,
            commands::remote_gateway::set_remote_gateway_cmd,
            commands::remote_gateway::clear_remote_gateway_cmd,
            commands::remote_gateway::set_active_target_cmd,
            commands::subscribe_push_cmd,
            commands::unsubscribe_push_cmd,
            commands::runner::notify_desktop_cmd,
            commands::runner::get_notification_prefs_cmd,
            commands::runner::set_notification_prefs_cmd,
            commands::runner::run_init_cmd,
            commands::runner::run_up_cmd,
            commands::runner::run_down_cmd,
            commands::runner::start_runner_cmd,
            commands::runner::save_runner_config_cmd,
            commands::runner::stop_runner_cmd,
            commands::workspace::run_workspace_use_cmd,
            commands::workspace::run_workspace_add_cmd,
            commands::workspace::run_ingest_cmd,
            commands::workspace::save_api_key_and_set_embedding_cmd,
            commands::dialogs::pick_folder_cmd,
            commands::dialogs::pick_files_cmd,
            commands::dialogs::pick_key_file_cmd,
            commands::dialogs::pick_ca_bundle_file_cmd,
            commands::workspace::get_proxy_settings_cmd,
            commands::workspace::save_proxy_settings_cmd,
            commands::workspace::clear_proxy_password_cmd,
            commands::workspace::test_proxy_connection_cmd,
            commands::dialogs::pick_backup_archive_cmd,
            commands::workspace::run_restore_cmd,
            commands::workspace::run_uninstall_dry_run_cmd,
            commands::runner::get_runtime_details_cmd,
            commands::runner::read_log_tail_cmd,
            commands::dialogs::reveal_path_cmd,
            commands::workspace::check_update_cmd,
            commands::runner::run_doctor_cmd,
            commands::workspace::run_backup_cmd,
            commands::workspace::run_connect_cmd,
            commands::workspace::set_autostart_cmd,
            commands::sync::get_sync_status_cmd,
            commands::sync::trigger_sync_now_cmd,
            commands::sync::sync_login_start_cmd,
            commands::sync::sync_login_cancel_cmd,
            commands::sync::preview_sync_migration_cmd,
            commands::sync::migrate_sync_cmd,
            commands::sync::recover_sync_migration_cmd,
            commands::workspace::open_external_url_cmd,
            commands::mobile::platform_info_cmd,
            commands::outbox::outbox_enqueue_text_cmd,
            commands::outbox::outbox_enqueue_file_cmd,
            commands::outbox::outbox_enqueue_staged_file_cmd,
            commands::outbox::outbox_discard_staged_file_cmd,
            commands::outbox::outbox_list_cmd,
            commands::outbox::outbox_flush_cmd,
            commands::mobile::mobile_status_cmd,
            commands::mobile::mobile_pair_cmd,
            commands::mobile::mobile_unpair_cmd,
            commands::mobile::preview_pair_uri_cmd,
            commands::mobile::cancel_pending_pair_cmd,
            commands::mobile::poll_pair_status_cmd,
            commands::gateway::gateway_status_cmd,
            commands::gateway::gateway_set_reachable_cmd,
            commands::gateway::gateway_set_workspaces_cmd,
            commands::gateway::gateway_pair_start_cmd,
            commands::gateway::gateway_pair_confirm_cmd,
            commands::gateway::gateway_pair_cancel_cmd,
            commands::gateway::gateway_unpair_cmd,
            commands::remote_gateway::gateway_oauth_start_cmd,
            commands::sync_delta::sync_delta_cached_cmd,
            commands::mobile::pair_from_uri_cmd,
            commands::send_to::take_pending_send_to_cmd,
            commands::send_to::inspect_local_paths_cmd,
            commands::send_to::execute_send_to_cmd,
            commands::send_to::os_sendto_status_cmd,
            commands::send_to::set_os_sendto_cmd,
        ]);

    #[cfg(mobile)]
    let builder = builder
        .plugin(tauri_plugin_barcode_scanner::init())
        .setup(|app| {
            // On Android, `app.path().app_data_dir()` maps to `context.dataDir`
            // while `ShareIntentHandler.kt` writes to `context.filesDir` (`<dataDir>/files`).
            if let Ok(base_dir) = app.path().app_data_dir() {
                let data_dir = if cfg!(target_os = "android") {
                    base_dir.join("files")
                } else {
                    base_dir
                };
                let _ = std::fs::create_dir_all(&data_dir);
                gateway_client::set_debug_ca_data_dir(data_dir.clone());
                if let Ok(mut guard) = app.state::<LocalDataDirCache>().0.lock() {
                    *guard = Some(data_dir.clone());
                }
                let profiles = cli_bridge::load_remote_gateways(&data_dir).unwrap_or_default();
                if let Some(first) = profiles.first()
                    && let Ok(mut t_guard) = app.state::<ActiveTargetState>().0.lock()
                {
                    *t_guard = format!("remote:{}", first.name);
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::workspace::get_snapshot,
            commands::workspace::mcp_call_cmd,
            commands::remote_gateway::set_remote_gateway_cmd,
            commands::remote_gateway::clear_remote_gateway_cmd,
            commands::remote_gateway::set_active_target_cmd,
            commands::subscribe_push_cmd,
            commands::unsubscribe_push_cmd,
            commands::workspace::open_external_url_cmd,
            commands::mobile::platform_info_cmd,
            commands::outbox::outbox_enqueue_text_cmd,
            commands::outbox::outbox_enqueue_file_cmd,
            commands::outbox::outbox_enqueue_staged_file_cmd,
            commands::outbox::outbox_discard_staged_file_cmd,
            commands::outbox::outbox_list_cmd,
            commands::outbox::outbox_flush_cmd,
            commands::mobile::preview_pair_uri_cmd,
            commands::mobile::cancel_pending_pair_cmd,
            commands::mobile::poll_pair_status_cmd,
            commands::remote_gateway::gateway_oauth_start_cmd,
            commands::sync_delta::sync_delta_cached_cmd,
            commands::mobile::set_android_system_proxy_cmd,
            commands::mobile::pair_from_uri_cmd,
        ]);

    builder
        .build(tauri::generate_context!())
        .unwrap_or_else(|err| {
            eprintln!("escurel-desktop: failed to start Tauri runtime: {err}");
            std::process::exit(1);
        })
        .run(|app_handle, event| {
            #[cfg(not(mobile))]
            if matches!(event, tauri::RunEvent::Exit) {
                app_handle
                    .state::<gateway_supervisor::GatewaySupervisorState>()
                    .stop_and_kill();
            }
            #[cfg(all(not(mobile), target_os = "macos"))]
            match event {
                tauri::RunEvent::Reopen {
                    has_visible_windows,
                    ..
                } if !has_visible_windows => {
                    tray::show_main_window(app_handle);
                }
                tauri::RunEvent::Opened { urls } => {
                    let url_strings: Vec<String> =
                        urls.into_iter().map(|u| u.to_string()).collect();
                    let (pair_uris, paths) = extract_opened_pairing_and_file_urls(&url_strings);
                    if let Some(first_pair) = pair_uris.into_iter().next() {
                        tray::show_main_window(app_handle);
                        let _ = app_handle.emit("escurel://pair-uri", first_pair);
                    }
                    if !paths.is_empty() {
                        tray::show_main_window(app_handle);
                        let added = app_handle
                            .state::<commands::send_to::PendingSendToPaths>()
                            .push_all(paths);
                        if !added.is_empty() {
                            let _ = app_handle.emit("escurel://send-to-files", added);
                        }
                    }
                }
                _ => {}
            }
            #[cfg(any(mobile, not(target_os = "macos")))]
            let _ = (app_handle, event);
        });
}

#[cfg(all(not(mobile), any(target_os = "macos", test)))]
fn extract_opened_pairing_and_file_urls(urls: &[String]) -> (Vec<String>, Vec<PathBuf>) {
    let mut pair_uris = Vec::new();
    let mut other_urls = Vec::new();
    for raw in urls {
        if datazoo_link_core::looks_like_pairing_link(raw) {
            pair_uris.push(raw.clone());
        } else {
            other_urls.push(raw.clone());
        }
    }
    let paths = send_to::extract_file_paths_from_urls(&other_urls);
    (pair_uris, paths)
}

#[cfg(test)]
mod tests {
    #[cfg(not(mobile))]
    #[test]
    fn opened_urls_intercepts_v3_and_legacy_pairing_links_before_send_to() {
        let v3 = "https://gateway.escurel.io/pair#v=3&purpose=escurel.node&id=p1&c=SECRET_OPEN&k=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAQ&exp=4102444800";
        let (pairs, paths) = super::extract_opened_pairing_and_file_urls(&[
            v3.to_owned(),
            "https://gateway.escurel.io/docs".to_owned(),
        ]);
        assert_eq!(pairs, vec![v3.to_owned()]);
        assert!(paths.is_empty());
    }

    fn extract_generate_handler_blocks(src: &str) -> Vec<Vec<String>> {
        let marker = "tauri::generate_handler![";
        let mut blocks = Vec::new();
        let mut rest = src;
        while let Some(idx) = rest.find(marker) {
            let after = &rest[idx + marker.len()..];
            let end = after
                .find(']')
                .expect("matching ] for tauri::generate_handler![");
            let body = &after[..end];
            let mut entries = Vec::new();
            for line in body.lines() {
                let without_comment = line.split("//").next().unwrap_or("");
                for item in without_comment.split(',') {
                    let name = item.trim();
                    if !name.is_empty() {
                        entries.push(name.to_owned());
                    }
                }
            }
            blocks.push(entries);
            rest = &after[end + 1..];
        }
        blocks
    }

    fn handler_command_name(entry: &str) -> &str {
        entry.rsplit("::").next().unwrap_or(entry)
    }

    #[test]
    fn generate_handler_has_no_duplicates_and_excludes_removed_commands() {
        let src = include_str!("lib.rs");
        let prod_src = src
            .split("\n#[cfg(test)]\nmod tests")
            .next()
            .expect("prod source before mod tests");
        let blocks = extract_generate_handler_blocks(prod_src);
        assert_eq!(
            blocks.len(),
            2,
            "expected desktop and mobile generate_handler! blocks"
        );

        const REMOVED_COMMANDS: &[&str] = &[
            "federate_search_cmd",
            "federate_inbox_cmd",
            "start_live_poll_cmd",
            "stop_live_poll_cmd",
            "gateway_link_start_cmd",
            "gateway_link_stop_cmd",
            "gateway_offline_drop_send_cmd",
            "gateway_drop_receipts_cmd",
            "gateway_export_sender_key_cmd",
            "gateway_import_drop_key_cmd",
            "get_push_state_cmd",
            "list_remote_gateways_cmd",
            "run_embedding_set_cmd",
            "open_workspace_folder_cmd",
        ];

        for (block_idx, entries) in blocks.iter().enumerate() {
            let mut seen_paths = std::collections::HashSet::new();
            let mut seen_names = std::collections::HashSet::new();
            for entry in entries {
                let cmd_name = handler_command_name(entry);
                assert!(
                    seen_paths.insert(entry.as_str()),
                    "duplicate handler path `{entry}` in generate_handler! block #{block_idx}"
                );
                assert!(
                    seen_names.insert(cmd_name),
                    "duplicate command `{cmd_name}` (`{entry}`) in generate_handler! block #{block_idx}"
                );
                assert!(
                    !REMOVED_COMMANDS.contains(&cmd_name),
                    "removed zero-caller/vulnerable command `{cmd_name}` (`{entry}`) still registered in block #{block_idx}"
                );
            }
        }

        // Desktop block (0) must NOT register Android-only set_android_system_proxy_cmd;
        // mobile block (1) must register it once.
        assert!(
            !blocks[0]
                .iter()
                .any(|e| handler_command_name(e) == "set_android_system_proxy_cmd"),
            "set_android_system_proxy_cmd must not be registered on desktop"
        );
        assert_eq!(
            blocks[1]
                .iter()
                .filter(|e| handler_command_name(e) == "set_android_system_proxy_cmd")
                .count(),
            1,
            "set_android_system_proxy_cmd must be registered exactly once on mobile"
        );
        assert!(
            !prod_src.contains("mod federation;"),
            "dead federation module must be removed"
        );
        assert!(
            !prod_src.contains("struct LivePollState"),
            "dead LivePollState subsystem must be removed"
        );
    }
}
