//! Gateway binding for the instruction-only improvement workflow. The model
//! proposes text; it never chooses the baseline, acceptance suite or authority.
use std::collections::{HashMap, HashSet};

use escurel_index::{AclCaller, EventInfo, EventKind, Indexer};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::JsonRpcError;

pub(super) const REQUEST_LABEL: &str = "escurel-skill-improvement";

fn unavailable() -> JsonRpcError {
    JsonRpcError::invalid_params("Skill improvement needs an authorized source run, its unchanged recorded skill, and an owner-reviewed evaluation suite.".to_owned())
        .with_code("improvement_unavailable", false)
}
fn internal(e: impl std::fmt::Display) -> JsonRpcError {
    JsonRpcError::internal(format!("skill improvement: {e}"))
}
fn hash(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

pub(super) struct Request {
    pub binding: Value,
    pub event_id: String,
    pub existing: Option<EventInfo>,
}

pub(super) async fn bind_request(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    target: Option<&str>,
    provenance: Option<&Value>,
) -> Result<Request, JsonRpcError> {
    // Skill governance starts with a curator. Run/machine credentials may
    // execute this workflow but cannot approve their own acceptance contract.
    if !caller.is_admin || caller.is_machine() || caller.run_id.is_some() {
        return Err(unavailable());
    }
    let raw = provenance
        .and_then(|p| p.get("skill_improvement"))
        .ok_or_else(unavailable)?;
    let run_id = raw["source_run_id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(unavailable)?;
    let suite_id = raw["suite_page_id"].as_str().ok_or_else(unavailable)?;
    let attempts = raw["max_attempts"]
        .as_u64()
        .filter(|n| (1..=3).contains(n))
        .ok_or_else(unavailable)?;
    let target = target.ok_or_else(unavailable)?;
    let start = indexer
        .get_event(&format!("run:{run_id}:started"))
        .await
        .map_err(internal)?
        .filter(|event| {
            event.kind == EventKind::System
                && event.label_skill == "escurel:run"
                && event.title == "run-started"
                && event.run_id.as_deref() == Some(run_id)
        })
        .ok_or_else(unavailable)?;
    if !indexer
        .may_read_event(caller, &start)
        .await
        .map_err(internal)?
    {
        return Err(unavailable());
    }
    let revision = &start.provenance["runner"]["skill_revision"];
    let base = indexer
        .read_page_markdown(target)
        .await
        .map_err(internal)?
        .ok_or_else(unavailable)?;
    let base_hash = hash(&base);
    if revision["page_id"] != target
        || revision["sha256"] != base_hash
        || revision["hash_kind"] != "stored_markdown"
    {
        return Err(unavailable());
    }
    let skill = escurel_md::parse(&base).map_err(|_| unavailable())?;
    if skill.frontmatter.page_kind != escurel_md::PageKind::Skill {
        return Err(unavailable());
    }
    let suite = indexer
        .expand(suite_id, None, None)
        .await
        .map_err(internal)?
        .ok_or_else(unavailable)?;
    if suite.page.page_kind != escurel_md::PageKind::Instance
        || suite.page.skill != "escurel-evaluation-suite"
        || suite.frontmatter["owner"] != caller.subject
        || !indexer
            .may_read_instance(caller, &suite.page.skill, &suite.frontmatter)
            .await
            .map_err(internal)?
    {
        return Err(unavailable());
    }
    let suite_text = indexer
        .read_page_markdown(suite_id)
        .await
        .map_err(internal)?
        .ok_or_else(unavailable)?;
    let suite_hash = hash(&suite_text);
    let suite_page = escurel_md::parse(&suite_text).map_err(|_| unavailable())?;
    let suite_body: escurel_types::skill_improvement::EvaluationSuite =
        serde_json::from_str(suite_page.body).map_err(|_| unavailable())?;
    if !suite_body.valid() {
        return Err(unavailable());
    }
    let runner_subject = escurel_index::captured_by(&start.provenance).ok_or_else(unavailable)?;
    let runner_ledger_id = start.provenance["runner"]["runner_ledger_id"]
        .as_str()
        .filter(|id| !id.is_empty() && id.len() <= 128)
        .ok_or_else(unavailable)?;
    let harness = start.provenance["runner"]["harness"]
        .as_str()
        .ok_or_else(unavailable)?;
    let model = start.provenance["runner"]["model"]
        .as_str()
        .ok_or_else(unavailable)?;
    let configuration = escurel_types::skill_improvement::EvaluationConfiguration::bound(
        harness,
        model,
        attempts as u32,
    );
    if !configuration.valid() {
        return Err(unavailable());
    }
    let configuration_sha256 = configuration.sha256();
    let binding = json!({"runner_subject":runner_subject,"runner_ledger_id":runner_ledger_id,"source_run_id":run_id,"suite_page_id":suite_id,"max_attempts":attempts,
        "base_sha256":base_hash,"suite_sha256":suite_hash,"requested_by":caller.subject,
        "target_page_id":target,"evaluator_version":"text-assertions-v1",
        "configuration":configuration,"configuration_sha256":configuration_sha256});
    // The ordinary event primary key gives concurrent retries one request.
    // A new suite or base is a new experiment, never a receipt for old bytes.
    let identity = json!([
        caller.subject,
        run_id,
        target,
        base_hash,
        suite_id,
        suite_hash
    ]);
    let event_id = format!("skill-improvement:{}", hash(&identity.to_string()));
    let existing = indexer.get_event(&event_id).await.map_err(internal)?;
    if existing.as_ref().is_some_and(|e| {
        e.label_skill != REQUEST_LABEL
            || e.provenance["captured_by"] != caller.subject
            || e.provenance["skill_improvement"] != binding
    }) {
        return Err(unavailable());
    }
    Ok(Request {
        binding,
        event_id,
        existing,
    })
}

pub(super) fn refusal(code: &str, message: &str) -> Value {
    json!({"ok":false,"issues":[{"severity":"error","code":code,"location":"skill_improvement","message":message}]})
}

pub(super) async fn request_for_draft(
    indexer: &Indexer,
    event_id: Option<&str>,
    root_id: Option<&str>,
) -> Result<Option<EventInfo>, JsonRpcError> {
    let mut seen: Option<&str> = None;
    for id in [root_id, event_id].into_iter().flatten() {
        if seen == Some(id) {
            continue;
        }
        seen = Some(id);
        if let Some(event) = indexer.get_event(id).await.map_err(internal)? {
            if event.label_skill == REQUEST_LABEL {
                return Ok(Some(event));
            }
            if let Some(root) = event.root_event_id.as_deref().filter(|r| *r != id)
                && let Some(event) = indexer.get_event(root).await.map_err(internal)?
                && event.label_skill == REQUEST_LABEL
            {
                return Ok(Some(event));
            }
        }
    }
    Ok(None)
}

/// Prefetch every event needed to answer [`request_for_draft_in`] (and
/// `may_read_event_in` on any matched improvement request) across a batch of
/// `(event_id, root_event_id)` pairs using O(1) batched `IN (...)` queries.
pub(super) async fn prefetch_request_events<'a>(
    indexer: &Indexer,
    refs: impl IntoIterator<Item = (Option<&'a str>, Option<&'a str>)>,
) -> Result<(HashMap<String, EventInfo>, HashSet<String>), JsonRpcError> {
    let mut queried: HashSet<String> = HashSet::new();
    let mut round1: Vec<String> = Vec::new();
    for (event_id, root_id) in refs {
        for id in [root_id, event_id].into_iter().flatten() {
            if queried.insert(id.to_owned()) {
                round1.push(id.to_owned());
            }
        }
    }
    if round1.is_empty() {
        return Ok((HashMap::new(), queried));
    }
    let r1_refs: Vec<&str> = round1.iter().map(String::as_str).collect();
    let mut events = indexer
        .get_events_by_ids(&r1_refs)
        .await
        .map_err(internal)?;

    // Round 2: any secondary `event.root_event_id` referenced by a fetched event
    // that was not already queried in round 1.
    let mut round2: Vec<String> = Vec::new();
    for ev in events.values() {
        if let Some(root) = ev.root_event_id.as_deref().filter(|r| *r != ev.event_id)
            && queried.insert(root.to_owned())
        {
            round2.push(root.to_owned());
        }
    }
    if !round2.is_empty() {
        let r2_refs: Vec<&str> = round2.iter().map(String::as_str).collect();
        let more = indexer
            .get_events_by_ids(&r2_refs)
            .await
            .map_err(internal)?;
        events.extend(more);

        // Rare 3-hop edge case: a round-2 improvement request whose own
        // `root_event_id` names another event not yet queried.
        let mut round3: Vec<String> = Vec::new();
        for id in &round2 {
            if let Some(ev) = events.get(id)
                && ev.label_skill == REQUEST_LABEL
                && let Some(root) = ev.root_event_id.as_deref().filter(|r| *r != ev.event_id)
                && queried.insert(root.to_owned())
            {
                round3.push(root.to_owned());
            }
        }
        if !round3.is_empty() {
            let r3_refs: Vec<&str> = round3.iter().map(String::as_str).collect();
            let extra = indexer
                .get_events_by_ids(&r3_refs)
                .await
                .map_err(internal)?;
            events.extend(extra);
        }
    }
    Ok((events, queried))
}

/// Pure in-memory equivalent of [`request_for_draft`] evaluated against a map
/// produced by [`prefetch_request_events`]. Preserves exact lookup precedence
/// (`root_id` before `event_id`, 2-hop root resolution).
pub(super) fn request_for_draft_in<'a>(
    events: &'a HashMap<String, EventInfo>,
    event_id: Option<&str>,
    root_id: Option<&str>,
) -> Option<&'a EventInfo> {
    let mut seen: Option<&str> = None;
    for id in [root_id, event_id].into_iter().flatten() {
        if seen == Some(id) {
            continue;
        }
        seen = Some(id);
        if let Some(event) = events.get(id) {
            if event.label_skill == REQUEST_LABEL {
                return Some(event);
            }
            if let Some(root) = event.root_event_id.as_deref().filter(|r| *r != id)
                && let Some(root_event) = events.get(root)
                && root_event.label_skill == REQUEST_LABEL
            {
                return Some(root_event);
            }
        }
    }
    None
}

