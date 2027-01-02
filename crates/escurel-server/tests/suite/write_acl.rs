//! Deterministic per-instance WRITE ACL, enforced at the MCP boundary
//! over real HTTP — symmetric to `instance_acl.rs` (reads). Only the
//! resolved owner (or admin) may mutate an owner-private instance;
//! public / no-`owner_field` instances are admin-write-only. The
//! `ESCUREL_WRITE_ACL` mode gates it: `Off` = legacy (no check),
//! `Enforce` = reject. No LLM, no agent in the decision.

use escurel_server::WriteAclMode;
use escurel_test_support::{AuthMode, ConfigOverrides, EscurelProcess, FixtureBuilder, Opts, Role};
use serde_json::{Value, json};

const TENANT: &str = "stuttgart-ai";
const ALICE: &str = "whatsapp:111";
const BOB: &str = "whatsapp:222";

const MEMBER_SKILL: &str = "---\nkind: skill\nid: community_member\n\
    description: A member.\nvisibility: owner\nowner_field: credential\n---\n# community_member\n";
const TALK_SKILL: &str = "---\nkind: skill\nid: talk\ndescription: A program item.\n\
    visibility: public\n---\n# talk\n";

const ALICE_MEMBER: &str = "---\nkind: instance\nskill: community_member\nid: alice\n\
    credential: \"whatsapp:111\"\n---\n# Alice\n";
const BOB_MEMBER: &str = "---\nkind: instance\nskill: community_member\nid: bob\n\
    credential: \"whatsapp:222\"\n---\n# Bob\n";
const KEYNOTE: &str =
    "---\nkind: instance\nskill: talk\nid: keynote\n---\n# Keynote\nDie Eröffnung.\n";

const ALICE_PAGE: &str = "markdown/instances/community_member/alice.md";
const KEYNOTE_PAGE: &str = "markdown/instances/talk/keynote.md";

async fn start(mode: WriteAclMode) -> EscurelProcess {
    start_with_mode(Some(mode)).await
}

/// The mode the product ships with (`WriteAclMode::default()`, what an unset `ESCUREL_WRITE_ACL`
/// parses to). The test gateway itself stays open unless a test passes a mode.
async fn start_default() -> EscurelProcess {
    start_with_mode(Some(WriteAclMode::default())).await
}

async fn start_with_mode(mode: Option<WriteAclMode>) -> EscurelProcess {
    EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: ConfigOverrides {
            write_acl: mode,
            ..Default::default()
        },
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill("community_member", MEMBER_SKILL)
                .skill("talk", TALK_SKILL)
                .instance("community_member", "alice", ALICE_MEMBER)
                .instance("community_member", "bob", BOB_MEMBER)
                .instance("talk", "keynote", KEYNOTE)
                .done(),
        ),
    })
    .await
}

/// `update_page` over MCP-over-HTTP with `token`; returns `structuredContent`
/// (the `{ok, issues}` shape). Panics on a JSON-RPC error envelope.
async fn update(p: &EscurelProcess, token: &str, page_id: &str, content: &str) -> Value {
    let resp = reqwest::Client::new()
        .post(p.mcp_url())
        .header("authorization", format!("Bearer {token}"))
        .json(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": "update_page",
                "arguments": { "page_id": page_id, "content": content } },
        }))
        .send()
        .await
        .expect("post");
    assert_eq!(resp.status(), 200, "http status");
    let body: Value = resp.json().await.unwrap();
    assert!(body.get("error").is_none(), "update_page error: {body}");
    body["result"]["structuredContent"].clone()
}

// Alice's member page with a tweaked body — same owner (credential).
const ALICE_MEMBER_EDIT: &str = "---\nkind: instance\nskill: community_member\nid: alice\n\
    credential: \"whatsapp:111\"\n---\n# Alice\nEdited by the owner.\n";
// A hijack attempt: rewrite alice's page, keeping her credential, by Bob.
// A create-for-other: a NEW member page owned by alice, written by Bob.
const NEW_MALLORY_AS_ALICE: &str = "---\nkind: instance\nskill: community_member\nid: mallory\n\
    credential: \"whatsapp:111\"\n---\n# Mallory\n";
const NEW_MALLORY_PAGE: &str = "markdown/instances/community_member/mallory.md";

#[tokio::test]
async fn owner_writes_own_instance() {
    let p = start(WriteAclMode::Enforce).await;
    let alice = p.mint_token_with_sub(TENANT, Role::Agent, ALICE);
    let r = update(&p, &alice, ALICE_PAGE, ALICE_MEMBER_EDIT).await;
    assert_eq!(r["ok"], json!(true), "alice may edit her own record: {r}");
}

