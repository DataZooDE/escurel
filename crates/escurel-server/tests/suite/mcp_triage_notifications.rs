//! Integration tests for scheduled-triage polling (`list_inbox` / `list_drafts`),
//! live subscribable resources (`escurel://inbox/{pending,drafts}`),
//! `resources/subscribe` + `resources/unsubscribe`, Streamable-HTTP `GET /mcp` SSE,
//! `Mcp-Session-Id` ownership enforcement, strict ACL isolation, and multi-workspace
//! local-mode SSE routing.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use escurel_quota::{QuotaConfig, QuotaManager};
use escurel_server::EscurelConfig;
use escurel_test_support::{
    AuthMode, ConfigOverrides, EscurelProcess, EventAclMode, FixtureBuilder, Opts, Role,
    WriteAclMode,
};
use serde_json::{Value, json};
use tempfile::TempDir;

const TENANT: &str = "triage-notify";
const ALICE: &str = "consultant:alice";
const BOB: &str = "consultant:bob";

const PRIVATE_NOTE_SKILL: &str = "---\nkind: skill\nid: note\n\
    description: Private note.\nvisibility: owner\nowner_field: owner_subject\n---\n# note\n";
const ALICE_NOTE: &str = "---\nkind: instance\nskill: note\nid: alice-1\n\
    owner_subject: \"consultant:alice\"\n---\n# Alice Note\n";
const ALICE_PAGE: &str = "markdown/instances/note/alice-1.md";

const INBOX_PENDING_URI: &str = "escurel://inbox/pending";
const INBOX_DRAFTS_URI: &str = "escurel://inbox/drafts";

async fn post_mcp_raw(
    url: &str,
    token: Option<&str>,
    session_id: Option<&str>,
    body: Value,
) -> (reqwest::StatusCode, reqwest::header::HeaderMap, Value) {
    let mut req = reqwest::Client::new().post(url);
    if let Some(t) = token {
        req = req.bearer_auth(t);
    }
    if let Some(sid) = session_id {
        req = req.header("mcp-session-id", sid);
    }
    let resp = req.json(&body).send().await.expect("POST /mcp");
    let status = resp.status();
    let headers = resp.headers().clone();
    let json: Value = resp.json().await.expect("decode JSON-RPC response");
    (status, headers, json)
}

async fn post_mcp(url: &str, token: Option<&str>, session_id: Option<&str>, body: Value) -> Value {
    let (status, _, json) = post_mcp_raw(url, token, session_id, body).await;
    assert_eq!(status, 200, "unexpected HTTP {status}: {json}");
    json
}

async fn tool_call(
    url: &str,
    token: Option<&str>,
    name: &str,
    arguments: Value,
) -> (Value, Option<Value>) {
    let resp = post_mcp(
        url,
        token,
        None,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": name, "arguments": arguments },
        }),
    )
    .await;
    let sc = resp["result"].get("structuredContent").cloned();
    (resp, sc)
}

async fn init_session(url: &str, token: Option<&str>) -> String {
    let (status, headers, json) = post_mcp_raw(
        url,
        token,
        None,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "triage-test", "version": "1.0.0" }
            }
        }),
    )
    .await;
    assert_eq!(status, 200, "initialize failed: {json}");
    assert_eq!(
        json["result"]["capabilities"]["resources"]["subscribe"], true,
        "initialize must advertise resources.subscribe: true: {json}"
    );
    headers
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .expect("initialize must return Mcp-Session-Id header")
        .to_owned()
}

struct SseReader {
    resp: reqwest::Response,
    buf: String,
}

impl SseReader {
    async fn connect(url: &str, token: Option<&str>, session_id: Option<&str>) -> Self {
        let mut req = reqwest::Client::new().get(url);
        if let Some(t) = token {
            req = req.bearer_auth(t);
        }
        if let Some(sid) = session_id {
            req = req.header("mcp-session-id", sid);
        }
        let resp = req.send().await.expect("GET /mcp SSE");
        assert_eq!(resp.status(), 200, "expected 200 SSE stream on {url}");
        let ct = resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert!(
            ct.contains("text/event-stream"),
            "expected text/event-stream, got `{ct}`"
        );
        Self {
            resp,
            buf: String::new(),
        }
    }