pub(super) async fn candidate_refusal(
    indexer: &Indexer,
    request: &EventInfo,
    target: &str,
    content: &str,
    base_sha256: Option<&str>,
) -> Result<Option<Value>, JsonRpcError> {
    let binding = &request.provenance["skill_improvement"];
    let base = indexer
        .read_page_markdown(target)
        .await
        .map_err(internal)?
        .unwrap_or_default();
    if binding["target_page_id"] != target
        || binding["base_sha256"].as_str() != base_sha256
        || binding["base_sha256"] != hash(&base)
    {
        return Ok(Some(refusal(
            "improvement_stale",
            "The candidate must use the unchanged skill revision selected in the improvement request.",
        )));
    }
    // Preserve the complete raw frontmatter, including unknown/future keys.
    // A semantic allowlist would accidentally allow a new authority field.
    let instructions_only = match (escurel_md::parse(&base), escurel_md::parse(content)) {
        (Ok(old), Ok(new)) => {
            let old_header = &base[..base.len() - old.body.len()];
            let new_header = &content[..content.len() - new.body.len()];
            old_header == new_header && !new.body.trim().is_empty()
        }
        _ => false,
    };
    Ok((!instructions_only).then(|| refusal("improvement_instructions_only",
        "An improvement candidate may change instruction text only; keep all frontmatter unchanged.")))
}

