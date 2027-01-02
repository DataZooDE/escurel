use serde_json::Value;

use super::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn oauth_profile_without_drop_key_delivers_png_and_text_online_and_auto_pins_key() {
    use base64::Engine as _;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use p256::ecdsa::signature::Signer as _;
    use p256::ecdsa::{Signature, SigningKey};
    use p256::elliptic_curve::rand_core::OsRng;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use tokio::net::TcpListener;

    let owner_sk = SigningKey::random(&mut OsRng);
    let owner_pub_b64url =
        URL_SAFE_NO_PAD.encode(owner_sk.verifying_key().to_encoded_point(false).as_bytes());
    let hpke_kp = escurel_offline_drop::HpkeKeypair::generate("node-laptop-1", 1).unwrap();
    let hpke_desc = hpke_kp.public_descriptor();

    let offline = Arc::new(AtomicBool::new(false));
    let receipt_ready = Arc::new(AtomicBool::new(false));
    let bootstrap_calls = Arc::new(AtomicUsize::new(0));
    let saw_sender_pop = Arc::new(AtomicBool::new(false));
    type UploadedItem = (String, String, Vec<u8>);
    let committed_uploads: Arc<Mutex<Vec<UploadedItem>>> = Arc::new(Mutex::new(Vec::new()));
    let active_uploads: Arc<Mutex<std::collections::HashMap<String, UploadedItem>>> =
        Arc::new(Mutex::new(std::collections::HashMap::new()));
    let rev_counter = Arc::new(AtomicUsize::new(1));
    let last_offline_event: Arc<Mutex<(String, String)>> =
        Arc::new(Mutex::new((String::new(), String::new())));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let gw_url = format!("http://{addr}");

    let sign_receipt = Arc::new({
        let sk = owner_sk.clone();
        move |event_id: &str, workspace: &str, sha: &str, rev: u64| -> Value {
            let issued = 1_760_000_000i64;
            let canon = format!(
                "{{\"content_sha256\":{},\"event_id\":{},\"issued_at_unix\":{},\"owner_node\":\"node-laptop-1\",\"revision\":{},\"workspace\":{}}}",
                serde_json::to_string(sha).unwrap(),
                serde_json::to_string(event_id).unwrap(),
                issued,
                rev,
                serde_json::to_string(workspace).unwrap(),
            );
            let sig: Signature = sk.sign(canon.as_bytes());
            serde_json::json!({
                "event_id": event_id,
                "workspace": workspace,
                "owner_node": "node-laptop-1",
                "revision": rev,
                "content_sha256": sha,
                "issued_at_unix": issued,
                "sig": URL_SAFE_NO_PAD.encode(sig.to_bytes()),
            })
        }
    });

    let desc_msg = format!(
        "escurel-drop-key-descriptor/1\n{gw_url}\nt_joachim\nnode-laptop-1\n1\n{}\n{}\n{}\n{owner_pub_b64url}",
        hpke_desc.enc_kid, hpke_desc.public_key_b64url, hpke_desc.alg,
    );
    let desc_sig: Signature = owner_sk.sign(desc_msg.as_bytes());
    let desc_sig_b64 = URL_SAFE_NO_PAD.encode(desc_sig.to_bytes());
    let bootstrap_payload = serde_json::json!({
        "gateway_url": gw_url.clone(),
        "gateway_origin": gw_url.clone(),
        "tenant_id": "t_joachim",
        "node_id": "node-laptop-1",
        "enrollment_gen": 1,
        "enc_kid": hpke_desc.enc_kid.clone(),
        "hpke_public_key_b64url": hpke_desc.public_key_b64url.clone(),
        "hpke_alg": hpke_desc.alg.clone(),
        "owner_signing_pubkey_b64": owner_pub_b64url.clone(),
        "descriptor_sig": desc_sig_b64,
        "sender_registered": true,
    });

    let off_s = offline.clone();
    let rr_s = receipt_ready.clone();
    let bc_s = bootstrap_calls.clone();
    let sp_s = saw_sender_pop.clone();
    let cu_s = committed_uploads.clone();
    let au_s = active_uploads.clone();
    let rc_s = rev_counter.clone();
    let loe_s = last_offline_event.clone();
    let sr_s = sign_receipt.clone();
    let bp_s = bootstrap_payload.clone();
    let srv = tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let off_s = off_s.clone();
            let rr_s = rr_s.clone();
            let bc_s = bc_s.clone();
            let sp_s = sp_s.clone();
            let cu_s = cu_s.clone();
            let au_s = au_s.clone();
            let rc_s = rc_s.clone();
            let loe_s = loe_s.clone();
            let sr_s = sr_s.clone();
            let bp_s = bp_s.clone();
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut tmp = [0u8; 4096];
                let header_end = loop {
                    let Ok(n) = sock.read(&mut tmp).await else {
                        return;
                    };
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        break pos + 4;
                    }
                };
                let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
                let clen = head
                    .lines()
                    .find_map(|l| {
                        l.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .and_then(|v| v.trim().parse::<usize>().ok())
                    })
                    .unwrap_or(0);
                while buf.len() - header_end < clen {
                    let Ok(n) = sock.read(&mut tmp).await else {
                        return;
                    };
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                }
                let req_line = head.lines().next().unwrap_or("");
                let body = &buf[header_end..header_end + clen];

                let (status, resp_json) = if req_line.contains("/mcp ") {
                    if off_s.load(Ordering::SeqCst) {
                        (
                            "503 Service Unavailable",
                            serde_json::json!({ "error": "NODE_OFFLINE" }),
                        )
                    } else {
                        let rpc: Value = serde_json::from_slice(body).unwrap();
                        let tool = rpc
                            .pointer("/params/name")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        if tool == "escurel_gateway_bootstrap" {
                            bc_s.fetch_add(1, Ordering::SeqCst);
                            let args = rpc.pointer("/params/arguments").unwrap();
                            if args
                                .get("sender_device_id")
                                .and_then(Value::as_str)
                                .is_some()
                                && args
                                    .get("sender_pubkey_sec1_b64")
                                    .and_then(Value::as_str)
                                    .is_some()
                                && args.get("sender_pop_sig").and_then(Value::as_str).is_some()
                            {
                                sp_s.store(true, Ordering::SeqCst);
                            }
                            (
                                "200 OK",
                                serde_json::json!({
                                    "jsonrpc": "2.0",
                                    "id": rpc["id"],
                                    "result": {
                                        "content": [{ "type": "text", "text": bp_s.to_string() }],
                                        "structuredContent": bp_s,
                                    }
                                }),
                            )
                        } else {
                            (
                                "404 Not Found",
                                serde_json::json!({ "error": "unknown_tool" }),
                            )
                        }
                    }
                } else if req_line.contains("/ingest/begin") {
                    if off_s.load(Ordering::SeqCst) {
                        (
                            "503 Service Unavailable",
                            serde_json::json!({ "error": "NODE_OFFLINE" }),
                        )
                    } else {
                        let j: Value = serde_json::from_slice(body).unwrap();
                        let uid = format!("upl-{}", rc_s.fetch_add(1, Ordering::SeqCst));
                        au_s.lock().unwrap().insert(
                            uid.clone(),
                            (
                                j["event_id"].as_str().unwrap().to_owned(),
                                j["mime"].as_str().unwrap().to_owned(),
                                Vec::new(),
                            ),
                        );
                        (
                            "200 OK",
                            serde_json::json!({
                                "upload_id": uid,
                                "chunk_size_bytes": 2097152,
                                "next_part": 0,
                                "already_committed": false,
                            }),
                        )
                    }
                } else if req_line.contains("/ingest/") && req_line.contains("/part/") {
                    let path = req_line.split_whitespace().nth(1).unwrap_or("");
                    let uid = path
                        .split("/ingest/")
                        .nth(1)
                        .and_then(|s| s.split("/part/").next())
                        .unwrap_or("");
                    if let Some(entry) = au_s.lock().unwrap().get_mut(uid) {
                        entry.2.extend_from_slice(body);
                    }
                    ("200 OK", serde_json::json!({ "ok": true, "next_part": 1 }))
                } else if req_line.contains("/ingest/") && req_line.contains("/commit") {
                    let j: Value = serde_json::from_slice(body).unwrap();
                    let uid = j["upload_id"].as_str().unwrap_or("");
                    if let Some(done) = au_s.lock().unwrap().remove(uid) {
                        cu_s.lock().unwrap().push(done);
                    }
                    let rev = rc_s.fetch_add(1, Ordering::SeqCst) as u64;
                    let r = sr_s(
                        j["event_id"].as_str().unwrap(),
                        j["workspace"].as_str().unwrap(),
                        j["content_sha256"].as_str().unwrap(),
                        rev,
                    );
                    (
                        "200 OK",
                        serde_json::json!({ "already_committed": false, "receipt": r }),
                    )
                } else if req_line.contains("/drop/begin") {
                    let j: Value = serde_json::from_slice(body).unwrap();
                    *loe_s.lock().unwrap() = (
                        j["event_id"].as_str().unwrap().to_owned(),
                        "drop-off-1".to_owned(),
                    );
                    (
                        "200 OK",
                        serde_json::json!({
                            "drop_id": "drop-off-1",
                            "chunk_size_bytes": 2097152,
                            "already_committed": false,
                        }),
                    )
                } else if req_line.contains("/drop/drop-off-1/part/") {
                    ("200 OK", serde_json::json!({ "ok": true }))
                } else if req_line.contains("/drop/drop-off-1/commit") {
                    (
                        "202 Accepted",
                        serde_json::json!({
                            "drop_id": "drop-off-1",
                            "event_id": loe_s.lock().unwrap().0,
                            "expires_at_unix": 1_900_000_000i64,
                            "status": "on_its_way",
                        }),
                    )
                } else if req_line.contains("/drop/receipts") {
                    if rr_s.load(Ordering::SeqCst) {
                        let png_bytes = b"\x89PNG\r\n\x1a\nOFFLINE-SHOT";
                        let sha = crate::device_keys::sha256_hex(png_bytes);
                        let r = sr_s("evt-pixel-shot-offline", "personal", &sha, 99);
                        (
                            "200 OK",
                            serde_json::json!({
                                "latest_seq": 1,
                                "receipts": [{
                                    "receipt_seq": 1,
                                    "drop_id": "drop-off-1",
                                    "event_id": "evt-pixel-shot-offline",
                                    "workspace": "personal",
                                    "status": "acked",
                                    "nack_reason": "",
                                    "signed_receipt": r,
                                }]
                            }),
                        )
                    } else {
                        (
                            "200 OK",
                            serde_json::json!({ "latest_seq": 0, "receipts": [] }),
                        )
                    }
                } else {
                    ("404 Not Found", serde_json::json!({ "error": "not_found" }))
                };
                let payload = serde_json::to_vec(&resp_json).unwrap();
                let out = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    payload.len()
                );
                let _ = sock.write_all(out.as_bytes()).await;
                let _ = sock.write_all(&payload).await;
            });
        }
    });

    // Fresh OAuth profile with drop_target: None and owner_signing_pubkey_b64: None (exact Pixel 10 state!)
    let tmp = tempfile::TempDir::new().unwrap();
    let data_dir = tmp.path().to_path_buf();
    let pname = "gw-pixel10-personal";
    let tok_path = data_dir.join(format!("token-{pname}.txt"));
    std::fs::write(&tok_path, "pixel-access-tok").unwrap();
    crate::profiles::ProfileStore::new(data_dir.clone())
        .upsert(crate::profiles::ProfileRecord {
            name: pname.to_owned(),
            url: gw_url.clone(),
            workspace: Some("personal".to_owned()),
            token_file: Some(tok_path.display().to_string()),
            label: Some("Cloud Gateway (personal, joachim@example.com)".to_owned()),
            token_id: None,
            owner_node: None,
            owner_signing_pubkey_b64: None,
            hpke_public_key_b64: None,
            hpke_thumbprint: None,
            expires_at_unix: Some(4_000_000_000),
            refresh_supported: true,
        })
        .unwrap();
    let fresh_oauth = crate::gateway_client::StoredOAuthSession {
        gateway_url: gw_url.clone(),
        workspace: "personal".to_owned(),
        client_id: "pixel-cli".to_owned(),
        access_token: "pixel-access-tok".to_owned(),
        refresh_token: Some("pixel-refresh-tok".to_owned()),
        expires_at_unix: Some(4_000_000_000),
        ca_bundle_path: None,
        drop_target: None,
        owner_signing_pubkey_b64: None,
        account_sub: Some("joachim@example.com".to_owned()),
        sender_registered_for_gen: None,
    };
    fresh_oauth
        .save_0600(&data_dir.join(format!("oauth-{pname}.json")))
        .unwrap();

    let outbox = crate::outbox::OutboxStore::new(data_dir.clone()).unwrap();
    let png_bytes = b"\x89PNG\r\n\x1a\nFAKE-SCREENSHOT-PAYLOAD".to_vec();
    outbox
        .enqueue_blob_bytes(crate::outbox::BlobCapture {
            event_id: Some("evt-pixel-shot-1".to_owned()),
            workspace: Some("personal".to_owned()),
            target_id: Some(format!("remote:{pname}")),
            filename: "Screenshot_20261231.png".to_owned(),
            mime: "image/png".to_owned(),
            bytes: png_bytes.clone(),
            title: Some("Screenshot_20261231.png".to_owned()),
            label_skill: None,
            conversation: None,
        })
        .unwrap();
    outbox
        .enqueue_text(crate::outbox::TextCapture {
            event_id: Some("evt-pixel-note-1".to_owned()),
            workspace: Some("personal".to_owned()),
            target_id: Some(format!("remote:{pname}")),
            title: Some("Quick Note".to_owned()),
            body: "Hello from Pixel 10!".to_owned(),
            mime: Some("text/markdown".to_owned()),
            label_skill: None,
            conversation: None,
        })
        .unwrap();

    let sender = HttpCaptureSender::new(data_dir.clone(), None, format!("remote:{pname}"));
    let rep1 = outbox.flush_with_receipts(&sender, |it| sender.pinned_target(it));
    assert_eq!(
        rep1.sent, 2,
        "expected both PNG & text to deliver: {:?}",
        rep1.errors
    );
    assert_eq!(rep1.remaining, 0);
    assert!(
        saw_sender_pop.load(Ordering::SeqCst),
        "must send sender PoP during bootstrap"
    );
    assert_eq!(
        bootstrap_calls.load(Ordering::SeqCst),
        1,
        "should only bootstrap once and cache pin"
    );

    // Verify drop_target & owner_signing_pubkey_b64 were TOFU-pinned to oauth-<name>.json!
    let pinned_oauth = crate::gateway_client::StoredOAuthSession::load(
        &data_dir.join(format!("oauth-{pname}.json")),
    )
    .unwrap();
    assert_eq!(
        pinned_oauth
            .drop_target
            .as_ref()
            .map(|t| t.node_id.as_str()),
        Some("node-laptop-1")
    );
    assert_eq!(
        pinned_oauth.owner_signing_pubkey_b64.as_deref(),
        Some(owner_pub_b64url.as_str())
    );

    // Desktop goes offline -> second screenshot uses auto-pinned HPKE offline drop!
    offline.store(true, Ordering::SeqCst);
    outbox
        .enqueue_blob_bytes(crate::outbox::BlobCapture {
            event_id: Some("evt-pixel-shot-offline".to_owned()),
            workspace: Some("personal".to_owned()),
            target_id: Some(format!("remote:{pname}")),
            filename: "Screenshot_offline.png".to_owned(),
            mime: "image/png".to_owned(),
            bytes: b"\x89PNG\r\n\x1a\nOFFLINE-SHOT".to_vec(),
            title: Some("Screenshot_offline.png".to_owned()),
            label_skill: None,
            conversation: None,
        })
        .unwrap();
    let rep2 = outbox.flush_with_receipts(&sender, |it| sender.pinned_target(it));
    assert_eq!(rep2.sent, 0);
    assert_eq!(rep2.remaining, 1);
    let queued = outbox.list().unwrap();
    assert_eq!(
        queued[0].delivery_state,
        crate::outbox::DeliveryState::InTransit
    );
    let summary = OutboxSummary::from_item(&queued[0]);
    assert!(
        !summary
            .error
            .as_deref()
            .unwrap_or("")
            .contains("export-drop-key")
    );
    assert!(
        !summary
            .error
            .as_deref()
            .unwrap_or("")
            .contains("on_its_way:")
    );

    receipt_ready.store(true, Ordering::SeqCst);
    let rep3 = outbox.flush_with_receipts(&sender, |it| sender.pinned_target(it));
    assert_eq!(
        rep3.sent, 1,
        "offline drop receipt verification failed: {:?}",
        rep3.errors
    );
    assert_eq!(rep3.remaining, 0);
    srv.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn oauth_profile_without_drop_key_delivers_online_against_legacy_desktop_without_bootstrap() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use tokio::net::TcpListener;

    let committed_paths: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    type LegacyUpload = (String, Vec<u8>);
    let active_uploads: Arc<Mutex<std::collections::HashMap<String, LegacyUpload>>> =
        Arc::new(Mutex::new(std::collections::HashMap::new()));
    let saw_mcp_capture = Arc::new(AtomicUsize::new(0));
    let rev_counter = Arc::new(AtomicUsize::new(1));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let gw_url = format!("http://{addr}");

    let cp_s = committed_paths.clone();
    let au_s = active_uploads.clone();
    let mc_s = saw_mcp_capture.clone();
    let rc_s = rev_counter.clone();
    let srv = tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let cp_s = cp_s.clone();
            let au_s = au_s.clone();
            let mc_s = mc_s.clone();
            let rc_s = rc_s.clone();
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut tmp = [0u8; 4096];
                let header_end = loop {
                    let Ok(n) = sock.read(&mut tmp).await else {
                        return;
                    };
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        break pos + 4;
                    }
                };
                let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
                let clen = head
                    .lines()
                    .find_map(|l| {
                        l.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .and_then(|v| v.trim().parse::<usize>().ok())
                    })
                    .unwrap_or(0);
                while buf.len() - header_end < clen {
                    let Ok(n) = sock.read(&mut tmp).await else {
                        return;
                    };
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                }
                let req_line = head.lines().next().unwrap_or("");
                let path = req_line.split_whitespace().nth(1).unwrap_or("");
                let body = &buf[header_end..header_end + clen];

                let (status, resp_json) = if path == "/w/personal/mcp" {
                    let rpc: Value = serde_json::from_slice(body).unwrap();
                    let tool = rpc
                        .pointer("/params/name")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    if tool == "escurel_gateway_bootstrap" {
                        // Simulate older Escurel Desktop binary without bootstrap tool!
                        (
                            "200 OK",
                            serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": rpc["id"],
                                "error": { "code": -32601, "message": "unknown tool: escurel_gateway_bootstrap" }
                            }),
                        )
                    } else if tool == "capture_event" {
                        mc_s.fetch_add(1, Ordering::SeqCst);
                        (
                            "200 OK",
                            serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": rpc["id"],
                                "result": { "ok": true }
                            }),
                        )
                    } else {
                        ("404 Not Found", serde_json::json!({ "error": "not_found" }))
                    }
                } else if path == "/w/personal/ingest/begin" {
                    let j: Value = serde_json::from_slice(body).unwrap();
                    let uid = format!("upl-legacy-{}", rc_s.fetch_add(1, Ordering::SeqCst));
                    au_s.lock().unwrap().insert(
                        uid.clone(),
                        (j["event_id"].as_str().unwrap().to_owned(), Vec::new()),
                    );
                    (
                        "200 OK",
                        serde_json::json!({
                            "upload_id": uid,
                            "chunk_size_bytes": 2097152,
                            "next_part": 0,
                            "already_committed": false,
                        }),
                    )
                } else if path.starts_with("/w/personal/ingest/") && path.contains("/part/") {
                    let uid = path
                        .strip_prefix("/w/personal/ingest/")
                        .and_then(|s| s.split("/part/").next())
                        .unwrap_or("");
                    if let Some(entry) = au_s.lock().unwrap().get_mut(uid) {
                        entry.1.extend_from_slice(body);
                    }
                    ("200 OK", serde_json::json!({ "ok": true, "next_part": 1 }))
                } else if path.starts_with("/w/personal/ingest/") && path.ends_with("/commit") {
                    let j: Value = serde_json::from_slice(body).unwrap();
                    cp_s.lock().unwrap().push(path.to_owned());
                    let rev = rc_s.fetch_add(1, Ordering::SeqCst) as u64;
                    (
                        "200 OK",
                        serde_json::json!({
                            "already_committed": false,
                            "receipt": {
                                "event_id": j["event_id"],
                                "workspace": "personal",
                                "owner_node": "legacy-node-1",
                                "revision": rev,
                                "content_sha256": j["content_sha256"],
                                "issued_at_unix": 1_760_000_000i64,
                                "sig": "legacy-sig-placeholder",
                            }
                        }),
                    )
                } else {
                    (
                        "404 Not Found",
                        serde_json::json!({ "error": "unexpected_route", "path": path }),
                    )
                };
                let payload = serde_json::to_vec(&resp_json).unwrap();
                let out = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    payload.len()
                );
                let _ = sock.write_all(out.as_bytes()).await;
                let _ = sock.write_all(&payload).await;
            });
        }
    });

    let tmp = tempfile::TempDir::new().unwrap();
    let data_dir = tmp.path().to_path_buf();
    let pname = "gw-legacy-personal";
    let tok_path = data_dir.join(format!("token-{pname}.txt"));
    std::fs::write(&tok_path, "tok-legacy").unwrap();
    crate::profiles::ProfileStore::new(data_dir.clone())
        .upsert(crate::profiles::ProfileRecord {
            name: pname.to_owned(),
            url: gw_url.clone(),
            workspace: Some("personal".to_owned()),
            token_file: Some(tok_path.display().to_string()),
            label: Some("Cloud Gateway".to_owned()),
            token_id: None,
            owner_node: None,
            owner_signing_pubkey_b64: None,
            hpke_public_key_b64: None,
            hpke_thumbprint: None,
            expires_at_unix: Some(4_000_000_000),
            refresh_supported: false,
        })
        .unwrap();
    crate::gateway_client::StoredOAuthSession {
        gateway_url: gw_url,
        workspace: "personal".to_owned(),
        client_id: "cli-legacy".to_owned(),
        access_token: "tok-legacy".to_owned(),
        refresh_token: None,
        expires_at_unix: Some(4_000_000_000),
        ca_bundle_path: None,
        drop_target: None,
        owner_signing_pubkey_b64: None,
        account_sub: Some("joachim@example.com".to_owned()),
        sender_registered_for_gen: None,
    }
    .save_0600(&data_dir.join(format!("oauth-{pname}.json")))
    .unwrap();

    let outbox = crate::outbox::OutboxStore::new(data_dir.clone()).unwrap();
    outbox
        .enqueue_blob_bytes(crate::outbox::BlobCapture {
            event_id: Some("evt-legacy-png".to_owned()),
            workspace: Some("personal".to_owned()),
            target_id: Some(format!("remote:{pname}")),
            filename: "shot.png".to_owned(),
            mime: "image/png".to_owned(),
            bytes: b"\x89PNG\r\n\x1a\nLEGACY-ONLINE".to_vec(),
            title: Some("shot.png".to_owned()),
            label_skill: None,
            conversation: None,
        })
        .unwrap();
    outbox
        .enqueue_text(crate::outbox::TextCapture {
            event_id: Some("evt-legacy-note".to_owned()),
            workspace: Some("personal".to_owned()),
            target_id: Some(format!("remote:{pname}")),
            title: Some("Note".to_owned()),
            body: "Works even with legacy desktop".to_owned(),
            mime: Some("text/markdown".to_owned()),
            label_skill: None,
            conversation: None,
        })
        .unwrap();
    outbox
        .enqueue_text(crate::outbox::TextCapture {
            event_id: Some("evt-legacy-empty".to_owned()),
            workspace: Some("personal".to_owned()),
            target_id: Some(format!("remote:{pname}")),
            title: Some("Empty".to_owned()),
            body: String::new(),
            mime: Some("text/plain".to_owned()),
            label_skill: None,
            conversation: None,
        })
        .unwrap();

    let sender = HttpCaptureSender::new(data_dir, None, format!("remote:{pname}"));
    let rep = outbox.flush_with_receipts(&sender, |it| sender.pinned_target(it));
    assert_eq!(
        rep.sent, 3,
        "legacy desktop online send failed: {:?}",
        rep.errors
    );
    assert_eq!(rep.remaining, 0);
    assert_eq!(committed_paths.lock().unwrap().len(), 2);
    assert_eq!(saw_mcp_capture.load(Ordering::SeqCst), 1);
    srv.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn oauth_profile_without_drop_key_when_desktop_offline_queues_calmly_then_auto_flushes() {
    use base64::Engine as _;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use p256::ecdsa::signature::Signer as _;
    use p256::ecdsa::{Signature, SigningKey};
    use p256::elliptic_curve::rand_core::OsRng;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use tokio::net::TcpListener;

    let owner_sk = SigningKey::random(&mut OsRng);
    let owner_pub_b64url =
        URL_SAFE_NO_PAD.encode(owner_sk.verifying_key().to_encoded_point(false).as_bytes());
    let hpke_kp = escurel_offline_drop::HpkeKeypair::generate("node-wake-1", 1).unwrap();
    let hpke_desc = hpke_kp.public_descriptor();
    let offline = Arc::new(AtomicBool::new(true));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let gw_url = format!("http://{addr}");

    let desc_msg = format!(
        "escurel-drop-key-descriptor/1\n{gw_url}\nt_wake\nnode-wake-1\n1\n{}\n{}\n{}\n{owner_pub_b64url}",
        hpke_desc.enc_kid, hpke_desc.public_key_b64url, hpke_desc.alg,
    );
    let desc_sig: Signature = owner_sk.sign(desc_msg.as_bytes());
    let boot_payload = serde_json::json!({
        "gateway_url": gw_url.clone(),
        "gateway_origin": gw_url.clone(),
        "tenant_id": "t_wake",
        "node_id": "node-wake-1",
        "enrollment_gen": 1,
        "enc_kid": hpke_desc.enc_kid,
        "hpke_public_key_b64url": hpke_desc.public_key_b64url,
        "hpke_alg": hpke_desc.alg,
        "owner_signing_pubkey_b64": owner_pub_b64url.clone(),
        "descriptor_sig": URL_SAFE_NO_PAD.encode(desc_sig.to_bytes()),
        "sender_registered": true,
    });

    let off_s = offline.clone();
    let sk_s = owner_sk.clone();
    let bp_s = boot_payload.clone();
    let srv = tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let off_s = off_s.clone();
            let sk_s = sk_s.clone();
            let bp_s = bp_s.clone();
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut tmp = [0u8; 4096];
                let header_end = loop {
                    let Ok(n) = sock.read(&mut tmp).await else {
                        return;
                    };
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        break pos + 4;
                    }
                };
                let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
                let clen = head
                    .lines()
                    .find_map(|l| {
                        l.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .and_then(|v| v.trim().parse::<usize>().ok())
                    })
                    .unwrap_or(0);
                while buf.len() - header_end < clen {
                    let Ok(n) = sock.read(&mut tmp).await else {
                        return;
                    };
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                }
                let req_line = head.lines().next().unwrap_or("");
                let body = &buf[header_end..header_end + clen];

                let (status, resp_json) = if off_s.load(Ordering::SeqCst) {
                    (
                        "503 Service Unavailable",
                        serde_json::json!({ "error": "NODE_OFFLINE", "message": "Your desktop looks asleep or offline right now." }),
                    )
                } else if req_line.contains("/mcp ") {
                    let rpc: Value = serde_json::from_slice(body).unwrap();
                    (
                        "200 OK",
                        serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": rpc["id"],
                            "result": {
                                "content": [{ "type": "text", "text": bp_s.to_string() }],
                                "structuredContent": bp_s,
                            }
                        }),
                    )
                } else if req_line.contains("/ingest/begin") {
                    (
                        "200 OK",
                        serde_json::json!({
                            "upload_id": "upl-wake-1",
                            "chunk_size_bytes": 2097152,
                            "next_part": 0,
                            "already_committed": false,
                        }),
                    )
                } else if req_line.contains("/ingest/upl-wake-1/part/") {
                    ("200 OK", serde_json::json!({ "ok": true, "next_part": 1 }))
                } else if req_line.contains("/ingest/upl-wake-1/commit") {
                    let j: Value = serde_json::from_slice(body).unwrap();
                    let sha = j["content_sha256"].as_str().unwrap();
                    let ev = j["event_id"].as_str().unwrap();
                    let issued = 1_760_000_001i64;
                    let canon = format!(
                        "{{\"content_sha256\":{},\"event_id\":{},\"issued_at_unix\":{},\"owner_node\":\"node-wake-1\",\"revision\":1,\"workspace\":\"personal\"}}",
                        serde_json::to_string(sha).unwrap(),
                        serde_json::to_string(ev).unwrap(),
                        issued,
                    );
                    let sig: Signature = sk_s.sign(canon.as_bytes());
                    (
                        "200 OK",
                        serde_json::json!({
                            "already_committed": false,
                            "receipt": {
                                "event_id": ev,
                                "workspace": "personal",
                                "owner_node": "node-wake-1",
                                "revision": 1,
                                "content_sha256": sha,
                                "issued_at_unix": issued,
                                "sig": URL_SAFE_NO_PAD.encode(sig.to_bytes()),
                            }
                        }),
                    )
                } else {
                    ("404 Not Found", serde_json::json!({ "error": "not_found" }))
                };
                let payload = serde_json::to_vec(&resp_json).unwrap();
                let out = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    payload.len()
                );
                let _ = sock.write_all(out.as_bytes()).await;
                let _ = sock.write_all(&payload).await;
            });
        }
    });

    let tmp = tempfile::TempDir::new().unwrap();
    let data_dir = tmp.path().to_path_buf();
    let pname = "gw-wake-personal";
    let tok_path = data_dir.join(format!("token-{pname}.txt"));
    std::fs::write(&tok_path, "tok-wake").unwrap();
    crate::profiles::ProfileStore::new(data_dir.clone())
        .upsert(crate::profiles::ProfileRecord {
            name: pname.to_owned(),
            url: gw_url.clone(),
            workspace: Some("personal".to_owned()),
            token_file: Some(tok_path.display().to_string()),
            label: Some("Cloud Gateway".to_owned()),
            token_id: None,
            owner_node: None,
            owner_signing_pubkey_b64: None,
            hpke_public_key_b64: None,
            hpke_thumbprint: None,
            expires_at_unix: Some(4_000_000_000),
            refresh_supported: false,
        })
        .unwrap();
    crate::gateway_client::StoredOAuthSession {
        gateway_url: gw_url,
        workspace: "personal".to_owned(),
        client_id: "cli-wake".to_owned(),
        access_token: "tok-wake".to_owned(),
        refresh_token: None,
        expires_at_unix: Some(4_000_000_000),
        ca_bundle_path: None,
        drop_target: None,
        owner_signing_pubkey_b64: None,
        account_sub: Some("joachim@example.com".to_owned()),
        sender_registered_for_gen: None,
    }
    .save_0600(&data_dir.join(format!("oauth-{pname}.json")))
    .unwrap();

    let outbox = crate::outbox::OutboxStore::new(data_dir.clone()).unwrap();
    outbox
        .enqueue_blob_bytes(crate::outbox::BlobCapture {
            event_id: Some("evt-wait-png".to_owned()),
            workspace: Some("personal".to_owned()),
            target_id: Some(format!("remote:{pname}")),
            filename: "waiting.png".to_owned(),
            mime: "image/png".to_owned(),
            bytes: b"\x89PNG\r\n\x1a\nWAIT-FOR-LAPTOP".to_vec(),
            title: Some("waiting.png".to_owned()),
            label_skill: None,
            conversation: None,
        })
        .unwrap();

    let sender = HttpCaptureSender::new(data_dir, None, format!("remote:{pname}"));
    let rep1 = outbox.flush_with_receipts(&sender, |it| sender.pinned_target(it));
    assert_eq!(rep1.sent, 0);
    assert_eq!(rep1.remaining, 1);
    let queued = outbox.list().unwrap();
    assert_eq!(
        queued[0].delivery_state,
        crate::outbox::DeliveryState::SavedLocal
    );
    assert!(queued[0].action_label.is_none());
    let summary = OutboxSummary::from_item(&queued[0]);
    let err_text = summary.error.as_deref().unwrap_or("");
    assert_eq!(err_text, "Waiting for your computer to reconnect");
    for forbidden in [
        "export-drop-key",
        "HPKE",
        "pinned desktop key",
        "NODE_OFFLINE",
        "503",
    ] {
        assert!(
            !err_text.contains(forbidden),
            "must not contain `{forbidden}`: {err_text}"
        );
    }

    // Desktop comes online -> automatic flush (include_needs_attention = false) delivers cleanly!
    offline.store(false, Ordering::SeqCst);
    let rep2 = outbox.flush_with_receipts(&sender, |it| sender.pinned_target(it));
    assert_eq!(
        rep2.sent, 1,
        "auto-flush after reconnect failed: {:?}",
        rep2.errors
    );
    assert_eq!(rep2.remaining, 0);
    srv.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pinned_oauth_profile_refuses_silent_overwrite_on_key_mismatch_and_forged_descriptor() {
    use base64::Engine as _;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use p256::ecdsa::signature::Signer as _;
    use p256::ecdsa::{Signature, SigningKey};
    use p256::elliptic_curve::rand_core::OsRng;

    let tmp = tempfile::TempDir::new().unwrap();
    let data_dir = tmp.path().to_path_buf();
    let gw_url = "https://gateway.escurel.io";

    let sk_a = SigningKey::random(&mut OsRng);
    let pub_a = URL_SAFE_NO_PAD.encode(sk_a.verifying_key().to_encoded_point(false).as_bytes());
    let hpke_a = escurel_offline_drop::HpkeKeypair::generate("node-a", 1).unwrap();
    let desc_a = hpke_a.public_descriptor();

    let sk_b = SigningKey::random(&mut OsRng);
    let pub_b = URL_SAFE_NO_PAD.encode(sk_b.verifying_key().to_encoded_point(false).as_bytes());
    let hpke_b = escurel_offline_drop::HpkeKeypair::generate("node-b", 1).unwrap();
    let desc_b = hpke_b.public_descriptor();

    // 1) Forged signature on descriptor MUST fail closed!
    let bad_sig_json = serde_json::json!({
        "gateway_url": gw_url,
        "gateway_origin": gw_url,
        "tenant_id": "t_1",
        "node_id": "node-b",
        "enrollment_gen": 1,
        "enc_kid": desc_b.enc_kid,
        "hpke_public_key_b64url": desc_b.public_key_b64url,
        "hpke_alg": desc_b.alg,
        "owner_signing_pubkey_b64": pub_b,
        "descriptor_sig": URL_SAFE_NO_PAD.encode([0u8; 64]),
    });
    assert!(
        crate::gateway_client::parse_and_validate_drop_key_descriptor(
            &bad_sig_json,
            gw_url,
            "personal",
            true,
        )
        .is_err()
    );

    // 2) Wrong gateway_origin MUST fail closed even with a valid signature!
    let wrong_origin = "https://evil.example";
    let wrong_msg = format!(
        "escurel-drop-key-descriptor/1\n{wrong_origin}\nt_1\nnode-b\n1\n{}\n{}\n{}\n{pub_b}",
        desc_b.enc_kid, desc_b.public_key_b64url, desc_b.alg,
    );
    let wrong_sig: Signature = sk_b.sign(wrong_msg.as_bytes());
    let wrong_origin_json = serde_json::json!({
        "gateway_origin": wrong_origin,
        "tenant_id": "t_1",
        "node_id": "node-b",
        "enrollment_gen": 1,
        "enc_kid": desc_b.enc_kid,
        "hpke_public_key_b64url": desc_b.public_key_b64url,
        "hpke_alg": desc_b.alg,
        "owner_signing_pubkey_b64": pub_b,
        "descriptor_sig": URL_SAFE_NO_PAD.encode(wrong_sig.to_bytes()),
    });
    assert!(
        crate::gateway_client::parse_and_validate_drop_key_descriptor(
            &wrong_origin_json,
            gw_url,
            "personal",
            true,
        )
        .is_err()
    );

    // 3) Valid descriptor for key B MUST NOT overwrite an existing pin for key A!
    let pname = "gw-pinned-a";
    let oauth_path = data_dir.join(format!("oauth-{pname}.json"));
    crate::gateway_client::StoredOAuthSession {
        gateway_url: gw_url.to_owned(),
        workspace: "personal".to_owned(),
        client_id: "cli-a".to_owned(),
        access_token: "tok-a".to_owned(),
        refresh_token: None,
        expires_at_unix: Some(4_000_000_000),
        ca_bundle_path: None,
        drop_target: Some(crate::gateway_client::OfflineDropTarget {
            gateway_url: gw_url.to_owned(),
            tenant_id: "t_1".to_owned(),
            node_id: "node-a".to_owned(),
            enrollment_gen: 1,
            enc_kid: desc_a.enc_kid.clone(),
            hpke_public_key_b64url: desc_a.public_key_b64url.clone(),
            workspace: "personal".to_owned(),
        }),
        owner_signing_pubkey_b64: Some(pub_a.clone()),
        account_sub: Some("joachim@example.com".to_owned()),
        sender_registered_for_gen: None,
    }
    .save_0600(&oauth_path)
    .unwrap();

    let good_b_msg = format!(
        "escurel-drop-key-descriptor/1\n{gw_url}\nt_1\nnode-b\n1\n{}\n{}\n{}\n{pub_b}",
        desc_b.enc_kid, desc_b.public_key_b64url, desc_b.alg,
    );
    let good_b_sig: Signature = sk_b.sign(good_b_msg.as_bytes());
    let good_b_json = serde_json::json!({
        "gateway_origin": gw_url,
        "tenant_id": "t_1",
        "node_id": "node-b",
        "enrollment_gen": 1,
        "enc_kid": desc_b.enc_kid,
        "hpke_public_key_b64url": desc_b.public_key_b64url,
        "hpke_alg": desc_b.alg,
        "owner_signing_pubkey_b64": pub_b,
        "descriptor_sig": URL_SAFE_NO_PAD.encode(good_b_sig.to_bytes()),
        "sender_registered": true,
    });
    let validated_b = crate::gateway_client::parse_and_validate_drop_key_descriptor(
        &good_b_json,
        gw_url,
        "personal",
        true,
    )
    .unwrap();
    let err = crate::gateway_client::tofu_pin_drop_key(&data_dir, pname, &validated_b)
        .await
        .expect_err("must refuse silent overwrite of existing different pin");
    assert!(err.contains("security key changed"));
    assert!(!err.contains("export-drop-key"));
    // Verify original pin for key A is completely untouched on disk!
    let reloaded = crate::gateway_client::StoredOAuthSession::load(&oauth_path).unwrap();
    assert_eq!(reloaded.drop_target.as_ref().unwrap().node_id, "node-a");
    assert_eq!(
        reloaded.owner_signing_pubkey_b64.as_deref(),
        Some(pub_a.as_str())
    );

    // 4) Unsupported hpke_alg MUST fail closed even with a valid ES256 signature!
    let bad_alg = "DHKEM(X25519,HKDF-SHA256)/HKDF-SHA256/ChaCha20Poly1305";
    let bad_alg_msg = format!(
        "escurel-drop-key-descriptor/1\n{gw_url}\nt_1\nnode-b\n1\n{}\n{}\n{bad_alg}\n{pub_b}",
        desc_b.enc_kid, desc_b.public_key_b64url,
    );
    let bad_alg_sig: Signature = sk_b.sign(bad_alg_msg.as_bytes());
    let bad_alg_json = serde_json::json!({
        "gateway_origin": gw_url,
        "tenant_id": "t_1",
        "node_id": "node-b",
        "enrollment_gen": 1,
        "enc_kid": desc_b.enc_kid,
        "hpke_public_key_b64url": desc_b.public_key_b64url,
        "hpke_alg": bad_alg,
        "owner_signing_pubkey_b64": pub_b,
        "descriptor_sig": URL_SAFE_NO_PAD.encode(bad_alg_sig.to_bytes()),
    });
    assert!(
        crate::gateway_client::parse_and_validate_drop_key_descriptor(
            &bad_alg_json,
            gw_url,
            "personal",
            true,
        )
        .is_err()
    );
    assert!(
        crate::gateway_client::parse_and_validate_drop_key_descriptor(
            &bad_alg_json,
            gw_url,
            "personal",
            false,
        )
        .is_err()
    );
}
