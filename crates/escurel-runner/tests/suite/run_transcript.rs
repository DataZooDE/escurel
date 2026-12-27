//! The run transcript (#822): what a run's agent did — each tool call, its
//! result, its messages and errors — persisted and replayable after the
//! harness has exited.
//!
//! Real gateway (event ACL enforced), real runner binary in minted mode, real
//! echo harness emitting a scripted stream (`ESCUREL_ECHO_TRANSCRIPT`). The
//! stream carries a fake bearer JWT, an `sk-` key and the run's own token;
//! none of them may reach the stored bytes.

use std::time::Duration;

use base64::Engine as _;
use escurel_test_support::{
    AuthMode, ConfigOverrides, EscurelProcess, EventAclMode, FixtureBuilder, Opts, Role,
};
use serde_json::{Value, json};

use crate::support::{RunnerProcess, body_of, call};

const TENANT: &str = "acme";
const ALICE: &str = "consultant:alice";
const BOB: &str = "consultant:bob";
const SKILL_BODY: &str = "---\nkind: skill\nid: renewal\nautonomy: auto\nvisibility: owner\n\
    owner_field: owner\n---\n# renewal\n\nFold the event into the instance.\n";
const INSTANCE_BODY: &str = "---\nkind: instance\nid: c1\nskill: renewal\n\
    owner: \"consultant:alice\"\n---\n# C1\n\nBASELINE.\n";
const PAGE: &str = "markdown/instances/renewal/c1.md";
const FAKE_JWT: &str = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiJtYWxsb3J5In0.FAKESIGNATURE";
const FAKE_KEY: &str = "sk-ant-api03-FAKEFAKEFAKEFAKEFAKE";

async fn gateway() -> EscurelProcess {
    EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: ConfigOverrides {
            event_acl: Some(EventAclMode::Enforce),
            ..Default::default()
        },
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill("renewal", SKILL_BODY)
                .instance("renewal", "c1", INSTANCE_BODY)
                .done(),
        ),
    })
    .await
}

/// The scripted stream: a tool call whose args AND summary carry a fake
/// bearer, its result echoing the run's own token, a message, an error.
fn script() -> String {
    [
        json!({ "transcript": { "kind": "tool_call", "name": "update_page",
            "args": { "page_id": PAGE, "headers": { "authorization": format!("Bearer {FAKE_JWT}") } },
            "text": format!("calling with Bearer {FAKE_JWT}") } }),
        json!({ "transcript": { "kind": "tool_result", "name": "update_page",
            "text": "ok, saw {token} in the header" } }),
        json!({ "transcript": { "kind": "message", "text": "folded the renewal" } }),
        json!({ "transcript": { "kind": "error", "text": format!("upstream 401 for key {FAKE_KEY}") } }),
    ]
    .iter()
    .map(Value::to_string)
    .collect::<Vec<_>>()
    .join("\n")
}

/// `tools/call` as `token`, returning the whole JSON-RPC body (errors kept).
async fn rpc(gw: &EscurelProcess, token: &str, name: &str, args: Value) -> Value {
    reqwest::Client::new()
        .post(gw.mcp_url())
        .header("authorization", format!("Bearer {token}"))
        .json(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                       "params": { "name": name, "arguments": args } }))
        .send()
        .await
        .expect("post")
        .json()
        .await
        .expect("json")
}

fn decoded(fetched: &Value) -> String {
    let b64 = fetched["blob"]["bytes_base64"].as_str().expect("bytes");
    String::from_utf8(
        base64::engine::general_purpose::STANDARD
            .decode(b64)
            .expect("base64"),
    )
    .expect("utf-8")
}

