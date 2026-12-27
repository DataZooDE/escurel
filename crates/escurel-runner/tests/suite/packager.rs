//! DoD test for issue #150: the context packager turns a `Trigger` into a
//! `TaskContext` ("skill body = instructions, `/mcp` = tools"), end to end
//! with **no mocks** — a real `escurel` gateway process, a real
//! `escurel-client::Client`, real `resolve`/`expand`/`list_events` over
//! `/mcp`, real `FixtureBuilder` + `capture_event` data.
//!
//! Flow:
//! 1. Spawn a real gateway (`EscurelProcess`, TestIssuer auth) seeded via
//!    `FixtureBuilder` with a recognizable **skill** page body and an
//!    **instance** page body.
//! 2. `capture_event` a real event labelled with that skill against the
//!    gateway over `/mcp`, then `assign_event` it to the seeded instance.
//! 3. Build a real `escurel-client::Client` with a minted agent bearer and
//!    a `RunnerConfig` pointed at the gateway.
//! 4. Build the `Trigger` (label_skill = seeded skill, instance_page_id =
//!    seeded instance, the real event_id/title/body) and call
//!    `package(&trigger, &client, &cfg, Some(&tokens), None)`.
//! 5. Assert the packaged `TaskContext`:
//!    - `instructions` contains the seeded **skill body text** (fetched via
//!      real resolve→expand), the task framing, and the event title/body;
//!    - `input` contains the seeded **instance content** (real expand);
//!    - `mcp_endpoint` ends with `/mcp`;
//!    - `allowed_tools` includes `update_page` + `assign_event`.

use escurel_client::{Client, SecretString};
use escurel_runner_core::{Lineage, RunGrant, RunnerConfig, Trigger, package};
use escurel_test_support::{
    AuthMode, ConfigOverrides, EscurelProcess, FixtureBuilder, Opts, Role, WriteAclMode,
};
use escurel_types::WorkflowProvenance;
use serde_json::{Value, json};

const TENANT: &str = "acme";
const SKILL: &str = "customer";
const SKILL_BODY: &str = "---\nkind: skill\nid: customer\nautonomy: auto\n---\n# customer\n\nUNIQUE_SKILL_MARKER fold the event into a customer instance.\n";
const INSTANCE_ID: &str = "globex";
const INSTANCE_BODY: &str = "---\nkind: instance\nid: globex\nskill: customer\n---\n# Globex\n\nUNIQUE_INSTANCE_MARKER current account state.\n";

/// Call an MCP tool over `/mcp` with a freshly minted bearer; return the
/// JSON-RPC `result`.
async fn call_mcp(p: &EscurelProcess, role: Role, name: &str, args: Value) -> Value {
    let token = p.mint_token(TENANT, role);
    let resp = reqwest::Client::new()
        .post(p.mcp_url())
        .header("authorization", format!("Bearer {token}"))
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": name, "arguments": args },
        }))
        .send()
        .await
        .expect("post /mcp");
    assert_eq!(resp.status(), 200, "http status");
    let body: Value = resp.json().await.unwrap();
    assert!(body.get("error").is_none(), "tool {name} error: {body}");
    let result = body["result"].clone();
    result.get("structuredContent").cloned().unwrap_or(result)
}

