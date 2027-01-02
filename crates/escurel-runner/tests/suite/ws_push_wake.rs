//! Push-first WebSocket wake subscriber integration tests.
//!
//! Verifies with `ESCUREL_RUNNER_POLL_INTERVAL=30s` against a combined HTTP MCP
//! + WebSocket mock gateway (and against a real `EscurelProcess` gateway):
//!
//! - a) Pushed inbox event wakes `poll_loop` -> `list_inbox` in < 500ms.
//! - b) Pushed `escurel:review` frame wakes `promotion_tail_loop` -> `list_events(escurel:review)` in < 500ms.
//! - c) Pushed `escurel:run-control` frame wakes `control_tail_loop` -> `list_events(escurel:run-control)` in < 500ms.
//! - d) While idle for 3s with `poll_interval = 30s`, ZERO `list_inbox` or `list_events` HTTP polls occur after initial catch-up.
//! - e) On WS drop, subscriber backs off, reconnects, triggers catch-up polls across all 3 loops, and SIGTERM drains promptly without hanging.

use std::process::{Child, Command};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Router;
use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use escurel_test_support::{AuthMode, EscurelProcess, FixtureBuilder, Opts, Role, free_port};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::sync::{Notify, mpsc};

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[derive(Debug, Clone)]
struct McpCall {
    tool: String,
    label_skill: Option<String>,
}

enum WsControl {
    Send(Value),
    Drop,
}

#[derive(Clone)]
struct MockGatewayState {
    expected_token: String,
    calls: Arc<Mutex<Vec<McpCall>>>,
    call_notify: Arc<Notify>,
    ws_connects: Arc<AtomicUsize>,
    ws_connected_notify: Arc<Notify>,
    ws_tx: Arc<Mutex<Option<mpsc::UnboundedSender<WsControl>>>>,
    last_sub_id: Arc<Mutex<Value>>,
}

impl MockGatewayState {
    fn new(token: &str) -> Self {
        Self {
            expected_token: token.to_owned(),
            calls: Arc::new(Mutex::new(Vec::new())),
            call_notify: Arc::new(Notify::new()),
            ws_connects: Arc::new(AtomicUsize::new(0)),
            ws_connected_notify: Arc::new(Notify::new()),
            ws_tx: Arc::new(Mutex::new(None)),
            last_sub_id: Arc::new(Mutex::new(json!("runner-wake"))),
        }
    }

    fn clear_calls(&self) {
        self.calls.lock().unwrap().clear();
    }

    fn count_tool(&self, tool: &str, label_skill: Option<&str>) -> usize {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|c| {
                c.tool == tool && label_skill.is_none_or(|l| c.label_skill.as_deref() == Some(l))
            })
            .count()
    }

    fn count_any_poll(&self) -> usize {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c.tool == "list_inbox" || c.tool == "list_events")
            .count()
    }

    async fn wait_for_tool(
        &self,
        tool: &str,
        label_skill: Option<&str>,
        min_count: usize,
        timeout: Duration,
    ) -> Duration {
        let start = Instant::now();
        let deadline = start + timeout;
        loop {
            if self.count_tool(tool, label_skill) >= min_count {
                return start.elapsed();
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                let seen = self.calls.lock().unwrap().clone();
                panic!(
                    "timed out after {timeout:?} waiting for {min_count}x {tool}({label_skill:?}); calls={seen:?}"
                );
            }
            let _ = tokio::time::timeout(remaining, self.call_notify.notified()).await;
        }
    }

    async fn wait_for_ws_connects(&self, min_connects: usize, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        loop {
            if self.ws_connects.load(Ordering::SeqCst) >= min_connects {
                return;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                panic!(
                    "timed out waiting for ws_connects >= {min_connects} (got {})",
                    self.ws_connects.load(Ordering::SeqCst)
                );
            }
            let _ = tokio::time::timeout(remaining, self.ws_connected_notify.notified()).await;
        }
    }

    fn send_ws(&self, cmd: WsControl) {
        let tx = self
            .ws_tx
            .lock()
            .unwrap()
            .clone()
            .expect("no active mock WS client");
        tx.send(cmd).expect("send ws control");
    }

    fn sub_id(&self) -> Value {
        self.last_sub_id.lock().unwrap().clone()
    }
}

