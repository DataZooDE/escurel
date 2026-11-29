//! Governed skill improvement reuses capture events and held drafts.
//! Real gateway and DuckDB; no model-quality claim is made by these fixtures.
use escurel_test_support::{
    AuthMode, ConfigOverrides, EscurelProcess, EventAclMode, FixtureBuilder, Opts, Role,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const TENANT: &str = "acme";
const SKILL_PAGE: &str = "markdown/skills/note.md";
const SKILL: &str =
    "---\nkind: skill\nid: note\nautonomy: review\n---\n# note\nKeep the supplied units.\n";
const PAGE: &str = "markdown/instances/note/source.md";
const RUN: &str = "source-run";
const ROOT: &str = "source-event";
const SUITE: &str = "markdown/instances/escurel-evaluation-suite/note.md";
const SUITE_BODY: &str = "---\nkind: instance\nskill: escurel-evaluation-suite\nid: note\nowner: reviewer\n---\n{\"cases\":[{\"id\":\"units\",\"input\":\"12 km\",\"contains\":[\"12 km\"]}],\"acceptance\":{\"candidate_passes_all\":true,\"no_regressions\":true}}\n";

fn sha(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}

async fn rpc(p: &EscurelProcess, token: &str, name: &str, arguments: Value) -> Value {
    reqwest::Client::new().post(p.mcp_url()).bearer_auth(token)
        .json(&json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":arguments}}))
        .send().await.unwrap().json().await.unwrap()
}

async fn call(p: &EscurelProcess, token: &str, name: &str, arguments: Value) -> Value {
    let r = rpc(p, token, name, arguments).await;
    assert!(r.get("error").is_none(), "{name}: {r}");
    r["result"]["structuredContent"].clone()
}

async fn setup(mode: EventAclMode) -> (EscurelProcess, String) {
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: ConfigOverrides { event_acl: Some(mode), ..Default::default() },
        fixtures: Some(FixtureBuilder::new().tenant(TENANT)
            .skill("note", SKILL)
            .skill("escurel-skill-improvement", "---\nkind: skill\nid: escurel-skill-improvement\n---\nPropose instruction changes from selected evidence.\n")
            .skill("escurel-evaluation-suite", "---\nkind: skill\nid: escurel-evaluation-suite\nvisibility: owner\nowner_field: owner\n---\nPrivate acceptance fixtures.\n")
            .instance("note", "source", "---\nkind: instance\nskill: note\nid: source\n---\n12 km\n")
            .instance("escurel-evaluation-suite", "note", SUITE_BODY).done()),
    }).await;
    let admin = p.mint_token_with_sub(TENANT, Role::Admin, "reviewer");
    call(&p, &admin, "capture_event", json!({"event_id":ROOT,"label_skill":"note","instance_page_id":PAGE,"body":"Keep the units"})).await;
    for title in ["run-started", "run-finished"] {
        call(
            &p,
            &admin,
            "capture_event",
            json!({
                "event_id":format!("run:{RUN}:{}", title.strip_prefix("run-").unwrap()),"kind":"system","source":"escurel-runner",
                "label_skill":"escurel:run","title":title,"instance_page_id":PAGE,"body":"{}",
                "provenance":{"runner":{"run_id":RUN,"root_event_id":ROOT,"event_id":ROOT,
                    "skill":"note","harness":"gemini","model":"gemini-fixture","runner_ledger_id":"private-test-ledger","status":"failed",
                    "skill_revision":{"page_id":SKILL_PAGE,"sha256":sha(SKILL),"hash_kind":"stored_markdown"}}}
            }),
        )
        .await;
    }
    (p, admin)
}

fn request(run_id: &str) -> Value {
    json!({"label_skill":"escurel-skill-improvement","instance_page_id":SKILL_PAGE,
        "title":"Preserve units","body":"The review corrected missing units. Evaluate an instruction change.",
        "provenance":{"skill_improvement":{"source_run_id":run_id,"suite_page_id":SUITE,"max_attempts":1}}})
}

use futures::{SinkExt, StreamExt};
use std::time::Duration;
use tokio_tungstenite::tungstenite::{client::IntoClientRequest, protocol::Message};
type Sock =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// Connect, complete the presence-only hello, and subscribe to the bus.
async fn subscribed_socket(p: &EscurelProcess, bearer: &str, sub_id: &str) -> Sock {
    let mut req = p.ws_url().into_client_request().unwrap();
    req.headers_mut()
        .insert("authorization", format!("Bearer {bearer}").parse().unwrap());
    let (mut sock, _) = tokio_tungstenite::connect_async(req).await.expect("ws");
    sock.send(Message::Text(
        json!({ "type": "hello", "presence_only": true }).to_string(),
    ))
    .await
    .expect("hello");
    sock.send(Message::Text(
        json!({ "type": "event_subscribe", "subscription_id": sub_id }).to_string(),
    ))
    .await
    .expect("subscribe");
    // The ack must arrive before any event can, so a consumer knows the
    // subscription is live rather than silently ignored.
    let ack = recv_json(&mut sock).await.expect("subscribe ack");
    assert_eq!(ack["type"], "event_subscribe_ack", "ack frame: {ack}");
    assert_eq!(ack["subscription_id"], sub_id, "ack echoes the id: {ack}");
    sock
}

async fn recv_json(sock: &mut Sock) -> Option<Value> {
    match tokio::time::timeout(Duration::from_secs(3), sock.next()).await {
        Err(_) => None,
        Ok(None) => None,
        Ok(Some(msg)) => match msg.expect("ws error") {
            Message::Text(t) => Some(serde_json::from_str(&t).unwrap()),
            Message::Binary(b) => Some(serde_json::from_slice(&b).unwrap()),
            _ => None,
        },
    }
}

