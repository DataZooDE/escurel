use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use datazoo_link_core::{
    ApprovalV2Claims, ApprovalV2Verifier, ApprovalV2VerifyContext, AssertionClaims,
    AssertionVerifyContext, ConfirmClaims, ConfirmVerifier, ConfirmVerifyContext, CoreSigner,
    Frame, FrameType, LocalSigner, MAX_FRAME_RAW_BYTES, ManualClock, TrustBundle, b64std_decode,
    ec_generate, ec_private_pem, jwk_from_ec, sha256_hex, sign_approval_v2,
    sign_assertion_with_channels, sign_confirm, sign_trust_bundle,
};
use datazoo_link_node::{
    CloudEnrollment, DispatchContext, FrameSender, InMemoryReplayLedger, LoopbackDispatcher,
    McpCallMeta, NodeTrustPolicy, TrustDecision,
};
use escurel_link_adapter::{
    AdapterError, ApprovalHandler, ApprovalMode, AuditRecord, ChunkedIngestService,
    DEFAULT_MAX_OFFLINE_AGE_SEC, DrainOutcome, DropCommitOutcome, DropCommitSink,
    DropGatewayClient, EscurelLinkDispatcher, EscurelPolicyConfig, EscurelTrustPolicy,
    EventHintSource, FileIngestStore, INGEST_CHUNK_SIZE_BYTES, InMemoryAuditSink,
    InMemoryIngestStore, InMemoryRevocationStore, IngestBeginRequest, IngestCommitRequest,
    IngestPartRequest, MAX_IN_FLIGHT_CHUNKS, MAX_SSE_HINT_BYTES, MAX_UPLOAD_RAM_BYTES, McpBackend,
    McpForwardRequest, McpForwardResponse, NackReason, OfflineDropDrainer, OwnerReceipt,
    PendingDropSummary, RevocationDelta, RevocationStore, SenderDeviceRecord, SenderKeyDirectory,
    SseHint, WorkspaceAclChecker, default_read_only_tools, encode_sse_hint,
    validate_sse_hint_bytes,
};
use escurel_offline_drop::{
    DEFAULT_DROP_TTL_SEC, DropAad, DropInnerPayload, HpkeKeypair, seal_drop,
    sign_inner_capture_request,
};
use p256::ecdsa::VerifyingKey;
use tokio::sync::{Semaphore, mpsc};

const NOW_S: i64 = 1_760_000_000;

struct TestAcl {
    reads: BTreeSet<(String, String)>,
    writes: BTreeSet<(String, String)>,
}

impl TestAcl {
    fn allow_all_for(sub: &str, ws: &str) -> Self {
        let mut reads = BTreeSet::new();
        let mut writes = BTreeSet::new();
        reads.insert((sub.to_owned(), ws.to_owned()));
        writes.insert((sub.to_owned(), ws.to_owned()));
        Self { reads, writes }
    }
}

impl WorkspaceAclChecker for TestAcl {
    fn can_read(&self, subject: &str, _device_id: &str, workspace: &str) -> bool {
        self.reads
            .contains(&(subject.to_owned(), workspace.to_owned()))
    }
    fn can_write(&self, subject: &str, _device_id: &str, workspace: &str) -> bool {
        self.writes
            .contains(&(subject.to_owned(), workspace.to_owned()))
    }
}

fn make_trust_fixture() -> (LocalSigner, TrustBundle, CloudEnrollment) {
    let root_sk = ec_generate();
    let online_sk = ec_generate();
    let root_jwk = jwk_from_ec(root_sk.verifying_key()).expect("root jwk");
    let online_jwk = jwk_from_ec(online_sk.verifying_key()).expect("online jwk");
    let root_signer = LocalSigner::from_signing_key(root_sk).expect("root signer");
    let online_signer = LocalSigner::from_signing_key(online_sk).expect("online signer");

    let bundle = TrustBundle {
        issuer: "https://gw.escurel.test".to_owned(),
        tenant_id: "tenant-1".to_owned(),
        bundle_version: 1,
        issued_at: NOW_S - 60,
        not_after: NOW_S + 86_400,
        root_keys: vec![root_jwk],
        keys: vec![online_jwk],
        revoked_kids: vec![],
    };
    let _jwt = sign_trust_bundle(&root_signer, &bundle).expect("sign bundle");

    let node_sk = ec_generate();
    let enrollment = CloudEnrollment {
        gateway_origin: "https://gw.escurel.test".to_owned(),
        link_url: "wss://gw.escurel.test/link".to_owned(),
        tenant_id: "tenant-1".to_owned(),
        org_name: "Test Org".to_owned(),
        outpost_id: "node-1".to_owned(),
        enrollment_gen: 2,
        account_issuer: "https://idp.test".to_owned(),
        owner_sub: "alice@example.com".to_owned(),
        outpost_privkey_pem: ec_private_pem(&node_sk).expect("pem"),
        trust_bundle: bundle.clone(),
        active: true,
    };
    (online_signer, bundle, enrollment)
}

fn sample_assertion(res: &str, sub: &str) -> AssertionClaims {
    AssertionClaims {
        iss: "https://gw.escurel.test".to_owned(),
        tid: "tenant-1".to_owned(),
        aud: "node-1:2".to_owned(),
        sub: sub.to_owned(),
        idp_iss: String::new(),
        idp_sub: String::new(),
        client_id: "phone-1".to_owned(),
        platform: "android".to_owned(),
        jti: "jti-1".to_owned(),
        req: "req-1".to_owned(),
        channel: "mcp".to_owned(),
        args_sha256: "abc".to_owned(),
        iat: NOW_S,
        exp: NOW_S + 30,
        res: res.to_owned(),
    }
}

#[test]
fn trust_policy_enforces_res_is_admin_false_simple_grammar_and_approval_mode_separation() {
    let (online_signer, bundle, enrollment) = make_trust_fixture();
    let clock = Arc::new(ManualClock::from_secs(NOW_S));
    let mut allowed = BTreeSet::new();
    allowed.insert("personal".to_owned());
    let acl = Arc::new(TestAcl::allow_all_for("alice@example.com", "personal"));
    let replay = InMemoryReplayLedger::new(1024, Some(clock.clone()));

    let solo_policy = EscurelTrustPolicy::new(EscurelPolicyConfig {
        approval_mode: ApprovalMode::SoloConfirm,
        allowed_workspaces: allowed.clone(),
        acl_checker: acl.clone(),
        trust_bundle: Some(bundle.clone()),
        read_only_tools: default_read_only_tools(),
    });

    for ok_tool in [
        "update_page",
        "list_inbox",
        "search",
        "ingest_upload",
        "promote_draft",
    ] {
        assert!(
            solo_policy.tool_grammar().is_valid(ok_tool),
            "should accept {ok_tool}"
        );
    }
    for bad_tool in ["sap.read", "mcp.tools.list", "../escape", ""] {
        assert!(
            !solo_policy.tool_grammar().is_valid(bad_tool),
            "should reject {bad_tool}"
        );
    }

    let d = solo_policy.authorize_mcp(
        &enrollment,
        &sample_assertion("personal", "alice@example.com"),
        &McpCallMeta {
            method: "tools/call".to_owned(),
            tool_name: "update_page".to_owned(),
            resource_uri: None,
            args_sha256: "abc".to_owned(),
        },
    );
    assert!(d.allowed);
    assert!(!d.is_admin);

    for bad_res in ["", "*", "other-ws", "../personal", "a/b"] {
        let rej = solo_policy.authorize_mcp(
            &enrollment,
            &sample_assertion(bad_res, "alice@example.com"),
            &McpCallMeta {
                method: "tools/call".to_owned(),
                tool_name: "search".to_owned(),
                resource_uri: None,
                args_sha256: "abc".to_owned(),
            },
        );
        assert!(!rej.allowed, "must reject res={bad_res:?}");
        assert!(!rej.is_admin);
    }

    let bad_tool_d = solo_policy.authorize_mcp(
        &enrollment,
        &sample_assertion("personal", "alice@example.com"),
        &McpCallMeta {
            method: "tools/call".to_owned(),
            tool_name: "sap.read".to_owned(),
            resource_uri: None,
            args_sha256: "abc".to_owned(),
        },
    );
    assert!(!bad_tool_d.allowed);

    let confirm_claims = ConfirmClaims {
        iss: "https://gw.escurel.test".to_owned(),
        tid: "tenant-1".to_owned(),
        aud: "node-1:2".to_owned(),
        res: "personal".to_owned(),
        jti: "c-1".to_owned(),
        req_id: "r-1".to_owned(),
        sub: "alice@example.com".to_owned(),
        device_id: "phone-1".to_owned(),
        tool: "promote_draft".to_owned(),
        args_sha256: "abc123".to_owned(),
        policy_fp: "fp-1".to_owned(),
        iat: NOW_S,
        exp: NOW_S + 120,
    };
    let confirm_jwt =
        sign_confirm(&online_signer, &confirm_claims, solo_policy.tool_grammar()).expect("confirm");
    let confirm_verifier = ConfirmVerifier::new(bundle.clone(), Some(clock.clone())).unwrap();
    let confirm_ctx = ConfirmVerifyContext {
        expected_node_id: "node-1".to_owned(),
        expected_enrollment_gen: 2,
        expected_res: "personal".to_owned(),
        expected_sub: "alice@example.com".to_owned(),
        expected_device_id: "phone-1".to_owned(),
        expected_req_id: "r-1".to_owned(),
        expected_tool: "promote_draft".to_owned(),
        expected_args_sha256: "abc123".to_owned(),
        expected_policy_fp: "fp-1".to_owned(),
        tool_grammar: solo_policy.tool_grammar(),
    };

    // Empty expected_req_id rejected!
    let mut empty_req = confirm_ctx.clone();
    empty_req.expected_req_id = String::new();
    assert!(
        solo_policy
            .verify_solo_confirm(
                &confirm_jwt,
                &enrollment,
                &empty_req,
                &confirm_verifier,
                &replay
            )
            .is_err()
    );

    // First use succeeds, replay MUST be rejected!
    assert!(
        solo_policy
            .verify_solo_confirm(
                &confirm_jwt,
                &enrollment,
                &confirm_ctx,
                &confirm_verifier,
                &replay
            )
            .is_ok()
    );
    assert!(
        solo_policy
            .verify_solo_confirm(
                &confirm_jwt,
                &enrollment,
                &confirm_ctx,
                &confirm_verifier,
                &replay
            )
            .is_err()
    );

    // confirm token MUST be rejected by four-eyes ApprovalV2Verifier!
    let approval_verifier = ApprovalV2Verifier::new(bundle.clone(), Some(clock)).unwrap();
    let approval_ctx = ApprovalV2VerifyContext {
        expected_outpost_id: "node-1".to_owned(),
        expected_enrollment_gen: 2,
        expected_req_sub: "alice@example.com".to_owned(),
        expected_req_id: "r-1".to_owned(),
        expected_sid: "sid".to_owned(),
        expected_client: "cli".to_owned(),
        expected_tool: "promote_draft".to_owned(),
        expected_args_sha256: "abc123".to_owned(),
        expected_policy_fp: "fp-1".to_owned(),
    };
    assert!(
        approval_verifier
            .verify(&confirm_jwt, &approval_ctx)
            .is_err()
    );

    let team_policy = EscurelTrustPolicy::new(EscurelPolicyConfig {
        approval_mode: ApprovalMode::TeamFourEyes,
        allowed_workspaces: allowed,
        acl_checker: acl,
        trust_bundle: Some(bundle),
        read_only_tools: default_read_only_tools(),
    });
    assert!(
        team_policy
            .verify_solo_confirm(
                &confirm_jwt,
                &enrollment,
                &confirm_ctx,
                &confirm_verifier,
                &replay
            )
            .is_err()
    );

    let team_approval = ApprovalV2Claims {
        iss: "https://gw.escurel.test".to_owned(),
        tid: "tenant-1".to_owned(),
        aud: "node-1:2".to_owned(),
        jti: "a-1".to_owned(),
        req_id: "r-1".to_owned(),
        req_sub: "alice@example.com".to_owned(),
        app_sub: "bob@example.com".to_owned(),
        sid: "sid".to_owned(),
        client: "cli".to_owned(),
        tool: "promote_draft".to_owned(),
        routes: vec![],
        args_sha256: "abc123".to_owned(),
        policy_fp: "fp-1".to_owned(),
        max_rows: 100,
        iat: NOW_S,
        exp: NOW_S + 300,
    };
    let _approval_jwt = sign_approval_v2(&online_signer, &team_approval).expect("approval");
    assert_eq!(
        team_policy.authorize_approval(&enrollment, &team_approval),
        None
    );
    assert!(
        solo_policy
            .authorize_approval(&enrollment, &team_approval)
            .is_some()
    );
    let mut self_app = team_approval;
    self_app.app_sub = self_app.req_sub.clone();
    assert!(
        team_policy
            .authorize_approval(&enrollment, &self_app)
            .is_some()
    );
}

