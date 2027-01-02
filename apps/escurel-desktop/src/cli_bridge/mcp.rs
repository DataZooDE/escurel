//! OAuth token refresh, local/remote/target MCP JSON-RPC dispatch, and live digest polling.

use std::path::Path;

use serde_json::Value;

use super::paths::{parse_loopback_http_host_port, validate_workspace_name};
use super::targets::{
    GatewayTarget, RemoteGatewayProfile, read_server_lock_url, run_http_client_blocking_http,
    send_http_mcp_post_with_ca, send_loopback_mcp_post, split_url_authority_and_path,
    validate_remote_gateway_url,
};
use super::types::McpCallError;

fn profile_refresh_lock(profile_key: &str) -> std::sync::Arc<std::sync::Mutex<()>> {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};
    static LOCKS: OnceLock<Mutex<HashMap<String, Arc<Mutex<()>>>>> = OnceLock::new();
    let map = LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    Arc::clone(
        guard
            .entry(profile_key.to_owned())
            .or_insert_with(|| Arc::new(Mutex::new(()))),
    )
}

/// Typed error returned by [`ensure_fresh_remote_token_typed`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefreshError {
    /// Server definitively rejected the refresh proof with HTTP 401/403.
    Rejected(u16, String),
    /// Transient transport/network/5xx/429 failure — never treat as revocation.
    Transport(String),
    /// Local store/key/config failure.
    Local(String),
}

impl std::fmt::Display for RefreshError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Rejected(_, msg) | Self::Transport(msg) | Self::Local(msg) => f.write_str(msg),
        }
    }
}

/// Refresh a key-bound device's short-lived bearer token when expiring soon (`< 300s`)
/// or forced on HTTP `401`. Uses a per-profile mutex to deduplicate refreshes, reloads
/// `ProfileStore` under the shared store lock before updating ONLY this profile's
/// `expires_at_unix` (never clobbering concurrent profile edits), and returns typed errors.
pub fn ensure_fresh_remote_token_typed(
    data_dir: &Path,
    profile_name: &str,
    workspace_hint: Option<&str>,
    rejected_token: Option<&str>,
    force_refresh: bool,
) -> Result<Option<String>, RefreshError> {
    ensure_fresh_remote_token_bound(
        data_dir,
        profile_name,
        workspace_hint,
        rejected_token,
        None,
        None,
        None,
        force_refresh,
    )
}

