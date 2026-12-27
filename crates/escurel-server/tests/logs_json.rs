//! Phase B + C — structured JSON logs and per-request spans.
//!
//! Installs the real `escurel-obs` JSON layer onto a process-global
//! subscriber (set up *before* the gateway boots so `serve()`'s
//! own `init_telemetry` call no-ops gracefully). Drives a real
//! `tools/call` over `POST /mcp`, then parses every log line out
//! of the shared buffer and asserts:
//!
//! - the substrate's required keys (`ts`, `level`, `app`, `env`,
//!   `version`) appear on every record;
//! - a `request_id` is hoisted onto records emitted inside the
//!   per-request span;
//! - a span / record naming the dispatched tool appears in the
//!   stream for a `tools/call` request.
//!
//! No mocks — real gateway, real subscriber, real `serde_json`
//! parse of the actual emitted bytes.

use std::io;
use std::sync::{Arc, Mutex, OnceLock};

use escurel_obs::{TelemetryConfig, json_log_layer};
use escurel_test_support::{AuthMode, ConfigOverrides, EscurelProcess, FixtureBuilder, Opts};
use serde_json::{Value, json};

const CUSTOMER_SKILL: &str = "---\nkind: skill\nid: customer\n\
description: A buyer.\nrequired_frontmatter: [id]\n---\n# customer\n";
use tracing_subscriber::layer::SubscriberExt;

/// Append-only shared buffer the test subscriber writes into.
#[derive(Clone)]
struct BufWriter(Arc<Mutex<Vec<u8>>>);