    async fn next_json(&mut self, timeout: Duration) -> Option<Value> {
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            while let Some(idx) = self.buf.find("\n\n") {
                let frame = self.buf[..idx].to_owned();
                self.buf.drain(..idx + 2);
                let data_lines: Vec<&str> = frame
                    .lines()
                    .filter_map(|l| l.strip_prefix("data:").map(str::trim))
                    .collect();
                if !data_lines.is_empty() {
                    let joined = data_lines.join("\n");
                    if let Ok(val) = serde_json::from_str::<Value>(&joined) {
                        return Some(val);
                    }
                }
            }
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                return None;
            }
            match tokio::time::timeout(remaining, self.resp.chunk()).await {
                Ok(Ok(Some(chunk))) => {
                    self.buf.push_str(&String::from_utf8_lossy(&chunk));
                }
                _ => return None,
            }
        }
    }
}

async fn start_acl_server() -> EscurelProcess {
    EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: ConfigOverrides {
            event_acl: Some(EventAclMode::Enforce),
            write_acl: Some(WriteAclMode::Enforce),
            ..Default::default()
        },
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill("note", PRIVATE_NOTE_SKILL)
                .instance("note", "alice-1", ALICE_NOTE)
                .done(),
        ),
    })
    .await
}

#[tokio::test]
async fn list_inbox_and_list_drafts_scheduled_triage_polling_and_validation() {
    let p = start_acl_server().await;
    let alice = p.mint_token_with_sub(TENANT, Role::Agent, ALICE);
    let bob = p.mint_token_with_sub(TENANT, Role::Agent, BOB);

    // Invalid `since` -> -32602 on both list_inbox and list_drafts.
    let (bad_inbox, _) = tool_call(
        &p.mcp_url(),
        Some(&alice),
        "list_inbox",
        json!({ "since": "not-a-timestamp" }),
    )
    .await;
    assert_eq!(bad_inbox["error"]["code"].as_i64(), Some(-32602));

    let (bad_drafts, _) = tool_call(
        &p.mcp_url(),
        Some(&alice),
        "list_drafts",
        json!({ "since": "yesterday" }),
    )
    .await;
    assert_eq!(bad_drafts["error"]["code"].as_i64(), Some(-32602));

    // Capture two Alice events + one Bob event with distinct sources/labels/times.
    let (_, c1) = tool_call(
        &p.mcp_url(),
        Some(&alice),
        "capture_event",
        json!({
            "event_id": "a-1",
            "at": "2026-10-01T08:00:00Z",
            "source": "gmail",
            "label_skill": "note",
            "title": "Alice older",
            "body": "first",
        }),
    )
    .await;
    assert!(c1.is_some());

    let (_, c2) = tool_call(
        &p.mcp_url(),
        Some(&alice),
        "capture_event",
        json!({
            "event_id": "a-2",
            "at": "2026-10-01T09:00:00Z",
            "source": "desktop",
            "label_skill": "note",
            "title": "Alice newer",
            "body": "second",
        }),
    )
    .await;
    assert!(c2.is_some());

    let (_, _) = tool_call(
        &p.mcp_url(),
        Some(&bob),
        "capture_event",
        json!({
            "event_id": "b-1",
            "at": "2026-10-01T10:00:00Z",
            "source": "gmail",
            "label_skill": "note",
            "title": "Bob private",
            "body": "secret",
        }),
    )
    .await;

    // Create one Alice draft (Bob must not see it in list_inbox(include_drafts) or list_drafts).
    let (draft_resp, draft_sc) = tool_call(
        &p.mcp_url(),
        Some(&alice),
        "create_draft",
        json!({
            "target_page_id": ALICE_PAGE,
            "content": "---\nkind: instance\nskill: note\nid: alice-1\nowner_subject: \"consultant:alice\"\n---\n# Alice Note Updated\n",
        }),
    )
    .await;
    let draft_sc = draft_sc.unwrap_or_else(|| panic!("create_draft failed: {draft_resp}"));
    assert_eq!(draft_sc["ok"], true, "create_draft refused: {draft_sc}");

    // Alice FIFO + filters + include_drafts + summary.
    let (_, inbox_alice) = tool_call(
        &p.mcp_url(),
        Some(&alice),
        "list_inbox",
        json!({
            "oldest_first": true,
            "label_skill": "note",
            "include_drafts": true,
        }),
    )
    .await;
    let inbox_alice = inbox_alice.expect("list_inbox structuredContent");
    let checked_at = inbox_alice["checked_at"]
        .as_str()
        .expect("list_inbox must always return checked_at");
    assert!(
        chrono::DateTime::parse_from_rfc3339(checked_at).is_ok(),
        "checked_at must be RFC 3339: {checked_at}"
    );
    let ids: Vec<&str> = inbox_alice["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["event_id"].as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        vec!["a-1", "a-2"],
        "Alice sees only her own FIFO events"
    );
    assert_eq!(inbox_alice["drafts"].as_array().unwrap().len(), 1);
    assert_eq!(inbox_alice["summary"]["inbox_count"], 2);
    assert_eq!(inbox_alice["summary"]["draft_count"], 1);
    assert_eq!(inbox_alice["summary"]["total_pending"], 3);
    assert_eq!(inbox_alice["summary"]["checked_at"], checked_at);

    // Filter by source + since.
    let (_, filtered) = tool_call(
        &p.mcp_url(),
        Some(&alice),
        "list_inbox",
        json!({
            "source": "desktop",
            "since": "2026-10-01T08:30:00Z",
            "include_summary": true,
        }),
    )
    .await;
    let filtered = filtered.expect("filtered list_inbox");
    let f_ids: Vec<&str> = filtered["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["event_id"].as_str().unwrap())
        .collect();
    assert_eq!(f_ids, vec!["a-2"]);
    assert!(filtered.get("drafts").is_none());
    assert_eq!(filtered["summary"]["inbox_count"], 1);

    // list_drafts returns checked_at and honors `since`.
    let (_, drafts_all) = tool_call(&p.mcp_url(), Some(&alice), "list_drafts", json!({})).await;
    let drafts_all = drafts_all.expect("list_drafts");
    assert_eq!(drafts_all["drafts"].as_array().unwrap().len(), 1);
    assert!(
        drafts_all["checked_at"]
            .as_str()
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .is_some()
    );
    let (_, drafts_future) = tool_call(
        &p.mcp_url(),
        Some(&alice),
        "list_drafts",
        json!({ "since": "2099-01-01T00:00:00Z" }),
    )
    .await;
    assert_eq!(
        drafts_future.unwrap()["drafts"].as_array().unwrap().len(),
        0
    );

    // Bob's view: never sees Alice's events or draft.
    let (_, bob_inbox) = tool_call(
        &p.mcp_url(),
        Some(&bob),
        "list_inbox",
        json!({ "include_drafts": true }),
    )
    .await;
    let bob_inbox = bob_inbox.expect("bob list_inbox");
    let bob_ids: Vec<&str> = bob_inbox["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["event_id"].as_str().unwrap())
        .collect();
    assert_eq!(bob_ids, vec!["b-1"]);
    assert_eq!(bob_inbox["drafts"].as_array().unwrap().len(), 0);
    assert_eq!(bob_inbox["summary"]["total_pending"], 1);

    p.shutdown().await;
}

#[tokio::test]
async fn live_inbox_resources_enforce_acl_and_zero_quota() {
    let quota = Arc::new(QuotaManager::new(QuotaConfig {
        queries_per_minute: 2,
        writes_per_minute: 10,
        embeds_per_minute: 10,
        concurrent_sessions: 16,
        max_blob_bytes: 1024 * 1024,
    }));
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill("note", PRIVATE_NOTE_SKILL)
                .instance("note", "alice-1", ALICE_NOTE)
                .done(),
        ),
        config_overrides: ConfigOverrides {
            event_acl: Some(EventAclMode::Enforce),
            write_acl: Some(WriteAclMode::Enforce),
            quota: Some(quota),
            ..Default::default()
        },
    })
    .await;

    let alice = p.mint_token_with_sub(TENANT, Role::Agent, ALICE);
    let bob = p.mint_token_with_sub(TENANT, Role::Agent, BOB);

    // Unauthenticated SSE and subscribe/unsubscribe must fail 401.
    let unauth_sse = reqwest::Client::new()
        .get(p.mcp_url())
        .send()
        .await
        .expect("GET /mcp unauth");
    assert_eq!(unauth_sse.status(), 401);

    for method in ["resources/subscribe", "resources/unsubscribe"] {
        let (status, _, _) = post_mcp_raw(
            &p.mcp_url(),
            None,
            None,
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": method,
                "params": { "uri": INBOX_PENDING_URI },
            }),
        )
        .await;
        assert_eq!(status, 401, "{method} without auth must return 401");
    }

    // Seed one Alice event and one Alice draft (uses 2 writes, 0 queries).
    tool_call(
        &p.mcp_url(),
        Some(&alice),
        "capture_event",
        json!({ "event_id": "a-live", "label_skill": "note", "title": "Alice secret" }),
    )
    .await;
    tool_call(
        &p.mcp_url(),
        Some(&alice),
        "create_draft",
        json!({
            "target_page_id": ALICE_PAGE,
            "content": "---\nkind: instance\nskill: note\nid: alice-1\nowner_subject: \"consultant:alice\"\n---\n# Draft\n",
        }),
    )
    .await;

    // Read both live resources repeatedly: zero query quota debited.
    for _ in 0..3 {
        let alice_pending = post_mcp(
            &p.mcp_url(),
            Some(&alice),
            None,
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "resources/read",
                "params": { "uri": INBOX_PENDING_URI },
            }),
        )
        .await;
        assert_eq!(
            alice_pending["result"]["contents"][0]["mimeType"],
            "application/json"
        );
        let parsed: Value = serde_json::from_str(
            alice_pending["result"]["contents"][0]["text"]
                .as_str()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(parsed["events"].as_array().unwrap().len(), 1);
        assert_eq!(parsed["drafts"].as_array().unwrap().len(), 1);
        assert_eq!(parsed["summary"]["total_pending"], 2);

        let alice_drafts = post_mcp(
            &p.mcp_url(),
            Some(&alice),
            None,
            json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "resources/read",
                "params": { "uri": INBOX_DRAFTS_URI },
            }),
        )
        .await;
        let d_parsed: Value = serde_json::from_str(
            alice_drafts["result"]["contents"][0]["text"]
                .as_str()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(d_parsed["drafts"].as_array().unwrap().len(), 1);

        // Subscribe/unsubscribe also debit zero quota.
        let sub = post_mcp(
            &p.mcp_url(),
            Some(&alice),
            None,
            json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "resources/subscribe",
                "params": { "uri": INBOX_PENDING_URI },
            }),
        )
        .await;
        assert_eq!(sub["result"], json!({}));
    }

    // Bob sees ZERO of Alice's inbox items or drafts.
    let bob_pending = post_mcp(
        &p.mcp_url(),
        Some(&bob),
        None,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "resources/read",
            "params": { "uri": INBOX_PENDING_URI },
        }),
    )
    .await;
    let bob_parsed: Value = serde_json::from_str(
        bob_pending["result"]["contents"][0]["text"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(bob_parsed["events"].as_array().unwrap().len(), 0);
    assert_eq!(bob_parsed["drafts"].as_array().unwrap().len(), 0);
    assert_eq!(bob_parsed["summary"]["total_pending"], 0);

    // Unknown/missing URI validation on subscribe & unsubscribe.
    let unknown = post_mcp(
        &p.mcp_url(),
        Some(&alice),
        None,
        json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "resources/subscribe",
            "params": { "uri": "escurel://inbox/nonexistent" },
        }),
    )
    .await;
    assert_eq!(unknown["error"]["code"].as_i64(), Some(-32002));

    let missing = post_mcp(
        &p.mcp_url(),
        Some(&alice),
        None,
        json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "resources/unsubscribe",
            "params": {},
        }),
    )
    .await;
    assert_eq!(missing["error"]["code"].as_i64(), Some(-32602));

    // Verify Alice's 2 queries/min budget is still intact after all resource operations.
    let (s1, _, _) = post_mcp_raw(
        &p.mcp_url(),
        Some(&alice),
        None,
        json!({
            "jsonrpc": "2.0",
            "id": 6,
            "method": "tools/call",
            "params": { "name": "list_skills", "arguments": {} },
        }),
    )
    .await;
    assert_eq!(s1, 200);

    p.shutdown().await;
}