/// Like [`ensure_fresh_remote_token_typed`], additionally binding the refresh to the
/// caller's expected `(token_id, base_url)` and enforcing an optional request timeout
/// so concurrent re-pairs can never leak a replacement token to an old URL and slow
/// refreshes cannot stall bounded fan-out callers past their deadline.
#[allow(clippy::too_many_arguments)]
pub fn ensure_fresh_remote_token_bound(
    data_dir: &Path,
    profile_name: &str,
    workspace_hint: Option<&str>,
    rejected_token: Option<&str>,
    expected_token_id: Option<&str>,
    expected_base_url: Option<&str>,
    timeout: Option<std::time::Duration>,
    force_refresh: bool,
) -> Result<Option<String>, RefreshError> {
    let lock_key = format!("{}::{profile_name}", data_dir.display());
    let prof_lock = profile_refresh_lock(&lock_key);
    let _guard = prof_lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    let store = crate::profiles::ProfileStore::new(data_dir.to_path_buf());
    let (device_id, token_file, expires_at_unix, workspace, raw_url, stripped_url) = {
        let store_lock = crate::profiles::profile_store_lock(data_dir);
        let _sguard = store_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let profiles = store.load().map_err(RefreshError::Local)?;
        let Some(rec) = profiles.iter().find(|p| p.name == profile_name) else {
            return Ok(None);
        };
        let oauth_path = data_dir.join(format!("oauth-{profile_name}.json"));
        if oauth_path.exists() {
            let tok_path = data_dir.join(format!("token-{profile_name}.txt"));
            let stored = crate::gateway_client::StoredOAuthSession::load(&oauth_path)
                .map_err(RefreshError::Local)?;
            if let Some(exp_url) = expected_base_url {
                let norm_exp = crate::gateway_client::normalize_gateway_url_key(exp_url);
                let norm_got =
                    crate::gateway_client::normalize_gateway_url_key(&stored.gateway_url);
                if norm_got != norm_exp {
                    return Ok(None);
                }
            }
            let ca_path = stored.ca_bundle_path.as_deref().map(Path::new);
            let client = crate::gateway_client::build_gateway_http_client(Some(data_dir), ca_path)
                .map_err(RefreshError::Local)?;
            let rejected_owned = rejected_token.map(str::to_owned);
            drop(_sguard);
            let run_fut = async {
                crate::gateway_client::ensure_fresh_access_token_with_mirror_opts(
                    &client,
                    &oauth_path,
                    Some(&tok_path),
                    force_refresh,
                    rejected_owned.as_deref(),
                )
                .await
            };
            let res = if let Ok(handle) = tokio::runtime::Handle::try_current() {
                tokio::task::block_in_place(|| handle.block_on(run_fut))
            } else {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|e| RefreshError::Local(format!("build tokio runtime: {e}")))?;
                rt.block_on(run_fut)
            };
            return match res {
                Ok(tok) => Ok(Some(tok)),
                Err(msg) => {
                    let low = msg.to_ascii_lowercase();
                    if low.contains("invalid_grant")
                        || low.contains("oauth refresh rejected")
                        || low.contains("http 401")
                        || low.contains("http 403")
                    {
                        let status = if low.contains("http 403") { 403 } else { 401 };
                        Err(RefreshError::Rejected(status, msg))
                    } else {
                        Err(RefreshError::Transport(msg))
                    }
                }
            };
        }
        if !rec.refresh_supported {
            return Ok(None);
        }
        let Some(device_id) = rec.token_id.clone() else {
            return Ok(None);
        };
        let Some(token_file) = rec.token_file.clone() else {
            return Ok(None);
        };
        let workspace = workspace_hint
            .or(rec.workspace.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| RefreshError::Local("missing workspace for token refresh".to_owned()))?
            .to_owned();
        let raw_url = rec.url.clone();
        let base_url = validate_remote_gateway_url(&rec.url).map_err(RefreshError::Local)?;
        let stripped = base_url
            .trim_end_matches('/')
            .strip_suffix("/mcp")
            .unwrap_or_else(|| base_url.trim_end_matches('/'))
            .to_owned();
        if expected_token_id.is_some_and(|exp| exp != device_id) {
            return Ok(None);
        }
        if expected_base_url.is_some_and(|exp| exp.trim_end_matches('/') != stripped) {
            return Ok(None);
        }
        (
            device_id,
            token_file,
            rec.expires_at_unix,
            workspace,
            raw_url,
            stripped,
        )
    };

    let now_unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let expiring_soon = expires_at_unix.is_some_and(|exp| exp <= now_unix.saturating_add(300));
    let current_tok = std::fs::read_to_string(&token_file)
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());

    // Skip redundant refresh if another thread already rotated past the rejected token.
    if let Some(ref cur) = current_tok
        && !expiring_soon
        && (!force_refresh || rejected_token.is_some_and(|bad| bad != cur))
    {
        return Ok(Some(cur.clone()));
    }

    let key_store = crate::device_keys::FileDeviceKeyStore::new(data_dir.join("device.key"));
    let dev_key = crate::device_keys::DeviceSigningKeypair::load_or_create(&key_store)
        .map_err(RefreshError::Local)?;
    let device_id_for_check = device_id.clone();
    let refreshed = run_http_client_blocking_http(|client| async move {
        let fut = client.refresh_device_token(&stripped_url, &workspace, &device_id, &dev_key);
        if let Some(dur) = timeout {
            tokio::time::timeout(dur, fut)
                .await
                .map_err(|_| crate::http_client::HttpMcpError {
                    message: "token refresh timed out".to_owned(),
                    code: None,
                    status: None,
                })?
        } else {
            fut.await
        }
    })
    .map_err(|e| match e.status {
        Some(code @ (401 | 403)) => RefreshError::Rejected(code, e.message),
        _ => RefreshError::Transport(e.message),
    })?;

    // Acquire profile_store_lock BEFORE writing the token file, then verify the
    // profile's (name, token_id, url, token_file) still match the record that
    // initiated this refresh so a concurrent re-pair can never be clobbered!
    {
        let store_lock = crate::profiles::profile_store_lock(data_dir);
        let _sguard = store_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut profiles = store.load().map_err(RefreshError::Local)?;
        let Some(rec) = profiles.iter_mut().find(|p| p.name == profile_name) else {
            return Ok(None);
        };
        let still_same_pairing = rec.token_id.as_deref() == Some(device_id_for_check.as_str())
            && rec.url == raw_url
            && rec.token_file.as_deref() == Some(token_file.as_str());
        if !still_same_pairing {
            return Ok(None);
        }
        crate::outbox::write_atomic_0600(Path::new(&token_file), refreshed.token.as_bytes())
            .map_err(RefreshError::Local)?;
        rec.expires_at_unix = Some(refreshed.expires_at_unix);
        store.save(&profiles).map_err(RefreshError::Local)?;
    }
    Ok(Some(refreshed.token))
}

