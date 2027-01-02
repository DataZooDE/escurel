//! Wave 3A MCP & Link-Adapter contract tests and realistic E2E suite:
//! - P1-17: `list_lineage` with `include: ["tool_calls"]` keeps all node types + tool call summaries
//! - P1-18: `escurel-link-adapter` forwards `X-Escurel-Profile` and `?profile=` to real `escurel-server`
//! - P1-19: `resolve`, `claim_event`, `renew_claim` conform strictly to `outputSchema` + `renewed` key
//! - P2-24: `list_inbox` cursor docs, total `summary.inbox_count`, non-repeated paged `drafts`
//! - P2-25: `ToolProfile::Personal` includes `export_page` + key param docs + `ingest_upload` error codes
//! - P2-26: Single-source-of-truth read-only classification (`schema.rs` == `policy.rs`) + `openWorldHint`
//! - P2-30 & DELETE `/w/{ws}/mcp`: real session eviction & cross-subject `ingest.part`/`ingest.abort` 403

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use assert_cmd::cargo::CommandCargoExt as _;
use async_trait::async_trait;
use datazoo_link_core::{
    CoreSigner, Frame, FrameType, LocalSigner, b64std_decode, ec_generate, sha256_hex,
};
use datazoo_link_node::{
    DispatchContext, FrameSender, LoopbackDispatcher, OutboundItem, TrustDecision,
};
use escurel_link_adapter::{
    ChunkedIngestService, EscurelLinkDispatcher, EventHintSource, InMemoryAuditSink,
    InMemoryIngestStore, IngestBeginRequest, McpBackend, McpForwardRequest, McpForwardResponse,
    SseHint, default_read_only_tools,
};
use escurel_server::EventAclMode;
use escurel_test_support::{AuthMode, ConfigOverrides, EscurelProcess, FixtureBuilder, Opts, Role};
use serde_json::{Value, json};
use tokio::sync::{Semaphore, mpsc};

const TENANT: &str = "w3a-contracts";
const NOTE_SKILL: &str = "---\nkind: skill\nid: note\ndescription: A note.\n\
    owner_field: owner_subject\n\
    acl:\n  read: [owner]\n  create: [public]\n  update: [owner]\n---\n# note\n";
const ALICE_NOTE: &str = "---\nkind: instance\nskill: note\nid: alice-1\n\
    owner_subject: \"alice\"\n---\n# Alice Note\n";
const ALICE_PAGE: &str = "markdown/instances/note/alice-1.md";

async fn post_rpc(url: &str, token: Option<&str>, body: Value) -> Value {
    let mut req = reqwest::Client::new().post(url);
    if let Some(t) = token {
        req = req.header("authorization", format!("Bearer {t}"));
    }
    req.json(&body)
        .send()
        .await
        .expect("POST /mcp")
        .json()
        .await
        .expect("decode JSON-RPC")
}

async fn call(p: &EscurelProcess, token: &str, name: &str, args: Value) -> Value {
    let body = post_rpc(
        &p.mcp_url(),
        Some(token),
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": name, "arguments": args }
        }),
    )
    .await;
    assert!(body.get("error").is_none(), "{name} error: {body}");
    body["result"]["structuredContent"].clone()
}

/// Strict JSON Schema type validator for MCP `outputSchema` top-level `properties`.
fn assert_conforms_to_output_schema(tool_name: &str, output_schema: &Value, actual: &Value) {
    assert_eq!(
        output_schema["type"], "object",
        "{tool_name}: outputSchema must be object"
    );
    let actual_obj = actual
        .as_object()
        .unwrap_or_else(|| panic!("{tool_name}: output must be JSON object, got {actual}"));
    let props = output_schema["properties"]
        .as_object()
        .unwrap_or_else(|| panic!("{tool_name}: outputSchema.properties missing"));

    if let Some(req) = output_schema.get("required").and_then(Value::as_array) {
        for key in req.iter().filter_map(Value::as_str) {
            assert!(
                actual_obj.contains_key(key),
                "{tool_name}: missing required property `{key}` in {actual}"
            );
        }
    }

    for (key, val) in actual_obj {
        let Some(prop_schema) = props.get(key) else {
            assert_ne!(
                output_schema.get("additionalProperties"),
                Some(&json!(false)),
                "{tool_name}: unexpected property `{key}`"
            );
            continue;
        };
        let Some(declared_type) = prop_schema.get("type") else {
            continue;
        };
        let allowed_types: Vec<&str> = match declared_type {
            Value::String(s) => vec![s.as_str()],
            Value::Array(arr) => arr.iter().filter_map(Value::as_str).collect(),
            other => panic!("{tool_name}.{key}: invalid schema type {other}"),
        };
        let actual_type = match val {
            Value::Null => "null",
            Value::Bool(_) => "boolean",
            Value::Number(n) => {
                if n.is_i64() || n.is_u64() {
                    "integer"
                } else {
                    "number"
                }
            }
            Value::String(_) => "string",
            Value::Array(_) => "array",
            Value::Object(_) => "object",
        };
        let matches = allowed_types.contains(&actual_type)
            || (actual_type == "integer" && allowed_types.contains(&"number"));
        assert!(
            matches,
            "{tool_name}.{key}: value {val} has type `{actual_type}`, which violates outputSchema type {allowed_types:?} (full output: {actual})"
        );
    }
}

