//! Run execution consumer loops: gateway boot barrier, retry/reconciliation
//! orchestration ([`dispatch_loop`]), cascade/workflow terminal handling, and
//! credential-less queue draining ([`drain_loop`]).

use std::sync::Arc;
use std::time::Duration;

use escurel_client::AssignEventRequest;
use escurel_obs::Metrics;
use escurel_runner_core::runtime::RuntimeGate;
use escurel_runner_core::{
    CascadeOutcome, DeadLetterReason, DispatchConsumer, Governor, Ledger, ReconcileError,
    RunFailure, RunId, RunStatus, RunnerConfig, StepTerminal, drive_workflow, emit_cascade,
    operation_has_terminal_status, run_with_retry,
};
use escurel_runner_harness::{Harness, RefusingHarness};
use tokio::sync::Notify;

use crate::attempt::{
    attempt_run, deliver_terminal, drive_workflow_or_deadletter, resolve_run_agent_retrying,
    store_transcript,
};
use crate::harness_select::{
    connect_now, meters_model, resolve_explicit_thinking, resolve_harness, select_model,
    select_thinking,
};
use crate::state::{AttemptSink, InflightSlots, record_run_event, record_run_terminal};

/// Block until the gateway answers a real call, or the process is draining.
///
/// The call is `list_skills`: a read every runner is already allowed to make
/// (it is in `ALLOWED_TOOLS`), cheap, and — unlike building a client — it
/// proves the far end is serving rather than merely addressable.
///
/// Backoff climbs to a ceiling rather than hammering: the thing being waited
/// for takes minutes by design, and a tight loop against a booting DuckLake
/// index is load on exactly the process that needs the CPU.
async fn await_gateway(
    config: &RunnerConfig,
    tokens: &escurel_runner_core::TokenSource,
    drained: &Arc<Notify>,
) {
    let mut backoff = Duration::from_secs(1);
    let ceiling = Duration::from_secs(30);
    let mut waited = Duration::ZERO;
    loop {
        if let Some(client) = connect_now(&config.gateway_url, tokens).await
            && client
                .list_skills(escurel_types::ListSkillsRequest::default())
                .await
                .is_ok()
        {
            if waited > Duration::ZERO {
                tracing::info!(
                    target: "escurel_runner",
                    waited_ms = waited.as_millis() as u64,
                    "gateway answered; dispatch starting"
                );
            }
            return;
        }
        // Said once, at the wait's start: a line every second for sixteen
        // minutes buries whatever else the boot has to say.
        if waited == Duration::ZERO {
            tracing::info!(
                target: "escurel_runner",
                gateway = %config.gateway_url,
                "gateway not answering yet; holding dispatch rather than \
                 spending run attempts on it"
            );
        }
        // A SIGTERM during the wait must not be ignored — draining is the one
        // thing more urgent than starting.
        tokio::select! {
            () = tokio::time::sleep(backoff) => {}
            () = drained.notified() => {
                drained.notify_one();
                return;
            }
        }
        waited += backoff;
        backoff = (backoff * 2).min(ceiling);
    }
}