#[tokio::test]
async fn packages_skill_body_as_instructions_with_event_and_instance() {
    // 1. Real gateway with a recognizable skill + instance fixture.
    let gateway = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: ConfigOverrides { write_acl: Some(WriteAclMode::Enforce), ..Default::default() },
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill(SKILL, SKILL_BODY.replace("autonomy: auto", "autonomy: auto\nacl:\n  create: [escurel:agent]\n  update: [escurel:agent]"))
                .instance(SKILL, INSTANCE_ID, INSTANCE_BODY)
                .done(),
        ),
    })
    .await;

    let instance_page_id = format!("markdown/instances/{SKILL}/{INSTANCE_ID}.md");

    // 2. Capture a real event labelled with the skill, then assign it to the
    //    seeded instance so its history is non-empty.
    let captured = call_mcp(
        &gateway,
        Role::Agent,
        "capture_event",
        json!({
            "source": "manual",
            "mime": "text/plain",
            "label_skill": SKILL,
            "title": "EVENT_TITLE_MARKER renewal",
            "body": "EVENT_BODY_MARKER customer wants to renew"
        }),
    )
    .await;
    let event_id = captured["event_id"]
        .as_str()
        .expect("capture_event returns an event_id")
        .to_owned();

    call_mcp(
        &gateway,
        Role::Agent,
        "assign_event",
        json!({ "event_id": event_id, "instance_page_id": instance_page_id }),
    )
    .await;

    // 3. Real client + config pointed at the gateway.
    let token = gateway.mint_token(TENANT, Role::Agent);
    let client = Client::connect(gateway.base_url(), SecretString::from(token.clone()))
        .await
        .expect("connect client");

    let cfg = RunnerConfig::from_env_with(|key| match key {
        "ESCUREL_RUNNER_GATEWAY_URL" => Some(gateway.base_url().to_owned()),
        "ESCUREL_RUNNER_TENANT" => Some(TENANT.to_owned()),
        "ESCUREL_RUNNER_TOKEN" => Some(token.clone()),
        _ => None,
    })
    .expect("config");

    // 4. Build the trigger and package it.
    let trigger = Trigger {
        manual: None,
        is_system: false,
        chat: None,
        agent: None,
        tenant: TENANT.to_owned(),
        event_id: event_id.clone(),
        label_skill: SKILL.to_owned(),
        instance_page_id: Some(instance_page_id.clone()),
        lineage: Lineage::root(event_id.clone()),
        workflow: None,
        content_hash: None,
    };

    let tokens = escurel_runner_core::TokenSource::Static(cfg.token.clone().expect("token"));
    let ctx = package(&trigger, &client, &cfg, Some(&tokens), None, RunGrant::Wide)
        .await
        .expect("package the trigger");

    // Capture in the real durable ledger, then edit the live skill between attempts.
    let contract = escurel_runner_core::skill_contract(&client, SKILL)
        .await
        .unwrap()
        .unwrap();
    let policy = escurel_runner_core::RunPolicy {
        skill: contract,
        harness: "echo".into(),
        model: Some("test-model".into()),
        thinking: None,
        agent: None,
    };
    assert!(
        !serde_json::to_string(&policy)
            .unwrap()
            .contains(ctx.token_str())
    );
    assert!(!format!("{policy:?}").contains("UNIQUE_SKILL_MARKER"));
    let dir = escurel_test_support::private_tempdir().unwrap();
    let path = dir.path().join("private/run.duckdb");
    let ledger = escurel_runner_core::Ledger::open(&path).unwrap();
    let escurel_runner_core::LedgerDecision::Created(run_id) = ledger.begin_run(&trigger).unwrap()
    else {
        panic!("new run")
    };
    ledger.capture_policy(run_id.as_str(), &policy).unwrap();
    drop(ledger);
    let ledger = escurel_runner_core::Ledger::open(&path).unwrap();
    let restored = ledger.policy(run_id.as_str()).unwrap().unwrap();
    assert_eq!(restored, policy, "restart must retain the captured policy");
    assert!(ledger.policy("legacy-run").unwrap().is_none());
    let edited = SKILL_BODY
        .replace("UNIQUE_SKILL_MARKER", "CHANGED_SKILL_MARKER")
        .replace("autonomy: auto", "autonomy: review");
    call_mcp(
        &gateway,
        Role::Admin,
        "update_page",
        json!({
            "page_id": "markdown/skills/customer.md", "content": edited
        }),
    )
    .await;
    let retried = escurel_runner_core::package_captured(
        &trigger,
        &client,
        &cfg,
        Some(&tokens),
        None,
        RunGrant::Wide,
        restored.skill.instructions.as_ref(),
    )
    .await
    .unwrap();
    assert!(retried.instructions.contains("UNIQUE_SKILL_MARKER"));
    assert!(!retried.instructions.contains("CHANGED_SKILL_MARKER"));
    assert_eq!(retried.autonomy, escurel_runner_core::Autonomy::Auto);
    let fresh = package(&trigger, &client, &cfg, Some(&tokens), None, RunGrant::Wide)
        .await
        .unwrap();
    assert!(fresh.instructions.contains("CHANGED_SKILL_MARKER"));
    assert_eq!(fresh.autonomy, escurel_runner_core::Autonomy::Review);
    ledger
        .mark(&run_id, escurel_runner_core::RunStatus::Failed)
        .unwrap();
    ledger.retry_run(run_id.as_str()).unwrap();
    let successor = ledger.get_run(TENANT, &trigger.event_id).unwrap().unwrap();
    assert_eq!(
        ledger.predecessor(&successor.run_id).unwrap().as_deref(),
        Some(run_id.as_str())
    );
    assert!(
        ledger.policy(&successor.run_id).unwrap().is_none(),
        "explicit retry captures current policy"
    );
    assert_eq!(
        ledger.policy(run_id.as_str()).unwrap(),
        Some(policy),
        "retry retains prior run's audit"
    );

    // The edit removed the skill's write grant. A captured prompt never preserves
    // revoked authorization, even using a token minted before that edit.
    let old_run_client = Client::connect(
        gateway.base_url(),
        SecretString::from(ctx.token_str().to_owned()),
    )
    .await
    .unwrap();
    let revoked = old_run_client
        .update_page(escurel_client::UpdatePageRequest {
            page_id: instance_page_id.clone(),
            content: INSTANCE_BODY.to_owned(),
            ..Default::default()
        })
        .await;
    assert!(
        revoked.is_err() || revoked.as_ref().is_ok_and(|r| !r.ok),
        "current gateway ACL must reject the old run token: {revoked:?}"
    );

    // 5a. Instructions carry the real skill body + task framing + event.
    assert!(
        ctx.instructions.contains("UNIQUE_SKILL_MARKER"),
        "instructions must contain the resolved+expanded skill body: {}",
        ctx.instructions
    );
    assert!(
        ctx.instructions.contains(SKILL),
        "instructions must name the skill in the task framing: {}",
        ctx.instructions
    );
    assert!(
        ctx.instructions.contains("EVENT_TITLE_MARKER"),
        "instructions name the event by title — a cheap, bounded reference: {}",
        ctx.instructions
    );
    // The event BODY must NOT be here. The instructions become
    // `claude --append-system-prompt <string>`, and Linux caps a single argv
    // string at 32 pages; a 220 KB meeting transcript here made `spawn` fail
    // with E2BIG and the event permanently undispatchable.
    assert!(
        !ctx.instructions.contains("EVENT_BODY_MARKER"),
        "the event body must NOT ride in the instructions: {}",
        ctx.instructions
    );

    // 5b. Input carries the data: the event payload and the instance state.
    assert!(
        ctx.input.contains("EVENT_BODY_MARKER"),
        "input must carry the event body: {}",
        ctx.input
    );
    assert!(
        ctx.input.contains("UNIQUE_INSTANCE_MARKER"),
        "input must contain the expanded instance state: {}",
        ctx.input
    );

    // 5c. Toolset pointer: /mcp endpoint + the write-capable tools.
    assert!(
        ctx.mcp_endpoint.ends_with("/mcp"),
        "mcp_endpoint must end with /mcp: {}",
        ctx.mcp_endpoint
    );
    assert!(
        ctx.allowed_tools.iter().any(|t| t == "update_page"),
        "allowed_tools must include update_page: {:?}",
        ctx.allowed_tools
    );
    assert!(
        ctx.allowed_tools.iter().any(|t| t == "assign_event"),
        "allowed_tools must include assign_event: {:?}",
        ctx.allowed_tools
    );

    // The minted scoped token must be usable: a fresh client built from it
    // can read the gateway over the same /mcp.
    let scoped = Client::connect(
        gateway.base_url(),
        SecretString::from(ctx.token_str().to_owned()),
    )
    .await
    .expect("connect with the packaged scoped token");
    let resolved = scoped
        .resolve(escurel_client::ResolveRequest {
            wikilink: format!("[[{SKILL}]]"),
            ..Default::default()
        })
        .await
        .expect("resolve with scoped token");
    assert!(
        resolved.exists,
        "packaged token must be a usable agent token"
    );
}

