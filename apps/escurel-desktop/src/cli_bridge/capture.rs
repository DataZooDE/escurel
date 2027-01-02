//! Outbox summaries and `HttpCaptureSender` (online HTTP + HPKE offline-drop capture delivery).

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use super::mcp::ensure_fresh_remote_token;
use super::paths::parse_loopback_http_host_port;
use super::targets::{
    GatewayTarget, load_remote_gateways, read_server_lock_url, resolve_gateway_target,
    run_http_client_blocking_http, send_http_mcp_post_http, validate_remote_gateway_url,
};

/// Redacted outbox item returned to the WebView (never exposes `blob_path`, `body`, or tokens).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OutboxSummary {
    pub event_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    pub kind: crate::outbox::OutboxKind,
    pub title: String,
    pub mime: String,
    pub status: &'static str,
    pub delivery_state: crate::outbox::DeliveryState,
    pub delivery_label: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub index_state: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub attempts: u32,
    pub created_at_ms: u64,
}

impl OutboxSummary {
    #[must_use]
    pub fn from_item(item: &crate::outbox::OutboxItem) -> Self {
        let title = item
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                item.filename
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
            .or_else(|| {
                item.body
                    .as_deref()
                    .and_then(|b| b.lines().next())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or("Capture")
            .chars()
            .take(120)
            .collect();
        let mime = item
            .mime
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(match item.kind {
                crate::outbox::OutboxKind::Text => "text/plain",
                crate::outbox::OutboxKind::Blob => "application/octet-stream",
            })
            .to_owned();
        let status = if item.last_error.is_some() {
            "failed"
        } else {
            "queued"
        };
        Self {
            event_id: item.event_id.clone(),
            workspace: item.workspace.clone(),
            kind: item.kind,
            title,
            mime,
            status,
            delivery_state: item.delivery_state,
            delivery_label: item.delivery_state.plain_label(),
            action_label: item.action_label.clone(),
            index_state: item.index_state.clone(),
            error: item
                .last_error
                .as_deref()
                .map(crate::outbox::humanize_outbox_error),
            attempts: item.attempts,
            created_at_ms: item.created_at_ms,
        }
    }
}

/// Pure-Rust `CaptureSender` backed by `EscurelHttpClient` (local daemon or remote profile).
pub struct HttpCaptureSender {
    data_dir: PathBuf,
    local_token_override: Option<PathBuf>,
    default_target_id: String,
    source: &'static str,
}

impl HttpCaptureSender {
    #[must_use]
    pub fn new(
        data_dir: PathBuf,
        local_token_override: Option<PathBuf>,
        default_target_id: String,
    ) -> Self {
        Self {
            data_dir,
            local_token_override,
            default_target_id,
            source: if cfg!(mobile) { "mobile" } else { "desktop" },
        }
    }

    fn resolve_endpoint(
        &self,
        item: &crate::outbox::OutboxItem,
    ) -> Result<(String, Option<String>, Option<String>), String> {
        let profiles = load_remote_gateways(&self.data_dir).unwrap_or_default();
        let desired_target = item
            .target_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(self.default_target_id.as_str());
        let target = resolve_gateway_target(desired_target, &profiles)?;
        match target {
            GatewayTarget::Local => {
                let base_url = read_server_lock_url(&self.data_dir)?;
                let _ = parse_loopback_http_host_port(&base_url).ok_or_else(|| {
                    format!("refusing non-loopback or non-HTTP daemon URL: {base_url}")
                })?;
                let token_path = self
                    .local_token_override
                    .clone()
                    .unwrap_or_else(|| self.data_dir.join("token"));
                let raw = std::fs::read_to_string(&token_path)
                    .map_err(|_| "local daemon bearer token is missing or unreadable".to_owned())?;
                let tok = raw.trim().to_owned();
                if tok.is_empty() {
                    return Err("local daemon bearer token is empty".to_owned());
                }
                let ws = item
                    .workspace
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned);
                Ok((base_url, ws, Some(tok)))
            }
            GatewayTarget::Remote(profile) => {
                let validated = validate_remote_gateway_url(&profile.url)?;
                let stripped = validated
                    .trim_end_matches('/')
                    .strip_suffix("/mcp")
                    .unwrap_or_else(|| validated.trim_end_matches('/'))
                    .to_owned();
                let ws = item
                    .workspace
                    .as_deref()
                    .or(profile.workspace.as_deref())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned);
                let token = if let Some(tf) = profile
                    .token_file
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let raw = std::fs::read_to_string(tf).map_err(|_| {
                        "remote gateway bearer token file is missing or unreadable".to_owned()
                    })?;
                    let tok = raw.trim().to_owned();
                    if tok.is_empty() {
                        return Err("remote gateway bearer token file is empty".to_owned());
                    }
                    Some(tok)
                } else {
                    None
                };
                Ok((stripped, ws, token))
            }
        }
    }
}