async fn wait_for_ws_state(
    http: &reqwest::Client,
    listen: &str,
    timeout: Duration,
    desc: &str,
    pred: impl Fn(&Value) -> bool,
) -> Value {
    let url = format!("http://{listen}/debug/ws-state");
    let deadline = Instant::now() + timeout;
    let mut last = Value::Null;
    loop {
        if let Ok(resp) = http.get(&url).send().await
            && resp.status().is_success()
            && let Ok(body) = resp.json::<Value>().await
        {
            if pred(&body) {
                return body;
            }
            last = body;
        }
        assert!(
            Instant::now() < deadline,
            "timed out after {timeout:?} waiting for /debug/ws-state ({desc}); last={last}"
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

async fn mock_mcp_handler(
    State(st): State<MockGatewayState>,
    headers: HeaderMap,
    axum::Json(body): axum::Json<Value>,
) -> impl IntoResponse {
    let expected = format!("Bearer {}", st.expected_token);
    if headers.get("authorization").and_then(|v| v.to_str().ok()) != Some(expected.as_str()) {
        return (
            StatusCode::UNAUTHORIZED,
            axum::Json(json!({"error": "unauthorized"})),
        );
    }
    let id = body.get("id").cloned().unwrap_or(json!(1));
    let method = body.get("method").and_then(Value::as_str).unwrap_or("");
    if method == "initialize" {
        return (
            StatusCode::OK,
            axum::Json(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": {},
                    "serverInfo": { "name": "mock-gateway", "version": "1.0.0" }
                }
            })),
        );
    }
    let tool = body["params"]["name"].as_str().unwrap_or("").to_owned();
    let args = &body["params"]["arguments"];
    let label_skill = args
        .get("label_skill")
        .and_then(Value::as_str)
        .map(str::to_owned);
    st.calls.lock().unwrap().push(McpCall {
        tool: tool.clone(),
        label_skill,
    });
    st.call_notify.notify_waiters();

    let structured = match tool.as_str() {
        "whoami" => json!({
            "subject": "runner:test",
            "tenant_id": "personal",
            "is_admin": true,
            "groups": ["escurel:admin"],
            "service": "runner"
        }),
        "list_inbox" => json!({ "events": [] }),
        "list_events" => json!({
            "events": [],
            "has_more": false,
            "next_cursor": "cursor-1"
        }),
        "list_skills" => json!({ "skills": [] }),
        "report_runner_status" => json!({ "ok": true }),
        "update_page" => json!({ "page_id": args["page_id"], "version": "v1" }),
        _ => json!({ "ok": true }),
    };

    (
        StatusCode::OK,
        axum::Json(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "content": [{ "type": "text", "text": structured.to_string() }],
                "structuredContent": structured
            }
        })),
    )
}

