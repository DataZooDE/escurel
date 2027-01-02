use serde_json::Value;
use tempfile::TempDir;

use super::*;

#[test]
fn http_capture_sender_routes_text_and_blob_for_local_and_remote() {
    use crate::outbox::{CaptureSender, OutboxItem, OutboxKind};

    let dir = TempDir::new().unwrap();
    let data_dir = dir.path().join("app-data");
    std::fs::create_dir_all(&data_dir).unwrap();
    let token_path = data_dir.join("token");
    std::fs::write(&token_path, "local_secret_tok\n").unwrap();

    let text_resp_body = serde_json::to_string(&serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "result": { "event_id": "evt-text-1" }
    }))
    .unwrap();
    let (local_url, rx_local, h_local) = spawn_mock_mcp_server(
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            text_resp_body.len(),
            text_resp_body
        )
        .into_bytes(),
    );
    std::fs::write(
        data_dir.join("server.lock"),
        format!("{{\"url\":\"{local_url}\"}}\n"),
    )
    .unwrap();

    let sender = HttpCaptureSender::new(data_dir.clone(), None, "local".to_owned());
    let text_item = OutboxItem {
        event_id: "evt-text-1".to_owned(),
        workspace: Some("personal".to_owned()),
        target_id: None,
        kind: OutboxKind::Text,
        mime: Some("text/markdown".to_owned()),
        title: Some("Quick Note".to_owned()),
        body: Some("captured body".to_owned()),
        filename: None,
        blob_path: None,
        label_skill: Some("notes".to_owned()),
        conversation: Some("conv-9".to_owned()),
        created_at_ms: 1_700_000_000_000,
        attempts: 0,
        last_error: None,
        delivery_state: crate::outbox::DeliveryState::SavedLocal,
        index_state: None,
        action_label: None,
        blob_size_bytes: 0,
        content_sha256: None,
    };
    sender.send_text(&text_item).expect("local text capture");
    h_local.join().unwrap();
    let req = rx_local.recv().unwrap();
    assert!(req.starts_with("POST /w/personal/mcp HTTP/1.1\r\n"));
    assert!(req.contains("capture_event"));
    assert!(req.contains("evt-text-1"));
    assert!(req.contains("captured body"));
    assert!(req.contains("conv-9"));
    assert!(req.to_ascii_lowercase().contains("bearer local_secret_tok"));

    // When label_skill is omitted/blank, default to "note" so capture_event never rejects with -32602.
    let default_resp_body = serde_json::to_string(&serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "result": { "event_id": "evt-text-default" }
    }))
    .unwrap();
    let (default_url, rx_default, h_default) = spawn_mock_mcp_server(
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            default_resp_body.len(),
            default_resp_body
        )
        .into_bytes(),
    );
    std::fs::write(
        data_dir.join("server.lock"),
        format!("{{\"url\":\"{default_url}\"}}\n"),
    )
    .unwrap();
    let blank_skill_item = OutboxItem {
        event_id: "evt-text-default".to_owned(),
        label_skill: None,
        ..text_item.clone()
    };
    sender
        .send_text(&blank_skill_item)
        .expect("blank label_skill defaults to note");
    h_default.join().unwrap();
    let default_req = rx_default.recv().unwrap();
    assert!(default_req.contains("\"label_skill\":\"note\""));

    // Remote blob upload routes to POST /w/<ws>/ingest/upload JSON contract.
    let blob_resp_body = serde_json::to_string(&serde_json::json!({
        "event_id": "evt-blob-1",
        "ok": true
    }))
    .unwrap();
    let (remote_url, rx_remote, h_remote) = spawn_mock_mcp_server(
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            blob_resp_body.len(),
            blob_resp_body
        )
        .into_bytes(),
    );
    let pair = crate::profiles::PairUri {
        url: remote_url.clone(),
        workspace: "team".to_owned(),
        code: "one_time_code_secret".to_owned(),
        expires_at_unix: Some(4_102_444_800),
        label: "Phone Profile".to_owned(),
        pairing_id: Some("t1".to_owned()),
        owner_key_thumbprint: None,
    };
    let (active_id, ws, meta) = save_paired_gateway_profile(&data_dir, &pair, "rem_tok_secret")
        .expect("save paired profile");
    assert_eq!(active_id, "remote:phone-profile");
    assert_eq!(ws, "team");
    assert_eq!(meta.len(), 1);
    let meta_json = serde_json::to_string(&meta).unwrap();
    assert!(!meta_json.contains("rem_tok_secret"));

    // Pairing a different destination with the same label MUST NOT overwrite the first profile or hijack its outbox.
    let colliding = crate::profiles::PairUri {
        url: "https://other.example.com".to_owned(),
        workspace: "team".to_owned(),
        code: "other_code".to_owned(),
        expires_at_unix: Some(4_102_444_800),
        label: "Phone Profile".to_owned(),
        pairing_id: Some("t2".to_owned()),
        owner_key_thumbprint: None,
    };
    let (coll_id, _coll_ws, coll_meta) =
        save_paired_gateway_profile(&data_dir, &colliding, "other_tok_secret")
            .expect("colliding label disambiguated");
    assert_ne!(coll_id, active_id);
    assert_eq!(coll_meta.len(), 2);
    assert!(
        coll_meta
            .iter()
            .any(|m| m.name == "phone-profile" && m.url == remote_url),
        "original profile must remain untouched"
    );
    assert!(
        coll_meta
            .iter()
            .any(|m| m.name != "phone-profile" && m.url == "https://other.example.com"),
        "new destination must get its own profile entry"
    );

    // Corrupt remote_gateways.json must fail closed instead of overwriting existing profiles/tokens.
    let corrupt_dir = TempDir::new().unwrap();
    std::fs::write(corrupt_dir.path().join("remote_gateways.json"), "{bad json").unwrap();
    assert!(save_paired_gateway_profile(corrupt_dir.path(), &pair, "tok").is_err());

    // upsert_remote_gateway / remove_remote_gateway for gateway B must preserve
    // gateway A's pinned owner signing keys and refresh_supported flag!
    let p_dir = TempDir::new().unwrap();
    let pair_a = crate::profiles::PairUri {
        url: "https://laptop-a.example.com".to_owned(),
        workspace: "work".to_owned(),
        code: "code-a".to_owned(),
        expires_at_unix: Some(4_102_444_800),
        label: "laptop-a".to_owned(),
        pairing_id: Some("dev-a".to_owned()),
        owner_key_thumbprint: None,
    };
    let ex_a = crate::http_client::PairingExchangeResponse {
        id: Some("dev-a".to_owned()),
        label: Some("laptop-a".to_owned()),
        workspace: "work".to_owned(),
        role: "device".to_owned(),
        expires_at_unix: 4_102_444_800,
        token: "tok-a".to_owned(),
        refresh_supported: true,
        owner_node: Some("node-a".to_owned()),
        owner_signing_pubkey_b64: Some("sig-pub-a".to_owned()),
        hpke_public_key_b64: Some("hpke-pub-a".to_owned()),
        hpke_thumbprint: Some("thumb-a".to_owned()),
    };
    save_paired_gateway_profile_with_exchange(p_dir.path(), &pair_a, &ex_a).unwrap();
    upsert_remote_gateway(
        p_dir.path(),
        RemoteGatewayProfile {
            name: "gw-b".to_owned(),
            url: "https://gw-b.example.com".to_owned(),
            workspace: Some("team".to_owned()),
            token_file: None,
        },
    )
    .unwrap();
    remove_remote_gateway(p_dir.path(), "gw-b").unwrap();
    let loaded = crate::profiles::ProfileStore::new(p_dir.path().to_path_buf())
        .load()
        .unwrap();
    assert_eq!(loaded.len(), 1);
    assert_eq!(
        loaded[0].owner_signing_pubkey_b64.as_deref(),
        Some("sig-pub-a")
    );
    assert_eq!(loaded[0].owner_node.as_deref(), Some("node-a"));
    assert!(loaded[0].refresh_supported);

    // Bare target name (without "remote:" prefix) still resolves pinned target & "work" workspace!
    let bare_sender =
        HttpCaptureSender::new(p_dir.path().to_path_buf(), None, "laptop-a".to_owned());
    let bare_item = OutboxItem {
        event_id: "evt-bare".to_owned(),
        workspace: None,
        target_id: None,
        kind: OutboxKind::Text,
        mime: None,
        title: None,
        body: Some("hi".to_owned()),
        filename: None,
        blob_path: None,
        label_skill: None,
        conversation: None,
        created_at_ms: 0,
        attempts: 0,
        last_error: None,
        delivery_state: crate::outbox::DeliveryState::SavedLocal,
        index_state: None,
        action_label: None,
        blob_size_bytes: 2,
        content_sha256: None,
    };
    let pinned = match bare_sender
        .pinned_target(&bare_item)
        .expect("bare name lookup must succeed")
    {
        crate::outbox::PinPolicy::Pinned(p) => p,
        other => panic!("expected Pinned policy, got {other:?}"),
    };
    assert_eq!(pinned.owner_node, "node-a");
    assert_eq!(pinned.signing_pubkey_b64, "sig-pub-a");
    assert_eq!(pinned.expected_workspace, "work");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(data_dir.join("tokens/phone-profile.token"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }

    let remote_sender = HttpCaptureSender::new(data_dir, None, active_id);
    let blob_item = OutboxItem {
        event_id: "evt-blob-1".to_owned(),
        workspace: Some("team".to_owned()),
        target_id: None,
        kind: OutboxKind::Blob,
        mime: Some("image/png".to_owned()),
        title: Some("Whiteboard".to_owned()),
        body: None,
        filename: Some("../evil/shot.png".to_owned()),
        blob_path: Some("/secret/local/path.bin".to_owned()),
        label_skill: Some("photos".to_owned()),
        conversation: None,
        created_at_ms: 1_700_000_000_001,
        attempts: 1,
        last_error: Some("offline".to_owned()),
        delivery_state: crate::outbox::DeliveryState::SavedLocal,
        index_state: None,
        action_label: None,
        blob_size_bytes: 0,
        content_sha256: None,
    };
    let summary = OutboxSummary::from_item(&blob_item);
    let summary_json = serde_json::to_string(&summary).unwrap();
    assert!(!summary_json.contains("/secret/local/path.bin"));
    assert_eq!(summary.status, "failed");
    assert_eq!(summary.title, "Whiteboard");

    remote_sender
        .send_blob(&blob_item, b"PNGDATA".to_vec())
        .expect("remote blob upload");
    h_remote.join().unwrap();
    let req2 = rx_remote.recv().unwrap();
    assert!(req2.starts_with("POST /w/team/ingest/upload HTTP/1.1\r\n"));
    assert!(req2.to_ascii_lowercase().contains("bearer rem_tok_secret"));
    assert!(req2.contains("\"content_type\":\"image/png\""));
    assert!(req2.contains("\"bytes_b64\":\"UE5HREFUQQ==\""));
    assert!(req2.contains("\"event_id\":\"evt-blob-1\""));
    assert!(req2.contains("\"skill\":\"photos\""));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn outbox_gateway_online_and_offline_drop_reach_delivered_owner_with_jcs_receipt() {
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
    let hpke_kp = escurel_offline_drop::HpkeKeypair::generate("node-1", 1).unwrap();
    let hpke_desc = hpke_kp.public_descriptor();

    let sign_receipt = Arc::new(
        move |event_id: &str, workspace: &str, sha: &str, rev: u64| -> Value {
            let issued = 1_750_000_000i64;
            let canon = format!(
                "{{\"content_sha256\":{},\"event_id\":{},\"issued_at_unix\":{},\"owner_node\":\"node-1\",\"revision\":{},\"workspace\":{}}}",
                serde_json::to_string(sha).unwrap(),
                serde_json::to_string(event_id).unwrap(),
                issued,
                rev,
                serde_json::to_string(workspace).unwrap(),
            );
            let sig: Signature = owner_sk.sign(canon.as_bytes());
            serde_json::json!({
                "event_id": event_id,
                "workspace": workspace,
                "owner_node": "node-1",
                "revision": rev,
                "content_sha256": sha,
                "issued_at_unix": issued,
                "sig": URL_SAFE_NO_PAD.encode(sig.to_bytes()),
            })
        },
    );

    let offline = Arc::new(AtomicBool::new(false));
    let receipt_ready = Arc::new(AtomicBool::new(false));
    let saw_begin_schema = Arc::new(AtomicBool::new(false));
    let last_event_sha: Arc<Mutex<(String, String)>> =
        Arc::new(Mutex::new((String::new(), String::new())));
    let rev_counter = Arc::new(AtomicUsize::new(1));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let gw_url = format!("http://{addr}");

    let off_s = offline.clone();
    let rr_s = receipt_ready.clone();
    let sbs = saw_begin_schema.clone();
    let les = last_event_sha.clone();
    let rc = rev_counter.clone();
    let sr = sign_receipt.clone();
    let srv = tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let off_s = off_s.clone();
            let rr_s = rr_s.clone();
            let sbs = sbs.clone();
            let les = les.clone();
            let rc = rc.clone();
            let sr = sr.clone();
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
                let (status, resp_json) = if req_line.contains("/ingest/begin") {
                    let j: Value = serde_json::from_slice(body).unwrap();
                    if j.get("workspace").and_then(Value::as_str) == Some("team-ops")
                        && j.get("total_size_bytes").and_then(Value::as_u64).is_some()
                        && j.get("total_bytes").is_none()
                    {
                        sbs.store(true, Ordering::SeqCst);
                    }
                    if off_s.load(Ordering::SeqCst) {
                        (
                            "503 Service Unavailable",
                            serde_json::json!({ "error": "NODE_OFFLINE" }),
                        )
                    } else {
                        *les.lock().unwrap() = (
                            j["event_id"].as_str().unwrap().to_owned(),
                            j["content_sha256"].as_str().unwrap().to_owned(),
                        );
                        (
                            "200 OK",
                            serde_json::json!({
                                "upload_id": "upl-test-1",
                                "chunk_size_bytes": 2097152,
                                "next_part": 0,
                                "already_committed": false,
                            }),
                        )
                    }
                } else if req_line.contains("/ingest/upl-test-1/part/") {
                    ("200 OK", serde_json::json!({ "ok": true, "next_part": 1 }))
                } else if req_line.contains("/ingest/upl-test-1/commit") {
                    let j: Value = serde_json::from_slice(body).unwrap();
                    let rev = rc.fetch_add(1, Ordering::SeqCst) as u64;
                    let r = sr(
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
                    *les.lock().unwrap() = (
                        j["event_id"].as_str().unwrap().to_owned(),
                        "offline-pending".to_owned(),
                    );
                    (
                        "200 OK",
                        serde_json::json!({
                            "drop_id": "drop-test-1",
                            "chunk_size_bytes": 2097152,
                            "already_committed": false,
                        }),
                    )
                } else if req_line.contains("/drop/drop-test-1/part/") {
                    ("200 OK", serde_json::json!({ "ok": true }))
                } else if req_line.contains("/drop/drop-test-1/commit") {
                    (
                        "202 Accepted",
                        serde_json::json!({
                            "drop_id": "drop-test-1",
                            "event_id": les.lock().unwrap().0,
                            "expires_at_unix": 1_900_000_000i64,
                            "status": "on_its_way",
                        }),
                    )
                } else if req_line.contains("/drop/receipts") {
                    if rr_s.load(Ordering::SeqCst) {
                        let sha = crate::device_keys::sha256_hex(b"Offline note");
                        let r = sr("evt-gw-off-1", "team-ops", &sha, 42);
                        (
                            "200 OK",
                            serde_json::json!({
                                "latest_seq": 1,
                                "receipts": [{
                                    "receipt_seq": 1,
                                    "drop_id": "drop-test-1",
                                    "event_id": "evt-gw-off-1",
                                    "workspace": "team-ops",
                                    "status": "acked",
                                    "nack_reason": "",
                                    "signed_receipt": r,
                                }],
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

    let tmp = tempfile::TempDir::new().unwrap();
    let data_dir = tmp.path().to_path_buf();
    let pname = "gw-test-team-ops";
    let tok_path = data_dir.join(format!("token-{pname}.txt"));
    std::fs::write(&tok_path, "test-tok").unwrap();
    crate::profiles::ProfileStore::new(data_dir.clone())
        .upsert(crate::profiles::ProfileRecord {
            name: pname.to_owned(),
            url: gw_url.clone(),
            workspace: Some("team-ops".to_owned()),
            token_file: Some(tok_path.display().to_string()),
            label: Some("GW".to_owned()),
            token_id: None,
            owner_node: Some("node-1".to_owned()),
            owner_signing_pubkey_b64: Some(owner_pub_b64url.clone()),
            hpke_public_key_b64: Some(hpke_desc.public_key_b64url.clone()),
            hpke_thumbprint: Some(hpke_desc.enc_kid.clone()),
            expires_at_unix: Some(4_000_000_000),
            refresh_supported: false,
        })
        .unwrap();
    let stored = crate::gateway_client::StoredOAuthSession {
        gateway_url: gw_url.clone(),
        workspace: "team-ops".to_owned(),
        client_id: "cli-1".to_owned(),
        access_token: "test-tok".to_owned(),
        refresh_token: None,
        expires_at_unix: Some(4_000_000_000),
        ca_bundle_path: None,
        drop_target: Some(crate::gateway_client::OfflineDropTarget {
            gateway_url: gw_url,
            tenant_id: "t_acme".to_owned(),
            node_id: "node-1".to_owned(),
            enrollment_gen: 1,
            enc_kid: hpke_desc.enc_kid,
            hpke_public_key_b64url: hpke_desc.public_key_b64url,
            workspace: "team-ops".to_owned(),
        }),
        owner_signing_pubkey_b64: Some(owner_pub_b64url.clone()),
        account_sub: Some("alice@acme.test".to_owned()),
        sender_registered_for_gen: Some(1),
    };
    stored
        .save_0600(&data_dir.join(format!("oauth-{pname}.json")))
        .unwrap();

    let outbox = crate::outbox::OutboxStore::new(data_dir.clone()).unwrap();
    let sender = HttpCaptureSender::new(data_dir.clone(), None, format!("remote:{pname}"));
    let policy_fn = |it: &crate::outbox::OutboxItem| sender.pinned_target(it);

    // 1) Online text capture via ingest/{begin,part,commit} -> DeliveredOwner!
    outbox
        .enqueue_text(crate::outbox::TextCapture {
            event_id: Some("evt-gw-on-1".to_owned()),
            workspace: Some("team-ops".to_owned()),
            target_id: Some(format!("remote:{pname}")),
            title: None,
            body: "Online note".to_owned(),
            mime: Some("text/markdown".to_owned()),
            label_skill: None,
            conversation: None,
        })
        .unwrap();
    let rep1 = outbox.flush_with_receipts(&sender, policy_fn);
    assert_eq!(rep1.sent, 1, "online capture failed: {:?}", rep1.errors);
    assert_eq!(rep1.remaining, 0);
    assert_eq!(
        rep1.delivered[0].state,
        crate::outbox::DeliveryState::DeliveredOwner
    );
    assert!(saw_begin_schema.load(Ordering::SeqCst));

    // 2) Offline capture -> 503 NODE_OFFLINE -> HPKE drop -> stays on_its_way until receipt!
    offline.store(true, Ordering::SeqCst);
    outbox
        .enqueue_text(crate::outbox::TextCapture {
            event_id: Some("evt-gw-off-1".to_owned()),
            workspace: Some("team-ops".to_owned()),
            target_id: Some(format!("remote:{pname}")),
            title: None,
            body: "Offline note".to_owned(),
            mime: Some("text/markdown".to_owned()),
            label_skill: None,
            conversation: None,
        })
        .unwrap();
    let rep2 = outbox.flush_with_receipts(&sender, policy_fn);
    assert_eq!(rep2.sent, 0);
    assert_eq!(rep2.remaining, 1);
    assert!(
        rep2.errors[0].error.starts_with("on_its_way:"),
        "expected on_its_way error, got: {:?}",
        rep2.errors
    );

    // 3) Receipt arrives -> next flush verifies JCS OwnerReceipt, clears cache, DeliveredOwner!
    receipt_ready.store(true, Ordering::SeqCst);
    let rep3 = outbox.flush_with_receipts(&sender, policy_fn);
    assert_eq!(rep3.sent, 1, "receipt poll failed: {:?}", rep3.errors);
    assert_eq!(rep3.remaining, 0);
    assert_eq!(
        rep3.delivered[0].state,
        crate::outbox::DeliveryState::DeliveredOwner
    );
    assert_eq!(rep3.delivered[0].revision, Some(42));
    let _ = base64::engine::general_purpose::STANDARD;
    srv.abort();
}

#[test]
fn round5_bounded_markdown_filename_and_url_key_normalization() {
    let cyrillic = "Привет мир ".repeat(40);
    let fname = bounded_markdown_filename(&cyrillic);
    assert!(fname.ends_with(".md"));
    assert!(fname.len() <= 256, "len={} > 256", fname.len());

    let cjk = "日本語タイトルテスト".repeat(30);
    let cjk_name = bounded_markdown_filename(&cjk);
    assert!(cjk_name.ends_with(".md"));
    assert!(cjk_name.len() <= 256);

    assert_eq!(
        crate::gateway_client::normalize_gateway_url_key("HTTPS://GW.Example.COM/TeamA/"),
        "https://gw.example.com/TeamA"
    );
    assert_ne!(
        crate::gateway_client::normalize_gateway_url_key("https://gw.example.com/TeamA"),
        crate::gateway_client::normalize_gateway_url_key("https://gw.example.com/teama")
    );
}

#[test]
fn outbox_summary_sanitizes_legacy_jargon_errors() {
    let legacy = crate::outbox::humanize_outbox_error(
        "gateway profile `gw-abc-personal` is missing pinned desktop key descriptor; import `escurel gateway export-drop-key` first",
    );
    assert_eq!(legacy, "Waiting for your computer to reconnect");
    for forbidden in ["export-drop-key", "HPKE", "pinned desktop key"] {
        assert!(!legacy.contains(forbidden));
    }
    assert_eq!(
        crate::outbox::humanize_outbox_error(
            "on_its_way: queued encrypted offline drop drop-123 (awaiting desktop receipt)"
        ),
        "Waiting for your computer to come online"
    );
    assert_eq!(
        crate::outbox::humanize_outbox_error("HTTP 413: payload too large"),
        "This file is too large to send."
    );
    assert_eq!(
        crate::outbox::humanize_outbox_error(
            "OAuth token refresh rejected (HTTP 401): invalid_grant"
        ),
        "Your sign-in expired. Please sign in again."
    );
    assert!(
        crate::outbox::humanize_outbox_error("owner receipt ES256 verification failed")
            .contains("security key changed")
    );
}