impl crate::outbox::CaptureSender for HttpCaptureSender {
    fn send_text(&self, item: &crate::outbox::OutboxItem) -> Result<Value, String> {
        let (base_url, ws, token) = self.resolve_endpoint(item)?;
        let mut arguments = serde_json::Map::new();
        arguments.insert("event_id".to_owned(), Value::String(item.event_id.clone()));
        arguments.insert("source".to_owned(), Value::String(self.source.to_owned()));
        arguments.insert(
            "mime".to_owned(),
            Value::String(item.mime.as_deref().unwrap_or("text/plain").to_owned()),
        );
        arguments.insert(
            "body".to_owned(),
            Value::String(item.body.as_deref().unwrap_or("").to_owned()),
        );
        if let Some(title) = item
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            arguments.insert("title".to_owned(), Value::String(title.to_owned()));
        }
        let label_skill = item
            .label_skill
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("note");
        arguments.insert(
            "label_skill".to_owned(),
            Value::String(label_skill.to_owned()),
        );
        if let Some(conv) = item
            .conversation
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            arguments.insert(
                "provenance".to_owned(),
                serde_json::json!({ "conversation": conv }),
            );
        }
        let rpc_req = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "capture_event",
                "arguments": Value::Object(arguments),
            },
        });
        send_http_mcp_post_http(&base_url, ws.as_deref(), token.as_deref(), &rpc_req)
            .map_err(|e| e.message)
    }

    fn send_blob(&self, item: &crate::outbox::OutboxItem, bytes: Vec<u8>) -> Result<Value, String> {
        let (base_url, ws, token) = self.resolve_endpoint(item)?;
        let filename =
            crate::http_client::sanitize_filename(item.filename.as_deref().unwrap_or("upload.bin"));
        let mime = item
            .mime
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("application/octet-stream")
            .to_owned();
        let payload = crate::http_client::IngestUploadPayload {
            bytes,
            filename,
            mime,
            event_id: item.event_id.clone(),
            title: item.title.clone(),
            label_skill: item.label_skill.clone(),
        };
        run_http_client_blocking_http(|client| async move {
            client
                .ingest_upload(&base_url, ws.as_deref(), token.as_deref(), payload)
                .await
        })
        .map_err(|e| e.message)
    }
}

impl HttpCaptureSender {
    fn resolve_remote_profile_name(&self, item: &crate::outbox::OutboxItem) -> Option<String> {
        let desired = item
            .target_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(self.default_target_id.as_str());
        if desired.is_empty() || desired == "local" {
            return None;
        }
        Some(
            desired
                .strip_prefix("remote:")
                .unwrap_or(desired)
                .to_owned(),
        )
    }

