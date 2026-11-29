//! Governed skill improvement reuses capture events and held drafts.
//! Real gateway and DuckDB; no model-quality claim is made by these fixtures.
use escurel_test_support::{AuthMode, EscurelProcess, FixtureBuilder, Opts, Role};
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

async fn setup() -> (EscurelProcess, String) {
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: Some(FixtureBuilder::new().tenant(TENANT)
            .skill("note", SKILL)
            .skill("escurel-skill-improvement", "---\nkind: skill\nid: escurel-skill-improvement\n---\nPropose instruction changes from selected evidence.\n")
            .skill("escurel-evaluation-suite", "---\nkind: skill\nid: escurel-evaluation-suite\nvisibility: owner\nowner_field: owner\n---\nPrivate acceptance fixtures.\n")
            .instance("note", "source", "---\nkind: instance\nskill: note\nid: source\n---\n12 km\n")
            .instance("escurel-evaluation-suite", "note", SUITE_BODY).done()),
        ..Default::default()
    }).await;
    let admin = p.mint_token_with_sub(TENANT, Role::Admin, "reviewer");
    call(&p, &admin, "capture_event", json!({"event_id":ROOT,"label_skill":"note","instance_page_id":PAGE,"body":"Keep the units"})).await;
    let source_runner = p.mint_token_with_groups(TENANT, "runner", &["escurel:runner"], true);
    for title in ["run-started", "run-finished"] {
        call(
            &p,
            &source_runner,
            "capture_event",
            json!({
                "event_id":format!("run:{RUN}:{}", title.strip_prefix("run-").unwrap()),"kind":"system","source":"escurel-runner",
                "label_skill":"escurel:run","title":title,"instance_page_id":PAGE,"body":"{}",
                "provenance":{"runner":{"run_id":RUN,"root_event_id":ROOT,"event_id":ROOT,
                    "skill":"note","harness":"gemini","model":"gemini-fixture","status":"failed","runner_ledger_id":"source-ledger",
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

#[tokio::test]
async fn a_selected_run_binds_the_base_and_suite_and_reuses_the_open_request() {
    let (p, admin) = setup().await;
    let first = call(&p, &admin, "capture_event", request(RUN)).await;
    let binding = &first["provenance"]["skill_improvement"];
    assert_eq!(binding["base_sha256"], sha(SKILL), "{first}");
    assert_eq!(binding["suite_sha256"], sha(SUITE_BODY), "{first}");
    assert_eq!(binding["source_run_id"], RUN);
    let second = call(&p, &admin, "capture_event", request(RUN)).await;
    assert_eq!(
        second["event_id"], first["event_id"],
        "duplicate evidence must reuse the open request"
    );
    assert!(
        !first.to_string().contains("candidate_passes_all"),
        "holdout assertions must not enter the proposer event"
    );
}

#[tokio::test]
async fn a_missing_source_run_is_unavailable_instead_of_becoming_a_proposal() {
    let (p, admin) = setup().await;
    let r = rpc(&p, &admin, "capture_event", request("missing-run")).await;
    assert_eq!(r["error"]["data"]["code"], "improvement_unavailable", "{r}");
    let events = call(
        &p,
        &admin,
        "list_events",
        json!({"label_skill":"escurel-skill-improvement"}),
    )
    .await;
    assert_eq!(
        events["events"],
        json!([]),
        "a refused request must not be scheduled"
    );
}

#[tokio::test]
async fn improvement_requests_are_private_even_before_general_event_acl_rollout() {
    let (p, admin) = setup().await;
    let first = call(&p, &admin, "capture_event", request(RUN)).await;
    let reader = p.mint_token_with_sub(TENANT, Role::Agent, "other");
    let events = call(
        &p,
        &reader,
        "list_events",
        json!({"label_skill":"escurel-skill-improvement"}),
    )
    .await;
    assert!(
        !events
            .to_string()
            .contains(first["event_id"].as_str().unwrap()),
        "{events}"
    );
}

#[tokio::test]
async fn arbitrary_revision_or_budget_cannot_become_an_improvement_request() {
    let (p, admin) = setup().await;
    for patch in [
        json!({"max_attempts":100}),
        json!({"suite_page_id":PAGE}),
        json!({"source_run_id":"missing-run"}),
    ] {
        let mut req = request(RUN);
        for (key, value) in patch.as_object().unwrap() {
            req["provenance"]["skill_improvement"][key] = value.clone();
        }
        let result = rpc(&p, &admin, "capture_event", req).await;
        assert_eq!(
            result["error"]["data"]["code"], "improvement_unavailable",
            "{result}"
        );
    }
}

async fn candidate(p: &EscurelProcess, owner: &str, content: &str) -> (Value, String, String) {
    let request = call(p, owner, "capture_event", request(RUN)).await;
    let runner = p.mint_token_with_groups(TENANT, "runner", &["escurel:runner"], true);
    let draft = call(
        p,
        &runner,
        "create_draft",
        json!({"target_page_id":SKILL_PAGE,"content":content,
        "base_sha256":sha(SKILL),"event_id":request["event_id"]}),
    )
    .await;
    assert_eq!(draft["ok"], true, "{draft}");
    (
        request,
        draft["draft"]["draft_id"].as_str().unwrap().to_owned(),
        runner,
    )
}

#[tokio::test]
async fn an_unevaluated_candidate_cannot_be_promoted_or_change_its_authority() {
    let (p, owner) = setup().await;
    let request = call(&p, &owner, "capture_event", request(RUN)).await;
    let runner = p.mint_token_with_groups(TENANT, "runner", &["escurel:runner"], true);
    let broadened = call(
        &p,
        &runner,
        "create_draft",
        json!({"target_page_id":SKILL_PAGE,
        "content":SKILL.replace("autonomy: review", "autonomy: auto"), "base_sha256":sha(SKILL),
        "event_id":request["event_id"]}),
    )
    .await;
    assert_eq!(
        broadened["issues"][0]["code"], "improvement_instructions_only",
        "{broadened}"
    );
    let (_, id, _) = candidate(
        &p,
        &owner,
        &SKILL.replace(
            "Keep the supplied units.",
            "Always preserve every supplied unit.",
        ),
    )
    .await;
    let reviewer = p.mint_token_with_sub(TENANT, Role::Admin, "second-reviewer");
    let result = call(&p, &reviewer, "promote_draft", json!({"draft_id":id})).await;
    assert_eq!(
        result["issues"][0]["code"], "improvement_evaluation_required",
        "{result}"
    );
}

#[tokio::test]
async fn an_admin_cannot_forge_a_passing_evaluator_receipt() {
    let (p, owner) = setup().await;
    let content = SKILL.replace(
        "Keep the supplied units.",
        "Always preserve every supplied unit.",
    );
    let (request, id, _) = candidate(&p, &owner, &content).await;
    let result = rpc(&p, &owner, "capture_event", json!({"label_skill":"escurel:skill-evaluation",
        "kind":"system","title":"evaluation-finished","body":"{\"status\":\"passed\"}",
        "provenance":{"skill_improvement":{"request_event_id":request["event_id"],"draft_id":id,
            "base_sha256":sha(SKILL),"candidate_sha256":sha(&content),"suite_sha256":sha(SUITE_BODY)}}})).await;
    assert_eq!(
        result["error"]["data"]["code"], "improvement_receipt_forbidden",
        "{result}"
    );
}

#[tokio::test]
async fn improvement_support_is_explicit_for_clients_of_older_gateways() {
    let (p, owner) = setup().await;
    let caps = call(&p, &owner, "list_skills", json!({})).await;
    assert_eq!(caps["skill_improvement"]["version"], 1, "{caps}");
}

fn receipt(request: &Value, id: &str, content: &str) -> Value {
    let mut binding = request["provenance"]["skill_improvement"].clone();
    binding["request_event_id"] = request["event_id"].clone();
    binding["draft_id"] = json!(id);
    binding["candidate_sha256"] = json!(sha(content));
    json!({"label_skill":"escurel:skill-evaluation","kind":"system","title":"evaluation-finished",
        "body":json!({"status":"passed","cases":[{"id":"units","baseline_pass":false,"candidate_pass":true}],"sample_count":2,"usage":{"input_tokens":20,"output_tokens":10}}).to_string(),
        "provenance":{"skill_improvement":binding}})
}

#[tokio::test]
async fn only_the_exact_evaluated_bytes_can_be_reviewed_and_promoted() {
    let (p, owner) = setup().await;
    let content = SKILL.replace(
        "Keep the supplied units.",
        "Always preserve every supplied unit.",
    );
    let (request, id, runner) = candidate(&p, &owner, &content).await;
    call(
        &p,
        &runner,
        "capture_event",
        receipt(&request, &id, &content),
    )
    .await;
    let reviewer = p.mint_token_with_sub(TENANT, Role::Admin, "second-reviewer");
    let diff = call(&p, &reviewer, "diff_draft", json!({"draft_id":id})).await;
    assert_eq!(diff["skill_improvement"]["status"], "passed", "{diff}");
    let changed = call(
        &p,
        &reviewer,
        "promote_draft",
        json!({"draft_id":id,"content":content.replace("Always", "Usually")}),
    )
    .await;
    assert_eq!(
        changed["issues"][0]["code"], "improvement_evaluation_stale",
        "{changed}"
    );
    let accepted = call(&p, &reviewer, "promote_draft", json!({"draft_id":id})).await;
    assert_eq!(accepted["ok"], true, "{accepted}");
}

#[tokio::test]
async fn a_changed_suite_invalidates_a_previously_passing_candidate() {
    let (p, owner) = setup().await;
    let content = SKILL.replace(
        "Keep the supplied units.",
        "Always preserve every supplied unit.",
    );
    let (request, id, runner) = candidate(&p, &owner, &content).await;
    call(
        &p,
        &runner,
        "capture_event",
        receipt(&request, &id, &content),
    )
    .await;
    let updated = call(
        &p,
        &owner,
        "update_page",
        json!({"page_id":SUITE,"content":SUITE_BODY.replace("12 km", "13 km")}),
    )
    .await;
    assert_eq!(updated["ok"], true, "{updated}");
    let reviewer = p.mint_token_with_sub(TENANT, Role::Admin, "second-reviewer");
    let result = call(&p, &reviewer, "promote_draft", json!({"draft_id":id})).await;
    assert_eq!(
        result["issues"][0]["code"], "improvement_evaluation_stale",
        "{result}"
    );
}

#[tokio::test]
async fn mismatched_hashes_or_failed_cases_cannot_be_recorded_as_passing() {
    let (p, owner) = setup().await;
    let content = SKILL.replace(
        "Keep the supplied units.",
        "Always preserve every supplied unit.",
    );
    let (request, id, runner) = candidate(&p, &owner, &content).await;
    let mut wrong_hash = receipt(&request, &id, &content);
    wrong_hash["provenance"]["skill_improvement"]["candidate_sha256"] = json!("wrong");
    let mut regression = receipt(&request, &id, &content);
    regression["body"] = json!(json!({"status":"passed","cases":[{"id":"units","baseline_pass":true,"candidate_pass":false}],"sample_count":2}).to_string());
    for args in [wrong_hash, regression] {
        let result = rpc(&p, &runner, "capture_event", args).await;
        assert_eq!(
            result["error"]["data"]["code"], "improvement_receipt_invalid",
            "{result}"
        );
    }
}

#[tokio::test]
async fn source_settings_are_bound_and_a_missing_explicit_model_is_unavailable() {
    let (p, owner) = setup().await;
    let r = call(&p, &owner, "capture_event", request(RUN)).await;
    assert_eq!(
        r["provenance"]["skill_improvement"]["configuration"]["model"], "gemini-fixture",
        "{r}"
    );
    call(&p, &owner, "capture_event", json!({"event_id":"run:legacy:started","label_skill":"escurel:run",
        "kind":"system","title":"run-started","body":"{}","instance_page_id":PAGE,
        "provenance":{"runner":{"run_id":"legacy","root_event_id":ROOT,"harness":"gemini","runner_ledger_id":"source-ledger",
            "skill_revision":{"page_id":SKILL_PAGE,"sha256":sha(SKILL),"hash_kind":"stored_markdown"}}}})).await;
    let unavailable = rpc(&p, &owner, "capture_event", request("legacy")).await;
    assert_eq!(
        unavailable["error"]["data"]["code"], "improvement_unavailable",
        "{unavailable}"
    );
}

#[tokio::test]
async fn private_evidence_cannot_be_read_through_the_public_skill_draft() {
    let (p, owner) = setup().await;
    let (_, id, _) = candidate(&p, &owner, &SKILL.replace("Keep", "Always keep")).await;
    let reader = p.mint_token_with_sub(TENANT, Role::Agent, "other");
    let result = call(&p, &reader, "get_draft", json!({"draft_id":id})).await;
    assert_eq!(result["issues"][0]["code"], "not_found", "{result}");
}

#[tokio::test]
async fn a_known_request_id_is_not_an_idempotent_readback_privacy_bypass() {
    let (p, owner) = setup().await;
    let r = call(&p, &owner, "capture_event", request(RUN)).await;
    let reader = p.mint_token_with_sub(TENANT, Role::Agent, "other");
    let result = rpc(
        &p,
        &reader,
        "capture_event",
        json!({"event_id":r["event_id"],"label_skill":"note","body":"probe"}),
    )
    .await;
    assert!(
        !result
            .to_string()
            .contains("Evaluate an instruction change"),
        "{result}"
    );
}

#[tokio::test]
async fn a_new_tenant_has_the_two_ordinary_workflow_schemas() {
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        ..Default::default()
    })
    .await;
    let owner = p.mint_token(TENANT, Role::Admin);
    let result = call(&p, &owner, "list_skills", json!({})).await;
    let skills = result["skills"].as_array().unwrap();
    for id in ["escurel-skill-improvement", "escurel-evaluation-suite"] {
        assert!(
            skills.iter().any(|s| s["id"] == id),
            "missing {id}: {result}"
        );
    }
}

#[tokio::test]
async fn an_unevaluated_changeset_member_prevents_every_member_from_landing() {
    let (p, owner) = setup().await;
    let request = call(&p, &owner, "capture_event", request(RUN)).await;
    let runner = p.mint_token_with_groups(TENANT, "runner", &["escurel:runner"], true);
    let note = call(
        &p,
        &runner,
        "create_draft",
        json!({"target_page_id":PAGE,
        "content":"---\nkind: instance\nskill: note\nid: source\n---\nCHANGED WITHOUT EVALUATION\n",
        "base_sha256":sha("---\nkind: instance\nskill: note\nid: source\n---\n12 km\n"),
        "new_changeset":true}),
    )
    .await;
    assert_eq!(note["ok"], true, "{note}");
    let cs = &note["draft"]["changeset_id"];
    let candidate = call(
        &p,
        &runner,
        "create_draft",
        json!({"target_page_id":SKILL_PAGE,
        "content":SKILL.replace("Keep", "Always keep"), "base_sha256":sha(SKILL),
        "event_id":request["event_id"],"changeset_id":cs}),
    )
    .await;
    assert_eq!(candidate["ok"], true, "{candidate}");
    let reviewer = p.mint_token_with_sub(TENANT, Role::Admin, "second-reviewer");
    let result = call(
        &p,
        &reviewer,
        "promote_changeset",
        json!({"changeset_id":cs}),
    )
    .await;
    assert_eq!(result["ok"], false, "{result}");
    let note = call(
        &p,
        &owner,
        "get_draft",
        json!({"draft_id":note["draft"]["draft_id"]}),
    )
    .await;
    assert_eq!(
        note["draft"]["status"], "open",
        "no member lands on failed preflight: {note}"
    );
}

#[tokio::test]
async fn improvement_requests_require_the_isolated_evaluator_runtime() {
    let (p, owner) = setup().await;
    let requested = call(&p, &owner, "capture_event", request(RUN)).await;
    assert_eq!(
        requested["provenance"]["requires"]["labels"],
        json!(["escurel:skill-improvement-v1", "ledger:source-ledger"])
    );
    assert_eq!(requested["provenance"]["requires"]["harness"], "gemini");
}

#[tokio::test]
async fn unavailable_receipts_survive_a_changed_suite_and_preserve_bounded_rationale() {
    let (p, owner) = setup().await;
    let content = SKILL.replace(
        "Keep the supplied units.",
        "Always preserve every supplied unit.",
    );
    let (request, id, runner) = candidate(&p, &owner, &content).await;
    call(
        &p,
        &owner,
        "update_page",
        json!({"page_id":SUITE,"content":SUITE_BODY.replace("12 km", "13 km")}),
    )
    .await;
    let mut args = receipt(&request, &id, &content);
    args["body"] = json!(json!({"status":"unavailable","reason":"stale","cases":[],"sample_count":0,"rationale":"The selected correction concerns preserving units."}).to_string());
    let recorded = call(&p, &runner, "capture_event", args).await;
    let body: Value = serde_json::from_str(recorded["body"].as_str().unwrap()).unwrap();
    assert_eq!(
        body["rationale"],
        "The selected correction concerns preserving units."
    );
    let reviewer = p.mint_token_with_sub(TENANT, Role::Admin, "second-reviewer");
    let result = call(&p, &reviewer, "promote_draft", json!({"draft_id":id})).await;
    assert_eq!(result["ok"], false);
}

#[tokio::test]
async fn an_unavailable_result_can_be_recorded_after_suite_becomes_invalid() {
    let (p, owner) = setup().await;
    let content = SKILL.replace(
        "Keep the supplied units.",
        "Always preserve every supplied unit.",
    );
    let (request, id, runner) = candidate(&p, &owner, &content).await;
    let removed = call(&p, &owner, "update_page", json!({"page_id":SUITE,"content":"---\nkind: instance\nskill: escurel-evaluation-suite\nid: note\nowner: reviewer\n---\n{}\n"})).await;
    assert_eq!(removed["ok"], true, "{removed}");
    let mut args = receipt(&request, &id, &content);
    args["body"] = json!(
        json!({"status":"unavailable","reason":"stale","cases":[],"sample_count":0}).to_string()
    );
    let recorded = call(&p, &runner, "capture_event", args).await;
    let body: Value = serde_json::from_str(recorded["body"].as_str().unwrap()).unwrap();
    assert_eq!(body["status"], "unavailable");
}

#[tokio::test]
async fn a_failed_evaluation_cannot_be_replaced_by_a_later_pass() {
    let (p, owner) = setup().await;
    let content = SKILL.replace(
        "Keep the supplied units.",
        "Always preserve every supplied unit.",
    );
    let (request, id, runner) = candidate(&p, &owner, &content).await;
    let mut failed = receipt(&request, &id, &content);
    failed["body"] = json!(json!({"status":"failed","reason":"regression","cases":[{"id":"units","baseline_pass":true,"candidate_pass":false}],"sample_count":2}).to_string());
    let first = call(&p, &runner, "capture_event", failed).await;
    let retry = call(
        &p,
        &runner,
        "capture_event",
        receipt(&request, &id, &content),
    )
    .await;
    assert_eq!(retry["event_id"], first["event_id"]);
    assert_eq!(retry["body"], first["body"]);
    let reviewer = p.mint_token_with_sub(TENANT, Role::Admin, "second-reviewer");
    let promoted = call(&p, &reviewer, "promote_draft", json!({"draft_id":id})).await;
    assert_eq!(promoted["ok"], false);
}

#[tokio::test]
async fn another_runner_cannot_finish_an_experiment_it_does_not_own() {
    let (p, owner) = setup().await;
    let requested = call(&p, &owner, "capture_event", request(RUN)).await;
    let other = p.mint_token_with_groups(TENANT, "other-runner", &["escurel:runner"], true);
    let mut binding = requested["provenance"]["skill_improvement"].clone();
    binding["request_event_id"] = requested["event_id"].clone();
    let denied = rpc(&p, &other, "capture_event", json!({"label_skill":"escurel:skill-evaluation",
        "body":json!({"status":"unavailable","reason":"source_evidence_unavailable","cases":[],"sample_count":0}).to_string(),
        "provenance":{"skill_improvement":binding}})).await;
    assert_eq!(
        denied["error"]["data"]["code"], "improvement_receipt_forbidden",
        "{denied}"
    );
}

#[tokio::test]
async fn interrupted_promotion_can_close_a_draft_whose_exact_bytes_already_landed() {
    let (p, owner) = setup().await;
    let content = SKILL.replace(
        "Keep the supplied units.",
        "Always preserve every supplied unit.",
    );
    let (request, id, runner) = candidate(&p, &owner, &content).await;
    call(
        &p,
        &runner,
        "capture_event",
        receipt(&request, &id, &content),
    )
    .await;
    // Reproduce a crash between the ordinary page write and closing the draft row.
    let written = call(
        &p,
        &owner,
        "update_page",
        json!({"page_id":SKILL_PAGE,"content":content}),
    )
    .await;
    assert_eq!(written["ok"], true, "{written}");
    let reviewer = p.mint_token_with_sub(TENANT, Role::Admin, "second-reviewer");
    let finished = call(&p, &reviewer, "promote_draft", json!({"draft_id":id})).await;
    assert_eq!(finished["ok"], true, "{finished}");
    let closed = call(&p, &reviewer, "get_draft", json!({"draft_id":id})).await;
    assert_eq!(closed["draft"]["status"], "promoted");
}

#[tokio::test]
async fn unrelated_events_cannot_squat_the_evaluation_receipt_namespace() {
    let (p, owner) = setup().await;
    let requested = call(&p, &owner, "capture_event", request(RUN)).await;
    let result = rpc(
        &p,
        &owner,
        "capture_event",
        json!({
        "event_id":format!("skill-evaluation:{}", sha(requested["event_id"].as_str().unwrap())),
        "label_skill":"note","body":"unrelated"}),
    )
    .await;
    assert!(result.get("error").is_some(), "{result}");
}

#[tokio::test]
async fn an_unrelated_run_cannot_attach_a_candidate_to_an_improvement_request() {
    let (p, owner) = setup().await;
    let requested = call(&p, &owner, "capture_event", request(RUN)).await;
    let unrelated = p.mint_token_for_run(TENANT, Role::Admin, "reviewer", "unrelated-run", ROOT);
    let result = rpc(
        &p,
        &unrelated,
        "create_draft",
        json!({"target_page_id":SKILL_PAGE,
        "content":SKILL.replace("Keep the supplied units.","Always preserve every supplied unit."),
        "base_sha256":sha(SKILL),"event_id":requested["event_id"]}),
    )
    .await;
    assert_eq!(
        result["result"]["structuredContent"]["issues"][0]["code"], "event_outside_run",
        "{result}"
    );
}

#[tokio::test]
async fn a_backdated_noncanonical_start_cannot_replace_source_settings() {
    let (p, owner) = setup().await;
    let other = p.mint_token_with_groups(TENANT, "other-runner", &["escurel:runner"], true);
    call(&p, &other, "capture_event", json!({"event_id":"decoy:start","at":"2000-01-01T00:00:00Z",
        "label_skill":"escurel:run","kind":"system","title":"run-started","body":"{}","instance_page_id":PAGE,
        "provenance":{"runner":{"run_id":RUN,"root_event_id":ROOT,"harness":"gemini","model":"decoy-model","runner_ledger_id":"decoy-ledger",
            "skill_revision":{"page_id":SKILL_PAGE,"sha256":sha(SKILL),"hash_kind":"stored_markdown"}}}})).await;
    let requested = call(&p, &owner, "capture_event", request(RUN)).await;
    assert_eq!(
        requested["provenance"]["skill_improvement"]["configuration"]["model"],
        "gemini-fixture"
    );
    assert_eq!(
        requested["provenance"]["skill_improvement"]["runner_subject"],
        "runner"
    );
}

#[tokio::test]
async fn source_evidence_requires_the_canonical_run_start() {
    let (p, owner) = setup().await;
    let runner = p.mint_token_with_groups(TENANT, "runner", &["escurel:runner"], true);
    call(&p, &runner, "capture_event", json!({"event_id":"noncanonical-start","label_skill":"escurel:run",
        "kind":"system","title":"run-started","body":"{}","instance_page_id":PAGE,
        "provenance":{"runner":{"run_id":"fake-source","root_event_id":ROOT,"harness":"gemini","model":"gemini-fixture","runner_ledger_id":"source-ledger",
            "skill_revision":{"page_id":SKILL_PAGE,"sha256":sha(SKILL),"hash_kind":"stored_markdown"}}}})).await;
    let result = rpc(&p, &owner, "capture_event", request("fake-source")).await;
    assert_eq!(
        result["error"]["data"]["code"], "improvement_unavailable",
        "{result}"
    );
}
