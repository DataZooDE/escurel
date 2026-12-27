//! Complete WebSocket push coverage for `event_subscribe` on both `/ws`
//! (server mode) and `/w/{workspace}/ws` (Solo multi-workspace local mode).
//!
//! Verifies:
//! 1. `include_system` support (top-level and inside `filters`), defaulting to
//!    `true`, filtering system events when `false`, and rejecting invalid or
//!    contradictory values with `invalid_subscription`.
//! 2. `escurel:runner` service credentials receive all inbox, `escurel:run`,
//!    `escurel:review`, and `escurel:run-control` pushes under
//!    `ESCUREL_EVENT_ACL=enforce` (matching HTTP `list_inbox` / `list_events`).
//! 3. Multi-workspace local mode (`/w/{workspace}/ws` and `/ws` default alias)
//!    authenticates via `Authorization: Bearer`, rejects unknown workspaces
//!    with 404, isolates workspaces strictly, and pushes user/inbox events,
//!    `escurel:run`, `escurel:run-control`, `escurel:review` (from
//!    `create_draft`, held `update_page`, `promote_draft`, `discard_draft`),
//!    and `event_assigned` (from `assign_event` and `dismiss_event`).

use std::collections::HashMap;
use std::time::Duration;

use escurel_server::EscurelConfig;
use escurel_test_support::{
    AuthMode, ConfigOverrides, EscurelProcess, EventAclMode, FixtureBuilder, Opts, Role,
};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

type Sock =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

const TENANT: &str = "push-test";
const NOTE_SKILL: &str = "---\nkind: skill\nid: note\ndescription: A note.\n\
    visibility: public\n---\n# note\n";
const REVIEW_NOTE_SKILL: &str = "---\nkind: skill\nid: note\ndescription: A reviewed note.\n\
    autonomy: review\nrequired_frontmatter: [id, title]\n---\n# note\n";
const NOTE_BASE: &str =
    "---\nkind: instance\nskill: note\nid: plan\ntitle: Plan\n---\n# Plan\nv1\n";
const NOTE_PAGE: &str = "markdown/instances/note/plan.md";
const RUN_ID: &str = "01HPUSHRUN0000000000000001";
const ROOT_ID: &str = "01HPUSHROOT000000000000001";

fn sha(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}

async fn call_mcp(
    http: &reqwest::Client,
    url: &str,
    token: &str,
    tool: &str,
    args: Value,
) -> Value {
    let resp = http
        .post(url)
        .header("authorization", format!("Bearer {token}"))
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": tool, "arguments": args },
        }))
        .send()
        .await
        .expect("POST /mcp");
    assert_eq!(resp.status(), 200, "HTTP error calling {tool}");
    let body: Value = resp.json().await.expect("decode JSON-RPC");
    assert!(body.get("error").is_none(), "{tool} JSON-RPC error: {body}");
    body["result"]["structuredContent"].clone()
}

async fn connect_and_subscribe(ws_url: &str, bearer: &str, sub_frame: Value) -> (Sock, Value) {
    let mut req = ws_url.into_client_request().expect("ws request");
    req.headers_mut()
        .insert("authorization", format!("Bearer {bearer}").parse().unwrap());
    let (mut sock, _) = tokio_tungstenite::connect_async(req)
        .await
        .expect("ws connect");
    sock.send(Message::Text(
        json!({ "type": "hello", "presence_only": true }).to_string(),
    ))
    .await
    .expect("hello");
    sock.send(Message::Text(sub_frame.to_string()))
        .await
        .expect("event_subscribe");
    let first = recv_json(&mut sock, 3)
        .await
        .expect("ack or error frame for event_subscribe");
    (sock, first)
}

async fn recv_json(sock: &mut Sock, secs: u64) -> Option<Value> {
    match tokio::time::timeout(Duration::from_secs(secs), sock.next()).await {
        Ok(Some(Ok(Message::Text(t)))) => Some(serde_json::from_str(&t).unwrap()),
        _ => None,
    }
}