    /// Resolve strict receipt verification policy for an outbox item's target.
    /// For fresh OAuth profiles without a pinned desktop key yet, automatically attempts
    /// zero-CLI bootstrap over `/w/{ws}/mcp` (TOFU-pinning only on an empty slot, never
    /// overwriting an existing different pin). Fails closed on key mismatch or partial pin.
    pub fn pinned_target(
        &self,
        item: &crate::outbox::OutboxItem,
    ) -> Result<crate::outbox::PinPolicy, String> {
        let Some(name) = self.resolve_remote_profile_name(item) else {
            return Ok(crate::outbox::PinPolicy::UnpinnedLocal);
        };
        let store = crate::profiles::ProfileStore::new(self.data_dir.clone());
        let profiles = store.load()?;
        let rec = profiles
            .into_iter()
            .find(|p| p.name == name)
            .ok_or_else(|| {
                "Your computer connection could not be found. Please sign in again.".to_owned()
            })?;
        let oauth_path = self.data_dir.join(format!("oauth-{name}.json"));
        if oauth_path.exists() {
            let stored = crate::gateway_client::StoredOAuthSession::load(&oauth_path)?;
            match (stored.drop_target, stored.owner_signing_pubkey_b64) {
                (Some(target), Some(signing_pubkey_b64)) => {
                    let expected_workspace = item
                        .workspace
                        .clone()
                        .or(Some(target.workspace))
                        .unwrap_or_else(|| "personal".to_owned());
                    return Ok(crate::outbox::PinPolicy::Pinned(
                        crate::outbox::PinnedTarget {
                            owner_node: target.node_id,
                            signing_pubkey_b64,
                            expected_workspace,
                        },
                    ));
                }
                (Some(_), None) | (None, Some(_)) => {
                    return Err(
                        "Your computer's security key is incomplete. Sign out in Settings and sign in again to reconnect."
                            .to_owned(),
                    );
                }
                (None, None) => {
                    let expected_workspace = item
                        .workspace
                        .clone()
                        .or_else(|| {
                            let ws = stored.workspace.trim();
                            if ws.is_empty() {
                                None
                            } else {
                                Some(ws.to_owned())
                            }
                        })
                        .unwrap_or_else(|| "personal".to_owned());
                    let data_dir = self.data_dir.clone();
                    let name_owned = name.clone();
                    let ws_opt = Some(expected_workspace.clone());
                    let boot_res = run_gateway_async_blocking(async move {
                        crate::gateway_client::bootstrap_and_pin_oauth_profile(
                            &data_dir,
                            &name_owned,
                            ws_opt.as_deref(),
                        )
                        .await
                    })?;
                    match boot_res {
                        Ok(crate::gateway_client::BootstrapDropKeyOutcome::Descriptor(
                            validated,
                        )) => {
                            return Ok(crate::outbox::PinPolicy::Pinned(
                                crate::outbox::PinnedTarget {
                                    owner_node: validated.drop_target.node_id,
                                    signing_pubkey_b64: validated.owner_signing_pubkey_b64,
                                    expected_workspace,
                                },
                            ));
                        }
                        Ok(
                            crate::gateway_client::BootstrapDropKeyOutcome::UnsupportedByDesktop,
                        ) => {
                            return Ok(crate::outbox::PinPolicy::UnpinnedOAuthOnline {
                                expected_workspace,
                            });
                        }
                        Ok(crate::gateway_client::BootstrapDropKeyOutcome::DesktopOffline) => {
                            return Err("Waiting for your computer to reconnect".to_owned());
                        }
                        Err(err) => return Err(err.to_string()),
                    }
                }
            }
        }
        let (Some(owner_node), Some(signing_pubkey_b64)) =
            (rec.owner_node, rec.owner_signing_pubkey_b64)
        else {
            if rec.refresh_supported {
                return Err(
                    "Your computer's security key is incomplete. Please reconnect your computer."
                        .to_owned(),
                );
            }
            return Ok(crate::outbox::PinPolicy::UnpinnedLocal);
        };
        let expected_workspace = item
            .workspace
            .clone()
            .or(rec.workspace)
            .unwrap_or_else(|| "personal".to_owned());
        Ok(crate::outbox::PinPolicy::Pinned(
            crate::outbox::PinnedTarget {
                owner_node,
                signing_pubkey_b64,
                expected_workspace,
            },
        ))
    }

