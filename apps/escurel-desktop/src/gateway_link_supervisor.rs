//! Desktop Cloud Gateway relay link supervisor (`escurel gateway link`).
//!
//! Manages the supervised background `escurel gateway link` child process,
//! tray/UI reachability state emissions, and daemon stop/start pause/resume hooks.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager as _};

use crate::cli_bridge::{self, ProcessEnv};
use crate::commands::{LocalDataDirCache, current_exe_dir, resolve_data_dir_from_cache};
use crate::{gateway_supervisor, tray};

const GATEWAY_STATUS_CHANGED_EVENT: &str = "escurel://gateway-status-changed";

pub(crate) fn gateway_cli_bin() -> Result<PathBuf, String> {
    cli_bridge::find_escurel_binary(&ProcessEnv, current_exe_dir().as_deref()).ok_or_else(|| {
        "Escurel CLI binary not found. Install escurel CLI alongside Escurel Desktop.".to_owned()
    })
}

pub(crate) fn new_hidden_cli_command(bin: &Path) -> std::process::Command {
    let mut cmd = std::process::Command::new(bin);
    cli_bridge::configure_no_window(&mut cmd);
    cmd
}

pub(crate) fn emit_gateway_status_changed<R: tauri::Runtime>(app: &AppHandle<R>, payload: Value) {
    let _ = app.emit(GATEWAY_STATUS_CHANGED_EVENT, payload);
}

pub(crate) fn desktop_data_dir<R: tauri::Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    let cached_dir = app
        .state::<LocalDataDirCache>()
        .0
        .lock()
        .ok()
        .and_then(|g| g.clone());
    resolve_data_dir_from_cache(cached_dir)
}

pub(crate) fn update_phone_reachability_state<R: tauri::Runtime>(
    app: &AppHandle<R>,
    state: gateway_supervisor::ReachabilityState,
) {
    app.state::<gateway_supervisor::GatewaySupervisorState>()
        .set_state(state.clone());
    let tray_label = gateway_supervisor::format_tray_phone_label(&state);
    tray::set_phone_status_label(app, &tray_label);
    let err_msg = match &state {
        gateway_supervisor::ReachabilityState::Error { reason } => Some(reason.clone()),
        _ => None,
    };
    emit_gateway_status_changed(
        app,
        serde_json::json!({
            "event": "reachability_changed",
            "ok": state.is_connected(),
            "reachability_state": state,
            "reachability_label": state.label(),
            "reachability_error": err_msg,
        }),
    );
}

pub(crate) fn query_gateway_status_raw() -> Result<Value, String> {
    let bin = gateway_cli_bin()?;
    let out = new_hidden_cli_command(&bin)
        .args(["gateway", "status", "--json"])
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("failed to run escurel gateway status: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
    }
    serde_json::from_slice(&out.stdout).map_err(|e| format!("invalid gateway status JSON: {e}"))
}

pub(crate) fn enrich_gateway_status(app: &AppHandle, mut val: Value) -> Value {
    let paired = val.get("paired").and_then(Value::as_bool).unwrap_or(false);
    let cli_link_running = val
        .get("link_running")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let reachable_from_phone = desktop_data_dir(app)
        .map(|d| gateway_supervisor::ReachabilityPrefs::load(&d).reachable_from_phone)
        .unwrap_or(true);
    let mut state = app
        .state::<gateway_supervisor::GatewaySupervisorState>()
        .snapshot();
    if !paired {
        state = gateway_supervisor::ReachabilityState::NotPaired;
    } else if !reachable_from_phone && !cli_link_running {
        state = gateway_supervisor::ReachabilityState::Off;
    } else if matches!(state, gateway_supervisor::ReachabilityState::NotPaired) {
        state = if cli_link_running {
            gateway_supervisor::ReachabilityState::Connected
        } else {
            gateway_supervisor::ReachabilityState::Connecting { attempt: 1 }
        };
    } else if cli_link_running && matches!(state, gateway_supervisor::ReachabilityState::Off) {
        state = gateway_supervisor::ReachabilityState::Connected;
    }
    let err_msg = match &state {
        gateway_supervisor::ReachabilityState::Error { reason } => Some(reason.clone()),
        _ => None,
    };
    if let Some(obj) = val.as_object_mut() {
        obj.insert(
            "reachable_from_phone".to_owned(),
            Value::Bool(reachable_from_phone),
        );
        obj.insert(
            "reachability_state".to_owned(),
            serde_json::to_value(&state).unwrap_or(Value::Null),
        );
        obj.insert(
            "reachability_label".to_owned(),
            Value::String(state.label()),
        );
        obj.insert(
            "reachability_error".to_owned(),
            err_msg.map(Value::String).unwrap_or(Value::Null),
        );
        obj.insert(
            "link_running".to_owned(),
            Value::Bool(cli_link_running || state.is_connected()),
        );
    }
    val
}

