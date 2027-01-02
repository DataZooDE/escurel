//! Governed instruction proposals use the existing run, ledger, draft and event lifecycle.
//! Provider calls receive only text; orchestration credentials never enter their context.

use escurel_client::{
    CaptureEventRequest, Client, CreateDraftRequest, ExpandRequest, ListEventsRequest, SecretString,
};
use escurel_runner_core::{
    ConfirmedEffect, ReconcileError, RunnerConfig, TaskContext, Trigger, classify_client_error,
};
use escurel_runner_harness::{Harness, Usage};
use escurel_types::skill_improvement::{EvaluationConfiguration, EvaluationSuite};
use serde_json::{Value, json};

use crate::harness_select::{build_harness_named, select_model};
use crate::state::AttemptSink;

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct Proposal {
    instructions: String,
    rationale: String,
}

enum EvaluationError {
    Reason(&'static str),
    Gateway(escurel_client::Error),
}
impl From<&'static str> for EvaluationError {
    fn from(reason: &'static str) -> Self {
        Self::Reason(reason)
    }
}
fn gateway_error(error: &escurel_client::Error) -> ReconcileError {
    match classify_client_error(error) {
        ReconcileError::Unavailable(_) => {
            ReconcileError::Unavailable("evaluation gateway unavailable".into())
        }
        ReconcileError::Transient(_) => {
            ReconcileError::Transient("evaluation gateway unavailable".into())
        }
        _ => ReconcileError::Permanent("evaluation gateway refused the operation".into()),
    }
}