#[tokio::test]
async fn sse_notifications_enforce_acl_session_ownership_and_unsubscribe() {
    let p = start_acl_server().await;
    let alice = p.mint_token_with_sub(TENANT, Role::Agent, ALICE);
    let bob = p.mint_token_with_sub(TENANT, Role::Agent, BOB);

    let alice_sid = init_session(&p.mcp_url(), Some(&alice)).await;
    let bob_sid = init_session(&p.mcp_url(), Some(&bob)).await;

    // Bob cannot subscribe or open SSE on Alice's session.
    let hijack_sub = post_mcp(
        &p.mcp_url(),
        Some(&bob),
        Some(&alice_sid),
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "resources/subscribe",
            "params": { "uri": INBOX_PENDING_URI },
        }),
    )
    .await;
    assert!(hijack_sub.get("error").is_some());

    let hijack_sse = reqwest::Client::new()
        .get(p.mcp_url())
        .bearer_auth(&bob)
        .header("mcp-session-id", &alice_sid)
        .send()
        .await
        .expect("hijack GET /mcp");
    assert_eq!(hijack_sse.status(), 403);

    // Unknown ?uri= returns 404.
    let bad_uri_sse = reqwest::Client::new()
        .get(format!("{}?uri=escurel://inbox/nope", p.mcp_url()))
        .bearer_auth(&alice)
        .send()
        .await
        .expect("bad uri GET /mcp");
    assert_eq!(bad_uri_sse.status(), 404);

    // Alice subscribes to pending + drafts; Bob subscribes to both too.
    for (tok, sid) in [(&alice, &alice_sid), (&bob, &bob_sid)] {
        for uri in [INBOX_PENDING_URI, INBOX_DRAFTS_URI] {
            let ack = post_mcp(
                &p.mcp_url(),
                Some(tok),
                Some(sid),
                json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "resources/subscribe",
                    "params": { "uri": uri },
                }),
            )
            .await;
            assert_eq!(ack["result"], json!({}));
        }
    }

    let mut alice_sse = SseReader::connect(&p.mcp_url(), Some(&alice), Some(&alice_sid)).await;
    let mut bob_sse = SseReader::connect(&p.mcp_url(), Some(&bob), Some(&bob_sid)).await;

    // 1. Alice captures a private inbox event: Alice gets updated, Bob gets NOTHING.
    tool_call(
        &p.mcp_url(),
        Some(&alice),
        "capture_event",
        json!({ "event_id": "sse-a-1", "label_skill": "note", "title": "Private ping" }),
    )
    .await;

    let msg = alice_sse
        .next_json(Duration::from_secs(3))
        .await
        .expect("Alice must receive SSE notification on capture");
    assert_eq!(msg["method"], "notifications/resources/updated");
    assert_eq!(msg["params"]["uri"], INBOX_PENDING_URI);
    assert!(
        bob_sse
            .next_json(Duration::from_millis(300))
            .await
            .is_none(),
        "Bob must NOT receive SSE notification for Alice's private event"
    );

    // 2. Alice creates a draft on her private page: Alice gets both pending & drafts notices, Bob gets NOTHING.
    tool_call(
        &p.mcp_url(),
        Some(&alice),
        "create_draft",
        json!({
            "target_page_id": ALICE_PAGE,
            "content": "---\nkind: instance\nskill: note\nid: alice-1\nowner_subject: \"consultant:alice\"\n---\n# SSE Draft\n",
        }),
    )
    .await;
    let d1 = alice_sse
        .next_json(Duration::from_secs(3))
        .await
        .expect("Alice draft notification 1");
    let d2 = alice_sse
        .next_json(Duration::from_secs(3))
        .await
        .expect("Alice draft notification 2");
    let mut uris = vec![
        d1["params"]["uri"].as_str().unwrap().to_owned(),
        d2["params"]["uri"].as_str().unwrap().to_owned(),
    ];
    uris.sort();
    assert_eq!(uris, vec![INBOX_DRAFTS_URI, INBOX_PENDING_URI]);
    assert!(
        bob_sse
            .next_json(Duration::from_millis(300))
            .await
            .is_none(),
        "Bob must NOT receive SSE notification for Alice's private draft"
    );

    // 3. Alice unsubscribes from escurel://inbox/pending; capturing another event yields NO pending notification.
    let unsub = post_mcp(
        &p.mcp_url(),
        Some(&alice),
        Some(&alice_sid),
        json!({
            "jsonrpc": "2.0",
            "id": 9,
            "method": "resources/unsubscribe",
            "params": { "uri": INBOX_PENDING_URI },
        }),
    )
    .await;
    assert_eq!(unsub["result"], json!({}));

    tool_call(
        &p.mcp_url(),
        Some(&alice),
        "capture_event",
        json!({ "event_id": "sse-a-2", "label_skill": "note", "title": "After unsub" }),
    )
    .await;
    assert!(
        alice_sse
            .next_json(Duration::from_millis(300))
            .await
            .is_none(),
        "unsubscribed pending URI must not emit notification"
    );

    p.shutdown().await;
}

