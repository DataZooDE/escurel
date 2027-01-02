//! Cross-platform Cloud Gateway OAuth 2.1 PKCE login and remote gateway profile/target commands.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;
use tauri::{AppHandle, Emitter as _, Manager as _};

use crate::cli_bridge::{
    self, GatewayTarget, ProcessEnv, RemoteGatewayMetadata, RemoteGatewayProfile,
};
use crate::{gateway_client, outbox, profiles, read_cache};

use super::{
    ActiveTargetState, LocalDataDirCache, resolve_data_dir_from_cache, start_ws_push_subscription,
    stop_ws_push_subscription,
};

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
pub(crate) async fn gateway_oauth_start_cmd(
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

#[tauri::command]
pub(crate) async fn set_remote_gateway_cmd(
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
pub(crate) async fn clear_remote_gateway_cmd(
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
pub(crate) async fn set_active_target_cmd(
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

#[cfg(test)]
mod tests {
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
}
