//! Event capture (`capture_event`), approved-plan lineage verification, and Evolve capture gates.

use escurel_index::{AclCaller, EventInfo, Indexer, NewEvent};
use escurel_md::PageKind;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::mcp::{JsonRpcError, parse_args};

use super::events::{
    agent_target_refusal, announce_captured, event_to_json, lineage_from_provenance,
    reserved_event_id_refusal, stamp_captured_by, stamp_run_lineage,
};

/// The runner's health label and how many rows of it a tenant keeps.
const RUNNER_STATUS_LABEL: &str = "escurel:runner-status";
const RUNNER_STATUS_KEEP: usize = 50;

#[derive(Deserialize)]
struct CaptureEventArgs {
    #[serde(default)]
    event_id: Option<String>,
    #[serde(default)]
    at: Option<String>,
    #[serde(default)]
    source: String,
    #[serde(default)]
    mime: String,
    /// Skill id that knows how to process this event type (the label→skill link).
    #[serde(default)]
    label_skill: String,
    /// Optional candidate instance (Gmail-label style); the event still
    /// lands in the inbox until `assign_event`.
    #[serde(default)]
    instance_page_id: Option<String>,
    #[serde(default)]
    title: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    provenance: Option<Value>,
    /// `user` (the default: work for a skill) or `system` (bookkeeping
    /// about a run — admin-only, skips the inbox when it names a page).
    #[serde(default)]
    kind: Option<String>,
}

