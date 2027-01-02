//! Mobile companion commands: QR/URI pairing preview & exchange, platform
//! version info, Android system proxy bridge, and desktop-side Tailscale
//! companion pairing commands (`mobile_*_cmd`).

use std::time::Duration;

use serde_json::Value;
use tauri::AppHandle;

#[cfg(not(mobile))]
use super::resolve_bin;
use super::{
    ActiveTargetState, LocalDataDirCache, generate_preview_id, local_token_override_path,
    platform_os_name, resolve_data_dir_from_cache, start_ws_push_subscription,
};
use crate::{cli_bridge, device_keys, http_client, profiles};

struct PendingPair {
    preview_id: String,
    uri: String,
    parsed: profiles::PairUri,
}

#[derive(Default)]
pub(crate) struct PendingPairState(std::sync::Mutex<Option<PendingPair>>);

fn platform_version_string() -> &'static str {
    option_env!("ESCUREL_APP_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"))
}

fn platform_build_string() -> &'static str {
    option_env!("ESCUREL_BUILD_NUMBER").unwrap_or("")
}

#[tauri::command]
pub(crate) fn platform_info_cmd() -> Value {
    serde_json::json!({
        "os": platform_os_name(),
        "mobile": cfg!(mobile),
        "version": platform_version_string(),
        "build": platform_build_string(),
    })
}

#[tauri::command]
pub(crate) async fn preview_pair_uri_cmd(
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
pub(crate) async fn poll_pair_status_cmd(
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

#[tauri::command]
pub(crate) fn cancel_pending_pair_cmd(pending_state: tauri::State<'_, PendingPairState>) {
    if let Ok(mut guard) = pending_state.0.lock() {
        *guard = None;
    }
}

#[tauri::command]
pub(crate) async fn pair_from_uri_cmd(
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

#[cfg(mobile)]
#[tauri::command]
pub(crate) fn set_android_system_proxy_cmd(
    host: Option<String>,
    port: u16,
    exclusions: Vec<String>,
    is_pac: bool,
) {
    crate::proxy_settings::update_android_system_proxy(host, port, exclusions, is_pac);
}

#[cfg(not(mobile))]
#[tauri::command]
pub(crate) async fn mobile_status_cmd() -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_mobile_status(&bin).map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[cfg(not(mobile))]
#[tauri::command]
pub(crate) async fn mobile_pair_cmd(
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
pub(crate) async fn mobile_unpair_cmd(
    id: Option<String>,
    all: Option<bool>,
) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bin = resolve_bin()?;
        cli_bridge::run_mobile_unpair(&bin, id.as_deref(), all.unwrap_or(false))
            .map_err(|e| e.message)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[cfg(test)]
mod tests {
    #[test]
    fn platform_info_includes_real_version_and_build_number() {
        let mut expected_version = None;
        let mut expected_build = None;
        for raw in include_str!("../../mobile-version.properties").lines() {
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
}