#[test]
fn trust_policy_fails_closed_for_read_only_users_on_mutating_and_unknown_tools() {
    let (_online_signer, bundle, enrollment) = make_trust_fixture();
    let mut allowed = BTreeSet::new();
    allowed.insert("personal".to_owned());
    let mut reads = BTreeSet::new();
    reads.insert(("reader@example.com".to_owned(), "personal".to_owned()));
    let acl = Arc::new(TestAcl {
        reads,
        writes: BTreeSet::new(),
    });
    let policy = EscurelTrustPolicy::new(EscurelPolicyConfig {
        approval_mode: ApprovalMode::SoloConfirm,
        allowed_workspaces: allowed,
        acl_checker: acl,
        trust_bundle: Some(bundle),
        read_only_tools: default_read_only_tools(),
    });

    for tool in [
        "search",
        "list_inbox",
        "expand",
        "resolve",
        "whoami",
        "export_page",
    ] {
        let d = policy.authorize_mcp(
            &enrollment,
            &sample_assertion("personal", "reader@example.com"),
            &McpCallMeta {
                method: "tools/call".to_owned(),
                tool_name: tool.to_owned(),
                resource_uri: None,
                args_sha256: "abc".to_owned(),
            },
        );
        assert!(d.allowed, "read-only tool {tool} should be allowed");
        assert!(!d.is_admin);
    }

    for tool in [
        "delete_page",
        "capture_event",
        "create_draft",
        "dismiss_event",
        "get_page",
        "get_event",
        "future_write",
    ] {
        let d = policy.authorize_mcp(
            &enrollment,
            &sample_assertion("personal", "reader@example.com"),
            &McpCallMeta {
                method: "tools/call".to_owned(),
                tool_name: tool.to_owned(),
                resource_uri: None,
                args_sha256: "abc".to_owned(),
            },
        );
        assert!(!d.allowed, "read-only user MUST be denied on {tool}");
    }

    let unk = policy.authorize_mcp(
        &enrollment,
        &sample_assertion("personal", "reader@example.com"),
        &McpCallMeta {
            method: "custom/mutate".to_owned(),
            tool_name: String::new(),
            resource_uri: None,
            args_sha256: "abc".to_owned(),
        },
    );
    assert!(!unk.allowed);
}

#[test]
fn binary_ingest_part_passes_compute_channel_args_sha256_and_assertion_verifier() {
    let (online_signer, bundle, enrollment) = make_trust_fixture();
    let clock = Arc::new(ManualClock::from_secs(NOW_S));
    let mut allowed = BTreeSet::new();
    allowed.insert("personal".to_owned());
    let policy = EscurelTrustPolicy::new(EscurelPolicyConfig {
        approval_mode: ApprovalMode::SoloConfirm,
        allowed_workspaces: allowed,
        acl_checker: Arc::new(TestAcl::allow_all_for("alice@example.com", "personal")),
        trust_bundle: Some(bundle.clone()),
        read_only_tools: default_read_only_tools(),
    });

    // Non-UTF8 binary PDF chunk!
    let binary_chunk = vec![0xFFu8, 0x00, 0xFE, 0x80, 0x25, 0x50, 0x44, 0x46, 0xFF];
    let args_sha = policy
        .compute_channel_args_sha256("ingest", &binary_chunk)
        .expect("binary ingest.part must hash raw bytes without JSON parse");
    assert_eq!(args_sha, sha256_hex(&binary_chunk));

    let allowed_ch: Vec<String> = ["mcp", "ingest", "events"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    let claims = AssertionClaims {
        channel: "ingest".to_owned(),
        args_sha256: args_sha.clone(),
        res: "personal".to_owned(),
        ..sample_assertion("personal", "alice@example.com")
    };
    let jwt = sign_assertion_with_channels(&online_signer, &claims, &allowed_ch)
        .expect("sign ingest assertion");
    let verifier = datazoo_link_core::AssertionVerifier::with_allowed_channels(
        bundle,
        Some(clock),
        &allowed_ch,
    )
    .expect("verifier");
    let verified = verifier
        .verify(
            &jwt,
            &AssertionVerifyContext {
                expected_outpost_id: "node-1".to_owned(),
                expected_enrollment_gen: 2,
                expected_request_id: "req-1".to_owned(),
                expected_channel: "ingest".to_owned(),
                expected_args_sha256: args_sha,
                expected_res: "personal".to_owned(),
            },
        )
        .expect("verify binary ingest assertion");
    assert!(
        policy
            .authorize_channel("ingest", &enrollment, &verified, &binary_chunk)
            .allowed
    );
}

#[test]
fn sse_hint_enforces_1kib_limit_and_rejects_extra_or_duplicate_fields() {
    let ok = SseHint {
        resource: "inbox".to_owned(),
        cursor: "cur-42".to_owned(),
        acl_epoch: "ep-7".to_owned(),
    };
    let encoded = encode_sse_hint(&ok).expect("valid hint");
    assert!(encoded.len() <= MAX_SSE_HINT_BYTES);
    assert_eq!(
        validate_sse_hint_bytes(encoded.as_bytes()).expect("roundtrip"),
        ok
    );

    let huge = SseHint {
        resource: "inbox".to_owned(),
        cursor: "x".repeat(MAX_SSE_HINT_BYTES),
        acl_epoch: "ep-1".to_owned(),
    };
    assert!(encode_sse_hint(&huge).is_err());

    let leaked = br#"{"resource":"inbox","cursor":"1","acl_epoch":"1","body":"secret"}"#;
    assert!(validate_sse_hint_bytes(leaked).is_err());

    let dup = br#"{"resource":"inbox","resource":"vault","cursor":"1","acl_epoch":"1"}"#;
    assert!(validate_sse_hint_bytes(dup).is_err());
}

struct MockMcpBackend {
    last_req: Mutex<Option<McpForwardRequest>>,
    calls: AtomicUsize,
}

#[async_trait]
impl McpBackend for MockMcpBackend {
    async fn forward(
        &self,
        req: McpForwardRequest,
        _authz: &TrustDecision,
    ) -> std::result::Result<McpForwardResponse, (u16, String)> {
        self.calls.fetch_add(1, Ordering::AcqRel);
        *self.last_req.lock().unwrap() = Some(req);
        let mut headers = BTreeMap::new();
        headers.insert("mcp-session-id".to_owned(), "sess-abc".to_owned());
        headers.insert("mcp-protocol-version".to_owned(), "2025-11-25".to_owned());
        Ok(McpForwardResponse {
            status: 200,
            headers,
            body: br#"{"jsonrpc":"2.0","id":1,"result":{"ok":true}}"#.to_vec(),
        })
    }
}

struct SlowMcpBackend(Arc<AtomicBool>);
#[async_trait]
impl McpBackend for SlowMcpBackend {
    async fn forward(
        &self,
        _req: McpForwardRequest,
        _authz: &TrustDecision,
    ) -> std::result::Result<McpForwardResponse, (u16, String)> {
        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
        self.0.store(true, Ordering::Release);
        Ok(McpForwardResponse {
            status: 200,
            headers: BTreeMap::new(),
            body: br#"{"jsonrpc":"2.0","id":1,"result":{}}"#.to_vec(),
        })
    }
}

struct MockEventSource {
    hints: Vec<SseHint>,
}

#[async_trait]
impl EventHintSource for MockEventSource {
    async fn subscribe(
        &self,
        _workspace: &str,
        _authz: &TrustDecision,
    ) -> std::result::Result<mpsc::Receiver<SseHint>, (u16, String)> {
        let (tx, rx) = mpsc::channel(8);
        for h in &self.hints {
            let _ = tx.send(h.clone()).await;
        }
        Ok(rx)
    }
}

#[tokio::test]
async fn dispatcher_passthrough_audit_disconnect_keeps_task_running_and_sse_hint_cap() {
    let node_sk = ec_generate();
    let signer = Arc::new(LocalSigner::from_signing_key(node_sk).unwrap());
    let ingest = Arc::new(ChunkedIngestService::new(
        "node-1",
        signer,
        Arc::new(InMemoryIngestStore::new()),
    ));
    let mcp = Arc::new(MockMcpBackend {
        last_req: Mutex::new(None),
        calls: AtomicUsize::new(0),
    });
    let events = Arc::new(MockEventSource {
        hints: vec![
            SseHint {
                resource: "inbox".to_owned(),
                cursor: "1".to_owned(),
                acl_epoch: "e1".to_owned(),
            },
            SseHint {
                resource: "inbox".to_owned(),
                cursor: "x".repeat(2048),
                acl_epoch: "e1".to_owned(),
            },
            SseHint {
                resource: "pages".to_owned(),
                cursor: "2".to_owned(),
                acl_epoch: "e1".to_owned(),
            },
        ],
    });
    let audit = Arc::new(InMemoryAuditSink::new());
    let disp = EscurelLinkDispatcher::new(mcp.clone(), events, ingest.clone(), audit.clone());

    let (tx, mut rx) = mpsc::unbounded_channel();
    let sender = FrameSender::new(tx, Arc::new(Semaphore::new(64)));
    let mut req = Frame::new(FrameType::Req);
    req.stream_id = 10;
    req.channel = "mcp".to_owned();
    req.method = "POST".to_owned();
    req.path = "/mcp".to_owned();
    req.headers
        .insert("mcp-session-id".to_owned(), "sess-abc".to_owned());
    req.headers
        .insert("mcp-protocol-version".to_owned(), "2025-11-25".to_owned());
    let body = br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"update_page","arguments":{}}}"#.to_vec();
    let authz = TrustDecision {
        allowed: true,
        paired_subject: "alice@example.com".to_owned(),
        effective_subject: "alice@example.com".to_owned(),
        is_admin: false,
        ..Default::default()
    };
    let ctx = DispatchContext {
        cloud_exp_s: NOW_S + 30,
        deadline_ms: 0,
        cancelled: Arc::new(AtomicBool::new(false)),
        verified_res: "personal".to_owned(),
        credit: None,
    };

    disp.dispatch_mcp(10, authz.clone(), req, body, sender.clone(), ctx.clone())
        .await;
    let first = rx.recv().await.expect("mcp response");
    match first {
        datazoo_link_node::OutboundItem::Frame(f, _) => {
            assert_eq!(f.http_status, 200);
            assert_eq!(
                f.headers.get("mcp-session-id").map(String::as_str),
                Some("sess-abc")
            );
            assert_eq!(
                f.headers.get("mcp-protocol-version").map(String::as_str),
                Some("2025-11-25")
            );
        }
        _ => panic!("expected frame"),
    }
    let recs: Vec<AuditRecord> = audit.snapshot();
    assert_eq!(recs.len(), 1);
    assert_eq!(recs[0].tool, "update_page");
    assert!(recs[0].audited_valid_tool);

    // Invalid path & method rejected!
    let mut bad_path = Frame::new(FrameType::Req);
    bad_path.stream_id = 11;
    bad_path.method = "POST".to_owned();
    bad_path.path = "/admin/secrets".to_owned();
    disp.dispatch_mcp(
        11,
        authz.clone(),
        bad_path,
        Vec::new(),
        sender.clone(),
        ctx.clone(),
    )
    .await;
    if let datazoo_link_node::OutboundItem::Frame(f, _) = rx.recv().await.unwrap() {
        assert_eq!(f.http_status, 403);
    }

    // Detached MCP task survives disconnect: cancel_stream returns `in_flight_rfc` and work + audit finish!
    let finished = Arc::new(AtomicBool::new(false));
    let slow_audit = Arc::new(InMemoryAuditSink::new());
    let slow_disp = Arc::new(EscurelLinkDispatcher::new(
        Arc::new(SlowMcpBackend(finished.clone())),
        Arc::new(IdleEventSource),
        ingest,
        slow_audit.clone(),
    ));
    let sd = slow_disp.clone();
    let s_sender = sender.clone();
    let s_authz = authz.clone();
    let s_ctx = ctx.clone();
    let jh = tokio::spawn(async move {
        let mut r = Frame::new(FrameType::Req);
        r.stream_id = 99;
        r.method = "POST".to_owned();
        r.path = "/w/personal/mcp".to_owned();
        let b = br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"update_page","arguments":{}}}"#.to_vec();
        sd.dispatch_mcp(99, s_authz, r, b, s_sender, s_ctx).await;
    });
    tokio::time::sleep(std::time::Duration::from_millis(15)).await;
    let ack = slow_disp.cancel_stream(99, "disconnect").await;
    assert_eq!(ack.cancel_state, "in_flight_rfc");
    jh.abort(); // simulate transport drop aborting outer dispatch future!
    tokio::time::sleep(std::time::Duration::from_millis(120)).await;
    assert!(
        finished.load(Ordering::Acquire),
        "detached MCP work must complete"
    );
    assert_eq!(
        slow_audit.snapshot().len(),
        1,
        "audit record must still be written"
    );

    // SSE hints channel emits ONLY <= 1 KiB hints (oversized dropped!)
    let mut ev_req = Frame::new(FrameType::Req);
    ev_req.stream_id = 12;
    ev_req.channel = "events".to_owned();
    disp.dispatch_channel("events", 12, authz, ev_req, Vec::new(), sender, ctx)
        .await;
    let mut event_frames = Vec::new();
    while let Ok(item) = rx.try_recv() {
        if let datazoo_link_node::OutboundItem::Frame(f, _) = item
            && f.frame_type == FrameType::Event
        {
            event_frames.push(f);
        }
    }
    assert_eq!(event_frames.len(), 2);
}