/// P1-17: `list_lineage` with `include: ["tool_calls"]` keeps all node types AND adds
/// `tool_call_summary` to each run node.
#[tokio::test]
async fn list_lineage_with_tool_calls_only_returns_all_nodes_and_summaries() {
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill("note", NOTE_SKILL)
                .instance("note", "alice-1", ALICE_NOTE)
                .done(),
        ),
        ..Default::default()
    })
    .await;

    let admin = p.mint_token(TENANT, Role::Admin);
    let root = "01W3AROOT00000000000000001";
    let run_id = "01W3ARUN000000000000000001";
    let run_tok = p.mint_token_for_run(TENANT, Role::Admin, "agent:note", run_id, root);

    call(
        &p,
        &admin,
        "capture_event",
        json!({
            "event_id": root,
            "source": "test",
            "mime": "text/plain",
            "label_skill": "note",
            "instance_page_id": ALICE_PAGE,
            "title": "Root event",
            "body": "hello"
        }),
    )
    .await;
    call(
        &p,
        &admin,
        "capture_event",
        json!({
            "event_id": format!("run:{run_id}:started"),
            "kind": "system",
            "source": "escurel-runner",
            "mime": "application/json",
            "label_skill": "escurel:run",
            "instance_page_id": ALICE_PAGE,
            "title": "run-started",
            "body": "{}",
            "provenance": { "runner": {
                "event_id": root, "root_event_id": root, "run_id": run_id,
                "depth": 0, "harness": "claude"
            }}
        }),
    )
    .await;
    // Execute two real run-scoped MCP tool calls + one draft so all 3 node kinds exist.
    call(&p, &run_tok, "list_skills", json!({})).await;
    call(
        &p,
        &run_tok,
        "resolve",
        json!({ "wikilink": "[[note::alice-1]]" }),
    )
    .await;
    let draft = call(
        &p,
        &run_tok,
        "create_draft",
        json!({
            "target_page_id": ALICE_PAGE,
            "event_id": root,
            "content": "---\nkind: instance\nskill: note\nid: alice-1\nowner_subject: \"alice\"\n---\n# Drafted\n"
        }),
    )
    .await;
    assert_eq!(draft["ok"], true, "create_draft failed: {draft}");
    call(
        &p,
        &admin,
        "capture_event",
        json!({
            "event_id": format!("run:{run_id}:finished"),
            "kind": "system",
            "source": "escurel-runner",
            "mime": "application/json",
            "label_skill": "escurel:run",
            "instance_page_id": ALICE_PAGE,
            "title": "run-finished",
            "body": json!({ "status": "processed", "summary": "done" }).to_string(),
            "provenance": { "runner": {
                "event_id": root, "root_event_id": root, "run_id": run_id, "depth": 0
            }}
        }),
    )
    .await;

    let tree = call(
        &p,
        &admin,
        "list_lineage",
        json!({ "root_event_id": root, "include": ["tool_calls"] }),
    )
    .await;
    let nodes = tree["nodes"].as_array().expect("nodes array");
    assert!(
        !nodes.is_empty(),
        "include: [\"tool_calls\"] must NOT drop lineage nodes: {tree}"
    );
    let kinds: BTreeSet<&str> = nodes.iter().filter_map(|n| n["type"].as_str()).collect();
    assert!(kinds.contains("event"), "missing event node: {tree}");
    assert!(kinds.contains("run"), "missing run node: {tree}");
    assert!(kinds.contains("draft"), "missing draft node: {tree}");

    let run_node = nodes
        .iter()
        .find(|n| n["id"] == run_id)
        .expect("run node present");
    assert_eq!(
        run_node["tool_call_summary"]["count"], 3,
        "run node must carry tool_call_summary: {run_node}"
    );
    assert!(run_node["tool_call_summary"]["duration_ms"].is_number());

    // Explicit node filter + tool_calls still restricts node types.
    let runs_only = call(
        &p,
        &admin,
        "list_lineage",
        json!({ "root_event_id": root, "include": ["runs", "tool_calls"] }),
    )
    .await;
    let run_types: Vec<&str> = runs_only["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|n| n["type"].as_str())
        .collect();
    assert_eq!(run_types, vec!["run"], "{runs_only}");
    assert_eq!(
        runs_only["nodes"][0]["tool_call_summary"]["count"], 3,
        "{runs_only}"
    );

    p.shutdown().await;
}

