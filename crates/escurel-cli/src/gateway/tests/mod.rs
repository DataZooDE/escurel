//! Cross-module integration unit tests spanning pairing/unpairing, offline-drop draining,
//! drop-key bootstrap over `LocalMcpBackend`, and CLI workspace subcommand parsing.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use base64::Engine as _;
use datazoo_link_core::{LocalSigner, b64url_decode, b64url_encode, es256_sign, es256_verify};
use datazoo_link_node::{
    CloudEnrollment, EnrollmentStore as _, FileEnrollmentStore, TrustDecision,
};
use escurel_link_adapter::{
    AdapterError, DropGatewayClient, McpBackend as _, McpForwardRequest, NackReason,
    OfflineDropDrainer, OwnerReceipt, PendingDropSummary, RevocationDelta, RevocationStore as _,
    SenderKeyDirectory as _,
};
use escurel_local::{create_dir_0700, write_secret_0600};
use escurel_offline_drop::{
    DropAad, GATEWAY_BOOTSTRAP_TOOL, HpkeKeypair, canonical_drop_key_descriptor_message,
    canonical_sender_bootstrap_pop_message, derive_sender_device_id,
};
use p256::ecdsa::VerifyingKey;

use super::GatewayCmd;
use super::config::{
    CliApprovalMode, GatewayConfigFile, GatewayPaths, now_unix_s, read_json_opt,
    resolve_link_workspaces, write_json_0600,
};
use super::drain::{FileDropCommitSink, FileRevocationStore};
use super::drop_keys::{
    AddSenderArgs, GatewayBootstrapContext, ReloadingSenderDirectory, cmd_add_sender,
    load_or_create_hpke_keypair, load_sender_keys,
};
use super::forwarding::{LocalAclChecker, LocalMcpBackend};
use super::local_http::build_loopback_reqwest_client;
use super::pair::{SetWorkspacesArgs, cmd_set_workspaces, cmd_unpair};