#[tokio::test]
async fn chunked_ingest_15mib_resume_idempotent_conflict_and_ram_budget() {
    let node_sk = ec_generate();
    let vk = *node_sk.verifying_key();
    let signer: Arc<dyn CoreSigner> = Arc::new(LocalSigner::from_signing_key(node_sk).unwrap());
    let svc = Arc::new(ChunkedIngestService::new(
        "node-1",
        signer,
        Arc::new(InMemoryIngestStore::new()),
    ));

    let total_len = 15usize << 20;
    let payload: Vec<u8> = (0..total_len).map(|i| (i % 251) as u8).collect();
    let sha = sha256_hex(&payload);
    let total_parts = total_len.div_ceil(INGEST_CHUNK_SIZE_BYTES) as u32;
    assert_eq!(total_parts, 8);

    // Uppercase SHA-256 rejected!
    assert!(
        svc.begin(IngestBeginRequest {
            workspace: "personal".to_owned(),
            event_id: "evt-upper".to_owned(),
            filename: "x.pdf".to_owned(),
            mime: "application/pdf".to_owned(),
            total_size_bytes: total_len as u64,
            content_sha256: sha.to_ascii_uppercase(),
            label_skill: None,
        })
        .is_err()
    );

    let begin1 = svc
        .begin(IngestBeginRequest {
            workspace: "personal".to_owned(),
            event_id: "evt-15m".to_owned(),
            filename: "deck.pdf".to_owned(),
            mime: "application/pdf".to_owned(),
            total_size_bytes: total_len as u64,
            content_sha256: sha.clone(),
            label_skill: None,
        })
        .expect("begin1");
    assert_eq!(begin1.next_part, 0);

    for idx in 0..4u32 {
        let start = (idx as usize) * INGEST_CHUNK_SIZE_BYTES;
        let end = (start + INGEST_CHUNK_SIZE_BYTES).min(total_len);
        let chunk = payload[start..end].to_vec();
        let res = svc
            .put_part(IngestPartRequest {
                upload_id: begin1.upload_id.clone(),
                part_index: idx,
                sha256: sha256_hex(&chunk),
                bytes: chunk,
            })
            .await
            .expect("part");
        assert_eq!(res.next_part, idx + 1);
    }

    let resumed = svc
        .begin(IngestBeginRequest {
            workspace: "personal".to_owned(),
            event_id: "evt-15m".to_owned(),
            filename: "deck.pdf".to_owned(),
            mime: "application/pdf".to_owned(),
            total_size_bytes: total_len as u64,
            content_sha256: sha.clone(),
            label_skill: None,
        })
        .expect("resume");
    assert_eq!(resumed.upload_id, begin1.upload_id);
    assert_eq!(resumed.next_part, 4);

    // Conflict on part 0 (matching expected 2 MiB length, different bytes) -> 409 PART_CONFLICT
    let bad_chunk = vec![0u8; INGEST_CHUNK_SIZE_BYTES];
    let part_err = svc
        .put_part(IngestPartRequest {
            upload_id: begin1.upload_id.clone(),
            part_index: 0,
            sha256: sha256_hex(&bad_chunk),
            bytes: bad_chunk,
        })
        .await
        .unwrap_err();
    assert!(matches!(part_err, AdapterError::PartConflict(_)));

    let mut handles = Vec::new();
    for idx in 4..total_parts {
        let start = (idx as usize) * INGEST_CHUNK_SIZE_BYTES;
        let end = (start + INGEST_CHUNK_SIZE_BYTES).min(total_len);
        let chunk = payload[start..end].to_vec();
        let svc_c = svc.clone();
        let uid = begin1.upload_id.clone();
        handles.push(tokio::spawn(async move {
            svc_c
                .put_part(IngestPartRequest {
                    upload_id: uid,
                    part_index: idx,
                    sha256: sha256_hex(&chunk),
                    bytes: chunk,
                })
                .await
        }));
    }
    for h in handles {
        h.await.expect("join").expect("part ok");
    }

    assert!(svc.max_concurrent_chunks_observed() <= MAX_IN_FLIGHT_CHUNKS);
    assert!(svc.peak_ram_bytes() <= MAX_UPLOAD_RAM_BYTES);
    println!(
        "INGEST_15MIB_STATS max_in_flight={} peak_ram_bytes={}",
        svc.max_concurrent_chunks_observed(),
        svc.peak_ram_bytes()
    );
    assert!(svc.upload_belongs_to_workspace(&begin1.upload_id, "personal"));
    assert!(!svc.upload_belongs_to_workspace(&begin1.upload_id, "shared"));

    let committed = svc
        .commit(
            IngestCommitRequest {
                workspace: "personal".to_owned(),
                event_id: "evt-15m".to_owned(),
                upload_id: Some(begin1.upload_id.clone()),
                total_parts,
                content_sha256: sha.clone(),
            },
            NOW_S,
        )
        .expect("commit");
    assert!(!committed.already_committed);
    assert_eq!(svc.active_ram_bytes(), 0);
    escurel_link_adapter::verify_owner_receipt(&committed.receipt, &vk).expect("valid receipt");

    let dup_ok = svc
        .commit(
            IngestCommitRequest {
                workspace: "personal".to_owned(),
                event_id: "evt-15m".to_owned(),
                upload_id: None,
                total_parts,
                content_sha256: sha,
            },
            NOW_S + 1,
        )
        .expect("idempotent commit");
    assert!(dup_ok.already_committed);
    assert_eq!(dup_ok.receipt, committed.receipt);

    let conflict = svc
        .commit(
            IngestCommitRequest {
                workspace: "personal".to_owned(),
                event_id: "evt-15m".to_owned(),
                upload_id: None,
                total_parts,
                content_sha256: "deadbeef".repeat(8),
            },
            NOW_S + 2,
        )
        .unwrap_err();
    assert!(matches!(conflict, AdapterError::EventIdConflict(_)));
    assert_eq!(conflict.http_status(), 409);
}

#[tokio::test]
async fn chunked_ingest_20mib_file_store_durable_across_restart_and_abort_cleanup() {
    let dir = tempfile::tempdir().expect("tempdir");
    let node_sk = ec_generate();
    let vk = *node_sk.verifying_key();
    let signer: Arc<dyn CoreSigner> = Arc::new(LocalSigner::from_signing_key(node_sk).unwrap());

    let total_len = 20usize << 20;
    let payload: Vec<u8> = (0..total_len).map(|i| (i % 241) as u8).collect();
    let sha = sha256_hex(&payload);
    let total_parts = total_len.div_ceil(INGEST_CHUNK_SIZE_BYTES) as u32;

    let first_receipt = {
        let store = Arc::new(FileIngestStore::new(dir.path()).expect("file store"));
        let svc = Arc::new(ChunkedIngestService::new("node-1", signer.clone(), store));
        let begin = svc
            .begin(IngestBeginRequest {
                workspace: "personal".to_owned(),
                event_id: "evt-20m".to_owned(),
                filename: "big.pdf".to_owned(),
                mime: "application/pdf".to_owned(),
                total_size_bytes: total_len as u64,
                content_sha256: sha.clone(),
                label_skill: Some("reports".to_owned()),
            })
            .expect("begin 20m");
        for idx in 0..total_parts {
            let start = (idx as usize) * INGEST_CHUNK_SIZE_BYTES;
            let end = (start + INGEST_CHUNK_SIZE_BYTES).min(total_len);
            let chunk = payload[start..end].to_vec();
            svc.put_part(IngestPartRequest {
                upload_id: begin.upload_id.clone(),
                part_index: idx,
                sha256: sha256_hex(&chunk),
                bytes: chunk,
            })
            .await
            .expect("part ok");
        }
        assert!(svc.peak_ram_bytes() <= (MAX_IN_FLIGHT_CHUNKS * INGEST_CHUNK_SIZE_BYTES));
        assert_eq!(svc.active_ram_bytes(), 0);
        println!(
            "INGEST_20MIB_FILESTORE_STATS max_in_flight={} peak_ram_bytes={}",
            svc.max_concurrent_chunks_observed(),
            svc.peak_ram_bytes()
        );
        let committed = svc
            .commit(
                IngestCommitRequest {
                    workspace: "personal".to_owned(),
                    event_id: "evt-20m".to_owned(),
                    upload_id: Some(begin.upload_id),
                    total_parts,
                    content_sha256: sha.clone(),
                },
                NOW_S,
            )
            .expect("commit 20m");
        escurel_link_adapter::verify_owner_receipt(&committed.receipt, &vk).expect("receipt valid");
        committed.receipt
    };

    // Reopen FileIngestStore after simulated restart: blob bytes, metadata, idempotency, conflict & revision survive!
    let reopened = Arc::new(FileIngestStore::new(dir.path()).expect("reopen"));
    let persisted = reopened
        .load_committed_blob("personal", "evt-20m")
        .expect("load blob")
        .expect("blob MUST survive commit & restart");
    assert_eq!(sha256_hex(&persisted), sha);
    let meta = reopened
        .load_committed_meta("personal", "evt-20m")
        .expect("load meta")
        .expect("meta present");
    assert_eq!(meta.filename, "big.pdf");
    assert_eq!(meta.label_skill.as_deref(), Some("reports"));
    assert_eq!(meta.receipt, first_receipt);

    let svc2 = ChunkedIngestService::new("node-1", signer, reopened.clone());
    let dup = svc2
        .begin(IngestBeginRequest {
            workspace: "personal".to_owned(),
            event_id: "evt-20m".to_owned(),
            filename: "big.pdf".to_owned(),
            mime: "application/pdf".to_owned(),
            total_size_bytes: total_len as u64,
            content_sha256: sha,
            label_skill: None,
        })
        .expect("idempotent after restart");
    assert!(dup.already_committed);
    assert_eq!(dup.receipt, Some(first_receipt.clone()));

    let conflict = svc2
        .begin(IngestBeginRequest {
            workspace: "personal".to_owned(),
            event_id: "evt-20m".to_owned(),
            filename: "big.pdf".to_owned(),
            mime: "application/pdf".to_owned(),
            total_size_bytes: total_len as u64,
            content_sha256: "deadbeef".repeat(8),
            label_skill: None,
        })
        .unwrap_err();
    assert!(matches!(conflict, AdapterError::EventIdConflict(_)));

    // Monotonic revision survives restart!
    assert!(
        escurel_link_adapter::IngestStore::next_revision(reopened.as_ref(), "personal").unwrap()
            > first_receipt.revision
    );

    // Abandoned session cleanup leaves active_ram == 0
    let ab = svc2
        .begin(IngestBeginRequest {
            workspace: "personal".to_owned(),
            event_id: "evt-abandon".to_owned(),
            filename: "tmp.bin".to_owned(),
            mime: "application/octet-stream".to_owned(),
            total_size_bytes: 1024,
            content_sha256: sha256_hex(&[1u8; 1024]),
            label_skill: None,
        })
        .expect("begin abandon");
    svc2.put_part(IngestPartRequest {
        upload_id: ab.upload_id.clone(),
        part_index: 0,
        sha256: sha256_hex(&[1u8; 1024]),
        bytes: vec![1u8; 1024],
    })
    .await
    .expect("part abandon");
    assert!(svc2.abort_session(&ab.upload_id).expect("abort"));
    assert_eq!(svc2.active_ram_bytes(), 0);
}

struct BigMcpBackend(Vec<u8>);
#[async_trait]
impl McpBackend for BigMcpBackend {
    async fn forward(
        &self,
        _req: McpForwardRequest,
        _authz: &TrustDecision,
    ) -> std::result::Result<McpForwardResponse, (u16, String)> {
        Ok(McpForwardResponse {
            status: 200,
            headers: BTreeMap::new(),
            body: self.0.clone(),
        })
    }
}

struct IdleEventSource;
#[async_trait]
impl EventHintSource for IdleEventSource {
    async fn subscribe(
        &self,
        _workspace: &str,
        _authz: &TrustDecision,
    ) -> std::result::Result<mpsc::Receiver<SseHint>, (u16, String)> {
        let (_tx, rx) = mpsc::channel(1);
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            drop(_tx);
        });
        Ok(rx)
    }
}