pub(crate) async fn stop_gateway_supervisor<R: tauri::Runtime>(
    app: &AppHandle<R>,
    next_state: gateway_supervisor::ReachabilityState,
) {
    app.state::<gateway_supervisor::GatewaySupervisorState>()
        .stop_and_kill();
    if let Ok(data_dir) = desktop_data_dir(app) {
        let _ = tauri::async_runtime::spawn_blocking(move || {
            gateway_supervisor::stop_external_link_pid(&data_dir)
        })
        .await;
    }
    update_phone_reachability_state(app, next_state);
}

/// Pause the Cloud Gateway relay link while the local daemon is stopped (without modifying
/// persisted `ReachabilityPrefs`), so mobile clients get `503 NODE_OFFLINE` and seamlessly fall
/// back to encrypted offline drops instead of hitting a live link with a dead local server.
pub(crate) async fn pause_gateway_link_for_daemon_stop<R: tauri::Runtime>(app: &AppHandle<R>) {
    let prev = app
        .state::<gateway_supervisor::GatewaySupervisorState>()
        .snapshot();
    let next = if matches!(prev, gateway_supervisor::ReachabilityState::NotPaired) {
        gateway_supervisor::ReachabilityState::NotPaired
    } else {
        gateway_supervisor::ReachabilityState::Off
    };
    stop_gateway_supervisor(app, next).await;
}

/// Resume the supervised Cloud Gateway relay link after the local daemon starts back up,
/// whenever the computer is paired and `"Reachable from my phone"` is enabled.
pub(crate) async fn resume_gateway_link_after_daemon_start<R: tauri::Runtime>(app: &AppHandle<R>) {
    let gw_raw = tauri::async_runtime::spawn_blocking(query_gateway_status_raw)
        .await
        .ok()
        .and_then(Result::ok);
    let Some(st) = gw_raw else {
        return;
    };
    let paired = st.get("paired").and_then(Value::as_bool).unwrap_or(false);
    let reachable = desktop_data_dir(app)
        .map(|d| gateway_supervisor::ReachabilityPrefs::load(&d).reachable_from_phone)
        .unwrap_or(true);
    if gateway_supervisor::should_run_link(paired, reachable) {
        let _ = start_gateway_supervisor(app, None);
    }
}

