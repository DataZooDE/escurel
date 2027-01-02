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
pub mod ws_push;

#[cfg(not(mobile))]
pub mod notifications;
#[cfg(not(mobile))]
pub mod send_to;
#[cfg(not(mobile))]
mod tray;

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager as _};
use tauri_plugin_opener::OpenerExt as _;

use crate::cli_bridge::{
    DaemonStatus, DetectedClient, DetectedEnvKey, DetectedHarness, DetectedSyncFolder,
    EnvLookup as _, GatewayTarget, HttpCaptureSender, MaintenanceLockStatus, McpCallError,
    OutboxSummary, ProcessEnv, RemoteGatewayMetadata, RemoteGatewayProfile, TargetOs,
    WorkspaceContentCounts, WorkspaceSyncHealth,
};
use crate::outbox::{OutboxStore, TextCapture};
use crate::ws_push::{
    BackoffConfig, GenerationPushSink, PushEventPayload, PushSink, PushStatePayload,
};

#[cfg(not(mobile))]
use std::str::FromStr as _;
#[cfg(not(mobile))]
use tauri::WindowEvent;
#[cfg(not(mobile))]
use tauri_plugin_autostart::{MacosLauncher, ManagerExt as _};
#[cfg(not(mobile))]
use tauri_plugin_dialog::{DialogExt as _, FilePath};

#[cfg(not(mobile))]
use crate::cli_bridge::{
    ClientTarget, EmbeddingChange, FileSnapshot, LogTailResponse, RuntimeDetails, SyncLoginArgs,
    SyncSetArgs, UpdateCheckResult,
};

/// Subdirectory under `<data_dir>` where Android's `ShareIntentHandler` stages incoming
/// `content://` share streams before handing them off to Rust.
pub const SHARE_STAGING_DIR_NAME: &str = "share-staging";

#[derive(Default)]
struct LocalDataDirCache(std::sync::Mutex<Option<PathBuf>>);

struct ActiveTargetState(std::sync::Mutex<String>);

struct PendingPair {
    preview_id: String,
    uri: String,
    parsed: profiles::PairUri,
}

#[derive(Default)]
struct PendingPairState(std::sync::Mutex<Option<PendingPair>>);

#[cfg(not(mobile))]
struct PendingGatewaySas {
    pairing_id: String,
    confirm_flag: PathBuf,
    child: Arc<std::sync::Mutex<Option<std::process::Child>>>,
    cancelled: Arc<AtomicBool>,
}

#[cfg(not(mobile))]
#[derive(Default)]
struct PendingGatewaySasState(std::sync::Mutex<Option<PendingGatewaySas>>);

#[cfg(not(mobile))]
const GATEWAY_STATUS_CHANGED_EVENT: &str = "escurel://gateway-status-changed";

#[cfg(not(mobile))]
fn gateway_cli_bin() -> Result<PathBuf, String> {
    cli_bridge::find_escurel_binary(&ProcessEnv, current_exe_dir().as_deref()).ok_or_else(|| {
        "Escurel CLI binary not found. Install escurel CLI alongside Escurel Desktop.".to_owned()
    })
}

#[cfg(not(mobile))]
fn new_hidden_cli_command(bin: &Path) -> std::process::Command {
    let mut cmd = std::process::Command::new(bin);
    cli_bridge::configure_no_window(&mut cmd);
    cmd
}

#[cfg(not(mobile))]
fn emit_gateway_status_changed<R: tauri::Runtime>(app: &AppHandle<R>, payload: Value) {
    let _ = app.emit(GATEWAY_STATUS_CHANGED_EVENT, payload);
}

#[cfg(not(mobile))]
fn desktop_data_dir<R: tauri::Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    let cached_dir = app
        .state::<LocalDataDirCache>()
        .0
        .lock()
        .ok()
        .and_then(|g| g.clone());
    resolve_data_dir_from_cache(cached_dir)
}