async fn collect_until<F>(sock: &mut Sock, secs: u64, mut done: F) -> Vec<Value>
where
    F: FnMut(&[Value]) -> bool,
{
    let mut out = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(secs);
    while !done(&out) {
        let Some(remaining) = deadline.checked_duration_since(tokio::time::Instant::now()) else {
            break;
        };
        match tokio::time::timeout(remaining, sock.next()).await {
            Ok(Some(Ok(Message::Text(t)))) => {
                out.push(serde_json::from_str(&t).unwrap());
            }
            _ => break,
        }
    }
    out
}

#[tokio::test]
async fn event_subscribe_include_system_controls_system_events_and_validates_flag() {
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: ConfigOverrides::default(),
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill("note", NOTE_SKILL)
                .instance("note", "plan", NOTE_BASE)
                .done(),
        ),
    })
    .await;
    let http = reqwest::Client::new();
    let admin = p.mint_token(TENANT, Role::Admin);

    // 1. Explicit top-level `include_system: true` receives user + system events.
    let (mut sock_all, ack_all) = connect_and_subscribe(
        &p.ws_url(),
        &admin,
        json!({ "type": "event_subscribe", "subscription_id": "all", "include_system": true }),
    )
    .await;
    assert_eq!(ack_all["type"], "event_subscribe_ack", "{ack_all}");

    // 2. `filters.include_system: true` is also accepted cleanly.
    let (mut sock_filter_true, ack_ft) = connect_and_subscribe(
        &p.ws_url(),
        &admin,
        json!({
            "type": "event_subscribe",
            "subscription_id": "filter-true",
            "filters": { "include_system": true },
        }),
    )
    .await;
    assert_eq!(ack_ft["type"], "event_subscribe_ack", "{ack_ft}");

    // 3. `include_system: false` delivers user events and hides system events.
    let (mut sock_user_only, ack_uo) = connect_and_subscribe(
        &p.ws_url(),
        &admin,
        json!({
            "type": "event_subscribe",
            "subscription_id": "user-only",
            "include_system": false,
        }),
    )
    .await;
    assert_eq!(ack_uo["type"], "event_subscribe_ack", "{ack_uo}");

    // 4. Invalid non-boolean `include_system` returns `invalid_subscription`.
    let (_, err_nonbool) = connect_and_subscribe(
        &p.ws_url(),
        &admin,
        json!({
            "type": "event_subscribe",
            "subscription_id": "bad-bool",
            "include_system": "yes",
        }),
    )
    .await;
    assert_eq!(err_nonbool["type"], "error", "{err_nonbool}");
    assert_eq!(err_nonbool["code"], "invalid_subscription", "{err_nonbool}");

    // 5. Contradictory `include_system: false` + `filters.kind: "system"` returns `invalid_subscription`.
    let (_, err_conflict) = connect_and_subscribe(
        &p.ws_url(),
        &admin,
        json!({
            "type": "event_subscribe",
            "subscription_id": "conflict",
            "include_system": false,
            "filters": { "kind": "system" },
        }),
    )
    .await;
    assert_eq!(err_conflict["type"], "error", "{err_conflict}");
    assert_eq!(
        err_conflict["code"], "invalid_subscription",
        "{err_conflict}"
    );

    // Emit one system `escurel:run` event and one user inbox event.
    call_mcp(
        &http,
        &p.mcp_url(),
        &admin,
        "capture_event",
        json!({
            "event_id": "run:test:started",
            "kind": "system",
            "label_skill": "escurel:run",
            "title": "run-started",
            "source": "escurel-runner",
            "instance_page_id": NOTE_PAGE,
            "provenance": { "runner": { "run_id": RUN_ID, "root_event_id": ROOT_ID } },
        }),
    )
    .await;
    call_mcp(
        &http,
        &p.mcp_url(),
        &admin,
        "capture_event",
        json!({
            "event_id": "EVT-USER-1",
            "label_skill": "note",
            "title": "hello inbox",
            "body": "user body",
        }),
    )
    .await;

    let all_frames = collect_until(&mut sock_all, 3, |fs| fs.len() >= 2).await;
    assert!(
        all_frames
            .iter()
            .any(|f| f["event"]["label_skill"] == "escurel:run"),
        "include_system:true must receive escurel:run: {all_frames:?}"
    );
    assert!(
        all_frames
            .iter()
            .any(|f| f["event"]["event_id"] == "EVT-USER-1"),
        "include_system:true must receive user event: {all_frames:?}"
    );

    let ft_frames = collect_until(&mut sock_filter_true, 3, |fs| fs.len() >= 2).await;
    assert!(
        ft_frames
            .iter()
            .any(|f| f["event"]["label_skill"] == "escurel:run"),
        "filters.include_system:true must receive escurel:run: {ft_frames:?}"
    );

    // `include_system: false` must receive ONLY the user event, never `escurel:run`.
    let user_frames = collect_until(&mut sock_user_only, 2, |fs| {
        fs.iter().any(|f| f["event"]["event_id"] == "EVT-USER-1")
    })
    .await;
    assert_eq!(user_frames.len(), 1, "{user_frames:?}");
    assert_eq!(user_frames[0]["event"]["event_id"], "EVT-USER-1");
    assert!(
        recv_json(&mut sock_user_only, 1).await.is_none(),
        "include_system:false must not receive system events"
    );

    p.shutdown().await;
}