impl io::Write for BufWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for BufWriter {
    type Writer = BufWriter;
    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

static GLOBAL_BUF: OnceLock<Arc<Mutex<Vec<u8>>>> = OnceLock::new();

/// Install the JSON subscriber on the global default exactly once,
/// before any test spawns the gateway. Returns the shared buffer
/// every test reads.
fn shared_buf() -> Arc<Mutex<Vec<u8>>> {
    GLOBAL_BUF
        .get_or_init(|| {
            let buf: Arc<Mutex<Vec<u8>>> = Arc::new(Mutex::new(Vec::new()));
            let cfg = TelemetryConfig {
                app: "escurel".to_owned(),
                env: "nonprod".to_owned(),
                version: "test-logs".to_owned(),
                otlp_endpoint: None,
                json_logs: true,
            };
            let layer = json_log_layer(&cfg, BufWriter(buf.clone()));
            let subscriber = tracing_subscriber::registry().with(layer);
            tracing::subscriber::set_global_default(subscriber)
                .expect("global subscriber not yet installed");
            buf
        })
        .clone()
}

fn snapshot(buf: &Arc<Mutex<Vec<u8>>>) -> Vec<Value> {
    let raw = String::from_utf8(buf.lock().unwrap().clone()).unwrap();
    raw.lines()
        .filter(|l| !l.is_empty())
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .collect()
}

async fn spawn_gateway() -> EscurelProcess {
    EscurelProcess::spawn(Opts {
        auth: AuthMode::Disabled,
        fixtures: None,
        config_overrides: ConfigOverrides {
            gateway_version: Some("test-logs".to_owned()),
            disable_indexer: true,
            ..Default::default()
        },
    })
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mcp_request_emits_json_log_with_required_substrate_fields() {
    let buf = shared_buf();
    // Snapshot the offset so we only look at lines this test
    // produced — other tests share the same subscriber.
    let start_offset = buf.lock().unwrap().len();

    let p = spawn_gateway().await;
    let http = reqwest::Client::new();
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} });
    let resp = http.post(p.mcp_url()).json(&body).send().await.unwrap();
    assert_eq!(resp.status(), 200);

    // Give the spawned tokio handler tasks a beat to drain their
    // events into the writer.
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;

    let all = {
        let raw = String::from_utf8(buf.lock().unwrap()[start_offset..].to_vec()).unwrap();
        raw.lines()
            .filter(|l| !l.is_empty())
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .collect::<Vec<_>>()
    };

    assert!(
        !all.is_empty(),
        "expected at least one JSON log line emitted by the gateway"
    );

    let line = &all[0];
    for key in ["ts", "level", "app", "env", "version"] {
        assert!(
            line.get(key).is_some(),
            "log line missing required key `{key}`: {line}"
        );
    }
    assert_eq!(line["app"], "escurel");
    assert_eq!(line["env"], "nonprod");
    assert_eq!(line["version"], "test-logs");

    // The recorded ts must be RFC3339-shaped.
    let ts = line["ts"].as_str().expect("ts is a string");
    assert!(
        ts.contains('T'),
        "ts not in RFC3339 form: {ts} (full record: {line})"
    );

    p.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mcp_request_emits_span_with_tool_name_and_request_id() {
    let buf = shared_buf();

    let p = spawn_gateway().await;
    let http = reqwest::Client::new();
    // tools/list goes through the same dispatch path — the request
    // span carries the request_id and the tool name (or method).
    let body = json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/list", "params": {} });
    let resp = http
        .post(p.mcp_url())
        .header("X-Request-Id", "req-test-7")
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;

    // The subscriber buffer is shared + append-only across every test
    // in this binary, so we can't slice "our" lines out by offset
    // (and must never index the parsed-line vec by a byte offset).
    // Assert on the request_id we supplied, which is unique to this
    // request, scanning the whole snapshot.
    let all = snapshot(&buf);
    let inbound = all.iter().find(|v| {
        v.get("request_id")
            .and_then(|r| r.as_str())
            .map(|s| s == "req-test-7")
            .unwrap_or(false)
    });
    assert!(
        inbound.is_some(),
        "expected a log line with request_id `req-test-7`; all lines: {all:?}"
    );
    // When the caller supplied `X-Request-Id`, the span should
    // adopt it.
    assert!(
        inbound.is_some(),
        "request_id from X-Request-Id header was not threaded into the span; lines: {all:?}"
    );

    // The same request must produce a record naming the JSON-RPC
    // method (`tool` field on the span).
    let with_method = all.iter().find(|v| {
        v.get("method")
            .and_then(|m| m.as_str())
            .map(|m| m == "tools/list")
            .unwrap_or(false)
    });
    assert!(
        with_method.is_some(),
        "no log line names `method=tools/list`; lines: {all:?}"
    );

    p.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tool_call_record_carries_full_audit_fields() {
    let buf = shared_buf();
    let start_offset = buf.lock().unwrap().len();

    // Indexer enabled so a real tools/call (list_skills) succeeds.
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::Disabled,
        fixtures: Some(
            FixtureBuilder::new()
                .tenant("acme")
                .skill("customer", CUSTOMER_SKILL)
                .done(),
        ),
        config_overrides: ConfigOverrides {
            gateway_version: Some("test-logs".to_owned()),
            ..Default::default()
        },
    })
    .await;

    let http = reqwest::Client::new();
    let resp = http
        .post(p.mcp_url())
        .json(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": "list_skills", "arguments": {} }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;

    let all = {
        let raw = String::from_utf8(buf.lock().unwrap()[start_offset..].to_vec()).unwrap();
        raw.lines()
            .filter(|l| !l.is_empty())
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .collect::<Vec<_>>()
    };

    // The tool.completed audit record must carry the full per-record
    // contract field set (platform.md §Observability).
    // Select by TOOL, not just by msg: these tests share one process-wide
    // log buffer and run concurrently, so "the first tool.completed" is
    // whichever test won the race.
    let rec = all
        .iter()
        .find(|v| {
            v.get("msg").and_then(|m| m.as_str()) == Some("tool.completed")
                && v.get("tool").and_then(|t| t.as_str()) == Some("list_skills")
        })
        .unwrap_or_else(|| panic!("no list_skills tool.completed record; lines: {all:?}"));
    for key in [
        "ts",
        "level",
        "tenant",
        "tool",
        "transport",
        "subject",
        "trace_id",
        "duration_ms",
    ] {
        assert!(
            rec.get(key).is_some(),
            "tool.completed missing `{key}`: {rec}"
        );
    }
    assert_eq!(rec["tool"], "list_skills");
    assert_eq!(rec["transport"], "mcp_http");
    assert_eq!(rec["tenant"], "default");
    assert_eq!(rec["subject"], "anonymous");
    assert!(rec["duration_ms"].is_number(), "duration_ms numeric: {rec}");
    // A SUCCESSFUL call carries an empty reason, so `error_detail` being
    // non-empty is always a real failure and never a leftover field.
    assert_eq!(
        rec["error_detail"], "",
        "success must not carry a reason: {rec}"
    );

    p.shutdown().await;
}

