//! `autonomy:` is ENFORCED at the gateway (owner decision, 2026-10-04) for MACHINE callers: a direct
//! write by a token minted for an agent run (`run_id` / `skill` / `act.sub` claims) to an instance of a
//! skill that declares `autonomy: review` or `confirm` does not land. It becomes an open draft and the
//! answer says so (`held_for_review`, the shape `create_draft` answers). A person on a plain agent-role
//! token, an admin, `autonomy: auto` skills and skills that declare nothing write directly, as before; an
//! unrecognised value fails toward holding; PROMOTING a held draft always lands.
//!
//! Real gateway over HTTP with a real verifier (test issuer), real DuckDB, real tokens.

use escurel_test_support::{AuthMode, ConfigOverrides, EscurelProcess, FixtureBuilder, Opts, Role};
use serde_json::{Value, json};

const TENANT: &str = "acme";

fn skill(id: &str, autonomy: Option<&str>) -> String {
    let a = autonomy
        .map(|a| format!("autonomy: {a}\n"))
        .unwrap_or_default();
    format!("---\nkind: skill\nid: {id}\ndescription: {id}.\n{a}---\n# {id}\n")
}

fn instance(skill: &str, id: &str, note: &str) -> String {
    format!("---\nkind: instance\nskill: {skill}\nid: {id}\n---\n# {id}\n\n{note}\n")
}

async fn start() -> EscurelProcess {
    start_with(ConfigOverrides::default()).await
}

/// With the CRDT backend a deployment has, so pages carry real versions.
async fn start_versioned() -> EscurelProcess {
    start_with(ConfigOverrides {
        live_crdt: true,
        ..Default::default()
    })
    .await
}

async fn start_with(config_overrides: ConfigOverrides) -> EscurelProcess {
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides,
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill("triage", skill("triage", Some("review")).as_str())
                .skill("payment", skill("payment", Some("confirm")).as_str())
                .skill("draftbot", skill("draftbot", Some("auto")).as_str())
                .skill("note", skill("note", None).as_str())
                .skill("broken", skill("broken", Some("atuo")).as_str())
                .instance(
                    "triage",
                    "t0",
                    instance("triage", "t0", "BASELINE").as_str(),
                )
                .done(),
        ),
    })
    .await;
    // The run tokens these tests mint name these roots (`run_root_unavailable` otherwise).
    p.capture_run_roots(TENANT, "test:requester", &["root-1"])
        .await;
    p
}

async fn call(p: &EscurelProcess, token: &str, name: &str, args: Value) -> Value {
    let body: Value = reqwest::Client::new()
        .post(p.mcp_url())
        .header("authorization", format!("Bearer {token}"))
        .json(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                       "params": { "name": name, "arguments": args } }))
        .send()
        .await
        .expect("post")
        .json()
        .await
        .expect("json");
    assert!(body.get("error").is_none(), "{name}: {body}");
    body["result"]["structuredContent"].clone()
}

fn page(skill: &str, id: &str) -> String {
    format!("markdown/instances/{skill}/{id}.md")
}

/// A token minted for an agent RUN: the shape the runner hands an agent.
fn machine(p: &EscurelProcess) -> String {
    p.mint_token_for_run(TENANT, Role::Agent, "agent:triage", "run-1", "root-1")
}

/// A person on an ordinary agent-role token (the extension, the CLI).
fn human(p: &EscurelProcess) -> String {
    p.mint_token(TENANT, Role::Agent)
}

#[tokio::test]
async fn a_machine_write_to_a_review_skill_is_held_as_a_draft_and_the_page_does_not_move() {
    let p = start().await;
    let agent = machine(&p);
    let r = call(
        &p,
        &agent,
        "update_page",
        json!({ "page_id": page("triage", "t0"), "content": instance("triage", "t0", "AGENT EDIT") }),
    )
    .await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(
        r["held_for_review"], true,
        "the response says it was held: {r}"
    );
    assert_eq!(r["draft"]["status"], "open", "{r}");
    assert_eq!(r["draft"]["target_page_id"], page("triage", "t0"), "{r}");
    let now = call(
        &p,
        &agent,
        "expand",
        json!({ "page_id": page("triage", "t0") }),
    )
    .await;
    assert!(now["body"].as_str().unwrap().contains("BASELINE"), "{now}");
    assert!(
        !now["body"].as_str().unwrap().contains("AGENT EDIT"),
        "{now}"
    );
    let drafts = call(&p, &agent, "list_drafts", json!({})).await;
    assert_eq!(drafts["drafts"].as_array().unwrap().len(), 1, "{drafts}");
    // `confirm` holds too, and creating a new page is a write like any other.
    let c = call(
        &p,
        &agent,
        "update_page",
        json!({ "page_id": page("payment", "p1"), "content": instance("payment", "p1", "new") }),
    )
    .await;
    assert_eq!(c["held_for_review"], true, "{c}");
}