#[tokio::test]
async fn non_owner_write_denied() {
    let p = start(WriteAclMode::Enforce).await;
    let bob = p.mint_token_with_sub(TENANT, Role::Agent, BOB);
    // Bob overwrites Alice's owner-private record → denied (no hijack).
    let r = update(&p, &bob, ALICE_PAGE, ALICE_MEMBER_EDIT).await;
    assert_eq!(r["ok"], json!(false), "bob must NOT overwrite alice: {r}");
    assert_eq!(r["issues"][0]["code"], json!("forbidden"), "{r}");
}

#[tokio::test]
async fn create_for_another_owner_denied() {
    let p = start(WriteAclMode::Enforce).await;
    let bob = p.mint_token_with_sub(TENANT, Role::Agent, BOB);
    // Bob creates a NEW record whose owner is alice → denied (no transfer).
    let r = update(&p, &bob, NEW_MALLORY_PAGE, NEW_MALLORY_AS_ALICE).await;
    assert_eq!(
        r["ok"],
        json!(false),
        "bob must NOT create an instance owned by alice: {r}"
    );
}

#[tokio::test]
async fn public_instance_write_is_admin_only() {
    let p = start(WriteAclMode::Enforce).await;
    let bob = p.mint_token_with_sub(TENANT, Role::Agent, BOB);
    // A public talk has no owner → only admin may write it.
    let edited = "---\nkind: instance\nskill: talk\nid: keynote\n---\n# Keynote\nHacked.\n";
    let r = update(&p, &bob, KEYNOTE_PAGE, edited).await;
    assert_eq!(
        r["ok"],
        json!(false),
        "a non-admin must NOT write a public talk: {r}"
    );
}

#[tokio::test]
async fn admin_writes_anything() {
    let p = start(WriteAclMode::Enforce).await;
    let admin = p.mint_token(TENANT, Role::Admin);
    // Admin edits alice's owner-private record AND a public talk.
    let r1 = update(&p, &admin, ALICE_PAGE, ALICE_MEMBER_EDIT).await;
    assert_eq!(r1["ok"], json!(true), "admin edits any member: {r1}");
    let edited = "---\nkind: instance\nskill: talk\nid: keynote\n---\n# Keynote\nCurated.\n";
    let r2 = update(&p, &admin, KEYNOTE_PAGE, edited).await;
    assert_eq!(r2["ok"], json!(true), "admin curates public talks: {r2}");
}

/// Raw `tools/call` returning the full JSON-RPC body — needed where the
/// expected outcome is an error envelope, which `update` panics on.
async fn call(p: &EscurelProcess, token: &str, tool: &str, args: Value) -> Value {
    let resp = reqwest::Client::new()
        .post(p.mcp_url())
        .header("authorization", format!("Bearer {token}"))
        .json(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": tool, "arguments": args },
        }))
        .send()
        .await
        .expect("post");
    assert_eq!(resp.status(), 200, "http status");
    resp.json().await.unwrap()
}

/// `purge_page` destroys the audit husk a soft delete retained — an
/// operator act, not an agent one. The dispatch arm must refuse an
/// agent-role token with `-32001` (admin required), exactly like the
/// other audit-destroying admin tools; admin then purges the husk.
#[tokio::test]
async fn purge_page_requires_admin_role() {
    let p = start(WriteAclMode::Enforce).await;
    let alice = p.mint_token_with_sub(TENANT, Role::Agent, ALICE);

    // Alice retracts her own page — allowed, leaves the archived husk.
    let del = call(&p, &alice, "delete_page", json!({ "page_id": ALICE_PAGE })).await;
    assert_eq!(
        del["result"]["structuredContent"]["ok"],
        json!(true),
        "owner retracts her own record: {del}"
    );

    // An agent token — even the page's owner — must not purge the husk.
    let purge = call(&p, &alice, "purge_page", json!({ "page_id": ALICE_PAGE })).await;
    assert_eq!(
        purge["error"]["code"],
        json!(-32001),
        "agent purge must be refused with admin-required: {purge}"
    );

    // Admin finishes the job.
    let admin = p.mint_token(TENANT, Role::Admin);
    let purged = call(&p, &admin, "purge_page", json!({ "page_id": ALICE_PAGE })).await;
    assert_eq!(
        purged["result"]["structuredContent"]["ok"],
        json!(true),
        "admin purges the archived husk: {purged}"
    );
}