#[tokio::test]
async fn workflow_step_trigger_is_packaged_without_the_event_surface() {
    // Injection containment (§7): a workflow-step trigger (its `provenance`
    // carries a workflow block) is packaged with the narrowed tool surface —
    // it may write its produces instance but is denied `capture_event` /
    // `assign_event`, so an agent reading untrusted fetched content cannot
    // emit an event to steer the run. A non-workflow trigger keeps the full
    // surface (asserted by the sibling test above).
    let instance_id = "acme-corp";
    let instance_page_id = format!("markdown/instances/{SKILL}/{instance_id}.md");
    let gateway = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill(SKILL, SKILL_BODY)
                .instance(
                    SKILL,
                    instance_id,
                    "---\nkind: instance\nskill: customer\nid: acme-corp\n---\n# Acme\n",
                )
                .done(),
        ),
        ..Default::default()
    })
    .await;

    let token = gateway.mint_token(TENANT, Role::Agent);
    let client = Client::connect(gateway.base_url(), SecretString::from(token.clone()))
        .await
        .expect("connect client");
    let cfg = RunnerConfig::from_env_with(|key| match key {
        "ESCUREL_RUNNER_GATEWAY_URL" => Some(gateway.base_url().to_owned()),
        "ESCUREL_RUNNER_TENANT" => Some(TENANT.to_owned()),
        "ESCUREL_RUNNER_TOKEN" => Some(token.clone()),
        _ => None,
    })
    .expect("config");

    let trigger = Trigger {
        manual: None,
        is_system: false,
        chat: None,
        agent: None,
        tenant: TENANT.to_owned(),
        event_id: "STEP-EVT".to_owned(),
        label_skill: SKILL.to_owned(),
        instance_page_id: Some(instance_page_id),
        lineage: Lineage::root("STEP-EVT"),
        workflow: Some(WorkflowProvenance {
            run: "markdown/instances/workflow-run/r1.md".to_owned(),
            wf_skill: "deep-research".to_owned(),
            phase: "extract".to_owned(),
            step: "STEP-EVT".to_owned(),
            ..Default::default()
        }),
        content_hash: None,
    };

    let tokens = escurel_runner_core::TokenSource::Static(cfg.token.clone().expect("token"));
    let ctx = package(&trigger, &client, &cfg, Some(&tokens), None, RunGrant::Wide)
        .await
        .expect("package the workflow-step trigger");

    assert!(
        ctx.allowed_tools.iter().any(|t| t == "update_page"),
        "a step may still write its produces instance: {:?}",
        ctx.allowed_tools
    );
    for denied in ["capture_event", "assign_event"] {
        assert!(
            !ctx.allowed_tools.iter().any(|t| t == denied),
            "a workflow step must be denied {denied}: {:?}",
            ctx.allowed_tools
        );
    }
    gateway.shutdown().await;
}