#[tokio::test]
async fn a_person_an_admin_auto_and_unset_skills_keep_landing_directly() {
    let p = start().await;
    let agent = machine(&p);
    let admin = p.mint_token(TENANT, Role::Admin);
    // A person on a plain agent-role token and an admin land a review-skill write.
    for (tok, note) in [(human(&p), "PERSON EDIT"), (admin.clone(), "ADMIN EDIT")] {
        let a = call(
            &p,
            &tok,
            "update_page",
            json!({ "page_id": page("triage", "t0"), "content": instance("triage", "t0", note) }),
        )
        .await;
        assert_eq!(a["ok"], true, "{note}: {a}");
        assert!(a.get("held_for_review").is_none(), "{note}: {a}");
    }
    // A machine lands where the skill is `auto` or declares nothing.
    for (sk, id) in [("draftbot", "d1"), ("note", "n1")] {
        let r = call(
            &p,
            &agent,
            "update_page",
            json!({ "page_id": page(sk, id), "content": instance(sk, id, "x") }),
        )
        .await;
        assert_eq!(r["ok"], true, "{sk}: {r}");
        assert!(r.get("held_for_review").is_none(), "{sk}: {r}");
        assert!(r["new_version"].is_string(), "{sk}: it landed: {r}");
    }
    // A SKILL page is the gate's own configuration: a machine's edit of it is held too (a person's
    // lands). See `autonomy_hardening`.
    let s = call(
        &p,
        &human(&p),
        "update_page",
        json!({ "page_id": "markdown/skills/fresh.md", "content": skill("fresh", Some("review")) }),
    )
    .await;
    assert_eq!(s["ok"], true, "{s}");
    assert!(s.get("held_for_review").is_none(), "{s}");
}

#[tokio::test]
async fn an_unrecognised_autonomy_value_fails_toward_holding() {
    let p = start().await;
    let r = call(
        &p,
        &machine(&p),
        "update_page",
        json!({ "page_id": page("broken", "b1"), "content": instance("broken", "b1", "x") }),
    )
    .await;
    assert_eq!(
        r["held_for_review"], true,
        "a typo must never read as `auto`: {r}"
    );
}

#[tokio::test]
async fn promoting_a_held_draft_lands_it_when_a_person_approves_and_never_when_the_agent_does() {
    let p = start().await;
    let agent = machine(&p);
    let held = call(
        &p,
        &agent,
        "update_page",
        json!({ "page_id": page("triage", "t0"), "content": instance("triage", "t0", "TO APPROVE") }),
    )
    .await;
    let id = held["draft"]["draft_id"].as_str().unwrap().to_owned();
    // The agent cannot approve its own held write ...
    let own = call(&p, &agent, "promote_draft", json!({ "draft_id": id })).await;
    assert_eq!(own["ok"], false, "{own}");
    // ... and a person's promotion re-enters the write path and must LAND, not be held again.
    let done = call(&p, &human(&p), "promote_draft", json!({ "draft_id": id })).await;
    assert_eq!(done["ok"], true, "{done}");
    let now = call(
        &p,
        &agent,
        "expand",
        json!({ "page_id": page("triage", "t0") }),
    )
    .await;
    assert!(
        now["body"].as_str().unwrap().contains("TO APPROVE"),
        "{now}"
    );
    let drafts = call(&p, &agent, "list_drafts", json!({})).await;
    assert!(drafts["drafts"].as_array().unwrap().is_empty(), "{drafts}");
}

#[tokio::test]
async fn a_machine_cannot_move_or_delete_a_review_page_but_a_person_can() {
    let p = start().await;
    let agent = machine(&p);
    let del = call(
        &p,
        &agent,
        "delete_page",
        json!({ "page_id": page("triage", "t0") }),
    )
    .await;
    assert_eq!(del["ok"], false, "{del}");
    assert_eq!(del["issues"][0]["code"], "review_required", "{del}");
    let mv = call(
        &p,
        &agent,
        "move_page",
        json!({ "from": page("triage", "t0"), "to": page("triage", "t9") }),
    )
    .await;
    assert_eq!(mv["issues"][0]["code"], "review_required", "{mv}");
    // Still there.
    let still = call(
        &p,
        &agent,
        "expand",
        json!({ "page_id": page("triage", "t0") }),
    )
    .await;
    assert!(still["page"].is_object(), "{still}");
    // A person deletes it.
    let gone = call(
        &p,
        &human(&p),
        "delete_page",
        json!({ "page_id": page("triage", "t0") }),
    )
    .await;
    assert_eq!(gone["ok"], true, "{gone}");
}