async fn mock_ws_handler(
    State(st): State<MockGatewayState>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> axum::response::Response {
    let expected = format!("Bearer {}", st.expected_token);
    if headers.get("authorization").and_then(|v| v.to_str().ok()) != Some(expected.as_str()) {
        return (StatusCode::UNAUTHORIZED, "unauthorized").into_response();
    }
    ws.on_upgrade(move |socket: WebSocket| handle_mock_ws(socket, st))
}

async fn handle_mock_ws(mut socket: WebSocket, st: MockGatewayState) {
    let hello = match socket.next().await {
        Some(Ok(Message::Text(t))) => serde_json::from_str::<Value>(&t).unwrap(),
        other => panic!("expected hello frame, got {other:?}"),
    };
    assert_eq!(hello["type"], "hello", "first frame must be hello: {hello}");
    assert_eq!(
        hello["presence_only"], true,
        "hello must set presence_only: true: {hello}"
    );

    let sub = match socket.next().await {
        Some(Ok(Message::Text(t))) => serde_json::from_str::<Value>(&t).unwrap(),
        other => panic!("expected event_subscribe frame, got {other:?}"),
    };
    assert_eq!(
        sub["type"], "event_subscribe",
        "second frame must be event_subscribe: {sub}"
    );
    assert_eq!(
        sub["include_system"], true,
        "event_subscribe must request include_system: true: {sub}"
    );
    let sub_id = sub.get("subscription_id").cloned().unwrap_or(Value::Null);
    *st.last_sub_id.lock().unwrap() = sub_id.clone();

    let (tx, mut rx) = mpsc::unbounded_channel::<WsControl>();
    *st.ws_tx.lock().unwrap() = Some(tx);

    socket
        .send(Message::Text(
            json!({
                "type": "event_subscribe_ack",
                "subscription_id": sub_id,
            })
            .to_string()
            .into(),
        ))
        .await
        .expect("send event_subscribe_ack");

    st.ws_connects.fetch_add(1, Ordering::SeqCst);
    st.ws_connected_notify.notify_waiters();

    loop {
        tokio::select! {
            cmd = rx.recv() => {
                match cmd {
                    Some(WsControl::Send(frame)) => {
                        if socket.send(Message::Text(frame.to_string().into())).await.is_err() {
                            break;
                        }
                    }
                    Some(WsControl::Drop) | None => {
                        let _ = socket.close().await;
                        break;
                    }
                }
            }
            incoming = socket.next() => {
                match incoming {
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Ok(_)) => {}
                    Some(Err(_)) => break,
                }
            }
        }
    }
}