    fn send_text_http(
        &self,
        item: &crate::outbox::OutboxItem,
    ) -> Result<Value, crate::http_client::HttpMcpError> {
        let (base_url, ws, token) =
            self.resolve_endpoint(item)
                .map_err(|e| crate::http_client::HttpMcpError {
                    message: e,
                    code: None,
                    status: None,
                })?;
        let mut arguments = serde_json::Map::new();
        arguments.insert("event_id".to_owned(), Value::String(item.event_id.clone()));
        arguments.insert("source".to_owned(), Value::String(self.source.to_owned()));
        arguments.insert(
            "mime".to_owned(),
            Value::String(item.mime.as_deref().unwrap_or("text/plain").to_owned()),
        );
        arguments.insert(
            "body".to_owned(),
            Value::String(item.body.as_deref().unwrap_or("").to_owned()),
        );
        if let Some(title) = item
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            arguments.insert("title".to_owned(), Value::String(title.to_owned()));
        }
        let label_skill = item
            .label_skill
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("note");
        arguments.insert(
            "label_skill".to_owned(),
            Value::String(label_skill.to_owned()),
        );
        if let Some(conv) = item
            .conversation
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            arguments.insert(
                "provenance".to_owned(),
                serde_json::json!({ "conversation": conv }),
            );
        }
        let rpc_req = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "capture_event",
                "arguments": Value::Object(arguments),
            },
        });
        send_http_mcp_post_http(&base_url, ws.as_deref(), token.as_deref(), &rpc_req)
    }

    fn send_blob_http(
        &self,
        item: &crate::outbox::OutboxItem,
        blob_path: &Path,
    ) -> Result<Value, crate::http_client::HttpMcpError> {
        let (base_url, ws, token) =
            self.resolve_endpoint(item)
                .map_err(|e| crate::http_client::HttpMcpError {
                    message: e,
                    code: None,
                    status: None,
                })?;
        let bytes = std::fs::read(blob_path).map_err(|e| crate::http_client::HttpMcpError {
            message: format!("failed to read staged blob for {}: {e}", item.event_id),
            code: None,
            status: None,
        })?;
        let filename =
            crate::http_client::sanitize_filename(item.filename.as_deref().unwrap_or("upload.bin"));
        let mime = item
            .mime
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("application/octet-stream")
            .to_owned();
        let payload = crate::http_client::IngestUploadPayload {
            bytes,
            filename,
            mime,
            event_id: item.event_id.clone(),
            title: item.title.clone(),
            label_skill: item.label_skill.clone(),
        };
        run_http_client_blocking_http(|client| async move {
            client
                .ingest_upload(&base_url, ws.as_deref(), token.as_deref(), payload)
                .await
        })
    }

    fn extract_receipt(val: &Value) -> Option<crate::device_keys::SignedCaptureReceipt> {
        let raw = val
            .get("receipt")
            .or_else(|| val.get("result").and_then(|r| r.get("receipt")))?;
        serde_json::from_value(raw.clone()).ok()
    }
    fn try_gateway_send(
        &self,
        item: &crate::outbox::OutboxItem,
        bytes: Vec<u8>,
        filename: String,
        mime: String,
    ) -> Option<Result<crate::outbox::SendOutcome, String>> {
        let name = self.resolve_remote_profile_name(item)?;
        let oauth_path = self.data_dir.join(format!("oauth-{name}.json"));
        if !oauth_path.exists() {
            return None;
        }
        let tok_path = self.data_dir.join(format!("token-{name}.txt"));
        let res = (|| -> Result<crate::outbox::SendOutcome, String> {
            let stored = crate::gateway_client::StoredOAuthSession::load(&oauth_path)?;
            let ca_path = stored.ca_bundle_path.as_deref().map(Path::new);
            let client =
                crate::gateway_client::build_gateway_http_client(Some(&self.data_dir), ca_path)?;
            let key_store =
                crate::device_keys::FileDeviceKeyStore::new(self.data_dir.join("device.key"));
            let _kp = crate::device_keys::DeviceSigningKeypair::load_or_create(&key_store)?;
            let sk_bytes = crate::device_keys::DeviceKeyStore::load(&key_store)?
                .ok_or_else(|| "device signing key missing".to_owned())?;
            let signing_key = p256::ecdsa::SigningKey::from_slice(&sk_bytes)
                .map_err(|e| format!("invalid device signing key: {e}"))?;
            let pub_sec1 = signing_key.verifying_key().to_encoded_point(false);
            let sender_device_id =
                escurel_offline_drop::derive_sender_device_id(pub_sec1.as_bytes())
                    .map_err(|e| e.to_string())?;
            let Some(sender_sub) = stored
                .account_sub
                .clone()
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
            else {
                return Err("Your sign-in expired. Please sign in again.".to_owned());
            };
            let payload_sha = crate::device_keys::sha256_hex(&bytes);
            if let Some(ref item_sha) = item.content_sha256
                && !item_sha.trim().is_empty()
                && !item_sha.eq_ignore_ascii_case(&payload_sha)
            {
                return Err(format!(
                    "staged payload hash mismatch for `{}`; refusing to send",
                    item.event_id
                ));
            }
            let effective_label_skill = if matches!(item.kind, crate::outbox::OutboxKind::Text) {
                item.label_skill.clone().or_else(|| Some("note".to_owned()))
            } else {
                item.label_skill.clone()
            };
            let cache_dir = self.data_dir.join("offline_drops");
            let req = crate::gateway_client::OfflineDropRequest {
                sender_device_id,
                sender_sub,
                event_id: item.event_id.clone(),
                filename,
                mime,
                bytes,
                label_skill: effective_label_skill,
                ttl_sec: 0,
            };

            let (mut target, owner_pk_opt) = match (
                stored.drop_target.clone(),
                stored.owner_signing_pubkey_b64.clone(),
            ) {
                (Some(t), Some(pk)) => (Some(t), Some(pk)),
                (None, None) => (None, None),
                _ => {
                    return Err(
                        "Your computer's security key is incomplete. Sign out in Settings and sign in again to reconnect."
                            .to_owned(),
                    );
                }
            };

            // Layer 1 (unpinned online workspace delivery for older desktops without bootstrap):
            // NEVER attempts an unencrypted offline drop; stays safely queued if desktop is offline.
            let Some(mut target) = target.take() else {
                let ws = item
                    .workspace
                    .clone()
                    .unwrap_or_else(|| stored.workspace.clone());
                let gw_url = stored.gateway_url.clone();
                let run_online_fut = async move {
                    let access_token =
                        crate::gateway_client::ensure_fresh_access_token_with_mirror(
                            &client,
                            &oauth_path,
                            Some(&tok_path),
                        )
                        .await?;
                    let outcome = match crate::gateway_client::send_capture_online_workspace(
                        &client,
                        &gw_url,
                        &ws,
                        &access_token,
                        &req,
                    )
                    .await
                    {
                        Err(crate::gateway_client::OnlineWorkspaceSendError::AuthRejected(
                            401,
                            _,
                        )) => {
                            let refreshed =
                                crate::gateway_client::ensure_fresh_access_token_with_mirror_opts(
                                    &client,
                                    &oauth_path,
                                    Some(&tok_path),
                                    true,
                                    Some(&access_token),
                                )
                                .await?;
                            crate::gateway_client::send_capture_online_workspace(
                                &client, &gw_url, &ws, &refreshed, &req,
                            )
                            .await
                            .map_err(|e| e.to_string())?
                        }
                        other => other.map_err(|e| e.to_string())?,
                    };
                    match outcome {
                        crate::gateway_client::GatewayCaptureOutcome::Online { body, .. } => {
                            let gw_rcpt = body
                                .get("receipt")
                                .filter(|v| v.get("sig").is_some())
                                .cloned();
                            let v1_rcpt = if gw_rcpt.is_none() {
                                Self::extract_receipt(&body)
                            } else {
                                None
                            };
                            Ok(crate::outbox::SendOutcome {
                                receipt: v1_rcpt,
                                gateway_owner_receipt: gw_rcpt,
                                index_state: None,
                            })
                        }
                        crate::gateway_client::GatewayCaptureOutcome::OfflineDrop(_) => {
                            Err("Waiting for your computer to reconnect".to_owned())
                        }
                    }
                };
                return run_gateway_async_blocking(run_online_fut)?;
            };

            if let Some(ref ws) = item.workspace {
                target.workspace = ws.clone();
            }
            let needs_sender_reg = stored.sender_registered_for_gen != Some(target.enrollment_gen);
            let data_dir = self.data_dir.clone();
            let name_owned = name.clone();
            let item_ws = item.workspace.clone();
            let run_fut = async move {
                // If this pinned profile was created before auto-sender registration, opportunistically
                // register this phone's sender key on online contact while verifying the desktop's
                // security key still matches our pin (never silently overwriting!).
                if needs_sender_reg
                    && !crate::gateway_client::has_cached_offline_drop(
                        Some(&cache_dir),
                        &target,
                        &req.event_id,
                    )
                    && let Err(
                        err @ crate::gateway_client::BootstrapDropKeyError::InvalidDescriptor(_),
                    ) = crate::gateway_client::bootstrap_and_pin_oauth_profile(
                        &data_dir,
                        &name_owned,
                        item_ws.as_deref(),
                    )
                    .await
                {
                    return Err(err.to_string());
                }

                let mut access_token =
                    crate::gateway_client::ensure_fresh_access_token_with_mirror(
                        &client,
                        &oauth_path,
                        Some(&tok_path),
                    )
                    .await?;
                let poll_terminal = |tok: &str| {
                    let client = client.clone();
                    let target = target.clone();
                    let ev_id = req.event_id.clone();
                    let owner_pk = owner_pk_opt.clone();
                    let p_sha = payload_sha.clone();
                    let cache_dir = cache_dir.clone();
                    let tok = tok.to_owned();
                    async move {
                        let Ok(rcpts_val) =
                            crate::gateway_client::fetch_drop_receipts(&client, &tok, &target, 0)
                                .await
                        else {
                            return Ok::<_, String>(None);
                        };
                        let Some(arr) = rcpts_val.get("receipts").and_then(Value::as_array) else {
                            return Ok(None);
                        };
                        for entry in arr {
                            let matches_ev = entry
                                .get("event_id")
                                .and_then(Value::as_str)
                                .is_some_and(|e| e == ev_id);
                            if !matches_ev {
                                continue;
                            }
                            let st = entry.get("status").and_then(Value::as_str).unwrap_or("");
                            if st == "acked"
                                && let Some(signed) = entry.get("signed_receipt")
                                && signed.is_object()
                            {
                                crate::device_keys::verify_gateway_owner_receipt_value(
                                    signed,
                                    owner_pk.as_deref().unwrap_or(""),
                                    &ev_id,
                                    &target.workspace,
                                    &target.node_id,
                                    Some(p_sha.as_str()),
                                )?;
                                crate::gateway_client::clear_cached_offline_drop(
                                    Some(&cache_dir),
                                    &target,
                                    &ev_id,
                                );
                                return Ok(Some(Ok(crate::outbox::SendOutcome {
                                    receipt: None,
                                    gateway_owner_receipt: Some(signed.clone()),
                                    index_state: None,
                                })));
                            }
                            if st == "nacked" || st == "expired" {
                                crate::gateway_client::clear_cached_offline_drop(
                                    Some(&cache_dir),
                                    &target,
                                    &ev_id,
                                );
                                let reason = entry
                                    .get("nack_reason")
                                    .and_then(Value::as_str)
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or(st);
                                return Ok(Some(Err(format!(
                                    "HTTP 409: offline drop rejected by desktop ({reason}); please retry with a fresh capture"
                                ))));
                            }
                        }
                        Ok(None)
                    }
                };
                // Poll receipts FIRST when a cached offline drop exists (handles acked/nacked
                // drops that would otherwise hit 409 DROP_NACKED / 400 DROP_PART_FAILED), then
                // clear locally expired envelopes so they can retry cleanly online!
                if let Some((expires_at, _)) = crate::gateway_client::cached_offline_drop_info(
                    Some(&cache_dir),
                    &target,
                    &req.event_id,
                ) {
                    if let Some(term) = poll_terminal(&access_token).await? {
                        return term;
                    }
                    let now_s = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
                        .unwrap_or(0);
                    if expires_at <= now_s {
                        crate::gateway_client::clear_cached_offline_drop(
                            Some(&cache_dir),
                            &target,
                            &req.event_id,
                        );
                    }
                }
                let mut send_res = crate::gateway_client::send_capture_with_offline_fallback(
                    &client,
                    &access_token,
                    &target,
                    &signing_key,
                    &req,
                    Some(&cache_dir),
                )
                .await;
                if let Err(ref e) = send_res
                    && e.contains("HTTP 401")
                    && let Ok(refreshed) =
                        crate::gateway_client::ensure_fresh_access_token_with_mirror_opts(
                            &client,
                            &oauth_path,
                            Some(&tok_path),
                            true,
                            Some(&access_token),
                        )
                        .await
                {
                    access_token = refreshed;
                    send_res = crate::gateway_client::send_capture_with_offline_fallback(
                        &client,
                        &access_token,
                        &target,
                        &signing_key,
                        &req,
                        Some(&cache_dir),
                    )
                    .await;
                }
                let outcome = match send_res {
                    Ok(o) => o,
                    Err(e) => {
                        if let Some(term) = poll_terminal(&access_token).await? {
                            return term;
                        }
                        if e.contains("DROP_NACKED") || e.contains("INVALID_ENVELOPE") {
                            crate::gateway_client::clear_cached_offline_drop(
                                Some(&cache_dir),
                                &target,
                                &req.event_id,
                            );
                        }
                        return Err(e);
                    }
                };
                match outcome {
                    crate::gateway_client::GatewayCaptureOutcome::Online { body, .. } => {
                        let gw_rcpt = body
                            .get("receipt")
                            .filter(|v| v.get("sig").is_some())
                            .cloned();
                        let v1_rcpt = if gw_rcpt.is_none() {
                            Self::extract_receipt(&body)
                        } else {
                            None
                        };
                        Ok(crate::outbox::SendOutcome {
                            receipt: v1_rcpt,
                            gateway_owner_receipt: gw_rcpt,
                            index_state: None,
                        })
                    }
                    crate::gateway_client::GatewayCaptureOutcome::OfflineDrop(res) => {
                        if let Some(term) = poll_terminal(&access_token).await? {
                            return term;
                        }
                        Err(format!(
                            "on_its_way: queued encrypted offline drop {} (awaiting desktop receipt)",
                            res.drop_id
                        ))
                    }
                }
            };
            run_gateway_async_blocking(run_fut)?
        })();
        Some(res)
    }
}

