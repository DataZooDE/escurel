//! Event-sourcing surface (M7): capture → inbox → assign → events
//! round-trip over the real HTTP (MCP) transport.
//!
//! These exercise the `escurel_client::Client` event methods
//! end-to-end against a live gateway: a captured event lands in the
//! inbox, assignment moves it onto an instance and out of the inbox,
//! and the per-instance history lists it back.

use escurel_client::{
    AssignEventRequest, CaptureEventRequest, ListEventsRequest, ListInboxRequest,
};
use escurel_test_support::{AuthMode, EscurelProcess, FixtureBuilder, Opts, Role};

const TENANT: &str = "carl";
const SPINE: &str = "markdown/instances/engagement__spine.md";

async fn start() -> EscurelProcess {
    EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: Some(FixtureBuilder::new().tenant(TENANT).done()),
        ..Default::default()
    })
    .await
}

#[tokio::test]
async fn capture_inbox_assign_events_round_trip() {
    let p = start().await;
    let c = p.client_for(TENANT, Role::Agent).await;

    // Capture two events into the inbox.
    let e1 = c
        .capture_event(CaptureEventRequest {
            source: "gmail".to_owned(),
            mime: "message/rfc822".to_owned(),
            label_skill: "email".to_owned(),
            title: "first".to_owned(),
            body: "hello".to_owned(),
            ..Default::default()
        })
        .await
        .expect("capture 1");
    assert_eq!(e1.status, "inbox");
    assert!(!e1.event_id.is_empty(), "server-generated event id");

    c.capture_event(CaptureEventRequest {
        source: "gmail".to_owned(),
        mime: "message/rfc822".to_owned(),
        label_skill: "email".to_owned(),
        title: "second".to_owned(),
        body: "world".to_owned(),
        ..Default::default()
    })
    .await
    .expect("capture 2");

    // Both sit in the inbox.
    let inbox = c
        .list_inbox(ListInboxRequest {
            limit: 0,
            ..Default::default()
        })
        .await
        .expect("list_inbox");
    assert_eq!(inbox.events.len(), 2);

    // The spine has no processed events yet.
    let before = c
        .list_events(ListEventsRequest {
            instance_page_id: SPINE.to_owned(),
            limit: 0,
            ..Default::default()
        })
        .await
        .expect("list_events before");
    assert_eq!(before.events.len(), 0);

    // Fold e1 into the spine.
    let ack = c
        .assign_event(AssignEventRequest {
            event_id: e1.event_id.clone(),
            instance_page_id: SPINE.to_owned(),
        })
        .await
        .expect("assign");
    assert_eq!(ack.event_id, e1.event_id);
    assert_eq!(ack.instance_page_id, SPINE);

    // The inbox shrank and the spine's history grew.
    let inbox_after = c
        .list_inbox(ListInboxRequest {
            limit: 0,
            ..Default::default()
        })
        .await
        .expect("list_inbox after");
    assert_eq!(inbox_after.events.len(), 1, "e1 left the inbox");

    let after = c
        .list_events(ListEventsRequest {
            instance_page_id: SPINE.to_owned(),
            limit: 0,
            ..Default::default()
        })
        .await
        .expect("list_events after");
    assert_eq!(after.events.len(), 1, "e1 folded into the spine");
    assert_eq!(after.events[0].event_id, e1.event_id);
    assert_eq!(after.events[0].status, "processed");
    p.shutdown().await;
}

#[tokio::test]
async fn dismiss_event_removes_from_inbox_is_idempotent_and_refuses_system() {
    let p = start().await;
    let c = p.client_for(TENANT, Role::Admin).await;
    let token = p.mint_token(TENANT, Role::Admin);
    let http = reqwest::Client::new();
    let call_mcp = |name: &'static str, args: serde_json::Value| {
        let http = http.clone();
        let url = p.mcp_url();
        let token = token.clone();
        async move {
            let resp = http
                .post(url)
                .bearer_auth(token)
                .header("Accept", "application/json, text/event-stream")
                .json(&serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "tools/call",
                    "params": { "name": name, "arguments": args }
                }))
                .send()
                .await
                .expect("send mcp")
                .json::<serde_json::Value>()
                .await
                .expect("parse mcp json");
            resp
        }
    };

    let e = c
        .capture_event(CaptureEventRequest {
            source: "gmail".to_owned(),
            mime: "text/plain".to_owned(),
            label_skill: "email".to_owned(),
            title: "noise".to_owned(),
            body: "ignore me".to_owned(),
            ..Default::default()
        })
        .await
        .expect("capture user event");

    let dismissed = call_mcp(
        "dismiss_event",
        serde_json::json!({ "event_id": e.event_id }),
    )
    .await;
    assert_eq!(
        dismissed["result"]["structuredContent"]["status"], "dismissed",
        "dismiss_event response: {dismissed}"
    );

    // Idempotent on repeat call.
    let retry = call_mcp(
        "dismiss_event",
        serde_json::json!({ "event_id": e.event_id }),
    )
    .await;
    assert_eq!(
        retry["result"]["structuredContent"]["status"], "dismissed",
        "retry response: {retry}"
    );

    // Gone from inbox.
    let inbox = c
        .list_inbox(ListInboxRequest {
            limit: 0,
            ..Default::default()
        })
        .await
        .expect("list_inbox after dismiss");
    assert!(!inbox.events.iter().any(|x| x.event_id == e.event_id));

    // System events must be refused.
    let sys = c
        .capture_event(CaptureEventRequest {
            source: "runner".to_owned(),
            mime: "application/json".to_owned(),
            label_skill: "escurel:run".to_owned(),
            kind: "system".to_owned(),
            title: "run-started".to_owned(),
            body: "{}".to_owned(),
            ..Default::default()
        })
        .await
        .expect("capture system event");
    let refused = call_mcp(
        "dismiss_event",
        serde_json::json!({ "event_id": sys.event_id }),
    )
    .await;
    assert!(
        refused.get("error").is_some() || refused["result"]["isError"] == true,
        "system event must not be dismissable: {refused}"
    );

    p.shutdown().await;
}