/// P1-19: `resolve`, `claim_event`, and `renew_claim` outputs validate strictly against their
/// advertised `tools/list` `outputSchema`, and `renew_claim` emits `"renewed": false` on processed events.
#[tokio::test]
async fn resolve_claim_event_and_renew_claim_strictly_conform_to_output_schema() {
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill("note", NOTE_SKILL)
                .instance("note", "alice-1", ALICE_NOTE)
                .done(),
        ),
        ..Default::default()
    })
    .await;
    let admin = p.mint_token(TENANT, Role::Admin);

    let list_resp = post_rpc(
        &p.mcp_url(),
        Some(&admin),
        json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
    )
    .await;
    let tools = list_resp["result"]["tools"].as_array().unwrap();
    let schema_of = |name: &str| -> Value {
        tools
            .iter()
            .find(|t| t["name"] == name)
            .unwrap_or_else(|| panic!("tool {name} missing"))["outputSchema"]
            .clone()
    };

    // 1. resolve (non-existent AND existent page)
    let resolve_schema = schema_of("resolve");
    let missing = call(
        &p,
        &admin,
        "resolve",
        json!({ "wikilink": "[[note::does-not-exist]]" }),
    )
    .await;
    assert_eq!(missing["exists"], false);
    assert!(missing["page"].is_null());
    assert_conforms_to_output_schema("resolve", &resolve_schema, &missing);

    let existing = call(
        &p,
        &admin,
        "resolve",
        json!({ "wikilink": "[[note::alice-1]]" }),
    )
    .await;
    assert_eq!(existing["exists"], true);
    assert!(existing["page"].is_object());
    assert_conforms_to_output_schema("resolve", &resolve_schema, &existing);

    // 2. claim_event & renew_claim (active AND processed event)
    let claim_schema = schema_of("claim_event");
    let renew_schema = schema_of("renew_claim");

    let ev = call(
        &p,
        &admin,
        "capture_event",
        json!({ "label_skill": "note", "source": "test", "mime": "text/plain", "title": "claim me" }),
    )
    .await;
    let eid = ev["event_id"].as_str().unwrap().to_owned();

    let claimed = call(
        &p,
        &admin,
        "claim_event",
        json!({ "event_id": eid, "holder_id": "r1" }),
    )
    .await;
    assert_eq!(claimed["claimed"], true);
    assert_conforms_to_output_schema("claim_event", &claim_schema, &claimed);

    let renewed = call(
        &p,
        &admin,
        "renew_claim",
        json!({ "event_id": eid, "holder_id": "r1" }),
    )
    .await;
    assert_eq!(renewed["renewed"], true);
    assert_conforms_to_output_schema("renew_claim", &renew_schema, &renewed);

    // Mark processed via assign_event, then test BOTH claim_event and renew_claim.
    call(
        &p,
        &admin,
        "assign_event",
        json!({ "event_id": eid, "instance_page_id": ALICE_PAGE }),
    )
    .await;

    let claim_proc = call(
        &p,
        &admin,
        "claim_event",
        json!({ "event_id": eid, "holder_id": "r1" }),
    )
    .await;
    assert_eq!(claim_proc["claimed"], false, "{claim_proc}");
    assert_eq!(claim_proc["processed"], true, "{claim_proc}");
    assert!(claim_proc["holder"].is_null());
    assert!(claim_proc["expires_at"].is_null());
    assert_conforms_to_output_schema("claim_event", &claim_schema, &claim_proc);

    let renew_proc = call(
        &p,
        &admin,
        "renew_claim",
        json!({ "event_id": eid, "holder_id": "r1" }),
    )
    .await;
    assert_eq!(
        renew_proc["renewed"], false,
        "renew_claim on processed event must emit `renewed: false`, got {renew_proc}"
    );
    assert!(
        renew_proc.get("claimed").is_none(),
        "renew_claim must not emit `claimed` key: {renew_proc}"
    );
    assert_eq!(renew_proc["processed"], true, "{renew_proc}");
    assert!(renew_proc["holder"].is_null());
    assert!(renew_proc["expires_at"].is_null());
    assert_conforms_to_output_schema("renew_claim", &renew_schema, &renew_proc);

    p.shutdown().await;
}