fn run_gateway_async_blocking<F, T>(fut: F) -> Result<T, String>
where
    F: std::future::Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        if handle.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread {
            return Ok(tokio::task::block_in_place(|| handle.block_on(fut)));
        }
        return std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| format!("build tokio runtime: {e}"))?;
            Ok(rt.block_on(fut))
        })
        .join()
        .map_err(|_| "gateway async helper thread panicked".to_owned())?;
    }
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("build tokio runtime: {e}"))?;
    Ok(rt.block_on(fut))
}

pub(super) fn bounded_markdown_filename(title: &str) -> String {
    let safe = crate::http_client::sanitize_filename(title);
    if safe.is_empty() || safe == "upload.bin" {
        return "note.md".to_owned();
    }
    let stem = safe.strip_suffix(".md").unwrap_or(&safe);
    let max_stem = 256 - 3;
    let mut end = stem.len().min(max_stem);
    while end > 0 && !stem.is_char_boundary(end) {
        end -= 1;
    }
    let truncated = stem[..end].trim_end_matches([' ', '.']);
    if truncated.is_empty() {
        "note.md".to_owned()
    } else {
        format!("{truncated}.md")
    }
}

impl crate::outbox::ReceiptCaptureSender for HttpCaptureSender {
    fn send_text(
        &self,
        item: &crate::outbox::OutboxItem,
    ) -> Result<crate::outbox::SendOutcome, String> {
        let body_bytes = item.body.as_deref().unwrap_or("").as_bytes().to_vec();
        let filename = item.filename.clone().unwrap_or_else(|| {
            item.title
                .as_deref()
                .map(bounded_markdown_filename)
                .unwrap_or_else(|| "note.md".to_owned())
        });
        let mime = item
            .mime
            .clone()
            .unwrap_or_else(|| "text/markdown".to_owned());
        if let Some(gw_res) = self.try_gateway_send(item, body_bytes, filename, mime) {
            return gw_res;
        }
        if let Some(name) = self.resolve_remote_profile_name(item) {
            let _ =
                ensure_fresh_remote_token(&self.data_dir, &name, item.workspace.as_deref(), false);
        }
        let val = match self.send_text_http(item) {
            Ok(v) => v,
            Err(err) if err.status == Some(401) => {
                if let Some(name) = self.resolve_remote_profile_name(item)
                    && ensure_fresh_remote_token(
                        &self.data_dir,
                        &name,
                        item.workspace.as_deref(),
                        true,
                    )
                    .ok()
                    .flatten()
                    .is_some()
                {
                    self.send_text_http(item).map_err(|e| e.message)?
                } else {
                    return Err(err.message);
                }
            }
            Err(err) => return Err(err.message),
        };
        Ok(crate::outbox::SendOutcome {
            receipt: Self::extract_receipt(&val),
            gateway_owner_receipt: None,
            index_state: None,
        })
    }