pub fn ensure_fresh_remote_token(
    data_dir: &Path,
    profile_name: &str,
    workspace_hint: Option<&str>,
    force_refresh: bool,
) -> Result<Option<String>, String> {
    ensure_fresh_remote_token_typed(data_dir, profile_name, workspace_hint, None, force_refresh)
        .map_err(|e| e.to_string())
}

/// Send a JSON-RPC 2.0 MCP call strictly to the local loopback daemon using
/// the `server.lock` URL and local `0600` bearer token read inside Rust.
/// Never returns or leaks the raw bearer token in errors or output.
pub fn call_local_mcp(
    data_dir: &Path,
    token_path_override: Option<&Path>,
    workspace: Option<&str>,
    method: &str,
    params: Option<Value>,
) -> Result<Value, McpCallError> {
    let trimmed_method = method.trim();
    if trimmed_method.is_empty() || trimmed_method.chars().any(char::is_control) {
        return Err("invalid MCP method".to_owned().into());
    }

    let path = match workspace {
        Some(ws) => {
            validate_workspace_name(ws)?;
            format!("/w/{ws}/mcp")
        }
        None => "/mcp".to_owned(),
    };

    let base_url = read_server_lock_url(data_dir)?;
    let (host, port) = parse_loopback_http_host_port(&base_url)
        .ok_or_else(|| format!("refusing non-loopback or non-HTTP daemon URL: {base_url}"))?;

    let token_path = token_path_override
        .map(Path::to_path_buf)
        .unwrap_or_else(|| data_dir.join("token"));
    let raw_token = std::fs::read_to_string(&token_path)
        .map_err(|_| "local daemon bearer token is missing or unreadable".to_owned())?;
    let token = raw_token.trim();
    if token.is_empty() {
        return Err("local daemon bearer token is empty".to_owned().into());
    }

    let rpc_req = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": trimmed_method,
        "params": params.unwrap_or_else(|| serde_json::json!({})),
    });
    let req_body = serde_json::to_string(&rpc_req)
        .map_err(|e| format!("failed to serialize MCP request: {e}"))?;

    send_loopback_mcp_post(&host, port, &path, Some(token), &req_body)
}

pub(crate) fn normalize_remote_base_and_suffix(
    validated_base: &str,
    effective_ws: Option<&str>,
) -> Result<(String, String), String> {
    let trimmed = validated_base.trim_end_matches('/');
    let stripped = trimmed.strip_suffix("/mcp").unwrap_or(trimmed);
    let mcp_suffix = match effective_ws {
        Some(ws) => {
            validate_workspace_name(ws)?;
            format!("/w/{ws}/mcp")
        }
        None => "/mcp".to_owned(),
    };
    Ok((stripped.to_owned(), mcp_suffix))
}