#[tokio::test]
async fn off_mode_does_not_gate_writes() {
    // The same non-owner write that Enforce rejects must SUCCEED with the
    // flag off — proving the gate (not some other guard) is what blocks it.
    let p = start(WriteAclMode::Off).await;
    let bob = p.mint_token_with_sub(TENANT, Role::Agent, BOB);
    let r = update(&p, &bob, ALICE_PAGE, ALICE_MEMBER_EDIT).await;
    assert_eq!(
        r["ok"],
        json!(true),
        "off mode allows the legacy write: {r}"
    );
}

/// The out-of-the-box mode (no `ESCUREL_WRITE_ACL`, no override) must ENFORCE: a deployment that
/// never heard of the knob must not let any token rewrite someone else's instance.
#[tokio::test]
async fn the_default_mode_enforces() {
    let p = start_default().await;
    let bob = p.mint_token_with_sub(TENANT, Role::Agent, BOB);
    let r = update(&p, &bob, ALICE_PAGE, ALICE_MEMBER_EDIT).await;
    assert_eq!(
        r["ok"],
        json!(false),
        "default must refuse a non-owner write: {r}"
    );
    assert_eq!(r["issues"][0]["code"], json!("forbidden"), "{r}");
}

#[test]
fn an_unset_or_unknown_env_value_means_enforce() {
    assert_eq!(WriteAclMode::default(), WriteAclMode::Enforce);
    assert_eq!(WriteAclMode::parse(""), WriteAclMode::Enforce);
    assert_eq!(WriteAclMode::parse("nonsense"), WriteAclMode::Enforce);
    assert_eq!(WriteAclMode::parse("off"), WriteAclMode::Off);
    assert_eq!(WriteAclMode::parse(" LOG "), WriteAclMode::Log);
}