/// P2-24: `list_inbox` reports total matching open inbox count in `summary.inbox_count` (not
/// just page slice), omits full `drafts` on continuation pages (`cursor.is_some()`), and cursor
/// docs match wire behavior.
#[tokio::test]
async fn list_inbox_pagination_summary_counts_total_and_omits_repeated_drafts() {
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill("note", NOTE_SKILL)
                .instance("note", "alice-1", ALICE_NOTE)
                .done(),
        ),
        config_overrides: ConfigOverrides {
            event_acl: Some(EventAclMode::Enforce),
            ..Default::default()
        },
    })
    .await;

    let alice = p.mint_token_with_sub(TENANT, Role::Agent, "alice");
    let bob = p.mint_token_with_sub(TENANT, Role::Agent, "bob");

    for i in 1..=3 {
        call(
            &p,
            &alice,
            "capture_event",
            json!({
                "event_id": format!("alice-ev-{i}"),
                "source": "desktop",
                "mime": "text/plain",
                "label_skill": "note",
                "title": format!("Alice {i}"),
                "at": format!("2026-10-01T08:0{i}:00Z")
            }),
        )
        .await;
    }
    // Bob's private inbox event (newest) must NOT be counted in Alice's summary.inbox_count.
    call(
        &p,
        &bob,
        "capture_event",
        json!({
            "event_id": "bob-ev-1",
            "source": "desktop",
            "mime": "text/plain",
            "label_skill": "note",
            "title": "Bob private",
            "at": "2026-10-01T08:05:00Z"
        }),
    )
    .await;
    // One open draft for Alice.
    let d = call(
        &p,
        &alice,
        "create_draft",
        json!({
            "target_page_id": ALICE_PAGE,
            "content": "---\nkind: instance\nskill: note\nid: alice-1\nowner_subject: \"alice\"\n---\n# Alice Draft\n"
        }),
    )
    .await;
    assert_eq!(d["ok"], true, "{d}");

    // Even when ACL filters page 1 down to 0 events (Bob's newest row hidden), summary.inbox_count is STILL 3!
    let acl_short = call(
        &p,
        &alice,
        "list_inbox",
        json!({ "limit": 1, "include_summary": true }),
    )
    .await;
    assert_eq!(
        acl_short["events"].as_array().unwrap().len(),
        0,
        "{acl_short}"
    );
    assert_eq!(acl_short["has_more"], true, "{acl_short}");
    assert_eq!(acl_short["summary"]["inbox_count"], 3, "{acl_short}");
    assert_eq!(acl_short["summary"]["draft_count"], 1, "{acl_short}");
    assert_eq!(acl_short["summary"]["total_pending"], 4, "{acl_short}");

    // Page 1 FIFO (`oldest_first: true, limit: 1, include_drafts: true`): 1 event in slice,
    // drafts included, summary shows total = 3!
    let p1 = call(
        &p,
        &alice,
        "list_inbox",
        json!({ "limit": 1, "oldest_first": true, "include_drafts": true }),
    )
    .await;
    assert_eq!(p1["events"].as_array().unwrap().len(), 1, "{p1}");
    assert_eq!(p1["has_more"], true, "{p1}");
    assert_eq!(p1["drafts"].as_array().unwrap().len(), 1, "{p1}");
    assert_eq!(
        p1["summary"]["inbox_count"], 3,
        "summary.inbox_count must reflect total matching open inbox events (not page slice): {p1}"
    );
    assert_eq!(p1["summary"]["draft_count"], 1, "{p1}");
    assert_eq!(p1["summary"]["total_pending"], 4, "{p1}");

    // Page 2 (`cursor: Some(...)`, `include_drafts: true`): drafts omitted on continuation page,
    // summary still shows total = 3!
    let c1 = p1["next_cursor"].as_str().unwrap().to_owned();
    let p2 = call(
        &p,
        &alice,
        "list_inbox",
        json!({ "limit": 1, "oldest_first": true, "cursor": c1, "include_drafts": true }),
    )
    .await;
    assert_eq!(p2["events"].as_array().unwrap().len(), 1, "{p2}");
    assert_eq!(p2["has_more"], true, "{p2}");
    assert!(
        p2.get("drafts").is_none(),
        "continuation page must not repeat full drafts array: {p2}"
    );
    assert_eq!(p2["summary"]["inbox_count"], 3, "{p2}");
    assert_eq!(p2["summary"]["draft_count"], 1, "{p2}");
    assert_eq!(p2["summary"]["total_pending"], 4, "{p2}");

    // Cursor docs align with wire behavior (no bogus "null next_cursor" claim).
    let list_resp = post_rpc(
        &p.mcp_url(),
        Some(&alice),
        json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
    )
    .await;
    let tools = list_resp["result"]["tools"].as_array().unwrap();
    for tool_name in ["list_inbox", "list_events"] {
        let t = tools.iter().find(|t| t["name"] == tool_name).unwrap();
        let desc = t["description"].as_str().unwrap();
        assert!(
            !desc.contains("null `next_cursor`"),
            "{tool_name} description must not falsely claim null next_cursor: {desc}"
        );
        let nc_desc = t["outputSchema"]["properties"]["next_cursor"]["description"]
            .as_str()
            .unwrap();
        assert!(
            !nc_desc.contains("null = done"),
            "{tool_name} outputSchema.next_cursor must not claim `null = done`: {nc_desc}"
        );
    }

    p.shutdown().await;
}