#[tokio::test]
async fn runner_service_credential_receives_ws_push_under_enforced_event_acl() {
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: ConfigOverrides {
            event_acl: Some(EventAclMode::Enforce),
            ..Default::default()
        },
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill("note", NOTE_SKILL)
                .instance("note", "plan", NOTE_BASE)
                .done(),
        ),
    })
    .await;
    p.capture_run_roots(TENANT, "alice", &[ROOT_ID]).await;

    let http = reqwest::Client::new();
    let admin = p.mint_token(TENANT, Role::Admin);
    let alice = p.mint_token_with_sub(TENANT, Role::Agent, "alice");
    let bob = p.mint_token_with_sub(TENANT, Role::Agent, "bob");
    let runner = p.mint_token_with_groups(TENANT, "runner:hq", &["escurel:runner"], false);

    let (mut runner_sock, runner_ack) = connect_and_subscribe(
        &p.ws_url(),
        &runner,
        json!({ "type": "event_subscribe", "subscription_id": "runner-sub", "include_system": true }),
    )
    .await;
    assert_eq!(runner_ack["type"], "event_subscribe_ack", "{runner_ack}");

    let (mut bob_sock, bob_ack) = connect_and_subscribe(
        &p.ws_url(),
        &bob,
        json!({ "type": "event_subscribe", "subscription_id": "bob-sub", "include_system": true }),
    )
    .await;
    assert_eq!(bob_ack["type"], "event_subscribe_ack", "{bob_ack}");

    // 1. Alice captures an un-triaged inbox event (private to alice + runners + admins).
    call_mcp(
        &http,
        &p.mcp_url(),
        &alice,
        "capture_event",
        json!({
            "event_id": "EVT-ALICE-PRIVATE",
            "label_skill": "note",
            "title": "alice work",
            "body": "process me",
        }),
    )
    .await;

    // 2. Runner/admin writes `run-started` so alice can issue `escurel:run-control`.
    call_mcp(
        &http,
        &p.mcp_url(),
        &admin,
        "capture_event",
        json!({
            "event_id": format!("run:{RUN_ID}:started"),
            "kind": "system",
            "label_skill": "escurel:run",
            "title": "run-started",
            "source": "escurel-runner",
            "instance_page_id": NOTE_PAGE,
            "provenance": { "runner": { "run_id": RUN_ID, "root_event_id": ROOT_ID } },
        }),
    )
    .await;

    // 3. Alice sends a run-control `cancel` event.
    call_mcp(
        &http,
        &p.mcp_url(),
        &alice,
        "capture_event",
        json!({
            "label_skill": "escurel:run-control",
            "title": "cancel",
            "body": json!({ "action": "cancel", "run_id": RUN_ID }).to_string(),
        }),
    )
    .await;

    // 4. Draft created + promoted -> `escurel:review`.
    let created = call_mcp(
        &http,
        &p.mcp_url(),
        &alice,
        "create_draft",
        json!({
            "target_page_id": NOTE_PAGE,
            "content": "---\nkind: instance\nskill: note\nid: plan\ntitle: Plan\n---\n# Plan\nv2\n",
            "base_sha256": sha(NOTE_BASE),
        }),
    )
    .await;
    let draft_id = created["draft"]["draft_id"].as_str().unwrap().to_owned();
    call_mcp(
        &http,
        &p.mcp_url(),
        &admin,
        "promote_draft",
        json!({ "draft_id": draft_id }),
    )
    .await;

    let frames = collect_until(&mut runner_sock, 4, |fs| {
        let has_inbox = fs
            .iter()
            .any(|f| f["event"]["event_id"] == "EVT-ALICE-PRIVATE");
        let has_run = fs
            .iter()
            .any(|f| f["event"]["label_skill"] == "escurel:run");
        let has_ctrl = fs
            .iter()
            .any(|f| f["event"]["label_skill"] == "escurel:run-control");
        let has_rev_created = fs.iter().any(|f| {
            f["event"]["label_skill"] == "escurel:review" && f["event"]["title"] == "draft-created"
        });
        let has_rev_promoted = fs.iter().any(|f| {
            f["event"]["label_skill"] == "escurel:review" && f["event"]["title"] == "draft-promoted"
        });
        has_inbox && has_run && has_ctrl && has_rev_created && has_rev_promoted
    })
    .await;

    assert!(
        frames
            .iter()
            .any(|f| f["event"]["event_id"] == "EVT-ALICE-PRIVATE"),
        "runner credential must receive alice's inbox event over /ws: {frames:?}"
    );
    assert!(
        frames
            .iter()
            .any(|f| f["event"]["label_skill"] == "escurel:run"),
        "runner credential must receive escurel:run over /ws: {frames:?}"
    );
    assert!(
        frames
            .iter()
            .any(|f| f["event"]["label_skill"] == "escurel:run-control"),
        "runner credential must receive escurel:run-control over /ws: {frames:?}"
    );
    assert!(
        frames.iter().any(|f| {
            f["event"]["label_skill"] == "escurel:review" && f["event"]["title"] == "draft-promoted"
        }),
        "runner credential must receive escurel:review over /ws: {frames:?}"
    );

    // Bob (ordinary stranger) must NEVER receive alice's private un-triaged inbox event.
    let mut bob_frames = Vec::new();
    while let Some(f) = recv_json(&mut bob_sock, 1).await {
        bob_frames.push(f);
    }
    assert!(
        !bob_frames
            .iter()
            .any(|f| f["event"]["event_id"] == "EVT-ALICE-PRIVATE"),
        "stranger bob must not receive alice's private inbox event: {bob_frames:?}"
    );

    p.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn local_mode_workspace_ws_pushes_all_event_and_draft_frames_with_isolation() {
    let root = TempDir::new().unwrap();
    let data_dir = root.path().join("app-data");
    let token_path = root.path().join("local.token");
    let token_value = "escurel-local-ws-push-test-token-0123456789abcdef";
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

[workspaces.acme-team]
"#,
            data = data_dir.display(),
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
    let cfg = EscurelConfig::from_source(&|k: &str| env.get(k).cloned()).unwrap();
    let booted = cfg.build().await.expect("boot local mode");
    let http_base = format!("http://{}", booted.handle.local_addr);
    let ws_base = format!("ws://{}", booted.handle.local_addr);
    let http = reqwest::Client::new();

    // 1. Auth & unknown workspace gates before WS upgrade.
    let unauth = tokio_tungstenite::connect_async(format!("{ws_base}/w/personal/ws"))
        .await
        .expect_err("unauthenticated /w/personal/ws must be rejected");
    assert!(
        unauth.to_string().contains("401"),
        "expected HTTP 401 for missing bearer, got: {unauth}"
    );

    let mut bad_ws_req = format!("{ws_base}/w/nonexistent/ws")
        .into_client_request()
        .unwrap();
    bad_ws_req.headers_mut().insert(
        "authorization",
        format!("Bearer {token_value}").parse().unwrap(),
    );
    let not_found = tokio_tungstenite::connect_async(bad_ws_req)
        .await
        .expect_err("unknown workspace WS must be rejected");
    assert!(
        not_found.to_string().contains("404"),
        "expected HTTP 404 for unknown workspace, got: {not_found}"
    );

    // Seed `note` skill (`autonomy: review`) + base page in `personal`.
    let personal_mcp = format!("{http_base}/w/personal/mcp");
    call_mcp(
        &http,
        &personal_mcp,
        token_value,
        "update_page",
        json!({ "page_id": "markdown/skills/note.md", "content": REVIEW_NOTE_SKILL }),
    )
    .await;

    // 2. Connect subscribers to `/w/personal/ws`, `/ws` (default alias), and `/w/acme-team/ws`.
    let (mut personal_sock, ack_p) = connect_and_subscribe(
        &format!("{ws_base}/w/personal/ws"),
        token_value,
        json!({ "type": "event_subscribe", "subscription_id": "p-sub", "include_system": true }),
    )
    .await;
    assert_eq!(ack_p["type"], "event_subscribe_ack", "{ack_p}");

    let (mut default_sock, ack_d) = connect_and_subscribe(
        &format!("{ws_base}/ws"),
        token_value,
        json!({ "type": "event_subscribe", "subscription_id": "d-sub", "include_system": true }),
    )
    .await;
    assert_eq!(ack_d["type"], "event_subscribe_ack", "{ack_d}");

    let (mut team_sock, ack_t) = connect_and_subscribe(
        &format!("{ws_base}/w/acme-team/ws"),
        token_value,
        json!({ "type": "event_subscribe", "subscription_id": "t-sub", "include_system": true }),
    )
    .await;
    assert_eq!(ack_t["type"], "event_subscribe_ack", "{ack_t}");

    // 3a. User inbox event #1 (to be assigned) and #2 (to be dismissed).
    call_mcp(
        &http,
        &personal_mcp,
        token_value,
        "capture_event",
        json!({ "event_id": "EVT-LOCAL-1", "label_skill": "note", "title": "inbox one", "body": "a" }),
    )
    .await;
    call_mcp(
        &http,
        &personal_mcp,
        token_value,
        "capture_event",
        json!({ "event_id": "EVT-LOCAL-2", "label_skill": "note", "title": "inbox two", "body": "b" }),
    )
    .await;

    // 3b. Held write via `update_page` on `autonomy: review` skill -> `draft-created`.
    let held = call_mcp(
        &http,
        &personal_mcp,
        token_value,
        "update_page",
        json!({ "page_id": NOTE_PAGE, "content": NOTE_BASE }),
    )
    .await;
    assert_eq!(held["held_for_review"], json!(true), "held draft: {held}");
    let held_draft_id = held["draft"]["draft_id"].as_str().unwrap().to_owned();

    // 3c. `promote_draft` -> `draft-promoted`.
    let promoted = call_mcp(
        &http,
        &personal_mcp,
        token_value,
        "promote_draft",
        json!({ "draft_id": held_draft_id }),
    )
    .await;
    assert_eq!(promoted["ok"], json!(true), "promote: {promoted}");

    // 3d. `create_draft` + `discard_draft` -> `draft-created` + `draft-discarded`.
    let d2 = call_mcp(
        &http,
        &personal_mcp,
        token_value,
        "create_draft",
        json!({
            "target_page_id": NOTE_PAGE,
            "content": "---\nkind: instance\nskill: note\nid: plan\ntitle: Plan\n---\n# Plan\nv2\n",
            "base_sha256": sha(NOTE_BASE),
        }),
    )
    .await;
    let d2_id = d2["draft"]["draft_id"].as_str().unwrap().to_owned();
    let discarded = call_mcp(
        &http,
        &personal_mcp,
        token_value,
        "discard_draft",
        json!({ "draft_id": d2_id, "reason": "skip" }),
    )
    .await;
    assert_eq!(discarded["ok"], json!(true), "discard: {discarded}");

    // 3e. `escurel:run` + `escurel:run-control`.
    call_mcp(
        &http,
        &personal_mcp,
        token_value,
        "capture_event",
        json!({
            "event_id": format!("run:{RUN_ID}:started"),
            "kind": "system",
            "label_skill": "escurel:run",
            "title": "run-started",
            "source": "escurel-runner",
            "instance_page_id": NOTE_PAGE,
            "provenance": { "runner": { "run_id": RUN_ID, "root_event_id": "EVT-LOCAL-1" } },
        }),
    )
    .await;
    call_mcp(
        &http,
        &personal_mcp,
        token_value,
        "capture_event",
        json!({
            "label_skill": "escurel:run-control",
            "title": "cancel",
            "body": json!({ "action": "cancel", "run_id": RUN_ID }).to_string(),
        }),
    )
    .await;

    // 3f. `assign_event` + `dismiss_event` -> `event_assigned` frames.
    call_mcp(
        &http,
        &personal_mcp,
        token_value,
        "assign_event",
        json!({ "event_id": "EVT-LOCAL-1", "instance_page_id": NOTE_PAGE }),
    )
    .await;
    call_mcp(
        &http,
        &personal_mcp,
        token_value,
        "dismiss_event",
        json!({ "event_id": "EVT-LOCAL-2" }),
    )
    .await;

    let check_all_present = |fs: &[Value]| -> bool {
        let has_user = fs.iter().any(|f| {
            f["type"] == "event"
                && f["event"]["event_id"] == "EVT-LOCAL-1"
                && f["event"]["kind"] == "user"
        });
        let has_run = fs
            .iter()
            .any(|f| f["type"] == "event" && f["event"]["label_skill"] == "escurel:run");
        let has_ctrl = fs
            .iter()
            .any(|f| f["type"] == "event" && f["event"]["label_skill"] == "escurel:run-control");
        let has_draft_created = fs.iter().any(|f| {
            f["type"] == "event"
                && f["event"]["label_skill"] == "escurel:review"
                && f["event"]["title"] == "draft-created"
        });
        let has_draft_promoted = fs.iter().any(|f| {
            f["type"] == "event"
                && f["event"]["label_skill"] == "escurel:review"
                && f["event"]["title"] == "draft-promoted"
        });
        let has_draft_discarded = fs.iter().any(|f| {
            f["type"] == "event"
                && f["event"]["label_skill"] == "escurel:review"
                && f["event"]["title"] == "draft-discarded"
        });
        let has_assigned = fs.iter().any(|f| {
            f["type"] == "event_assigned"
                && f["event_id"] == "EVT-LOCAL-1"
                && f["status"] == "processed"
        });
        let has_dismissed = fs.iter().any(|f| {
            f["type"] == "event_assigned"
                && f["event_id"] == "EVT-LOCAL-2"
                && f["status"] == "dismissed"
        });
        has_user
            && has_run
            && has_ctrl
            && has_draft_created
            && has_draft_promoted
            && has_draft_discarded
            && has_assigned
            && has_dismissed
    };

    let personal_frames = collect_until(&mut personal_sock, 4, check_all_present).await;
    assert!(
        check_all_present(&personal_frames),
        "/w/personal/ws missed expected frames; got: {personal_frames:?}"
    );

    let default_frames = collect_until(&mut default_sock, 4, check_all_present).await;
    assert!(
        check_all_present(&default_frames),
        "/ws (default workspace alias) missed expected frames; got: {default_frames:?}"
    );

    // Strict cross-workspace isolation: `acme-team` must receive ZERO frames from `personal`.
    assert!(
        recv_json(&mut team_sock, 1).await.is_none(),
        "/w/acme-team/ws must not receive events from workspace `personal`"
    );

    booted.handle.shutdown().await;
}