#[tokio::test]
async fn gateway_bootstrap_tool_returns_signed_descriptor_and_enforces_sender_pop() {
    let tmp = tempfile::TempDir::new().unwrap();
    let paths = GatewayPaths::new(tmp.path());
    create_dir_0700(&paths.root).unwrap();
    let node_signer = Arc::new(LocalSigner::generate().unwrap());
    let hpke = Arc::new(HpkeKeypair::generate("node-boot-1", 2).unwrap());
    let ctx = Arc::new(GatewayBootstrapContext {
        gateway_origin: "https://gateway.escurel.io".to_owned(),
        tenant_id: "t_joachim".to_owned(),
        node_id: "node-boot-1".to_owned(),
        enrollment_gen: 2,
        signer: node_signer.clone(),
        hpke: hpke.clone(),
        sender_devices_path: paths.sender_devices(),
        sender_lock: Arc::new(Mutex::new(())),
        seen_nonces: Arc::new(Mutex::new(BTreeMap::new())),
        drain_notify: None,
    });
    let backend = LocalMcpBackend {
        client: build_loopback_reqwest_client(Duration::from_secs(2)).unwrap(),
        cli_server: None,
        cli_workspace: None,
        cli_config: None,
        fallback_url: "http://127.0.0.1:1".to_owned(),
        fallback_token: None,
        tenant_id: "t_joachim".to_owned(),
        bootstrap: Some(ctx),
    };

    let phone_sk = p256::ecdsa::SigningKey::random(&mut p256::elliptic_curve::rand_core::OsRng);
    let phone_sec1 = phone_sk
        .verifying_key()
        .to_encoded_point(false)
        .as_bytes()
        .to_vec();
    let phone_pub_std = base64::engine::general_purpose::STANDARD.encode(&phone_sec1);
    let phone_dev_id = derive_sender_device_id(&phone_sec1).unwrap();
    let ts = now_unix_s();
    let nonce1 = "nonce-boot-0000000001";
    let pop_msg = canonical_sender_bootstrap_pop_message(
        "https://gateway.escurel.io",
        "personal",
        &phone_dev_id,
        &phone_pub_std,
        ts,
        nonce1,
    )
    .unwrap();
    let pop_sig = b64url_encode(&es256_sign(&phone_sk, pop_msg.as_bytes()));
    let authz_joachim = TrustDecision {
        allowed: true,
        effective_subject: "joachim@example.com".to_owned(),
        ..Default::default()
    };

    let make_req = |args: serde_json::Value| McpForwardRequest {
        workspace: "personal".to_owned(),
        method: "POST".to_owned(),
        path: "/w/personal/mcp".to_owned(),
        headers: BTreeMap::new(),
        body: serde_json::to_vec(&serde_json::json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "tools/call",
            "params": {
                "name": GATEWAY_BOOTSTRAP_TOOL,
                "arguments": args,
            }
        }))
        .unwrap(),
    };

    // 1) Valid PoP registers sender and returns ES256-signed drop-key descriptor.
    let resp = backend
        .forward(
            make_req(serde_json::json!({
                "sender_device_id": phone_dev_id,
                "sender_pubkey_sec1_b64": phone_pub_std,
                "sender_pop_ts": ts,
                "sender_pop_nonce": nonce1,
                "sender_pop_sig": pop_sig,
            })),
            &authz_joachim,
        )
        .await
        .expect("bootstrap must succeed");
    assert_eq!(resp.status, 200);
    let val: serde_json::Value = serde_json::from_slice(&resp.body).unwrap();
    let sc = val.pointer("/result/structuredContent").unwrap();
    assert_eq!(sc["node_id"], "node-boot-1");
    assert_eq!(sc["tenant_id"], "t_joachim");
    assert_eq!(sc["enrollment_gen"], 2);
    assert_eq!(sc["sender_registered"], true);

    // Verify descriptor_sig using owner_signing_pubkey_b64!
    let owner_pk_raw = b64url_decode(sc["owner_signing_pubkey_b64"].as_str().unwrap()).unwrap();
    let owner_vk = VerifyingKey::from_sec1_bytes(&owner_pk_raw).unwrap();
    let d_msg = canonical_drop_key_descriptor_message(
        sc["gateway_origin"].as_str().unwrap(),
        sc["tenant_id"].as_str().unwrap(),
        sc["node_id"].as_str().unwrap(),
        sc["enrollment_gen"].as_u64().unwrap(),
        sc["enc_kid"].as_str().unwrap(),
        sc["hpke_public_key_b64url"].as_str().unwrap(),
        sc["hpke_alg"].as_str().unwrap(),
        sc["owner_signing_pubkey_b64"].as_str().unwrap(),
    )
    .unwrap();
    let d_sig = b64url_decode(sc["descriptor_sig"].as_str().unwrap()).unwrap();
    assert!(es256_verify(&owner_vk, d_msg.as_bytes(), &d_sig));

    // Verify sender persisted to sender_devices.json bound to authz.effective_subject.
    let dir = load_sender_keys(&paths).unwrap();
    let rec = dir
        .lookup_device("t_joachim", &phone_dev_id)
        .unwrap()
        .expect("sender must be persisted");
    assert_eq!(rec.owner_sub, "joachim@example.com");

    // 2) Replayed nonce must fail closed!
    let replay = backend
        .forward(
            make_req(serde_json::json!({
                "sender_device_id": phone_dev_id,
                "sender_pubkey_sec1_b64": phone_pub_std,
                "sender_pop_ts": ts,
                "sender_pop_nonce": nonce1,
                "sender_pop_sig": pop_sig,
            })),
            &authz_joachim,
        )
        .await
        .unwrap();
    let rval: serde_json::Value = serde_json::from_slice(&replay.body).unwrap();
    assert_eq!(
        rval.pointer("/result/isError"),
        Some(&serde_json::json!(true))
    );

    // 3) Different account trying to hijack the same sender_device_id must fail closed!
    let nonce2 = "nonce-boot-0000000002";
    let pop_msg2 = canonical_sender_bootstrap_pop_message(
        "https://gateway.escurel.io",
        "personal",
        &phone_dev_id,
        &phone_pub_std,
        ts,
        nonce2,
    )
    .unwrap();
    let pop_sig2 = b64url_encode(&es256_sign(&phone_sk, pop_msg2.as_bytes()));
    let authz_other = TrustDecision {
        allowed: true,
        effective_subject: "mallory@example.com".to_owned(),
        ..Default::default()
    };
    let hijack = backend
        .forward(
            make_req(serde_json::json!({
                "sender_device_id": phone_dev_id,
                "sender_pubkey_sec1_b64": phone_pub_std,
                "sender_pop_ts": ts,
                "sender_pop_nonce": nonce2,
                "sender_pop_sig": pop_sig2,
            })),
            &authz_other,
        )
        .await
        .unwrap();
    let hval: serde_json::Value = serde_json::from_slice(&hijack.body).unwrap();
    assert_eq!(
        hval.pointer("/result/isError"),
        Some(&serde_json::json!(true))
    );

    // 4) Forged PoP signature must fail closed!
    let nonce3 = "nonce-boot-0000000003";
    let forged_sig = b64url_encode(&[0u8; 64]);
    let forged = backend
        .forward(
            make_req(serde_json::json!({
                "sender_device_id": phone_dev_id,
                "sender_pubkey_sec1_b64": phone_pub_std,
                "sender_pop_ts": ts,
                "sender_pop_nonce": nonce3,
                "sender_pop_sig": forged_sig,
            })),
            &authz_joachim,
        )
        .await
        .unwrap();
    let fval: serde_json::Value = serde_json::from_slice(&forged.body).unwrap();
    assert_eq!(
        fval.pointer("/result/isError"),
        Some(&serde_json::json!(true))
    );

    // 5) Idempotent re-registration for same user with fresh nonce succeeds!
    let nonce4 = "nonce-boot-0000000004";
    let pop_msg4 = canonical_sender_bootstrap_pop_message(
        "https://gateway.escurel.io",
        "personal",
        &phone_dev_id,
        &phone_pub_std,
        ts,
        nonce4,
    )
    .unwrap();
    let pop_sig4 = b64url_encode(&es256_sign(&phone_sk, pop_msg4.as_bytes()));
    let idem = backend
        .forward(
            make_req(serde_json::json!({
                "sender_device_id": phone_dev_id,
                "sender_pubkey_sec1_b64": phone_pub_std,
                "sender_pop_ts": ts,
                "sender_pop_nonce": nonce4,
                "sender_pop_sig": pop_sig4,
            })),
            &authz_joachim,
        )
        .await
        .unwrap();
    let ival: serde_json::Value = serde_json::from_slice(&idem.body).unwrap();
    assert_eq!(
        ival.pointer("/result/structuredContent/sender_registered"),
        Some(&serde_json::json!(true))
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cmd_unpair_wipes_revocations_drop_ledger_and_sender_devices_for_fresh_seq0_drain() {
    use escurel_offline_drop::{DropPart, seal_drop, sign_inner_capture_request};
    use p256::PublicKey;
    use p256::ecdsa::SigningKey;
    use p256::elliptic_curve::rand_core::OsRng;

    let tmp = tempfile::TempDir::new().unwrap();
    let paths = GatewayPaths::new(tmp.path());
    create_dir_0700(&paths.root).unwrap();

    // Seed stale state from an old gateway enrollment with revocation_seq = 9 + old sender.
    write_secret_0600(&paths.enrollment(), r#"{"stub":true}"#).unwrap();
    write_secret_0600(&paths.config(), r#"{"stub":true}"#).unwrap();
    let _old_hpke = load_or_create_hpke_keypair(&paths, "node-old", 1).unwrap();
    let old_rev = FileRevocationStore::open(paths.revocations()).unwrap();
    old_rev
        .apply_delta(&RevocationDelta {
            revocation_seq: 9,
            revoked_device_ids: vec!["dev-old-revoked".to_owned()],
            revoked_subs: vec![],
        })
        .unwrap();
    write_secret_0600(
        &paths.drop_ledger(),
        r#"{"revisions":{"personal":4},"pending_acks":{},"committed":{}}"#,
    )
    .unwrap();
    let old_phone_sk = SigningKey::random(&mut OsRng);
    let old_phone_pub = base64::engine::general_purpose::STANDARD.encode(
        old_phone_sk
            .verifying_key()
            .to_encoded_point(false)
            .as_bytes(),
    );
    cmd_add_sender(
        &paths,
        AddSenderArgs {
            device_id: "old-phone".to_owned(),
            pubkey_sec1_b64: old_phone_pub,
            owner_sub: "old@acme.test".to_owned(),
        },
        true,
    )
    .unwrap();

    // Unpair must wipe revocations.json, drop_ledger.json, and sender_devices.json.
    cmd_unpair(&paths, true).unwrap();
    assert!(
        !paths.revocations().exists(),
        "revocations.json must be deleted on unpair"
    );
    assert!(
        !paths.drop_ledger().exists(),
        "drop_ledger.json must be deleted on unpair"
    );
    assert!(
        !paths.sender_devices().exists(),
        "sender_devices.json must be deleted on unpair"
    );
    let senders_after = load_sender_keys(&paths).unwrap();
    assert!(
        senders_after
            .lookup_device("t_fresh", "old-phone")
            .unwrap()
            .is_none(),
        "previous sender_devices.json keys must not remain trusted after unpair"
    );

    // Fresh re-pair to a new gateway with revocation_seq = 0 drains drops cleanly.
    let fresh_rev = Arc::new(FileRevocationStore::open(paths.revocations()).unwrap());
    assert_eq!(fresh_rev.current_seq(), 0);
    fresh_rev
        .apply_delta(&RevocationDelta {
            revocation_seq: 0,
            revoked_device_ids: vec![],
            revoked_subs: vec![],
        })
        .expect("fresh revocation_seq=0 must not be rejected as rollback after unpair");

    let new_hpke = Arc::new(load_or_create_hpke_keypair(&paths, "node-fresh", 1).unwrap());
    let new_signer = Arc::new(LocalSigner::generate().unwrap());
    let new_phone_sk = SigningKey::random(&mut OsRng);
    let new_phone_sec1 = new_phone_sk
        .verifying_key()
        .to_encoded_point(false)
        .as_bytes()
        .to_vec();
    cmd_add_sender(
        &paths,
        AddSenderArgs {
            device_id: "new-phone".to_owned(),
            pubkey_sec1_b64: base64::engine::general_purpose::STANDARD.encode(&new_phone_sec1),
            owner_sub: "alice@fresh.test".to_owned(),
        },
        true,
    )
    .unwrap();

    let now_s = now_unix_s();
    let desc = new_hpke.public_descriptor();
    let pub_bytes = b64url_decode(&desc.public_key_b64url).unwrap();
    let recipient_pub = PublicKey::from_sec1_bytes(&pub_bytes).unwrap();
    let aad = DropAad {
        tenant: "t_fresh".to_owned(),
        target_node_id: "node-fresh".to_owned(),
        enc_kid: desc.enc_kid.clone(),
        enrollment_gen: 1,
        workspace: "personal".to_owned(),
        sender_device_id: "new-phone".to_owned(),
        event_id: "evt-fresh-1".to_owned(),
        expires_at_unix: now_s + 3600,
    };
    let body = b"fresh note after unpair";
    let inner = sign_inner_capture_request(
        &new_phone_sk,
        &aad,
        "new-phone",
        "alice@fresh.test",
        "personal",
        "evt-fresh-1",
        now_s,
        body,
        "note.md",
        "text/markdown",
        None,
    )
    .unwrap();
    let (envelope, parts) =
        seal_drop(&recipient_pub, &desc.enc_kid, aad, &inner, body, now_s).unwrap();

    struct SeqZeroMockGateway {
        envelope: escurel_offline_drop::DropEnvelope,
        parts: Vec<DropPart>,
        acked: Mutex<Vec<String>>,
    }
    #[async_trait]
    impl DropGatewayClient for SeqZeroMockGateway {
        async fn sync_revocations(
            &self,
            _since_seq: u64,
        ) -> escurel_link_adapter::Result<RevocationDelta> {
            Ok(RevocationDelta {
                revocation_seq: 0,
                revoked_device_ids: vec![],
                revoked_subs: vec![],
            })
        }
        async fn list_drops(&self) -> escurel_link_adapter::Result<Vec<PendingDropSummary>> {
            Ok(vec![PendingDropSummary {
                drop_id: "drop-fresh-1".to_owned(),
                envelope: self.envelope.clone(),
            }])
        }
        async fn fetch_part(
            &self,
            _drop_id: &str,
            part_index: u32,
        ) -> escurel_link_adapter::Result<Vec<u8>> {
            Ok(self.parts[part_index as usize].bytes.clone())
        }
        async fn ack_drop(
            &self,
            drop_id: &str,
            _event_id: &str,
            _receipt: &OwnerReceipt,
        ) -> escurel_link_adapter::Result<()> {
            self.acked.lock().unwrap().push(drop_id.to_owned());
            Ok(())
        }
        async fn nack_drop(
            &self,
            _drop_id: &str,
            _event_id: &str,
            reason: NackReason,
        ) -> escurel_link_adapter::Result<()> {
            Err(AdapterError::StorageError(format!(
                "unexpected nack: {reason:?}"
            )))
        }
    }

    // Local HTTP sink accepting /w/personal/ingest/upload
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let srv = tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        let mut buf = [0u8; 8192];
        let _ = sock.read(&mut buf).await;
        let resp = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"ok\":true}";
        let _ = sock.write_all(resp).await;
    });

    let gw = Arc::new(SeqZeroMockGateway {
        envelope,
        parts,
        acked: Mutex::new(Vec::new()),
    });
    let commit_sink = Arc::new(
        FileDropCommitSink::open(
            paths.drop_ledger(),
            build_loopback_reqwest_client(Duration::from_secs(5)).unwrap(),
            None,
            format!("http://{addr}"),
            None,
            "t_fresh".to_owned(),
        )
        .unwrap(),
    );
    let mut allowed = BTreeSet::new();
    allowed.insert("personal".to_owned());
    let drainer = OfflineDropDrainer::new(
        "t_fresh".to_owned(),
        "node-fresh".to_owned(),
        new_hpke,
        new_signer,
        gw.clone(),
        fresh_rev,
        Arc::new(ReloadingSenderDirectory {
            path: paths.sender_devices(),
        }),
        Arc::new(LocalAclChecker { allowed }),
        commit_sink,
        escurel_link_adapter::DEFAULT_MAX_OFFLINE_AGE_SEC,
    );
    let summary = drainer
        .drain_once(now_s)
        .await
        .expect("seq=0 drain after unpair must succeed");
    srv.await.unwrap();
    assert_eq!(summary.revocation_seq, 0);
    assert_eq!(gw.acked.lock().unwrap().as_slice(), &["drop-fresh-1"]);
}

#[test]
fn gateway_multi_kb_workspaces_cli_flags_and_set_workspaces_roundtrip() {
    use clap::Parser as _;
    use datazoo_link_core::CoreSigner as _;

    #[derive(clap::Parser)]
    struct Harness {
        #[command(subcommand)]
        cmd: GatewayCmd,
    }

    // 1) Comma-separated `--workspaces` alias parses identically for pair, link, and set-workspaces.
    let parsed_pair = Harness::try_parse_from([
        "gateway",
        "pair",
        "--stdin",
        "--workspaces",
        "personal,supplier-lead-times",
    ])
    .expect("parse pair --workspaces");
    match parsed_pair.cmd {
        GatewayCmd::Pair(a) => {
            assert_eq!(a.allow_workspaces, vec!["personal", "supplier-lead-times"]);
        }
        other => panic!("unexpected cmd: {other:?}"),
    }

    let parsed_link = Harness::try_parse_from([
        "gateway",
        "link",
        "--workspaces",
        "personal,supplier-lead-times",
    ])
    .expect("parse link --workspaces");
    match parsed_link.cmd {
        GatewayCmd::Link(a) => {
            assert_eq!(a.allow_workspaces, vec!["personal", "supplier-lead-times"]);
        }
        other => panic!("unexpected cmd: {other:?}"),
    }

    let parsed_set = Harness::try_parse_from([
        "gateway",
        "set-workspaces",
        "--allow-workspace",
        "personal",
        "--allow-workspace",
        "supplier-lead-times",
    ])
    .expect("parse set-workspaces repeatable");
    let set_args = match parsed_set.cmd {
        GatewayCmd::SetWorkspaces(a) => a,
        other => panic!("unexpected cmd: {other:?}"),
    };
    assert_eq!(
        set_args.allow_workspaces,
        vec!["personal", "supplier-lead-times"]
    );

    // 2) Unpaired `cmd_set_workspaces` fails closed.
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let paths = GatewayPaths::new(tmp.path());
    create_dir_0700(&paths.root).expect("create gateway dir");
    assert!(
        cmd_set_workspaces(
            SetWorkspacesArgs {
                allow_workspaces: vec!["personal".to_owned(), "supplier-lead-times".to_owned()],
            },
            &paths,
            true,
        )
        .is_err()
    );

    // 3) Paired node can update allowed_workspaces cleanly without unpairing; invalid names fail closed.
    let root_signer = datazoo_link_core::LocalSigner::generate().unwrap();
    let online_signer = datazoo_link_core::LocalSigner::generate().unwrap();
    let node_pem = datazoo_link_core::ec_private_pem(&datazoo_link_core::ec_generate()).unwrap();
    let enrollment = CloudEnrollment {
        gateway_origin: "https://gateway.escurel.io".to_owned(),
        link_url: "wss://gateway.escurel.io/datazoo-link/v1/link".to_owned(),
        tenant_id: "t_multi".to_owned(),
        org_name: "Multi".to_owned(),
        outpost_id: "node_multi".to_owned(),
        enrollment_gen: 1,
        account_issuer: "https://gateway.escurel.io".to_owned(),
        owner_sub: "u_owner".to_owned(),
        outpost_privkey_pem: node_pem,
        trust_bundle: datazoo_link_core::TrustBundle {
            issuer: "https://gateway.escurel.io".to_owned(),
            tenant_id: "t_multi".to_owned(),
            bundle_version: 1,
            issued_at: 1_700_000_000,
            not_after: 1_900_000_000,
            root_keys: root_signer.public_keys(),
            keys: online_signer.public_keys(),
            revoked_kids: vec![],
        },
        active: true,
    };
    FileEnrollmentStore::new(paths.enrollment(), false)
        .save_atomic(&enrollment)
        .expect("save enrollment");
    let initial_cfg = GatewayConfigFile {
        allowed_workspaces: vec!["personal".to_owned()],
        approval_mode: CliApprovalMode::SoloConfirm,
        ca_bundle_path: None,
        proxy_url: None,
        hpke_enc_kid: Some("kid-1".to_owned()),
        hpke_public_key_b64url: Some("pk-1".to_owned()),
        hpke_alg: Some("hpke-v1".to_owned()),
        allow_insecure_loopback: false,
        last_connected_unix: Some(1_700_000_123),
        last_drain_unix: None,
    };
    write_json_0600(&paths.config(), &initial_cfg).unwrap();

    assert!(
        cmd_set_workspaces(
            SetWorkspacesArgs {
                allow_workspaces: vec!["personal".to_owned(), "../evil".to_owned()],
            },
            &paths,
            true,
        )
        .is_err(),
        "path traversal workspace name must be rejected"
    );

    cmd_set_workspaces(set_args, &paths, true).expect("set-workspaces succeeds");
    let reloaded = read_json_opt::<GatewayConfigFile>(&paths.config())
        .unwrap()
        .unwrap();
    assert_eq!(
        reloaded.allowed_workspaces,
        vec!["personal".to_owned(), "supplier-lead-times".to_owned()]
    );
    // Must preserve existing HPKE / metadata fields!
    assert_eq!(reloaded.hpke_enc_kid.as_deref(), Some("kid-1"));
    assert_eq!(reloaded.last_connected_unix, Some(1_700_000_123));

    // `resolve_link_workspaces` uses persisted multi-KB list when CLI flags omitted,
    // and honors explicit `--workspaces` override when supplied.
    assert_eq!(
        resolve_link_workspaces(&[], None, &reloaded, None).unwrap(),
        vec!["personal".to_owned(), "supplier-lead-times".to_owned()]
    );
    assert_eq!(
        resolve_link_workspaces(&["supplier-lead-times".to_owned()], None, &reloaded, None)
            .unwrap(),
        vec!["supplier-lead-times".to_owned()]
    );
}