pub(super) fn receipt_authority(caller: &AclCaller<'_>) -> Result<(), JsonRpcError> {
    if caller.service != Some(escurel_types::service_role::ServiceRole::Runner)
        || caller.is_machine()
    {
        return Err(JsonRpcError::forbidden(
            "Only the evaluator runner's own service credential may record an evaluation."
                .to_owned(),
        )
        .with_code("improvement_receipt_forbidden", false));
    }
    Ok(())
}

fn invalid_receipt() -> JsonRpcError {
    JsonRpcError::invalid_params(
        "Evaluation receipt does not match its request, candidate, suite, or results.".to_owned(),
    )
    .with_code("improvement_receipt_invalid", false)
}

fn evaluation_event_id(root: &str) -> String {
    format!("skill-evaluation:{}", hash(root))
}

pub(super) struct Receipt {
    pub binding: Value,
    pub body: String,
    pub event_id: String,
    pub root: String,
}

pub(super) async fn bind_receipt(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    provenance: Option<&Value>,
    body: &str,
) -> Result<Receipt, JsonRpcError> {
    receipt_authority(caller)?;
    let supplied = provenance
        .and_then(|p| p.get("skill_improvement"))
        .ok_or_else(invalid_receipt)?;
    let root = supplied["request_event_id"]
        .as_str()
        .ok_or_else(invalid_receipt)?;
    let request = indexer
        .get_event(root)
        .await
        .map_err(internal)?
        .filter(|e| e.label_skill == REQUEST_LABEL)
        .ok_or_else(invalid_receipt)?;
    let mut binding = request.provenance["skill_improvement"].clone();
    if binding["runner_subject"] != caller.subject {
        return Err(JsonRpcError::forbidden(
            "Only the source runner may finish this experiment.".to_owned(),
        )
        .with_code("improvement_receipt_forbidden", false));
    }
    for key in [
        "base_sha256",
        "suite_sha256",
        "evaluator_version",
        "configuration_sha256",
    ] {
        if supplied[key] != binding[key] {
            return Err(invalid_receipt());
        }
    }
    let result: Value = serde_json::from_str(body).map_err(|_| invalid_receipt())?;
    let status = result["status"]
        .as_str()
        .filter(|s| matches!(*s, "passed" | "failed" | "unavailable" | "cancelled"))
        .ok_or_else(invalid_receipt)?;
    let reason = result["reason"].as_str().unwrap_or("");
    if !matches!(
        reason,
        "" | "source_evidence_unavailable"
            | "unsupported_harness"
            | "model_unavailable"
            | "budget_exhausted"
            | "cancelled"
            | "evaluation_failed"
            | "regression"
            | "stale"
            | "proposal_failed"
    ) {
        return Err(invalid_receipt());
    }
    let completed = matches!(status, "passed" | "failed");
    let suite_text = indexer
        .read_page_markdown(
            binding["suite_page_id"]
                .as_str()
                .ok_or_else(invalid_receipt)?,
        )
        .await
        .map_err(internal)?;
    let suite = suite_text
        .as_deref()
        .filter(|text| binding["suite_sha256"] == hash(text))
        .and_then(|text| escurel_md::parse(text).ok())
        .and_then(|page| {
            serde_json::from_str::<escurel_types::skill_improvement::EvaluationSuite>(page.body)
                .ok()
        })
        .filter(|suite| suite.valid());
    if completed && suite.is_none() {
        return Err(invalid_receipt());
    }
    if let Some(id) = supplied["draft_id"].as_str() {
        let draft = indexer
            .get_draft(id)
            .await
            .map_err(internal)?
            .ok_or_else(invalid_receipt)?;
        if draft.event_id.as_deref() != Some(root)
            || draft.status != "open"
            || (draft.author != caller.subject
                && draft.minted_by.as_deref() != Some(caller.subject))
            || supplied["candidate_sha256"] != draft.content_sha256
            || (completed
                && candidate_refusal(
                    indexer,
                    &request,
                    &draft.target_page_id,
                    &draft.content,
                    draft.base_sha256.as_deref(),
                )
                .await?
                .is_some())
        {
            return Err(invalid_receipt());
        }
        binding["draft_id"] = json!(id);
        binding["candidate_sha256"] = json!(draft.content_sha256);
    } else if matches!(status, "passed" | "failed") {
        return Err(invalid_receipt());
    }
    let rows = result["cases"].as_array().cloned().unwrap_or_default();
    let samples = result["sample_count"].as_u64().unwrap_or(0);
    let mut ids = std::collections::HashSet::new();
    let mut cases = Vec::new();
    for row in rows {
        let id = row["id"].as_str().ok_or_else(invalid_receipt)?;
        let baseline = row["baseline_pass"].as_bool().ok_or_else(invalid_receipt)?;
        let candidate = row["candidate_pass"]
            .as_bool()
            .ok_or_else(invalid_receipt)?;
        if !ids.insert(id.to_owned())
            || !suite
                .as_ref()
                .is_some_and(|suite| suite.cases.iter().any(|c| c.id == id))
        {
            return Err(invalid_receipt());
        }
        cases.push(json!({"id":id,"baseline_pass":baseline,"candidate_pass":candidate}));
    }
    let case_count = suite.as_ref().map_or(20, |suite| suite.cases.len());
    if samples > (case_count as u64) * 2 || samples < (cases.len() as u64) * 2 {
        return Err(invalid_receipt());
    }
    if matches!(status, "passed" | "failed") {
        if cases.len() != case_count || samples != (cases.len() as u64) * 2 {
            return Err(invalid_receipt());
        }
        let passed = cases.iter().all(|c| c["candidate_pass"] == true);
        if (status == "passed") != passed {
            return Err(invalid_receipt());
        }
    }
    let usage: escurel_types::run_record::RunUsage =
        serde_json::from_value(result["usage"].clone()).unwrap_or_default();
    let mut clean =
        json!({"status":status,"reason":reason,"cases":cases,"sample_count":samples,"usage":usage});
    if let Some(rationale) = result.get("rationale") {
        let rationale = rationale
            .as_str()
            .filter(|s| s.len() <= 2048)
            .ok_or_else(invalid_receipt)?;
        clean["rationale"] = json!(rationale);
    }
    binding["request_event_id"] = json!(root);
    binding["gateway_verified"] = json!(true);
    let event_id = evaluation_event_id(root);
    Ok(Receipt {
        binding,
        body: clean.to_string(),
        event_id,
        root: root.to_owned(),
    })
}