struct RecordingApprovalHandler(Arc<AtomicUsize>);
#[async_trait]
impl ApprovalHandler for RecordingApprovalHandler {
    async fn apply(&self, _approval: ApprovalV2Claims) -> std::result::Result<(), (u16, String)> {
        self.0.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
}

#[tokio::test]
async fn dispatcher_chunks_large_mcp_response_ci_headers_abort_cancels_sse_and_wires_approval() {
    let big_body = vec![b'A'; (600 << 10) + 17];
    let node_sk = ec_generate();
    let signer = Arc::new(LocalSigner::from_signing_key(node_sk).unwrap());
    let ingest = Arc::new(ChunkedIngestService::new(
        "node-1",
        signer,
        Arc::new(InMemoryIngestStore::new()),
    ));
    let disp_no_approval = EscurelLinkDispatcher::new(
        Arc::new(BigMcpBackend(big_body.clone())),
        Arc::new(IdleEventSource),
        ingest.clone(),
        Arc::new(InMemoryAuditSink::new()),
    );

    let (tx, mut rx) = mpsc::unbounded_channel();
    let sender = FrameSender::new(tx, Arc::new(Semaphore::new(64)));
    let authz = TrustDecision {
        allowed: true,
        effective_subject: "alice@example.com".to_owned(),
        is_admin: false,
        ..Default::default()
    };
    let cancelled = Arc::new(AtomicBool::new(false));
    let ctx = DispatchContext {
        cloud_exp_s: NOW_S + 30,
        deadline_ms: 0,
        cancelled: cancelled.clone(),
        verified_res: "personal".to_owned(),
        credit: None,
    };

    let mut req = Frame::new(FrameType::Req);
    req.stream_id = 20;
    req.method = "POST".to_owned();
    req.path = "/mcp".to_owned();
    disp_no_approval
        .dispatch_mcp(
            20,
            authz.clone(),
            req,
            Vec::new(),
            sender.clone(),
            ctx.clone(),
        )
        .await;
    let mut reassembled = Vec::new();
    let mut frame_count = 0usize;
    let mut saw_eof = false;
    while let Ok(item) = rx.try_recv() {
        if let datazoo_link_node::OutboundItem::Frame(f, _) = item {
            let chunk = b64std_decode(&f.payload_b64).expect("valid b64");
            assert!(chunk.len() <= MAX_FRAME_RAW_BYTES);
            reassembled.extend_from_slice(&chunk);
            saw_eof = f.eof;
            frame_count += 1;
        }
    }
    assert!(frame_count >= 3);
    assert!(saw_eof);
    assert_eq!(reassembled, big_body);

    // Uppercase X-Upload-Id / X-Part-Index / X-Content-SHA256 + ingest.abort
    let part_data = b"hello chunk".to_vec();
    let begin = ingest
        .begin(IngestBeginRequest {
            workspace: "personal".to_owned(),
            event_id: "evt-ci".to_owned(),
            filename: "a.txt".to_owned(),
            mime: "text/plain".to_owned(),
            total_size_bytes: part_data.len() as u64,
            content_sha256: sha256_hex(&part_data),
            label_skill: None,
        })
        .expect("begin");
    let mut part_req = Frame::new(FrameType::Req);
    part_req.stream_id = 22;
    part_req.channel = "ingest".to_owned();
    part_req.path = "ingest.part".to_owned();
    part_req
        .headers
        .insert("X-Upload-Id".to_owned(), begin.upload_id.clone());
    part_req
        .headers
        .insert("X-Part-Index".to_owned(), "0".to_owned());
    part_req
        .headers
        .insert("X-Content-SHA256".to_owned(), sha256_hex(&part_data));
    disp_no_approval
        .dispatch_channel(
            "ingest",
            22,
            authz.clone(),
            part_req,
            part_data,
            sender.clone(),
            ctx.clone(),
        )
        .await;
    if let datazoo_link_node::OutboundItem::Frame(f, _) = rx.recv().await.expect("ingest resp") {
        assert_eq!(f.http_status, 200);
    }

    let mut abort_req = Frame::new(FrameType::Req);
    abort_req.stream_id = 23;
    abort_req.channel = "ingest".to_owned();
    abort_req.path = "ingest.abort".to_owned();
    abort_req
        .headers
        .insert("X-Upload-Id".to_owned(), begin.upload_id);
    disp_no_approval
        .dispatch_channel(
            "ingest",
            23,
            authz.clone(),
            abort_req,
            Vec::new(),
            sender.clone(),
            ctx.clone(),
        )
        .await;
    if let datazoo_link_node::OutboundItem::Frame(f, _) = rx.recv().await.expect("abort resp") {
        assert_eq!(f.http_status, 200);
    }

    // Idle SSE stream wakes promptly when ctx.cancelled flips true!
    let cancel_flag = cancelled.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
        cancel_flag.store(true, Ordering::Release);
    });
    let mut ev_req = Frame::new(FrameType::Req);
    ev_req.stream_id = 24;
    ev_req.channel = "events".to_owned();
    tokio::time::timeout(
        std::time::Duration::from_secs(1),
        disp_no_approval.dispatch_channel("events", 24, authz, ev_req, Vec::new(), sender, ctx),
    )
    .await
    .expect("SSE stream must exit promptly on cancel");

    let sample_app = ApprovalV2Claims {
        iss: "https://gw.escurel.test".to_owned(),
        tid: "tenant-1".to_owned(),
        aud: "node-1:2".to_owned(),
        jti: "a-2".to_owned(),
        req_id: "r-2".to_owned(),
        req_sub: "alice@example.com".to_owned(),
        app_sub: "bob@example.com".to_owned(),
        sid: "sid".to_owned(),
        client: "cli".to_owned(),
        tool: "promote_draft".to_owned(),
        routes: vec![],
        args_sha256: "abc".to_owned(),
        policy_fp: "fp".to_owned(),
        max_rows: 10,
        iat: NOW_S,
        exp: NOW_S + 300,
    };
    assert_eq!(
        disp_no_approval
            .apply_approval_v2(sample_app.clone())
            .await
            .http_status,
        501
    );

    let applied = Arc::new(AtomicUsize::new(0));
    let disp_with_approval =
        disp_no_approval.with_approval_handler(Arc::new(RecordingApprovalHandler(applied.clone())));
    assert_eq!(
        disp_with_approval
            .apply_approval_v2(sample_app)
            .await
            .http_status,
        200
    );
    assert_eq!(applied.load(Ordering::Acquire), 1);
}

struct MockDropGateway {
    rev_result: Mutex<std::result::Result<RevocationDelta, AdapterError>>,
    list_calls: AtomicUsize,
    drops: Mutex<Vec<(PendingDropSummary, Vec<Vec<u8>>)>>,
    acks: Mutex<Vec<(String, String, OwnerReceipt)>>,
    nacks: Mutex<Vec<(String, String, NackReason)>>,
    fail_next_ack: AtomicBool,
}

#[async_trait]
impl DropGatewayClient for MockDropGateway {
    async fn sync_revocations(
        &self,
        _since_seq: u64,
    ) -> escurel_link_adapter::Result<RevocationDelta> {
        self.rev_result.lock().unwrap().clone()
    }
    async fn list_drops(&self) -> escurel_link_adapter::Result<Vec<PendingDropSummary>> {
        self.list_calls.fetch_add(1, Ordering::AcqRel);
        Ok(self
            .drops
            .lock()
            .unwrap()
            .iter()
            .map(|(s, _)| s.clone())
            .collect())
    }
    async fn fetch_part(
        &self,
        drop_id: &str,
        part_index: u32,
    ) -> escurel_link_adapter::Result<Vec<u8>> {
        let g = self.drops.lock().unwrap();
        let (_, parts) = g
            .iter()
            .find(|(s, _)| s.drop_id == drop_id)
            .ok_or_else(|| AdapterError::NotFound(drop_id.to_owned()))?;
        parts
            .get(part_index as usize)
            .cloned()
            .ok_or_else(|| AdapterError::NotFound(format!("{part_index}")))
    }
    async fn ack_drop(
        &self,
        drop_id: &str,
        event_id: &str,
        receipt: &OwnerReceipt,
    ) -> escurel_link_adapter::Result<()> {
        if self.fail_next_ack.swap(false, Ordering::AcqRel) {
            return Err(AdapterError::UpstreamError("simulated lost ack".to_owned()));
        }
        self.acks
            .lock()
            .unwrap()
            .push((drop_id.to_owned(), event_id.to_owned(), receipt.clone()));
        Ok(())
    }
    async fn nack_drop(
        &self,
        drop_id: &str,
        event_id: &str,
        reason: NackReason,
    ) -> escurel_link_adapter::Result<()> {
        self.nacks
            .lock()
            .unwrap()
            .push((drop_id.to_owned(), event_id.to_owned(), reason));
        Ok(())
    }
}

struct MockKeyDir(HashMap<(String, String), (VerifyingKey, String)>);
impl SenderKeyDirectory for MockKeyDir {
    fn lookup_device(
        &self,
        tenant: &str,
        device_id: &str,
    ) -> escurel_link_adapter::Result<Option<SenderDeviceRecord>> {
        Ok(self
            .0
            .get(&(tenant.to_owned(), device_id.to_owned()))
            .map(|(vk, sub)| SenderDeviceRecord {
                verifying_key: *vk,
                owner_sub: sub.clone(),
            }))
    }
}

#[derive(Default)]
struct MockCommitSink {
    committed: Mutex<HashMap<(String, String), (String, OwnerReceipt)>>,
    rev: Mutex<u64>,
}
impl DropCommitSink for MockCommitSink {
    fn get_committed(
        &self,
        workspace: &str,
        event_id: &str,
    ) -> escurel_link_adapter::Result<Option<(String, OwnerReceipt)>> {
        Ok(self
            .committed
            .lock()
            .unwrap()
            .get(&(workspace.to_owned(), event_id.to_owned()))
            .cloned())
    }
    fn next_revision(&self, _workspace: &str) -> escurel_link_adapter::Result<u64> {
        let mut g = self.rev.lock().unwrap();
        *g += 1;
        Ok(*g)
    }
    fn get_pending_ack(
        &self,
        _drop_id: &str,
        _ct_sha: &str,
    ) -> escurel_link_adapter::Result<Option<(String, OwnerReceipt)>> {
        Ok(None)
    }
    fn record_pending_ack(
        &self,
        _drop_id: &str,
        _ct_sha: &str,
        _event_id: &str,
        _receipt: &OwnerReceipt,
    ) -> escurel_link_adapter::Result<()> {
        Ok(())
    }
    fn clear_pending_ack(&self, _drop_id: &str, _ct_sha: &str) -> escurel_link_adapter::Result<()> {
        Ok(())
    }
    fn commit_drop_atomic(
        &self,
        _drop_id: &str,
        _ciphertext_sha256: &str,
        aad: &DropAad,
        inner: &DropInnerPayload,
        _content: &[u8],
        receipt: &OwnerReceipt,
    ) -> escurel_link_adapter::Result<DropCommitOutcome> {
        let mut g = self.committed.lock().unwrap();
        let key = (aad.workspace.clone(), aad.event_id.clone());
        if let Some((sha, existing)) = g.get(&key) {
            return if sha == &inner.content_sha256 {
                Ok(DropCommitOutcome::AlreadyCommitted(existing.clone()))
            } else {
                Ok(DropCommitOutcome::Conflict)
            };
        }
        g.insert(key, (inner.content_sha256.clone(), receipt.clone()));
        Ok(DropCommitOutcome::Committed(receipt.clone()))
    }
}

#[allow(clippy::too_many_arguments)]
fn build_drop(
    kp: &HpkeKeypair,
    sender_sk: &p256::ecdsa::SigningKey,
    dev_id: &str,
    sub: &str,
    ws: &str,
    event_id: &str,
    issued_at: i64,
    content: &[u8],
) -> (PendingDropSummary, Vec<Vec<u8>>) {
    let aad = DropAad {
        tenant: "tenant-1".to_owned(),
        target_node_id: "node-1".to_owned(),
        enc_kid: kp.enc_kid().to_owned(),
        enrollment_gen: 2,
        workspace: ws.to_owned(),
        sender_device_id: dev_id.to_owned(),
        event_id: event_id.to_owned(),
        expires_at_unix: issued_at + DEFAULT_DROP_TTL_SEC,
    };
    let inner = sign_inner_capture_request(
        sender_sk,
        &aad,
        dev_id,
        sub,
        ws,
        event_id,
        issued_at,
        content,
        "note.md",
        "text/markdown",
        None,
    )
    .expect("sign");
    let (env, parts) = seal_drop(
        kp.public_key(),
        kp.enc_kid(),
        aad,
        &inner,
        content,
        issued_at,
    )
    .expect("seal");
    (
        PendingDropSummary {
            drop_id: format!("drop-{event_id}"),
            envelope: env,
        },
        parts.into_iter().map(|p| p.bytes).collect(),
    )
}