#[tokio::test]
async fn ws_push_wakes_all_three_loops_and_stays_silent_while_idle() {
    let token = "mock-runner-bearer-token";
    let st = MockGatewayState::new(token);
    let app = Router::new()
        .route("/w/personal/mcp", post(mock_mcp_handler))
        .route("/w/personal/ws", get(mock_ws_handler))
        .with_state(st.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gw_addr = listener.local_addr().unwrap();
    let gw_task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let listen = format!("127.0.0.1:{}", free_port());
    let ledger_dir = escurel_test_support::private_tempdir().expect("tempdir");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_escurel-runner"));
    cmd.env("ESCUREL_RUNNER_LISTEN", &listen)
        .env(
            "ESCUREL_RUNNER_GATEWAY_URL",
            format!("http://{gw_addr}/w/personal"),
        )
        .env("ESCUREL_RUNNER_TENANT", "personal")
        .env("ESCUREL_RUNNER_TOKEN", token)
        .env("ESCUREL_RUNNER_HARNESS", "echo")
        .env(
            "ESCUREL_RUNNER_LEDGER_PATH",
            ledger_dir.path().join("ledger.sqlite"),
        )
        .env("ESCUREL_RUNNER_POLL_INTERVAL", "30s")
        .env("ESCUREL_RUNNER_STATUS_INTERVAL", "60s")
        .env("ESCUREL_RUNNER_SCHEDULE_TICK", "60s")
        .env("ESCUREL_RUNNER_DRAIN_TIMEOUT", "10s");
    let mut child = ChildGuard(cmd.spawn().expect("spawn escurel-runner"));

    let http = reqwest::Client::new();

    // Deterministically wait until the WS subscription is acknowledged AND all
    // 3 push-driven loops have completed their post-ack catch-up ticks and
    // quiesced (eliminates fixed boot-settle sleeps that race under CI load).
    let boot_state = wait_for_ws_state(
        &http,
        &listen,
        Duration::from_secs(15),
        "initial WS subscribe and post-ack catch-up quiesced",
        |s| {
            s["subscribed"] == true
                && s["ack_count"].as_u64().unwrap_or(0) >= 1
                && s["quiesced"] == true
        },
    )
    .await;
    assert_eq!(st.ws_connects.load(Ordering::SeqCst), 1);
    assert!(
        st.count_tool("list_inbox", None) >= 1,
        "expected initial list_inbox catch-up poll: {:?}",
        st.calls.lock().unwrap()
    );
    assert!(
        st.count_tool("list_events", Some("escurel:review")) >= 1,
        "expected initial review catch-up poll: {:?}",
        st.calls.lock().unwrap()
    );
    assert!(
        st.count_tool("list_events", Some("escurel:run-control")) >= 1,
        "expected initial control catch-up poll: {:?}",
        st.calls.lock().unwrap()
    );

    // (d) While idle (no WS frames sent) over a 3s window with poll_interval = 30s,
    // ZERO list_inbox or list_events HTTP polls occur.
    st.clear_calls();
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(
        st.count_any_poll(),
        0,
        "expected ZERO list_inbox/list_events polls during 3s idle window, got {:?}",
        st.calls.lock().unwrap()
    );

    // Self-emitted bookkeeping system events (escurel:run / escurel:runner-status) must not wake polls.
    let before_sys_frames = boot_state["frames_received"].as_u64().unwrap();
    let before_inbox_req = boot_state["inbox"]["requested"].as_u64().unwrap();
    let before_review_req = boot_state["review"]["requested"].as_u64().unwrap();
    let before_control_req = boot_state["control"]["requested"].as_u64().unwrap();
    let sub_id = st.sub_id();
    st.send_ws(WsControl::Send(json!({
        "type": "event",
        "subscription_id": sub_id,
        "event": {
            "event_id": "SYS-RUN-1",
            "kind": "system",
            "label_skill": "escurel:run",
            "title": "run-started"
        }
    })));
    st.send_ws(WsControl::Send(json!({
        "type": "event",
        "subscription_id": sub_id,
        "event": {
            "event_id": "SYS-STATUS-1",
            "kind": "system",
            "label_skill": "escurel:runner-status",
            "title": "heartbeat"
        }
    })));
    let after_sys = wait_for_ws_state(
        &http,
        &listen,
        Duration::from_secs(5),
        "bookkeeping frames received",
        |s| s["frames_received"].as_u64().unwrap_or(0) >= before_sys_frames + 2,
    )
    .await;
    assert_eq!(after_sys["inbox"]["requested"], before_inbox_req);
    assert_eq!(after_sys["review"]["requested"], before_review_req);
    assert_eq!(after_sys["control"]["requested"], before_control_req);
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(
        st.count_any_poll(),
        0,
        "system run/status frames must not trigger inbox/tail polls: {:?}",
        st.calls.lock().unwrap()
    );

    // (a) A pushed inbox event wakes poll_loop and triggers list_inbox in < 500ms.
    st.clear_calls();
    st.send_ws(WsControl::Send(json!({
        "type": "event",
        "subscription_id": sub_id,
        "event": {
            "event_id": "INBOX-1",
            "kind": "user",
            "label_skill": "note",
            "status": "inbox",
            "title": "hello push",
            "body": "wake up"
        }
    })));
    let inbox_latency = st
        .wait_for_tool("list_inbox", None, 1, Duration::from_millis(500))
        .await;
    assert!(
        inbox_latency < Duration::from_millis(500),
        "inbox wake took {inbox_latency:?}"
    );
    let after_inbox = wait_for_ws_state(
        &http,
        &listen,
        Duration::from_secs(5),
        "inbox wake quiesced",
        |s| {
            s["inbox"]["completed"].as_u64().unwrap_or(0) > before_inbox_req
                && s["quiesced"] == true
        },
    )
    .await;
    assert_eq!(
        after_inbox["review"]["requested"], before_review_req,
        "user inbox frame should not wake promotion_tail_loop"
    );
    assert_eq!(
        after_inbox["control"]["requested"], before_control_req,
        "user inbox frame should not wake control_tail_loop"
    );
    assert_eq!(
        st.count_tool("list_events", Some("escurel:review")),
        0,
        "user inbox frame should not wake promotion_tail_loop"
    );
    assert_eq!(
        st.count_tool("list_events", Some("escurel:run-control")),
        0,
        "user inbox frame should not wake control_tail_loop"
    );

    // (b) A pushed escurel:review frame wakes promotion_tail_loop in < 500ms.
    st.clear_calls();
    st.send_ws(WsControl::Send(json!({
        "type": "event",
        "subscription_id": sub_id,
        "event": {
            "event_id": "REV-1",
            "kind": "system",
            "label_skill": "escurel:review",
            "title": "draft-promoted"
        }
    })));
    let review_latency = st
        .wait_for_tool(
            "list_events",
            Some("escurel:review"),
            1,
            Duration::from_millis(500),
        )
        .await;
    assert!(
        review_latency < Duration::from_millis(500),
        "review wake took {review_latency:?}"
    );
    wait_for_ws_state(
        &http,
        &listen,
        Duration::from_secs(5),
        "review wake quiesced",
        |s| {
            s["review"]["completed"].as_u64().unwrap_or(0) > before_review_req
                && s["quiesced"] == true
        },
    )
    .await;

    // (c) A pushed escurel:run-control frame wakes control_tail_loop in < 500ms.
    st.clear_calls();
    st.send_ws(WsControl::Send(json!({
        "type": "event",
        "subscription_id": sub_id,
        "event": {
            "event_id": "CTL-1",
            "kind": "system",
            "label_skill": "escurel:run-control",
            "title": "cancel"
        }
    })));
    let control_latency = st
        .wait_for_tool(
            "list_events",
            Some("escurel:run-control"),
            1,
            Duration::from_millis(500),
        )
        .await;
    assert!(
        control_latency < Duration::from_millis(500),
        "control wake took {control_latency:?}"
    );
    let pre_burst = wait_for_ws_state(
        &http,
        &listen,
        Duration::from_secs(5),
        "control wake quiesced",
        |s| {
            s["control"]["completed"].as_u64().unwrap_or(0) > before_control_req
                && s["quiesced"] == true
        },
    )
    .await;

    // Burst coalescing: 20 rapid frames do not spin 20 polls.
    let pre_burst_inbox_req = pre_burst["inbox"]["requested"].as_u64().unwrap();
    st.clear_calls();
    for i in 0..20 {
        st.send_ws(WsControl::Send(json!({
            "type": "event",
            "subscription_id": sub_id,
            "event": {
                "event_id": format!("BURST-{i}"),
                "kind": "user",
                "label_skill": "note",
                "status": "inbox"
            }
        })));
    }
    wait_for_ws_state(
        &http,
        &listen,
        Duration::from_secs(5),
        "all 20 burst frames processed and quiesced",
        |s| {
            s["inbox"]["requested"].as_u64().unwrap_or(0) >= pre_burst_inbox_req + 20
                && s["quiesced"] == true
        },
    )
    .await;
    let burst_polls = st.count_tool("list_inbox", None);
    assert!(
        (1..=6).contains(&burst_polls),
        "expected coalesced burst polls in 1..=6, got {burst_polls}"
    );

    // (e) WS drop -> backoff -> reconnect -> catch-up wakes all 3 loops.
    st.clear_calls();
    let drop_at = Instant::now();
    st.send_ws(WsControl::Drop);
    st.wait_for_ws_connects(2, Duration::from_secs(5)).await;
    assert!(
        drop_at.elapsed() >= Duration::from_millis(400),
        "expected backoff before WS reconnect, elapsed={:?}",
        drop_at.elapsed()
    );
    wait_for_ws_state(
        &http,
        &listen,
        Duration::from_secs(5),
        "reconnect WS subscribe and post-ack catch-up quiesced",
        |s| {
            s["subscribed"] == true
                && s["ack_count"].as_u64().unwrap_or(0) >= 2
                && s["quiesced"] == true
        },
    )
    .await;
    assert!(
        st.count_tool("list_inbox", None) >= 1,
        "expected post-reconnect list_inbox catch-up poll: {:?}",
        st.calls.lock().unwrap()
    );
    assert!(
        st.count_tool("list_events", Some("escurel:review")) >= 1,
        "expected post-reconnect review catch-up poll: {:?}",
        st.calls.lock().unwrap()
    );
    assert!(
        st.count_tool("list_events", Some("escurel:run-control")) >= 1,
        "expected post-reconnect control catch-up poll: {:?}",
        st.calls.lock().unwrap()
    );

    // Graceful shutdown (SIGTERM) terminates promptly even with poll_interval = 30s.
    #[cfg(unix)]
    {
        let pid = child.0.id();
        let term_at = Instant::now();
        let kill = Command::new("kill")
            .arg("-TERM")
            .arg(pid.to_string())
            .status()
            .expect("kill -TERM");
        assert!(kill.success());
        let deadline = Instant::now() + Duration::from_secs(5);
        let status = loop {
            if let Some(status) = child.0.try_wait().expect("try_wait") {
                break status;
            }
            assert!(
                Instant::now() < deadline,
                "runner hung on SIGTERM with 30s poll_interval"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        };
        assert!(
            status.success(),
            "runner must exit 0 on SIGTERM, got {status:?} after {:?}",
            term_at.elapsed()
        );
    }

    gw_task.abort();
}

#[tokio::test]
async fn real_gateway_ws_push_wakes_runner_with_30s_poll_interval() {
    let gw = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: Some(FixtureBuilder::new().tenant("acme").done()),
        ..Default::default()
    })
    .await;
    let admin = gw.mint_token("acme", Role::Admin);
    let listen = format!("127.0.0.1:{}", free_port());
    let ledger_dir = escurel_test_support::private_tempdir().expect("tempdir");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_escurel-runner"));
    cmd.env("ESCUREL_RUNNER_LISTEN", &listen)
        .env("ESCUREL_RUNNER_GATEWAY_URL", gw.base_url())
        .env("ESCUREL_RUNNER_TENANT", "acme")
        .env("ESCUREL_RUNNER_TOKEN", &admin)
        .env("ESCUREL_RUNNER_HARNESS", "echo")
        .env(
            "ESCUREL_RUNNER_LEDGER_PATH",
            ledger_dir.path().join("ledger.sqlite"),
        )
        .env("ESCUREL_RUNNER_POLL_INTERVAL", "30s");
    let _runner = ChildGuard(cmd.spawn().expect("spawn escurel-runner"));

    // Wait until the runner's WS subscriber has received `event_subscribe_ack`
    // from the real gateway and all post-ack catch-up ticks have quiesced
    // (eliminates fixed 500ms sleep before `capture_event`).
    let http = reqwest::Client::new();
    wait_for_ws_state(
        &http,
        &listen,
        Duration::from_secs(15),
        "real gateway WS subscribed and post-ack catch-up quiesced",
        |s| {
            s["subscribed"] == true
                && s["ack_count"].as_u64().unwrap_or(0) >= 1
                && s["quiesced"] == true
        },
    )
    .await;

    let captured = crate::support::call(
        &gw,
        &admin,
        "capture_event",
        json!({
            "source": "manual",
            "mime": "text/plain",
            "label_skill": "note",
            "title": "push me fast",
            "body": "should wake in < 2s despite 30s poll"
        }),
    )
    .await;
    let event_id = captured["event_id"].as_str().unwrap().to_owned();

    let started = Instant::now();
    let seen_url = format!("http://{listen}/debug/seen");
    let deadline = started + Duration::from_secs(5);
    loop {
        if let Ok(resp) = http.get(&seen_url).send().await
            && resp.status().is_success()
        {
            let body: Value = resp.json().await.unwrap_or(json!({}));
            let seen = body["event_ids"]
                .as_array()
                .is_some_and(|a| a.iter().any(|v| v.as_str() == Some(event_id.as_str())));
            if seen {
                break;
            }
        }
        assert!(
            Instant::now() < deadline,
            "runner with 30s poll_interval did not wake via WS push for {event_id} within 5s"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    gw.shutdown().await;
}