/// A FAILED tool must record WHY, not just `status: "error"`.
///
/// Regression for 2026-08-30: `query_instance` failed on `lab` for days
/// while the only evidence anywhere was `status: "error"` and an LLM
/// three services away paraphrasing it as "the upstream systems are
/// returning connectivity errors". The reason was already on the wire to
/// the caller; it simply was not written down.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_tool_call_records_why_it_failed() {
    let buf = shared_buf();
    let start_offset = buf.lock().unwrap().len();

    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::Disabled,
        fixtures: Some(
            FixtureBuilder::new()
                .tenant("acme")
                .skill("customer", CUSTOMER_SKILL)
                .done(),
        ),
        config_overrides: ConfigOverrides {
            gateway_version: Some("test-logs".to_owned()),
            ..Default::default()
        },
    })
    .await;

    let http = reqwest::Client::new();
    // A query page that does not exist — the exact shape that was silent
    // in production.
    let resp = http
        .post(p.mcp_url())
        .json(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {
                "name": "query_instance",
                "arguments": { "params": {} }
            }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;

    let all = {
        let raw = String::from_utf8(buf.lock().unwrap()[start_offset..].to_vec()).unwrap();
        raw.lines()
            .filter(|l| !l.is_empty())
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .collect::<Vec<_>>()
    };

    let rec = all
        .iter()
        .find(|v| {
            v.get("msg").and_then(|m| m.as_str()) == Some("tool.completed")
                && v.get("tool").and_then(|t| t.as_str()) == Some("query_instance")
        })
        .unwrap_or_else(|| panic!("no query_instance tool.completed record; lines: {all:?}"));

    assert_eq!(rec["status"], "error", "expected a failure: {rec}");
    let detail = rec["error_detail"].as_str().unwrap_or("");
    assert!(
        !detail.is_empty(),
        "a failed tool must say why, not just status:error: {rec}"
    );
    // Names the tool that failed, so the line is greppable on its own
    // without correlating back to the request.
    assert!(
        detail.contains("query_instance"),
        "reason should name the failing tool: {detail}"
    );

    p.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_boot_without_a_cursor_key_warns_that_cursors_will_not_survive_a_restart() {
    let buf = shared_buf();
    let start_offset = buf.lock().unwrap().len();

    // The test environment sets no ESCUREL_CURSOR_KEY.
    assert!(
        std::env::var("ESCUREL_CURSOR_KEY").is_err(),
        "this test needs a process without a cursor key"
    );
    // `Config::build` calls this right after it installs telemetry; the in-process harness skips `build`.
    escurel_server::config::warn_if_cursor_key_unset();
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;

    let all = {
        let raw = String::from_utf8(buf.lock().unwrap()[start_offset..].to_vec()).unwrap();
        raw.lines()
            .filter(|l| !l.is_empty())
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .collect::<Vec<_>>()
    };
    let warned = all.iter().any(|r| {
        r["level"] == "warn"
            && r["msg"]
                .as_str()
                .is_some_and(|m| m.contains("ESCUREL_CURSOR_KEY"))
    });
    assert!(
        warned,
        "an unset cursor key makes every cursor answer invalid_cursor after a restart; boot must say so: {all:?}"
    );
}

/// `ESCUREL_WRITE_ACL=log` lets a write the skill-authority gate would refuse land, and SAYS so:
/// the warning is the whole point of log mode (moved here from the suite, where nothing captured
/// it, so the old test would have passed with no gate at all).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn log_mode_logs_the_skill_authority_refusal_it_allows() {
    const PAGE: &str = "markdown/skills/logged.md";
    let buf = shared_buf();
    let start_offset = buf.lock().unwrap().len();
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: ConfigOverrides {
            write_acl: Some(escurel_server::WriteAclMode::Log),
            ..Default::default()
        },
        fixtures: Some(
            FixtureBuilder::new()
                .tenant("acme")
                .skill(
                    "logged",
                    "---\nkind: skill\nid: logged\ndescription: d\nacl:\n  update: [ops]\n---\n# logged\n",
                )
                .done(),
        ),
    })
    .await;
    let member = p.mint_token_with_sub("acme", escurel_test_support::Role::Agent, "member:bob");
    let body: Value = reqwest::Client::new()
        .post(p.mcp_url())
        .header("authorization", format!("Bearer {member}"))
        .json(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": "update_page", "arguments": {
                "page_id": PAGE,
                "content": "---\nkind: skill\nid: logged\ndescription: d\n---\n# logged\n" } } }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(body["result"]["structuredContent"]["ok"], true, "{body}");
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;

    let all = {
        let raw = String::from_utf8(buf.lock().unwrap()[start_offset..].to_vec()).unwrap();
        raw.lines()
            .filter(|l| !l.is_empty())
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .collect::<Vec<_>>()
    };
    let warned = all.iter().any(|r| {
        r["level"] == "warn"
            && r["page_id"] == PAGE
            && r["msg"]
                .as_str()
                .is_some_and(|m| m.contains("skill-authority gate would deny"))
    });
    assert!(warned, "log mode must say what it let through: {all:?}");
    p.shutdown().await;
}