#[tokio::test]
async fn drainer_enforces_barrier_subject_binding_revokes_acl_conflict_and_idempotent_ack() {
    let clock = Arc::new(ManualClock::from_secs(NOW_S));
    let kp = Arc::new(HpkeKeypair::generate("node-1", 2).expect("kp"));
    let other_kp = HpkeKeypair::generate("node-1", 2).expect("other kp");
    let node_sk = ec_generate();
    let node_vk = *node_sk.verifying_key();
    let receipt_signer: Arc<dyn CoreSigner> =
        Arc::new(LocalSigner::from_signing_key(node_sk).unwrap());

    let alice_sk = ec_generate();
    let revoked_sk = ec_generate();
    let mallory_sk = ec_generate();
    let mut keys = HashMap::new();
    keys.insert(
        ("tenant-1".to_owned(), "phone-alice".to_owned()),
        (*alice_sk.verifying_key(), "alice@example.com".to_owned()),
    );
    keys.insert(
        ("tenant-1".to_owned(), "phone-lost".to_owned()),
        (*revoked_sk.verifying_key(), "alice@example.com".to_owned()),
    );
    keys.insert(
        ("tenant-1".to_owned(), "dev-mallory".to_owned()),
        (
            *mallory_sk.verifying_key(),
            "mallory@example.com".to_owned(),
        ),
    );

    let mut hostile = build_drop(
        &kp,
        &alice_sk,
        "phone-alice",
        "alice@example.com",
        "personal",
        "evt-hostile",
        NOW_S - 60,
        b"x",
    );
    hostile.0.envelope.total_ciphertext_bytes = usize::MAX;

    let drops = vec![
        hostile,
        build_drop(
            &kp,
            &alice_sk,
            "phone-alice",
            "alice@example.com",
            "personal",
            "evt-ok",
            NOW_S - 60,
            b"hello",
        ),
        // Mallory tries to impersonate alice@example.com using Mallory's own enrolled key!
        build_drop(
            &kp,
            &mallory_sk,
            "dev-mallory",
            "alice@example.com",
            "personal",
            "evt-impersonate",
            NOW_S - 60,
            b"pwn",
        ),
        build_drop(
            &kp,
            &revoked_sk,
            "phone-lost",
            "alice@example.com",
            "personal",
            "evt-revoked",
            NOW_S - 60,
            b"bye",
        ),
        build_drop(
            &kp,
            &alice_sk,
            "phone-alice",
            "alice@example.com",
            "forbidden",
            "evt-acl",
            NOW_S - 60,
            b"nope",
        ),
        build_drop(
            &other_kp,
            &alice_sk,
            "phone-alice",
            "alice@example.com",
            "personal",
            "evt-key",
            NOW_S - 60,
            b"wrongkey",
        ),
        build_drop(
            &kp,
            &alice_sk,
            "phone-alice",
            "alice@example.com",
            "personal",
            "evt-old",
            NOW_S - DEFAULT_MAX_OFFLINE_AGE_SEC - 10,
            b"stale",
        ),
        // Conflicting content for same event_id evt-ok -> MUST NACK event_id_conflict!
        {
            let mut c = build_drop(
                &kp,
                &alice_sk,
                "phone-alice",
                "alice@example.com",
                "personal",
                "evt-ok",
                NOW_S - 50,
                b"different-content",
            );
            c.0.drop_id = "drop-evt-ok-conflict".to_owned();
            c
        },
    ];

    let gw = Arc::new(MockDropGateway {
        rev_result: Mutex::new(Err(AdapterError::UpstreamError(
            "gateway unreachable".to_owned(),
        ))),
        list_calls: AtomicUsize::new(0),
        drops: Mutex::new(drops),
        acks: Mutex::new(Vec::new()),
        nacks: Mutex::new(Vec::new()),
        fail_next_ack: AtomicBool::new(true),
    });
    let rev_store = Arc::new(InMemoryRevocationStore::new());
    let sink = Arc::new(MockCommitSink::default());
    let drainer = OfflineDropDrainer::new(
        "tenant-1",
        "node-1",
        kp.clone(),
        receipt_signer,
        gw.clone(),
        rev_store.clone(),
        Arc::new(MockKeyDir(keys)),
        Arc::new(TestAcl::allow_all_for("alice@example.com", "personal")),
        sink.clone(),
        DEFAULT_MAX_OFFLINE_AGE_SEC,
    )
    .with_clock(clock);

    // 1. Revocation sync failure -> MUST fail closed and NEVER call list_drops!
    assert!(matches!(
        drainer.drain_once(NOW_S).await.unwrap_err(),
        AdapterError::RevocationSyncFailed(_)
    ));
    assert_eq!(gw.list_calls.load(Ordering::Acquire), 0);

    // 2. Revocation sync succeeds with phone-lost revoked
    *gw.rev_result.lock().unwrap() = Ok(RevocationDelta {
        revocation_seq: 5,
        revoked_device_ids: vec!["phone-lost".to_owned()],
        revoked_subs: vec![],
    });
    let summary = drainer.drain_once(NOW_S).await.expect("drain ok");
    assert_eq!(summary.revocation_seq, 5);
    assert_eq!(rev_store.current_seq(), 5);
    assert_eq!(*sink.rev.lock().unwrap(), 1);
    assert_eq!(sink.committed.lock().unwrap().len(), 1);

    let nacks = gw.nacks.lock().unwrap().clone();
    assert!(nacks.contains(&(
        "drop-evt-hostile".to_owned(),
        "evt-hostile".to_owned(),
        NackReason::InvalidPayload
    )));
    assert!(nacks.contains(&(
        "drop-evt-impersonate".to_owned(),
        "evt-impersonate".to_owned(),
        NackReason::KeyMismatch
    )));
    assert!(nacks.contains(&(
        "drop-evt-revoked".to_owned(),
        "evt-revoked".to_owned(),
        NackReason::Revoked
    )));
    assert!(nacks.contains(&(
        "drop-evt-acl".to_owned(),
        "evt-acl".to_owned(),
        NackReason::AclDenied
    )));
    assert!(nacks.contains(&(
        "drop-evt-key".to_owned(),
        "evt-key".to_owned(),
        NackReason::KeyMismatch
    )));
    assert!(nacks.contains(&(
        "drop-evt-old".to_owned(),
        "evt-old".to_owned(),
        NackReason::Expired
    )));
    assert!(nacks.contains(&(
        "drop-evt-ok-conflict".to_owned(),
        "evt-ok".to_owned(),
        NackReason::EventIdConflict
    )));

    // 3. Rollback revocation_seq (4 < 5) -> MUST fail closed and NEVER call list_drops!
    *gw.rev_result.lock().unwrap() = Ok(RevocationDelta {
        revocation_seq: 4,
        revoked_device_ids: vec![],
        revoked_subs: vec![],
    });
    assert!(matches!(
        drainer.drain_once(NOW_S + 1).await.unwrap_err(),
        AdapterError::RevocationSyncFailed(_)
    ));
    assert_eq!(gw.list_calls.load(Ordering::Acquire), 1);

    // 4. Retry drain with seq=5 -> evt-ok redelivers idempotently WITHOUT burning a revision!
    *gw.rev_result.lock().unwrap() = Ok(RevocationDelta {
        revocation_seq: 5,
        revoked_device_ids: vec!["phone-lost".to_owned()],
        revoked_subs: vec![],
    });
    let summary2 = drainer.drain_once(NOW_S + 2).await.expect("retry drain");
    assert_eq!(*sink.rev.lock().unwrap(), 1);
    assert!(
        summary2
            .outcomes
            .iter()
            .any(|o| matches!(o, DrainOutcome::Acked { event_id, .. } if event_id == "evt-ok"))
    );
    let acks = gw.acks.lock().unwrap().clone();
    assert_eq!(acks.len(), 1);
    escurel_link_adapter::verify_owner_receipt(&acks[0].2, &node_vk).expect("receipt sig valid");
}

#[tokio::test]
async fn round2_audit_regressions_cancel_audit_lock_corrupt_meta_idle_reap_pending_ack_and_inactive_confirm()
 {
    // 1. P1 #1: Explicit notifications/cancelled STILL writes fallback AuditRecord (499);
    //    GET /mcp -> 405 and DELETE w/ body -> 400.
    let node_sk = ec_generate();
    let signer = Arc::new(LocalSigner::from_signing_key(node_sk).unwrap());
    let ingest = Arc::new(ChunkedIngestService::new(
        "node-1",
        signer.clone(),
        Arc::new(InMemoryIngestStore::new()),
    ));
    let cancel_audit = Arc::new(InMemoryAuditSink::new());
    let slow_done = Arc::new(AtomicBool::new(false));
    let disp = Arc::new(EscurelLinkDispatcher::new(
        Arc::new(SlowMcpBackend(slow_done)),
        Arc::new(IdleEventSource),
        ingest,
        cancel_audit.clone(),
    ));
    let (tx, mut rx) = mpsc::unbounded_channel();
    let sender = FrameSender::new(tx, Arc::new(Semaphore::new(64)));
    let authz = TrustDecision {
        allowed: true,
        effective_subject: "alice@example.com".to_owned(),
        is_admin: false,
        ..Default::default()
    };
    let ctx = DispatchContext {
        cloud_exp_s: NOW_S + 30,
        deadline_ms: 0,
        cancelled: Arc::new(AtomicBool::new(false)),
        verified_res: "personal".to_owned(),
        credit: None,
    };

    let mut get_req = Frame::new(FrameType::Req);
    get_req.stream_id = 301;
    get_req.method = "GET".to_owned();
    get_req.path = "/mcp".to_owned();
    disp.dispatch_mcp(
        301,
        authz.clone(),
        get_req,
        Vec::new(),
        sender.clone(),
        ctx.clone(),
    )
    .await;
    if let datazoo_link_node::OutboundItem::Frame(f, _) = rx.recv().await.unwrap() {
        assert_eq!(f.http_status, 405);
    }

    let mut del_req = Frame::new(FrameType::Req);
    del_req.stream_id = 302;
    del_req.method = "DELETE".to_owned();
    del_req.path = "/mcp".to_owned();
    disp.dispatch_mcp(
        302,
        authz.clone(),
        del_req,
        br#"{"jsonrpc":"2.0","method":"tools/call"}"#.to_vec(),
        sender.clone(),
        ctx.clone(),
    )
    .await;
    if let datazoo_link_node::OutboundItem::Frame(f, _) = rx.recv().await.unwrap() {
        assert_eq!(f.http_status, 400);
    }

    let disp_c = disp.clone();
    let s_c = sender.clone();
    let jh = tokio::spawn(async move {
        let mut r = Frame::new(FrameType::Req);
        r.stream_id = 303;
        r.method = "POST".to_owned();
        r.path = "/mcp".to_owned();
        let b = br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"update_page","arguments":{}}}"#.to_vec();
        disp_c.dispatch_mcp(303, authz, r, b, s_c, ctx).await;
    });
    tokio::time::sleep(std::time::Duration::from_millis(15)).await;
    let ack = disp.cancel_stream(303, "notifications/cancelled").await;
    assert_eq!(ack.cancel_state, "cancelled");
    let _ = jh.await;
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    assert!(
        cancel_audit
            .snapshot()
            .iter()
            .any(|r| r.tool == "update_page" && r.status == 499),
        "cancelled detached task must still emit fallback audit record"
    );

    // 2. P1 #2: Exclusive advisory lock blocks second FileIngestStore; corrupt meta fails closed!
    let dir = tempfile::tempdir().expect("tempdir");
    let store1 = FileIngestStore::new(dir.path()).expect("first store");
    assert!(
        FileIngestStore::new(dir.path()).is_err(),
        "second lock must fail"
    );
    drop(store1);
    std::fs::write(dir.path().join("meta").join("bad.json"), b"{corrupt").unwrap();
    assert!(
        FileIngestStore::new(dir.path()).is_err(),
        "corrupt metadata must fail closed on startup"
    );

    // 3. P1 #3: Idle Active sessions are automatically reaped on begin()!
    let svc = ChunkedIngestService::new(
        "node-1",
        signer.clone(),
        Arc::new(InMemoryIngestStore::new()),
    )
    .with_idle_session_ttl(std::time::Duration::from_millis(15));
    let _u1 = svc
        .begin(IngestBeginRequest {
            workspace: "personal".to_owned(),
            event_id: "evt-idle-1".to_owned(),
            filename: "a.bin".to_owned(),
            mime: "application/octet-stream".to_owned(),
            total_size_bytes: 16,
            content_sha256: sha256_hex(&[0u8; 16]),
            label_skill: None,
        })
        .unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    let u2 = svc
        .begin(IngestBeginRequest {
            workspace: "personal".to_owned(),
            event_id: "evt-idle-1".to_owned(),
            filename: "a.bin".to_owned(),
            mime: "application/octet-stream".to_owned(),
            total_size_bytes: 16,
            content_sha256: sha256_hex(&[0u8; 16]),
            label_skill: None,
        })
        .unwrap();
    assert_ne!(
        u2.upload_id, _u1.upload_id,
        "idle session should have been reaped"
    );

    // 4. P1 #4: Pending-ACK replay succeeds even AFTER drop expires (no terminal NACK!)
    struct PendingAckSink {
        committed: Mutex<HashMap<(String, String), (String, OwnerReceipt)>>,
        pending: Mutex<HashMap<(String, String), (String, OwnerReceipt)>>,
        rev: Mutex<u64>,
    }
    impl DropCommitSink for PendingAckSink {
        fn get_pending_ack(
            &self,
            drop_id: &str,
            ct_sha: &str,
        ) -> escurel_link_adapter::Result<Option<(String, OwnerReceipt)>> {
            Ok(self
                .pending
                .lock()
                .unwrap()
                .get(&(drop_id.to_owned(), ct_sha.to_owned()))
                .cloned())
        }
        fn record_pending_ack(
            &self,
            drop_id: &str,
            ct_sha: &str,
            event_id: &str,
            receipt: &OwnerReceipt,
        ) -> escurel_link_adapter::Result<()> {
            self.pending.lock().unwrap().insert(
                (drop_id.to_owned(), ct_sha.to_owned()),
                (event_id.to_owned(), receipt.clone()),
            );
            Ok(())
        }
        fn clear_pending_ack(
            &self,
            drop_id: &str,
            ct_sha: &str,
        ) -> escurel_link_adapter::Result<()> {
            self.pending
                .lock()
                .unwrap()
                .remove(&(drop_id.to_owned(), ct_sha.to_owned()));
            Ok(())
        }
        fn get_committed(
            &self,
            workspace: &str,
            event_id: &str,
        ) -> escurel_link_adapter::Result<Option<(String, OwnerReceipt)>> {
            Ok(self
                .committed
                .lock()
                .unwrap()
                .get(&(workspace.to_owned(), event_id.to_owned()))
                .cloned())
        }
        fn next_revision(&self, _workspace: &str) -> escurel_link_adapter::Result<u64> {
            let mut g = self.rev.lock().unwrap();
            *g += 1;
            Ok(*g)
        }
        fn commit_drop_atomic(
            &self,
            drop_id: &str,
            ciphertext_sha256: &str,
            aad: &DropAad,
            inner: &DropInnerPayload,
            _content: &[u8],
            receipt: &OwnerReceipt,
        ) -> escurel_link_adapter::Result<DropCommitOutcome> {
            self.committed.lock().unwrap().insert(
                (aad.workspace.clone(), aad.event_id.clone()),
                (inner.content_sha256.clone(), receipt.clone()),
            );
            // Atomically record pending-ACK alongside commit!
            self.pending.lock().unwrap().insert(
                (drop_id.to_owned(), ciphertext_sha256.to_owned()),
                (inner.event_id.clone(), receipt.clone()),
            );
            Ok(DropCommitOutcome::Committed(receipt.clone()))
        }
    }

    let clock = Arc::new(ManualClock::from_secs(NOW_S));
    let kp = Arc::new(HpkeKeypair::generate("node-1", 2).unwrap());
    let alice_sk = ec_generate();
    let mut keys = HashMap::new();
    keys.insert(
        ("tenant-1".to_owned(), "phone-alice".to_owned()),
        (*alice_sk.verifying_key(), "alice@example.com".to_owned()),
    );
    let drop_item = build_drop(
        &kp,
        &alice_sk,
        "phone-alice",
        "alice@example.com",
        "personal",
        "evt-pa",
        NOW_S - 10,
        b"important",
    );
    let gw = Arc::new(MockDropGateway {
        rev_result: Mutex::new(Ok(RevocationDelta {
            revocation_seq: 1,
            revoked_device_ids: vec![],
            revoked_subs: vec![],
        })),
        list_calls: AtomicUsize::new(0),
        drops: Mutex::new(vec![drop_item]),
        acks: Mutex::new(Vec::new()),
        nacks: Mutex::new(Vec::new()),
        fail_next_ack: AtomicBool::new(true),
    });
    let pa_sink = Arc::new(PendingAckSink {
        committed: Mutex::new(HashMap::new()),
        pending: Mutex::new(HashMap::new()),
        rev: Mutex::new(0),
    });
    let drainer = OfflineDropDrainer::new(
        "tenant-1",
        "node-1",
        kp,
        signer,
        gw.clone(),
        Arc::new(InMemoryRevocationStore::new()),
        Arc::new(MockKeyDir(keys)),
        Arc::new(TestAcl::allow_all_for("alice@example.com", "personal")),
        pa_sink.clone(),
        DEFAULT_MAX_OFFLINE_AGE_SEC,
    )
    .with_clock(clock.clone());
    // Attempt 1 commits + records pending ACK, ACK fails in flight
    let s1 = drainer.drain_once(NOW_S).await.unwrap();
    assert!(matches!(
        s1.outcomes[0],
        DrainOutcome::RetryableError { .. }
    ));
    // Jump clock +30 days (far past 7-day TTL!) — attempt 2 MUST replay ACK, NOT NACK Expired!
    clock.set_secs(NOW_S + 30 * 86_400);
    let s2 = drainer.drain_once(NOW_S + 30 * 86_400).await.unwrap();
    assert!(matches!(s2.outcomes[0], DrainOutcome::Acked { .. }));
    assert!(gw.nacks.lock().unwrap().is_empty());
    assert!(pa_sink.pending.lock().unwrap().is_empty());

    // 5. P1 #5: Inactive enrollment rejected by verify_solo_confirm before touching ReplayLedger!
    let (online_signer, bundle, mut inactive_enrollment) = make_trust_fixture();
    inactive_enrollment.active = false;
    let mut allowed = BTreeSet::new();
    allowed.insert("personal".to_owned());
    let solo = EscurelTrustPolicy::new(EscurelPolicyConfig {
        approval_mode: ApprovalMode::SoloConfirm,
        allowed_workspaces: allowed,
        acl_checker: Arc::new(TestAcl::allow_all_for("alice@example.com", "personal")),
        trust_bundle: Some(bundle.clone()),
        read_only_tools: default_read_only_tools(),
    });
    let c_claims = ConfirmClaims {
        iss: "https://gw.escurel.test".to_owned(),
        tid: "tenant-1".to_owned(),
        aud: "node-1:2".to_owned(),
        res: "personal".to_owned(),
        jti: "c-inactive".to_owned(),
        req_id: "r-inactive".to_owned(),
        sub: "alice@example.com".to_owned(),
        device_id: "phone-1".to_owned(),
        tool: "promote_draft".to_owned(),
        args_sha256: "abc123".to_owned(),
        policy_fp: "fp-1".to_owned(),
        iat: NOW_S,
        exp: NOW_S + 120,
    };
    let c_jwt = sign_confirm(&online_signer, &c_claims, solo.tool_grammar()).unwrap();
    let cv = ConfirmVerifier::new(bundle, Some(Arc::new(ManualClock::from_secs(NOW_S)))).unwrap();
    let cctx = ConfirmVerifyContext {
        expected_node_id: "node-1".to_owned(),
        expected_enrollment_gen: 2,
        expected_res: "personal".to_owned(),
        expected_sub: "alice@example.com".to_owned(),
        expected_device_id: "phone-1".to_owned(),
        expected_req_id: "r-inactive".to_owned(),
        expected_tool: "promote_draft".to_owned(),
        expected_args_sha256: "abc123".to_owned(),
        expected_policy_fp: "fp-1".to_owned(),
        tool_grammar: solo.tool_grammar(),
    };
    let replay = InMemoryReplayLedger::new(16, Some(Arc::new(ManualClock::from_secs(NOW_S))));
    assert!(
        solo.verify_solo_confirm(&c_jwt, &inactive_enrollment, &cctx, &cv, &replay)
            .is_err()
    );
}