async fn t0(p: &EscurelProcess, token: &str) -> Value {
    call(
        p,
        token,
        "expand",
        json!({ "page_id": page("triage", "t0"), "raw": true }),
    )
    .await
}

/// The agent reads t0, then a person's edit lands on it. Returns (what the agent read, the head).
async fn read_then_moved(p: &EscurelProcess) -> (Value, Value) {
    let person = human(p);
    // A write first, so the version the agent reads has a snapshot behind it.
    let first = call(
        p,
        &person,
        "update_page",
        json!({ "page_id": page("triage", "t0"), "content": instance("triage", "t0", "AS READ") }),
    )
    .await;
    assert_eq!(first["ok"], true, "{first}");
    let read = t0(p, &person).await;
    let edit = call(
        p,
        &person,
        "update_page",
        json!({ "page_id": page("triage", "t0"), "content": instance("triage", "t0", "HUMAN EDIT") }),
    )
    .await;
    assert_eq!(edit["ok"], true, "{edit}");
    (read, t0(p, &person).await)
}

async fn held_stale(p: &EscurelProcess, base: Value) -> Value {
    let mut args = json!({ "page_id": page("triage", "t0"),
                           "content": instance("triage", "t0", "AGENT EDIT") });
    for (k, v) in base.as_object().unwrap() {
        args[k] = v.clone();
    }
    call(p, &machine(p), "update_page", args).await
}

#[tokio::test]
async fn held_update_preserves_callers_stale_base_sha256() {
    let p = start_versioned().await;
    let (read, head) = read_then_moved(&p).await;
    let held = held_stale(&p, json!({ "base_sha256": read["content_sha256"] })).await;
    assert_eq!(held["held_for_review"], true, "{held}");
    assert_eq!(
        held["draft"]["base_sha256"], read["content_sha256"],
        "{held}"
    );
    let id = held["draft"]["draft_id"].clone();
    let diff = call(&p, &human(&p), "diff_draft", json!({ "draft_id": id })).await;
    assert_eq!(diff["base_moved"], true, "{diff}");
    let done = call(&p, &human(&p), "promote_draft", json!({ "draft_id": id })).await;
    assert_eq!(done["ok"], false, "{done}");
    assert_eq!(done["issues"][0]["code"], "conflict", "{done}");
    assert_eq!(t0(&p, &human(&p)).await["content"], head["content"]);
}

#[tokio::test]
async fn held_update_with_a_stale_base_version_records_the_bytes_it_names() {
    let p = start_versioned().await;
    let (read, head) = read_then_moved(&p).await;
    let held = held_stale(&p, json!({ "base_version": read["version"] })).await;
    assert_eq!(held["held_for_review"], true, "{held}");
    assert_eq!(
        held["draft"]["base_sha256"], read["content_sha256"],
        "{held}"
    );
    let id = held["draft"]["draft_id"].clone();
    let done = call(&p, &human(&p), "promote_draft", json!({ "draft_id": id })).await;
    assert_eq!(done["issues"][0]["code"], "conflict", "{done}");
    assert_eq!(t0(&p, &human(&p)).await["content"], head["content"]);

    // A version nothing is stored for cannot say what the caller read.
    call(&p, &human(&p), "discard_draft", json!({ "draft_id": id })).await;
    let gone = held_stale(&p, json!({ "base_version": "v999" })).await;
    assert_eq!(gone["ok"], false, "{gone}");
    assert_eq!(gone["issues"][0]["code"], "conflict", "{gone}");
}

#[tokio::test]
async fn held_update_with_require_exact_base_conflicts_immediately() {
    let p = start_versioned().await;
    let (read, head) = read_then_moved(&p).await;
    let r = held_stale(
        &p,
        json!({ "base_version": read["version"], "require_exact_base": true }),
    )
    .await;
    assert_eq!(r["ok"], false, "{r}");
    assert_eq!(r["issues"][0]["code"], "conflict", "{r}");
    assert_eq!(r["head_sha256"], head["content_sha256"], "{r}");
    let drafts = call(&p, &human(&p), "list_drafts", json!({})).await;
    assert!(drafts["drafts"].as_array().unwrap().is_empty(), "{drafts}");
    // A current base is held as usual.
    let ok = held_stale(
        &p,
        json!({ "base_version": head["version"], "require_exact_base": true }),
    )
    .await;
    assert_eq!(ok["held_for_review"], true, "{ok}");
    assert_eq!(ok["draft"]["base_sha256"], head["content_sha256"], "{ok}");
}