#[derive(Default)]
struct Evidence {
    draft: Option<escurel_types::Draft>,
    cases: Vec<Value>,
    samples: u64,
    usage: Usage,
    rationale: Option<String>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RecordedEvaluation {
    body: Value,
    provenance: Value,
    target_page_id: Option<String>,
    version: Option<String>,
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn execute(
    trigger: &Trigger,
    service: &Client,
    config: &RunnerConfig,
    ledger: &escurel_runner_core::Ledger,
    run_id: &str,
    task: &TaskContext,
    cancel: &escurel_runner_core::Cancel,
    sink: &std::sync::Mutex<AttemptSink>,
) -> Result<ConfirmedEffect, ReconcileError> {
    let request = service
        .list_events(ListEventsRequest {
            event_id: Some(trigger.event_id.clone()),
            include_system: true,
            ..Default::default()
        })
        .await
        .map_err(|e| gateway_error(&e))?
        .events
        .into_iter()
        .next()
        .ok_or_else(|| ReconcileError::Permanent("source_evidence_unavailable".into()))?;
    let binding = &request.provenance["skill_improvement"];
    // Restore our original result even if publication succeeded but its response
    // was lost. Re-publishing the same immutable receipt is idempotent.
    if let Some(recorded) = ledger
        .evaluation(&trigger.event_id)
        .map_err(|_| ReconcileError::Permanent("evaluation retention unavailable".into()))?
    {
        let recorded: RecordedEvaluation = serde_json::from_str(&recorded)
            .map_err(|_| ReconcileError::Permanent("evaluation retention unavailable".into()))?;
        return publish_recorded(service, &recorded, sink).await;
    }
    // A receipt is terminal for this governed request. Explicit retries must not
    // spend its proposal budget again or learn from its holdout outcome.
    let previous = service
        .list_events(ListEventsRequest {
            label_skill: "escurel:skill-evaluation".into(),
            root_event_id: trigger.event_id.clone(),
            include_system: true,
            limit: 1,
            ..Default::default()
        })
        .await
        .map_err(|e| gateway_error(&e))?;
    if !previous.events.is_empty() {
        return Err(ReconcileError::Permanent(
            "evaluation already recorded; review the existing result".into(),
        ));
    }
    let mut evidence = Evidence::default();
    let outcome = evaluate(
        trigger,
        service,
        config,
        ledger,
        run_id,
        task,
        cancel,
        binding,
        &request.body,
        &mut evidence,
    )
    .await;
    if let Err(EvaluationError::Gateway(error)) = &outcome {
        if let Ok(mut sink) = sink.lock() {
            sink.add_usage(Some(&evidence.usage));
        }
        return Err(gateway_error(error));
    }
    let (status, reason) = match &outcome {
        Ok(true) => ("passed", ""),
        Ok(false) => (
            "failed",
            if evidence
                .cases
                .iter()
                .any(|c| c["baseline_pass"] == true && c["candidate_pass"] == false)
            {
                "regression"
            } else {
                "evaluation_failed"
            },
        ),
        Err(EvaluationError::Reason("cancelled")) => ("cancelled", "cancelled"),
        Err(EvaluationError::Reason(reason)) => ("unavailable", *reason),
        Err(EvaluationError::Gateway(_)) => unreachable!(),
    };
    let mut provenance = binding.clone();
    provenance["request_event_id"] = json!(trigger.event_id);
    if let Some(draft) = &evidence.draft {
        provenance["draft_id"] = json!(draft.draft_id);
        provenance["candidate_sha256"] = json!(draft.content_sha256);
    }
    let mut body = json!({"status":status,"reason":reason,"cases":evidence.cases,"sample_count":evidence.samples,
        "usage":evidence.usage});
    if let Some(rationale) = &evidence.rationale {
        body["rationale"] = json!(rationale);
    }
    let recorded = RecordedEvaluation {
        body,
        provenance,
        target_page_id: evidence.draft.as_ref().map(|d| d.target_page_id.clone()),
        version: evidence.draft.as_ref().map(|d| d.content_sha256.clone()),
    };
    if let Ok(mut sink) = sink.lock() {
        sink.add_usage(Some(&evidence.usage));
    }
    ledger
        .retain_evaluation(
            run_id,
            &trigger.event_id,
            &serde_json::to_string(&recorded).expect("receipt serialization"),
        )
        .map_err(|_| ReconcileError::Permanent("evaluation retention unavailable".into()))?;
    publish_recorded(service, &recorded, sink).await
}

async fn publish_recorded(
    service: &Client,
    recorded: &RecordedEvaluation,
    sink: &std::sync::Mutex<AttemptSink>,
) -> Result<ConfirmedEffect, ReconcileError> {
    service
        .capture_event(CaptureEventRequest {
            kind: "system".into(),
            source: "escurel-runner".into(),
            label_skill: "escurel:skill-evaluation".into(),
            title: "Skill evaluation".into(),
            body: recorded.body.to_string(),
            provenance: json!({"skill_improvement":recorded.provenance}),
            ..Default::default()
        })
        .await
        .map_err(|e| gateway_error(&e))?;
    let status = recorded.body["status"].as_str().unwrap_or("unavailable");
    if let Ok(mut sink) = sink.lock() {
        sink.summary = format!("Skill evaluation {status}");
    }
    match (status, &recorded.target_page_id, &recorded.version) {
        ("passed" | "failed", Some(target), Some(version)) => Ok(ConfirmedEffect {
            instance_page_id: target.clone(),
            version: version.clone(),
            held: true,
            result_ref: None,
        }),
        ("cancelled", _, _) => Err(ReconcileError::Cancelled("cancelled".into())),
        _ => Err(ReconcileError::Permanent(
            recorded.body["reason"]
                .as_str()
                .unwrap_or("evaluation_failed")
                .into(),
        )),
    }
}

#[allow(clippy::too_many_arguments)]
async fn evaluate(
    trigger: &Trigger,
    service: &Client,
    config: &RunnerConfig,
    ledger: &escurel_runner_core::Ledger,
    run_id: &str,
    task: &TaskContext,
    cancel: &escurel_runner_core::Cancel,
    binding: &Value,
    correction: &str,
    evidence: &mut Evidence,
) -> Result<bool, EvaluationError> {
    if binding["runner_ledger_id"].as_str()
        != Some(
            ledger
                .identity()
                .map_err(|_| "source_evidence_unavailable")?
                .as_str(),
        )
    {
        return Err("source_evidence_unavailable".into());
    }
    if !task.has_run_token() {
        return Err("source_evidence_unavailable".into());
    }
    let settings: EvaluationConfiguration =
        serde_json::from_value(binding["configuration"].clone())
            .map_err(|_| "model_unavailable")?;
    if !settings.valid() || binding["configuration_sha256"] != settings.sha256() {
        return Err("model_unavailable".into());
    }
    let policy = ledger
        .policy(
            binding["source_run_id"]
                .as_str()
                .ok_or("source_evidence_unavailable")?,
        )
        .map_err(|_| "source_evidence_unavailable")?
        .ok_or("source_evidence_unavailable")?;
    let baseline = policy
        .skill
        .instructions
        .ok_or("source_evidence_unavailable")?;
    if baseline.revision.hash_kind != "stored_markdown"
        || binding["base_sha256"] != baseline.revision.sha256
        || binding["target_page_id"] != baseline.revision.page_id
    {
        return Err("stale".into());
    }
    if policy.harness != settings.harness
        || policy.model.as_deref() != Some(settings.model.as_str())
    {
        return Err("model_unavailable".into());
    }
    if !matches!(
        settings.harness.as_str(),
        "openai-compatible" | "alibaba" | "hetzner" | "gemini"
    ) || !config.harness_allow.contains(&settings.harness)
    {
        return Err("unsupported_harness".into());
    }
    let harness = build_harness_named(config, &settings.harness).ok_or("unsupported_harness")?;
    let (harness, model) = select_model(config, harness, Some(&settings.model), trigger);
    if model.as_deref() != Some(settings.model.as_str()) {
        return Err("model_unavailable".into());
    }
    let scoped = Client::connect(
        &config.gateway_url,
        SecretString::from(task.token_str().to_owned()),
    )
    .await
    .map_err(EvaluationError::Gateway)?;
    // Current authorization is checked independently of the retained private snapshot.
    let page = scoped
        .expand(ExpandRequest {
            page_id: baseline.revision.page_id.clone(),
            raw: true,
            ..Default::default()
        })
        .await
        .map_err(EvaluationError::Gateway)?;
    if page.content_sha256.as_deref() != Some(baseline.revision.sha256.as_str()) {
        return Err("stale".into());
    }
    let raw = page
        .content
        .as_deref()
        .ok_or("source_evidence_unavailable")?;
    let header = raw
        .strip_suffix(&page.body)
        .ok_or("source_evidence_unavailable")?;
    let source = scoped
        .list_events(ListEventsRequest {
            run_id: binding["source_run_id"]
                .as_str()
                .ok_or("source_evidence_unavailable")?
                .to_owned(),
            include_system: true,
            limit: 100,
            ..Default::default()
        })
        .await
        .map_err(EvaluationError::Gateway)?;
    if source.events.is_empty() {
        return Err("source_evidence_unavailable".into());
    }
    // Only selected correction + run outcome categories are evidence; transcripts may contain secrets.
    let outcomes: Vec<_> = source
        .events
        .iter()
        .filter(|e| e.title == "run-finished")
        .map(|e| e.provenance["runner"]["status"].clone())
        .collect();
    let input = json!({"baseline_instructions":baseline.body,"correction":correction,"source_outcomes":outcomes}).to_string();
    let prompt = "Propose one instruction-only improvement supported by the selected correction. A failed run alone is not evidence of a skill defect; distinguish permission, tool and infrastructure failures. Return exactly JSON with instructions (the complete replacement instruction body) and rationale (at most 2048 bytes, explaining evidence and expected improvement). Do not alter policy or frontmatter. No evaluation cases are available. If no justified improvement exists, return null.";
    let mut proposal = ledger
        .proposal(&trigger.event_id)
        .map_err(|_| "source_evidence_unavailable")?
        .map(|p| serde_json::from_str::<Proposal>(&p).map_err(|_| "source_evidence_unavailable"))
        .transpose()?;
    for _ in 0..settings.max_attempts {
        if proposal.is_some() {
            break;
        }
        if !ledger
            .reserve_proposal(run_id, &trigger.event_id, settings.max_attempts)
            .map_err(|_| "budget_exhausted")?
        {
            return Err("budget_exhausted".into());
        }
        let text = sample(harness.as_ref(), prompt, &input, cancel, evidence).await?;
        if let Ok(value) = serde_json::from_str::<Proposal>(&text)
            && !value.instructions.trim().is_empty()
            && value.instructions.len() <= 16384
            && !value.rationale.trim().is_empty()
            && value.rationale.len() <= 2048
        {
            ledger
                .retain_proposal(
                    run_id,
                    &trigger.event_id,
                    &serde_json::to_string(&value).map_err(|_| "proposal_failed")?,
                )
                .map_err(|_| "proposal_failed")?;
            proposal = Some(value);
            break;
        }
    }
    let proposal = proposal.ok_or("proposal_failed")?;
    evidence.rationale = Some(proposal.rationale);
    let content = format!("{header}{}", proposal.instructions);
    let drafts = scoped
        .list_drafts(escurel_client::ListDraftsRequest { limit: 1000 })
        .await
        .map_err(EvaluationError::Gateway)?;
    if let Some(draft) = drafts
        .drafts
        .into_iter()
        .find(|d| d.event_id == trigger.event_id)
    {
        if draft.content != content || draft.base_sha256 != baseline.revision.sha256 {
            return Err("stale".into());
        }
        evidence.draft = Some(draft);
    } else {
        let created = scoped
            .create_draft(CreateDraftRequest {
                target_page_id: baseline.revision.page_id,
                content,
                base_sha256: Some(baseline.revision.sha256),
                event_id: trigger.event_id.clone(),
            })
            .await
            .map_err(EvaluationError::Gateway)?;
        if !created.ok {
            return Err("proposal_failed".into());
        }
        evidence.draft = Some(created.draft.ok_or("proposal_failed")?);
    }
    // Holdouts are fetched only AFTER proposal. Trusted service reads owner-only fixtures;
    // the provider receives one input at a time and no assertion or acceptance feedback.
    let suite_page = service
        .expand(ExpandRequest {
            page_id: binding["suite_page_id"].as_str().ok_or("stale")?.into(),
            raw: true,
            ..Default::default()
        })
        .await
        .map_err(EvaluationError::Gateway)?;
    if suite_page.content_sha256.as_deref() != binding["suite_sha256"].as_str()
        || suite_page.frontmatter["owner"] != binding["requested_by"]
    {
        return Err("stale".into());
    }
    let suite: EvaluationSuite =
        serde_json::from_str(&suite_page.body).map_err(|_| "evaluation_failed")?;
    if !suite.valid() {
        return Err("evaluation_failed".into());
    }
    let mut passed = true;
    for case in suite.cases {
        evidence.samples += 1;
        let original = sample(
            harness.as_ref(),
            &baseline.body,
            &case.input,
            cancel,
            evidence,
        )
        .await?;
        evidence.samples += 1;
        let candidate = sample(
            harness.as_ref(),
            &proposal.instructions,
            &case.input,
            cancel,
            evidence,
        )
        .await?;
        let baseline_pass = case.contains.iter().all(|s| original.contains(s));
        let candidate_pass = case.contains.iter().all(|s| candidate.contains(s));
        passed &= candidate_pass;
        evidence.cases.push(
            json!({"id":case.id,"baseline_pass":baseline_pass,"candidate_pass":candidate_pass}),
        );
    }
    Ok(passed)
}

async fn sample(
    harness: &dyn Harness,
    instructions: &str,
    input: &str,
    cancel: &escurel_runner_core::Cancel,
    evidence: &mut Evidence,
) -> Result<String, &'static str> {
    if cancel.is_cancelled() {
        return Err("cancelled");
    }
    let result = harness
        .run_isolated_text(instructions, input, Some(cancel.clone()))
        .await
        .map_err(|_| {
            if cancel.is_cancelled() {
                "cancelled"
            } else {
                "evaluation_failed"
            }
        })?;
    if let Some(usage) = &result.usage {
        evidence.usage.accumulate(usage);
    }
    if !result.ok || result.tool_calls != 0 {
        return Err("evaluation_failed");
    }
    let usage = result.usage.ok_or("budget_exhausted")?;
    if usage.input_tokens > 32768 || usage.output_tokens > 4096 {
        return Err("budget_exhausted");
    }
    result.reply.ok_or("evaluation_failed")
}