#[tokio::test]
async fn round3_audit_regressions_pending_ack_error_and_orphan_blob_recovery() {
    // 1. P1 #1(b): get_pending_ack storage error MUST return RetryableError (never fall through to NACK!)
    struct FailingPendingAckSink;
    impl DropCommitSink for FailingPendingAckSink {
        fn get_pending_ack(
            &self,
            _drop_id: &str,
            _ct_sha: &str,
        ) -> escurel_link_adapter::Result<Option<(String, OwnerReceipt)>> {
            Err(AdapterError::StorageError("db locked".to_owned()))
        }
        fn record_pending_ack(
            &self,
            _drop_id: &str,
            _ct_sha: &str,
            _event_id: &str,
            _receipt: &OwnerReceipt,
        ) -> escurel_link_adapter::Result<()> {
            Ok(())
        }
        fn clear_pending_ack(
            &self,
            _drop_id: &str,
            _ct_sha: &str,
        ) -> escurel_link_adapter::Result<()> {
            Ok(())
        }
        fn get_committed(
            &self,
            _ws: &str,
            _eid: &str,
        ) -> escurel_link_adapter::Result<Option<(String, OwnerReceipt)>> {
            Ok(None)
        }
        fn next_revision(&self, _ws: &str) -> escurel_link_adapter::Result<u64> {
            Ok(1)
        }
        fn commit_drop_atomic(
            &self,
            _drop_id: &str,
            _ct_sha: &str,
            _aad: &DropAad,
            _inner: &DropInnerPayload,
            _content: &[u8],
            receipt: &OwnerReceipt,
        ) -> escurel_link_adapter::Result<DropCommitOutcome> {
            Ok(DropCommitOutcome::Committed(receipt.clone()))
        }
    }

    let kp = Arc::new(HpkeKeypair::generate("node-1", 2).unwrap());
    let node_sk = ec_generate();
    let signer: Arc<dyn CoreSigner> = Arc::new(LocalSigner::from_signing_key(node_sk).unwrap());
    let alice_sk = ec_generate();
    let mut keys = HashMap::new();
    keys.insert(
        ("tenant-1".to_owned(), "phone-alice".to_owned()),
        (*alice_sk.verifying_key(), "alice@example.com".to_owned()),
    );
    let drop_item = build_drop(
        &kp,
        &alice_sk,
        "phone-alice",
        "alice@example.com",
        "personal",
        "evt-pa-err",
        NOW_S - 10,
        b"important",
    );
    let gw = Arc::new(MockDropGateway {
        rev_result: Mutex::new(Ok(RevocationDelta {
            revocation_seq: 1,
            revoked_device_ids: vec![],
            revoked_subs: vec![],
        })),
        list_calls: AtomicUsize::new(0),
        drops: Mutex::new(vec![drop_item]),
        acks: Mutex::new(Vec::new()),
        nacks: Mutex::new(Vec::new()),
        fail_next_ack: AtomicBool::new(false),
    });
    let drainer = OfflineDropDrainer::new(
        "tenant-1",
        "node-1",
        kp,
        signer.clone(),
        gw.clone(),
        Arc::new(InMemoryRevocationStore::new()),
        Arc::new(MockKeyDir(keys)),
        Arc::new(TestAcl::allow_all_for("alice@example.com", "personal")),
        Arc::new(FailingPendingAckSink),
        DEFAULT_MAX_OFFLINE_AGE_SEC,
    )
    .with_clock(Arc::new(ManualClock::from_secs(NOW_S + 30 * 86_400)));
    let summary = drainer.drain_once(NOW_S).await.unwrap();
    assert!(matches!(
        summary.outcomes[0],
        DrainOutcome::RetryableError { .. }
    ));
    assert!(
        gw.nacks.lock().unwrap().is_empty(),
        "storage error on get_pending_ack must NEVER trigger a terminal NACK"
    );

    // 2. P1 #2: Orphan blobs/<stem>.bin (no matching meta/*.json) is swept on FileIngestStore::new(),
    //    allowing restart + commit of the same event_id to succeed!
    let dir = tempfile::tempdir().expect("tempdir");
    {
        let _store = FileIngestStore::new(dir.path()).expect("init store");
    }
    let data = b"hello after orphan recovery".to_vec();
    let sha = sha256_hex(&data);
    let orphan_stem = {
        use sha2::{Digest as _, Sha256};
        let mut h = Sha256::new();
        h.update(b"personal");
        h.update(b"\0");
        h.update(b"evt-orphan");
        hex::encode(h.finalize())
    };
    let orphan_blob = dir.path().join("blobs").join(format!("{orphan_stem}.bin"));
    std::fs::write(&orphan_blob, b"partial crash debris").unwrap();
    assert!(orphan_blob.exists());
    let stale_rev_tmp = dir.path().join(".revisions.json.tmp.deadbeef");
    std::fs::write(&stale_rev_tmp, b"{}").unwrap();

    let recovered = Arc::new(FileIngestStore::new(dir.path()).expect("reopen sweeps orphan"));
    assert!(
        !orphan_blob.exists(),
        "orphan blob must be swept on startup"
    );
    assert!(!stale_rev_tmp.exists(), "stale revisions tmp must be swept");

    let svc = ChunkedIngestService::new("node-1", signer, recovered.clone());
    let b = svc
        .begin(IngestBeginRequest {
            workspace: "personal".to_owned(),
            event_id: "evt-orphan".to_owned(),
            filename: "ok.txt".to_owned(),
            mime: "text/plain".to_owned(),
            total_size_bytes: data.len() as u64,
            content_sha256: sha.clone(),
            label_skill: None,
        })
        .unwrap();
    svc.put_part(IngestPartRequest {
        upload_id: b.upload_id.clone(),
        part_index: 0,
        sha256: sha.clone(),
        bytes: data.clone(),
    })
    .await
    .unwrap();
    svc.commit(
        IngestCommitRequest {
            workspace: "personal".to_owned(),
            event_id: "evt-orphan".to_owned(),
            upload_id: Some(b.upload_id),
            total_parts: 1,
            content_sha256: sha,
        },
        NOW_S,
    )
    .expect("commit after orphan sweep must succeed");
    assert_eq!(
        recovered
            .load_committed_blob("personal", "evt-orphan")
            .unwrap(),
        Some(data)
    );
}

#[tokio::test]
async fn in_process_recovery_when_blob_and_meta_exist_but_index_not_updated() {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = Arc::new(FileIngestStore::new(dir.path()).expect("store"));
    let node_sk = ec_generate();
    let signer: Arc<dyn CoreSigner> = Arc::new(LocalSigner::from_signing_key(node_sk).unwrap());

    let data = b"post-rename sync_dir retry payload".to_vec();
    let sha = sha256_hex(&data);
    let stem = {
        use sha2::{Digest as _, Sha256};
        let mut h = Sha256::new();
        h.update(b"personal");
        h.update(b"\0");
        h.update(b"evt-meta-sync-retry");
        hex::encode(h.finalize())
    };
    let original_receipt = escurel_link_adapter::sign_owner_receipt(
        signer.as_ref(),
        "evt-meta-sync-retry",
        "personal",
        "node-1",
        7,
        &sha,
        NOW_S,
    )
    .unwrap();
    let meta = escurel_link_adapter::CommittedBlobMeta {
        workspace: "personal".to_owned(),
        event_id: "evt-meta-sync-retry".to_owned(),
        filename: "retry.txt".to_owned(),
        mime: "text/plain".to_owned(),
        label_skill: None,
        total_bytes: data.len() as u64,
        content_sha256: sha.clone(),
        receipt: original_receipt.clone(),
        uploader_subject: None,
    };
    // Simulate: blob + meta renamed on disk, then `sync_dir` failed transiently before updating `index.committed`
    std::fs::write(dir.path().join("blobs").join(format!("{stem}.bin")), &data).unwrap();
    std::fs::write(
        dir.path().join("meta").join(format!("{stem}.json")),
        serde_json::to_vec(&meta).unwrap(),
    )
    .unwrap();

    let svc = ChunkedIngestService::new("node-1", signer, store.clone());
    let b = svc
        .begin(IngestBeginRequest {
            workspace: "personal".to_owned(),
            event_id: "evt-meta-sync-retry".to_owned(),
            filename: "retry.txt".to_owned(),
            mime: "text/plain".to_owned(),
            total_size_bytes: data.len() as u64,
            content_sha256: sha.clone(),
            label_skill: None,
        })
        .unwrap();
    svc.put_part(IngestPartRequest {
        upload_id: b.upload_id.clone(),
        part_index: 0,
        sha256: sha.clone(),
        bytes: data.clone(),
    })
    .await
    .unwrap();

    let committed = svc
        .commit(
            IngestCommitRequest {
                workspace: "personal".to_owned(),
                event_id: "evt-meta-sync-retry".to_owned(),
                upload_id: Some(b.upload_id),
                total_parts: 1,
                content_sha256: sha,
            },
            NOW_S + 1,
        )
        .expect("in-process retry must recover original persisted receipt");
    assert!(committed.already_committed);
    assert_eq!(committed.receipt, original_receipt);
}

#[test]
fn normalize_escurel_pairing_uri_translates_scheme_and_fails_closed() {
    let root_tp = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
    let secret = "AAAAAAAAAAAAAAAAAAAAAA";
    let query = format!(
        "origin=https%3A%2F%2Fgateway.escurel.io&code=abc123&secret={secret}&root={root_tp}"
    );
    let escurel_uri = format!("escurel-pair://v2?{query}");
    let epl_uri = format!("epl-pair://v2?{query}");

    let normalized = escurel_link_adapter::normalize_escurel_pairing_uri(&escurel_uri)
        .expect("escurel-pair://v2 must normalize cleanly");
    assert_eq!(normalized, epl_uri);
    let parsed =
        datazoo_link_core::parse_pairing_string(&normalized, false).expect("core must parse");
    assert_eq!(parsed.gateway_origin, "https://gateway.escurel.io");
    assert_eq!(parsed.code, "abc123");
    assert_eq!(parsed.trust_root_thumbprint, root_tp);

    assert_eq!(
        escurel_link_adapter::normalize_escurel_pairing_uri(&epl_uri).expect("epl-pair allowed"),
        epl_uri
    );

    for bad in [
        "",
        "escurel-pair://v2?",
        "epl-pair://v2?",
        "escurel-pair://v1?code=a",
        "escurel-pair://v2v2?code=a",
        "https://gateway.escurel.io/pair?code=a",
        "javascript:alert(1)",
        "escurel-pair://v2?code=a#frag",
        "escurel-pair://v2?code=a b",
        "escurel-pair://v2?code=a\nb",
        "ESCUREL-PAIR://v2?code=a",
    ] {
        assert!(
            escurel_link_adapter::normalize_escurel_pairing_uri(bad).is_err(),
            "expected rejection for {bad:?}"
        );
    }
}

