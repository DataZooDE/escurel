//! A draft records the RUN that proposed it (knowledge-workbench backend,
//! P1 PR5 — BRD FR-L-3). Real gateway, real DuckDB, raw JSON-RPC.
//!
//! `run_id` / `root_event_id` come from the caller's token — the per-run
//! agent bearer the runner minted (PR4) — never from an argument: the
//! lineage a draft claims is the lineage the runner signed for it. An
//! ordinary bearer proposes an unattributed draft, exactly as before.

use escurel_test_support::{AuthMode, ConfigOverrides, EscurelProcess, FixtureBuilder, Opts, Role};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const TENANT: &str = "stuttgart-ai";
const NOTE_SKILL: &str = "---\nkind: skill\nid: note\ndescription: A note.\n\
    visibility: public\n---\n# note\n";
const BASE: &str = "---\nkind: instance\nskill: note\nid: plan\n---\n# Plan\nv1 body.\n";
const PAGE: &str = "markdown/instances/note/plan.md";
const RUN: &str = "01HRUNXXXXXXXXXXXXXXXXXXXX";
const ROOT: &str = "01HROOTXXXXXXXXXXXXXXXXXXX";

fn sha(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}

async fn start() -> EscurelProcess {
    start_with(ConfigOverrides::default()).await
}

async fn start_with(config_overrides: ConfigOverrides) -> EscurelProcess {
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides,
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill("note", NOTE_SKILL)
                .instance("note", "plan", BASE)
                .done(),
        ),
    })
    .await;
    // The run tokens these tests mint name these roots (`run_root_unavailable` otherwise).
    p.capture_run_roots(TENANT, "test:requester", &[ROOT]).await;
    p
}

async fn call(p: &EscurelProcess, token: &str, tool: &str, args: Value) -> Value {
    let body: Value = reqwest::Client::new()
        .post(p.mcp_url())
        .header("authorization", format!("Bearer {token}"))
        .json(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": tool, "arguments": args },
        }))
        .send()
        .await
        .expect("post")
        .json()
        .await
        .expect("json");
    assert!(body.get("error").is_none(), "{tool} error: {body}");
    body["result"]["structuredContent"].clone()
}

fn draft_args(text: &str) -> Value {
    json!({
        "target_page_id": PAGE,
        "content": format!("---\nkind: instance\nskill: note\nid: plan\n---\n# Plan\n{text}\n"),
        "base_sha256": sha(BASE),
    })
}

#[tokio::test]
async fn a_draft_made_with_a_run_bound_token_records_the_run_and_root_event() {
    let p = start().await;
    let agent = p.mint_token_for_run(TENANT, Role::Agent, "agent:note", RUN, ROOT);
    let r = call(&p, &agent, "create_draft", draft_args("v2 from a run.")).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["draft"]["run_id"], RUN, "{r}");
    assert_eq!(r["draft"]["root_event_id"], ROOT, "{r}");
    assert_eq!(r["draft"]["author"], "agent:note");

    let listed = call(&p, &agent, "list_drafts", json!({})).await;
    let d = &listed["drafts"][0];
    assert_eq!(d["run_id"], RUN, "{listed}");
    assert_eq!(d["root_event_id"], ROOT, "{listed}");
}

#[tokio::test]
async fn a_draft_made_with_an_ordinary_token_has_no_run_lineage() {
    let p = start().await;
    let human = p.mint_token(TENANT, Role::Agent);
    let r = call(&p, &human, "create_draft", draft_args("v2 by hand.")).await;
    assert_eq!(r["ok"], true, "{r}");
    assert!(r["draft"]["run_id"].is_null(), "{r}");
    assert!(r["draft"]["root_event_id"].is_null(), "{r}");
}

#[tokio::test]
async fn a_caller_supplied_run_id_argument_is_ignored() {
    // Lineage is what the runner signed, never what the caller typed: a
    // forged `run_id` would file a human's draft under an agent's run.
    let p = start().await;
    let human = p.mint_token(TENANT, Role::Agent);
    let mut args = draft_args("v2 forged.");
    args["run_id"] = json!("forged-run");
    args["root_event_id"] = json!("forged-root");
    // Not a declared parameter: refused outright rather than quietly ignored.
    let r = call(&p, &human, "create_draft", args).await;
    assert_eq!(r["ok"], false, "{r}");
    assert_eq!(r["issues"][0]["code"], "invalid_argument", "{r}");
    // Without the forged arguments the draft carries no lineage at all.
    let r = call(&p, &human, "create_draft", draft_args("v2 plain.")).await;
    assert_eq!(r["ok"], true, "{r}");
    assert!(r["draft"]["run_id"].is_null(), "{r}");
    assert!(r["draft"]["root_event_id"].is_null(), "{r}");
}