/// The real dispatch loop (lifecycle steps 5-7): consume each `Trigger`,
/// `package` it ("skill body = instructions, `/mcp` = tools"), run the
/// selected `harness` (a real subprocess that makes the escurel writes via
/// its own `/mcp` calls), then **reconcile minimally** — read back that the
/// triggering event is now `processed` on the gateway — and mark the durable
/// ledger run terminal (`processed` on success, `failed` otherwise).
///
/// The full reconciler/retry policy is #155; this keeps the reconcile minimal
/// but REAL: the event genuinely becomes processed through the harness's
/// `/mcp` calls, and the ledger reflects the confirmed outcome.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn dispatch_loop(
    mut consumer: DispatchConsumer,
    ledger: Arc<Ledger>,
    config: RunnerConfig,
    tokens: Arc<escurel_runner_core::TokenSource>,
    harness: Arc<dyn Harness>,
    governor: Governor,
    metrics: Arc<Metrics>,
    inflight: InflightSlots,
    runs: escurel_runner_core::RunRegistry,
    gate: Option<Arc<RuntimeGate>>,
    drained: Arc<Notify>,
    status_notify: Arc<Notify>,
) {
    // A PROBE, not the client this loop will use.
    //
    // Failing to build one at boot is a configuration fault worth refusing
    // on. Keeping one is a different thing entirely: a minted bearer lives 30
    // minutes, so a client hoisted out of this loop starts 401ing half an
    // hour after every restart and never recovers — measured in the cluster,
    // where the runner answered /healthz for hours while every dispatch
    // failed `ExpiredSignature`. The client is rebuilt per trigger below.
    if connect_now(&config.gateway_url, &tokens).await.is_none() {
        // `connect_now` already logged which half failed.
        tracing::error!(
            target: "escurel_runner",
            "dispatch loop could not build a gateway client; dispatch disabled"
        );
        drained.notify_one();
        return;
    }
    // **Wait for the gateway to ANSWER before spending anything on it.**
    //
    // Building a client proves the config, not the dependency: it mints a
    // bearer and constructs an HTTP client without touching the far end. The
    // gateway rebuilds a DuckLake index over Google Drive at boot and its own
    // platform budgets 29 minutes for that; measured in the lab, 16.
    //
    // A runner started in the same rollout found six real inbox events
    // immediately and dead-lettered every one of them within seconds —
    // `max_attempts` is 3 with a short backoff, which is a sensible policy
    // for a run that FAILED and the wrong one entirely for a dependency that
    // has not started yet. Three attempts over a few seconds against
    // something allowed half an hour to boot.
    //
    // So the loop does not begin until one call has succeeded. Triggers wait
    // in the bounded queue and the inbox poller backstops whatever the queue
    // drops; nothing is consumed, nothing is dead-lettered, and the events
    // are still there when the gateway is. After first contact this stops
    // mattering: a gateway that has answered once and then fails is a genuine
    // transient failure, which is exactly what the retry policy is for.
    await_gateway(&config, &tokens, &drained).await;

    tracing::info!(
        target: "escurel_runner",
        harness = %harness.name(),
        "harness dispatch loop started"
    );

    while let Some(mut trigger) = consumer.recv().await {
        // Queue-depth observability (#158): sample after pulling this trigger.
        metrics.set_runner_queue_depth(0);
        // Cascade-depth high-water (#158).
        metrics.observe_runner_cascade_depth(trigger.lineage.depth as i64);

        // Fresh credential for THIS run (see the probe above).
        let client = match connect_now(&config.gateway_url, &tokens).await {
            Some(client) => client,
            None => {
                tracing::warn!(
                    target: "escurel_runner",
                    event_id = %trigger.event_id,
                    "dispatch: no gateway client for this trigger; leaving it for the poller"
                );
                inflight
                    .lock()
                    .expect("inflight slots mutex")
                    .remove(&trigger.event_id);
                continue;
            }
        };

        let run_id = match ledger.get_run(&trigger.tenant, &trigger.event_id) {
            Ok(Some(record)) => RunId(record.run_id),
            Ok(None) => {
                tracing::warn!(
                    target: "escurel_runner",
                    event_id = %trigger.event_id,
                    "dispatch: no ledger row for trigger; skipping"
                );
                inflight
                    .lock()
                    .expect("inflight slots mutex")
                    .remove(&trigger.event_id);
                continue;
            }
            Err(e) => {
                tracing::warn!(
                    target: "escurel_runner",
                    event_id = %trigger.event_id,
                    error = %e,
                    "dispatch: ledger lookup failed; skipping"
                );
                inflight
                    .lock()
                    .expect("inflight slots mutex")
                    .remove(&trigger.event_id);
                continue;
            }
        };

        // Tag this run's client so every tool call it makes carries the run
        // id. The gateway records it as a span field and mirrors the
        // `<run_id>.<seq>` request id into `request_id`/`trace_id`, so one
        // query returns the runner's lines for a run AND every gateway line
        // the run caused. Before this the two sides shared no identifier:
        // the runner minted its own trace id into event provenance and the
        // client sent neither header, so "a run went missing" had no query
        // behind it.
        let client = client.with_run_id(run_id.as_str());

        // One OTel trace per cascade lineage (#158): the ROOT hop mints a
        // trace id; deeper hops carry it forward via `provenance.runner`. The
        // run's root span uses this id, and the cascade emitter stamps the same
        // id onto the next hop's event so hop N+1 continues the SAME trace.
        if trigger.lineage.trace_id.is_none() {
            trigger.lineage.trace_id = Some(mint_trace_id());
        }
        let trace_id = trigger.lineage.trace_id.clone().unwrap_or_default();
        // The run's identity rides ON the per-run agent token (workbench
        // backend P1): the gateway stamps a draft's `run_id` / `root_event_id`
        // from it and authorises `report_progress` by it, so it is a claim the
        // runner signs, never a header the harness could set.
        // Cancellable from here to the terminal (workbench backend P2-3a).
        struct NotifyOnDrop(Arc<Notify>);
        impl Drop for NotifyOnDrop {
            fn drop(&mut self) {
                self.0.notify_one();
            }
        }
        let _notify_end = NotifyOnDrop(Arc::clone(&status_notify));
        let cancel = runs.register(run_id.as_str(), config.cancel_grace);
        status_notify.notify_one();
        let run_claims = escurel_runner_core::RunClaims {
            run_id: run_id.0.clone(),
            root_event_id: trigger.lineage.root_event_id.clone(),
            trace_id: Some(trace_id.clone()),
        };
        let run_span = tracing::info_span!(
            "runner.run",
            trace_id = %trace_id,
            root_event_id = %trigger.lineage.root_event_id,
            event_id = %trigger.event_id,
            depth = trigger.lineage.depth,
        );
        let _run_guard = run_span.enter();

        // ── async-ops: the workflow INVOCATION event is a control kick, not
        //    harness work ────────────────────────────────────────────────────
        // `start_operation` stamps the kick with a server-owned `phase: "invoke"`
        // targeting the run board. Dispatching it to the caller-scoped harness
        // makes the harness try to FOLD the event into the run board — a control
        // instance it must not write (the run board is the reducer's, and
        // `WORKFLOW_STEP_TOOLS` even denies the harness `assign_event`) — so the
        // event was never marked `processed` and EVERY operation dead-lettered
        // "event not yet processed". The echo suite missed it: echo's requester
        // owns the board and folds it cleanly, so only a real caller-scoped run
        // (the requester ≠ the runner) exposed it.
        //
        // Drive the reducer as the runner (admin): the "invocation pass" builds
        // an empty run state, emits the plan's first phase, and records
        // `running` (or `succeeded` + delivery for a one-phase plan); then the
        // runner (admin) assigns the invocation event to the run board so it is
        // `processed` and never re-triggers. Only the emitted phase STEPS run
        // under the caller-scoped harness, and those write their own produced
        // instances, which the requester owns.
        if let Some(wf) = trigger.workflow.clone().filter(|w| w.phase == "invoke") {
            // If a concurrent driver (crash recovery) already drove this
            // operation to a terminal state, do NOT re-drive it back to
            // `running`; just close the kick. (Normal operation has a single
            // driver — this only bites when a fresh runner's startup recovery
            // races the invocation of a board that already exists.)
            if operation_has_terminal_status(&client, &wf.run).await {
                let _ = client
                    .assign_event(AssignEventRequest {
                        event_id: trigger.event_id.clone(),
                        instance_page_id: wf.run.clone(),
                    })
                    .await;
                let _ = ledger.complete(&run_id, RunStatus::Processed, None);
                record_run_terminal(&metrics, &trigger.tenant, "processed");
                inflight
                    .lock()
                    .expect("inflight slots mutex")
                    .remove(&trigger.event_id);
                runs.finish(run_id.as_str());
                continue;
            }
            match drive_workflow(
                &client,
                &trigger,
                &run_id.0,
                None,
                StepTerminal::Advanced,
                config.max_runs_per_root,
            )
            .await
            {
                Ok(outcome) => {
                    // A one-phase plan completes on the invocation pass and
                    // carries a terminal delivery; a multi-phase plan is now
                    // `running` with `delivery: None`.
                    if let (Some(delivery), Some(url)) =
                        (outcome.delivery, config.outbound_url.as_deref())
                    {
                        deliver_terminal(url, config.outbound_bearer.as_deref(), &delivery).await;
                    }
                    // Close the kick: mark the invocation event processed on the
                    // run board (admin) so the poller stops re-delivering it.
                    if let Err(e) = client
                        .assign_event(AssignEventRequest {
                            event_id: trigger.event_id.clone(),
                            instance_page_id: wf.run.clone(),
                        })
                        .await
                    {
                        tracing::warn!(
                            target: "escurel_runner",
                            event_id = %trigger.event_id,
                            run_id = %run_id,
                            error = %e,
                            "workflow: could not mark the invocation event processed"
                        );
                    }
                    let _ = ledger.complete(&run_id, RunStatus::Processed, None);
                    record_run_terminal(&metrics, &trigger.tenant, "processed");
                    tracing::info!(
                        target: "escurel_runner",
                        event_id = %trigger.event_id,
                        run_id = %run_id,
                        emitted = outcome.emitted.len(),
                        "workflow: invocation drove the reducer; first phase emitted"
                    );
                }
                Err(e) => {
                    let _ = ledger.dead_letter(&run_id, DeadLetterReason::ReducerFailed);
                    record_run_terminal(&metrics, &trigger.tenant, "dead_letter");
                    tracing::warn!(
                        target: "escurel_runner",
                        event_id = %trigger.event_id,
                        run_id = %run_id,
                        error = %e,
                        "workflow: invocation reducer pass failed; run dead-lettered"
                    );
                }
            }
            inflight
                .lock()
                .expect("inflight slots mutex")
                .remove(&trigger.event_id);
            runs.finish(run_id.as_str());
            continue;
        }

        // Reconcile with retry: package + run the harness + read back over
        // `/mcp` to CONFIRM the effect, retrying transient failures with
        // backoff up to the attempts cap (#155).
        // The harness for THIS trigger, resolved once: a workflow step may
        // declare its own (`harness:` on the phase, else on the plan) and the
        // runner's configured one answers for everything else. Outside the
        // retry closure because a retry is the same step, not a new choice.
        // The skill's own asks (workbench backend P2-7): a `harness:` on the
        // skill page is honoured like a manual one, within the allow-list.
        // The agent profile the run executes as (#823). A page that could not be READ is not an
        // absent one: retried a few times, and if still unreadable the run ends `failed`
        // (retriable: the poller re-drives it) BEFORE any token is minted. Never a run on the
        // runner's own token because the skill's default agent went unread, and never a
        // dead-letter claiming the agent does not exist.
        let retained_policy = ledger.policy(run_id.as_str());
        let resolved = match &retained_policy {
            Ok(Some(policy)) => {
                escurel_runner_core::agent_for_trigger(&client, &trigger, Some(&policy.skill))
                    .await
                    .map(|agent| (Some(policy.skill.clone()), agent))
                    .map_err(|e| e.to_string())
            }
            Ok(None) => resolve_run_agent_retrying(&client, &trigger, &config).await,
            Err(error) => Err(format!("captured run policy could not be read: {error}")),
        };
        let (skill_contract, agent, mut preparation_error) = match resolved {
            Ok((contract, agent)) => (contract, agent, None),
            Err(e) => (None, escurel_runner_core::AgentChoice::None, Some(e)),
        };
        // `ESCUREL_RUNNER_DISPATCH=agent`, for a trigger that did not pass the
        // gate (a requeue the gate could not decide, a lone runner's held
        // webhook): no agent profile is declared for the skill, so this is not
        // the runner's work. Nothing runs and the event stays in the inbox; the
        // row is left retriable, so the run happens if an agent is declared.
        if preparation_error.is_none() && !config.dispatch.allows(&trigger, &agent) {
            tracing::info!(
                target: "escurel_runner",
                event_id = %trigger.event_id,
                label_skill = %trigger.label_skill,
                run_id = %run_id,
                "dispatch: ESCUREL_RUNNER_DISPATCH=agent and no agent profile is declared for \
                 the skill; not run, left in the inbox"
            );
            let _ = ledger.mark(&run_id, RunStatus::Failed);
            inflight
                .lock()
                .expect("inflight slots mutex")
                .remove(&trigger.event_id);
            runs.finish(run_id.as_str());
            continue;
        }
        if trigger.chat.is_none() && skill_contract.is_none() && preparation_error.is_none() {
            preparation_error =
                Some("skill missing; cannot capture instructions for this run".to_owned());
        }
        let profile = agent.profile();
        // An agent's harness and model stand in for the skill's own asks.
        let skill_harness = profile
            .and_then(|p| p.harness.clone())
            .or_else(|| skill_contract.as_ref().and_then(|c| c.harness.clone()));
        // The skill's write groups: what a narrowed token (P3-6) and an agent
        // token (#823) carry — none when the skill declares no grant or could
        // not be read, which fails closed to a token that can write nothing.
        let write_groups: Vec<String> = skill_contract
            .as_ref()
            .map(|c| c.write_groups.clone())
            .unwrap_or_default();
        let narrow_groups = config.agent_narrow.then_some(write_groups.as_slice());
        // An agent narrows a run to what the skill grants, then its own
        // scopes (enforced by the gateway) narrow that further.
        let grant = match (profile, narrow_groups) {
            (Some(profile), _) => escurel_runner_core::RunGrant::Agent {
                profile,
                groups: &write_groups,
            },
            (None, Some(groups)) => escurel_runner_core::RunGrant::Narrowed(groups),
            (None, None) => escurel_runner_core::RunGrant::Wide,
        };
        let step_harness = match &agent {
            escurel_runner_core::AgentChoice::Refused(reason) => {
                tracing::warn!(
                    target: "escurel_runner",
                    event_id = %trigger.event_id,
                    %reason,
                    "the run's agent cannot be used; refusing the run"
                );
                Arc::new(RefusingHarness::agent_refused(reason.clone())) as Arc<dyn Harness>
            }
            _ => resolve_harness(&config, &harness, &trigger, skill_harness.as_deref()),
        };
        // The skill's `model:` (after `manual.model` and `agent.model`), within
        // ESCUREL_RUNNER_MODEL_ALLOW; else, for a chat run, the operator's
        // ESCUREL_RUNNER_CHAT_MODEL. A workflow step (the multi-step kind)
        // takes the harness's long model.
        let skill_model = profile
            .and_then(|p| p.model.as_deref())
            .or_else(|| skill_contract.as_ref().and_then(|c| c.model.as_deref()));
        let explicit_thinking = resolve_explicit_thinking(
            &trigger,
            profile.and_then(|p| p.thinking),
            skill_contract.as_ref().and_then(|c| c.thinking),
        );
        let (step_harness, step_model, step_thinking) = match &retained_policy {
            Ok(Some(policy)) if !matches!(agent, escurel_runner_core::AgentChoice::Refused(_)) => {
                let selected = resolve_harness(&config, &harness, &trigger, Some(&policy.harness));
                let (selected, model) =
                    select_model(&config, selected, policy.model.as_deref(), &trigger);
                let (selected, thinking) =
                    select_thinking(&config, selected, model.as_deref(), policy.thinking, false);
                (selected, model, thinking)
            }
            _ => {
                let (selected, model) = select_model(&config, step_harness, skill_model, &trigger);
                let (selected, thinking) =
                    select_thinking(&config, selected, model.as_deref(), explicit_thinking, true);
                (selected, model, thinking)
            }
        };
        // Capture durably BEFORE any attempt. All settings and instructions came from
        // one skill expansion; automatic attempts receive that exact captured body.
        // A failure to persist fails closed, never an unrecorded execution.
        let captured = skill_contract
            .as_ref()
            .and_then(|c| c.instructions.as_ref());
        if trigger.chat.is_none()
            && matches!(retained_policy, Ok(None))
            && let Some(skill) = &skill_contract
        {
            let policy = escurel_runner_core::RunPolicy {
                skill: skill.clone(),
                harness: step_harness.name().to_owned(),
                model: step_model.clone(),
                thinking: step_thinking,
                agent: profile.map(|p| p.id.clone()),
            };
            if let Err(error) = ledger.capture_policy(run_id.as_str(), &policy) {
                preparation_error =
                    Some(format!("could not retain the run's skill policy: {error}"));
            }
        }
        // The agent's own concurrency cap (`max_concurrent`), then a global
        // harness-subprocess permit (#158, bounds spawns across all tenants),
        // both held across the whole run. Agent first, so a run queued behind
        // its busy agent holds no global slot.
        let _run_permits = governor
            .acquire_run(profile.map(|p| (p.id.as_str(), p.max_concurrent)))
            .await;
        status_notify.notify_one();
        // The run's lifecycle as `escurel:run` events (workbench backend
        // P1): a projection of the ledger for the humans watching the run,
        // best-effort — a refusal is logged and counted, never acted on.
        let run_ctx = escurel_runner_core::RunEventCtx {
            runner_id: Some(config.runner_id.clone()),
            runner_ledger_id: ledger.identity().ok(),
            skill_revision: if trigger.chat.is_none() && preparation_error.is_none() {
                captured.map(|i| i.revision.clone())
            } else {
                None
            },
            predecessor_run_id: ledger.predecessor(run_id.as_str()).ok().flatten(),
            run_id: run_id.0.clone(),
            root_event_id: trigger.lineage.root_event_id.clone(),
            trigger_event_id: trigger.event_id.clone(),
            skill: Some(trigger.label_skill.clone()).filter(|s| !s.is_empty()),
            agent: profile.map(|p| p.id.clone()),
            parent_run_id: trigger.lineage.parent_run_id.clone(),
            depth: trigger.lineage.depth,
            lineage_path: trigger.lineage.lineage_path.clone(),
            instance_path: trigger.lineage.instance_path.clone(),
            trace_id: Some(trace_id.clone()),
            harness: step_harness.name().to_owned(),
            model: step_model,
            thinking: step_thinking,
            max_attempts: config.max_attempts,
            target_page_id: trigger.instance_page_id.clone(),
            manual: trigger
                .manual
                .as_ref()
                .map(escurel_runner_core::ManualStart::to_value),
        };
        // The run's entry learns who runs it, so a control verb that needs
        // the harness (an injection) can answer and record it.
        // A harness that takes injections (#820) gets an inbox for them.
        let inject = runs.attach(
            run_id.as_str(),
            run_ctx.clone(),
            step_harness.supports_inject(),
        );
        let emit_events = config.emit_run_events;
        if emit_events {
            record_run_event(&metrics, "started", run_ctx.emit_started(&client).await);
        }
        // What the last attempt reported — the harness summary, its tool-call
        // count and the packaged autonomy — for `run-finished`.
        let attempt_sink = std::sync::Mutex::new(AttemptSink::default());
        let (client_ref, ctx_ref, metrics_ref, sink_ref) =
            (&client, &run_ctx, &metrics, &attempt_sink);
        if let Some(reason) = &preparation_error
            && let Ok(mut s) = attempt_sink.lock()
        {
            s.last_error = Some(reason.clone());
        }
        let report = if preparation_error.is_some() {
            escurel_runner_core::RunReport {
                confirmed: None,
                converged_no_op: false,
                failure: None,
                attempts: 0,
            }
        } else {
            run_with_retry(&config, |attempt| {
                // BOUNDED. The gateway client times out one request at 60s, but a
                // run is not one request — a dozen model turns, each with tool
                // calls, times the attempts cap. A run that stalled sat `pending`
                // holding an in-flight quota slot, not terminal enough to block a
                // re-delivery and not re-drivable either, because the poller's
                // seen-set already holds its event id.
                //
                // A subprocess timeout is transient. A Gemini timeout leaves
                // provider usage unknown, so retrying could exceed the run budget.
                // The harness for THIS trigger: a workflow step may declare its
                // own, and the runner's configured one answers for everything
                // else.
                let fut = attempt_run(
                    &trigger,
                    &client,
                    &config,
                    &tokens,
                    step_harness.as_ref(),
                    &ledger,
                    captured,
                    attempt,
                    Some(&run_claims),
                    grant,
                    &cancel,
                    inject.as_ref(),
                    sink_ref,
                );
                let bound = config.run_timeout;
                // Every in-process HTTP harness meters the model: an abandoned
                // attempt's usage is unknown, so a retry could overrun the budget.
                let gemini_budgeted = meters_model(step_harness.name());
                async move {
                    let started_at = escurel_runner_core::now_ts();
                    let result = match tokio::time::timeout(bound, fut).await {
                        Ok(result) => result,
                        Err(_) if gemini_budgeted => Err(ReconcileError::Permanent(format!(
                            "model usage unknown: run attempt exceeded {}ms and was abandoned",
                            bound.as_millis()
                        ))),
                        Err(_) => Err(ReconcileError::Transient(format!(
                            "run attempt exceeded {}s and was abandoned",
                            bound.as_secs()
                        ))),
                    };
                    // An abandoned attempt never reached `attempt_run`'s own error
                    // path, so the sink has to hear about it here: a chat run's
                    // failure turn says WHY (`timeout`), and `run-finished.error`
                    // names it.
                    if let Err(e) = &result
                        && e.to_string().contains("abandoned")
                        && let Ok(mut s) = sink_ref.lock()
                    {
                        s.last_error = Some(e.to_string());
                    }
                    if emit_events {
                        let (outcome, error) = match &result {
                            Ok(_) => ("ok", None),
                            Err(ReconcileError::Converged(r)) => ("converged", Some(r.clone())),
                            Err(ReconcileError::Cancelled(r)) => ("cancelled", Some(r.clone())),
                            Err(e) if e.to_string().contains("abandoned") => {
                                ("timeout", Some(e.to_string()))
                            }
                            Err(e) => ("failed", Some(e.to_string())),
                        };
                        let report = escurel_runner_core::AttemptReport {
                            attempt,
                            started_at,
                            ended_at: escurel_runner_core::now_ts(),
                            outcome,
                            error,
                        };
                        record_run_event(
                            metrics_ref,
                            "attempt",
                            ctx_ref.emit_attempt(client_ref, &report).await,
                        );
                    }
                    result
                }
            })
            .await
        };

        // Outcome → terminal status:
        // - confirmed effect      → `processed` (+ produced instance/version);
        // - clean no-op (converged) → `processed` with no produced instance —
        //   a converged cascade hop ends tidily, NOT `failed` (#156/#157);
        // - retries exhausted / bad output / permanent → `dead_letter`
        //   (#158; permanent since the live smoke of P3: a retriable `failed`
        //   was re-claimed by the poller every interval as a new run);
        // - otherwise (no verdict — should not occur) → `failed` (retriable).
        // A plan-mode run's clean no-op is `planned`, not `processed`
        // (workbench backend P2-5b): nothing landed, on purpose.
        let planned = trigger.manual.as_ref().is_some_and(|m| m.mode == "plan");
        let result = match (&report.confirmed, report.converged_no_op, report.failure) {
            (Some(effect), _, _) => ledger.complete(
                &run_id,
                RunStatus::Processed,
                Some((effect.instance_page_id.as_str(), effect.version.as_str())),
            ),
            (None, true, _) if planned => {
                record_run_terminal(&metrics, &trigger.tenant, "planned");
                ledger.complete(&run_id, RunStatus::Planned, None)
            }
            (None, true, _) => ledger.complete(&run_id, RunStatus::Processed, None),
            (None, false, Some(RunFailure::RetriesExhausted)) => {
                record_run_terminal(&metrics, &trigger.tenant, "dead_letter");
                ledger.dead_letter(&run_id, DeadLetterReason::RetriesExhausted)
            }
            (None, false, Some(RunFailure::BadOutput)) => {
                record_run_terminal(&metrics, &trigger.tenant, "dead_letter");
                ledger.dead_letter(&run_id, DeadLetterReason::BadOutput)
            }
            (None, false, Some(RunFailure::Permanent)) => {
                record_run_terminal(&metrics, &trigger.tenant, "dead_letter");
                ledger.dead_letter(&run_id, DeadLetterReason::Permanent)
            }
            (None, false, Some(RunFailure::Cancelled)) => {
                record_run_terminal(&metrics, &trigger.tenant, "cancelled");
                ledger.complete(&run_id, RunStatus::Cancelled, None)
            }
            (None, false, _) => ledger.complete(&run_id, RunStatus::Failed, None),
        };
        // The run is no longer live; the requester's reason, if cancelled.
        let cancel_reason = runs
            .finish(run_id.as_str())
            .map(|r| r.unwrap_or_else(|| "cancelled".to_owned()));
        if emit_events {
            let finish = match (&report.confirmed, report.converged_no_op, report.failure) {
                (Some(effect), _, _) => escurel_runner_core::RunFinish::Processed {
                    produced: Some((effect.instance_page_id.clone(), effect.version.clone())),
                    held: effect.held,
                },
                (None, true, _) if planned => escurel_runner_core::RunFinish::Planned,
                (None, true, _) => escurel_runner_core::RunFinish::Processed {
                    produced: None,
                    held: false,
                },
                (None, false, Some(RunFailure::RetriesExhausted)) => {
                    escurel_runner_core::RunFinish::DeadLetter {
                        reason: "retries_exhausted".to_owned(),
                        error: attempt_sink.lock().ok().and_then(|s| s.last_error.clone()),
                    }
                }
                (None, false, Some(RunFailure::BadOutput)) => {
                    escurel_runner_core::RunFinish::DeadLetter {
                        reason: "bad_output".to_owned(),
                        error: attempt_sink.lock().ok().and_then(|s| s.last_error.clone()),
                    }
                }
                (None, false, Some(RunFailure::Permanent)) => {
                    escurel_runner_core::RunFinish::DeadLetter {
                        // A chat turn on a runner that cannot mint says WHY,
                        // not just that it will never succeed (AC7).
                        reason: if attempt_sink.lock().ok().is_some_and(|s| {
                            s.last_error.as_deref().is_some_and(|e| {
                                e.contains(escurel_runner_core::CHAT_REQUIRES_RUN_TOKENS)
                            })
                        }) {
                            escurel_runner_core::CHAT_REQUIRES_RUN_TOKENS.to_owned()
                        } else {
                            "permanent".to_owned()
                        },
                        error: attempt_sink.lock().ok().and_then(|s| s.last_error.clone()),
                    }
                }
                (None, false, Some(RunFailure::Cancelled)) => {
                    escurel_runner_core::RunFinish::Cancelled {
                        reason: cancel_reason
                            .clone()
                            .unwrap_or_else(|| "cancelled".to_owned()),
                    }
                }
                (None, false, _) => escurel_runner_core::RunFinish::Failed {
                    reason: if preparation_error.is_some() {
                        "preparation_error".to_owned()
                    } else {
                        "permanent".to_owned()
                    },
                    error: attempt_sink.lock().ok().and_then(|s| s.last_error.clone()),
                },
            };
            let sink = attempt_sink.lock().map(|s| s.clone()).unwrap_or_default();
            let transcript = store_transcript(
                &client,
                &config.gateway_url,
                &tokens,
                &trigger,
                &run_claims,
                sink.run_token.as_ref(),
                &metrics,
                &sink.transcript,
            )
            .await;
            if let Some(u) = &sink.usage {
                // The reported model, else the one this run chose.
                let model = u.model.as_deref().or(run_ctx.model.as_deref());
                metrics.add_runner_usage(
                    &trigger.tenant,
                    &trigger.label_skill,
                    model.unwrap_or("unknown"),
                    u.input_tokens,
                    u.output_tokens,
                    u.cost_usd,
                );
            }
            record_run_event(
                &metrics,
                "finished",
                run_ctx
                    .emit_finished(
                        &client,
                        report.attempts,
                        &finish,
                        &sink.summary,
                        sink.tool_calls,
                        sink.autonomy,
                        sink.usage.clone(),
                        transcript,
                    )
                    .await,
            );
        }
        // A chat run's assistant turn (governed chat agent): appended by the
        // runner with the run's token, for every terminal, after the ledger
        // and the lifecycle events recorded it.
        if let Some(turn) = &trigger.chat {
            let sink = attempt_sink.lock().map(|s| s.clone()).unwrap_or_default();
            let outcome = match (&report.confirmed, report.converged_no_op, report.failure) {
                (Some(_), _, _) | (None, true, _) => escurel_runner_core::ChatOutcome::Answered(
                    sink.reply.clone().unwrap_or_else(|| sink.summary.clone()),
                ),
                (None, false, Some(RunFailure::Cancelled)) => {
                    escurel_runner_core::ChatOutcome::Cancelled
                }
                _ => escurel_runner_core::ChatOutcome::failed_from(sink.last_error.as_deref()),
            };
            escurel_runner_core::post_chat_reply(
                &client,
                &config.gateway_url,
                &tokens,
                &trigger,
                turn,
                &run_claims,
                &outcome,
            )
            .await;
            metrics.observe_runner_chat_turn(
                outcome.status(),
                turn.received_at.elapsed().as_secs_f64(),
            );
        }
        if report.confirmed.is_none() && report.converged_no_op {
            record_run_terminal(&metrics, &trigger.tenant, "converged");
            tracing::info!(
                target: "escurel_runner",
                event_id = %trigger.event_id,
                run_id = %run_id,
                attempts = report.attempts,
                "dispatch: run was a clean no-op; recorded processed (converged, no cascade)"
            );
        }
        // Release the in-flight quota slot and local claim lease now this run reached a terminal.
        inflight
            .lock()
            .expect("inflight slots mutex")
            .remove(&trigger.event_id);
        if let Some(gate) = &gate {
            gate.release(&trigger.event_id);
        }
        match (&report.confirmed, result) {
            (Some(effect), Ok(())) => {
                record_run_terminal(&metrics, &trigger.tenant, "processed");
                tracing::info!(
                    target: "escurel_runner",
                    event_id = %trigger.event_id,
                    run_id = %run_id,
                    attempts = report.attempts,
                    instance = %effect.instance_page_id,
                    version = %effect.version,
                    "dispatch: run succeeded; recorded processed with produced instance + version"
                );
                // A HELD write ends here. It is a real, read-back effect —
                // recorded in the ledger with the draft's hash as its version
                // — but nothing has landed, so there is nothing for a
                // follow-on agent to react to and nothing for a workflow
                // reducer to advance. Cascading it would spend a whole
                // lineage's budget on a change a human may still refuse, and
                // would do it BEFORE they were asked.
                if effect.held {
                    // No second `record_run_terminal`: this arm already
                    // counted the run `processed`, and counting it twice
                    // would quietly inflate the metric the absorption curve
                    // is read from.
                    tracing::info!(
                        target: "escurel_runner",
                        event_id = %trigger.event_id,
                        run_id = %run_id,
                        target = %effect.instance_page_id,
                        draft_sha256 = %effect.version,
                        "dispatch: run produced a DRAFT awaiting a human; no cascade"
                    );
                    // A held draft in a WORKFLOW step pauses the operation for
                    // human approval (async-ops Phase 0.3): drive the reducer
                    // with a `Held` terminal so it records `awaiting_human` and
                    // does not advance the plan past the unapproved draft.
                    if trigger.workflow.is_some() {
                        drive_workflow_or_deadletter(
                            &client,
                            &ledger,
                            &metrics,
                            &trigger,
                            &run_id,
                            None,
                            StepTerminal::Held,
                            config.max_runs_per_root,
                            config.outbound_url.as_deref(),
                            config.outbound_bearer.as_deref(),
                        )
                        .await;
                    }
                    continue;
                }
                // Dynamic workflows: a confirmed write whose trigger carries a
                // `provenance.workflow` block drives the reducer instead of the
                // cascade — the cascade is the width-≤1 special case, the
                // reducer the general one. It emits the plan's next batch of
                // step events (each a §3.6-idempotent, lineage-tagged
                // `capture_event`), guarded by the same `admit` controls.
                if trigger.workflow.is_some() {
                    drive_workflow_or_deadletter(
                        &client,
                        &ledger,
                        &metrics,
                        &trigger,
                        &run_id,
                        Some(effect),
                        StepTerminal::Advanced,
                        config.max_runs_per_root,
                        config.outbound_url.as_deref(),
                        config.outbound_bearer.as_deref(),
                    )
                    .await;
                    continue;
                }
                // The "change → event" bridge (#156): a CONFIRMED successful
                // write may cascade a follow-on event describing the change.
                // The cascade decides (cross-skill change only) and tags the
                // emitted event with lineage; the new event re-enters the SAME
                // poll → trigger → package → harness → reconcile pipeline.
                // Fired only here — after a confirmed success — so a failed or
                // converged-no-op run never spuriously emits.
                match emit_cascade(&client, &trigger, &run_id.0, effect).await {
                    Ok(CascadeOutcome::Emitted {
                        event_id,
                        label_skill,
                    }) => tracing::info!(
                        target: "escurel_runner",
                        parent_event_id = %trigger.event_id,
                        parent_run_id = %run_id,
                        cascaded_event_id = %event_id,
                        label_skill = %label_skill,
                        depth = trigger.lineage.depth + 1,
                        "cascade: emitted lineage-tagged follow-on event"
                    ),
                    Ok(CascadeOutcome::NotAllowed { produced_skill }) => tracing::info!(
                        target: "escurel_runner",
                        event_id = %trigger.event_id,
                        produced_skill = %produced_skill,
                        "cascade: the skill's `actions` do not include the produced skill; no follow-on"
                    ),
                    Ok(CascadeOutcome::DepthCapped { max_depth }) => tracing::info!(
                        target: "escurel_runner",
                        event_id = %trigger.event_id,
                        max_depth,
                        "cascade: the skill's `cascade.max_depth` is reached; no follow-on"
                    ),
                    Ok(CascadeOutcome::NotCrossSkill) => tracing::debug!(
                        target: "escurel_runner",
                        event_id = %trigger.event_id,
                        "cascade: confirmed write is not a cross-skill change; no follow-on"
                    ),
                    Err(e) => tracing::warn!(
                        target: "escurel_runner",
                        event_id = %trigger.event_id,
                        error = %e,
                        "cascade: failed to emit follow-on event (run already recorded processed)"
                    ),
                }
            }
            (None, Ok(())) => {
                // Dynamic workflows (async-ops Phase 0.3, Bug A): a non-success
                // terminal must still advance or terminate the parent operation
                // — previously only a confirmed write drove the reducer, so
                // these wedged the operation at `running` forever. A converged
                // no-op advances the plan; every real failure resolves via the
                // failed phase's authored `on_exhausted` policy.
                //
                // On crew F-2: this arm is only reached once a run has hit a
                // LEDGER TERMINAL (dead-letter or fail-fast `failed`). A merely
                // *transient* error is retried WITHIN the run by the reconciler
                // (up to MAX_ATTEMPTS) and either clears (→ a confirmed write,
                // handled above) or exhausts (→ `RetriesExhausted`); it never
                // arrives here mid-retry. `Permanent` is a fail-fast terminal
                // with no automatic recovery (the seen-set blocks the poller's
                // re-claim within a process), so it too terminates the
                // operation rather than wedging it at `running`. The reason slug
                // rides into the status provenance (F-5). Additive to the
                // metrics/logging below.
                if trigger.workflow.is_some() {
                    let terminal = if report.converged_no_op {
                        Some(StepTerminal::Advanced)
                    } else {
                        match report.failure {
                            Some(RunFailure::RetriesExhausted) => {
                                Some(StepTerminal::Failed("retries_exhausted"))
                            }
                            Some(RunFailure::BadOutput) => Some(StepTerminal::Failed("bad_output")),
                            Some(RunFailure::Permanent) => Some(StepTerminal::Failed("permanent")),
                            // A cancelled step fails its operation with the
                            // reason a human can act on (P2-3a).
                            Some(RunFailure::Cancelled) => Some(StepTerminal::Failed("cancelled")),
                            // No failure and not converged: not a real terminal
                            // (should not occur) — leave the operation running.
                            None => None,
                        }
                    };
                    if let Some(terminal) = terminal {
                        drive_workflow_or_deadletter(
                            &client,
                            &ledger,
                            &metrics,
                            &trigger,
                            &run_id,
                            None,
                            terminal,
                            config.max_runs_per_root,
                            config.outbound_url.as_deref(),
                            config.outbound_bearer.as_deref(),
                        )
                        .await;
                    }
                }
                // Not confirmed, not converged: a dead-letter (retries/bad
                // output/permanent, already metered above) or a retriable
                // `failed` (no verdict at all).
                match report.failure {
                    Some(RunFailure::Permanent) => tracing::warn!(
                        target: "escurel_runner",
                        event_id = %trigger.event_id,
                        run_id = %run_id,
                        attempts = report.attempts,
                        reason = "permanent",
                        "dispatch: permanent failure; dead-lettered (event left in inbox; requeue to re-drive)"
                    ),
                    Some(RunFailure::RetriesExhausted) => tracing::warn!(
                        target: "escurel_runner",
                        event_id = %trigger.event_id,
                        run_id = %run_id,
                        attempts = report.attempts,
                        reason = "retries_exhausted",
                        "dispatch: retries exhausted; dead-lettered (event left in inbox)"
                    ),
                    Some(RunFailure::BadOutput) => tracing::warn!(
                        target: "escurel_runner",
                        event_id = %trigger.event_id,
                        run_id = %run_id,
                        reason = "bad_output",
                        "dispatch: unparseable harness output; dead-lettered (event left in inbox)"
                    ),
                    Some(RunFailure::Cancelled) => tracing::info!(
                        target: "escurel_runner",
                        event_id = %trigger.event_id,
                        run_id = %run_id,
                        reason = ?cancel_reason,
                        "dispatch: run cancelled; recorded cancelled (event left in inbox, no cascade)"
                    ),
                    // A clean no-op (converged, or a planning run) was already
                    // logged and metered above as its own terminal; it is not
                    // a failure (live smoke 2026-09-23: this arm counted every
                    // converged run as `failed` and said so in the log).
                    None if report.converged_no_op => {}
                    _ => {
                        record_run_terminal(&metrics, &trigger.tenant, "failed");
                        tracing::warn!(
                            target: "escurel_runner",
                            event_id = %trigger.event_id,
                            run_id = %run_id,
                            attempts = report.attempts,
                            "dispatch: no verdict; recorded failed (retriable re-drive)"
                        );
                    }
                }
            }
            (_, Err(e)) => tracing::warn!(
                target: "escurel_runner",
                event_id = %trigger.event_id,
                run_id = %run_id,
                error = %e,
                "dispatch: could not record run outcome"
            ),
        }
    }

    // The producer side closed (graceful shutdown): no more triggers and the
    // current run finished. Signal the drain-complete so SIGTERM can exit 0.
    tracing::info!(
        target: "escurel_runner",
        "dispatch loop drained (queue closed); signalling shutdown"
    );
    drained.notify_one();
}