/// P2-25: `ToolProfile::Personal` includes `export_page`, restores key parameter descriptions
/// while staying < 16 KB, and `tool_ingest_upload` emits structured machine error codes.
#[tokio::test]
async fn personal_profile_includes_export_page_and_restores_param_docs_and_ingest_error_codes() {
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill("note", NOTE_SKILL)
                .done(),
        ),
        ..Default::default()
    })
    .await;
    let admin = p.mint_token(TENANT, Role::Admin);

    let personal_resp = post_rpc(
        &format!("{}?profile=personal", p.mcp_url()),
        Some(&admin),
        json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
    )
    .await;
    let bytes = serde_json::to_vec(&personal_resp).unwrap().len();
    assert!(
        bytes < 16_384,
        "personal tools/list payload must stay < 16384 bytes, got {bytes}"
    );
    let tools = personal_resp["result"]["tools"].as_array().unwrap();
    let by_name: BTreeMap<String, Value> = tools
        .iter()
        .map(|t| (t["name"].as_str().unwrap().to_owned(), t.clone()))
        .collect();
    assert!(
        by_name.contains_key("export_page"),
        "ToolProfile::Personal must include export_page"
    );
    assert_eq!(by_name.len(), 19, "personal profile should expose 19 tools");

    for (tool, param) in [
        ("expand", "as_of"),
        ("expand", "scenario"),
        ("expand", "raw"),
        ("expand", "render_viz"),
        ("expand", "viz_summary"),
        ("expand", "viz_theme"),
        ("expand", "viz_width"),
        ("update_page", "content"),
        ("update_page", "branch"),
        ("capture_event", "title"),
        ("capture_event", "body"),
        ("capture_event", "mime"),
        ("capture_event", "instance_page_id"),
        ("list_instances", "order_by"),
        ("list_instances", "limit"),
        ("list_instances", "frontmatter_key"),
        ("list_instances", "frontmatter_value"),
        ("list_instances", "as_of"),
        ("list_instances", "scenario"),
        ("export_page", "page_id"),
        ("export_page", "format"),
    ] {
        let desc = by_name[tool]["inputSchema"]["properties"][param]["description"]
            .as_str()
            .unwrap_or("");
        assert!(
            !desc.is_empty(),
            "ToolProfile::Personal must retain description for `{tool}.{param}`"
        );
    }

    // `ingest_upload` with invalid base64 must emit a clean machine error code in `issues[0].code`
    // and preserve the human detail in `issues[0].message` (not `"file upload failed"`).
    let bad_b64 = call(
        &p,
        &admin,
        "ingest_upload",
        json!({
            "bytes_b64": "!!!not-valid-base64!!!",
            "content_type": "text/plain"
        }),
    )
    .await;
    assert_eq!(bad_b64["ok"], false, "{bad_b64}");
    let issue = &bad_b64["issues"][0];
    let code = issue["code"].as_str().unwrap();
    let msg = issue["message"].as_str().unwrap();
    assert_eq!(issue["http_status"], 400, "{bad_b64}");
    assert_eq!(
        code, "invalid_base64",
        "expected machine code, got {bad_b64}"
    );
    assert!(
        code.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'),
        "issue.code must be snake_case machine code, got `{code}`"
    );
    assert!(
        msg.contains("base64") && msg != "file upload failed",
        "issue.message must carry actual human explanation, got `{msg}`"
    );

    p.shutdown().await;
}

/// P2-26: Unified single-source-of-truth read-only classification (`schema.rs` == `policy.rs`)
/// and `openWorldHint: true` on all external/network tools.
#[tokio::test]
async fn read_only_and_open_world_annotations_match_adapter_policy() {
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::Disabled,
        ..Default::default()
    })
    .await;

    let list_resp = post_rpc(
        &p.mcp_url(),
        None,
        json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
    )
    .await;
    let tools = list_resp["result"]["tools"].as_array().unwrap();

    let schema_read_only: BTreeSet<String> = tools
        .iter()
        .filter(|t| t["annotations"]["readOnlyHint"] == true)
        .map(|t| t["name"].as_str().unwrap().to_owned())
        .collect();
    let adapter_read_only = default_read_only_tools();

    assert_eq!(
        schema_read_only, adapter_read_only,
        "schema.rs readOnlyHint:true set MUST match escurel-link-adapter default_read_only_tools()"
    );

    for expected_ro in ["whoami", "export_page", "tenant_list", "tenant_get"] {
        assert!(
            schema_read_only.contains(expected_ro),
            "`{expected_ro}` must have readOnlyHint: true"
        );
    }

    let open_world: BTreeSet<String> = tools
        .iter()
        .filter(|t| t["annotations"]["openWorldHint"] == true)
        .map(|t| t["name"].as_str().unwrap().to_owned())
        .collect();
    for expected_ow in [
        "list_instances",
        "expand",
        "resolve",
        "describe_endpoint",
        "validate_endpoints",
        "write_instance",
        "promote_draft",
        "create_remote_instance",
        "ingest_upload",
        "validate_bindings",
        "create_sql_instance",
        "attach_external",
    ] {
        assert!(
            open_world.contains(expected_ow),
            "`{expected_ow}` must have openWorldHint: true"
        );
    }

    p.shutdown().await;
}

struct LiveHttpMcpBackend {
    base_url: String,
    token: String,
    client: reqwest::Client,
}

#[async_trait]
impl McpBackend for LiveHttpMcpBackend {
    async fn forward(
        &self,
        req: McpForwardRequest,
        _authz: &TrustDecision,
    ) -> std::result::Result<McpForwardResponse, (u16, String)> {
        let url = format!("{}{}", self.base_url.trim_end_matches('/'), req.path);
        let mut builder = match req.method.as_str() {
            "POST" => self.client.post(&url).body(req.body),
            "DELETE" => self.client.delete(&url),
            _ => return Err((405, "EPL-AUTH-METHOD-DENIED".to_owned())),
        };
        builder = builder.header("authorization", format!("Bearer {}", self.token));
        for (k, v) in &req.headers {
            builder = builder.header(k.as_str(), v.as_str());
        }
        let resp = builder
            .send()
            .await
            .map_err(|e| (502, format!("forward error: {e}")))?;
        let status = resp.status().as_u16();
        let mut headers = BTreeMap::new();
        for (k, v) in resp.headers() {
            if let Ok(s) = v.to_str() {
                headers.insert(k.as_str().to_ascii_lowercase(), s.to_owned());
            }
        }
        let body = resp
            .bytes()
            .await
            .map_err(|e| (502, format!("body read error: {e}")))?
            .to_vec();
        Ok(McpForwardResponse {
            status,
            headers,
            body,
        })
    }
}