#[tokio::test]
async fn list_changesets_and_diff_draft_expose_run_lineage() {
    let p = start().await;
    let agent = p.mint_token_for_run(TENANT, Role::Agent, "agent:note", RUN, ROOT);
    let mut args = draft_args("v2 grouped.");
    args["new_changeset"] = json!(true);
    let r = call(&p, &agent, "create_draft", args).await;
    assert_eq!(r["ok"], true, "{r}");
    let draft_id = r["draft"]["draft_id"].as_str().unwrap().to_owned();
    let changeset_id = r["draft"]["changeset_id"].as_str().unwrap().to_owned();

    let sets = call(&p, &agent, "list_changesets", json!({})).await;
    let cs = sets["changesets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["changeset_id"] == json!(changeset_id))
        .cloned()
        .unwrap_or_default();
    assert_eq!(cs["run_id"], RUN, "{sets}");
    assert_eq!(cs["root_event_id"], ROOT, "{sets}");

    let diff = call(&p, &agent, "diff_draft", json!({ "draft_id": draft_id })).await;
    assert_eq!(diff["ok"], true, "{diff}");
    assert_eq!(diff["run_id"], RUN, "{diff}");
    assert_eq!(diff["root_event_id"], ROOT, "{diff}");
}

#[tokio::test]
async fn a_run_draft_refuses_an_event_from_another_root_or_an_unknown_event() {
    let p = start().await;
    p.capture_run_roots(TENANT, "test:other", &["other-root"])
        .await;
    let agent = p.mint_token_for_run(TENANT, Role::Agent, "agent:note", RUN, ROOT);
    for event in ["other-root", "missing-event"] {
        let mut args = draft_args("must not be stored");
        args["event_id"] = json!(event);
        let result = call(&p, &agent, "create_draft", args).await;
        assert_eq!(result["ok"], false, "event {event}: {result}");
        assert_eq!(result["issues"][0]["code"], "event_outside_run", "{result}");
    }
    let listed = call(&p, &agent, "list_drafts", json!({})).await;
    assert_eq!(
        listed["drafts"],
        json!([]),
        "no refused draft is persisted: {listed}"
    );
}

#[tokio::test]
async fn a_run_draft_accepts_its_root_and_a_stored_descendant() {
    let p = start().await;
    let admin = p.mint_token(TENANT, Role::Admin);
    let agent = p.mint_token_for_run(TENANT, Role::Agent, "agent:note", RUN, ROOT);
    call(
        &p,
        &agent,
        "capture_event",
        json!({
            "event_id": "child-event", "label_skill": "note", "title": "child",
            "provenance": {"runner": {"root_event_id": ROOT}}
        }),
    )
    .await;
    let child = call(
        &p,
        &admin,
        "list_events",
        json!({"event_id": "child-event"}),
    )
    .await;
    assert_eq!(child["events"][0]["root_event_id"], ROOT, "{child}");
    for event in [ROOT, "child-event"] {
        let mut args = draft_args(event);
        args["event_id"] = json!(event);
        let result = call(&p, &agent, "create_draft", args).await;
        assert_eq!(result["ok"], true, "event {event}: {result}");
        assert_eq!(result["draft"]["event_id"], event, "{result}");
        let discarded = call(
            &p,
            &agent,
            "discard_draft",
            json!({
                "draft_id": result["draft"]["draft_id"], "reason": "next case"
            }),
        )
        .await;
        assert_eq!(discarded["ok"], true, "{discarded}");
    }
}

#[tokio::test]
async fn a_configured_role_requires_a_signed_run_to_propose_a_draft() {
    let p = start_with(ConfigOverrides {
        role_requires_run: Some("app:worker".to_owned()),
        ..Default::default()
    })
    .await;
    let ordinary = p.mint_token_with_groups(TENANT, "worker", &["app:worker"], false);
    let mut unbound = draft_args("unbound");
    unbound["run_id"] = json!(RUN);
    unbound["root_event_id"] = json!(ROOT);
    unbound["event_id"] = json!(ROOT);
    let spoofed = call(&p, &ordinary, "create_draft", unbound).await;
    assert_eq!(
        spoofed["issues"][0]["code"], "invalid_argument",
        "{spoofed}"
    );
    let refused = call(&p, &ordinary, "create_draft", draft_args("unbound")).await;
    assert_eq!(refused["ok"], false, "{refused}");
    assert_eq!(refused["issues"][0]["code"], "run_required", "{refused}");

    // An ordinary role remains unaffected; this is not a global ban on personal drafts.
    let human = p.mint_token(TENANT, Role::Agent);
    let personal = call(&p, &human, "create_draft", draft_args("personal")).await;
    assert_eq!(personal["ok"], true, "{personal}");
    assert_eq!(
        call(
            &p,
            &human,
            "discard_draft",
            json!({
                "draft_id": personal["draft"]["draft_id"]
            })
        )
        .await["ok"],
        true
    );
    // Same role, with verified run claims: a successful draft retains the root's requester.
    let agent = p.mint_token_for_run(TENANT, Role::Agent, "agent:worker", RUN, ROOT);
    let agent = p.resign_token_with_claim(&agent, "roles", json!(["app:worker"]));
    let mut args = draft_args("bound");
    args["event_id"] = json!(ROOT);
    let created = call(&p, &agent, "create_draft", args).await;
    assert_eq!(created["ok"], true, "{created}");
    assert_eq!(created["draft"]["run_id"], RUN, "{created}");
    assert_eq!(
        created["draft"]["requested_by"], "test:requester",
        "{created}"
    );
}

#[tokio::test]
async fn a_required_run_role_cannot_mint_its_own_workbench_run() {
    let p = start_with(ConfigOverrides {
        signing: true,
        role_requires_run: Some("app:worker".to_owned()),
        ..Default::default()
    })
    .await;
    let token = p.mint_token_with_groups(TENANT, "worker", &["app:worker"], false);
    let body: Value = reqwest::Client::new()
        .post(p.mcp_url())
        .bearer_auth(token)
        .json(
            &json!({"jsonrpc":"2.0", "id":1, "method":"tools/call", "params":{
                "name":"mint_agent_token", "arguments":{"skill":"note", "root_event_id":ROOT}
            }}),
        )
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(body["error"]["data"]["code"], "run_required", "{body}");
}