/// Resolve and verify the plan run's lineage for a human plan approval
/// (`provenance.manual.approved_plan_run_id`). Returns `Ok(Some(plan_root))`
/// when `run:<plan_run_id>:started` exists, belongs to a plan run, and the
/// caller may read its root event — stamping gateway-owned keys on both
/// `provenance.manual` and `provenance.runner`. Returns `Ok(None)` otherwise
/// (fail closed: caller-supplied verification keys are already stripped).
async fn resolve_approved_plan_lineage(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    event_acl: crate::server::EventAclMode,
    plan_run_id: &str,
    provenance: &mut Option<Value>,
) -> Result<Option<String>, JsonRpcError> {
    let Some(started) = indexer
        .get_event(&format!("run:{plan_run_id}:started"))
        .await
        .map_err(|e| JsonRpcError::internal(format!("capture_event plan lineage: {e}")))?
    else {
        return Ok(None);
    };
    let finished = indexer
        .get_event(&format!("run:{plan_run_id}:finished"))
        .await
        .map_err(|e| JsonRpcError::internal(format!("capture_event plan finished: {e}")))?;
    let started_runner = &started.provenance["runner"];
    let is_plan_started = started_runner["manual"]["mode"].as_str() == Some("plan");
    let is_plan_finished = finished.as_ref().is_some_and(|f| {
        serde_json::from_str::<Value>(&f.body)
            .ok()
            .and_then(|v| v.get("status").and_then(Value::as_str).map(str::to_owned))
            .as_deref()
            == Some("planned")
    });
    if !is_plan_started && !is_plan_finished {
        return Ok(None);
    }
    let Some(plan_root) = started
        .root_event_id
        .as_deref()
        .filter(|s| !s.is_empty())
        .or_else(|| {
            started_runner["root_event_id"]
                .as_str()
                .filter(|s| !s.is_empty())
        })
        .map(str::to_owned)
    else {
        return Ok(None);
    };
    let Some(root_ev) = indexer
        .get_event(&plan_root)
        .await
        .map_err(|e| JsonRpcError::internal(format!("capture_event plan root: {e}")))?
    else {
        return Ok(None);
    };
    let private = indexer
        .requires_private_event_acl(&root_ev)
        .await
        .map_err(|e| JsonRpcError::internal(format!("capture_event plan root acl: {e}")))?;
    let readable = if event_acl == crate::server::EventAclMode::Off && !private {
        true
    } else {
        indexer
            .may_read_event(caller, &root_ev)
            .await
            .map_err(|e| JsonRpcError::internal(format!("capture_event plan root read: {e}")))?
    };
    if !readable {
        return Ok(None);
    }
    let parent_event_id = started_runner["event_id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let trace_id = started_runner["trace_id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    if let Some(p) = provenance.as_mut().and_then(Value::as_object_mut) {
        if let Some(m) = p.get_mut("manual").and_then(Value::as_object_mut) {
            m.insert("approved_plan_root_event_id".to_owned(), json!(plan_root));
            if let Some(pe) = &parent_event_id {
                m.insert("approved_plan_parent_event_id".to_owned(), json!(pe));
            }
            m.insert("approved_plan_lineage_verified".to_owned(), json!(true));
        }
        let mut runner = match p.remove("runner") {
            Some(Value::Object(b)) => b,
            _ => serde_json::Map::new(),
        };
        runner.insert("root_event_id".to_owned(), json!(plan_root));
        runner.insert("parent_run_id".to_owned(), json!(plan_run_id));
        if let Some(pe) = parent_event_id {
            runner.insert("parent_event_id".to_owned(), json!(pe));
        }
        runner.insert("depth".to_owned(), json!(0));
        runner.insert("instance_path".to_owned(), json!([]));
        runner.remove("run_id");
        if let Some(t) = trace_id {
            runner.insert("trace_id".to_owned(), json!(t));
        }
        p.insert("runner".to_owned(), Value::Object(runner));
    }
    Ok(Some(plan_root))
}

// The dispatch context it reads is spread over the gateway's state; bundling it for one handler
// would hide which parts a capture depends on.
#[allow(clippy::too_many_arguments)]
pub(in crate::mcp) async fn tool_capture_event(
    indexer: &Indexer,
    caller: AclCaller<'_>,
    bridge: Option<crate::bridge_gate::BridgeTurn<'_>>,
    event_acl: crate::server::EventAclMode,
    write_acl: crate::server::WriteAclMode,
    webhook: Option<&crate::webhook::Webhook>,
    events_tx: &tokio::sync::broadcast::Sender<std::sync::Arc<EventInfo>>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let mut a: CaptureEventArgs = parse_args(args, "capture_event")?;
    if a.event_id
        .as_deref()
        .is_some_and(|id| id.starts_with("skill-evaluation:"))
        && a.label_skill != "escurel:skill-evaluation"
    {
        return Err(JsonRpcError::invalid_params(
            "The evaluation event-id namespace is reserved.".to_owned(),
        ));
    }

    agent_target_refusal(
        &caller,
        "capture_event",
        a.instance_page_id.as_deref().unwrap_or(""),
    )?;
    if a.label_skill == "escurel:skill-evaluation" {
        let receipt = crate::mcp::skill_improvement::bind_receipt(
            indexer,
            &caller,
            a.provenance.as_ref(),
            &a.body,
        )
        .await?;
        a.event_id = Some(receipt.event_id);
        a.kind = Some("system".to_owned());
        a.instance_page_id = None;
        a.at = None;
        a.source = "escurel-runner".to_owned();
        a.body = receipt.body;
        a.provenance = Some(json!({"skill_improvement":receipt.binding,
            "runner":{"root_event_id":receipt.root}}));
    }
    if a.label_skill == crate::mcp::skill_improvement::REQUEST_LABEL {
        let bound = crate::mcp::skill_improvement::bind_request(
            indexer,
            &caller,
            a.instance_page_id.as_deref(),
            a.provenance.as_ref(),
        )
        .await?;
        if let Some(existing) = bound.existing {
            return Ok(event_to_json(&existing));
        }
        a.event_id = Some(bound.event_id);
        a.kind = Some("user".to_owned());
        a.at = None;
        // Do not carry caller-supplied runner/workflow/manual authority.
        a.provenance = Some(json!({"requires": {
            "labels": ["escurel:skill-improvement-v1", format!("ledger:{}", bound.binding["runner_ledger_id"].as_str().unwrap_or(""))],
            "harness": bound.binding["configuration"]["harness"]
        }, "skill_improvement": bound.binding}));
    }
    // An event with no `label_skill` is unroutable: the runner selects its
    // system prompt by that label, and `{}` used to mint junk the inbox
    // could never dispatch (API review F4). Refuse at the door.
    if a.label_skill.trim().is_empty() {
        return Err(JsonRpcError::invalid_params(
            "capture_event: `label_skill` is required (the label→skill routing key)".to_owned(),
        ));
    }
    // `provenance.requires` routes the event to a runner that can take it
    // (#818). A malformed one would be satisfied by nobody and sit in the
    // inbox unexplained: refuse it here, where the author still hears why.
    if let Some(raw) = a.provenance.as_ref().and_then(|p| p.get("requires"))
        && !raw.is_null()
        && let Err(msg) = escurel_types::runtime::Requires::parse(raw)
    {
        return Err(
            JsonRpcError::invalid_params(format!("capture_event: provenance.{msg}"))
                .with_code("requires_invalid", false),
        );
    }
    // Reserved namespace (async-ops crew Phase-2 F1): the `escurel:` label prefix
    // is server/runner-owned. An operation's status events live under
    // `escurel:run-status`, and `get_operation` trusts them — so a non-admin
    // caller must not be able to author one (a forged terminal status would move
    // `get_operation`'s answer, and becomes an actuator once Phase 3 delivers on
    // terminal status). Enforced unconditionally, independent of the event ACL
    // mode (which defaults Off): the runner records status with its own admin
    // identity, so only a non-admin caller is refused.
    // The first carve-out (workbench backend P2-2): `escurel:run-control` is
    // how a human asks the runner to cancel/retry/pause/resume/requeue.
    // Authorised per action against the run's target page (see
    // `tools_control`), then stored as bookkeeping on that page with the
    // requester stamped — the caller's own kind/target/control block are
    // replaced, never merged.
    let control = if a.label_skill == crate::mcp::tools_control::RUN_CONTROL_LABEL {
        let c =
            crate::mcp::tools_control::authorise_run_control(indexer, &caller, write_acl, &a.body)
                .await?;
        a.kind = Some("system".to_owned());
        a.instance_page_id = c.instance_page_id.clone();
        // The runner tails this label by `(at, event_id)`: a request
        // backdated by its caller would sort before the tail's cursor and
        // never be acted on. Control requests are timestamped here.
        a.at = Some(escurel_index::now_rfc3339_micros());
        let mut prov = match a.provenance.take() {
            Some(Value::Object(m)) => Value::Object(m),
            _ => json!({}),
        };
        prov["control"] = c.control.clone();
        a.provenance = Some(prov);
        Some(c)
    } else {
        None
    };
    // The second carve-out (VS Code workbench PR-9): `escurel:thread-closed`
    // is how a human dismisses a thread (or reopens it). Authorised by the
    // root's own readability, then stored as bookkeeping on the root's page
    // with the requester stamped — the caller's own kind/target/thread
    // block are replaced, never merged. Re-asking for the state the thread
    // already has answers the stored row with `already: true` and files
    // nothing, so closing a closed thread is a no-op, not an error.
    let thread_close = if a.label_skill == crate::mcp::tools_control::THREAD_CLOSED_LABEL {
        let t =
            crate::mcp::tools_control::authorise_thread_close(indexer, &caller, &a.body).await?;
        if t.current.as_ref().is_some_and(|c| {
            c.provenance.get("thread").and_then(|th| th.get("action")) == t.thread.get("action")
        }) {
            let mut event = event_to_json(t.current.as_ref().expect("checked above"));
            event["already"] = json!(true);
            return Ok(event);
        }
        a.kind = Some("system".to_owned());
        a.instance_page_id = t.instance_page_id.clone();
        // Same tail-cursor reason as a control request above: a close
        // backdated by its caller could sort before a subscriber's cursor.
        a.at = Some(escurel_index::now_rfc3339_micros());
        // Only the server's own `thread` block survives: whatever else the
        // caller sent in `provenance` (a runner lineage, a review or control
        // block, another requester) is dropped, because downstream readers
        // interpret those keys and a human's close request must not forge them.
        a.provenance = Some(json!({ "thread": t.thread.clone() }));
        Some(t)
    } else {
        None
    };
    // The third carve-out (VS Code workbench PR-3): `escurel:review-comment`
    // is how a reviewer says something about a draft. Authorised by the
    // draft's own visibility, then filed as bookkeeping on the draft's target
    // page — a comment is not inbox work, and the reserved prefix is what
    // keeps the runner from ever dispatching it. The caller's own
    // kind/target/review block are replaced, never merged.
    let comment = if a.label_skill == crate::mcp::tools_control::REVIEW_COMMENT_LABEL {
        let c = crate::mcp::tools_control::authorise_review_comment(
            indexer,
            &caller,
            a.provenance.as_ref(),
        )
        .await?;
        a.kind = Some("system".to_owned());
        a.instance_page_id = c.instance_page_id.clone();
        let mut prov = match a.provenance.take() {
            Some(Value::Object(m)) => Value::Object(m),
            _ => json!({}),
        };
        prov["review"] = c.review.clone();
        a.provenance = Some(prov);
        Some(c)
    } else {
        None
    };
    // Ids in the gateway's and the runner's own namespaces (`write-back:*`, `runner-status:*`, `run:*`,
    // `sched:*`, `lint-*`) are addressed by id and trusted by what reads them: a caller must not be
    // able to file one. The same refusal guards `/ingest`.
    if let Some(reason) = a
        .event_id
        .as_deref()
        .and_then(|id| reserved_event_id_refusal(id, &caller))
    {
        return Err(JsonRpcError::invalid_params(format!(
            "capture_event: {reason}"
        )));
    }
    // Bookkeeping rights belong to the runner's and the gateway's own admin identity, NOT to a token
    // bound to a run: the runner mints its harnesses ADMIN run tokens, so `is_admin` alone let an
    // agent run file `escurel:run-status`, a system `run-finished`, or a `provenance.workflow` step.
    let bookkeeper = caller.may_keep_books();
    if a.label_skill.starts_with("escurel:")
        && !bookkeeper
        && control.is_none()
        && comment.is_none()
        && thread_close.is_none()
    {
        return Err(JsonRpcError::invalid_params(
            "capture_event: the `escurel:` label namespace is reserved".to_owned(),
        ));
    }
    // `kind: system` is bookkeeping ABOUT a run — the runner's lifecycle
    // events, the gateway's review transitions. It skips the inbox and is
    // read back as a run's own record, so a non-admin caller must not
    // author one: a forged `run-finished` would be a forged run. Same gate
    // as the `escurel:` label namespace, for the same reason. An unknown
    // kind is a caller mistake, never silently a user event.
    let kind = match a.kind.as_deref() {
        None | Some("") => escurel_index::EventKind::User,
        Some(k) => escurel_index::EventKind::parse(k).ok_or_else(|| {
            JsonRpcError::invalid_params(format!(
                "capture_event: `kind` must be `user` or `system`, got `{k}`"
            ))
        })?,
    };
    if kind == escurel_index::EventKind::System
        && !bookkeeper
        && control.is_none()
        && comment.is_none()
        && thread_close.is_none()
    {
        return Err(JsonRpcError::invalid_params(
            "capture_event: `kind: system` events are written by the runner and the \
             gateway; a caller files `user` events"
                .to_owned(),
        ));
    }
    // Provenance sanitisation (async-ops 2c-ii): `provenance.workflow` is the
    // block that ROUTES an event into the runner's reducer and grants a step
    // its workflow autonomy/tools — so a non-admin CALLER must not forge one and
    // inject a workflow step. The legitimate producers set it another way: the
    // `start_operation` facade constructs it server-side (via the indexer, not
    // this tool), and the runner emits steps under its own admin identity.
    // Deliberately NARROW (owner decision 2026-09-10): only `workflow` is
    // rejected — a caller's `provenance.runner` lineage block still survives, as
    // the capture contract (and `event_acl::caller_supplied_captured_by_is_overwritten`)
    // has always allowed.
    if !bookkeeper
        && a.provenance
            .as_ref()
            .and_then(Value::as_object)
            .is_some_and(|p| p.contains_key("workflow"))
    {
        return Err(JsonRpcError::invalid_params(
            "capture_event: `provenance.workflow` is server-owned \
             (use start_operation to begin a workflow)"
                .to_owned(),
        ));
    }
    // A manual start (workbench backend P2-5): `provenance.manual
    // {harness?, mode?, approved_plan_run_id?}` asks the runner to run this
    // event a particular way. `requested_by` is the token's subject —
    // written here, never trusted from the caller — and `mode` is `run`
    // (default) or `plan`; anything else is a caller mistake.
    if let Some(manual) = a
        .provenance
        .as_mut()
        .and_then(|p| p.get_mut("manual"))
        .filter(|m| !m.is_null())
    {
        let Some(obj) = manual.as_object_mut() else {
            return Err(JsonRpcError::invalid_params(
                "capture_event: `provenance.manual` is an object `{harness?, mode?}`".to_owned(),
            ));
        };
        let mode = match obj.get("mode").and_then(Value::as_str) {
            None | Some("") | Some("run") => "run",
            Some("plan") => "plan",
            Some(other) => {
                return Err(JsonRpcError::invalid_params(format!(
                    "capture_event: `provenance.manual.mode` is `run` or `plan`, got `{other}`"
                )));
            }
        };
        if let Some(h) = obj.get("harness")
            && !h.is_string()
        {
            return Err(JsonRpcError::invalid_params(
                "capture_event: `provenance.manual.harness` is a harness name".to_owned(),
            ));
        }
        let validated_model = match obj.get("model").filter(|v| !v.is_null()) {
            None => None,
            Some(v) => match v
                .as_str()
                .map(str::trim)
                .filter(|s| escurel_types::runtime::is_valid_model_id(s))
            {
                Some(valid) => Some(valid.to_owned()),
                None => {
                    return Err(JsonRpcError::invalid_params(
                        "capture_event: `provenance.manual.model` must be 1..=128 characters \
                         of [A-Za-z0-9._:/@-]"
                            .to_owned(),
                    )
                    .with_code("manual_model_invalid", false));
                }
            },
        };
        let validated_thinking = match obj.get("thinking").filter(|v| !v.is_null()) {
            None => None,
            Some(v) => match v
                .as_str()
                .and_then(escurel_types::runtime::ThinkingLevel::parse)
            {
                Some(level) => Some(level),
                None => {
                    return Err(JsonRpcError::invalid_params(
                        "capture_event: `provenance.manual.thinking` must be `low`, `medium`, \
                         `high`, or `max`"
                            .to_owned(),
                    )
                    .with_code("manual_thinking_invalid", false));
                }
            },
        };
        if let Some(m) = validated_model {
            obj.insert("model".to_owned(), json!(m));
        }
        if let Some(t) = validated_thinking {
            obj.insert("thinking".to_owned(), json!(t.as_str()));
        }
        obj.remove("approved_plan_root_event_id");
        obj.remove("approved_plan_parent_event_id");
        obj.remove("approved_plan_lineage_verified");
        obj.insert("mode".to_owned(), json!(mode));
        obj.insert("requested_by".to_owned(), json!(caller.subject));
    }
    // An Evolve run spends a budget against an owner-authored problem page.
    // Bind the click to the stored bytes at capture time. The expected hash
    // comes from Workbench's displayed page; the stored hash is gateway-owned.
    let evolve_target_skill = escurel_types::evolve_labels::target_skill(&a.label_skill);
    let existing_evolve_event = if evolve_target_skill.is_some() {
        if let Some(event_id) = a.event_id.as_deref() {
            indexer.get_event(event_id).await.map_err(|e| {
                JsonRpcError::internal(format!("capture_event evolve_run retry: {e}"))
            })?
        } else {
            None
        }
    } else {
        None
    };
    if escurel_types::evolve_labels::is_gated_label(&a.label_skill)
        && let Some(existing) = existing_evolve_event.as_ref()
    {
        let requested_manual = a.provenance.as_ref().and_then(|p| p.get("manual"));
        let stored_manual = &existing.provenance["manual"];
        if existing.kind != escurel_index::EventKind::User
            || existing.label_skill != a.label_skill
            || existing.instance_page_id.as_deref() != a.instance_page_id.as_deref()
            || existing.provenance["captured_by"] != caller.subject
            || requested_manual.and_then(|m| m.get("mode")) != stored_manual.get("mode")
            || requested_manual.and_then(|m| m.get("harness")) != stored_manual.get("harness")
            || requested_manual.and_then(|m| m.get("approved_plan_run_id"))
                != stored_manual.get("approved_plan_run_id")
            || requested_manual.and_then(|m| m.get("expected_page_sha256"))
                != stored_manual.get("expected_page_sha256")
            || requested_manual.and_then(|m| m.get("expected_winner_program_id"))
                != stored_manual.get("expected_winner_program_id")
            || requested_manual.and_then(|m| m.get("expected_validation_report_sha256"))
                != stored_manual.get("expected_validation_report_sha256")
            || requested_manual.and_then(|m| m.get("confirm")) != stored_manual.get("confirm")
            || requested_manual.and_then(|m| m.get("review_note"))
                != stored_manual.get("review_note")
            || requested_manual.and_then(|m| m.get("expected_test_sha256"))
                != stored_manual.get("expected_test_sha256")
            || requested_manual.and_then(|m| m.get("rule_sha256s"))
                != stored_manual.get("rule_sha256s")
        {
            return Err(JsonRpcError::invalid_params(
                "capture_event: Evolve event ID belongs to another request".to_owned(),
            ));
        }
    }
    let mut verified_revision = None;
    if let Some(expected_skill) = evolve_target_skill.filter(|_| existing_evolve_event.is_none()) {
        let target = a
            .instance_page_id
            .as_deref()
            .filter(|id| !id.is_empty())
            .ok_or_else(|| {
                JsonRpcError::invalid_params(
                    "capture_event: evolve_run needs a target problem page".to_owned(),
                )
            })?;
        let expanded = indexer
            .expand(target, None, None)
            .await
            .map_err(|e| JsonRpcError::internal(format!("capture_event evolve_run type: {e}")))?
            .ok_or_else(|| {
                JsonRpcError::invalid_params(
                    "capture_event: target problem page unavailable".to_owned(),
                )
            })?;
        if expanded.page.page_kind != PageKind::Instance || expanded.page.skill != expected_skill {
            return Err(JsonRpcError::invalid_params(format!(
                "capture_event: {} target must be an {expected_skill} instance",
                a.label_skill
            )));
        }
        let allowed = if escurel_types::evolve_labels::is_control_label(&a.label_skill) {
            expanded.frontmatter["owner_subject"] == caller.subject
                && indexer
                    .may_read_instance(&caller, &expanded.page.skill, &expanded.frontmatter)
                    .await
                    .map_err(|e| {
                        JsonRpcError::internal(format!(
                            "capture_event evolve validation read acl: {e}"
                        ))
                    })?
        } else {
            indexer
                .may_assign_event_target(&caller, target)
                .await
                .map_err(|e| JsonRpcError::internal(format!("capture_event evolve run acl: {e}")))?
        };
        if !allowed {
            return Err(JsonRpcError::invalid_params(
                "capture_event: target page unavailable to requester".to_owned(),
            ));
        }
        let content = indexer
            .read_page_markdown(target)
            .await
            .map_err(|e| JsonRpcError::internal(format!("capture_event evolve_run page: {e}")))?
            .ok_or_else(|| {
                JsonRpcError::invalid_params(
                    "capture_event: target problem page unavailable".to_owned(),
                )
            })?;
        use sha2::{Digest, Sha256};
        let current_hash = format!("{:x}", Sha256::digest(content.as_bytes()));
        let manual = a
            .provenance
            .as_mut()
            .and_then(|p| p.get_mut("manual"))
            .and_then(Value::as_object_mut)
            .ok_or_else(|| {
                JsonRpcError::invalid_params(
                    "capture_event: evolve_run needs provenance.manual".to_owned(),
                )
            })?;
        if manual.get("expected_page_sha256").and_then(Value::as_str) != Some(current_hash.as_str())
        {
            return Err(JsonRpcError::invalid_params(
                "capture_event: problem page changed since review".to_owned(),
            ));
        }
        if matches!(
            a.label_skill.as_str(),
            "evolve_preflight" | "evolve_prepare_source"
        ) && manual.get("mode").and_then(Value::as_str) != Some("run")
        {
            return Err(JsonRpcError::invalid_params(
                "capture_event: Evolve preflight must run in the background".to_owned(),
            ));
        }
        if a.label_skill == "evolve_validate"
            && (manual.get("mode").and_then(Value::as_str) != Some("run")
                || !matches!(
                    expanded.frontmatter["status"].as_str(),
                    Some("completed" | "finished")
                )
                || expanded.frontmatter["next_validation_action"] != "evolve_validate_winner"
                || manual.get("expected_winner_program_id")
                    != expanded.frontmatter.get("best_program_id"))
        {
            return Err(JsonRpcError::invalid_params(
                "capture_event: evolve validation needs the current completed winner".to_owned(),
            ));
        }
        // The comparison page is both the request and, later, the result. Only a page that
        // is still waiting for its comparison can be clicked, so a finished (or forged
        // "completed") page is never recomputed.
        if a.label_skill == "evolve_compare"
            && (manual.get("mode").and_then(Value::as_str) != Some("run")
                || expanded.frontmatter["status"] != "requested"
                || expanded.frontmatter["next_comparison_action"] != "evolve_compare")
        {
            return Err(JsonRpcError::invalid_params(
                "capture_event: evolve comparison needs a page that is awaiting its comparison"
                    .to_owned(),
            ));
        }
        if a.label_skill == "evolve_publish_candidate"
            && (manual.get("mode").and_then(Value::as_str) != Some("run")
                || manual.get("confirm") != Some(&json!(true))
                || expanded.frontmatter["effective_passed"] != true
                || expanded.frontmatter["status"] != "passed"
                || expanded.frontmatter["next_candidate_action"] != "evolve_publish_candidate"
                || manual.get("expected_winner_program_id")
                    != expanded.frontmatter.get("winner_program_id")
                || manual.get("expected_validation_report_sha256")
                    != expanded.frontmatter.get("report_sha256"))
        {
            return Err(JsonRpcError::invalid_params(
                    "capture_event: candidate publication needs the current passed report and explicit confirmation"
                        .to_owned(),
                ));
        }
        if matches!(
            a.label_skill.as_str(),
            "evolve_rules_propose" | "evolve_rules_test" | "evolve_rules_approve"
        ) && manual.get("mode").and_then(Value::as_str) != Some("run")
        {
            return Err(JsonRpcError::invalid_params(
                "capture_event: rule discovery runs in the background".to_owned(),
            ));
        }
        // A candidate batch is tested exactly once; only one still waiting for it can be clicked.
        if a.label_skill == "evolve_rules_test"
            && (expanded.frontmatter["status"] != "proposed"
                || expanded.frontmatter["next_rule_action"] != "evolve_rules_test")
        {
            return Err(JsonRpcError::invalid_params(
                "capture_event: rule test needs a proposed batch that has not been tested"
                    .to_owned(),
            ));
        }
        // Approval is the human decision: it names the exact test the person reviewed and only
        // rules that test supported, and it needs an explicit boolean confirmation.
        if a.label_skill == "evolve_rules_approve" {
            let is_hash = |v: &Value| {
                v.as_str()
                    .is_some_and(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
            };
            let supported = expanded.frontmatter["supported_rule_sha256s"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let chosen = manual
                .get("rule_sha256s")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let distinct = chosen
                .iter()
                .collect::<std::collections::HashSet<_>>()
                .len();
            if manual.get("confirm") != Some(&json!(true))
                || expanded.frontmatter["status"] != "tested"
                || expanded.frontmatter["next_rule_action"] != "evolve_rules_approve"
                || !manual.get("expected_test_sha256").is_some_and(is_hash)
                || manual.get("expected_test_sha256") != expanded.frontmatter.get("test_sha256")
                || chosen.is_empty()
                || chosen.len() > 64
                || distinct != chosen.len()
                || !chosen.iter().all(|r| is_hash(r) && supported.contains(r))
            {
                return Err(JsonRpcError::invalid_params(
                    "capture_event: rule approval needs the current tested batch, its exact test, supported rules and explicit confirmation"
                        .to_owned(),
                ));
            }
        }
        manual.remove("target_page_sha256");
        manual.remove("target_page_sha256_gateway_verified");
        manual.insert("target_page_sha256".to_owned(), json!(current_hash));
        manual.insert(
            "target_page_sha256_gateway_verified".to_owned(),
            json!(true),
        );
        verified_revision = Some(current_hash);
    }
    // #390: `event_id` is the idempotency key, so "" would make EVERY
    // id-less capture the same event — first writer wins, each later one
    // silently discarded with a success receipt. An empty/whitespace key
    // is a caller bug; refuse it. An ABSENT key still mints a ULID.
    if a.event_id.as_deref().is_some_and(|id| id.trim().is_empty()) {
        return Err(JsonRpcError::invalid_params(
            "capture_event: `event_id` must be non-empty when supplied — it is              the idempotency key (omit it to mint a server id)"
                .to_owned(),
        ));
    }
    // An undated capture gets the gateway's clock (owner decision
    // 2026-09-23): a page's history and the inbox order by `at`, and a
    // null there sorted a row last for ever. A caller's own `at` is kept.
    if a.at.as_deref().is_none_or(|s| s.trim().is_empty()) {
        a.at = Some(escurel_index::now_rfc3339_micros());
    }
    let (root_event_id, run_id) = match (&control, &thread_close) {
        (Some(c), _) => (c.root_event_id.clone(), c.run_id.clone()),
        (_, Some(t)) => (Some(t.root_event_id.clone()), None),
        _ => match caller.root_event_id.filter(|r| !r.is_empty()) {
            // A per-run token captures inside its run: the lineage is the verified token's, never the
            // caller's `provenance.runner` block (which the runner trusts for the next hop, and which
            // separation of duties follows back to the person who asked for the run).
            Some(root) => {
                stamp_run_lineage(indexer, &caller, &mut a.event_id, &mut a.provenance).await?;
                (
                    Some(root.to_owned()),
                    caller
                        .run_id
                        .filter(|r| !r.is_empty())
                        .map(str::to_owned)
                        .or_else(|| lineage_from_provenance(a.provenance.as_ref()).1),
                )
            }
            None => {
                let approved_plan_id = a
                    .provenance
                    .as_ref()
                    .and_then(|p| p.get("manual"))
                    .and_then(|m| m.get("approved_plan_run_id"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned);
                if let Some(plan_run_id) = approved_plan_id {
                    let _ = resolve_approved_plan_lineage(
                        indexer,
                        &caller,
                        event_acl,
                        &plan_run_id,
                        &mut a.provenance,
                    )
                    .await?;
                }
                lineage_from_provenance(a.provenance.as_ref())
            }
        },
    };
    let mut provenance =
        stamp_captured_by(a.provenance, caller.subject, caller.actor).map(|mut p| {
            crate::bridge_gate::stamp_turn(&mut p, bridge, caller.token_groups);
            p
        });
    // A capture inside a run carries the run's requester forward (gateway-owned).
    if let Some(p) = provenance.as_mut() {
        crate::mcp::tools_drafts::stamp_run_requester(indexer, &caller, "capture_event", p).await?;
    }
    let requested = NewEvent {
        event_id: a.event_id,
        at: a.at,
        source: a.source,
        mime: a.mime,
        label_skill: a.label_skill,
        instance_page_id: a.instance_page_id,
        title: a.title,
        body: a.body,
        provenance,
        kind,
        root_event_id,
        run_id,
    };
    // A re-capture of a known `event_id` is a REPLAY: the stored first-writer event comes back, and
    // the caller is told so (an agent retrying after a timeout must be able to tell "stored now" from
    // "was already stored").
    let replayed = match requested.event_id.as_deref() {
        Some(id) => indexer
            .get_event(id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("capture_event: {e}")))?
            .is_some(),
        None => false,
    };
    // A label no skill answers to is stored (the caller may be ahead of the corpus), but nothing will
    // process it: say so, with the way out, instead of minting a silent dead inbox event.
    let unknown_label = if requested.label_skill.starts_with("escurel:") {
        false
    } else {
        // By id, so a pack's skill counts; the path as well, for a page the index does not hold.
        indexer
            .skill(&requested.label_skill)
            .await
            .map_err(|e| JsonRpcError::internal(format!("capture_event: {e}")))?
            .is_none()
            && indexer
                .read_page_markdown(&format!("markdown/skills/{}.md", requested.label_skill))
                .await
                .map_err(|e| JsonRpcError::internal(format!("capture_event: {e}")))?
                .is_none()
    };
    let mut stored = match verified_revision.as_deref() {
        Some(sha256) => {
            indexer
                .capture_evolve_event(requested.clone(), sha256)
                .await
        }
        None => indexer.capture_event(requested.clone()).await,
    }
    .map_err(|e| JsonRpcError::internal(format!("capture_event: {e}")))?;
    if escurel_types::evolve_labels::is_control_label(&requested.label_skill)
        && stored.label_skill == requested.label_skill
    {
        // This is an Evolve control request, not a runnable skill. Keep it
        // in event history and lineage while removing it from the runner's
        // work inbox before webhook notification.
        let target = requested.instance_page_id.as_deref().ok_or_else(|| {
            JsonRpcError::internal("validation event has no target after capture".to_owned())
        })?;
        indexer
            .assign_event(&stored.event_id, target)
            .await
            .map_err(|e| {
                JsonRpcError::internal(format!("capture_event validation routing: {e}"))
            })?;
        stored = indexer
            .get_event(&stored.event_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("capture_event validation readback: {e}")))?
            .ok_or_else(|| {
                JsonRpcError::internal("validation event missing after routing".to_owned())
            })?;
    }
    // A runner's heartbeat is unbounded by construction; keep the tail that
    // answers "what is the runner's state now?" (workbench backend P2-4).
    if requested.label_skill == RUNNER_STATUS_LABEL
        && let Err(e) = indexer
            .prune_label_events(RUNNER_STATUS_LABEL, RUNNER_STATUS_KEEP)
            .await
    {
        tracing::warn!(error = %e, "capture_event: runner-status prune failed (rows kept)");
    }

    // `capture_event` is idempotent on `event_id` and returns the STORED
    // (first-writer) row — which quietly makes it a READ, and so a way
    // around every filter below if the id can be guessed. It can be:
    // `event_id` IS the caller's idempotency key, chosen client-side.
    //
    // A caller who may not see the stored row gets its OWN submission back
    // instead, wearing the stored id — indistinguishable from a first
    // capture, disclosing neither the other caller's content nor the fact
    // that the id was taken. The owner's retry is untouched: it can read
    // the stored row, so it still gets the authoritative first-writer event
    // that makes a retry converge instead of forking.
    let private = indexer
        .requires_private_event_acl(&stored)
        .await
        .map_err(|e| JsonRpcError::internal(format!("capture_event acl: {e}")))?;
    let visible = (event_acl == crate::server::EventAclMode::Off && !private)
        || indexer
            .may_read_event(&caller, &stored)
            .await
            .map_err(|e| JsonRpcError::internal(format!("capture_event acl: {e}")))?;
    if !visible && event_acl == crate::server::EventAclMode::Log {
        tracing::warn!(
            subject = %caller.subject, event_id = %stored.event_id,
            "event-ACL would hide this idempotent read-back (log mode) — showing"
        );
    }
    let shows_stored = visible || (event_acl == crate::server::EventAclMode::Log && !private);
    let mut event = if shows_stored {
        event_to_json(&stored)
    } else {
        event_to_json(&echoed_event(&stored, &requested))
    };
    // The flag is computed from the stored row, so it is only the caller's to see when the row is:
    // a hidden collision must read exactly like a first capture, or `replayed` tells a guesser the
    // id is taken.
    if replayed && shows_stored {
        event["replayed"] = json!(true);
    }
    if unknown_label {
        event["issues"] = json!([{
            "severity": "warning",
            "code": "unknown_label_skill",
            "location": "label_skill",
            "message": format!(
                "no skill `{}` exists in this tenant, so nothing will process this event",
                requested.label_skill
            ),
            "suggestion": "call `list_skills` for the valid ids; to start a skill action use \
                           `label_skill=<action.event>` from `list_skills.actions[]`",
        }]);
    }
    // Notify any external processor of the new inbox item (opt-in,
    // fire-and-forget; never fails the capture). The gateway is
    // single-tenant per indexer, so `indexer.tenant()` is the
    // authoritative tenant we stamp into the delivered payload (#147).
    //
    // Always the STORED event, never the echo above: the webhook is a
    // server-to-server announcement of what is in the store, and a
    // subscriber that received the echo would process a row that does not
    // exist. The echo exists to withhold data from a caller, not to lie to
    // the pipeline.
    announce_captured(webhook, events_tx, indexer, stored);
    Ok(event)
}

/// The response for an idempotent re-capture the caller may NOT read: its
/// own submission, wearing the stored `event_id` and `status`.
///
/// Everything else — title, body, provenance, source, the first writer's
/// timestamp — comes from what THIS caller sent, so the response carries no
/// bit of the stored row and reads exactly like a first capture. Only
/// `event_id` (which the caller supplied anyway) and `status` (always
/// `inbox` for a fresh capture) come from the store.
fn echoed_event(stored: &EventInfo, requested: &NewEvent) -> EventInfo {
    EventInfo {
        event_id: stored.event_id.clone(),
        at: requested.at.clone(),
        source: requested.source.clone(),
        mime: requested.mime.clone(),
        label_skill: requested.label_skill.clone(),
        instance_page_id: requested.instance_page_id.clone(),
        status: "inbox".to_owned(),
        title: requested.title.clone(),
        body: requested.body.clone(),
        provenance: requested.provenance.clone().unwrap_or(Value::Null),
        kind: requested.kind,
        // A first capture reads back SELF-ROOTED; the echo must too, or a
        // guessed id that answers `root_event_id: null` says the id is taken.
        root_event_id: requested
            .root_event_id
            .clone()
            .or_else(|| Some(stored.event_id.clone())),
        run_id: requested.run_id.clone(),
    }
}