pub(crate) fn start_gateway_supervisor<R: tauri::Runtime>(
    app: &AppHandle<R>,
    ca_bundle: Option<String>,
) -> Result<(), String> {
    let bin = gateway_cli_bin()?;
    let sup = app.state::<gateway_supervisor::GatewaySupervisorState>();
    let my_gen = sup.generation.fetch_add(1, Ordering::SeqCst) + 1;
    sup.stop_flag.store(false, Ordering::SeqCst);
    if let Ok(mut guard) = sup.child.lock()
        && let Some(mut prev) = guard.take()
    {
        let _ = prev.kill();
        let _ = prev.wait();
    }

    let stop_flag = Arc::clone(&sup.stop_flag);
    let generation = Arc::clone(&sup.generation);
    let child_slot = Arc::clone(&sup.child);
    let app_loop = app.clone();
    let data_dir_for_takeover = desktop_data_dir(app).ok();
    let ca_clean = ca_bundle
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());

    std::thread::spawn(move || {
        use std::io::{BufRead as _, BufReader};
        let mut consecutive_failures: u32 = 0;

        // Cleanly take over any unmanaged external `gateway/link.pid` before starting our
        // supervised child so `link.lock` is released and crashes auto-recover cleanly.
        if let Some(ref dd) = data_dir_for_takeover {
            let _ = gateway_supervisor::stop_external_link_pid(dd);
        }

        loop {
            if stop_flag.load(Ordering::SeqCst) || generation.load(Ordering::SeqCst) != my_gen {
                break;
            }
            update_phone_reachability_state(
                &app_loop,
                gateway_supervisor::ReachabilityState::Connecting {
                    attempt: consecutive_failures + 1,
                },
            );

            let mut args = vec!["gateway".to_owned(), "link".to_owned()];
            if let Some(ref ca) = ca_clean {
                args.push("--ca-bundle".to_owned());
                args.push(ca.clone());
            }

            let spawned = new_hidden_cli_command(&bin)
                .args(&args)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::piped())
                .spawn();

            let mut child = match spawned {
                Ok(c) => c,
                Err(e) => {
                    consecutive_failures = consecutive_failures.saturating_add(1);
                    let reason = gateway_supervisor::sanitize_error_reason(&e.to_string(), 120);
                    update_phone_reachability_state(
                        &app_loop,
                        gateway_supervisor::ReachabilityState::Error { reason },
                    );
                    let delay = gateway_supervisor::reconnect_delay_jittered(
                        consecutive_failures.saturating_sub(1),
                    );
                    let mut slept = Duration::ZERO;
                    while slept < delay {
                        if stop_flag.load(Ordering::SeqCst)
                            || generation.load(Ordering::SeqCst) != my_gen
                        {
                            return;
                        }
                        std::thread::sleep(Duration::from_millis(200));
                        slept += Duration::from_millis(200);
                    }
                    continue;
                }
            };

            let last_error = Arc::new(std::sync::Mutex::new(String::new()));
            let last_err_for_reader = Arc::clone(&last_error);
            let saw_ready = Arc::new(AtomicBool::new(false));
            let saw_ready_for_reader = Arc::clone(&saw_ready);
            let stderr_pipe = child.stderr.take();
            let app_for_reader = app_loop.clone();
            let stop_for_reader = Arc::clone(&stop_flag);
            let gen_for_reader = Arc::clone(&generation);

            let reader_handle = stderr_pipe.map(|pipe| {
                std::thread::spawn(move || {
                    let reader = BufReader::new(pipe);
                    for line in reader.lines().map_while(Result::ok) {
                        if stop_for_reader.load(Ordering::SeqCst)
                            || gen_for_reader.load(Ordering::SeqCst) != my_gen
                        {
                            break;
                        }
                        match gateway_supervisor::parse_link_stderr_line(&line) {
                            gateway_supervisor::LinkStderrEvent::Ready => {
                                saw_ready_for_reader.store(true, Ordering::SeqCst);
                                update_phone_reachability_state(
                                    &app_for_reader,
                                    gateway_supervisor::ReachabilityState::Connected,
                                );
                            }
                            gateway_supervisor::LinkStderrEvent::Disconnected(reason) => {
                                let msg = if reason.is_empty() {
                                    "connection lost, retrying".to_owned()
                                } else {
                                    reason
                                };
                                if let Ok(mut g) = last_err_for_reader.lock() {
                                    *g = msg.clone();
                                }
                                update_phone_reachability_state(
                                    &app_for_reader,
                                    gateway_supervisor::ReachabilityState::Error { reason: msg },
                                );
                            }
                            gateway_supervisor::LinkStderrEvent::FatalText(msg) => {
                                eprintln!("[escurel-desktop] gateway link error: {msg}");
                                if let Ok(mut g) = last_err_for_reader.lock() {
                                    *g = msg;
                                }
                            }
                            gateway_supervisor::LinkStderrEvent::Ignored => {}
                        }
                    }
                })
            });

            if let Ok(mut guard) = child_slot.lock() {
                if stop_flag.load(Ordering::SeqCst) || generation.load(Ordering::SeqCst) != my_gen {
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
                *guard = Some(child);
            }

            let exit_status = loop {
                if stop_flag.load(Ordering::SeqCst) || generation.load(Ordering::SeqCst) != my_gen {
                    if let Ok(mut guard) = child_slot.lock()
                        && let Some(mut c) = guard.take()
                    {
                        let _ = c.kill();
                        let _ = c.wait();
                    }
                    break None;
                }
                let polled = child_slot.lock().ok().and_then(|mut guard| {
                    let res = guard.as_mut()?.try_wait().ok()?;
                    if res.is_some() {
                        let _ = guard.take();
                    }
                    res
                });
                if let Some(st) = polled {
                    break Some(st);
                }
                std::thread::sleep(Duration::from_millis(250));
            };

            if let Some(h) = reader_handle {
                let _ = h.join();
            }

            if stop_flag.load(Ordering::SeqCst) || generation.load(Ordering::SeqCst) != my_gen {
                break;
            }

            if saw_ready.load(Ordering::SeqCst) {
                consecutive_failures = 0;
            }
            consecutive_failures = consecutive_failures.saturating_add(1);
            let captured = last_error
                .lock()
                .ok()
                .map(|g| g.trim().to_owned())
                .unwrap_or_default();
            let reason = if !captured.is_empty() {
                captured
            } else if let Some(st) = exit_status {
                format!("disconnected ({st})")
            } else {
                "disconnected".to_owned()
            };
            update_phone_reachability_state(
                &app_loop,
                gateway_supervisor::ReachabilityState::Error { reason },
            );

            let delay = gateway_supervisor::reconnect_delay_jittered(
                consecutive_failures.saturating_sub(1),
            );
            let mut slept = Duration::ZERO;
            while slept < delay {
                if stop_flag.load(Ordering::SeqCst) || generation.load(Ordering::SeqCst) != my_gen {
                    return;
                }
                std::thread::sleep(Duration::from_millis(200));
                slept += Duration::from_millis(200);
            }
        }
    });
    Ok(())
}