/// Send a JSON-RPC 2.0 MCP call to a validated remote Team / Org gateway.
/// Reads the optional bearer token strictly inside Rust from `profile.token_file`
/// and redacts it from all error strings.
pub fn call_remote_mcp(
    profile: &RemoteGatewayProfile,
    workspace_override: Option<&str>,
    method: &str,
    params: Option<Value>,
) -> Result<Value, McpCallError> {
    let trimmed_method = method.trim();
    if trimmed_method.is_empty() || trimmed_method.chars().any(char::is_control) {
        return Err("invalid MCP method".to_owned().into());
    }

    let validated_base = validate_remote_gateway_url(&profile.url)?;
    let effective_ws = workspace_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            profile
                .workspace
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        });
    let (base_url, mcp_suffix) = normalize_remote_base_and_suffix(&validated_base, effective_ws)?;

    let token_owned = if let Some(tf) = profile
        .token_file
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let raw = std::fs::read_to_string(tf)
            .map_err(|_| "remote gateway bearer token file is missing or unreadable".to_owned())?;
        let trimmed = raw.trim().to_owned();
        if trimmed.is_empty() {
            return Err("remote gateway bearer token file is empty"
                .to_owned()
                .into());
        }
        Some(trimmed)
    } else {
        None
    };

    let rpc_req = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": trimmed_method,
        "params": params.unwrap_or_else(|| serde_json::json!({})),
    });

    if let Some(rest) = base_url.strip_prefix("http://") {
        let (authority, path_prefix) = split_url_authority_and_path(rest);
        let (host, port) = parse_loopback_http_host_port(&format!("http://{authority}"))
            .ok_or_else(|| {
                "refusing plain http:// remote gateway on non-loopback host".to_owned()
            })?;
        let req_body = serde_json::to_string(&rpc_req)
            .map_err(|e| format!("failed to serialize MCP request: {e}"))?;
        let full_path = format!("{}{mcp_suffix}", path_prefix.trim_end_matches('/'));
        send_loopback_mcp_post(&host, port, &full_path, token_owned.as_deref(), &req_body)
    } else {
        let _ = &mcp_suffix;
        let ca_bundle = profile
            .token_file
            .as_deref()
            .map(Path::new)
            .and_then(Path::parent)
            .and_then(|dir| {
                crate::gateway_client::resolve_profile_ca_bundle_path(dir, &profile.name)
            });
        send_http_mcp_post_with_ca(
            &base_url,
            effective_ws,
            token_owned.as_deref(),
            ca_bundle.as_deref(),
            &rpc_req,
        )
    }
}

