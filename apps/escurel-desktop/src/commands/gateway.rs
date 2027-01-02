//! Desktop Cloud Gateway status, reachability, multi-KB workspace allowlist,
//! SAS-verified node pairing, and unpair commands.

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::Value;
use tauri::{AppHandle, Manager as _};

use crate::gateway_link_supervisor::{
    desktop_data_dir, emit_gateway_status_changed, enrich_gateway_status, gateway_cli_bin,
    new_hidden_cli_command, query_gateway_status_raw, start_gateway_supervisor,
    stop_gateway_supervisor,
};
use crate::{cli_bridge, gateway_supervisor};

use super::{LocalDataDirCache, generate_preview_id, resolve_data_dir_from_cache};

struct PendingGatewaySas {
    pairing_id: String,
    confirm_flag: PathBuf,
    child: Arc<std::sync::Mutex<Option<std::process::Child>>>,
    cancelled: Arc<AtomicBool>,
}

#[derive(Default)]
pub(crate) struct PendingGatewaySasState(std::sync::Mutex<Option<PendingGatewaySas>>);

#[tauri::command]
pub(crate) async fn gateway_status_cmd(app: AppHandle) -> Result<Value, String> {
    let raw = tauri::async_runtime::spawn_blocking(query_gateway_status_raw)
        .await
        .map_err(|e| e.to_string())??;
    Ok(enrich_gateway_status(&app, raw))
}

#[tauri::command]
pub(crate) async fn gateway_set_reachable_cmd(
    app: AppHandle,
    enabled: bool,
) -> Result<Value, String> {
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

#[tauri::command]
pub(crate) async fn gateway_set_workspaces_cmd(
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

#[tauri::command]
pub(crate) async fn gateway_pair_start_cmd(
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

#[tauri::command]
pub(crate) async fn gateway_pair_confirm_cmd(app: AppHandle) -> Result<Value, String> {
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

#[tauri::command]
pub(crate) async fn gateway_pair_cancel_cmd(app: AppHandle) -> Result<Value, String> {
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

#[tauri::command]
pub(crate) async fn gateway_unpair_cmd(app: AppHandle) -> Result<Value, String> {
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

#[cfg(test)]
mod tests {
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
