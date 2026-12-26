//! Actual gateway, durable baseline ledger, runner process and scripted HTTP model.
//! Deterministic orchestration evidence, not an empirical model-quality claim.
use super::openai_compat::{Reply, spawn_fake_model};
use escurel_runner_core::{
    Ledger, LedgerDecision, RunPolicy, RunStatus, SkillContract, SkillInstructions, Trigger,
};
use escurel_test_support::{AuthMode, EscurelProcess, FixtureBuilder, Opts, Role, RunnerProcess};
use serde_json::{Value, json};
use std::time::Duration;

const PAGE: &str = "markdown/skills/note.md";
const SUITE: &str = "markdown/instances/escurel-evaluation-suite/note.md";
const SKILL: &str = "---\nkind: skill\nid: note\nautonomy: review\nharness: openai-compatible\nmodel: fixture-model\n---\n# note\nKeep supplied units.\n";
async fn call(p: &EscurelProcess, token: &str, tool: &str, args: Value) -> Value {
    let v: Value = reqwest::Client::new().post(p.mcp_url()).bearer_auth(token)
        .json(&json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":tool,"arguments":args}}))
        .send().await.unwrap().json().await.unwrap();
    assert!(v.get("error").is_none(), "{tool}: {v}");
    v["result"]["structuredContent"].clone()
}
fn answer(content: String) -> Reply {
    Reply::Json(
        200,
        json!({"choices":[{"message":{"role":"assistant","content":content},"finish_reason":"stop"}],
        "usage":{"prompt_tokens":20,"completion_tokens":10,"total_tokens":30}}),
    )
}

#[tokio::test]
async fn correction_becomes_a_tested_draft_without_showing_holdouts_to_the_proposer() {
    scenario("pass").await;
}

#[tokio::test]
async fn regression_stays_a_failed_draft() {
    scenario("regression").await;
}

#[tokio::test]
async fn missing_retained_policy_is_unavailable_without_model_calls() {
    scenario("missing").await;
}

#[tokio::test]
async fn ungrounded_proposal_is_unavailable_with_bounded_attempts() {
    scenario("invalid").await;
}

#[tokio::test]
async fn a_retried_request_cannot_spend_the_proposal_budget_again() {
    scenario("invalid_requeue").await;
}

#[tokio::test]
async fn recovery_reuses_the_retained_proposal_without_spending_again() {
    scenario("cached").await;
}

#[tokio::test]
async fn cancelling_an_evaluation_records_a_cancelled_receipt_without_active_changes() {
    scenario("cancel").await;
}
#[tokio::test]
async fn overbudget_provider_usage_records_unavailable_without_active_changes() {
    scenario("overbudget").await;
}

#[tokio::test]
async fn completed_receipt_recovers_without_model_calls() {
    scenario("receipt").await;
}

#[tokio::test]
async fn published_receipt_recovers_original_result_after_lost_response() {
    scenario("published_receipt").await;
}

async fn scenario(mode: &str) {
    let p = EscurelProcess::spawn(Opts { auth: AuthMode::TestIssuer, config_overrides: escurel_test_support::ConfigOverrides { signing: true, ..Default::default() },
        fixtures: Some(FixtureBuilder::new().tenant("acme")
            .skill("note", SKILL)
            .skill("escurel-skill-improvement", "---\nkind: skill\nid: escurel-skill-improvement\nautonomy: review\n---\nPropose instruction-only changes.\n")
            .skill("escurel-evaluation-suite", "---\nkind: skill\nid: escurel-evaluation-suite\nvisibility: owner\nowner_field: owner\n---\nPrivate cases.\n")
            .instance("note","source","---\nkind: instance\nskill: note\nid: source\n---\n12 km\n")
            .instance("escurel-evaluation-suite","note", "---\nkind: instance\nskill: escurel-evaluation-suite\nid: note\nowner: curator\n---\n{\"cases\":[{\"id\":\"units\",\"input\":\"HOLDOUT:12 km\",\"contains\":[\"12 km\"]},{\"id\":\"regression\",\"input\":\"HOLDOUT:hello\",\"contains\":[\"hello\"]}],\"acceptance\":{\"candidate_passes_all\":true,\"no_regressions\":true}}\n")
            .done()) }).await;
    let service = p.mint_token_with_groups("acme", "runner", &["escurel:runner"], true);
    let admin = p.mint_token_with_sub("acme", Role::Admin, "curator");
    let source = call(&p,&admin,"capture_event",json!({"event_id":"source-event","label_skill":"note","instance_page_id":"markdown/instances/note/source.md","body":"Correction: retain units"})).await;
    let dir = escurel_test_support::private_tempdir().unwrap();
    let path = dir.path().join("ledger.duckdb");
    let ledger = Ledger::open(&path).unwrap();
    let trigger = Trigger::from_event(&serde_json::from_value(source).unwrap(), "acme");
    let LedgerDecision::Created(run_id) = ledger.begin_run(&trigger).unwrap() else {
        panic!("new run");
    };
    let expanded = call(&p, &admin, "expand", json!({"page_id":PAGE,"raw":true})).await;
    let instructions =
        SkillInstructions::capture(PAGE, &serde_json::from_value(expanded.clone()).unwrap());
    if mode != "missing" {
        ledger
            .capture_policy(
                run_id.as_str(),
                &RunPolicy {
                    skill: SkillContract {
                        instructions: Some(instructions.clone()),
                        ..Default::default()
                    },
                    harness: "openai-compatible".into(),
                    model: Some("fixture-model".into()),
                    thinking: None,
                    agent: None,
                },
            )
            .unwrap();
    }
    ledger.mark(&run_id, RunStatus::Processed).unwrap();
    let ledger_id = ledger.identity().unwrap();
    drop(ledger);
    for title in ["run-started", "run-finished"] {
        call(&p,&service,"capture_event",json!({"event_id":format!("run:{}:{}",run_id.as_str(), if title == "run-started" { "started" } else { "finished" }),"kind":"system","source":"escurel-runner","label_skill":"escurel:run","title":title,"body":"{}",
            "instance_page_id":"markdown/instances/note/source.md","provenance":{"runner":{"runner_ledger_id":ledger_id,"run_id":run_id.as_str(),"root_event_id":"source-event","event_id":"source-event","skill":"note","harness":"openai-compatible","model":"fixture-model","status":"failed","skill_revision":instructions.revision}}})).await;
    }
    let request = call(&p,&admin,"capture_event",json!({"label_skill":"escurel-skill-improvement","instance_page_id":PAGE,"body":"The correction says preserve units.","provenance":{"skill_improvement":{"source_run_id":run_id.as_str(),"suite_page_id":SUITE,"max_attempts":1}}})).await;
    let proposal = if mode.starts_with("invalid") {
        "null".into()
    } else {
        json!({"instructions":"# note\nPreserve units and greetings.","rationale":"The selected source run dropped units; keep them explicitly."}).to_string()
    };
    if mode == "cached" {
        let retained = Ledger::open(&path).unwrap();
        let request_id = request["event_id"].as_str().unwrap();
        assert!(
            retained
                .reserve_proposal(run_id.as_str(), request_id, 1)
                .unwrap()
        );
        retained
            .retain_proposal(run_id.as_str(), request_id, &proposal)
            .unwrap();
    }
    if matches!(mode, "receipt" | "published_receipt") {
        let retained = Ledger::open(&path).unwrap();
        let request_id = request["event_id"].as_str().unwrap();
        let events = call(
            &p,
            &admin,
            "list_events",
            json!({"event_id":request_id,"include_system":true}),
        )
        .await;
        let mut binding = events["events"][0]["provenance"]["skill_improvement"].clone();
        binding["request_event_id"] = json!(request_id);
        retained.retain_evaluation(run_id.as_str(), request_id, &json!({
            "body":{"status":"unavailable","reason":"proposal_failed","cases":[],"sample_count":0,"usage":{}},
            "provenance":binding,"target_page_id":null,"version":null,
        }).to_string()).unwrap();
        if mode == "published_receipt" {
            call(&p, &service, "capture_event", json!({"kind":"system","source":"escurel-runner","label_skill":"escurel:skill-evaluation","title":"Skill evaluation","body":json!({"status":"unavailable","reason":"proposal_failed","cases":[],"sample_count":0,"usage":{}}).to_string(),"provenance":{"skill_improvement":binding}})).await;
        }
    }
    let mut script = vec![
        answer(proposal),
        answer("12".into()),
        answer("12 km".into()),
        answer("hello".into()),
        answer(if mode == "regression" {
            "goodbye".into()
        } else {
            "hello".into()
        }),
    ];
    if mode == "cached" {
        script.remove(0);
    }
    if mode == "cancel" {
        script[1] = Reply::Delay(Duration::from_secs(60));
    }
    if mode == "overbudget"
        && let Reply::Json(_, body) = &mut script[0]
    {
        body["usage"]["completion_tokens"] = json!(5000);
        body["usage"]["total_tokens"] = json!(5020);
    }
    let (base, seen) = spawn_fake_model(script).await;
    let key = dir.path().join("provider-key");
    std::fs::write(&key, "fixture-provider-key").unwrap();
    let mut runner = RunnerProcess::echo(&p, "acme")
        .binary(env!("CARGO_BIN_EXE_escurel-runner"))
        .ledger(&path)
        .static_bearer(service)
        .env("ESCUREL_RUNNER_OPENAI_API_KEY_FILE", key.to_str().unwrap())
        .env("ESCUREL_RUNNER_OPENAI_BASE_URL", base)
        .env("ESCUREL_RUNNER_OPENAI_STREAM", "false")
        .env("ESCUREL_RUNNER_OPENAI_MODEL", "fixture-model")
        .env("ESCUREL_RUNNER_OPENAI_TOOLS", "native")
        .env("ESCUREL_RUNNER_HARNESS_ALLOW", "echo,openai-compatible")
        .env("ESCUREL_RUNNER_MODEL_ALLOW", "fixture-model")
        .spawn();
    runner.wait_healthy().await;
    if mode == "cancel" {
        tokio::time::timeout(Duration::from_secs(10), async {
            while seen.lock().unwrap().requests.len() < 2 {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        let events = call(&p,&admin,"list_events",json!({"label_skill":"escurel:run","root_event_id":request["event_id"],"include_system":true})).await;
        let started = events["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["title"] == "run-started")
            .unwrap();
        crate::support::control(
            &p,
            &admin,
            json!({"action":"cancel","run_id":started["provenance"]["runner"]["run_id"]}),
        )
        .await;
    }
    let receipt = tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            let events = call(
                &p,
                &admin,
                "list_events",
                json!({"label_skill":"escurel:skill-evaluation","include_system":true}),
            )
            .await;
            if let Some(e) = events["events"].as_array().unwrap().iter().find(|e| {
                e["provenance"]["skill_improvement"]["request_event_id"] == request["event_id"]
            }) {
                break e.clone();
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("runner must produce an evaluation receipt");
    let result: Value = serde_json::from_str(receipt["body"].as_str().unwrap()).unwrap();
    assert_eq!(
        result["status"],
        match mode {
            "pass" | "cached" => "passed",
            "regression" => "failed",
            "cancel" => "cancelled",
            _ => "unavailable",
        },
        "{receipt}"
    );
    assert_eq!(
        result["sample_count"],
        if matches!(mode, "pass" | "cached" | "regression") {
            4
        } else if mode == "cancel" {
            1
        } else {
            0
        }
    );
    if matches!(mode, "receipt" | "published_receipt") {
        assert_eq!(result["reason"], "proposal_failed");
    }
    if mode == "overbudget" {
        assert_eq!(result["reason"], "budget_exhausted");
    }
    assert!(!receipt.to_string().contains("HOLDOUT:"));
    assert_eq!(
        call(&p, &admin, "expand", json!({"page_id":PAGE,"raw":true})).await["content"],
        SKILL,
        "evaluation never changes active skill"
    );
    if mode == "invalid_requeue" {
        let finished = async {
            loop {
                let rows = call(&p,&admin,"list_events",json!({"label_skill":"escurel:run","root_event_id":request["event_id"],"include_system":true})).await;
                let done: Vec<_> = rows["events"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|e| e["title"] == "run-finished")
                    .cloned()
                    .collect();
                if !done.is_empty() {
                    break done;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        };
        let done = tokio::time::timeout(Duration::from_secs(10), finished)
            .await
            .unwrap();
        crate::support::control(
            &p,
            &admin,
            json!({"action":"retry","run_id":done[0]["provenance"]["runner"]["run_id"]}),
        )
        .await;
        tokio::time::timeout(Duration::from_secs(10),async {
            loop {
                let rows = call(&p,&admin,"list_events",json!({"label_skill":"escurel:run","root_event_id":request["event_id"],"include_system":true})).await;
                if rows["events"].as_array().unwrap().iter().filter(|e| e["title"] == "run-finished").count() >= 2 { break; }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }).await.unwrap();
    }
    if mode == "published_receipt" {
        let finished = tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                let rows = call(&p,&admin,"list_events",json!({"label_skill":"escurel:run","root_event_id":request["event_id"],"include_system":true})).await;
                if let Some(event) = rows["events"].as_array().unwrap().iter().find(|e| e["title"] == "run-finished") { break event.clone(); }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }).await.unwrap();
        let finished_body: Value =
            serde_json::from_str(finished["body"].as_str().unwrap()).unwrap();
        assert_eq!(
            finished_body["summary"], "Skill evaluation unavailable",
            "original result must be restored after a lost publish response: {finished}"
        );
    }
    let requests = &seen.lock().unwrap().requests;
    assert_eq!(
        requests.len(),
        match mode {
            "missing" | "receipt" | "published_receipt" => 0,
            "cached" => 4,
            "cancel" => 2,
            "overbudget" => 1,
            "invalid" | "invalid_requeue" => 1,
            _ => 5,
        }
    );
    if requests.is_empty() {
        return;
    }
    if mode != "cached" {
        assert!(!requests[0].to_string().contains("HOLDOUT:"));
    }
    assert!(!requests[0].to_string().contains("contains"));
    assert!(
        requests
            .iter()
            .all(|r| r.get("tools").is_none() && r.get("tool_choice").is_none())
    );
}