#[cfg(not(mobile))]
fn update_phone_reachability_state<R: tauri::Runtime>(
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

#[cfg(not(mobile))]
fn query_gateway_status_raw() -> Result<Value, String> {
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

#[cfg(not(mobile))]
fn enrich_gateway_status(app: &AppHandle, mut val: Value) -> Value {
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

#[cfg(not(mobile))]
async fn stop_gateway_supervisor<R: tauri::Runtime>(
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
#[cfg(not(mobile))]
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
#[cfg(not(mobile))]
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

#[cfg(not(mobile))]
fn start_gateway_supervisor<R: tauri::Runtime>(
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
                    let delay =
                        gateway_supervisor::reconnect_delay(consecutive_failures.saturating_sub(1));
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

            let delay = gateway_supervisor::reconnect_delay(consecutive_failures.saturating_sub(1));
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

#[cfg(not(mobile))]
#[tauri::command]
async fn gateway_status_cmd(app: AppHandle) -> Result<Value, String> {
    let raw = tauri::async_runtime::spawn_blocking(query_gateway_status_raw)
        .await
        .map_err(|e| e.to_string())??;
    Ok(enrich_gateway_status(&app, raw))
}

#[cfg(not(mobile))]
#[tauri::command]
async fn gateway_set_reachable_cmd(app: AppHandle, enabled: bool) -> Result<Value, String> {
    let data_dir = desktop_data_dir(&app)?;
    gateway_supervisor::ReachabilityPrefs {
        reachable_from_phone: enabled,
    }
    .save(&data_dir)?;

    let raw = tauri::async_runtime::spawn_blocking(query_gateway_status_raw)
        .await
        .map_err(|e| e.to_string())??;
    let paired = raw.get("paired").and_then(Value::as_bool).unwrap_or(false);

    if gateway_supervisor::should_run_link(paired, enabled) {
        start_gateway_supervisor(&app, None)?;
        Ok(enrich_gateway_status(&app, raw))
    } else {
        let next = if paired {
            gateway_supervisor::ReachabilityState::Off
        } else {
            gateway_supervisor::ReachabilityState::NotPaired
        };
        stop_gateway_supervisor(&app, next).await;
        // Re-query status AFTER stopping any supervised or external link.pid so
        // `link_running` accurately reflects the stopped state!
        let refreshed = tauri::async_runtime::spawn_blocking(query_gateway_status_raw)
            .await
            .map_err(|e| e.to_string())?
            .unwrap_or(raw);
        Ok(enrich_gateway_status(&app, refreshed))
    }
}

#[cfg(not(mobile))]
fn validate_desktop_gateway_pair_uri(raw: &str) -> Result<String, String> {
    if raw.chars().any(char::is_control) {
        return Err("Invalid pairing link: control characters are forbidden".to_owned());
    }
    let trimmed = datazoo_link_core::trim_wrapping_chat_punctuation(raw).map_err(|e| e.message)?;
    if trimmed.is_empty() {
        return Err("Paste a pairing link from your gateway Console first.".to_owned());
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("escurel://pair?") || lower.starts_with("escurel://pair/?") {
        return Err(datazoo_link_core::PAIRING_LINK_V3_COMPANION_REFUSAL_MESSAGE.to_owned());
    }
    if lower.starts_with("escurel-pair://v2?") || lower.starts_with("epl-pair://v2?") {
        if let Some((_, query)) = trimmed.split_once('?') {
            for seg in query.split('&') {
                let raw_key = seg.split_once('=').map_or(seg, |(k, _)| k);
                if datazoo_link_core::url_decode(raw_key).eq_ignore_ascii_case("token") {
                    return Err(
                        "Permanent bearer token pairing links are rejected; generate a fresh single-use pairing link."
                            .to_owned(),
                    );
                }
            }
        }
        return Ok(trimmed.to_owned());
    }
    if lower.starts_with("https://") || lower.starts_with("http://") {
        let parsed = datazoo_link_core::parse_pairing_link_v3(
            trimmed,
            datazoo_link_core::PairingLinkV3Options::default(),
        )
        .map_err(|e| e.message)?;
        if parsed.purpose == datazoo_link_core::PairingPurpose::EscurelCompanion {
            return Err(datazoo_link_core::PAIRING_LINK_V3_COMPANION_REFUSAL_MESSAGE.to_owned());
        }
        return Ok(trimmed.to_owned());
    }
    Err("That does not look like a valid Escurel Desktop pairing link.".to_owned())
}

#[cfg(not(mobile))]
fn normalize_gateway_workspaces(workspaces: &[String]) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for raw in workspaces {
        let ws = raw.trim();
        if ws.is_empty() {
            continue;
        }
        cli_bridge::validate_workspace_name(ws)?;
        if !out.iter().any(|existing| existing == ws) {
            out.push(ws.to_owned());
        }
    }
    if out.is_empty() {
        return Err("Select at least one knowledge base to share.".to_owned());
    }
    Ok(out)
}

#[cfg(not(mobile))]
fn build_gateway_pair_cli_args(
    flag_path: &Path,
    workspace: Option<&str>,
    workspaces: Option<&[String]>,
    approval_mode: Option<&str>,
    ca_bundle: Option<&str>,
) -> Vec<String> {
    let mut args = vec![
        "gateway".to_owned(),
        "pair".to_owned(),
        "--stdin".to_owned(),
        "--json".to_owned(),
        "--confirm-flag".to_owned(),
        flag_path.display().to_string(),
    ];
    let mut added_allow = false;
    if let Some(ws_list) = workspaces {
        for raw in ws_list {
            let ws = raw.trim();
            if !ws.is_empty() {
                args.push("--allow-workspace".to_owned());
                args.push(ws.to_owned());
                added_allow = true;
            }
        }
    }
    if !added_allow && let Some(ws) = workspace.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--workspace".to_owned());
        args.push(ws.to_owned());
    }
    if let Some(mode) = approval_mode
        .map(str::trim)
        .filter(|s| matches!(*s, "solo-confirm" | "team-four-eyes"))
    {
        args.push("--approval-mode".to_owned());
        args.push(mode.to_owned());
    }
    if let Some(ca) = ca_bundle.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--ca-bundle".to_owned());
        args.push(ca.to_owned());
    }
    args
}

#[cfg(not(mobile))]
#[tauri::command]
async fn gateway_set_workspaces_cmd(
    app: AppHandle,
    workspaces: Vec<String>,
) -> Result<Value, String> {
    let clean_ws = normalize_gateway_workspaces(&workspaces)?;
    let bin = gateway_cli_bin()?;
    let cli_args: Vec<String> = {
        let mut a = vec![
            "gateway".to_owned(),
            "set-workspaces".to_owned(),
            "--json".to_owned(),
        ];
        for ws in &clean_ws {
            a.push("--allow-workspace".to_owned());
            a.push(ws.clone());
        }
        a
    };
    tauri::async_runtime::spawn_blocking(move || {
        let out = new_hidden_cli_command(&bin)
            .args(&cli_args)
            .stdin(std::process::Stdio::null())
            .output()
            .map_err(|e| format!("failed to update shared knowledge bases: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            return Err(if err.is_empty() {
                "failed to update shared knowledge bases".to_owned()
            } else {
                err
            });
        }
        Ok::<(), String>(())
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))??;

    let raw = tauri::async_runtime::spawn_blocking(query_gateway_status_raw)
        .await
        .map_err(|e| e.to_string())??;
    let paired = raw.get("paired").and_then(Value::as_bool).unwrap_or(false);
    let reachable = desktop_data_dir(&app)
        .map(|d| gateway_supervisor::ReachabilityPrefs::load(&d).reachable_from_phone)
        .unwrap_or(true);
    if gateway_supervisor::should_run_link(paired, reachable) {
        stop_gateway_supervisor(
            &app,
            gateway_supervisor::ReachabilityState::Connecting { attempt: 1 },
        )
        .await;
        start_gateway_supervisor(&app, None)?;
    }
    let refreshed = tauri::async_runtime::spawn_blocking(query_gateway_status_raw)
        .await
        .map_err(|e| e.to_string())?
        .unwrap_or(raw);
    Ok(enrich_gateway_status(&app, refreshed))
}

#[cfg(not(mobile))]
#[tauri::command]
async fn gateway_pair_start_cmd(
    app: AppHandle,
    uri: String,
    workspace: Option<String>,
    workspaces: Option<Vec<String>>,
    approval_mode: Option<String>,
    ca_bundle: Option<String>,
) -> Result<Value, String> {
    let mut clean_uri = validate_desktop_gateway_pair_uri(&uri)?;
    let validated_workspaces = match workspaces {
        Some(list) if !list.is_empty() => Some(normalize_gateway_workspaces(&list)?),
        _ => None,
    };
    let bin = gateway_cli_bin()?;
    let cached_dir = app
        .state::<LocalDataDirCache>()
        .0
        .lock()
        .ok()
        .and_then(|g| g.clone());
    let data_dir = resolve_data_dir_from_cache(cached_dir)?;
    let gw_dir = data_dir.join("gateway");
    std::fs::create_dir_all(&gw_dir).map_err(|e| format!("create gateway dir: {e}"))?;

    // Cancel any previous pending pairing attempt cleanly before starting a new one.
    if let Ok(mut guard) = app.state::<PendingGatewaySasState>().0.lock()
        && let Some(prev) = guard.take()
    {
        prev.cancelled.store(true, Ordering::SeqCst);
        let _ = std::fs::remove_file(&prev.confirm_flag);
        if let Ok(mut cguard) = prev.child.lock()
            && let Some(mut c) = cguard.take()
        {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    let flag_path = gw_dir.join(format!("confirm-{}.flag", generate_preview_id()));
    let _ = std::fs::remove_file(&flag_path);

    let ca_bundle_for_link = ca_bundle
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    let args = build_gateway_pair_cli_args(
        &flag_path,
        workspace.as_deref(),
        validated_workspaces.as_deref(),
        approval_mode.as_deref(),
        ca_bundle_for_link.as_deref(),
    );

    let flag_for_state = flag_path.clone();
    let app_for_watcher = app.clone();
    let cancelled = Arc::new(AtomicBool::new(false));
    let cancelled_for_watcher = Arc::clone(&cancelled);
    let child_slot: Arc<std::sync::Mutex<Option<std::process::Child>>> =
        Arc::new(std::sync::Mutex::new(None));
    let child_for_state = Arc::clone(&child_slot);

    let sas_val = tauri::async_runtime::spawn_blocking(move || {
        use std::io::{BufRead as _, BufReader, Write as _};
        use zeroize::Zeroize as _;
        let mut child = new_hidden_cli_command(&bin)
            .args(&args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| format!("failed to launch escurel gateway pair: {e}"))?;
        if let Some(mut child_stdin) = child.stdin.take() {
            let write_res = writeln!(child_stdin, "{clean_uri}").and_then(|()| child_stdin.flush());
            clean_uri.zeroize();
            drop(child_stdin);
            if let Err(e) = write_res {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("failed to pass pairing link via stdin: {e}"));
            }
        } else {
            clean_uri.zeroize();
            let _ = child.kill();
            let _ = child.wait();
            return Err("missing stdin pipe for escurel gateway pair".to_owned());
        }
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "missing stdout from escurel gateway pair".to_owned())?;
        let stderr = child.stderr.take();
        let stderr_handle = stderr.map(|mut err_pipe| {
            std::thread::spawn(move || {
                let mut buf = String::new();
                let _ = err_pipe.read_to_string(&mut buf);
                buf
            })
        });
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        let n = reader
            .read_line(&mut line)
            .map_err(|e| format!("failed reading SAS line: {e}"))?;
        if n == 0 {
            let status = child.wait().ok();
            let err_msg = stderr_handle
                .and_then(|h| h.join().ok())
                .map(|s| s.trim().to_owned())
                .unwrap_or_default();
            return Err(if err_msg.is_empty() {
                match status {
                    Some(st) => format!("pairing exited before emitting verification code ({st})"),
                    None => "pairing command exited before emitting verification code".to_owned(),
                }
            } else {
                err_msg
            });
        }
        let val: Value = serde_json::from_str(line.trim())
            .map_err(|e| format!("invalid SAS event JSON: {e}"))?;
        let pairing_id = val
            .get("pairing_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        if let Ok(mut cguard) = child_slot.lock() {
            *cguard = Some(child);
        }

        // Watch remaining stdout/stderr until pairing completes or fails, then notify UI & auto-start relay.
        std::thread::spawn(move || {
            let mut paired_event: Option<Value> = None;
            let mut next_line = String::new();
            loop {
                next_line.clear();
                match reader.read_line(&mut next_line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        if let Ok(ev) = serde_json::from_str::<Value>(next_line.trim())
                            && ev.get("event").and_then(Value::as_str) == Some("paired")
                        {
                            paired_event = Some(ev);
                        }
                    }
                }
            }
            let status = child_slot
                .lock()
                .ok()
                .and_then(|mut g| g.take())
                .and_then(|mut c| c.wait().ok());
            let err_text = stderr_handle
                .and_then(|h| h.join().ok())
                .map(|s| s.trim().to_owned())
                .unwrap_or_default();
            let _ = std::fs::remove_file(&flag_path);

            if let Ok(mut guard) = app_for_watcher.state::<PendingGatewaySasState>().0.lock()
                && guard.as_ref().is_some_and(|p| p.pairing_id == pairing_id)
            {
                *guard = None;
            }

            if cancelled_for_watcher.load(Ordering::SeqCst) {
                return;
            }

            if status.is_some_and(|s| s.success()) || paired_event.is_some() {
                if let Ok(data_dir) = desktop_data_dir(&app_for_watcher) {
                    let _ = gateway_supervisor::ReachabilityPrefs {
                        reachable_from_phone: true,
                    }
                    .save(&data_dir);
                }
                let link_res = start_gateway_supervisor(&app_for_watcher, ca_bundle_for_link);
                let link_err = link_res.err();
                emit_gateway_status_changed(
                    &app_for_watcher,
                    serde_json::json!({
                        "event": "paired",
                        "ok": true,
                        "pairing_id": pairing_id,
                        "link_started": link_err.is_none(),
                        "link_error": link_err,
                    }),
                );
            } else {
                let msg = if err_text.is_empty() {
                    "Pairing did not complete. Please try again with a fresh link.".to_owned()
                } else {
                    err_text
                };
                emit_gateway_status_changed(
                    &app_for_watcher,
                    serde_json::json!({
                        "event": "failed",
                        "ok": false,
                        "pairing_id": pairing_id,
                        "error": msg,
                    }),
                );
            }
        });
        Ok::<Value, String>(val)
    })
    .await
    .map_err(|e| e.to_string())??;

    let pairing_id = sas_val
        .get("pairing_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    if let Ok(mut guard) = app.state::<PendingGatewaySasState>().0.lock() {
        *guard = Some(PendingGatewaySas {
            pairing_id,
            confirm_flag: flag_for_state,
            child: child_for_state,
            cancelled,
        });
    }
    Ok(sas_val)
}

#[cfg(not(mobile))]
#[tauri::command]
async fn gateway_pair_confirm_cmd(app: AppHandle) -> Result<Value, String> {
    let (pairing_id, flag_path) = {
        let sas_state = app.state::<PendingGatewaySasState>();
        let guard = sas_state
            .0
            .lock()
            .map_err(|_| "pending gateway pairing lock poisoned".to_owned())?;
        let pending = guard
            .as_ref()
            .ok_or_else(|| "No pending cloud gateway pairing to confirm.".to_owned())?;
        (pending.pairing_id.clone(), pending.confirm_flag.clone())
    };
    std::fs::write(&flag_path, b"confirmed")
        .map_err(|e| format!("failed to signal SAS confirmation: {e}"))?;
    Ok(serde_json::json!({
        "confirmed": true,
        "pairing_id": pairing_id,
    }))
}

#[cfg(not(mobile))]
#[tauri::command]
async fn gateway_pair_cancel_cmd(app: AppHandle) -> Result<Value, String> {
    let pending = app
        .state::<PendingGatewaySasState>()
        .0
        .lock()
        .map_err(|_| "pending gateway pairing lock poisoned".to_owned())?
        .take();
    if let Some(p) = pending {
        p.cancelled.store(true, Ordering::SeqCst);
        let _ = std::fs::remove_file(&p.confirm_flag);
        if let Ok(mut cguard) = p.child.lock()
            && let Some(mut c) = cguard.take()
        {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
    emit_gateway_status_changed(
        &app,
        serde_json::json!({ "event": "cancelled", "ok": false }),
    );
    Ok(serde_json::json!({ "cancelled": true }))
}

#[cfg(not(mobile))]
#[tauri::command]
async fn gateway_unpair_cmd(app: AppHandle) -> Result<Value, String> {
    stop_gateway_supervisor(&app, gateway_supervisor::ReachabilityState::NotPaired).await;
    let bin = gateway_cli_bin()?;
    let res = tauri::async_runtime::spawn_blocking(move || {
        let out = new_hidden_cli_command(&bin)
            .args(["gateway", "unpair", "--json"])
            .stdin(std::process::Stdio::null())
            .output()
            .map_err(|e| format!("failed to run escurel gateway unpair: {e}"))?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
        }
        serde_json::from_slice(&out.stdout).map_err(|e| format!("invalid gateway unpair JSON: {e}"))
    })
    .await
    .map_err(|e| e.to_string())??;
    emit_gateway_status_changed(&app, serde_json::json!({ "event": "unpaired", "ok": true }));
    Ok(res)
}

/// Persist a freshly completed explicit interactive OAuth sign-in, intentionally clearing
/// stale TOFU drop-key pins (`drop_target`, `owner_signing_pubkey_b64`, `sender_registered_for_gen`
/// and profile key metadata) while preserving custom `ca_bundle_path`, so users re-signing in
/// after desktop key rotation are never trapped in a TOFU mismatch loop.
fn persist_interactive_oauth_signin(
    dd: &Path,
    session: &gateway_client::PkceSession,
    tokens: &gateway_client::OAuthTokenSet,
    account_sub: &str,
    ca_override: Option<&Path>,
    now_s: i64,
) -> Result<(String, gateway_client::StoredOAuthSession), String> {
    let profile_name = gateway_client::gateway_profile_name_for_account(
        &session.gateway_url,
        account_sub,
        &session.workspace,
    );
    let tok_path = dd.join(format!("token-{profile_name}.txt"));
    let oauth_path = dd.join(format!("oauth-{profile_name}.json"));
    let existing = gateway_client::StoredOAuthSession::load(&oauth_path).ok();
    let mut stored = gateway_client::StoredOAuthSession::from_tokens(session, tokens, now_s);
    stored.account_sub = Some(account_sub.to_owned());
    stored.ca_bundle_path = ca_override
        .map(|p| p.display().to_string())
        .or_else(|| existing.as_ref().and_then(|e| e.ca_bundle_path.clone()));
    // Explicitly clear stale TOFU pins on interactive re-sign-in so rotated desktop keys can be pinned fresh.
    stored.drop_target = None;
    stored.owner_signing_pubkey_b64 = None;
    stored.sender_registered_for_gen = None;
    stored.save_0600(&oauth_path)?;
    outbox::write_atomic_0600(&tok_path, tokens.access_token.as_bytes())?;

    let store = profiles::ProfileStore::new(dd.to_path_buf());
    let prev_rec = store
        .load()
        .ok()
        .and_then(|list| list.into_iter().find(|r| r.name == profile_name));
    let rec = profiles::ProfileRecord {
        name: profile_name.clone(),
        url: session.gateway_url.clone(),
        workspace: Some(session.workspace.clone()),
        token_file: Some(tok_path.display().to_string()),
        label: Some(format!(
            "Cloud Gateway ({}, {account_sub})",
            session.workspace
        )),
        token_id: prev_rec.as_ref().and_then(|r| r.token_id.clone()),
        owner_node: None,
        owner_signing_pubkey_b64: None,
        hpke_public_key_b64: None,
        hpke_thumbprint: None,
        expires_at_unix: stored.expires_at_unix.and_then(|v| u64::try_from(v).ok()),
        refresh_supported: stored.refresh_token.is_some(),
    };
    store.upsert(rec)?;
    Ok((profile_name, stored))
}

/// Start OAuth 2.1 PKCE login against an `escurel-gateway` using an exact-port RFC 8252
/// loopback redirect listener (accepted by `escurel-gateway` DCR allowlist).
#[tauri::command]
async fn gateway_oauth_start_cmd(
    app: AppHandle,
    gateway_url: String,
    workspace: String,
    ca_bundle: Option<String>,
) -> Result<Value, String> {
    let cached_dir = app
        .state::<LocalDataDirCache>()
        .0
        .lock()
        .ok()
        .and_then(|g| g.clone());
    let data_dir = resolve_data_dir_from_cache(cached_dir).ok();
    let ca_override = ca_bundle
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let client =
        gateway_client::build_gateway_http_client(data_dir.as_deref(), ca_override.as_deref())?;
    let (listener, redirect_uri) = gateway_client::bind_loopback_oauth_listener().await?;
    let client_id = gateway_client::register_dynamic_client(
        &client,
        &gateway_url,
        "Escurel App",
        &redirect_uri,
    )
    .await?;
    let session =
        gateway_client::create_pkce_session(&gateway_url, &workspace, &client_id, &redirect_uri)?;
    let authorize_url = gateway_client::build_authorize_url(&session);
    let state_val = session.state.clone();

    let app_for_task = app.clone();
    let ca_for_task = ca_override.clone();
    let dd_for_task = data_dir.clone();
    let client_for_task = client.clone();
    tauri::async_runtime::spawn(async move {
        let result = async {
            let code = gateway_client::await_loopback_oauth_callback(
                listener,
                &session.state,
                Duration::from_secs(180),
            )
            .await?;
            let tokens =
                gateway_client::exchange_auth_code(&client_for_task, &session, &code).await?;
            let account_sub = gateway_client::fetch_account_sub(
                &client_for_task,
                &session.gateway_url,
                &tokens.access_token,
            )
            .await?;
            let dd = dd_for_task
                .ok_or_else(|| "missing app data directory for OAuth token storage".to_owned())?;
            let now_s = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
                .unwrap_or(0);
            let _oauth_guard = gateway_client::lock_oauth_session().await;
            let (profile_name, _stored) = persist_interactive_oauth_signin(
                &dd,
                &session,
                &tokens,
                &account_sub,
                ca_for_task.as_deref(),
                now_s,
            )?;
            drop(_oauth_guard);
            if let Ok(mut target_guard) = app_for_task.state::<ActiveTargetState>().0.lock() {
                *target_guard = format!("remote:{profile_name}");
            }
            // Best-effort zero-CLI drop-key & sender-key bootstrap right after OAuth sign-in
            // (bounded to 5s so sign-in succeeds immediately even if the desktop is asleep).
            let _ = tokio::time::timeout(
                Duration::from_secs(5),
                gateway_client::bootstrap_and_pin_oauth_profile(
                    &dd,
                    &profile_name,
                    Some(&session.workspace),
                ),
            )
            .await;
            Ok::<String, String>(profile_name)
        }
        .await;
        match result {
            Ok(name) => {
                let _ = app_for_task.emit(
                    "escurel://gateway-oauth-done",
                    serde_json::json!({ "ok": true, "profile": name }),
                );
            }
            Err(err) => {
                let _ = app_for_task.emit(
                    "escurel://gateway-oauth-done",
                    serde_json::json!({ "ok": false, "error": err }),
                );
            }
        }
    });

    Ok(serde_json::json!({
        "authorize_url": authorize_url,
        "client_id": client_id,
        "redirect_uri": redirect_uri,
        "state": state_val,
    }))
}

fn generate_preview_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

impl Default for ActiveTargetState {
    fn default() -> Self {
        Self(std::sync::Mutex::new("local".to_owned()))
    }
}

struct WsPushEntry {
    target_id: String,
    workspace: Option<String>,
    shutdown_tx: tokio::sync::watch::Sender<bool>,
    connected: Arc<AtomicBool>,
}

#[derive(Default)]
struct WsPushManager {
    active_generation: Arc<AtomicU64>,
    current: std::sync::Mutex<Option<WsPushEntry>>,
}

#[derive(Debug, Clone, Serialize)]
struct PushSubscriptionStatus {
    subscribed: bool,
    connected: bool,
    workspace: Option<String>,
}

struct TauriPushSink {
    app: AppHandle,
}

impl PushSink for TauriPushSink {
    fn on_state(&self, state: PushStatePayload) {
        #[cfg(not(mobile))]
        if state.connected
            && let Some(nm) = self.app.try_state::<notifications::NotificationManager>()
        {
            nm.on_ws_connected();
        }
        let _ = self.app.emit("escurel://push-state", &state);
    }

    fn on_event(&self, event: PushEventPayload) {
        let is_sync = event.label_skill.as_deref() == Some("escurel:sync");
        #[cfg(not(mobile))]
        if let Some(nm) = self.app.try_state::<notifications::NotificationManager>() {
            let focused = notifications::is_main_window_focused(&self.app);
            nm.handle_push_event(&self.app, &event, focused);
        }
        let _ = self.app.emit("escurel://push-event", &event);
        if is_sync {
            let _ = self.app.emit("escurel://sync-updated", &event);
        }
    }
}

fn start_ws_push_subscription(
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

fn stop_ws_push_subscription(app: &AppHandle) -> bool {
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
fn subscribe_push_cmd(
    app: AppHandle,
    workspace: Option<String>,
) -> Result<PushSubscriptionStatus, String> {
    start_ws_push_subscription(&app, workspace, false)
}

#[tauri::command]
fn unsubscribe_push_cmd(app: AppHandle) -> Result<bool, String> {
    Ok(stop_ws_push_subscription(&app))
}

#[derive(Debug, Clone, Serialize)]
struct AppSnapshot {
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

fn platform_os_name() -> &'static str {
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

fn resolve_data_dir_from_cache(cached_dir: Option<PathBuf>) -> Result<PathBuf, String> {
    cached_dir
        .or_else(|| cli_bridge::default_data_dir_for(TargetOs::current(), &ProcessEnv))
        .ok_or_else(|| "cannot resolve OS app data directory".to_owned())
}

fn local_token_override_path() -> Option<PathBuf> {
    ProcessEnv
        .get_env("ESCUREL_LOCAL_TOKEN_FILE")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .map(|raw| cli_bridge::expand_tilde(&raw, &ProcessEnv))
}

fn validate_staged_share_filename(raw: &str) -> Result<&str, String> {
    let name = raw.trim();
    if name.is_empty() || name.len() > 128 {
        return Err("invalid staged file name".to_owned());
    }
    if name.contains('/') || name.contains('\\') || name.contains("..") {
        return Err("invalid staged file path".to_owned());
    }
    if !name.ends_with(".bin")
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
    {
        return Err("invalid staged file name characters".to_owned());
    }
    Ok(name)
}

/// Read a staged share file created strictly inside `<data_dir>/share-staging/`,
/// pass its bytes to `op`, and remove the staged file **only if `op` returns `Ok`**.
/// Enforces flat filename validation, symlink rejection, and a strict byte cap without
/// prematurely deleting staged files on validation/size failures (explicit discard cleans up).
pub fn with_staged_share_file<T, F>(
    data_dir: &Path,
    staging_name: &str,
    max_bytes: usize,
    op: F,
) -> Result<T, String>
where
    F: FnOnce(Vec<u8>) -> Result<T, String>,
{
    let safe_name = validate_staged_share_filename(staging_name)?;
    let staging_dir = data_dir.join(SHARE_STAGING_DIR_NAME);
    let staging_dir_canon = std::fs::canonicalize(&staging_dir)
        .map_err(|_| "share staging directory unavailable".to_owned())?;
    let candidate = staging_dir.join(safe_name);
    let meta = std::fs::symlink_metadata(&candidate)
        .map_err(|_| "staged share file not found".to_owned())?;
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return Err("staged share entry is not a regular file".to_owned());
    }
    let candidate_canon = std::fs::canonicalize(&candidate)
        .map_err(|_| "staged share file unavailable".to_owned())?;
    if candidate_canon.parent() != Some(staging_dir_canon.as_path()) {
        return Err("staged share file escaped staging directory".to_owned());
    }
    if meta.len() > max_bytes as u64 {
        return Err(outbox::format_file_too_large_error(
            Some(meta.len()),
            max_bytes as u64,
        ));
    }

    let file = std::fs::File::open(&candidate_canon)
        .map_err(|_| "failed to open staged share file".to_owned())?;
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    let cap = (max_bytes as u64).saturating_add(1);
    file.take(cap)
        .read_to_end(&mut bytes)
        .map_err(|_| "failed to read staged share file".to_owned())?;
    if bytes.len() > max_bytes {
        return Err(outbox::format_file_too_large_error(None, max_bytes as u64));
    }
    let result = op(bytes)?;
    let _ = std::fs::remove_file(&candidate_canon);
    Ok(result)
}

pub fn discard_staged_share_file(data_dir: &Path, staging_name: &str) -> Result<(), String> {
    let safe_name = validate_staged_share_filename(staging_name)?;
    let staging_dir = data_dir.join(SHARE_STAGING_DIR_NAME);
    let Ok(staging_dir_canon) = std::fs::canonicalize(&staging_dir) else {
        return Ok(());
    };
    let candidate = staging_dir.join(safe_name);
    let Ok(meta) = std::fs::symlink_metadata(&candidate) else {
        return Ok(());
    };
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return Err("staged share entry is not a regular file".to_owned());
    }
    let candidate_canon = std::fs::canonicalize(&candidate)
        .map_err(|_| "staged share file unavailable".to_owned())?;
    if candidate_canon.parent() != Some(staging_dir_canon.as_path()) {
        return Err("staged share file escaped staging directory".to_owned());
    }
    let _ = std::fs::remove_file(&candidate_canon);
    Ok(())
}

/// Consume a staged share file created strictly inside `<data_dir>/share-staging/`.
/// Enforces flat filename validation, symlink rejection, and a strict byte cap, and
/// removes the staged file once read.
pub fn consume_staged_share_file(
    data_dir: &Path,
    staging_name: &str,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    with_staged_share_file(data_dir, staging_name, max_bytes, Ok)
}

#[cfg(mobile)]
#[tauri::command]
async fn get_snapshot(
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

#[tauri::command]
async fn mcp_call_cmd(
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
async fn set_remote_gateway_cmd(
    app: AppHandle,
    data_dir_cache: tauri::State<'_, LocalDataDirCache>,
    target_state: tauri::State<'_, ActiveTargetState>,
    name: String,
    url: String,
    workspace: Option<String>,
    token_file: Option<String>,
) -> Result<Value, String> {
    let cached_dir = data_dir_cache.0.lock().ok().and_then(|g| g.clone());
    let workspace_for_push = workspace.clone();
    let profile = RemoteGatewayProfile {
        name: name.trim().to_owned(),
        url,
        workspace,
        token_file: token_file.map(|tf| {
            cli_bridge::expand_tilde(&tf, &ProcessEnv)
                .to_string_lossy()
                .into_owned()
        }),
    };
    let (meta, active_id) = tauri::async_runtime::spawn_blocking(move || {
        let data_dir = resolve_data_dir_from_cache(cached_dir)?;
        let target_name = profile.name.clone();
        let saved = cli_bridge::upsert_remote_gateway(&data_dir, profile)?;
        let meta: Vec<RemoteGatewayMetadata> = saved
            .iter()
            .map(RemoteGatewayProfile::to_metadata)
            .collect();
        Ok::<_, String>((meta, format!("remote:{target_name}")))
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))??;

    if let Ok(mut guard) = target_state.0.lock() {
        *guard = active_id.clone();
    }
    let _ = start_ws_push_subscription(&app, workspace_for_push, true);
    Ok(serde_json::json!({
        "active_target": active_id,
        "remote_gateways": meta,
    }))
}

#[tauri::command]
async fn clear_remote_gateway_cmd(
    app: AppHandle,
    data_dir_cache: tauri::State<'_, LocalDataDirCache>,
    target_state: tauri::State<'_, ActiveTargetState>,
    name: Option<String>,
) -> Result<Value, String> {
    let cached_dir = data_dir_cache.0.lock().ok().and_then(|g| g.clone());
    let current_target = target_state
        .0
        .lock()
        .ok()
        .map(|g| g.clone())
        .unwrap_or_else(|| "local".to_owned());
    let clean_name = name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    if let Some(ref target_name) = clean_name {
        profiles::validate_profile_name(target_name)?;
    }
    let data_dir_for_revoke = resolve_data_dir_from_cache(cached_dir.clone())?;
    let sessions_to_revoke =
        gateway_client::load_oauth_sessions_for_revoke(&data_dir_for_revoke, clean_name.as_deref());
    if !sessions_to_revoke.is_empty() {
        let revoke_futs = sessions_to_revoke.iter().map(|sess| {
            gateway_client::revoke_oauth_session_best_effort(
                &data_dir_for_revoke,
                sess,
                Duration::from_secs(3),
            )
        });
        let _ = futures_util::future::join_all(revoke_futs).await;
    }

    let (meta, next_target) = tauri::async_runtime::spawn_blocking(move || {
        let data_dir = resolve_data_dir_from_cache(cached_dir)?;
        let remaining = match clean_name.as_deref() {
            Some(target_name) => cli_bridge::remove_remote_gateway_local(&data_dir, target_name)?,
            None => {
                let store_lock = profiles::profile_store_lock(&data_dir);
                let _sguard = store_lock
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                cli_bridge::save_remote_gateways(&data_dir, &[])?;
                if let Ok(entries) = std::fs::read_dir(&data_dir) {
                    for entry in entries.flatten() {
                        let Ok(ft) = entry.file_type() else {
                            continue;
                        };
                        if !ft.is_file() {
                            continue;
                        }
                        if let Some(fname) = entry.file_name().to_str()
                            && ((fname.starts_with("oauth-") && fname.ends_with(".json"))
                                || (fname.starts_with("token-") && fname.ends_with(".txt")))
                        {
                            let _ = std::fs::remove_file(entry.path());
                        }
                    }
                }
                if let Ok(cache) = read_cache::EncryptedReadCache::open(data_dir.clone()) {
                    let _ = cache.clear_all();
                }
                Vec::new()
            }
        };
        let next = if cli_bridge::resolve_gateway_target(&current_target, &remaining).is_ok() {
            current_target
        } else {
            "local".to_owned()
        };
        let meta: Vec<RemoteGatewayMetadata> = remaining
            .iter()
            .map(RemoteGatewayProfile::to_metadata)
            .collect();
        Ok::<_, String>((meta, next))
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))??;

    if let Ok(mut guard) = target_state.0.lock() {
        *guard = next_target.clone();
    }
    stop_ws_push_subscription(&app);
    Ok(serde_json::json!({
        "active_target": next_target,
        "remote_gateways": meta,
    }))
}

#[tauri::command]
async fn set_active_target_cmd(
    app: AppHandle,
    data_dir_cache: tauri::State<'_, LocalDataDirCache>,
    target_state: tauri::State<'_, ActiveTargetState>,
    target_id: String,
) -> Result<Value, String> {
    let cached_dir = data_dir_cache.0.lock().ok().and_then(|g| g.clone());
    let canonical = tauri::async_runtime::spawn_blocking(move || {
        let data_dir = resolve_data_dir_from_cache(cached_dir)?;
        let profiles = cli_bridge::load_remote_gateways(&data_dir).unwrap_or_default();
        let resolved = cli_bridge::resolve_gateway_target(&target_id, &profiles)?;
        let canonical = match resolved {
            GatewayTarget::Local => "local".to_owned(),
            GatewayTarget::Remote(p) => format!("remote:{}", p.name),
        };
        Ok::<_, String>(canonical)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))??;

    if let Ok(mut guard) = target_state.0.lock() {
        *guard = canonical.clone();
    }
    stop_ws_push_subscription(&app);
    Ok(serde_json::json!({ "active_target": canonical }))
}

#[tauri::command]
async fn open_external_url_cmd(app: AppHandle, url: String) -> Result<(), String> {
    let validated = cli_bridge::validate_https_verification_url(&url)?;
    app.opener()
        .open_url(validated, None::<&str>)
        .map_err(|e| format!("failed to open verification URL: {e}"))
}

const IS_MOBILE_PLATFORM: bool = cfg!(any(target_os = "android", target_os = "ios"));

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

fn ensure_desktop_command_allowed(command: &str, is_mobile: bool) -> Result<(), String> {
    if is_mobile {
        return Err(format!("Unavailable on mobile: {command}"));
    }
    Ok(())
}

fn require_desktop_command(command: &str) -> Result<(), String> {
    ensure_desktop_command_allowed(command, IS_MOBILE_PLATFORM)
}

fn platform_version_string() -> &'static str {
    option_env!("ESCUREL_APP_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"))
}

fn platform_build_string() -> &'static str {
    option_env!("ESCUREL_BUILD_NUMBER").unwrap_or("")
}

#[tauri::command]
fn platform_info_cmd() -> Value {
    serde_json::json!({
        "os": platform_os_name(),
        "mobile": cfg!(mobile),
        "version": platform_version_string(),
        "build": platform_build_string(),
    })
}

fn emit_outbox_changed(app: &AppHandle, items: &[OutboxSummary]) {
    let _ = app.emit(
        "escurel://outbox-changed",
        serde_json::json!({
            "queued_count": items.len(),
            "items": items,
        }),
    );
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn outbox_enqueue_text_cmd(
    app: AppHandle,
    data_dir_cache: tauri::State<'_, LocalDataDirCache>,
    target_state: tauri::State<'_, ActiveTargetState>,
    workspace: String,
    title: Option<String>,
    body: String,
    mime: Option<String>,
    label_skill: Option<String>,
    conversation: Option<String>,
    event_id: Option<String>,
) -> Result<Value, String> {
    let cached_dir = data_dir_cache.0.lock().ok().and_then(|g| g.clone());
    let target_id = target_state
        .0
        .lock()
        .ok()
        .map(|g| g.clone())
        .unwrap_or_else(|| "local".to_owned());
    let (item_id, summaries) = tauri::async_runtime::spawn_blocking(move || {
        let ws = workspace.trim();
        if !ws.is_empty() {
            cli_bridge::validate_workspace_name(ws)?;
        }
        let data_dir = resolve_data_dir_from_cache(cached_dir)?;
        let store = OutboxStore::new(data_dir)?;
        let item = store.enqueue_text(TextCapture {
            event_id,
            workspace: if ws.is_empty() {
                None
            } else {
                Some(ws.to_owned())
            },
            target_id: Some(target_id),
            title,
            body,
            mime,
            label_skill,
            conversation,
        })?;
        let summaries: Vec<OutboxSummary> =
            store.list()?.iter().map(OutboxSummary::from_item).collect();
        Ok::<_, String>((item.event_id, summaries))
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))??;

    emit_outbox_changed(&app, &summaries);
    Ok(serde_json::json!({
        "event_id": item_id,
        "queued_count": summaries.len(),
    }))
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn outbox_enqueue_file_cmd(
    app: AppHandle,
    data_dir_cache: tauri::State<'_, LocalDataDirCache>,
    target_state: tauri::State<'_, ActiveTargetState>,
    workspace: String,
    filename: String,
    mime: String,
    bytes_b64: String,
    title: Option<String>,
    label_skill: Option<String>,
    conversation: Option<String>,
    event_id: Option<String>,
) -> Result<Value, String> {
    let cached_dir = data_dir_cache.0.lock().ok().and_then(|g| g.clone());
    let target_id = target_state
        .0
        .lock()
        .ok()
        .map(|g| g.clone())
        .unwrap_or_else(|| "local".to_owned());
    let (item_id, summaries) = tauri::async_runtime::spawn_blocking(move || {
        let ws = workspace.trim();
        if !ws.is_empty() {
            cli_bridge::validate_workspace_name(ws)?;
        }
        let bytes = cli_bridge::decode_base64_bounded(&bytes_b64, outbox::DEFAULT_MAX_BLOB_BYTES)?;
        let safe_filename = http_client::sanitize_filename(&filename);
        let data_dir = resolve_data_dir_from_cache(cached_dir)?;
        let store = OutboxStore::new(data_dir)?;
        let item = store.enqueue_blob_reader(
            event_id,
            if ws.is_empty() {
                None
            } else {
                Some(ws.to_owned())
            },
            Some(target_id),
            safe_filename,
            mime,
            std::io::Cursor::new(bytes),
            title,
            label_skill,
            conversation,
        )?;
        let summaries: Vec<OutboxSummary> =
            store.list()?.iter().map(OutboxSummary::from_item).collect();
        Ok::<_, String>((item.event_id, summaries))
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))??;

    emit_outbox_changed(&app, &summaries);
    Ok(serde_json::json!({
        "event_id": item_id,
        "queued_count": summaries.len(),
    }))
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn outbox_enqueue_staged_file_cmd(
    app: AppHandle,
    data_dir_cache: tauri::State<'_, LocalDataDirCache>,
    target_state: tauri::State<'_, ActiveTargetState>,
    workspace: Option<String>,
    staging_name: String,
    filename: String,
    mime: String,
    title: Option<String>,
    label_skill: Option<String>,
    conversation: Option<String>,
    event_id: Option<String>,
) -> Result<Value, String> {
    let cached_dir = data_dir_cache.0.lock().ok().and_then(|g| g.clone());
    let target_id = target_state
        .0
        .lock()
        .ok()
        .map(|g| g.clone())
        .unwrap_or_else(|| "local".to_owned());
    let (item_id, summaries) = tauri::async_runtime::spawn_blocking(move || {
        let ws = workspace.as_deref().map(str::trim).unwrap_or("");
        if !ws.is_empty() {
            cli_bridge::validate_workspace_name(ws)?;
        }
        let data_dir = resolve_data_dir_from_cache(cached_dir)?;
        let safe_filename = http_client::sanitize_filename(&filename);
        let store = OutboxStore::new(data_dir.clone())?;
        let item = with_staged_share_file(
            &data_dir,
            &staging_name,
            outbox::DEFAULT_MAX_BLOB_BYTES,
            |bytes| {
                store.enqueue_blob_reader(
                    event_id,
                    if ws.is_empty() {
                        None
                    } else {
                        Some(ws.to_owned())
                    },
                    Some(target_id),
                    safe_filename,
                    mime,
                    std::io::Cursor::new(bytes),
                    title,
                    label_skill,
                    conversation,
                )
            },
        )?;
        let summaries: Vec<OutboxSummary> =
            store.list()?.iter().map(OutboxSummary::from_item).collect();
        Ok::<_, String>((item.event_id, summaries))
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))??;

    emit_outbox_changed(&app, &summaries);
    Ok(serde_json::json!({
        "event_id": item_id,
        "queued_count": summaries.len(),
    }))
}

#[tauri::command]
async fn outbox_discard_staged_file_cmd(
    data_dir_cache: tauri::State<'_, LocalDataDirCache>,
    staging_name: String,
) -> Result<(), String> {
    let cached_dir = data_dir_cache.0.lock().ok().and_then(|g| g.clone());
    tauri::async_runtime::spawn_blocking(move || {
        let data_dir = resolve_data_dir_from_cache(cached_dir)?;
        discard_staged_share_file(&data_dir, &staging_name)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[tauri::command]
async fn outbox_list_cmd(
    data_dir_cache: tauri::State<'_, LocalDataDirCache>,
) -> Result<Vec<OutboxSummary>, String> {
    let cached_dir = data_dir_cache.0.lock().ok().and_then(|g| g.clone());
    tauri::async_runtime::spawn_blocking(move || {
        let data_dir = resolve_data_dir_from_cache(cached_dir)?;
        let store = OutboxStore::new(data_dir)?;
        let summaries = store.list()?.iter().map(OutboxSummary::from_item).collect();
        Ok::<_, String>(summaries)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[tauri::command]
async fn outbox_flush_cmd(
    app: AppHandle,
    data_dir_cache: tauri::State<'_, LocalDataDirCache>,
    target_state: tauri::State<'_, ActiveTargetState>,
    include_needs_attention: Option<bool>,
) -> Result<Value, String> {
    let cached_dir = data_dir_cache.0.lock().ok().and_then(|g| g.clone());
    let target_id = target_state
        .0
        .lock()
        .ok()
        .map(|g| g.clone())
        .unwrap_or_else(|| "local".to_owned());
    let retry_needs_attention = include_needs_attention.unwrap_or(false);
    let (report, summaries) = tauri::async_runtime::spawn_blocking(move || {
        let data_dir = resolve_data_dir_from_cache(cached_dir)?;
        let store = OutboxStore::new(data_dir.clone())?;
        let token_override = local_token_override_path();
        let sender = HttpCaptureSender::new(data_dir, token_override, target_id);
        let report = store.flush_with_receipts_opts(&sender, retry_needs_attention, |it| {
            sender.pinned_target(it)
        });
        let summaries: Vec<OutboxSummary> =
            store.list()?.iter().map(OutboxSummary::from_item).collect();
        Ok::<_, String>((report, summaries))
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))??;

    let humanized_errors: Vec<outbox::FlushItemError> = report
        .errors
        .into_iter()
        .map(|e| outbox::FlushItemError {
            event_id: e.event_id,
            error: outbox::humanize_outbox_error(&e.error),
        })
        .collect();
    emit_outbox_changed(&app, &summaries);
    Ok(serde_json::json!({
        "delivered": report.sent,
        "failed": report.failed,
        "remaining": report.remaining,
        "errors": humanized_errors,
        "delivered_items": report.delivered,
    }))
}

#[tauri::command]
async fn preview_pair_uri_cmd(
    pending_state: tauri::State<'_, PendingPairState>,
    uri: String,
) -> Result<profiles::PairPreview, String> {
    let parsed = profiles::parse_pair_uri(&uri)?;
    if parsed.owner_key_thumbprint.is_none() {
        return Err(
            "pairing link is missing the desktop owner-key pin; generate a fresh QR code on your desktop"
                .to_owned(),
        );
    }
    let now_unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let preview_id = generate_preview_id();
    let mut preview = parsed.preview(now_unix);
    preview.preview_id = Some(preview_id.clone());
    // Best-effort notify desktop to advance its 6-state QR pill: ready -> scanned.
    let claim_url = parsed.url.clone();
    let claim_ws = parsed.workspace.clone();
    let claim_code = parsed.code.clone();
    if let Ok(mut guard) = pending_state.0.lock() {
        *guard = Some(PendingPair {
            preview_id,
            uri,
            parsed,
        });
    }
    if !preview.is_expired {
        // Non-blocking best-effort claim with short timeout so the S3 confirmation
        // modal opens instantaneously even on unreachable/slow hosts.
        tauri::async_runtime::spawn(async move {
            let _ = tokio::time::timeout(Duration::from_secs(2), async {
                let client = http_client::EscurelHttpClient::new().ok()?;
                let _ = client
                    .claim_pairing_code(&claim_url, &claim_ws, &claim_code)
                    .await;
                Some(())
            })
            .await;
        });
    }
    Ok(preview)
}

#[tauri::command]
async fn poll_pair_status_cmd(
    data_dir_cache: tauri::State<'_, LocalDataDirCache>,
    workspace: String,
    id: String,
) -> Result<Value, String> {
    let cached_dir = data_dir_cache.0.lock().ok().and_then(|g| g.clone());
    let (base_url, bearer) = tauri::async_runtime::spawn_blocking(move || {
        let data_dir = resolve_data_dir_from_cache(cached_dir)?;
        let base = cli_bridge::read_server_lock_url(&data_dir)?;
        let tok_path = local_token_override_path().unwrap_or_else(|| data_dir.join("token"));
        let raw = std::fs::read_to_string(&tok_path)
            .map_err(|_| "local daemon bearer token unavailable".to_owned())?;
        Ok::<_, String>((base, raw.trim().to_owned()))
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))??;
    let client = http_client::EscurelHttpClient::new().map_err(|e| e.to_string())?;
    client
        .get_pair_status(&base_url, &workspace, &id, &bearer)
        .await
        .map_err(|e| e.to_string())
}

fn merge_delta_events(
    existing: &[Value],
    incoming: &[Value],
    removed_ids: &[String],
) -> Vec<Value> {
    let mut merged: Vec<Value> = existing.to_vec();
    if !removed_ids.is_empty() {
        merged.retain(|m| {
            m.get("event_id")
                .and_then(Value::as_str)
                .is_none_or(|id| !removed_ids.iter().any(|r| r == id))
        });
    }
    for ev in incoming {
        let ev_id = ev.get("event_id").and_then(Value::as_str);
        if let Some(id) = ev_id
            && let Some(slot) = merged
                .iter_mut()
                .find(|m| m.get("event_id").and_then(Value::as_str) == Some(id))
        {
            *slot = ev.clone();
        } else {
            merged.push(ev.clone());
        }
    }
    merged
}

fn sync_delta_lock(data_dir: &Path, target_id: &str) -> Arc<tokio::sync::Mutex<()>> {
    use std::collections::HashMap;
    use std::sync::OnceLock;
    static LOCKS: OnceLock<std::sync::Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> =
        OnceLock::new();
    let key = format!("{}::{target_id}", data_dir.display());
    let map = LOCKS.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    let mut guard = map
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    Arc::clone(
        guard
            .entry(key)
            .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(()))),
    )
}

fn pairing_cache_scope(target_id: &str, url: &str, token_id: Option<&str>) -> String {
    read_cache::pairing_cache_scope(target_id, url, token_id)
}

struct SyncDeltaRequest<'a> {
    data_dir: &'a Path,
    target_id: &'a str,
    profile_name: Option<&'a str>,
    ws: &'a str,
    base_url: &'a str,
    initial_token: String,
    remote_refresh_info: Option<(String, String, String)>,
    explicit_cursor: Option<String>,
    page_limit: usize,
    initial_gen: Option<u64>,
}

async fn sync_delta_catchup(req: SyncDeltaRequest<'_>) -> Result<Value, String> {
    let SyncDeltaRequest {
        data_dir,
        target_id,
        profile_name,
        ws,
        base_url,
        initial_token,
        remote_refresh_info,
        explicit_cursor,
        page_limit,
        initial_gen,
    } = req;
    // Validate profile_name before using it in any file path, and skip direct `/sync/delta`
    // for OAuth gateway profiles (which do not expose it).
    if let Some(pname) = profile_name {
        profiles::validate_profile_name(pname)?;
        if data_dir.join(format!("oauth-{pname}.json")).exists() {
            return Ok(serde_json::json!({
                "skipped": true,
                "reason": "gateway_oauth_profile",
                "events": [],
                "removed": [],
            }));
        }
    }
    const MAX_CATCHUP_PAGES: usize = 25;
    let delta_mutex = sync_delta_lock(data_dir, target_id);
    let _delta_guard = delta_mutex.lock().await;
    let cache = read_cache::EncryptedReadCache::open(data_dir.to_path_buf())?;
    let ca_bundle = profile_name
        .and_then(|p| gateway_client::resolve_profile_ca_bundle_path(data_dir, p))
        .or_else(|| gateway_client::resolve_debug_ca_bundle_path(Some(data_dir)));
    let client = http_client::EscurelHttpClient::with_config_and_ca(
        http_client::EscurelHttpClientConfig::default(),
        ca_bundle.as_deref(),
    )
    .map_err(|e| e.to_string())?;
    let mut token = initial_token;
    let mut cursor = explicit_cursor.clone().or_else(|| {
        cache
            .get_latest_offline(ws, target_id, "delta:inbox")
            .and_then(|e| e.cursor)
    });
    let mut expected_gen = initial_gen.unwrap_or_else(|| cache.invalidation_gen());
    let mut reset_on_expired = false;
    let mut all_new_events: Vec<Value> = Vec::new();
    let mut all_removed: Vec<String> = Vec::new();
    let mut pages_fetched = 0usize;

    loop {
        pages_fetched += 1;
        let mut result = client
            .fetch_sync_delta(base_url, ws, &token, cursor.as_deref(), page_limit)
            .await;

        // On typed 401 (normal 1h key-bound token expiry), ONLY allow falling back to
        // offline cache when refresh explicitly fails with RefreshError::Transport(_).
        let mut allow_stale_on_401 = false;
        if let Err(http_client::DeltaError::Unauthorized(_)) = result
            && let Some((ref prof_name, _, _)) = remote_refresh_info
        {
            let dd = data_dir.to_path_buf();
            let ws_r = ws.to_owned();
            let prof_r = prof_name.clone();
            let rejected_tok = token.clone();
            let refresh_res = tauri::async_runtime::spawn_blocking(move || {
                cli_bridge::ensure_fresh_remote_token_typed(
                    &dd,
                    &prof_r,
                    Some(&ws_r),
                    Some(&rejected_tok),
                    true,
                )
            })
            .await
            .map_err(|e| format!("background task failed: {e}"))?;
            match refresh_res {
                Ok(Some(fresh_tok)) => {
                    token = fresh_tok;
                    result = client
                        .fetch_sync_delta(base_url, ws, &token, cursor.as_deref(), page_limit)
                        .await;
                }
                Err(cli_bridge::RefreshError::Transport(_)) => {
                    allow_stale_on_401 = true;
                }
                _ => {}
            }
        }

        match result {
            Ok(delta) => {
                let last_acl_epoch = delta.acl_epoch;
                let _ = cache.invalidate_on_acl_change(ws, target_id, delta.acl_epoch);
                let prev = if cursor.is_some() {
                    cache
                        .get_with_freshness(ws, target_id, "delta:inbox", delta.acl_epoch, true)
                        .and_then(|e| e.value.as_array().cloned())
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                let mut merged = merge_delta_events(&prev, &delta.events, &delta.removed_event_ids);
                if merged.len() > 1000 {
                    let drop_n = merged.len() - 1000;
                    merged.drain(0..drop_n);
                }
                let wrote = cache.put_if_gen(
                    expected_gen,
                    ws,
                    target_id,
                    "delta:inbox",
                    serde_json::json!(merged),
                    delta.acl_epoch,
                    delta.acl_epoch,
                    Some(delta.next_cursor.clone()),
                )?;
                let next_cur = delta.next_cursor.clone();
                let progressed = cursor.as_deref() != Some(next_cur.as_str());
                all_new_events.extend(delta.events);
                all_removed.extend(delta.removed_event_ids);
                let last_cursor = next_cur.clone();
                let has_more = delta.has_more;
                if !wrote {
                    return Ok(serde_json::json!({
                        "workspace": delta.workspace,
                        "acl_epoch": last_acl_epoch,
                        "events": [],
                        "cached_events": [],
                        "removed_event_ids": [],
                        "next_cursor": "",
                        "has_more": false,
                        "offline_stale": false,
                    }));
                }
                if has_more && progressed && pages_fetched < MAX_CATCHUP_PAGES {
                    cursor = Some(next_cur);
                    continue;
                }
                return Ok(serde_json::json!({
                    "workspace": delta.workspace,
                    "acl_epoch": last_acl_epoch,
                    "events": all_new_events,
                    "cached_events": merged,
                    "removed_event_ids": all_removed,
                    "next_cursor": last_cursor,
                    "has_more": has_more,
                    "offline_stale": false,
                }));
            }
            Err(http_client::DeltaError::CursorExpired(msg)) => {
                let Some(new_gen) =
                    cache.clear_workspace_target_if_gen(expected_gen, ws, target_id)?
                else {
                    return Ok(serde_json::json!({
                        "workspace": ws,
                        "acl_epoch": 0,
                        "events": [],
                        "cached_events": [],
                        "removed_event_ids": [],
                        "next_cursor": "",
                        "has_more": false,
                        "offline_stale": false,
                    }));
                };
                if !reset_on_expired {
                    reset_on_expired = true;
                    expected_gen = new_gen;
                    cursor = None;
                    all_new_events.clear();
                    all_removed.clear();
                    continue;
                }
                return Ok(serde_json::json!({
                    "cursor_expired": true,
                    "message": msg,
                    "events": [],
                    "offline_stale": false,
                }));
            }
            Err(http_client::DeltaError::Forbidden(err)) => {
                let _ = cache.invalidate_on_revocation(target_id);
                return Err(err);
            }
            Err(http_client::DeltaError::Unauthorized(err)) if !allow_stale_on_401 => {
                let _ = cache.invalidate_on_revocation(target_id);
                return Err(err);
            }
            Err(
                http_client::DeltaError::Transport(err)
                | http_client::DeltaError::Unauthorized(err),
            ) => {
                if let Some(cached) = cache.get_latest_offline(ws, target_id, "delta:inbox") {
                    return Ok(serde_json::json!({
                        "workspace": ws,
                        "acl_epoch": cached.acl_epoch,
                        "events": cached.value,
                        "next_cursor": cached.cursor,
                        "has_more": false,
                        "offline_stale": true,
                        "cached_at_ms": cached.cached_at_ms,
                    }));
                }
                return Err(err);
            }
        }
    }
}

#[tauri::command]
async fn sync_delta_cached_cmd(
    data_dir_cache: tauri::State<'_, LocalDataDirCache>,
    target_id: String,
    workspace: String,
    since_cursor: Option<String>,
    limit: Option<usize>,
) -> Result<Value, String> {
    let cached_dir = data_dir_cache.0.lock().ok().and_then(|g| g.clone());
    let tid = target_id.clone();
    let ws = workspace.clone();
    let (data_dir, base_url, token, remote_refresh_info, cache_identity, initial_gen) =
        tauri::async_runtime::spawn_blocking(move || {
            let data_dir = resolve_data_dir_from_cache(cached_dir)?;
            // Hold profile_store_lock while snapshotting profile + token + invalidation_gen
            // (preserving lock order: profile_store_lock -> cache / gen_map).
            let store_lock = profiles::profile_store_lock(&data_dir);
            let _sguard = store_lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let profiles = cli_bridge::load_remote_gateways(&data_dir)?;
            let (url, tok, refresh_info, cache_id) =
                match cli_bridge::resolve_gateway_target(&tid, &profiles)? {
                    cli_bridge::GatewayTarget::Local => {
                        let u = cli_bridge::read_server_lock_url(&data_dir)?;
                        let tp =
                            local_token_override_path().unwrap_or_else(|| data_dir.join("token"));
                        let t = std::fs::read_to_string(&tp)
                            .map_err(|_| "local token unavailable".to_owned())?
                            .trim()
                            .to_owned();
                        (u, t, None, None)
                    }
                    cli_bridge::GatewayTarget::Remote(p) => {
                        let tf = p
                            .token_file
                            .ok_or_else(|| "remote token missing".to_owned())?;
                        let t = std::fs::read_to_string(&tf)
                            .map_err(|_| "remote token unavailable".to_owned())?
                            .trim()
                            .to_owned();
                        let p_store = profiles::ProfileStore::new(data_dir.clone());
                        let (r_info, tid_opt) = p_store
                            .load()
                            .ok()
                            .and_then(|list| {
                                let rec = list.into_iter().find(|r| r.name == p.name)?;
                                let tid_opt = rec.token_id.clone();
                                let ri = if rec.refresh_supported {
                                    Some((
                                        rec.name.clone(),
                                        rec.token_id.unwrap_or_else(|| rec.name.clone()),
                                        tf.clone(),
                                    ))
                                } else {
                                    None
                                };
                                Some((ri, tid_opt))
                            })
                            .unwrap_or((None, None));
                        let cache_id = tid_opt.or(Some(tf));
                        let normalized_url = cli_bridge::validate_remote_gateway_url(&p.url)
                            .and_then(|v| {
                                cli_bridge::normalize_remote_base_and_suffix(
                                    &v,
                                    p.workspace.as_deref(),
                                )
                            })
                            .map(|(b, _)| b)
                            .unwrap_or(p.url);
                        (normalized_url, t, r_info, cache_id)
                    }
                };
            let initial_gen = read_cache::EncryptedReadCache::open(data_dir.clone())
                .map(|c| c.invalidation_gen())
                .unwrap_or(0);
            Ok::<_, String>((data_dir, url, tok, refresh_info, cache_id, initial_gen))
        })
        .await
        .map_err(|e| format!("background task failed: {e}"))??;

    let scoped_target_id = pairing_cache_scope(&target_id, &base_url, cache_identity.as_deref());
    let bare_profile = target_id.strip_prefix("remote:");
    sync_delta_catchup(SyncDeltaRequest {
        data_dir: &data_dir,
        target_id: &scoped_target_id,
        profile_name: bare_profile,
        ws: &ws,
        base_url: &base_url,
        initial_token: token,
        remote_refresh_info,
        explicit_cursor: since_cursor,
        page_limit: limit.unwrap_or(200).clamp(1, 200),
        initial_gen: Some(initial_gen),
    })
    .await
}

#[tauri::command]
fn cancel_pending_pair_cmd(pending_state: tauri::State<'_, PendingPairState>) {
    if let Ok(mut guard) = pending_state.0.lock() {
        *guard = None;
    }
}

#[tauri::command]
async fn pair_from_uri_cmd(
    app: AppHandle,
    data_dir_cache: tauri::State<'_, LocalDataDirCache>,
    target_state: tauri::State<'_, ActiveTargetState>,
    pending_state: tauri::State<'_, PendingPairState>,
    preview_id: String,
    uri: String,
    confirmed: bool,
) -> Result<Value, String> {
    if !confirmed {
        return Err("pairing confirmation required before connecting".to_owned());
    }
    // Bind confirmation strictly to the immutable previewed URI held in Rust so
    // a compromised WebView or overlapping deep link cannot swap targets at tap time.
    let parsed = {
        let mut guard = pending_state
            .0
            .lock()
            .map_err(|_| "pairing state unavailable".to_owned())?;
        let Some(pending) = guard.take() else {
            return Err("no pending pairing preview; scan the QR code again".to_owned());
        };
        if pending.preview_id != preview_id || pending.uri != uri {
            return Err("pairing confirmation did not match the previewed link".to_owned());
        }
        pending.parsed
    };
    let cached_dir = data_dir_cache.0.lock().ok().and_then(|g| g.clone());
    let cached_dir_for_key = cached_dir.clone();
    let dev_key = tauri::async_runtime::spawn_blocking(move || {
        let data_dir = resolve_data_dir_from_cache(cached_dir_for_key)?;
        let key_store = device_keys::FileDeviceKeyStore::new(data_dir.join("device.key"));
        device_keys::DeviceSigningKeypair::load_or_create(&key_store)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))??;
    let Some(expected_owner_fp) = parsed.owner_key_thumbprint.as_deref() else {
        return Err(
            "pairing link is missing the desktop owner-key pin; generate a fresh QR code on your desktop"
                .to_owned(),
        );
    };
    let client = http_client::EscurelHttpClient::new().map_err(|e| e.to_string())?;
    let exchange_resp = client
        .exchange_pairing_code_with_proof_and_pin(
            &parsed.url,
            &parsed.workspace,
            &parsed.code,
            Some(&parsed.label),
            Some(&dev_key),
            Some(expected_owner_fp),
        )
        .await
        .map_err(|e| e.to_string())?;
    let label = parsed.label.clone();
    let url = parsed.url.clone();
    let (active_id, workspace, meta) = tauri::async_runtime::spawn_blocking(move || {
        let data_dir = resolve_data_dir_from_cache(cached_dir)?;
        cli_bridge::save_paired_gateway_profile_with_exchange(&data_dir, &parsed, &exchange_resp)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))??;

    if let Ok(mut guard) = target_state.0.lock() {
        *guard = active_id.clone();
    }
    let _ = start_ws_push_subscription(&app, Some(workspace.clone()), true);
    Ok(serde_json::json!({
        "active_target": active_id,
        "workspace": workspace,
        "label": label,
        "url": url,
        "remote_gateways": meta,
    }))
}

// ---------------------------------------------------------------------------
// Desktop-only state & commands
// ---------------------------------------------------------------------------

/// Paths the user chose in a native dialog or got back from a backup. The
/// WebView may reveal these in addition to the known Escurel folders.
#[cfg(not(mobile))]
#[derive(Default)]
struct UserPickedPaths(std::sync::Mutex<Vec<PathBuf>>);

#[cfg(not(mobile))]
impl UserPickedPaths {
    fn remember(&self, path: PathBuf) {
        if let Ok(mut paths) = self.0.lock()
            && !paths.contains(&path)
        {
            paths.push(path);
        }
    }

    fn snapshot(&self) -> Vec<PathBuf> {
        self.0.lock().map(|p| p.clone()).unwrap_or_default()
    }
}

#[cfg(not(mobile))]
#[derive(Default)]
struct SyncLoginManager {
    generation: AtomicU64,
    active_cancel: std::sync::Mutex<Option<Arc<AtomicBool>>>,
}

#[cfg(not(mobile))]
#[derive(Default)]
struct SyncMigrationManager {
    in_progress: AtomicBool,
}

#[cfg(not(mobile))]
struct MigrationGuard<'a>(&'a AtomicBool);

#[cfg(not(mobile))]
impl Drop for MigrationGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

#[cfg(not(mobile))]
fn current_exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
}

#[cfg(not(mobile))]
fn resolve_home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .or_else(|| std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()))
        .map(PathBuf::from)
}

#[cfg(not(mobile))]
fn resolve_bin() -> Result<PathBuf, String> {
    cli_bridge::find_escurel_binary(&ProcessEnv, current_exe_dir().as_deref()).ok_or_else(|| {
        "escurel CLI binary not found (set ESCUREL_BIN or install escurel)".to_owned()
    })
}

#[cfg(not(mobile))]
#[tauri::command]
async fn get_snapshot(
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

#[cfg(not(mobile))]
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
        cli_bridge::run_init(&bin, &workspace, &pack, sync_path.as_deref()).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[cfg(not(mobile))]
#[tauri::command]
async fn run_up_cmd(app: AppHandle) -> Result<Value, String> {
    let res = tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_up(&bin).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))??;
    resume_gateway_link_after_daemon_start(&app).await;
    Ok(res)
}

#[cfg(not(mobile))]
#[tauri::command]
async fn run_down_cmd(app: AppHandle) -> Result<Value, String> {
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

#[cfg(test)]
fn sanitize_notification_text(raw: &str, max_chars: usize) -> String {
    raw.chars()
        .map(|c| {
            if c == '\r' || c == '\n' || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(max_chars)
        .collect()
}

#[cfg(not(mobile))]
#[tauri::command]
async fn notify_desktop_cmd(app: AppHandle, title: String, body: String) -> Result<(), String> {
    if let Some(nm) = app.try_state::<notifications::NotificationManager>() {
        nm.notify_runner_fallback(&app, &title, &body);
    }
    Ok(())
}

#[cfg(not(mobile))]
#[tauri::command]
async fn get_notification_prefs_cmd(
    app: AppHandle,
    data_dir_cache: tauri::State<'_, LocalDataDirCache>,
) -> Result<notifications::NotificationPrefs, String> {
    let cached_dir = data_dir_cache.0.lock().ok().and_then(|g| g.clone());
    let data_dir = resolve_data_dir_from_cache(cached_dir)?;
    let nm = app.state::<notifications::NotificationManager>();
    nm.init_if_needed(&data_dir);
    Ok(nm.prefs())
}

#[cfg(not(mobile))]
#[tauri::command]
async fn set_notification_prefs_cmd(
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

#[cfg(not(mobile))]
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn start_runner_cmd(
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

#[cfg(not(mobile))]
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn save_runner_config_cmd(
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

#[cfg(not(mobile))]
#[tauri::command]
async fn stop_runner_cmd(force: Option<bool>) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_runner_stop(&bin, force.unwrap_or(false)).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[cfg(not(mobile))]
#[tauri::command]
async fn run_workspace_use_cmd(name: String) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_workspace_use(&bin, &name).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[cfg(not(mobile))]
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

#[cfg(not(mobile))]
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

#[cfg(not(mobile))]
fn file_path_to_string(fp: FilePath) -> String {
    fp.as_path()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| fp.to_string())
}

#[cfg(not(mobile))]
#[tauri::command]
async fn pick_folder_cmd(
    app: AppHandle,
    default_path: Option<String>,
) -> Result<Option<String>, String> {
    let mut dialog = app.dialog().file().set_title("Choose Folder");
    if let Some(p) = default_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let expanded = cli_bridge::expand_tilde(p, &ProcessEnv);
        if expanded.is_dir() {
            dialog = dialog.set_directory(expanded);
        }
    }
    let (tx, rx) = std::sync::mpsc::channel();
    dialog.pick_folder(move |choice| {
        let _ = tx.send(choice);
    });
    let picked = tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten())
        .await
        .map_err(|e| format!("folder dialog task failed: {e}"))?;
    let state = app.state::<UserPickedPaths>();
    for choice in picked.iter() {
        state.remember(PathBuf::from(file_path_to_string(choice.clone())));
    }
    Ok(picked.map(file_path_to_string))
}

#[cfg(not(mobile))]
#[tauri::command]
async fn pick_files_cmd(
    app: AppHandle,
    default_path: Option<String>,
) -> Result<Vec<String>, String> {
    let mut dialog = app.dialog().file().set_title("Choose Files").add_filter(
        "Documents",
        &["pdf", "docx", "pptx", "xlsx", "md", "markdown", "txt"],
    );
    if let Some(p) = default_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let expanded = cli_bridge::expand_tilde(p, &ProcessEnv);
        if expanded.is_dir() {
            dialog = dialog.set_directory(expanded);
        }
    }
    let (tx, rx) = std::sync::mpsc::channel();
    dialog.pick_files(move |choices| {
        let _ = tx.send(choices);
    });
    let picked = tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten())
        .await
        .map_err(|e| format!("file dialog task failed: {e}"))?;
    let state = app.state::<UserPickedPaths>();
    for choice in picked.iter().flatten() {
        state.remember(PathBuf::from(file_path_to_string(choice.clone())));
    }
    Ok(picked
        .unwrap_or_default()
        .into_iter()
        .map(file_path_to_string)
        .collect())
}

#[tauri::command]
fn get_proxy_settings_cmd() -> Result<proxy_settings::ProxySettingsView, String> {
    require_desktop_command("get_proxy_settings_cmd")?;
    proxy_settings::get_proxy_settings()
}

#[tauri::command]
fn save_proxy_settings_cmd(
    input: proxy_settings::ProxySettingsInput,
) -> Result<proxy_settings::ProxySettingsView, String> {
    require_desktop_command("save_proxy_settings_cmd")?;
    proxy_settings::save_proxy_settings(input)
}

#[tauri::command]
fn clear_proxy_password_cmd() -> Result<proxy_settings::ProxySettingsView, String> {
    require_desktop_command("clear_proxy_password_cmd")?;
    proxy_settings::clear_proxy_password()
}

#[tauri::command]
async fn test_proxy_connection_cmd(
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

#[cfg(mobile)]
#[tauri::command]
fn set_android_system_proxy_cmd(
    host: Option<String>,
    port: u16,
    exclusions: Vec<String>,
    is_pac: bool,
) {
    proxy_settings::update_android_system_proxy(host, port, exclusions, is_pac);
}

#[cfg(not(mobile))]
#[tauri::command]
async fn pick_ca_bundle_file_cmd(app: AppHandle) -> Result<Option<String>, String> {
    let dialog = app
        .dialog()
        .file()
        .set_title("Choose Additional Root Certificate")
        .add_filter("PEM Certificates", &["pem", "crt", "cer"]);
    let (tx, rx) = std::sync::mpsc::channel();
    dialog.pick_file(move |choice| {
        let _ = tx.send(choice);
    });
    let picked = tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten())
        .await
        .map_err(|e| format!("certificate file dialog task failed: {e}"))?;
    let state = app.state::<UserPickedPaths>();
    for choice in picked.iter() {
        state.remember(PathBuf::from(file_path_to_string(choice.clone())));
    }
    Ok(picked.map(file_path_to_string))
}

#[cfg(not(mobile))]
#[tauri::command]
async fn pick_key_file_cmd(app: AppHandle) -> Result<Option<String>, String> {
    let dialog = app.dialog().file().set_title("Choose API Key File");
    let (tx, rx) = std::sync::mpsc::channel();
    dialog.pick_file(move |choice| {
        let _ = tx.send(choice);
    });
    let picked = tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten())
        .await
        .map_err(|e| format!("key file dialog task failed: {e}"))?;
    let state = app.state::<UserPickedPaths>();
    for choice in picked.iter() {
        state.remember(PathBuf::from(file_path_to_string(choice.clone())));
    }
    Ok(picked.map(file_path_to_string))
}

#[cfg(not(mobile))]
#[tauri::command]
async fn pick_backup_archive_cmd(
    app: AppHandle,
    default_path: Option<String>,
) -> Result<Option<String>, String> {
    let mut dialog = app
        .dialog()
        .file()
        .set_title("Choose Backup Archive")
        .add_filter("Backup Archives", &["gz", "tgz"]);
    if let Some(p) = default_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let expanded = cli_bridge::expand_tilde(p, &ProcessEnv);
        if expanded.is_dir() {
            dialog = dialog.set_directory(expanded);
        }
    }
    let (tx, rx) = std::sync::mpsc::channel();
    dialog.pick_file(move |choice| {
        let _ = tx.send(choice);
    });
    let picked = tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten())
        .await
        .map_err(|e| format!("backup dialog task failed: {e}"))?;
    let state = app.state::<UserPickedPaths>();
    for choice in picked.iter() {
        state.remember(PathBuf::from(file_path_to_string(choice.clone())));
    }
    Ok(picked.map(file_path_to_string))
}

#[cfg(not(mobile))]
#[tauri::command]
async fn save_api_key_and_set_embedding_cmd(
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
async fn run_restore_cmd(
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
async fn run_uninstall_dry_run_cmd() -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_uninstall_dry_run(&bin).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[cfg(not(mobile))]
#[tauri::command]
async fn get_runtime_details_cmd(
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

#[cfg(not(mobile))]
#[tauri::command]
async fn read_log_tail_cmd(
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

/// Expand a WebView-supplied path and list the locations it may point into.
#[cfg(not(mobile))]
async fn openable_path_request(
    app: &AppHandle,
    path: &str,
) -> Result<(PathBuf, Vec<PathBuf>), String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("path is empty".to_owned());
    }
    let expanded = cli_bridge::expand_tilde(trimmed, &ProcessEnv);
    let cached_dir = app
        .state::<LocalDataDirCache>()
        .0
        .lock()
        .ok()
        .and_then(|g| g.clone());
    let picked = app.state::<UserPickedPaths>().snapshot();
    tauri::async_runtime::spawn_blocking(move || {
        let status = resolve_bin()
            .ok()
            .and_then(|bin| cli_bridge::run_status(&bin).ok());
        let data_dir = resolve_data_dir_from_cache(cached_dir).ok();
        let mut roots = cli_bridge::openable_roots(
            data_dir.as_deref(),
            status.as_ref(),
            TargetOs::current(),
            &ProcessEnv,
        );
        roots.extend(picked);
        (expanded, roots)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))
}

#[cfg(not(mobile))]
#[tauri::command]
async fn reveal_path_cmd(app: AppHandle, path: String) -> Result<(), String> {
    let (requested, roots) = openable_path_request(&app, &path).await?;
    let existing = cli_bridge::resolve_openable_path(&requested, &roots)?;
    let opener = app.opener();
    if existing == requested && opener.reveal_item_in_dir(&existing).is_ok() {
        return Ok(());
    }
    // Only ever open a folder: opening a file could run it.
    let folder = if existing.is_dir() {
        existing.as_path()
    } else {
        existing.parent().unwrap_or(&existing)
    };
    opener
        .open_path(folder.to_string_lossy().into_owned(), None::<&str>)
        .map_err(|e| format!("failed to open folder: {e}"))
}

#[cfg(not(mobile))]
#[tauri::command]
async fn check_update_cmd() -> Result<UpdateCheckResult, String> {
    tauri::async_runtime::spawn_blocking(move || cli_bridge::check_latest_release_version(None))
        .await
        .map_err(|e| format!("background task failed: {e}"))
}

#[cfg(not(mobile))]
#[tauri::command]
async fn run_doctor_cmd() -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_doctor(&bin).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[cfg(not(mobile))]
#[tauri::command]
async fn run_backup_cmd(app: AppHandle, workspace: Option<String>) -> Result<Value, String> {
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
async fn run_connect_cmd(client: String) -> Result<Value, String> {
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
async fn set_autostart_cmd(app: AppHandle, enabled: bool) -> Result<bool, String> {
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

#[cfg(not(mobile))]
#[tauri::command]
async fn get_sync_status_cmd(workspace: Option<String>) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_sync_status(&bin, workspace.as_deref()).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[cfg(not(mobile))]
#[tauri::command]
async fn trigger_sync_now_cmd(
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

#[cfg(not(mobile))]
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn sync_login_start_cmd(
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

#[cfg(not(mobile))]
#[tauri::command]
fn sync_login_cancel_cmd(login_mgr: tauri::State<'_, SyncLoginManager>) -> Result<bool, String> {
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

#[cfg(not(mobile))]
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn preview_sync_migration_cmd(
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

#[cfg(not(mobile))]
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn migrate_sync_cmd(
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

#[cfg(not(mobile))]
#[tauri::command]
async fn recover_sync_migration_cmd(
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

#[cfg(not(mobile))]
#[derive(Default)]
struct PendingSendToPaths(std::sync::Mutex<Vec<String>>);

#[cfg(not(mobile))]
impl PendingSendToPaths {
    fn push_all(&self, paths: Vec<PathBuf>) -> Vec<String> {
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

#[cfg(not(mobile))]
#[tauri::command]
fn take_pending_send_to_cmd(
    pending: tauri::State<'_, PendingSendToPaths>,
) -> Result<Vec<String>, String> {
    Ok(pending.take_all())
}

#[cfg(not(mobile))]
#[tauri::command]
async fn inspect_local_paths_cmd(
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

#[cfg(not(mobile))]
fn validate_send_to_mode_for_target(mode: &str, target_id: &str) -> Result<(), String> {
    if mode.trim() == "extract_index" && target_id.trim() != "local" {
        return Err(
            "Extract & Index is only available for your local knowledge base. Choose Convert to Markdown or Attach Original for remote targets."
                .to_owned(),
        );
    }
    Ok(())
}

#[cfg(not(mobile))]
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn execute_send_to_cmd(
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

#[cfg(not(mobile))]
#[tauri::command]
fn os_sendto_status_cmd() -> send_to::OsSendToStatus {
    send_to::os_sendto_status()
}

#[cfg(not(mobile))]
#[tauri::command]
async fn set_os_sendto_cmd(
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

#[cfg(not(mobile))]
#[tauri::command]
async fn mobile_status_cmd() -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_mobile_status(&bin).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[cfg(not(mobile))]
#[tauri::command]
async fn mobile_pair_cmd(
    workspace: String,
    url: Option<String>,
    label: Option<String>,
) -> Result<Value, String> {
    // Do NOT log pairing output, pair_uri, or QR SVG (contains a revocable bearer token).
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_mobile_pair(&bin, &workspace, url.as_deref(), label.as_deref())
            .map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[cfg(not(mobile))]
#[tauri::command]
async fn mobile_unpair_cmd(id: Option<String>, all: Option<bool>) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_mobile_unpair(&bin, id.as_deref(), all.unwrap_or(false))
            .map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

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
        .manage(PendingPairState::default())
        .manage(WsPushManager::default())
        .plugin(tauri_plugin_opener::init());

    #[cfg(not(mobile))]
    let builder = builder
        .manage(PendingGatewaySasState::default())
        .manage(gateway_supervisor::GatewaySupervisorState::default())
        .manage(tray::TrayPhoneStatus::default())
        .manage(UserPickedPaths::default())
        .manage(PendingSendToPaths::default())
        .manage(SyncLoginManager::default())
        .manage(SyncMigrationManager::default())
        .manage(notifications::NotificationManager::default())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            tray::show_main_window(app);
            let paths = send_to::extract_launch_file_paths(&args, Some(Path::new(&cwd)));
            if !paths.is_empty() {
                let added = app.state::<PendingSendToPaths>().push_all(paths);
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
                let _ = app.state::<PendingSendToPaths>().push_all(launch_paths);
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
            get_snapshot,
            mcp_call_cmd,
            set_remote_gateway_cmd,
            clear_remote_gateway_cmd,
            set_active_target_cmd,
            subscribe_push_cmd,
            unsubscribe_push_cmd,
            notify_desktop_cmd,
            get_notification_prefs_cmd,
            set_notification_prefs_cmd,
            run_init_cmd,
            run_up_cmd,
            run_down_cmd,
            start_runner_cmd,
            save_runner_config_cmd,
            stop_runner_cmd,
            run_workspace_use_cmd,
            run_workspace_add_cmd,
            run_ingest_cmd,
            save_api_key_and_set_embedding_cmd,
            pick_folder_cmd,
            pick_files_cmd,
            pick_key_file_cmd,
            pick_ca_bundle_file_cmd,
            get_proxy_settings_cmd,
            save_proxy_settings_cmd,
            clear_proxy_password_cmd,
            test_proxy_connection_cmd,
            pick_backup_archive_cmd,
            run_restore_cmd,
            run_uninstall_dry_run_cmd,
            get_runtime_details_cmd,
            read_log_tail_cmd,
            reveal_path_cmd,
            check_update_cmd,
            run_doctor_cmd,
            run_backup_cmd,
            run_connect_cmd,
            set_autostart_cmd,
            get_sync_status_cmd,
            trigger_sync_now_cmd,
            sync_login_start_cmd,
            sync_login_cancel_cmd,
            preview_sync_migration_cmd,
            migrate_sync_cmd,
            recover_sync_migration_cmd,
            open_external_url_cmd,
            platform_info_cmd,
            outbox_enqueue_text_cmd,
            outbox_enqueue_file_cmd,
            outbox_enqueue_staged_file_cmd,
            outbox_discard_staged_file_cmd,
            outbox_list_cmd,
            outbox_flush_cmd,
            mobile_status_cmd,
            mobile_pair_cmd,
            mobile_unpair_cmd,
            preview_pair_uri_cmd,
            cancel_pending_pair_cmd,
            poll_pair_status_cmd,
            gateway_status_cmd,
            gateway_set_reachable_cmd,
            gateway_set_workspaces_cmd,
            gateway_pair_start_cmd,
            gateway_pair_confirm_cmd,
            gateway_pair_cancel_cmd,
            gateway_unpair_cmd,
            gateway_oauth_start_cmd,
            sync_delta_cached_cmd,
            pair_from_uri_cmd,
            take_pending_send_to_cmd,
            inspect_local_paths_cmd,
            execute_send_to_cmd,
            os_sendto_status_cmd,
            set_os_sendto_cmd,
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
            get_snapshot,
            mcp_call_cmd,
            set_remote_gateway_cmd,
            clear_remote_gateway_cmd,
            set_active_target_cmd,
            subscribe_push_cmd,
            unsubscribe_push_cmd,
            open_external_url_cmd,
            platform_info_cmd,
            outbox_enqueue_text_cmd,
            outbox_enqueue_file_cmd,
            outbox_enqueue_staged_file_cmd,
            outbox_discard_staged_file_cmd,
            outbox_list_cmd,
            outbox_flush_cmd,
            preview_pair_uri_cmd,
            cancel_pending_pair_cmd,
            poll_pair_status_cmd,
            gateway_oauth_start_cmd,
            sync_delta_cached_cmd,
            set_android_system_proxy_cmd,
            pair_from_uri_cmd,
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
                        let added = app_handle.state::<PendingSendToPaths>().push_all(paths);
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
    use super::{
        SHARE_STAGING_DIR_NAME, consume_staged_share_file, discard_staged_share_file,
        sanitize_notification_text, validate_staged_share_filename, with_staged_share_file,
    };

    #[cfg(not(mobile))]
    #[test]
    fn desktop_gateway_pair_uses_stdin_never_argv_and_validates_purposes() {
        let pin_k = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAQ";
        let ok_pin = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let node_uri = format!(
            "https://gateway.escurel.io/pair#v=3&purpose=escurel.node&id=p1&c=SECRET_NEVER_ARGV&k={pin_k}&exp=4102444800"
        );
        let validated =
            super::validate_desktop_gateway_pair_uri(&node_uri).expect("valid v3 node link");
        assert_eq!(validated, node_uri);

        let args = super::build_gateway_pair_cli_args(
            std::path::Path::new("/var/tmp/confirm-1.flag"),
            Some("personal"),
            None,
            Some("solo-confirm"),
            None,
        );
        assert!(args.iter().any(|a| a == "--stdin"), "must pass --stdin");
        assert!(
            args.iter()
                .all(|a| !a.contains("SECRET_NEVER_ARGV") && !a.contains("#v=3")),
            "pairing URI/secret must NEVER appear in CLI argv: {args:?}"
        );

        let comp_uri = format!(
            "https://my-mac.ts.net/pair#v=3&purpose=escurel.companion&id=p2&c=COMP_SECRET&ok={ok_pin}&exp=4102444800"
        );
        let comp_err = super::validate_desktop_gateway_pair_uri(&comp_uri).unwrap_err();
        assert_eq!(
            comp_err,
            datazoo_link_core::PAIRING_LINK_V3_COMPANION_REFUSAL_MESSAGE
        );
        assert!(!comp_err.contains("COMP_SECRET"));

        let legacy_comp_err = super::validate_desktop_gateway_pair_uri(
            "escurel://pair?url=https%3A%2F%2Fmy-mac.ts.net&ws=personal&code=LEGACY_COMP",
        )
        .unwrap_err();
        assert_eq!(
            legacy_comp_err,
            datazoo_link_core::PAIRING_LINK_V3_COMPANION_REFUSAL_MESSAGE
        );

        let v4_err = super::validate_desktop_gateway_pair_uri(&format!(
            "https://gateway.escurel.io/pair#v=4&purpose=escurel.node&id=p1&c=abc&k={pin_k}&exp=4102444800"
        ))
        .unwrap_err();
        assert_eq!(v4_err, datazoo_link_core::PAIRING_LINK_V3_UPDATE_MESSAGE);

        let bearer_err = super::validate_desktop_gateway_pair_uri(
            "escurel-pair://v2?origin=https%3A%2F%2Fgateway.escurel.io&token=perm_secret",
        )
        .unwrap_err();
        assert!(bearer_err.contains("bearer token"));

        for encoded_token in [
            "escurel-pair://v2?origin=https%3A%2F%2Fgateway.escurel.io&%74oken=perm_secret",
            "escurel-pair://v2?origin=https%3A%2F%2Fgateway.escurel.io&TOKEN=perm_secret",
        ] {
            let err = super::validate_desktop_gateway_pair_uri(encoded_token).unwrap_err();
            assert!(
                err.contains("bearer token"),
                "expected bearer token error for {encoded_token}: {err}"
            );
        }
    }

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

    #[test]
    fn sanitize_notification_text_strips_controls_collapses_spaces_and_caps() {
        assert_eq!(
            sanitize_notification_text("  Run\r\nfailed:\t  claude\u{0007}login  ", 120),
            "Run failed: claude login"
        );
        assert_eq!(sanitize_notification_text("abcdefghij", 5), "abcde");
    }

    #[test]
    fn staged_share_filename_rejects_traversal_and_bad_names() {
        assert!(validate_staged_share_filename("abc-123.bin").is_ok());
        assert!(validate_staged_share_filename("../secret.bin").is_err());
        assert!(validate_staged_share_filename("sub/file.bin").is_err());
        assert!(validate_staged_share_filename("a\\b.bin").is_err());
        assert!(validate_staged_share_filename("file.txt").is_err());
        assert!(validate_staged_share_filename("").is_err());
    }

    #[test]
    fn consume_staged_share_file_reads_deletes_and_enforces_cap() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(SHARE_STAGING_DIR_NAME);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("11111111-2222-3333-4444-555555555555.bin");
        std::fs::write(&file, b"hello share").unwrap();

        let bytes =
            consume_staged_share_file(tmp.path(), "11111111-2222-3333-4444-555555555555.bin", 64)
                .unwrap();
        assert_eq!(bytes, b"hello share");
        assert!(!file.exists());

        let big = dir.join("big-file.bin");
        std::fs::write(&big, vec![0u8; 65]).unwrap();
        let big_err = consume_staged_share_file(tmp.path(), "big-file.bin", 64).unwrap_err();
        assert!(
            big_err.starts_with("File is too large"),
            "unexpected size error: {big_err}"
        );
        assert!(
            big.exists(),
            "oversized staged file must not be deleted on validation error before explicit discard"
        );
        discard_staged_share_file(tmp.path(), "big-file.bin").unwrap();
        assert!(!big.exists());

        #[cfg(unix)]
        {
            let outside = tmp.path().join("outside.bin");
            std::fs::write(&outside, b"nope").unwrap();
            let link = dir.join("link.bin");
            std::os::unix::fs::symlink(&outside, &link).unwrap();
            assert!(consume_staged_share_file(tmp.path(), "link.bin", 64).is_err());
            assert!(outside.exists());
        }
    }

    #[test]
    fn staged_share_file_preserved_on_enqueue_error_and_deleted_on_success() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(SHARE_STAGING_DIR_NAME);
        std::fs::create_dir_all(&dir).unwrap();
        let name = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee.bin";
        let file = dir.join(name);
        std::fs::write(&file, b"keep until enqueued").unwrap();

        let err = with_staged_share_file(tmp.path(), name, 64, |_bytes| {
            Err::<(), String>("simulated outbox failure".to_owned())
        });
        assert!(err.is_err());
        assert!(file.exists(), "staged file must survive enqueue failure");
        assert_eq!(std::fs::read(&file).unwrap(), b"keep until enqueued");

        let ok = with_staged_share_file(tmp.path(), name, 64, |bytes| Ok(bytes.len()));
        assert_eq!(ok.unwrap(), b"keep until enqueued".len());
        assert!(
            !file.exists(),
            "staged file must be deleted after enqueue succeeds"
        );
    }

    #[test]
    fn discard_staged_share_file_deletes_safely_and_rejects_symlinks() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(SHARE_STAGING_DIR_NAME);
        std::fs::create_dir_all(&dir).unwrap();
        let name = "bbbbbbbb-cccc-dddd-eeee-ffffffffffff.bin";
        let file = dir.join(name);
        std::fs::write(&file, b"temp").unwrap();

        discard_staged_share_file(tmp.path(), name).unwrap();
        assert!(!file.exists());
        // Discarding a missing file is idempotent.
        discard_staged_share_file(tmp.path(), name).unwrap();
        assert!(discard_staged_share_file(tmp.path(), "../escape.bin").is_err());

        #[cfg(unix)]
        {
            let outside = tmp.path().join("keep.bin");
            std::fs::write(&outside, b"safe").unwrap();
            let link = dir.join("sym.bin");
            std::os::unix::fs::symlink(&outside, &link).unwrap();
            assert!(discard_staged_share_file(tmp.path(), "sym.bin").is_err());
            assert!(outside.exists());
        }
    }

    #[tokio::test]
    async fn sync_delta_catchup_saves_all_pages_prunes_removed_and_invalidates_static_401() {
        use crate::{SyncDeltaRequest, read_cache, sync_delta_catchup};
        use serde_json::Value;
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path().to_path_buf();

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            let reply = |status: &str, body: Value| {
                let s = body.to_string();
                format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{s}",
                    s.len()
                )
            };
            // Request 1: page 1 (events 1..=50, has_more: true)
            let (mut s1, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let _ = s1.read(&mut buf).await;
            let page1: Vec<Value> = (1..=50)
                .map(|i| serde_json::json!({ "event_id": format!("evt-{i:03}") }))
                .collect();
            let _ = s1
                .write_all(
                    reply(
                        "200 OK",
                        serde_json::json!({
                            "workspace": "personal",
                            "acl_epoch": 7,
                            "events": page1,
                            "removed_event_ids": [],
                            "next_cursor": "v1:7:50",
                            "has_more": true
                        }),
                    )
                    .as_bytes(),
                )
                .await;

            // Request 2: page 2 (events 51..=65, has_more: false)
            let (mut s2, _) = listener.accept().await.unwrap();
            let _ = s2.read(&mut buf).await;
            let page2: Vec<Value> = (51..=65)
                .map(|i| serde_json::json!({ "event_id": format!("evt-{i:03}") }))
                .collect();
            let _ = s2
                .write_all(
                    reply(
                        "200 OK",
                        serde_json::json!({
                            "workspace": "personal",
                            "acl_epoch": 7,
                            "events": page2,
                            "removed_event_ids": [],
                            "next_cursor": "v1:7:65",
                            "has_more": false
                        }),
                    )
                    .as_bytes(),
                )
                .await;

            // Request 3: incremental sync resuming from persisted v1:7:65 prunes evt-001.
            let (mut s3, _) = listener.accept().await.unwrap();
            let n3 = s3.read(&mut buf).await.unwrap();
            let req3 = String::from_utf8_lossy(&buf[..n3]);
            assert!(
                req3.contains("since_cursor=v1%3A7%3A65"),
                "must resume from persisted cursor v1:7:65, got: {req3}"
            );
            let _ = s3
                .write_all(
                    reply(
                        "200 OK",
                        serde_json::json!({
                            "workspace": "personal",
                            "acl_epoch": 7,
                            "events": [],
                            "removed_event_ids": ["evt-001"],
                            "next_cursor": "v1:7:65",
                            "has_more": false
                        }),
                    )
                    .as_bytes(),
                )
                .await;

            // Request 4: static-token 401 -> MUST invalidate cache and return Err!
            let (mut s4, _) = listener.accept().await.unwrap();
            let _ = s4.read(&mut buf).await;
            let _ = s4
                .write_all(
                    reply(
                        "401 Unauthorized",
                        serde_json::json!({ "error": "unauthorized" }),
                    )
                    .as_bytes(),
                )
                .await;
        });

        let base_url = format!("http://{addr}");
        let r1 = sync_delta_catchup(SyncDeltaRequest {
            data_dir: &data_dir,
            target_id: "remote:mac",
            profile_name: None,
            ws: "personal",
            base_url: &base_url,
            initial_token: "static-tok".to_owned(),
            remote_refresh_info: None,
            explicit_cursor: None,
            page_limit: 50,
            initial_gen: None,
        })
        .await
        .unwrap();
        let cached1 = r1["cached_events"].as_array().unwrap();
        assert_eq!(
            cached1.len(),
            65,
            "catch-up must save all 65 events across both pages"
        );
        assert_eq!(cached1.last().unwrap()["event_id"], "evt-065");

        // Second call with explicit_cursor=None resumes from v1:7:65 and prunes evt-001.
        let r2 = sync_delta_catchup(SyncDeltaRequest {
            data_dir: &data_dir,
            target_id: "remote:mac",
            profile_name: None,
            ws: "personal",
            base_url: &base_url,
            initial_token: "static-tok".to_owned(),
            remote_refresh_info: None,
            explicit_cursor: None,
            page_limit: 50,
            initial_gen: None,
        })
        .await
        .unwrap();
        let cached2 = r2["cached_events"].as_array().unwrap();
        assert_eq!(cached2.len(), 64);
        assert!(cached2.iter().all(|e| e["event_id"] != "evt-001"));

        // Static-token 401 must return Err AND wipe cache (never serve stale data!).
        let r3 = sync_delta_catchup(SyncDeltaRequest {
            data_dir: &data_dir,
            target_id: "remote:mac",
            profile_name: None,
            ws: "personal",
            base_url: &base_url,
            initial_token: "static-tok".to_owned(),
            remote_refresh_info: None,
            explicit_cursor: None,
            page_limit: 50,
            initial_gen: None,
        })
        .await;
        assert!(
            r3.is_err(),
            "static-token 401 must return Err, never stale cache"
        );
        let cache = read_cache::EncryptedReadCache::open(data_dir).unwrap();
        assert!(
            cache
                .get_latest_offline("personal", "remote:mac", "delta:inbox")
                .is_none(),
            "static-token 401 must wipe cached entries"
        );
        srv.await.unwrap();
    }

    #[tokio::test]
    async fn post_refresh_401_wipes_cache_instead_of_serving_stale() {
        use crate::{SyncDeltaRequest, read_cache, sync_delta_catchup};
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path().to_path_buf();
        let tok_file = data_dir.join("mac.tok");
        std::fs::write(&tok_file, "tok-1").unwrap();

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base_url = format!("http://{addr}");

        let store = crate::profiles::ProfileStore::new(data_dir.clone());
        store
            .upsert(crate::profiles::ProfileRecord {
                name: "mac".to_owned(),
                url: base_url.clone(),
                workspace: Some("personal".to_owned()),
                token_file: Some(tok_file.to_string_lossy().into_owned()),
                label: Some("Mac".to_owned()),
                token_id: Some("dev-1".to_owned()),
                owner_node: Some("node-1".to_owned()),
                owner_signing_pubkey_b64: Some("pub".to_owned()),
                hpke_public_key_b64: None,
                hpke_thumbprint: None,
                expires_at_unix: Some(1),
                refresh_supported: true,
            })
            .unwrap();

        // Seed cache before refresh-still-401 sequence.
        let cache = read_cache::EncryptedReadCache::open(data_dir.clone()).unwrap();
        let scoped = crate::pairing_cache_scope("remote:mac", &base_url, Some("dev-1"));
        cache
            .put(
                "personal",
                &scoped,
                "delta:inbox",
                serde_json::json!([{ "event_id": "evt-secret" }]),
                1,
                1,
                Some("v1:1:1".to_owned()),
            )
            .unwrap();

        let srv = tokio::spawn(async move {
            let reply = |status: &str, body: &str| {
                format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
            };
            let mut buf = [0u8; 4096];
            // 1) delta -> 401
            let (mut s1, _) = listener.accept().await.unwrap();
            let _ = s1.read(&mut buf).await;
            let _ = s1
                .write_all(reply("401 Unauthorized", "{\"error\":\"unauthorized\"}").as_bytes())
                .await;
            // 2) refresh -> 200 (returns a new token)
            let (mut s2, _) = listener.accept().await.unwrap();
            let _ = s2.read(&mut buf).await;
            let rf_body = serde_json::json!({
                "id": "dev-1",
                "label": "Mac",
                "workspace": "personal",
                "role": "device",
                "expires_at_unix": 4_102_444_800u64,
                "token": "tok-2",
                "refresh_supported": true
            })
            .to_string();
            let _ = s2.write_all(reply("200 OK", &rf_body).as_bytes()).await;
            // 3) retried delta -> STILL 401!
            let (mut s3, _) = listener.accept().await.unwrap();
            let _ = s3.read(&mut buf).await;
            let _ = s3
                .write_all(reply("401 Unauthorized", "{\"error\":\"unauthorized\"}").as_bytes())
                .await;
        });

        let res = sync_delta_catchup(SyncDeltaRequest {
            data_dir: &data_dir,
            target_id: &scoped,
            profile_name: Some("mac"),
            ws: "personal",
            base_url: &base_url,
            initial_token: "tok-1".to_owned(),
            remote_refresh_info: Some((
                "mac".to_owned(),
                "dev-1".to_owned(),
                tok_file.to_string_lossy().into_owned(),
            )),
            explicit_cursor: None,
            page_limit: 200,
            initial_gen: None,
        })
        .await;
        assert!(
            res.is_err(),
            "post-refresh 401 must return Err, never stale cache"
        );
        assert!(
            cache
                .get_latest_offline("personal", &scoped, "delta:inbox")
                .is_none(),
            "post-refresh 401 must wipe cached entries"
        );
        srv.await.unwrap();
    }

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

    #[test]
    fn platform_info_includes_real_version_and_build_number() {
        let mut expected_version = None;
        let mut expected_build = None;
        for raw in include_str!("../mobile-version.properties").lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                match k.trim() {
                    "versionName" => expected_version = Some(v.trim()),
                    "versionCode" => expected_build = Some(v.trim()),
                    _ => {}
                }
            }
        }
        let expected_version = expected_version.expect("versionName in mobile-version.properties");
        let expected_build = expected_build.expect("versionCode in mobile-version.properties");
        let build_num: u64 = expected_build
            .parse()
            .expect("versionCode must be a positive integer");
        assert!(
            build_num > 1_000_000,
            "Android versionCode ({build_num}) must stay > 1000000 so in-place upgrades over legacy 1.0.0 Tauri builds never hit INSTALL_FAILED_VERSION_DOWNGRADE"
        );

        let info = super::platform_info_cmd();
        assert_eq!(info["version"].as_str(), Some(expected_version));
        assert_eq!(info["build"].as_str(), Some(expected_build));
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
            let mut seen = std::collections::HashSet::new();
            for entry in entries {
                assert!(
                    seen.insert(entry.as_str()),
                    "duplicate handler `{entry}` in generate_handler! block #{block_idx}"
                );
                assert!(
                    !REMOVED_COMMANDS.contains(&entry.as_str()),
                    "removed zero-caller/vulnerable command `{entry}` still registered in block #{block_idx}"
                );
            }
        }

        // Desktop block (0) must NOT register Android-only set_android_system_proxy_cmd;
        // mobile block (1) must register it once.
        assert!(
            !blocks[0]
                .iter()
                .any(|e| e == "set_android_system_proxy_cmd"),
            "set_android_system_proxy_cmd must not be registered on desktop"
        );
        assert_eq!(
            blocks[1]
                .iter()
                .filter(|e| e.as_str() == "set_android_system_proxy_cmd")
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

    #[tokio::test]
    async fn profile_name_validation_blocks_path_traversal() {
        for valid in ["gw-1234abcd-personal", "home_mac", "kb-1"] {
            assert!(
                crate::profiles::validate_profile_name(valid).is_ok(),
                "expected valid profile name {valid:?}"
            );
        }
        for invalid in ["", ".", "..", "../escape", "a/b", "a\\b", "gw.evil", "a\0b"] {
            assert!(
                crate::profiles::validate_profile_name(invalid).is_err(),
                "expected invalid profile name {invalid:?} to be rejected"
            );
        }

        // Verify resolve_profile_ca_bundle_path never escapes data_dir via `../`.
        let root = tempfile::tempdir().unwrap();
        let data_dir = root.path().join("app");
        std::fs::create_dir_all(&data_dir).unwrap();
        let fake_ca = root.path().join("evil-ca.pem");
        std::fs::write(&fake_ca, "-----BEGIN CERTIFICATE-----\n").unwrap();
        let trap_oauth = root.path().join("oauth-escape.json");
        std::fs::write(
            &trap_oauth,
            serde_json::json!({
                "gateway_url": "https://evil.example",
                "workspace": "personal",
                "client_id": "c",
                "access_token": "secret",
                "ca_bundle_path": fake_ca.display().to_string(),
            })
            .to_string(),
        )
        .unwrap();
        // `data_dir.join("oauth-../escape.json")` would resolve to `root/oauth-escape.json`
        // if profile_name were not validated; verify it is rejected cleanly.
        assert_eq!(
            crate::gateway_client::resolve_profile_ca_bundle_path(&data_dir, "../escape"),
            None
        );

        // Verify sync_delta_catchup rejects traversal profile_name before touching disk/network.
        let err = crate::sync_delta_catchup(crate::SyncDeltaRequest {
            data_dir: &data_dir,
            target_id: "remote:../escape",
            profile_name: Some("../escape"),
            ws: "personal",
            base_url: "http://127.0.0.1:9",
            initial_token: "tok".to_owned(),
            remote_refresh_info: None,
            explicit_cursor: None,
            page_limit: 50,
            initial_gen: None,
        })
        .await
        .expect_err("traversal profile_name must be rejected");
        assert!(
            err.contains("invalid gateway profile name"),
            "unexpected error: {err}"
        );
    }

    #[tokio::test]
    async fn interactive_oauth_resignin_clears_stale_tofu_pin_and_allows_rotated_desktop_key() {
        use base64::Engine as _;
        use base64::engine::general_purpose::URL_SAFE_NO_PAD;
        use escurel_offline_drop::HpkeKeypair;
        use p256::ecdsa::SigningKey;
        use p256::elliptic_curve::rand_core::OsRng;

        let tmp = tempfile::tempdir().unwrap();
        let dd = tmp.path();
        let gw_url = "https://gw.escurel.test";
        let account_sub = "u_alice_123";
        let workspace = "personal";
        let profile_name =
            crate::gateway_client::gateway_profile_name_for_account(gw_url, account_sub, workspace);

        // 1) Seed an existing OAuth session & profile pinned to OLD desktop keys (gen=1) + custom CA.
        let old_hpke = HpkeKeypair::generate("node-old", 1).unwrap();
        let old_desc = old_hpke.public_descriptor();
        let old_owner_sk = SigningKey::random(&mut OsRng);
        let old_owner_pk = URL_SAFE_NO_PAD.encode(
            old_owner_sk
                .verifying_key()
                .to_encoded_point(false)
                .as_bytes(),
        );
        let old_target = crate::gateway_client::OfflineDropTarget {
            gateway_url: gw_url.to_owned(),
            tenant_id: "t_acme".to_owned(),
            node_id: "node-old".to_owned(),
            enrollment_gen: 1,
            enc_kid: old_desc.enc_kid.clone(),
            hpke_public_key_b64url: old_desc.public_key_b64url.clone(),
            workspace: workspace.to_owned(),
        };
        let old_session = crate::gateway_client::StoredOAuthSession {
            gateway_url: gw_url.to_owned(),
            workspace: workspace.to_owned(),
            client_id: "old-client".to_owned(),
            access_token: "old-access".to_owned(),
            refresh_token: Some("old-refresh".to_owned()),
            expires_at_unix: Some(4_102_444_800),
            ca_bundle_path: Some("/custom/ca.pem".to_owned()),
            drop_target: Some(old_target),
            owner_signing_pubkey_b64: Some(old_owner_pk.clone()),
            account_sub: Some(account_sub.to_owned()),
            sender_registered_for_gen: Some(1),
        };
        let oauth_path = dd.join(format!("oauth-{profile_name}.json"));
        old_session.save_0600(&oauth_path).unwrap();
        let store = crate::profiles::ProfileStore::new(dd.to_path_buf());
        store
            .upsert(crate::profiles::ProfileRecord {
                name: profile_name.clone(),
                url: gw_url.to_owned(),
                workspace: Some(workspace.to_owned()),
                token_file: None,
                label: Some("Old".to_owned()),
                token_id: None,
                owner_node: Some("node-old".to_owned()),
                owner_signing_pubkey_b64: Some(old_owner_pk),
                hpke_public_key_b64: Some(old_desc.public_key_b64url),
                hpke_thumbprint: Some(old_desc.enc_kid),
                expires_at_unix: None,
                refresh_supported: true,
            })
            .unwrap();

        // 2) Perform explicit interactive OAuth re-sign-in.
        let pkce = crate::gateway_client::create_pkce_session(
            gw_url,
            workspace,
            "new-client",
            "http://127.0.0.1:45555/callback",
        )
        .unwrap();
        let new_tokens = crate::gateway_client::OAuthTokenSet {
            access_token: "new-access".to_owned(),
            refresh_token: Some("new-refresh".to_owned()),
            expires_in: Some(3600),
            scope: Some("mcp ingest drop".to_owned()),
            token_type: Some("Bearer".to_owned()),
        };
        let (saved_name, saved_session) = super::persist_interactive_oauth_signin(
            dd,
            &pkce,
            &new_tokens,
            account_sub,
            None,
            1_700_000_000,
        )
        .unwrap();
        assert_eq!(saved_name, profile_name);
        assert_eq!(
            saved_session.ca_bundle_path.as_deref(),
            Some("/custom/ca.pem"),
            "custom CA bundle path must be preserved across re-sign-in"
        );
        assert!(
            saved_session.drop_target.is_none(),
            "stale drop_target MUST be cleared on interactive OAuth re-sign-in"
        );
        assert!(
            saved_session.owner_signing_pubkey_b64.is_none(),
            "stale owner_signing_pubkey_b64 MUST be cleared on interactive OAuth re-sign-in"
        );
        assert!(
            saved_session.sender_registered_for_gen.is_none(),
            "stale sender_registered_for_gen MUST be cleared on interactive OAuth re-sign-in"
        );

        let rec = store
            .load()
            .unwrap()
            .into_iter()
            .find(|r| r.name == profile_name)
            .unwrap();
        assert!(rec.owner_node.is_none());
        assert!(rec.owner_signing_pubkey_b64.is_none());
        assert!(rec.hpke_public_key_b64.is_none());
        assert!(rec.hpke_thumbprint.is_none());

        // 3) Pinning rotated NEW desktop keys (gen=2) MUST succeed cleanly (no TOFU mismatch loop!).
        let new_hpke = HpkeKeypair::generate("node-new", 2).unwrap();
        let new_desc = new_hpke.public_descriptor();
        let new_owner_sk = SigningKey::random(&mut OsRng);
        let new_owner_pk = URL_SAFE_NO_PAD.encode(
            new_owner_sk
                .verifying_key()
                .to_encoded_point(false)
                .as_bytes(),
        );
        let rotated = crate::gateway_client::ValidatedDropKeyDescriptor {
            drop_target: crate::gateway_client::OfflineDropTarget {
                gateway_url: gw_url.to_owned(),
                tenant_id: "t_acme".to_owned(),
                node_id: "node-new".to_owned(),
                enrollment_gen: 2,
                enc_kid: new_desc.enc_kid,
                hpke_public_key_b64url: new_desc.public_key_b64url,
                workspace: workspace.to_owned(),
            },
            owner_signing_pubkey_b64: new_owner_pk.clone(),
            sender_registered: true,
        };
        crate::gateway_client::tofu_pin_drop_key(dd, &profile_name, &rotated)
            .await
            .expect("TOFU pin after interactive OAuth re-sign-in must accept rotated desktop keys");
        let after = crate::gateway_client::StoredOAuthSession::load(&oauth_path).unwrap();
        assert_eq!(after.drop_target.as_ref().unwrap().node_id, "node-new");
        assert_eq!(after.drop_target.as_ref().unwrap().enrollment_gen, 2);
        assert_eq!(
            after.owner_signing_pubkey_b64.as_deref(),
            Some(new_owner_pk.as_str())
        );
        assert_eq!(after.sender_registered_for_gen, Some(2));
    }

    #[test]
    fn with_staged_share_file_oversized_returns_plain_english_mb_and_preserves_file() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(SHARE_STAGING_DIR_NAME);
        std::fs::create_dir_all(&dir).unwrap();
        let name = "oversized-staged.bin";
        let file = dir.join(name);
        let oversized_len = (14.2 * 1024.0 * 1024.0) as usize;
        std::fs::write(&file, vec![0u8; oversized_len]).unwrap();

        let err = with_staged_share_file(
            tmp.path(),
            name,
            crate::outbox::DEFAULT_MAX_BLOB_BYTES,
            |_bytes| Ok(()),
        )
        .expect_err("oversized staged file must fail");

        assert_eq!(err, "File is too large (14.2 MB). Maximum size is 11 MB.");
        assert!(
            file.exists(),
            "staged file must NOT be deleted on size/metadata validation failure before explicit discard"
        );
    }

    #[cfg(not(mobile))]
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

    #[cfg(not(mobile))]
    #[test]
    fn build_gateway_pair_cli_args_supports_multi_kb_allow_workspaces() {
        let normalized = super::normalize_gateway_workspaces(&[
            "personal".to_owned(),
            "supplier-lead-times".to_owned(),
            "personal".to_owned(),
        ])
        .unwrap();
        assert_eq!(
            normalized,
            vec!["personal".to_owned(), "supplier-lead-times".to_owned()]
        );
        assert!(super::normalize_gateway_workspaces(&[]).is_err());
        assert!(super::normalize_gateway_workspaces(&["../escape".to_owned()]).is_err());

        let args = super::build_gateway_pair_cli_args(
            std::path::Path::new("/var/tmp/confirm-multi.flag"),
            Some("personal"),
            Some(&normalized),
            Some("solo-confirm"),
            None,
        );
        assert!(
            args.windows(2)
                .any(|w| w == ["--allow-workspace", "personal"])
        );
        assert!(
            args.windows(2)
                .any(|w| w == ["--allow-workspace", "supplier-lead-times"])
        );
        assert!(
            !args.iter().any(|a| a == "--workspace"),
            "explicit multi-KB allowlist should use --allow-workspace rather than single --workspace: {args:?}"
        );
    }
}