/// A read model for the existing Review diff; no fixture inputs or assertions.
pub(super) async fn evaluation_state(
    indexer: &Indexer,
    draft: &escurel_index::drafts::DraftInfo,
    content: &str,
) -> Result<Option<Value>, JsonRpcError> {
    let Some(request) = request_for_draft(
        indexer,
        draft.event_id.as_deref(),
        draft.root_event_id.as_deref(),
    )
    .await?
    else {
        return Ok(None);
    };
    let binding = &request.provenance["skill_improvement"];
    let mut state = json!({"status":"unavailable","reason":"No passing evaluation is recorded for these exact bytes.",
        "code":"improvement_evaluation_required","source_run_id":binding["source_run_id"],"request_event_id":request.event_id});
    let suite = indexer
        .read_page_markdown(binding["suite_page_id"].as_str().unwrap_or(""))
        .await
        .map_err(internal)?;
    let already_landed = indexer
        .read_page_markdown(&draft.target_page_id)
        .await
        .map_err(internal)?
        .as_deref()
        == Some(content);
    if content != draft.content
        || binding["suite_sha256"].as_str() != suite.as_deref().map(hash).as_deref()
        || (!already_landed
            && candidate_refusal(
                indexer,
                &request,
                &draft.target_page_id,
                content,
                draft.base_sha256.as_deref(),
            )
            .await?
            .is_some())
    {
        state["status"] = json!("stale");
        state["reason"] = json!(
            "The candidate, active skill, or evaluation suite changed. Evaluate the current bytes before approval."
        );
        state["code"] = json!("improvement_evaluation_stale");
        return Ok(Some(state));
    }
    let recorded = indexer
        .get_event(&evaluation_event_id(&request.event_id))
        .await
        .map_err(internal)?;
    for event in recorded.iter() {
        let receipt = &event.provenance["skill_improvement"];
        if event.kind != EventKind::System
            || event.label_skill != "escurel:skill-evaluation"
            || event.provenance["captured_by"] != binding["runner_subject"]
            || receipt["gateway_verified"] != true
            || receipt["draft_id"] != draft.draft_id
        {
            continue;
        }
        if receipt["candidate_sha256"] != hash(content)
            || receipt["base_sha256"] != binding["base_sha256"]
            || receipt["suite_sha256"] != binding["suite_sha256"]
            || receipt["configuration_sha256"] != binding["configuration_sha256"]
            || receipt["evaluator_version"] != binding["evaluator_version"]
        {
            continue;
        }
        let result: Value = serde_json::from_str(&event.body).map_err(internal)?;
        state["status"] = result["status"].clone();
        state["reason"] = if result["status"] == "passed" {
            json!(
                "The fixed acceptance and regression cases passed. A human review is still required."
            )
        } else {
            json!("Evaluation did not pass; the active skill is unchanged.")
        };
        state["evaluation"] = json!({"event_id":event.event_id,"result":result,"binding":receipt});
        break;
    }
    Ok(Some(state))
}

pub(super) async fn promotion_refusal(
    indexer: &Indexer,
    draft: &escurel_index::drafts::DraftInfo,
    content: &str,
) -> Result<Option<Value>, JsonRpcError> {
    Ok(evaluation_state(indexer, draft, content)
        .await?
        .filter(|s| s["status"] != "passed")
        .map(|s| {
            refusal(
                s["code"]
                    .as_str()
                    .unwrap_or("improvement_evaluation_required"),
                s["reason"].as_str().unwrap_or("Evaluation required"),
            )
        }))
}