#[test]
fn parse_node_pairing_input_accepts_v3_and_legacy_and_refuses_companion() {
    let root_tp = "XhG4MOzi6RfAb7j-5iRiVNZd6NYP3ixn7W21NH15RkI";
    let secret = "AQIDBAUGBwgJCgsMDQ4PEA";
    let ok_pin = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    // v=3 escurel.node wrapped in chat punctuation with punycode host + port
    let v3_node = format!(
        "\"https://xn--mnchen-3ya.example:8443/pair#v=3&purpose=escurel.node&id=pair_99&c=EPL-ABCD-EFGH.{secret}&k={root_tp}&exp=4102444800&ws=personal&name=Office\"."
    );
    let parsed = escurel_link_adapter::parse_node_pairing_input(&v3_node, false)
        .expect("v=3 escurel.node must parse");
    assert_eq!(parsed.format_version, 3);
    assert_eq!(
        parsed.pairing.gateway_origin,
        "https://xn--mnchen-3ya.example:8443"
    );
    assert_eq!(parsed.display_host, "xn--mnchen-3ya.example:8443");
    assert_eq!(parsed.pairing.code, "EPL-ABCD-EFGH");
    assert_eq!(parsed.pairing.trust_root_thumbprint, root_tp);
    assert_eq!(parsed.expected_pairing_id.as_deref(), Some("pair_99"));
    assert_eq!(parsed.workspace_hint.as_deref(), Some("personal"));
    assert_eq!(parsed.name_hint.as_deref(), Some("Office"));
    let dbg = format!("{parsed:?}");
    assert!(
        !dbg.contains("EPL-ABCD-EFGH"),
        "code leaked in Debug: {dbg}"
    );
    assert!(!dbg.contains(secret), "secret leaked in Debug: {dbg}");

    // v=3 escurel.companion MUST be politely refused without consuming c
    let v3_comp = format!(
        "https://mac.ts.net/pair#v=3&purpose=escurel.companion&id=comp_1&c=COMP_SECRET_1&ok={ok_pin}&exp=4102444800&ws=personal"
    );
    let err = escurel_link_adapter::parse_node_pairing_input(&v3_comp, false).unwrap_err();
    assert!(
        err.to_string()
            .contains("This link is for pairing a phone. Scan it with the Escurel mobile app."),
        "unexpected companion error: {err}"
    );
    assert!(!err.to_string().contains("COMP_SECRET_1"));

    // legacy escurel://pair MUST also be politely refused
    let legacy_comp = "escurel://pair?url=https%3A%2F%2Fmac.ts.net&ws=personal&code=LEG_COMP_1";
    let err2 = escurel_link_adapter::parse_node_pairing_input(legacy_comp, false).unwrap_err();
    assert!(
        err2.to_string()
            .contains("This link is for pairing a phone. Scan it with the Escurel mobile app."),
        "unexpected legacy companion error: {err2}"
    );

    // unknown v=4 MUST emit exact update message
    let future_v4 = format!(
        "https://gateway.escurel.io/pair#v=4&purpose=escurel.node&id=p1&c=EPL-ABCD-EFGH.{secret}&k={root_tp}&exp=4102444800"
    );
    let err3 = escurel_link_adapter::parse_node_pairing_input(&future_v4, false).unwrap_err();
    assert!(
        err3.to_string()
            .contains("This link needs a newer version of Escurel.")
    );

    // legacy escurel-pair://v2 continues working alongside v=3
    let legacy_v2 = format!(
        "<escurel-pair://v2?origin=https%3A%2F%2Fgateway.escurel.io&code=EPL-1234-5678&secret={secret}&root={root_tp}>."
    );
    let parsed_v2 = escurel_link_adapter::parse_node_pairing_input(&legacy_v2, false)
        .expect("legacy escurel-pair://v2 must continue working in N+1");
    assert_eq!(parsed_v2.format_version, 2);
    assert_eq!(parsed_v2.display_host, "gateway.escurel.io");
    assert_eq!(parsed_v2.pairing.code, "EPL-1234-5678");

    // percent-encoded and uppercase legacy token= MUST be rejected
    for bad_token in [
        format!(
            "escurel-pair://v2?origin=https%3A%2F%2Fgateway.escurel.io&code=EPL-1234-5678&secret={secret}&root={root_tp}&token=perm"
        ),
        format!(
            "escurel-pair://v2?origin=https%3A%2F%2Fgateway.escurel.io&code=EPL-1234-5678&secret={secret}&root={root_tp}&%74oken=perm"
        ),
        format!(
            "escurel-pair://v2?origin=https%3A%2F%2Fgateway.escurel.io&code=EPL-1234-5678&secret={secret}&root={root_tp}&TOKEN=perm"
        ),
    ] {
        let err = escurel_link_adapter::parse_node_pairing_input(&bad_token, false).unwrap_err();
        assert!(
            err.to_string().contains("bearer token"),
            "expected bearer token rejection for {bad_token}, got: {err}"
        );
    }

    // http://127.0.0.1 requires explicit allow_insecure_loopback opt-in
    let local_v3 = format!(
        "http://127.0.0.1:8787/pair#v=3&purpose=escurel.node&id=pair_local&c=EPL-ABCD-EFGH.{secret}&k={root_tp}&exp=4102444800&ws=personal"
    );
    assert!(escurel_link_adapter::parse_node_pairing_input(&local_v3, false).is_err());
    let parsed_local = escurel_link_adapter::parse_node_pairing_input(&local_v3, true)
        .expect("local dev opt-in allows http://127.0.0.1");
    assert_eq!(parsed_local.pairing.gateway_origin, "http://127.0.0.1:8787");
}

#[test]
fn vendored_file_enrollment_and_replay_ledger_roundtrip() {
    use datazoo_link_node::{
        DEFAULT_MAX_REPLAY_ENTRIES, EnrollmentStore as _, FileEnrollmentStore, FileReplayLedger,
        ReplayLedger as _,
    };

    let dir = tempfile::tempdir().expect("tempdir");
    let enr_path = dir.path().join("enrollment.json");
    let (_online_signer, mut bundle_v1, enrollment) = make_trust_fixture();
    let store = FileEnrollmentStore::new(&enr_path, false);

    // Save + overwrite + reload
    store.save_atomic(&enrollment).expect("save v1");
    let mut enr_v2 = enrollment.clone();
    enr_v2.org_name = "Test Org Updated".to_owned();
    store.save_atomic(&enr_v2).expect("overwrite save");
    let reloaded = FileEnrollmentStore::new(&enr_path, false)
        .load()
        .expect("load")
        .expect("present");
    assert_eq!(reloaded.org_name, "Test Org Updated");
    assert_eq!(reloaded.outpost_privkey_pem, enrollment.outpost_privkey_pem);

    // update_trust_bundle_atomic: v1 -> v2 persists across fresh store; rollback rejected
    bundle_v1.bundle_version = 2;
    store
        .update_trust_bundle_atomic(&bundle_v1)
        .expect("bundle v2 update");
    let after_v2 = FileEnrollmentStore::new(&enr_path, false)
        .load()
        .expect("reload v2")
        .expect("present");
    assert_eq!(after_v2.trust_bundle.bundle_version, 2);
    assert_eq!(after_v2.outpost_privkey_pem, enrollment.outpost_privkey_pem);
    let mut rollback = bundle_v1.clone();
    rollback.bundle_version = 1;
    assert!(
        store.update_trust_bundle_atomic(&rollback).is_err(),
        "rollback bundle version must be rejected"
    );

    // Wipe + idempotent repeated wipe
    store.wipe_atomic().expect("wipe 1");
    assert!(store.load().expect("load after wipe").is_none());
    store.wipe_atomic().expect("wipe 2 idempotent");

    // FileReplayLedger: reserve + duplicate reject + reopen persistence
    let replay_path = dir.path().join("replay.json");
    let ledger =
        FileReplayLedger::new(&replay_path, DEFAULT_MAX_REPLAY_ENTRIES, None).expect("open ledger");
    assert!(ledger.reserve_for_scope(
        "tenant-1:node-1",
        "https://gw.escurel.test",
        2,
        "jti-a",
        (NOW_S + 120) * 1000
    ));
    assert!(!ledger.reserve_for_scope(
        "tenant-1:node-1",
        "https://gw.escurel.test",
        2,
        "jti-a",
        (NOW_S + 120) * 1000
    ));
    drop(ledger);
    let reopened = FileReplayLedger::new(&replay_path, DEFAULT_MAX_REPLAY_ENTRIES, None)
        .expect("reopen ledger");
    assert!(!reopened.reserve_for_scope(
        "tenant-1:node-1",
        "https://gw.escurel.test",
        2,
        "jti-a",
        (NOW_S + 120) * 1000
    ));
}

#[derive(Default)]
struct RecordingMcpBackend {
    seen: Mutex<Vec<McpForwardRequest>>,
    response_status: u16,
}

#[async_trait]
impl McpBackend for RecordingMcpBackend {
    async fn forward(
        &self,
        req: McpForwardRequest,
        _authz: &TrustDecision,
    ) -> std::result::Result<McpForwardResponse, (u16, String)> {
        let mut resp_headers = BTreeMap::new();
        if let Some(sid) = req.headers.get("mcp-session-id") {
            resp_headers.insert("mcp-session-id".to_owned(), sid.clone());
        }
        self.seen.lock().unwrap().push(req);
        let status = if self.response_status == 0 {
            200
        } else {
            self.response_status
        };
        Ok(McpForwardResponse {
            status,
            headers: resp_headers,
            body: if status == 204 {
                Vec::new()
            } else {
                br#"{"jsonrpc":"2.0","id":1,"result":{}}"#.to_vec()
            },
        })
    }
}

#[tokio::test]
async fn dispatch_mcp_validates_and_forwards_profile_header_and_query() {
    let node_sk = ec_generate();
    let signer: Arc<dyn CoreSigner> = Arc::new(LocalSigner::from_signing_key(node_sk).unwrap());
    let ingest = Arc::new(ChunkedIngestService::new(
        "node-1",
        signer,
        Arc::new(InMemoryIngestStore::new()),
    ));
    let backend = Arc::new(RecordingMcpBackend::default());
    let disp = EscurelLinkDispatcher::new(
        backend.clone(),
        Arc::new(IdleEventSource),
        ingest,
        Arc::new(InMemoryAuditSink::new()),
    );
    let (tx, mut rx) = mpsc::unbounded_channel();
    let sender = FrameSender::new(tx, Arc::new(Semaphore::new(64)));
    let authz = TrustDecision {
        allowed: true,
        paired_subject: "alice@example.com".to_owned(),
        effective_subject: "alice@example.com".to_owned(),
        is_admin: false,
        ..Default::default()
    };
    let ctx = DispatchContext {
        cloud_exp_s: NOW_S + 30,
        deadline_ms: 0,
        cancelled: Arc::new(AtomicBool::new(false)),
        verified_res: "personal".to_owned(),
        credit: None,
    };
    let body = br#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#.to_vec();

    // 1. Valid X-Escurel-Profile header (mixed case) -> normalized lowercase & forwarded.
    let mut r1 = Frame::new(FrameType::Req);
    r1.stream_id = 1;
    r1.method = "POST".to_owned();
    r1.path = "/w/personal/mcp".to_owned();
    r1.headers
        .insert("X-Escurel-Profile".to_owned(), "  PeRsOnAl ".to_owned());
    disp.dispatch_mcp(
        1,
        authz.clone(),
        r1,
        body.clone(),
        sender.clone(),
        ctx.clone(),
    )
    .await;
    let datazoo_link_node::OutboundItem::Frame(f1, _) = rx.recv().await.unwrap() else {
        panic!("expected frame");
    };
    assert_eq!(f1.http_status, 200);

    // 2. Valid ?profile= on /w/{ws}/mcp and /mcp -> normalized lowercase & forwarded.
    let mut r2 = Frame::new(FrameType::Req);
    r2.stream_id = 2;
    r2.method = "POST".to_owned();
    r2.path = "/w/personal/mcp?profile=KNOWLEDGE".to_owned();
    disp.dispatch_mcp(
        2,
        authz.clone(),
        r2,
        body.clone(),
        sender.clone(),
        ctx.clone(),
    )
    .await;
    let datazoo_link_node::OutboundItem::Frame(f2, _) = rx.recv().await.unwrap() else {
        panic!("expected frame");
    };
    assert_eq!(f2.http_status, 200);

    let mut r3 = Frame::new(FrameType::Req);
    r3.stream_id = 3;
    r3.method = "POST".to_owned();
    r3.path = "/mcp?profile=agent".to_owned();
    disp.dispatch_mcp(
        3,
        authz.clone(),
        r3,
        body.clone(),
        sender.clone(),
        ctx.clone(),
    )
    .await;
    let datazoo_link_node::OutboundItem::Frame(f3, _) = rx.recv().await.unwrap() else {
        panic!("expected frame");
    };
    assert_eq!(f3.http_status, 200);

    // 3. Multiple headers / query params intersect to narrowest (never widen).
    let mut r4 = Frame::new(FrameType::Req);
    r4.stream_id = 4;
    r4.method = "POST".to_owned();
    r4.path = "/w/personal/mcp?profile=full&profile=personal".to_owned();
    r4.headers
        .insert("X-Escurel-Profile".to_owned(), "full".to_owned());
    r4.headers
        .insert("x-escurel-profile".to_owned(), "knowledge".to_owned());
    disp.dispatch_mcp(
        4,
        authz.clone(),
        r4,
        body.clone(),
        sender.clone(),
        ctx.clone(),
    )
    .await;
    let datazoo_link_node::OutboundItem::Frame(f4, _) = rx.recv().await.unwrap() else {
        panic!("expected frame");
    };
    assert_eq!(f4.http_status, 200);

    {
        let seen = backend.seen.lock().unwrap();
        assert_eq!(seen.len(), 4);
        assert_eq!(
            seen[0].headers.get("x-escurel-profile").map(String::as_str),
            Some("personal")
        );
        assert_eq!(seen[0].path, "/w/personal/mcp");
        assert_eq!(seen[1].path, "/w/personal/mcp?profile=knowledge");
        assert_eq!(seen[2].path, "/mcp?profile=agent");
        assert_eq!(seen[3].path, "/w/personal/mcp?profile=personal");
        assert_eq!(
            seen[3].headers.get("x-escurel-profile").map(String::as_str),
            Some("knowledge")
        );
    }

    // 4. Invalid profile header or query -> 400 (never forwarded).
    let mut bad_hdr = Frame::new(FrameType::Req);
    bad_hdr.stream_id = 5;
    bad_hdr.method = "POST".to_owned();
    bad_hdr.path = "/w/personal/mcp".to_owned();
    bad_hdr
        .headers
        .insert("X-Escurel-Profile".to_owned(), "superuser".to_owned());
    disp.dispatch_mcp(
        5,
        authz.clone(),
        bad_hdr,
        body.clone(),
        sender.clone(),
        ctx.clone(),
    )
    .await;
    let datazoo_link_node::OutboundItem::Frame(fb, _) = rx.recv().await.unwrap() else {
        panic!("expected frame");
    };
    assert_eq!(fb.http_status, 400);

    for (idx, bad_path) in [
        "/w/personal/mcp?profile=superuser",
        "/w/personal/mcp?profile=",
        "/w/personal/mcp?profile",
        "/w/personal/mcp?evil=1",
        "/mcp?profile=admin",
    ]
    .into_iter()
    .enumerate()
    {
        let sid = 10 + idx as u64;
        let mut r = Frame::new(FrameType::Req);
        r.stream_id = sid;
        r.method = "POST".to_owned();
        r.path = bad_path.to_owned();
        disp.dispatch_mcp(
            sid,
            authz.clone(),
            r,
            body.clone(),
            sender.clone(),
            ctx.clone(),
        )
        .await;
        let datazoo_link_node::OutboundItem::Frame(f, _) = rx.recv().await.unwrap() else {
            panic!("expected frame");
        };
        assert_eq!(
            f.http_status, 400,
            "invalid query path `{bad_path}` must return 400"
        );
    }
    assert_eq!(
        backend.seen.lock().unwrap().len(),
        4,
        "invalid profile requests must never reach backend"
    );
}