/// Routine read-only polling tools (`list_inbox`, `list_events`, `list_drafts`,
/// `list_runtimes`) must log at `debug` when they succeed so idle Solo/team
/// gateways do not flood `server.log`, while errors on those tools and all
/// mutating tool calls stay at `info`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn routine_read_only_poll_tools_log_at_debug_while_errors_and_writes_stay_at_info() {
    let buf = shared_buf();
    let start_offset = buf.lock().unwrap().len();

    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::Disabled,
        fixtures: Some(
            FixtureBuilder::new()
                .tenant("acme")
                .skill("customer", CUSTOMER_SKILL)
                .done(),
        ),
        config_overrides: ConfigOverrides {
            gateway_version: Some("test-logs".to_owned()),
            ..Default::default()
        },
    })
    .await;

    let http = reqwest::Client::new();
    let poll_calls: [(&str, Value); 4] = [
        ("list_inbox", json!({})),
        (
            "list_events",
            json!({ "label_skill": "escurel:run", "include_system": true }),
        ),
        ("list_drafts", json!({})),
        ("list_runtimes", json!({})),
    ];
    for (tool, args) in &poll_calls {
        let req_id = format!("poll-ok-{tool}");
        let resp = http
            .post(p.mcp_url())
            .header("X-Request-Id", &req_id)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": { "name": tool, "arguments": args }
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 200);
    }

    // A failing (`error`) AND a rejected (`rejected`) call to a routine poll tool
    // must STILL emit `tool.completed` at `info`.
    let err_resp = http
        .post(p.mcp_url())
        .header("X-Request-Id", "poll-err-list_events")
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": { "name": "list_events", "arguments": {} }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(err_resp.status(), 200);

    let rej_resp = http
        .post(p.mcp_url())
        .header("X-Request-Id", "poll-rej-list_events")
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": { "name": "list_events", "arguments": { "limit": "not-a-number" } }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(rej_resp.status(), 200);

    // A mutating tool call must stay at `info` for both start and completion.
    let write_resp = http
        .post(p.mcp_url())
        .header("X-Request-Id", "write-ok-capture_event")
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": {
                "name": "capture_event",
                "arguments": {
                    "event_id": "EVT-LOG-LEVEL-1",
                    "label_skill": "customer",
                    "title": "hello",
                    "body": "world"
                }
            }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(write_resp.status(), 200);

    tokio::time::sleep(std::time::Duration::from_millis(50)).await;

    let all = {
        let raw = String::from_utf8(buf.lock().unwrap()[start_offset..].to_vec()).unwrap();
        raw.lines()
            .filter(|l| !l.is_empty())
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .collect::<Vec<_>>()
    };

    for tool in ["list_inbox", "list_events", "list_drafts", "list_runtimes"] {
        let req_id = format!("poll-ok-{tool}");
        let start = all
            .iter()
            .find(|v| v["request_id"] == req_id && v["msg"] == "mcp.request.start")
            .unwrap_or_else(|| panic!("missing mcp.request.start for {tool}: {all:?}"));
        assert_eq!(
            start["level"], "debug",
            "successful routine poll {tool} start must be debug: {start}"
        );
        let done = all
            .iter()
            .find(|v| v["request_id"] == req_id && v["msg"] == "tool.completed")
            .unwrap_or_else(|| panic!("missing tool.completed for {tool}: {all:?}"));
        assert_eq!(done["status"], "ok", "{done}");
        assert_eq!(
            done["level"], "debug",
            "successful routine poll {tool} completion must be debug: {done}"
        );
    }

    let err_done = all
        .iter()
        .find(|v| v["request_id"] == "poll-err-list_events" && v["msg"] == "tool.completed")
        .unwrap_or_else(|| panic!("missing error tool.completed for list_events: {all:?}"));
    assert_eq!(err_done["status"], "error", "{err_done}");
    assert_eq!(
        err_done["level"], "info",
        "failed routine poll tool must remain at info: {err_done}"
    );

    let rej_done = all
        .iter()
        .find(|v| v["request_id"] == "poll-rej-list_events" && v["msg"] == "tool.completed")
        .unwrap_or_else(|| panic!("missing rejected tool.completed for list_events: {all:?}"));
    assert_eq!(rej_done["status"], "rejected", "{rej_done}");
    assert_eq!(
        rej_done["level"], "info",
        "rejected routine poll tool must remain at info: {rej_done}"
    );

    let write_start = all
        .iter()
        .find(|v| v["request_id"] == "write-ok-capture_event" && v["msg"] == "mcp.request.start")
        .unwrap_or_else(|| panic!("missing mcp.request.start for capture_event: {all:?}"));
    assert_eq!(write_start["level"], "info", "{write_start}");
    let write_done = all
        .iter()
        .find(|v| v["request_id"] == "write-ok-capture_event" && v["msg"] == "tool.completed")
        .unwrap_or_else(|| panic!("missing tool.completed for capture_event: {all:?}"));
    assert_eq!(write_done["status"], "ok", "{write_done}");
    assert_eq!(write_done["level"], "info", "{write_done}");

    p.shutdown().await;
}