/// P1-1 end-to-end over real HTTP `/mcp` in team mode (`WriteAclMode::Enforce`):
/// Alice starts a real workflow operation (`start_operation`) whose plan produces
/// `supplier-watch`. Over real HTTP `/mcp`:
/// 1. Cross-skill attack into `secret-ledger` using Alice's `<run_slug>-scope-<12hex>.md`
///    is rejected (`forbidden`).
/// 2. Attack targeting `workflow-run` using `<run_slug>-scope-<12hex>.md` is rejected.
/// 3. Legitimate workflow-produced write into `supplier-watch` succeeds (`ok: true`).
/// 4. Foreign user Bob cannot overwrite Alice's produced page (`forbidden`).
/// 5. Once the run board records terminal status `succeeded`, Alice can no longer use
///    the workflow shortcut to write new produced pages under that run (`forbidden`).
#[tokio::test]
async fn workflow_produced_write_acl_enforced_over_http_mcp() {
    const WF_RUN_SKILL: &str = "---\nkind: skill\nid: workflow-run\ndescription: run board.\n\
        visibility: owner\nowner_field: requested_by\n\
        optional_frontmatter: [wf_skill, run_status, requested_by, requester_groups, idempotency_key, input]\n---\n# workflow-run\n";
    const WF_PLAN_SKILL: &str = "---\nkind: skill\nid: supplier-flow\ndescription: plan.\n\
        backend: {kind: workflow}\nrun_skill: workflow-run\n\
        phases: [{id: scope, produces: supplier-watch, fan_out: 1}]\n---\n# supplier-flow\n";
    const SUPPLIER_SKILL: &str = "---\nkind: skill\nid: supplier-watch\ndescription: produced output.\n---\n# supplier-watch\n";
    const SECRET_SKILL: &str = "---\nkind: skill\nid: secret-ledger\ndescription: admin-only target.\n---\n# secret-ledger\n";

    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: ConfigOverrides {
            write_acl: Some(WriteAclMode::Enforce),
            ..Default::default()
        },
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill("workflow-run", WF_RUN_SKILL)
                .skill("supplier-flow", WF_PLAN_SKILL)
                .skill("supplier-watch", SUPPLIER_SKILL)
                .skill("secret-ledger", SECRET_SKILL)
                .done(),
        ),
    })
    .await;

    let alice = p.mint_token_with_sub(TENANT, Role::Agent, ALICE);
    let bob = p.mint_token_with_sub(TENANT, Role::Agent, BOB);
    let admin = p.mint_token(TENANT, Role::Admin);

    let mcp_call = |token: &str, name: &str, args: Value| {
        let url = p.mcp_url();
        let token = token.to_owned();
        let name = name.to_owned();
        async move {
            let resp = reqwest::Client::new()
                .post(&url)
                .header("authorization", format!("Bearer {token}"))
                .json(&json!({
                    "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                    "params": { "name": name, "arguments": args }
                }))
                .send()
                .await
                .expect("post");
            assert_eq!(resp.status(), 200);
            let body: Value = resp.json().await.unwrap();
            assert!(body.get("error").is_none(), "{name}: {body}");
            body["result"]["structuredContent"].clone()
        }
    };

    // Alice starts a real workflow operation -> server creates her active run board.
    let started = mcp_call(
        &alice,
        "start_operation",
        json!({ "wf_skill": "supplier-flow", "input": "Check tier-1 suppliers" }),
    )
    .await;
    let op_id = started["operation_id"]
        .as_str()
        .expect("operation_id")
        .to_owned();
    let run_slug = op_id
        .strip_prefix("markdown/instances/workflow-run/")
        .and_then(|s| s.strip_suffix(".md"))
        .expect("operation_id shape");

    // 1. Cross-skill attack write into `secret-ledger` -> REJECTED (`forbidden`).
    let cross_page = format!("markdown/instances/secret-ledger/{run_slug}-scope-0123456789ab.md");
    let cross_md = format!(
        "---\nkind: instance\nskill: secret-ledger\nid: {run_slug}-scope-0123456789ab\n---\n# hijacked\n"
    );
    let r_cross = update(&p, &alice, &cross_page, &cross_md).await;
    assert_eq!(r_cross["ok"], json!(false), "cross-skill attack: {r_cross}");
    assert_eq!(
        r_cross["issues"][0]["code"],
        json!("forbidden"),
        "{r_cross}"
    );

    // 2. Attack write targeting `workflow-run` -> REJECTED (`forbidden`).
    let wfrun_page = format!("markdown/instances/workflow-run/{run_slug}-scope-0123456789ab.md");
    let wfrun_md = format!(
        "---\nkind: instance\nskill: workflow-run\nid: {run_slug}-scope-0123456789ab\n\
         requested_by: \"{BOB}\"\n---\n# forged board\n"
    );
    let r_wfrun = update(&p, &alice, &wfrun_page, &wfrun_md).await;
    assert_eq!(
        r_wfrun["ok"],
        json!(false),
        "workflow-run attack: {r_wfrun}"
    );
    assert_eq!(
        r_wfrun["issues"][0]["code"],
        json!("forbidden"),
        "{r_wfrun}"
    );

    // 3. Legitimate produced write into declared `supplier-watch` -> SUCCEEDS.
    let good_page = format!("markdown/instances/supplier-watch/{run_slug}-scope-0123456789ab.md");
    let good_md = format!(
        "---\nkind: instance\nskill: supplier-watch\nid: {run_slug}-scope-0123456789ab\n---\n# watch\n"
    );
    let r_good = update(&p, &alice, &good_page, &good_md).await;
    assert_eq!(
        r_good["ok"],
        json!(true),
        "legitimate produced write: {r_good}"
    );

    // 4. Bob cannot overwrite Alice's produced page -> REJECTED (`forbidden`).
    let r_bob = update(&p, &bob, &good_page, &good_md).await;
    assert_eq!(r_bob["ok"], json!(false), "bob overwrite: {r_bob}");
    assert_eq!(r_bob["issues"][0]["code"], json!("forbidden"), "{r_bob}");

    // 5. Runner/admin marks the operation `succeeded` via `escurel:run-status`.
    let status_ev = mcp_call(
        &admin,
        "capture_event",
        json!({
            "source": "escurel-runner",
            "label_skill": escurel_types::OPERATION_STATUS_LABEL,
            "instance_page_id": op_id,
            "title": "status: succeeded",
            "body": "",
            "provenance": { "run_status": "succeeded" },
        }),
    )
    .await;
    let status_ev_id = status_ev["event_id"].as_str().expect("status event_id");
    mcp_call(
        &admin,
        "assign_event",
        json!({ "event_id": status_ev_id, "instance_page_id": op_id }),
    )
    .await;

    // Post-completion produced write attempt by Alice -> REJECTED (`forbidden`).
    let post_page = format!("markdown/instances/supplier-watch/{run_slug}-scope-abcdef012345.md");
    let post_md = format!(
        "---\nkind: instance\nskill: supplier-watch\nid: {run_slug}-scope-abcdef012345\n---\n# stale\n"
    );
    let r_post = update(&p, &alice, &post_page, &post_md).await;
    assert_eq!(
        r_post["ok"],
        json!(false),
        "post-completion workflow write must be rejected: {r_post}"
    );
    assert_eq!(r_post["issues"][0]["code"], json!("forbidden"), "{r_post}");
}