async fn rooted_private_events(mode: EventAclMode, check_push: bool) {
    let (p, admin) = setup(mode).await;
    let root = call(&p, &admin, "capture_event", request(RUN)).await;
    let bob = p.mint_token_with_sub(TENANT, Role::Agent, "bob");
    let owner = p.mint_token_with_sub(TENANT, Role::Agent, "reviewer");
    let mut owner_sock = subscribed_socket(&p, &owner, "owner").await;
    let mut bob_sock = subscribed_socket(&p, &bob, "stranger").await;
    call(&p, &admin, "capture_event", json!({"event_id":"private-descendant", "label_skill":"escurel:run", "kind":"system", "title":"run-finished", "body":"private improvement outcome", "instance_page_id":SKILL_PAGE,
        "provenance":{"runner":{"run_id":"improvement-run","root_event_id":root["event_id"]}}})).await;
    if check_push {
        let own = recv_json(&mut owner_sock)
            .await
            .expect("request owner receives result");
        assert_eq!(own["event"]["event_id"], "private-descendant");
        assert!(
            recv_json(&mut bob_sock).await.is_none(),
            "private descendant leaked to stranger over websocket"
        );
    } else {
        let events = call(
            &p,
            &bob,
            "list_events",
            json!({"run_id":"improvement-run","include_system":true}),
        )
        .await;
        assert_eq!(
            events["events"],
            json!([]),
            "private descendant leaked: {events}"
        );
        let events = call(
            &p,
            &owner,
            "list_events",
            json!({"run_id":"improvement-run","include_system":true}),
        )
        .await;
        assert_eq!(
            events["events"].as_array().unwrap().len(),
            1,
            "request owner retains access"
        );
    }
    p.shutdown().await;
}
#[tokio::test]
async fn private_run_results_hidden_in_off_mode() {
    rooted_private_events(EventAclMode::Off, false).await;
}
#[tokio::test]
async fn private_run_results_hidden_in_log_mode() {
    rooted_private_events(EventAclMode::Log, false).await;
}
#[tokio::test]
async fn private_run_push_hidden_in_off_mode() {
    rooted_private_events(EventAclMode::Off, true).await;
}
#[tokio::test]
async fn private_run_push_hidden_in_log_mode() {
    rooted_private_events(EventAclMode::Log, true).await;
}

/// Exercise persisted evidence, not only the event list: a run token records a
/// real MCP call and uploads real transcript bytes through the public tools.
async fn private_run_evidence(mode: EventAclMode, transcript: bool) {
    let (p, admin) = setup(mode).await;
    let root = call(&p, &admin, "capture_event", request(RUN)).await;
    let root_id = root["event_id"].as_str().unwrap();
    let run = "private-evidence-run";
    let agent = p.mint_token_for_run(TENANT, Role::Agent, "agent:improvement", run, root_id);
    let owner = p.mint_token_with_sub(TENANT, Role::Agent, "reviewer");
    let stranger = p.mint_token_with_sub(TENANT, Role::Agent, "bob");
    for title in ["run-started", "run-finished"] {
        call(
            &p,
            &admin,
            "capture_event",
            json!({
                "event_id":format!("run:{run}:{}", title.strip_prefix("run-").unwrap()),
                "label_skill":"escurel:run", "kind":"system", "source":"escurel-runner",
                "title":title, "body":"{}", "instance_page_id":SKILL_PAGE,
                "provenance":{"runner":{"run_id":run,"root_event_id":root_id}}
            }),
        )
        .await;
    }
    call(&p, &agent, "list_skills", json!({})).await;
    let records = "{\"kind\":\"message\",\"summary\":\"private candidate evidence\"}\n";
    let stored = call(
        &p,
        &agent,
        "put_run_transcript",
        json!({"run_id":run,"records":records}),
    )
    .await;
    assert_eq!(stored["records"], 1);
    if transcript {
        // Run transcript reads use fetch_blob{run_id}; there is no separate
        // get_run_transcript tool. Owner access proves bytes were persisted.
        let own = call(&p, &owner, "fetch_blob", json!({"run_id":run})).await;
        assert_eq!(own["blob"]["size"], stored["bytes"]);
        let denied = rpc(&p, &stranger, "fetch_blob", json!({"run_id":run})).await;
        assert_eq!(
            denied["error"]["data"]["code"], "run_not_found",
            "private transcript leaked: {denied}"
        );
    } else {
        let own = call(&p, &owner, "get_run_tool_calls", json!({"run_id":run})).await;
        assert!(
            own["calls"]
                .as_array()
                .unwrap()
                .iter()
                .any(|row| row["tool"] == "list_skills"),
            "owner must see recorded calls: {own}"
        );
        let denied = call(&p, &stranger, "get_run_tool_calls", json!({"run_id":run})).await;
        assert_eq!(
            denied["calls"],
            json!([]),
            "private call records leaked: {denied}"
        );
        assert!(denied["next_after"].is_null());
    }
    p.shutdown().await;
}

#[tokio::test]
async fn private_run_tool_calls_hidden_in_off_mode() {
    private_run_evidence(EventAclMode::Off, false).await;
}
#[tokio::test]
async fn private_run_tool_calls_hidden_in_log_mode() {
    private_run_evidence(EventAclMode::Log, false).await;
}
#[tokio::test]
async fn private_run_transcript_hidden_in_off_mode() {
    private_run_evidence(EventAclMode::Off, true).await;
}
#[tokio::test]
async fn private_run_transcript_hidden_in_log_mode() {
    private_run_evidence(EventAclMode::Log, true).await;
}