/// Mint a fresh W3C-style trace id: 32 lowercase hex chars (128 bits). A
/// cascade-wide identifier shared by every hop of a lineage (#158).
fn mint_trace_id() -> String {
    let bits: u128 = ulid::Ulid::new().into();
    format!("{bits:032x}")
}

/// Drain the dispatch queue. A placeholder consumer until the harness
/// dispatcher + reconciler work-items land: it pulls each trigger off and —
/// standing in for the reconciler (lifecycle step 7) — moves the run to a
/// terminal `processed` status in the durable ledger. That terminal row is
/// what makes a later re-delivery of the same event idempotent (#149).
pub(crate) async fn drain_loop(mut consumer: DispatchConsumer, ledger: Arc<Ledger>) {
    while let Some(trigger) = consumer.recv().await {
        match ledger.get_run(&trigger.tenant, &trigger.event_id) {
            Ok(Some(record)) => {
                let run_id = escurel_runner_core::RunId(record.run_id);
                if let Err(e) = ledger.mark(&run_id, RunStatus::Processed) {
                    tracing::warn!(
                        target: "escurel_runner",
                        event_id = %trigger.event_id,
                        error = %e,
                        "drain: could not mark run processed"
                    );
                } else {
                    tracing::debug!(
                        target: "escurel_runner",
                        event_id = %trigger.event_id,
                        run_id = %run_id,
                        "drain: run reconciled (placeholder); marked processed"
                    );
                }
            }
            Ok(None) => tracing::warn!(
                target: "escurel_runner",
                event_id = %trigger.event_id,
                "drain: no ledger row for drained trigger"
            ),
            Err(e) => tracing::warn!(
                target: "escurel_runner",
                event_id = %trigger.event_id,
                error = %e,
                "drain: ledger lookup failed"
            ),
        }
    }
}