struct IdleHints;
#[async_trait]
impl EventHintSource for IdleHints {
    async fn subscribe(
        &self,
        _workspace: &str,
        _authz: &TrustDecision,
    ) -> std::result::Result<mpsc::Receiver<SseHint>, (u16, String)> {
        let (_tx, rx) = mpsc::channel(1);
        Ok(rx)
    }
}

fn spawn_local_escurel_server() -> (tempfile::TempDir, std::process::Child, String, String) {
    let root = tempfile::TempDir::new().unwrap();
    let data_dir = root.path().join("data");
    let token_path = root.path().join("token");
    let token_value = "w3a-e2e-local-token";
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
data_dir = "{}"
listen = "127.0.0.1:0"
default_workspace = "personal"

[embedding]
provider = "zero"

[workspaces.personal]
pack = "personal-kb"
"#,
            data_dir.display()
        ),
    )
    .unwrap();

    let mut child = Command::cargo_bin("escurel-server")
        .expect("locate escurel-server")
        .args(["--local", "--config", cfg_path.to_str().unwrap()])
        .env("ESCUREL_LOCAL_TOKEN_FILE", &token_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn escurel-server --local");

    let stdout = child.stdout.take().expect("stdout piped");
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    let addr = loop {
        line.clear();
        let n = reader.read_line(&mut line).expect("read stdout");
        assert!(n != 0, "escurel-server exited prematurely");
        if let Some(rest) = line.trim().strip_prefix("escurel-server listening http=") {
            break rest.to_owned();
        }
    };
    (
        root,
        child,
        format!("http://{addr}"),
        token_value.to_owned(),
    )
}