/// Route an MCP call to either the Local Solo daemon or a Remote Team / Org gateway.
pub fn call_mcp_for_target(
    data_dir: &Path,
    local_token_override: Option<&Path>,
    target: &GatewayTarget,
    workspace: Option<&str>,
    method: &str,
    params: Option<Value>,
) -> Result<Value, McpCallError> {
    match target {
        GatewayTarget::Local => {
            call_local_mcp(data_dir, local_token_override, workspace, method, params)
        }
        GatewayTarget::Remote(profile) => {
            let target_key = format!("remote:{}", profile.name);
            let wipe_cache = || {
                if let Ok(cache) =
                    crate::read_cache::EncryptedReadCache::open(data_dir.to_path_buf())
                {
                    let _ = cache.invalidate_on_revocation(&target_key);
                }
            };
            if let Err(RefreshError::Rejected(code, msg)) =
                ensure_fresh_remote_token_typed(data_dir, &profile.name, workspace, None, false)
            {
                wipe_cache();
                return Err(McpCallError {
                    message: msg,
                    code: Some("auth_rejected".to_owned()),
                    status: Some(code),
                });
            }
            match call_remote_mcp(profile, workspace, method, params.clone()) {
                Ok(v) => Ok(v),
                Err(err) if err.status == Some(403) => {
                    wipe_cache();
                    Err(err)
                }
                Err(err) if err.status == Some(401) => {
                    match ensure_fresh_remote_token_typed(
                        data_dir,
                        &profile.name,
                        workspace,
                        None,
                        true,
                    ) {
                        Ok(Some(_)) => {
                            let retry = call_remote_mcp(profile, workspace, method, params);
                            if let Err(ref e) = retry
                                && matches!(e.status, Some(401 | 403))
                            {
                                wipe_cache();
                            }
                            retry
                        }
                        Err(RefreshError::Transport(_)) => Err(McpCallError {
                            message: err.message,
                            code: Some("refresh_transport".to_owned()),
                            status: err.status,
                        }),
                        _ => {
                            wipe_cache();
                            Err(err)
                        }
                    }
                }
                Err(err) => Err(err),
            }
        }
    }
}

fn fnv1a_64_update(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    hash
}

/// Compute a lightweight deterministic digest over optional `list_events` and `list_drafts`
/// payloads. Returns `None` when neither payload is available.
#[must_use]
pub fn compute_live_digest(
    events_result: Option<&Value>,
    drafts_result: Option<&Value>,
) -> Option<String> {
    compute_live_digest_with_inbox(events_result, drafts_result, None)
}

/// Compute a stable FNV-1a digest over `list_events`, `list_drafts`, and `list_inbox` responses.
pub fn compute_live_digest_with_inbox(
    events_result: Option<&Value>,
    drafts_result: Option<&Value>,
    inbox_result: Option<&Value>,
) -> Option<String> {
    if events_result.is_none() && drafts_result.is_none() && inbox_result.is_none() {
        return None;
    }
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    if let Some(ev) = events_result {
        hash = fnv1a_64_update(hash, b"E:");
        if let Ok(bytes) = serde_json::to_vec(ev) {
            hash = fnv1a_64_update(hash, &bytes);
        }
    }
    if let Some(dr) = drafts_result {
        hash = fnv1a_64_update(hash, b"|D:");
        if let Ok(bytes) = serde_json::to_vec(dr) {
            hash = fnv1a_64_update(hash, &bytes);
        }
    }
    if let Some(ib) = inbox_result {
        hash = fnv1a_64_update(hash, b"|I:");
        if let Ok(bytes) = serde_json::to_vec(ib) {
            hash = fnv1a_64_update(hash, &bytes);
        }
    }
    Some(format!("{hash:016x}"))
}

/// Poll lightweight `list_events` + `list_drafts` + `list_inbox` digest strictly in Rust for live UI updates.
#[must_use]
pub fn poll_live_digest_for_target(
    data_dir: &Path,
    local_token_override: Option<&Path>,
    target: &GatewayTarget,
    workspace: Option<&str>,
) -> Option<String> {
    let events = call_mcp_for_target(
        data_dir,
        local_token_override,
        target,
        workspace,
        "tools/call",
        Some(serde_json::json!({
            "name": "list_events",
            "arguments": {
                "label_skill": "escurel:run",
                "newest_first": true,
                "limit": 10
            }
        })),
    )
    .ok();
    let drafts = call_mcp_for_target(
        data_dir,
        local_token_override,
        target,
        workspace,
        "tools/call",
        Some(serde_json::json!({ "name": "list_drafts", "arguments": {} })),
    )
    .ok();
    let inbox = call_mcp_for_target(
        data_dir,
        local_token_override,
        target,
        workspace,
        "tools/call",
        Some(serde_json::json!({
            "name": "list_inbox",
            "arguments": { "limit": 10 }
        })),
    )
    .ok();
    compute_live_digest_with_inbox(events.as_ref(), drafts.as_ref(), inbox.as_ref())
}