    fn send_blob(
        &self,
        item: &crate::outbox::OutboxItem,
        blob_path: &Path,
    ) -> Result<crate::outbox::SendOutcome, String> {
        if let Some(name) = self.resolve_remote_profile_name(item)
            && self.data_dir.join(format!("oauth-{name}.json")).exists()
        {
            let bytes = std::fs::read(blob_path)
                .map_err(|e| format!("failed to read blob for gateway send: {e}"))?;
            let filename = item
                .filename
                .clone()
                .unwrap_or_else(|| "upload.bin".to_owned());
            let mime = item
                .mime
                .clone()
                .unwrap_or_else(|| "application/octet-stream".to_owned());
            if let Some(gw_res) = self.try_gateway_send(item, bytes, filename, mime) {
                return gw_res;
            }
        }
        if let Some(name) = self.resolve_remote_profile_name(item) {
            let _ =
                ensure_fresh_remote_token(&self.data_dir, &name, item.workspace.as_deref(), false);
        }
        let val = match self.send_blob_http(item, blob_path) {
            Ok(v) => v,
            Err(err) if err.status == Some(401) => {
                if let Some(name) = self.resolve_remote_profile_name(item)
                    && ensure_fresh_remote_token(
                        &self.data_dir,
                        &name,
                        item.workspace.as_deref(),
                        true,
                    )
                    .ok()
                    .flatten()
                    .is_some()
                {
                    // Re-read from disk on retry (no second in-memory clone!).
                    self.send_blob_http(item, blob_path)
                        .map_err(|e| e.message)?
                } else {
                    return Err(err.message);
                }
            }
            Err(err) => return Err(err.message),
        };
        Ok(crate::outbox::SendOutcome {
            receipt: Self::extract_receipt(&val),
            gateway_owner_receipt: None,
            index_state: None,
        })
    }
}