/// Realistic E2E DoD: Real `escurel-server --local` binary + real `EscurelLinkDispatcher`
/// forwarding `X-Escurel-Profile: personal`, `?profile=personal`, and empty-body
/// `DELETE /w/personal/mcp` (evicting a real `Mcp-Session-Id`!), plus enforcing cross-subject
/// `403` on `ingest.part` and `ingest.abort`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn e2e_link_adapter_forwards_profile_evicts_real_mcp_session_and_enforces_ingest_subject() {
    let (_root, mut child, base_url, token) = spawn_local_escurel_server();

    let node_sk = ec_generate();
    let signer: Arc<dyn CoreSigner> = Arc::new(LocalSigner::from_signing_key(node_sk).unwrap());
    let ingest = Arc::new(ChunkedIngestService::new(
        "node-e2e",
        signer,
        Arc::new(InMemoryIngestStore::new()),
    ));
    let backend = Arc::new(LiveHttpMcpBackend {
        base_url: base_url.clone(),
        token: token.clone(),
        client: reqwest::Client::new(),
    });
    let disp = EscurelLinkDispatcher::new(
        backend,
        Arc::new(IdleHints),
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
        cloud_exp_s: 4_000_000_000,
        deadline_ms: 0,
        cancelled: Arc::new(AtomicBool::new(false)),
        verified_res: "personal".to_owned(),
        credit: None,
    };

    // 1. Header `X-Escurel-Profile: personal` -> real escurel-server returns 19 personal tools.
    let list_body = br#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#.to_vec();
    let mut r_hdr = Frame::new(FrameType::Req);
    r_hdr.stream_id = 1;
    r_hdr.method = "POST".to_owned();
    r_hdr.path = "/w/personal/mcp".to_owned();
    r_hdr
        .headers
        .insert("content-type".to_owned(), "application/json".to_owned());
    r_hdr
        .headers
        .insert("X-Escurel-Profile".to_owned(), "personal".to_owned());
    disp.dispatch_mcp(
        1,
        alice.clone(),
        r_hdr,
        list_body.clone(),
        sender.clone(),
        ctx.clone(),
    )
    .await;
    let OutboundItem::Frame(f_hdr, _) = rx.recv().await.unwrap() else {
        panic!("expected response frame");
    };
    assert_eq!(f_hdr.http_status, 200);
    let hdr_json: Value =
        serde_json::from_slice(&b64std_decode(&f_hdr.payload_b64).unwrap()).unwrap();
    assert_eq!(
        hdr_json["result"]["tools"].as_array().unwrap().len(),
        19,
        "X-Escurel-Profile: personal must reach escurel-server"
    );

    // 2. Query `?profile=personal` -> real escurel-server returns 19 personal tools.
    let mut r_q = Frame::new(FrameType::Req);
    r_q.stream_id = 2;
    r_q.method = "POST".to_owned();
    r_q.path = "/w/personal/mcp?profile=personal".to_owned();
    r_q.headers
        .insert("content-type".to_owned(), "application/json".to_owned());
    disp.dispatch_mcp(
        2,
        alice.clone(),
        r_q,
        list_body,
        sender.clone(),
        ctx.clone(),
    )
    .await;
    let OutboundItem::Frame(f_q, _) = rx.recv().await.unwrap() else {
        panic!("expected response frame");
    };
    assert_eq!(f_q.http_status, 200);
    let q_json: Value = serde_json::from_slice(&b64std_decode(&f_q.payload_b64).unwrap()).unwrap();
    assert_eq!(
        q_json["result"]["tools"].as_array().unwrap().len(),
        19,
        "?profile=personal must reach escurel-server"
    );

    // 3. Initialize a real MCP session on escurel-server and capture Mcp-Session-Id.
    let init_body = br#"{"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"w3a-e2e","version":"1.0"}}}"#.to_vec();
    let mut r_init = Frame::new(FrameType::Req);
    r_init.stream_id = 3;
    r_init.method = "POST".to_owned();
    r_init.path = "/w/personal/mcp".to_owned();
    r_init
        .headers
        .insert("content-type".to_owned(), "application/json".to_owned());
    disp.dispatch_mcp(
        3,
        alice.clone(),
        r_init,
        init_body,
        sender.clone(),
        ctx.clone(),
    )
    .await;
    let OutboundItem::Frame(f_init, _) = rx.recv().await.unwrap() else {
        panic!("expected init frame");
    };
    assert_eq!(f_init.http_status, 200);
    let session_id = f_init
        .headers
        .get("mcp-session-id")
        .cloned()
        .expect("initialize must return Mcp-Session-Id");
    assert!(session_id.starts_with("mcp_"), "{session_id}");

    // Confirm session is live with resources/subscribe.
    let sub_body = br#"{"jsonrpc":"2.0","id":3,"method":"resources/subscribe","params":{"uri":"escurel://inbox/pending"}}"#.to_vec();
    let mut r_sub = Frame::new(FrameType::Req);
    r_sub.stream_id = 4;
    r_sub.method = "POST".to_owned();
    r_sub.path = "/w/personal/mcp".to_owned();
    r_sub
        .headers
        .insert("content-type".to_owned(), "application/json".to_owned());
    r_sub
        .headers
        .insert("mcp-session-id".to_owned(), session_id.clone());
    disp.dispatch_mcp(
        4,
        alice.clone(),
        r_sub,
        sub_body.clone(),
        sender.clone(),
        ctx.clone(),
    )
    .await;
    let OutboundItem::Frame(f_sub, _) = rx.recv().await.unwrap() else {
        panic!("expected sub frame");
    };
    assert_eq!(f_sub.http_status, 200);
    let sub_json: Value =
        serde_json::from_slice(&b64std_decode(&f_sub.payload_b64).unwrap()).unwrap();
    assert!(
        sub_json.get("error").is_none(),
        "live session subscribe: {sub_json}"
    );

    // 4. Empty-body DELETE /w/personal/mcp evicts the real Mcp-Session-Id on escurel-server!
    let mut r_del = Frame::new(FrameType::Req);
    r_del.stream_id = 5;
    r_del.method = "DELETE".to_owned();
    r_del.path = "/w/personal/mcp".to_owned();
    r_del
        .headers
        .insert("Mcp-Session-Id".to_owned(), session_id.clone());
    disp.dispatch_mcp(
        5,
        alice.clone(),
        r_del,
        Vec::new(),
        sender.clone(),
        ctx.clone(),
    )
    .await;
    let OutboundItem::Frame(f_del, _) = rx.recv().await.unwrap() else {
        panic!("expected delete frame");
    };
    assert_eq!(
        f_del.http_status, 204,
        "DELETE /w/personal/mcp must evict session with 204"
    );

    // Confirm session is genuinely evicted: resources/subscribe now returns session_not_found
    // AND a second DELETE returns 404!
    let mut r_sub2 = Frame::new(FrameType::Req);
    r_sub2.stream_id = 6;
    r_sub2.method = "POST".to_owned();
    r_sub2.path = "/w/personal/mcp".to_owned();
    r_sub2
        .headers
        .insert("content-type".to_owned(), "application/json".to_owned());
    r_sub2
        .headers
        .insert("mcp-session-id".to_owned(), session_id.clone());
    disp.dispatch_mcp(
        6,
        alice.clone(),
        r_sub2,
        sub_body,
        sender.clone(),
        ctx.clone(),
    )
    .await;
    let OutboundItem::Frame(f_sub2, _) = rx.recv().await.unwrap() else {
        panic!("expected sub2 frame");
    };
    let sub2_json: Value =
        serde_json::from_slice(&b64std_decode(&f_sub2.payload_b64).unwrap()).unwrap();
    assert_eq!(
        sub2_json["error"]["data"]["code"], "session_not_found",
        "evicted session must return session_not_found: {sub2_json}"
    );

    let mut r_del2 = Frame::new(FrameType::Req);
    r_del2.stream_id = 7;
    r_del2.method = "DELETE".to_owned();
    r_del2.path = "/w/personal/mcp".to_owned();
    r_del2
        .headers
        .insert("mcp-session-id".to_owned(), session_id);
    disp.dispatch_mcp(
        7,
        alice.clone(),
        r_del2,
        Vec::new(),
        sender.clone(),
        ctx.clone(),
    )
    .await;
    let OutboundItem::Frame(f_del2, _) = rx.recv().await.unwrap() else {
        panic!("expected del2 frame");
    };
    assert_eq!(
        f_del2.http_status, 404,
        "evicted session DELETE must return 404"
    );

    // 5. Cross-subject ingest.part & ingest.abort rejected with 403.
    let bytes = b"e2e upload payload".to_vec();
    let sha = sha256_hex(&bytes);
    let begin_body = serde_json::to_vec(&IngestBeginRequest {
        workspace: "personal".to_owned(),
        event_id: "evt-e2e-subj".to_owned(),
        filename: "doc.txt".to_owned(),
        mime: "text/plain".to_owned(),
        total_size_bytes: bytes.len() as u64,
        content_sha256: sha.clone(),
        label_skill: None,
    })
    .unwrap();
    let mut r_beg = Frame::new(FrameType::Req);
    r_beg.stream_id = 8;
    r_beg.channel = "ingest".to_owned();
    r_beg.path = "ingest.begin".to_owned();
    disp.dispatch_channel(
        "ingest",
        8,
        alice,
        r_beg,
        begin_body,
        sender.clone(),
        ctx.clone(),
    )
    .await;
    let OutboundItem::Frame(f_beg, _) = rx.recv().await.unwrap() else {
        panic!("expected begin frame");
    };
    assert_eq!(f_beg.http_status, 200);
    let beg: escurel_link_adapter::IngestBeginResponse =
        serde_json::from_slice(&b64std_decode(&f_beg.payload_b64).unwrap()).unwrap();

    let mut r_part = Frame::new(FrameType::Req);
    r_part.stream_id = 9;
    r_part.channel = "ingest".to_owned();
    r_part.path = "ingest.part".to_owned();
    r_part
        .headers
        .insert("x-upload-id".to_owned(), beg.upload_id.clone());
    r_part
        .headers
        .insert("x-part-index".to_owned(), "0".to_owned());
    r_part.headers.insert("x-content-sha256".to_owned(), sha);
    disp.dispatch_channel(
        "ingest",
        9,
        bob.clone(),
        r_part,
        bytes,
        sender.clone(),
        ctx.clone(),
    )
    .await;
    let OutboundItem::Frame(f_part, _) = rx.recv().await.unwrap() else {
        panic!("expected part frame");
    };
    assert_eq!(f_part.http_status, 403);

    let mut r_abort = Frame::new(FrameType::Req);
    r_abort.stream_id = 10;
    r_abort.channel = "ingest".to_owned();
    r_abort.path = "ingest.abort".to_owned();
    r_abort
        .headers
        .insert("x-upload-id".to_owned(), beg.upload_id);
    disp.dispatch_channel("ingest", 10, bob, r_abort, Vec::new(), sender, ctx)
        .await;
    let OutboundItem::Frame(f_abort, _) = rx.recv().await.unwrap() else {
        panic!("expected abort frame");
    };
    assert_eq!(f_abort.http_status, 403);

    // Clean shutdown.
    let _ = reqwest::Client::new()
        .post(format!("{base_url}/shutdown"))
        .bearer_auth(&token)
        .send()
        .await;
    let _ = child.wait();
}