#[tokio::test]
async fn ingest_upload_schema_matches_extended_contract() {
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::Disabled,
        ..Default::default()
    })
    .await;

    let list = post_mcp(
        &p.mcp_url(),
        None,
        None,
        json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
    )
    .await;
    let tool = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "ingest_upload")
        .expect("ingest_upload in tools/list");
    assert_eq!(tool["inputSchema"]["required"], json!([]));
    let props = tool["inputSchema"]["properties"].as_object().unwrap();
    for key in [
        "content",
        "bytes_b64",
        "source_uri",
        "filename",
        "content_type",
        "title",
        "skill",
        "park_in_inbox",
        "event_id",
    ] {
        assert!(
            props.contains_key(key),
            "ingest_upload schema missing property `{key}`"
        );
    }

    p.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn multi_workspace_local_mode_sse_streams_workspace_updates() {
    let root = TempDir::new().unwrap();
    let data_dir = root.path().join("app-data");
    let sync_personal = root.path().join("sync-personal");
    std::fs::create_dir_all(&sync_personal).unwrap();

    let token_path = root.path().join("local.token");
    let token_value = "escurel-local-sse-token-9f8e7d6c5b4a3210";
    std::fs::write(&token_path, format!("{token_value}\n")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&token_path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }

    let cfg_path = root.path().join("config.toml");
    std::fs::write(
        &cfg_path,
        format!(
            r#"
[server]
mode = "local"
data_dir = "{data}"
listen = "127.0.0.1:0"
default_workspace = "personal"

[embedding]
provider = "zero"

[workspaces.personal]
pack = "personal-kb"
sync = {{ kind = "local_folder", path = "{sync_p}" }}
"#,
            data = data_dir.display(),
            sync_p = sync_personal.display(),
        ),
    )
    .unwrap();

    let env: HashMap<String, String> = [
        ("ESCUREL_MODE", "local"),
        ("ESCUREL_CONFIG", cfg_path.to_str().unwrap()),
        ("ESCUREL_LOCAL_TOKEN_FILE", token_path.to_str().unwrap()),
        ("ESCUREL_LOG_FORMAT", "pretty"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v.to_owned()))
    .collect();

    let cfg = EscurelConfig::from_source(&move |k: &str| env.get(k).cloned()).unwrap();
    let booted = cfg.build().await.expect("local server boots");
    let base = format!("http://{}", booted.handle.local_addr);
    let ws_mcp = format!("{base}/w/personal/mcp");

    // Unauthenticated GET /w/personal/mcp returns 401.
    let unauth = reqwest::Client::new()
        .get(&ws_mcp)
        .send()
        .await
        .expect("unauth GET /w/personal/mcp");
    assert_eq!(unauth.status(), 401);

    // Stateless SSE with ?uri=escurel://inbox/pending receives updates for workspace captures.
    let mut sse = SseReader::connect(
        &format!("{ws_mcp}?uri=escurel%3A%2F%2Finbox%2Fpending"),
        Some(token_value),
        None,
    )
    .await;

    tool_call(
        &ws_mcp,
        Some(token_value),
        "capture_event",
        json!({
            "event_id": "local-sse-1",
            "label_skill": "note",
            "source": "desktop",
            "title": "Local ping",
        }),
    )
    .await;

    let ev = sse
        .next_json(Duration::from_secs(3))
        .await
        .expect("local workspace SSE must deliver notification");
    assert_eq!(ev["method"], "notifications/resources/updated");
    assert_eq!(ev["params"]["uri"], INBOX_PENDING_URI);

    drop(booted);
}