#[tokio::test]
async fn dispatch_mcp_forwards_empty_body_delete_with_session_id_and_rejects_nonempty() {
    let node_sk = ec_generate();
    let signer: Arc<dyn CoreSigner> = Arc::new(LocalSigner::from_signing_key(node_sk).unwrap());
    let ingest = Arc::new(ChunkedIngestService::new(
        "node-1",
        signer,
        Arc::new(InMemoryIngestStore::new()),
    ));
    let backend = Arc::new(RecordingMcpBackend {
        seen: Mutex::new(Vec::new()),
        response_status: 204,
    });
    let disp = EscurelLinkDispatcher::new(
        backend.clone(),
        Arc::new(IdleEventSource),
        ingest,
        Arc::new(InMemoryAuditSink::new()),
    );
    let (tx, mut rx) = mpsc::unbounded_channel();
    let sender = FrameSender::new(tx, Arc::new(Semaphore::new(64)));
    let authz = TrustDecision {
        allowed: true,
        paired_subject: "alice@example.com".to_owned(),
        effective_subject: "alice@example.com".to_owned(),
        is_admin: false,
        ..Default::default()
    };
    let ctx = DispatchContext {
        cloud_exp_s: NOW_S + 30,
        deadline_ms: 0,
        cancelled: Arc::new(AtomicBool::new(false)),
        verified_res: "personal".to_owned(),
        credit: None,
    };

    // Empty-body DELETE /w/personal/mcp with Mcp-Session-Id -> forwarded!
    let mut del = Frame::new(FrameType::Req);
    del.stream_id = 50;
    del.method = "DELETE".to_owned();
    del.path = "/w/personal/mcp".to_owned();
    del.headers
        .insert("Mcp-Session-Id".to_owned(), "mcp_sess_42".to_owned());
    disp.dispatch_mcp(
        50,
        authz.clone(),
        del,
        Vec::new(),
        sender.clone(),
        ctx.clone(),
    )
    .await;
    let datazoo_link_node::OutboundItem::Frame(f_ok, _) = rx.recv().await.unwrap() else {
        panic!("expected frame");
    };
    assert_eq!(f_ok.http_status, 204);
    {
        let seen = backend.seen.lock().unwrap();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].method, "DELETE");
        assert_eq!(seen[0].path, "/w/personal/mcp");
        assert_eq!(
            seen[0].headers.get("mcp-session-id").map(String::as_str),
            Some("mcp_sess_42")
        );
        assert!(seen[0].body.is_empty());
    }

    // Non-empty DELETE -> rejected 400!
    let mut bad_del = Frame::new(FrameType::Req);
    bad_del.stream_id = 51;
    bad_del.method = "DELETE".to_owned();
    bad_del.path = "/w/personal/mcp".to_owned();
    bad_del
        .headers
        .insert("Mcp-Session-Id".to_owned(), "mcp_sess_42".to_owned());
    disp.dispatch_mcp(51, authz, bad_del, b"{}".to_vec(), sender, ctx)
        .await;
    let datazoo_link_node::OutboundItem::Frame(f_bad, _) = rx.recv().await.unwrap() else {
        panic!("expected frame");
    };
    assert_eq!(f_bad.http_status, 400);
    assert_eq!(backend.seen.lock().unwrap().len(), 1);
}

#[test]
fn default_read_only_tools_has_no_phantoms_and_covers_all_real_read_tools() {
    let ro = default_read_only_tools();
    assert!(
        !ro.contains("get_event") && !ro.contains("get_page"),
        "phantom tools must be removed: {ro:?}"
    );
    for expected in [
        "whoami",
        "list_skills",
        "list_instances",
        "get_operation",
        "resolve",
        "expand",
        "export_page",
        "fetch_blob",
        "neighbours",
        "provenance_ancestry",
        "provenance_report",
        "search",
        "query_instance",
        "validate",
        "list_changesets",
        "list_branches",
        "diff_draft",
        "get_draft",
        "list_drafts",
        "list_messages",
        "list_lineage",
        "get_run_tool_calls",
        "list_runtimes",
        "list_inbox",
        "list_events",
        "list_snapshots",
        "list_op_authors",
        "tenant_list",
        "tenant_get",
    ] {
        assert!(ro.contains(expected), "missing real read tool `{expected}`");
    }
    for mutating in [
        "update_page",
        "delete_page",
        "write_instance",
        "ingest_upload",
        "capture_event",
        "mint_run_token",
        "mint_user_token",
        "issue_agent_token",
        "embedding_reload",
        "claim_event",
        "renew_claim",
    ] {
        assert!(
            !ro.contains(mutating),
            "mutating/non-read tool `{mutating}` must not be in default_read_only_tools()"
        );
    }
}

#[tokio::test]
async fn ingest_part_and_abort_enforce_caller_subject_binding() {
    let node_sk = ec_generate();
    let signer: Arc<dyn CoreSigner> = Arc::new(LocalSigner::from_signing_key(node_sk).unwrap());
    let ingest = Arc::new(ChunkedIngestService::new(
        "node-1",
        signer,
        Arc::new(InMemoryIngestStore::new()),
    ));
    let disp = EscurelLinkDispatcher::new(
        Arc::new(RecordingMcpBackend::default()),
        Arc::new(IdleEventSource),
        ingest,
        Arc::new(InMemoryAuditSink::new()),
    );
    let (tx, mut rx) = mpsc::unbounded_channel();
    let sender = FrameSender::new(tx, Arc::new(Semaphore::new(64)));
    let alice = TrustDecision {
        allowed: true,
        paired_subject: "alice@example.com".to_owned(),
        effective_subject: "alice@example.com".to_owned(),
        is_admin: false,
        ..Default::default()
    };
    let bob = TrustDecision {
        allowed: true,
        paired_subject: "bob@example.com".to_owned(),
        effective_subject: "bob@example.com".to_owned(),
        is_admin: false,
        ..Default::default()
    };
    let ctx = DispatchContext {
        cloud_exp_s: NOW_S + 30,
        deadline_ms: 0,
        cancelled: Arc::new(AtomicBool::new(false)),
        verified_res: "shared-ws".to_owned(),
        credit: None,
    };

    let data = b"alice confidential upload".to_vec();
    let sha = sha256_hex(&data);
    let begin_body = serde_json::to_vec(&IngestBeginRequest {
        workspace: "shared-ws".to_owned(),
        event_id: "evt-alice-1".to_owned(),
        filename: "secret.txt".to_owned(),
        mime: "text/plain".to_owned(),
        total_size_bytes: data.len() as u64,
        content_sha256: sha.clone(),
        label_skill: None,
    })
    .unwrap();

    // Alice begins upload -> 200.
    let mut begin_req = Frame::new(FrameType::Req);
    begin_req.stream_id = 100;
    begin_req.channel = "ingest".to_owned();
    begin_req.path = "ingest.begin".to_owned();
    disp.dispatch_channel(
        "ingest",
        100,
        alice.clone(),
        begin_req,
        begin_body.clone(),
        sender.clone(),
        ctx.clone(),
    )
    .await;
    let datazoo_link_node::OutboundItem::Frame(fb, _) = rx.recv().await.unwrap() else {
        panic!("expected begin response");
    };
    assert_eq!(fb.http_status, 200);
    let begin_resp: escurel_link_adapter::IngestBeginResponse =
        serde_json::from_slice(&b64std_decode(&fb.payload_b64).unwrap()).unwrap();
    let upload_id = begin_resp.upload_id;

    // Bob tries ingest.begin resume on Alice's in-progress event -> 403!
    let mut bob_begin = Frame::new(FrameType::Req);
    bob_begin.stream_id = 101;
    bob_begin.channel = "ingest".to_owned();
    bob_begin.path = "ingest.begin".to_owned();
    disp.dispatch_channel(
        "ingest",
        101,
        bob.clone(),
        bob_begin,
        begin_body,
        sender.clone(),
        ctx.clone(),
    )
    .await;
    let datazoo_link_node::OutboundItem::Frame(f_bob_begin, _) = rx.recv().await.unwrap() else {
        panic!("expected frame");
    };
    assert_eq!(
        f_bob_begin.http_status, 403,
        "bob must not hijack alice's active upload via ingest.begin"
    );

    // Bob tries ingest.part with Alice's upload_id -> 403!
    let mut bob_part = Frame::new(FrameType::Req);
    bob_part.stream_id = 102;
    bob_part.channel = "ingest".to_owned();
    bob_part.path = "ingest.part".to_owned();
    bob_part
        .headers
        .insert("x-upload-id".to_owned(), upload_id.clone());
    bob_part
        .headers
        .insert("x-part-index".to_owned(), "0".to_owned());
    bob_part
        .headers
        .insert("x-content-sha256".to_owned(), sha.clone());
    disp.dispatch_channel(
        "ingest",
        102,
        bob.clone(),
        bob_part,
        data.clone(),
        sender.clone(),
        ctx.clone(),
    )
    .await;
    let datazoo_link_node::OutboundItem::Frame(f_bob_part, _) = rx.recv().await.unwrap() else {
        panic!("expected frame");
    };
    assert_eq!(
        f_bob_part.http_status, 403,
        "bob must not upload parts to alice's upload_id"
    );

    // Bob tries ingest.abort with Alice's upload_id -> 403!
    let mut bob_abort = Frame::new(FrameType::Req);
    bob_abort.stream_id = 103;
    bob_abort.channel = "ingest".to_owned();
    bob_abort.path = "ingest.abort".to_owned();
    bob_abort
        .headers
        .insert("x-upload-id".to_owned(), upload_id.clone());
    disp.dispatch_channel(
        "ingest",
        103,
        bob,
        bob_abort,
        Vec::new(),
        sender.clone(),
        ctx.clone(),
    )
    .await;
    let datazoo_link_node::OutboundItem::Frame(f_bob_abort, _) = rx.recv().await.unwrap() else {
        panic!("expected frame");
    };
    assert_eq!(
        f_bob_abort.http_status, 403,
        "bob must not abort alice's upload_id"
    );

    // Alice's own ingest.part + ingest.abort succeed with 200!
    let mut alice_part = Frame::new(FrameType::Req);
    alice_part.stream_id = 104;
    alice_part.channel = "ingest".to_owned();
    alice_part.path = "ingest.part".to_owned();
    alice_part
        .headers
        .insert("x-upload-id".to_owned(), upload_id.clone());
    alice_part
        .headers
        .insert("x-part-index".to_owned(), "0".to_owned());
    alice_part
        .headers
        .insert("x-content-sha256".to_owned(), sha);
    disp.dispatch_channel(
        "ingest",
        104,
        alice.clone(),
        alice_part,
        data,
        sender.clone(),
        ctx.clone(),
    )
    .await;
    let datazoo_link_node::OutboundItem::Frame(f_alice_part, _) = rx.recv().await.unwrap() else {
        panic!("expected frame");
    };
    assert_eq!(f_alice_part.http_status, 200);

    let mut alice_abort = Frame::new(FrameType::Req);
    alice_abort.stream_id = 105;
    alice_abort.channel = "ingest".to_owned();
    alice_abort.path = "ingest.abort".to_owned();
    alice_abort
        .headers
        .insert("x-upload-id".to_owned(), upload_id);
    disp.dispatch_channel("ingest", 105, alice, alice_abort, Vec::new(), sender, ctx)
        .await;
    let datazoo_link_node::OutboundItem::Frame(f_alice_abort, _) = rx.recv().await.unwrap() else {
        panic!("expected frame");
    };
    assert_eq!(f_alice_abort.http_status, 200);
}