/// Also verify `DELETE /mcp` (non-local single-tenant server mode) enforces session ownership:
/// Bob cannot evict Alice's session (`403`), missing header returns `400`, Alice evicts (`204`),
/// and repeated DELETE returns `404`.
#[tokio::test]
async fn mcp_delete_enforces_session_ownership_and_evicts() {
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: Some(FixtureBuilder::new().tenant(TENANT).done()),
        ..Default::default()
    })
    .await;
    let alice = p.mint_token_with_sub(TENANT, Role::Agent, "alice");
    let bob = p.mint_token_with_sub(TENANT, Role::Agent, "bob");
    let client = reqwest::Client::new();

    // Missing Mcp-Session-Id -> 400
    let no_hdr = client
        .delete(p.mcp_url())
        .bearer_auth(&alice)
        .send()
        .await
        .unwrap();
    assert_eq!(no_hdr.status(), 400);

    // Initialize Alice's session -> captures Mcp-Session-Id
    let init = client
        .post(p.mcp_url())
        .bearer_auth(&alice)
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": { "name": "alice", "version": "1" } }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(init.status(), 200);
    let sid = init
        .headers()
        .get("mcp-session-id")
        .expect("Mcp-Session-Id")
        .to_str()
        .unwrap()
        .to_owned();

    // Bob cannot delete Alice's session -> 403
    let bob_del = client
        .delete(p.mcp_url())
        .bearer_auth(&bob)
        .header("Mcp-Session-Id", &sid)
        .send()
        .await
        .unwrap();
    assert_eq!(bob_del.status(), 403);

    // Alice deletes her session -> 204
    let alice_del = client
        .delete(p.mcp_url())
        .bearer_auth(&alice)
        .header("Mcp-Session-Id", &sid)
        .send()
        .await
        .unwrap();
    assert_eq!(alice_del.status(), 204);

    // Repeat delete -> 404
    let again = client
        .delete(p.mcp_url())
        .bearer_auth(&alice)
        .header("Mcp-Session-Id", &sid)
        .send()
        .await
        .unwrap();
    assert_eq!(again.status(), 404);

    p.shutdown().await;
}