#[tokio::test]
async fn a_finished_run_carries_a_redacted_transcript_its_readers_can_replay() {
    let gw = gateway().await;
    let dir = escurel_test_support::private_tempdir().unwrap();
    let script_path = dir.path().join("script.jsonl");
    std::fs::write(&script_path, script()).unwrap();
    let admin = gw.mint_token(TENANT, Role::Admin);
    let runner = RunnerProcess::echo(&gw, TENANT)
        .minted()
        .env("ESCUREL_ECHO_TRANSCRIPT", script_path.display().to_string())
        .spawn();

    let captured = call(
        &gw,
        &admin,
        "capture_event",
        json!({ "source": "manual", "mime": "text/plain", "label_skill": "renewal",
                "instance_page_id": PAGE, "title": "renew", "body": "please renew" }),
    )
    .await;
    let event_id = captured["event_id"].as_str().unwrap().to_owned();
    let run = runner
        .wait_for_status(&event_id, &["processed"], Duration::from_secs(60))
        .await;
    let run_id = run["run_id"].as_str().unwrap().to_owned();

    // run-finished names the stored transcript. The ledger reaches its
    // terminal first; the event (and the upload before it) follows.
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    let finished = loop {
        let events = call(&gw, &admin, "list_events", json!({ "run_id": run_id })).await;
        if let Some(e) = events["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["title"] == "run-finished")
        {
            break e.clone();
        }
        assert!(
            std::time::Instant::now() < deadline,
            "no run-finished: {events}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let transcript = body_of(&finished)["transcript"].clone();
    assert!(
        transcript["sha256"]
            .as_str()
            .is_some_and(|b| b.starts_with("sha256:")),
        "{transcript}"
    );
    assert_eq!(transcript["records"], 4, "{transcript}");

    // The page's owner replays it: the records in order, digests not args.
    let alice = gw.mint_token_with_sub(TENANT, Role::Agent, ALICE);
    let as_alice = call(&gw, &alice, "fetch_blob", json!({ "run_id": run_id })).await;
    assert_eq!(as_alice["blob"]["run_id"], run_id.as_str());
    assert_eq!(as_alice["blob"]["content_type"], "application/x-ndjson");
    let jsonl = decoded(&as_alice);
    assert_eq!(transcript["bytes"], jsonl.len(), "{transcript}");
    let records: Vec<Value> = jsonl
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let shape: Vec<(String, Option<String>)> = records
        .iter()
        .map(|r| {
            (
                r["kind"].as_str().unwrap().to_owned(),
                r["name"].as_str().map(str::to_owned),
            )
        })
        .collect();
    assert_eq!(
        shape,
        [
            ("tool_call".to_owned(), Some("update_page".to_owned())),
            ("tool_result".to_owned(), Some("update_page".to_owned())),
            ("message".to_owned(), None),
            ("error".to_owned(), None),
        ],
        "{jsonl}"
    );
    for r in &records {
        assert_eq!(r["attempt"], 1, "{r}");
        assert!(r["ts"].as_str().is_some_and(|t| t.ends_with('Z')), "{r}");
    }
    assert!(
        records[0]["args_digest"]
            .as_str()
            .is_some_and(|d| d.starts_with("sha256:")),
        "{}",
        records[0]
    );
    assert!(records[0].get("args").is_none(), "raw args never stored");
    assert_eq!(records[0]["summary"], "calling with Bearer [redacted]");
    assert_eq!(
        records[1]["summary"], "ok, saw [redacted] in the header",
        "the run's own bearer is scrubbed"
    );
    assert_eq!(records[2]["summary"], "folded the renewal");
    for secret in ["eyJhbGciOi", "FAKESIGNATURE", "sk-ant", "FAKEFAKE"] {
        assert!(!jsonl.contains(secret), "`{secret}` leaked: {jsonl}");
    }

    // An admin reads the same bytes.
    let as_admin = call(&gw, &admin, "fetch_blob", json!({ "run_id": run_id })).await;
    assert_eq!(decoded(&as_admin), jsonl);

    // A stranger who may not read the run's events is refused.
    let bob = gw.mint_token_with_sub(TENANT, Role::Agent, BOB);
    let refused = rpc(&gw, &bob, "fetch_blob", json!({ "run_id": run_id })).await;
    assert_eq!(
        refused["error"]["data"]["code"], "run_not_found",
        "{refused}"
    );

    // Only the run's own bearer may store its transcript: one for another
    // run is refused, and so is a plain agent bearer.
    let other_run =
        gw.mint_token_for_run(TENANT, Role::Agent, "agent:renewal", "OTHERRUN", &event_id);
    for token in [other_run, alice] {
        let put = rpc(
            &gw,
            &token,
            "put_run_transcript",
            json!({ "run_id": run_id, "records": "{\"kind\":\"message\"}\n" }),
        )
        .await;
        assert_eq!(
            put["error"]["data"]["code"], "transcript_not_your_run",
            "{put}"
        );
    }
    let still = call(&gw, &admin, "fetch_blob", json!({ "run_id": run_id })).await;
    assert_eq!(decoded(&still), jsonl, "a refused put changed nothing");
}

/// A stand-in `codex` CLI replaying a real codex-cli 0.168.0 `exec --json`
/// stream (`escurel-runner-harness/tests/fixtures/codex-0.168.0-shell-command.jsonl`)
/// whose shell command carries a key, as an agent's `curl` would.
fn codex_stub(dir: &std::path::Path) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let command = format!("/bin/bash -lc 'curl -H \"x-api-key: {FAKE_KEY}\" https://api.example'");
    let stream = [
        json!({"type":"thread.started","thread_id":"00000000-0000-0000-0000-000000000000"}),
        json!({"type":"turn.started"}),
        json!({"type":"item.completed","item":{"id":"item_0","type":"agent_message","text":"I’ll run the command now.\n"}}),
        json!({"type":"item.started","item":{"id":"item_1","type":"command_execution","command":command,"aggregated_output":"","exit_code":null,"status":"in_progress"}}),
        json!({"type":"item.completed","item":{"id":"item_1","type":"command_execution","command":command,"aggregated_output":"{}\n","exit_code":7,"status":"failed"}}),
        json!({"type":"item.completed","item":{"id":"item_2","type":"agent_message","text":"done"}}),
        json!({"type":"turn.completed","usage":{"input_tokens":33233,"cached_input_tokens":28544,"output_tokens":49}}),
    ]
    .iter()
    .map(Value::to_string)
    .collect::<Vec<_>>()
    .join("\n");
    let jsonl = dir.join("stream.jsonl");
    std::fs::write(&jsonl, stream).unwrap();
    let bin = dir.join("codex");
    std::fs::write(
        &bin,
        format!(
            "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 'codex-cli 0.168.0'; exit 0; fi\n\
             cat > /dev/null\ncat '{}'\n",
            jsonl.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    bin
}

/// #827: a codex run's shell commands are in its transcript as `command`
/// records, scrubbed like every other record, and are not tool calls.
#[tokio::test]
async fn a_codex_shell_command_is_a_redacted_command_record() {
    let gw = gateway().await;
    let dir = escurel_test_support::private_tempdir().unwrap();
    let codex = codex_stub(dir.path());
    let admin = gw.mint_token(TENANT, Role::Admin);
    let runner = RunnerProcess::echo(&gw, TENANT)
        .minted()
        .env("ESCUREL_RUNNER_HARNESS", "codex")
        .env("ESCUREL_RUNNER_CODEX_BIN", codex.display().to_string())
        .env("ESCUREL_RUNNER_MAX_ATTEMPTS", "1")
        .spawn();
    let captured = call(
        &gw,
        &admin,
        "capture_event",
        json!({ "source": "manual", "mime": "text/plain", "label_skill": "renewal",
                "instance_page_id": PAGE, "title": "renew", "body": "please renew" }),
    )
    .await;
    let event_id = captured["event_id"].as_str().unwrap().to_owned();
    let run = runner
        .wait_for_status(
            &event_id,
            &["pending", "processed", "failed", "dead_letter"],
            Duration::from_secs(60),
        )
        .await;
    let run_id = run["run_id"].as_str().unwrap().to_owned();
    // The stub writes nothing, so the run does not reconcile; it finishes all
    // the same, and run-finished names its transcript.
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    let finished = loop {
        let events = call(&gw, &admin, "list_events", json!({ "run_id": run_id })).await;
        if let Some(e) = events["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["title"] == "run-finished")
        {
            break e.clone();
        }
        assert!(
            std::time::Instant::now() < deadline,
            "no run-finished: {events}"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    assert_eq!(body_of(&finished)["transcript"]["records"], 3, "{finished}");
    let jsonl = decoded(&call(&gw, &admin, "fetch_blob", json!({ "run_id": run_id })).await);
    let records: Vec<Value> = jsonl
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let kinds: Vec<&str> = records
        .iter()
        .map(|r| r["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["message", "command", "message"], "{jsonl}");
    // The scrubber takes the credential up to the next blank, quote and all.
    let summary = records[1]["summary"].as_str().unwrap();
    assert!(
        summary.starts_with("/bin/bash -lc 'curl -H \"x-api-key: [redacted]")
            && summary.ends_with(" https://api.example' (exit 7)"),
        "{jsonl}"
    );
    assert!(records[1].get("args_digest").is_none(), "{jsonl}");
    for secret in ["sk-ant", "FAKEFAKE"] {
        assert!(!jsonl.contains(secret), "`{secret}` leaked: {jsonl}");
    }
}

/// An echo run with no script still leaves a readable transcript: each call it
/// made, the answer, and a closing message, with no credential in it.
#[tokio::test]
async fn an_unscripted_echo_run_leaves_a_transcript() {
    let gw = gateway().await;
    let admin = gw.mint_token(TENANT, Role::Admin);
    let runner = RunnerProcess::echo(&gw, TENANT).minted().spawn();
    let captured = call(
        &gw,
        &admin,
        "capture_event",
        json!({ "source": "manual", "mime": "text/plain", "label_skill": "renewal",
                "instance_page_id": PAGE, "title": "renew", "body": "please renew" }),
    )
    .await;
    let run = runner
        .wait_for_status(
            captured["event_id"].as_str().unwrap(),
            &["processed"],
            Duration::from_secs(60),
        )
        .await;
    let run_id = run["run_id"].as_str().unwrap().to_owned();

    // The upload follows the ledger's terminal.
    let alice = gw.mint_token_with_sub(TENANT, Role::Agent, ALICE);
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    let jsonl = loop {
        let got = rpc(&gw, &alice, "fetch_blob", json!({ "run_id": run_id })).await;
        let payload = &got["result"]["structuredContent"];
        if payload["blob"]["bytes_base64"].is_string() {
            break decoded(payload);
        }
        assert!(std::time::Instant::now() < deadline, "no transcript: {got}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let records: Vec<Value> = jsonl
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let has = |kind: &str, name: &str| {
        records
            .iter()
            .any(|r| r["kind"] == kind && r["name"] == name)
    };
    assert!(has("tool_call", "update_page"), "{jsonl}");
    assert!(has("tool_result", "update_page"), "{jsonl}");
    let last = records.last().expect("records");
    assert_eq!(last["kind"], "message", "{jsonl}");
    assert!(!jsonl.contains("eyJ"), "a token reached the transcript");
}

/// Stand-in `claude` CLI speaking `--input-format stream-json --output-format stream-json`:
/// reads `--mcp-config <file>`, calls real `/mcp` tools (`update_page` + `assign_event` in run
/// mode, or `report_progress` in plan mode when `--tools ""` is passed), writes a scrubbed-candidate
/// diagnostic to stderr, and emits realistic stream-json (`thinking`, `tool_use`, `tool_result`,
/// multi-line assistant `text`, final `result`).
#[cfg(unix)]
fn claude_stub(dir: &std::path::Path) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let bin = dir.join("claude-stub");
    let script = format!(
        r#"#!/usr/bin/env python3
import json, sys, urllib.request

args = sys.argv[1:]
mcp_cfg_path = None
plan_mode = False
i = 0
while i < len(args):
    if args[i] == "--mcp-config" and i + 1 < len(args):
        mcp_cfg_path = args[i + 1]
        i += 2
    elif args[i] == "--tools" and i + 1 < len(args) and args[i + 1] == "":
        plan_mode = True
        i += 2
    else:
        i += 1

turn_line = sys.stdin.readline()
with open(mcp_cfg_path, "r", encoding="utf-8") as f:
    cfg = json.load(f)
server = cfg["mcpServers"]["escurel"]
url = server["url"]
auth = server["headers"]["Authorization"]
bearer = auth.split(" ", 1)[1] if " " in auth else auth

def mcp_call(name, arguments):
    payload = json.dumps({{
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {{"name": name, "arguments": arguments}},
    }}).encode("utf-8")
    req = urllib.request.Request(
        url,
        data=payload,
        headers={{"Authorization": auth, "Content-Type": "application/json"}},
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=15) as resp:
        return json.loads(resp.read().decode("utf-8"))

def emit(obj):
    print(json.dumps(obj), flush=True)

sys.stderr.write(f"claude stderr notice: Authorization: Bearer {{bearer}} key={FAKE_KEY}\n")
sys.stderr.flush()

emit({{"type": "system", "subtype": "init", "session_id": "s-claude", "model": "claude-sonnet-5"}})

# Find trigger event_id from stdin input
turn = json.loads(turn_line)
prompt = turn["message"]["content"][0]["text"]
event_id = ""
for ln in prompt.splitlines():
    if ln.startswith("event_id: "):
        event_id = ln.split("event_id: ", 1)[1].strip()
        break

if plan_mode:
    emit({{"type": "assistant", "message": {{"content": [
        {{"type": "thinking", "thinking": "Inspecting plan mode request before reporting steps."}},
        {{"type": "tool_use", "id": "toolu_plan_1", "name": "mcp__escurel__report_progress", "input": {{"plan": [{{"step": "Review renewal", "status": "pending"}}]}}}}
    ]}}, "timestamp": "2026-12-26T05:00:01.000Z"}})
    res = mcp_call("report_progress", {{"plan": [{{"step": "Review renewal", "status": "pending"}}]}})
    emit({{"type": "user", "message": {{"content": [
        {{"tool_use_id": "toolu_plan_1", "type": "tool_result", "content": json.dumps(res.get("result", {{}}).get("structuredContent", {{}})), "is_error": False}}
    ]}}, "timestamp": "2026-12-26T05:00:01.500Z"}})
    emit({{"type": "assistant", "message": {{"content": [
        {{"type": "text", "text": "Prepared a 1-step renewal plan without mutating pages."}}
    ]}}, "timestamp": "2026-12-26T05:00:02.000Z"}})
    emit({{"type": "result", "subtype": "success", "is_error": False, "result": "Plan reported cleanly.", "num_turns": 2, "timestamp": "2026-12-26T05:00:02.500Z"}})
else:
    emit({{"type": "assistant", "message": {{"content": [
        {{"type": "thinking", "thinking": "Expanding target instance before appending renewal note."}},
        {{"type": "tool_use", "id": "toolu_exp_1", "name": "mcp__escurel__expand", "input": {{"page_id": "{PAGE}", "secret": "NEVER_STORE_RAW_ARG"}}}}
    ]}}, "timestamp": "2026-12-26T05:00:01.000Z"}})
    exp = mcp_call("expand", {{"page_id": "{PAGE}"}})
    sc = exp["result"]["structuredContent"]
    sha = sc.get("content_sha256", "")
    emit({{"type": "user", "message": {{"content": [
        {{"tool_use_id": "toolu_exp_1", "type": "tool_result", "content": f"expanded ok saw {{bearer}}", "is_error": False}}
    ]}}, "timestamp": "2026-12-26T05:00:01.200Z"}})

    new_md = "---\nkind: instance\nid: c1\nskill: renewal\nowner: \"consultant:alice\"\n---\n# C1\n\nBASELINE.\n\n- Claude folded renewal.\n"
    emit({{"type": "assistant", "message": {{"content": [
        {{"type": "tool_use", "id": "toolu_upd_1", "name": "mcp__escurel__update_page", "input": {{"page_id": "{PAGE}"}}}}
    ]}}, "timestamp": "2026-12-26T05:00:01.500Z"}})
    upd = mcp_call("update_page", {{"page_id": "{PAGE}", "content": new_md, "base_sha256": sha}})
    emit({{"type": "user", "message": {{"content": [
        {{"tool_use_id": "toolu_upd_1", "type": "tool_result", "content": [{{"type": "text", "text": json.dumps(upd["result"]["structuredContent"])}}], "is_error": False}}
    ]}}, "timestamp": "2026-12-26T05:00:01.800Z"}})

    if event_id:
        mcp_call("assign_event", {{"event_id": event_id, "instance_page_id": "{PAGE}"}})

    long_msg = "Line 1: Folded customer renewal cleanly.\nLine 2: Token check Bearer " + bearer + " masked.\nLine 3: " + ("detailed rationale " * 20)
    emit({{"type": "assistant", "message": {{"content": [
        {{"type": "text", "text": long_msg}}
    ]}}, "timestamp": "2026-12-26T05:00:02.000Z"}})
    emit({{"type": "result", "subtype": "success", "is_error": False, "result": "Claude renewal run succeeded.", "num_turns": 3, "timestamp": "2026-12-26T05:00:02.500Z"}})
"#
    );
    std::fs::write(&bin, script).unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    bin
}

#[cfg(unix)]
#[tokio::test]
async fn a_successful_claude_run_in_run_and_plan_modes_persists_full_transcript() {
    let gw = gateway().await;
    let dir = escurel_test_support::private_tempdir().unwrap();
    let claude = claude_stub(dir.path());
    let admin = gw.mint_token(TENANT, Role::Admin);
    let alice = gw.mint_token_with_sub(TENANT, Role::Agent, ALICE);
    let runner = RunnerProcess::echo(&gw, TENANT)
        .minted()
        .env("ESCUREL_RUNNER_HARNESS", "claude")
        .env("ESCUREL_RUNNER_CLAUDE_BIN", claude.display().to_string())
        .env("ESCUREL_RUNNER_MAX_ATTEMPTS", "1")
        .spawn();

    // 1. Successful `processed` run.
    let captured = call(
        &gw,
        &admin,
        "capture_event",
        json!({ "source": "manual", "mime": "text/plain", "label_skill": "renewal",
                "instance_page_id": PAGE, "title": "renew via claude", "body": "please renew" }),
    )
    .await;
    let event_id = captured["event_id"].as_str().unwrap().to_owned();
    let run = runner
        .wait_for_status(&event_id, &["processed"], Duration::from_secs(60))
        .await;
    let run_id = run["run_id"].as_str().unwrap().to_owned();

    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    let finished = loop {
        let events = call(&gw, &admin, "list_events", json!({ "run_id": run_id })).await;
        if let Some(e) = events["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["title"] == "run-finished")
        {
            break e.clone();
        }
        assert!(
            std::time::Instant::now() < deadline,
            "no run-finished: {events}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let fin_body = body_of(&finished);
    assert_eq!(fin_body["status"], "processed", "{fin_body}");
    assert!(
        fin_body["transcript"]["sha256"]
            .as_str()
            .is_some_and(|s| s.starts_with("sha256:")),
        "run-finished missing transcript summary: {fin_body}"
    );
    assert!(
        fin_body["transcript"]["records"].as_u64().unwrap_or(0) >= 6,
        "{fin_body}"
    );

    let as_alice = call(&gw, &alice, "fetch_blob", json!({ "run_id": run_id })).await;
    let jsonl = decoded(&as_alice);
    assert_eq!(fin_body["transcript"]["bytes"], jsonl.len(), "{fin_body}");
    assert!(
        !jsonl.contains("eyJ"),
        "JWT leaked into transcript: {jsonl}"
    );
    assert!(!jsonl.contains("FAKEFAKE"), "API key leaked: {jsonl}");
    assert!(
        !jsonl.contains("NEVER_STORE_RAW_ARG"),
        "raw arg leaked: {jsonl}"
    );

    let records: Vec<Value> = jsonl
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert!(
        records
            .iter()
            .any(|r| r["kind"] == "message" && r["name"] == "thinking"),
        "missing thinking record: {jsonl}"
    );
    assert!(
        records
            .iter()
            .any(|r| r["kind"] == "tool_call" && r["name"] == "mcp__escurel__update_page"),
        "missing update_page tool_call: {jsonl}"
    );
    assert!(
        records
            .iter()
            .any(|r| r["kind"] == "tool_result" && r["name"] == "mcp__escurel__update_page"),
        "missing named update_page tool_result: {jsonl}"
    );
    assert!(
        records.iter().any(|r| r["kind"] == "message"
            && r.get("name").is_none()
            && r["text"]
                .as_str()
                .is_some_and(|t| t.contains("Line 3: detailed rationale"))),
        "missing full multi-line assistant text: {jsonl}"
    );
    assert!(
        records.iter().any(|r| r["kind"] == "message"
            && r["name"] == "result"
            && r["summary"]
                .as_str()
                .is_some_and(|s| s.contains("Claude renewal run succeeded."))),
        "missing final result record: {jsonl}"
    );
    assert!(
        records.iter().any(|r| r["kind"] == "error"
            && r["name"] == "stderr"
            && r["summary"]
                .as_str()
                .is_some_and(|s| s.contains("claude stderr notice:"))),
        "missing scrubbed stderr record: {jsonl}"
    );

    // 2. Successful `planned` run.
    let plan_ev = call(
        &gw,
        &alice,
        "capture_event",
        json!({ "source": "workbench", "mime": "text/plain", "label_skill": "renewal",
                "instance_page_id": PAGE, "title": "plan renewal", "body": "plan only",
                "provenance": { "manual": { "mode": "plan" } } }),
    )
    .await;
    let plan_event_id = plan_ev["event_id"].as_str().unwrap().to_owned();
    let plan_run = runner
        .wait_for_status(&plan_event_id, &["planned"], Duration::from_secs(60))
        .await;
    let plan_run_id = plan_run["run_id"].as_str().unwrap().to_owned();

    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    let plan_finished = loop {
        let events = call(&gw, &admin, "list_events", json!({ "run_id": plan_run_id })).await;
        if let Some(e) = events["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["title"] == "run-finished")
        {
            break e.clone();
        }
        assert!(
            std::time::Instant::now() < deadline,
            "no plan run-finished: {events}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let plan_body = body_of(&plan_finished);
    assert_eq!(plan_body["status"], "planned", "{plan_body}");
    assert!(
        plan_body["transcript"]["records"].as_u64().unwrap_or(0) >= 4,
        "planned run missing transcript metadata: {plan_body}"
    );

    let plan_jsonl =
        decoded(&call(&gw, &alice, "fetch_blob", json!({ "run_id": plan_run_id })).await);
    let plan_records: Vec<Value> = plan_jsonl
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert!(
        plan_records
            .iter()
            .any(|r| r["kind"] == "tool_call" && r["name"] == "mcp__escurel__report_progress"),
        "missing report_progress tool_call in plan transcript: {plan_jsonl}"
    );
    assert!(
        plan_records
            .iter()
            .any(|r| r["kind"] == "tool_result" && r["name"] == "mcp__escurel__report_progress"),
        "missing named report_progress tool_result in plan transcript: {plan_jsonl}"
    );
    assert!(
        plan_records
            .iter()
            .any(|r| r["kind"] == "message" && r["name"] == "result"),
        "missing final result in plan transcript: {plan_jsonl}"
    );
}

/// Even when neither the gateway nor the runner has a signing key (open local /
/// keyless mode where `mint_run_token` is unsupported and `ESCUREL_RUNNER_TOKEN_FILE`
/// supplies a static local bearer), successful `processed` and `planned` Claude runs
/// fall back cleanly to the runner's own client to persist transcripts, attach
/// `run-finished.transcript`, and serve them back via `fetch_blob{run_id}`.
#[cfg(unix)]
#[tokio::test]
async fn keyless_gateway_and_runner_still_persist_and_serve_successful_claude_transcript() {
    use std::os::unix::fs::PermissionsExt as _;
    use std::process::{Child, Command, Stdio};

    struct Guard(Child);
    impl Drop for Guard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    let gw = EscurelProcess::spawn(Opts {
        auth: AuthMode::Disabled,
        config_overrides: ConfigOverrides {
            signing: false,
            ..Default::default()
        },
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill("renewal", SKILL_BODY)
                .instance("renewal", "c1", INSTANCE_BODY)
                .done(),
        ),
    })
    .await;
    let dir = escurel_test_support::private_tempdir().unwrap();
    let claude = claude_stub(dir.path());
    let token_path = dir.path().join("local.token");
    let static_token = "keyless-local-static-token-12345";
    std::fs::write(&token_path, format!("{static_token}\n")).unwrap();
    std::fs::set_permissions(&token_path, std::fs::Permissions::from_mode(0o600)).unwrap();

    let listen = format!("127.0.0.1:{}", escurel_test_support::free_port());
    let ledger_path = dir.path().join("ledger.sqlite");
    let child = Command::new(env!("CARGO_BIN_EXE_escurel-runner"))
        .env("ESCUREL_RUNNER_LISTEN", &listen)
        .env("ESCUREL_RUNNER_GATEWAY_URL", gw.base_url())
        .env("ESCUREL_RUNNER_TENANT", TENANT)
        .env("ESCUREL_RUNNER_TOKEN_FILE", &token_path)
        .env("ESCUREL_RUNNER_LEDGER_PATH", &ledger_path)
        .env("ESCUREL_RUNNER_HARNESS", "claude")
        .env("ESCUREL_RUNNER_CLAUDE_BIN", &claude)
        .env("ESCUREL_RUNNER_POLL_INTERVAL", "200ms")
        .env("ESCUREL_RUNNER_MAX_ATTEMPTS", "1")
        .env_remove("ESCUREL_RUNNER_TOKEN")
        .env_remove("ESCUREL_RUNNER_AUTH_SIGNING_KEY")
        .env_remove("ESCUREL_RUNNER_AUTH_ISSUER")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn escurel-runner");
    let _guard = Guard(child);

    let health_deadline = std::time::Instant::now() + Duration::from_secs(20);
    loop {
        if reqwest::get(format!("http://{listen}/healthz"))
            .await
            .is_ok_and(|r| r.status().is_success())
        {
            break;
        }
        assert!(
            std::time::Instant::now() < health_deadline,
            "runner never became healthy"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    // 1. Successful `processed` run.
    let captured = call(
        &gw,
        static_token,
        "capture_event",
        json!({ "source": "manual", "mime": "text/plain", "label_skill": "renewal",
                "instance_page_id": PAGE, "title": "keyless claude run", "body": "fold me" }),
    )
    .await;
    let event_id = captured["event_id"].as_str().unwrap().to_owned();
    let run_id = {
        let deadline = std::time::Instant::now() + Duration::from_secs(45);
        loop {
            if let Ok(resp) = reqwest::get(format!(
                "http://{listen}/debug/run?tenant={TENANT}&event_id={event_id}"
            ))
            .await
                && resp.status().is_success()
                && let Ok(row) = resp.json::<Value>().await
                && row["status"] == "processed"
            {
                break row["run_id"].as_str().unwrap().to_owned();
            }
            assert!(
                std::time::Instant::now() < deadline,
                "keyless run never reached processed"
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    };

    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    let finished = loop {
        let events = call(
            &gw,
            static_token,
            "list_events",
            json!({ "run_id": run_id }),
        )
        .await;
        if let Some(e) = events["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["title"] == "run-finished")
        {
            break e.clone();
        }
        assert!(
            std::time::Instant::now() < deadline,
            "no run-finished: {events}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let fin_body = body_of(&finished);
    assert_eq!(fin_body["status"], "processed", "{fin_body}");
    assert!(
        fin_body["transcript"]["records"].as_u64().unwrap_or(0) >= 6,
        "keyless run missing transcript metadata: {fin_body}"
    );
    assert!(
        fin_body["transcript"]["sha256"]
            .as_str()
            .is_some_and(|s| s.starts_with("sha256:")),
        "{fin_body}"
    );

    let fetched = call(&gw, static_token, "fetch_blob", json!({ "run_id": run_id })).await;
    let jsonl = decoded(&fetched);
    assert_eq!(fin_body["transcript"]["bytes"], jsonl.len(), "{fin_body}");
    assert!(
        !jsonl.contains(static_token),
        "static token leaked: {jsonl}"
    );
    assert!(jsonl.contains("Claude renewal run succeeded."), "{jsonl}");
    let records: Vec<Value> = jsonl
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert!(
        records
            .iter()
            .any(|r| r["kind"] == "tool_result" && r["name"] == "mcp__escurel__update_page"),
        "missing named tool_result: {jsonl}"
    );
    assert!(
        records
            .iter()
            .any(|r| r["kind"] == "error" && r["name"] == "stderr"),
        "missing scrubbed stderr: {jsonl}"
    );

    // 2. Successful `planned` run.
    let plan_ev = call(
        &gw,
        static_token,
        "capture_event",
        json!({ "source": "workbench", "mime": "text/plain", "label_skill": "renewal",
                "instance_page_id": PAGE, "title": "keyless plan", "body": "plan me",
                "provenance": { "manual": { "mode": "plan" } } }),
    )
    .await;
    let plan_event_id = plan_ev["event_id"].as_str().unwrap().to_owned();
    let plan_run_id = {
        let deadline = std::time::Instant::now() + Duration::from_secs(45);
        loop {
            if let Ok(resp) = reqwest::get(format!(
                "http://{listen}/debug/run?tenant={TENANT}&event_id={plan_event_id}"
            ))
            .await
                && resp.status().is_success()
                && let Ok(row) = resp.json::<Value>().await
                && row["status"] == "planned"
            {
                break row["run_id"].as_str().unwrap().to_owned();
            }
            assert!(
                std::time::Instant::now() < deadline,
                "keyless plan run never reached planned"
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    };
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    let plan_finished = loop {
        let events = call(
            &gw,
            static_token,
            "list_events",
            json!({ "run_id": plan_run_id }),
        )
        .await;
        if let Some(e) = events["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["title"] == "run-finished")
        {
            break e.clone();
        }
        assert!(
            std::time::Instant::now() < deadline,
            "no plan run-finished: {events}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let plan_body = body_of(&plan_finished);
    assert_eq!(plan_body["status"], "planned", "{plan_body}");
    assert!(
        plan_body["transcript"]["records"].as_u64().unwrap_or(0) >= 4,
        "{plan_body}"
    );
    let plan_jsonl = decoded(
        &call(
            &gw,
            static_token,
            "fetch_blob",
            json!({ "run_id": plan_run_id }),
        )
        .await,
    );
    assert!(
        plan_jsonl.contains("Plan reported cleanly."),
        "{plan_jsonl}"
    );
}
