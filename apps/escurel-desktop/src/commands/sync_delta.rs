//! Cross-platform cached `/sync/delta` catch-up command and encrypted read-cache sync.

use std::path::Path;
use std::sync::Arc;

use serde_json::Value;

use super::{LocalDataDirCache, local_token_override_path, resolve_data_dir_from_cache};
use crate::{cli_bridge, gateway_client, http_client, profiles, read_cache};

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
pub(crate) async fn sync_delta_cached_cmd(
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

#[cfg(test)]
mod tests {
    use super::{SyncDeltaRequest, pairing_cache_scope, sync_delta_catchup};
    use crate::read_cache;

    #[tokio::test]
    async fn sync_delta_catchup_saves_all_pages_prunes_removed_and_invalidates_static_401() {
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
        let scoped = pairing_cache_scope("remote:mac", &base_url, Some("dev-1"));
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
        let err = sync_delta_catchup(SyncDeltaRequest {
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
}
