//! Single-attempt execution, read-back reconciliation, transcript upload,
//! workflow reduction, and outbound courier terminal delivery.

use std::time::Duration;

use escurel_client::{Client, SecretString};
use escurel_obs::Metrics;
use escurel_runner_core::{
    Autonomy, ConfirmedEffect, DeadLetterReason, Ledger, ReconcileError, RunnerConfig,
    StepTerminal, TaskContext, Trigger, classify_client_error, confirm_draft, confirm_effect,
    drive_workflow,
};
use escurel_runner_harness::Harness;

use crate::harness_select::{PooledClientMap, meters_model, pooled_client_with_token};
use crate::skill_improvement;
use crate::state::{AttemptSink, record_run_event, record_run_terminal};

/// [`escurel_runner_core::resolve_run_agent`], retried with the run's backoff up to its attempts
/// cap. `Err` names why the pages stayed unreadable.
pub(crate) async fn resolve_run_agent_retrying(
    client: &Client,
    trigger: &Trigger,
    config: &RunnerConfig,
) -> Result<
    (
        Option<escurel_runner_core::SkillContract>,
        escurel_runner_core::AgentChoice,
    ),
    String,
> {
    let tries = config.max_attempts.max(1);
    let mut last = String::new();
    for attempt in 1..=tries {
        match escurel_runner_core::resolve_run_agent(client, trigger).await {
            Ok(resolved) => return Ok(resolved),
            Err(e) => {
                last = e.to_string();
                tracing::warn!(target: "escurel_runner", event_id = %trigger.event_id, attempt,
                    error = %e, "the skill or agent page could not be read");
                if attempt < tries {
                    tokio::time::sleep(config.retry_backoff).await;
                }
            }
        }
    }
    Err(format!(
        "the skill's contract or its agent page could not be read ({last}); not running the \
         skill without its agent"
    ))
}

/// Store the run's transcript (#822) and return the `{records, bytes,
/// sha256}` that `run-finished.transcript` records (informational: readers
/// fetch the transcript by run id). Best-effort like every run
/// event: a refused upload is logged and counted
/// (`escurel_runner_run_events_failed_total{kind="transcript"}`) and the run
/// is unaffected.
///
/// Uploaded with a token for exactly this run when one is available (minted by
/// the runner, or the run-bound token minted by the gateway for the attempt),
/// so the gateway's own-run rule applies; when no run token can be minted or
/// the per-run bearer cannot upload (e.g. Solo local mode without a signing
/// key, or an unusable agent subject), falls back to the runner's own
/// credential (`client`), which the gateway accepts via `may_keep_books`.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn store_transcript(
    client: &escurel_client::Client,
    gateway_url: &str,
    tokens: &escurel_runner_core::TokenSource,
    trigger: &escurel_runner_core::Trigger,
    run: &escurel_runner_core::RunClaims,
    attempt_run_token: Option<&SecretString>,
    metrics: &Metrics,
    records: &[escurel_runner_core::TranscriptRecord],
) -> Option<escurel_types::run_record::TranscriptSummary> {
    let (jsonl, _) = escurel_runner_core::to_jsonl(records)?;
    let preferred_token = match tokens.mint_agent(&trigger.label_skill, 300, Some(run), None) {
        Ok(Some(token)) => Some(SecretString::from(token)),
        Ok(None) => attempt_run_token.cloned(),
        Err(e) => {
            tracing::warn!(
                target: "escurel_runner",
                run_id = %run.run_id,
                error = %e,
                "transcript: could not mint per-run token; falling back to runner credential"
            );
            attempt_run_token.cloned()
        }
    };
    if let Some(token) = preferred_token {
        match pooled_client_with_token(gateway_url, token).await {
            Ok(run_client) => {
                match run_client
                    .with_run_id(&run.run_id)
                    .put_run_transcript(&run.run_id, jsonl.clone())
                    .await
                {
                    Ok(stored) => {
                        return Some(escurel_types::run_record::TranscriptSummary {
                            records: stored.records,
                            bytes: stored.bytes,
                            sha256: stored.sha256,
                        });
                    }
                    Err(e) => {
                        let non_retryable_payload = matches!(
                            &e,
                            escurel_client::Error::JsonRpc { data_code: Some(code), .. }
                                if matches!(
                                    code.as_str(),
                                    "transcript_exists"
                                        | "transcript_too_large"
                                        | "transcript_malformed"
                                )
                        );
                        if non_retryable_payload {
                            record_run_event(metrics, "transcript", Err(e));
                            return None;
                        }
                        tracing::warn!(
                            target: "escurel_runner",
                            run_id = %run.run_id,
                            error = %e,
                            "transcript: upload with per-run token failed; retrying with runner credential"
                        );
                    }
                }
            }
            Err(e) => {
                tracing::warn!(
                    target: "escurel_runner",
                    run_id = %run.run_id,
                    error = %e,
                    "transcript: could not connect per-run client; falling back to runner credential"
                );
            }
        }
    }
    match client.put_run_transcript(&run.run_id, jsonl).await {
        Ok(stored) => Some(escurel_types::run_record::TranscriptSummary {
            records: stored.records,
            bytes: stored.bytes,
            sha256: stored.sha256,
        }),
        Err(e) => {
            record_run_event(metrics, "transcript", Err(e));
            None
        }
    }
}

/// Drive the workflow reducer on a run's terminal transition, dead-lettering
/// the run if the reducer pass errors (async-ops Phase 0.3, Bug B).
///
/// Called on EVERY terminal transition of a `trigger.workflow` run — not just a
/// confirmed non-held write — so a converged no-op, a held draft, or a failed
/// step advances (or terminates) the parent operation instead of wedging it at
/// `running`. On an `Advanced`/`Held` terminal the run's own effect already
/// landed and was recorded `processed`; if the reducer then fails, the run is
/// dead-lettered (`ReducerFailed`) so the stall surfaces to the DLQ rather than
/// masquerading as a clean success. On a `Failed` terminal the run is already
/// terminal, so a reducer error is only logged.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn drive_workflow_or_deadletter(
    client: &escurel_client::Client,
    ledger: &Ledger,
    metrics: &Metrics,
    trigger: &Trigger,
    run_id: &escurel_runner_core::RunId,
    effect: Option<&escurel_runner_core::ConfirmedEffect>,
    terminal: StepTerminal,
    max_runs_per_root: u64,
    outbound_url: Option<&str>,
    outbound_bearer: Option<&str>,
) {
    match drive_workflow(
        client,
        trigger,
        &run_id.0,
        effect,
        terminal,
        max_runs_per_root,
    )
    .await
    {
        Ok(outcome) => {
            tracing::info!(
                target: "escurel_runner",
                event_id = %trigger.event_id,
                run_id = %run_id,
                terminal = ?terminal,
                emitted = outcome.emitted.len(),
                "workflow: reducer drove operation on terminal transition"
            );
            // Channel delivery (async-ops Phase 3): a terminal operation with a
            // stored conversation reference is delivered to the channel's
            // proactive seam. Fire-and-forget, best-effort — never derails the
            // run; at-least-once, the courier dedups on operation_id.
            if let (Some(delivery), Some(url)) = (outcome.delivery, outbound_url) {
                deliver_terminal(url, outbound_bearer, &delivery).await;
            }
        }
        Err(e) => {
            let progressed = matches!(terminal, StepTerminal::Advanced | StepTerminal::Held);
            if progressed {
                if let Err(dl) = ledger.dead_letter(run_id, DeadLetterReason::ReducerFailed) {
                    tracing::error!(
                        target: "escurel_runner",
                        event_id = %trigger.event_id,
                        run_id = %run_id,
                        error = %dl,
                        "workflow: could not dead-letter run after a reducer failure"
                    );
                } else {
                    record_run_terminal(metrics, &trigger.tenant, "dead_letter");
                }
                // F-4: record a terminal operation status so the run board and
                // the DLQ agree — otherwise the operation stays at whatever it
                // last reported (typically `running`) while a DLQ row exists.
                if let Some(wf) = &trigger.workflow {
                    escurel_runner_core::record_status_best_effort(
                        client,
                        &wf.run,
                        &trigger.event_id,
                        escurel_runner_core::OperationStatus::Failed,
                        &wf.phase,
                        "reducer_failed",
                        None,
                    )
                    .await;
                }
                tracing::warn!(
                    target: "escurel_runner",
                    event_id = %trigger.event_id,
                    run_id = %run_id,
                    error = %e,
                    "workflow: reducer pass failed; run dead-lettered (Bug B)"
                );
            } else {
                // A `Failed` terminal is already terminal in the ledger; the
                // reducer error is at most a missed best-effort status write.
                tracing::warn!(
                    target: "escurel_runner",
                    event_id = %trigger.event_id,
                    run_id = %run_id,
                    error = %e,
                    "workflow: reducer status pass on a failed run errored (run already terminal)"
                );
            }
        }
    }
}

/// Per-request deadline for best-effort outbound terminal deliveries to a
/// channel courier (replaces an unbounded bare `reqwest::Client::new()`).
const OUTBOUND_DELIVERY_TIMEOUT: Duration = Duration::from_secs(15);

/// Maximum response body read from a channel courier callback (64 KiB).
const MAX_DELIVERY_RESPONSE_BYTES: usize = 64 * 1024;

/// Process-wide pooled outbound HTTP clients for channel courier deliveries,
/// keyed by `(origin, ESCUREL_CONFIG)` so proxy/CA settings are loaded once
/// per origin and keep-alive sockets are reused across deliveries.
static POOLED_OUTBOUND_CLIENTS: std::sync::OnceLock<PooledClientMap<reqwest::Client>> =
    std::sync::OnceLock::new();

fn outbound_delivery_client(outbound_url: &str) -> Result<reqwest::Client, String> {
    let origin = reqwest::Url::parse(outbound_url)
        .map(|u| u.origin().ascii_serialization())
        .unwrap_or_else(|_| outbound_url.to_owned());
    let key = (origin, std::env::var("ESCUREL_CONFIG").ok());
    let cache = POOLED_OUTBOUND_CLIENTS
        .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    if let Some(client) = cache
        .lock()
        .expect("pooled outbound clients mutex")
        .get(&key)
        .cloned()
    {
        return Ok(client);
    }
    let opts = escurel_net::OutboundClientOptions::from_effective_config(None)
        .map_err(|e| format!("proxy config: {e}"))?
        .with_timeout(Some(OUTBOUND_DELIVERY_TIMEOUT));
    let client = escurel_net::build_outbound_client(Some(outbound_url), opts)
        .map_err(|e| format!("build outbound HTTP client: {e}"))?;
    cache
        .lock()
        .expect("pooled outbound clients mutex")
        .insert(key, client.clone());
    Ok(client)
}

/// Deliver a terminal operation result to the channel courier's proactive seam
/// (async-ops Phase 3). Best-effort fire-and-forget: a `POST <outbound_url>`
/// with `{operation_id, status, conversation_ref}`. A delivery failure is
/// logged, never propagated — the run already reached its terminal, and the
/// delivery is at-least-once (the courier dedups on `operation_id`).
pub(crate) async fn deliver_terminal(
    outbound_url: &str,
    outbound_bearer: Option<&str>,
    delivery: &escurel_runner_core::TerminalDelivery,
) {
    let mut body = serde_json::json!({
        "operation_id": delivery.operation_id,
        "status": delivery.status,
        "conversation_ref": delivery.conversation_ref,
    });
    // A selective PROGRESS delivery carries a human note; hand it to the receiver
    // as the `result` it already renders, so the courier posts the note verbatim
    // ("⏳ Working on …"). A terminal delivery has no note — the receiver renders
    // the operation's own result (or a terse status fallback) as before.
    if let Some(note) = &delivery.note {
        body["result"] = serde_json::json!({ "text": note });
    }
    // The CHANNEL's tenant, as recorded when the operation started. Present
    // only when the operation recorded one — omitted rather than null, so a
    // courier can distinguish "no binding available" (started before this
    // existed, or off-chat) from "a binding that says nothing".
    if let Some(tenant) = &delivery.channel_tenant {
        body["channel_tenant"] = serde_json::json!(tenant);
    }
    // A succeeded operation's produced-artifact reference (fleet #801, option D):
    // a delegated step returns only this, so the receiver resolves + renders it
    // into the reply when there is no already-rendered `result`. Omitted (not
    // null) when the operation produced no artifact.
    if let Some(result_ref) = &delivery.result_ref {
        body["result_ref"] = result_ref.clone();
    }
    let client = match outbound_delivery_client(outbound_url) {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!(
                target: "escurel_runner",
                operation = %delivery.operation_id,
                error = %e,
                "delivery: could not build outbound HTTP client (best-effort)"
            );
            return;
        }
    };
    // The agent's delivery receiver (`AGENT_ASYNC_CALLBACK_BEARER`) refuses a
    // callback with no/ wrong bearer (401). Attach it when configured; a sink
    // that requires none (a pull-only deploy, a test stub) leaves it unset.
    // `outbound_delivery_client` enforces `Policy::none()`, explicit timeouts,
    // and `[network.proxy]` + additive CA settings.
    let mut req = client.post(outbound_url).json(&body);
    if let Some(bearer) = outbound_bearer {
        req = req.bearer_auth(bearer);
    }
    match req.send().await {
        Ok(resp) => {
            let status = resp.status();
            let read_res = escurel_net::read_body_limited(resp, MAX_DELIVERY_RESPONSE_BYTES).await;
            if let Err(e) = read_res {
                tracing::warn!(
                    target: "escurel_runner",
                    operation = %delivery.operation_id,
                    http_status = status.as_u16(),
                    error = %e,
                    "delivery: courier response body exceeded cap or failed to read (best-effort)"
                );
            } else if status.is_success() {
                tracing::info!(
                    target: "escurel_runner",
                    operation = %delivery.operation_id,
                    status = %delivery.status,
                    "delivery: terminal operation delivered to channel courier"
                );
            } else {
                tracing::warn!(
                    target: "escurel_runner",
                    operation = %delivery.operation_id,
                    http_status = status.as_u16(),
                    "delivery: courier rejected the terminal delivery (best-effort; not retried here)"
                );
            }
        }
        Err(e) => tracing::warn!(
            target: "escurel_runner",
            operation = %delivery.operation_id,
            error = %e.without_url(),
            "delivery: could not reach the channel courier (best-effort)"
        ),
    }
}

/// One full reconciler attempt (#155): package the trigger, run the harness,
/// then **read back over `/mcp`** to confirm the effect. Returns the
/// [`ConfirmedEffect`] on success, or a classified [`ReconcileError`] the
/// retry loop uses to decide retry-vs-fail-fast.
///
/// Classification of this attempt's failures:
/// - a packaging `/mcp` read failure → classified via
///   [`classify_client_error`] (transport/5xx transient, 4xx/protocol
///   permanent);
/// - an adapter-level harness error (`Spawn`/`Timeout`/`Io`) → **transient**
///   (a flapping subprocess/host may recover);
/// - a `NonZeroExit` or `BadOutcome` → **permanent** (the harness is broken
///   in a way a re-run won't fix);
/// - a clean-but-`Failed` harness outcome → **permanent** (it ran and decided
///   it could not do the work);
/// - read-back not yet converged → **transient** (the idempotent
///   `assign_event`/`update_page` re-run can finish a partial success).
// Eight inputs describe one attempt of one run (its identity, its harness,
// where to report what it did); bundling them would only move the count.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn attempt_run(
    trigger: &Trigger,
    client: &Client,
    config: &RunnerConfig,
    tokens: &escurel_runner_core::TokenSource,
    harness: &dyn Harness,
    ledger: &escurel_runner_core::Ledger,
    captured: Option<&escurel_runner_core::SkillInstructions>,
    attempt: u32,
    run: Option<&escurel_runner_core::RunClaims>,
    grant: escurel_runner_core::RunGrant<'_>,
    cancel: &escurel_runner_core::Cancel,
    inject: Option<&escurel_runner_core::InjectInbox>,
    sink: &std::sync::Mutex<AttemptSink>,
) -> Result<ConfirmedEffect, ReconcileError> {
    let mut task: TaskContext = escurel_runner_core::package_captured(
        trigger,
        client,
        config,
        Some(tokens),
        run,
        grant,
        captured,
    )
    .await
    .map_err(|e| {
        tracing::warn!(
            target: "escurel_runner",
            event_id = %trigger.event_id,
            attempt,
            error = %e,
            "dispatch: packaging failed"
        );
        // `run-finished.error` names why the run never reached a harness.
        if let Ok(mut s) = sink.lock() {
            s.last_error = Some(e.to_string());
        }
        package_error_to_reconcile(e)
    })?;
    task.cancel = Some(cancel.clone());
    if trigger.label_skill == "escurel-skill-improvement" {
        return skill_improvement::execute(
            trigger,
            client,
            config,
            ledger,
            run.map(|r| r.run_id.as_str()).unwrap_or(""),
            &task,
            cancel,
            sink,
        )
        .await;
    }
    task.inject = inject.cloned();
    if task.has_run_token()
        && let Ok(mut s) = sink.lock()
    {
        s.run_token = Some(SecretString::from(task.token_str().to_owned()));
    }
    let transcript = escurel_runner_core::TranscriptSink::new(attempt);
    task.transcript = Some(transcript.clone());
    task.prior_model_tokens = sink
        .lock()
        .ok()
        .and_then(|s| s.usage.as_ref().and_then(|u| u.billed_tokens))
        .unwrap_or(0);
    // Cancelled while packaging (or between attempts): don't start a harness.
    if cancel.is_cancelled() {
        return Err(ReconcileError::Cancelled(
            "cancelled before the harness started".to_owned(),
        ));
    }

    // The instance is read as the identity that writes it: the run's own token
    // (a runner credential may hold none of the skill's groups, so under an
    // enforced read ACL it would never see the page). The events are still
    // read with the runner's.
    let run_client = pooled_client_with_token(
        &config.gateway_url,
        SecretString::from(task.token_str().to_owned()),
    )
    .await
    .map_err(|e| ReconcileError::Permanent(format!("the run's token is unusable: {e}")))?;
    // The instance as it stands BEFORE the agent runs, so a write can be told
    // from a run that touched nothing. Only for a pre-flagged auto run, which
    // is the only shape `assign_confirmed_write` acts on.
    let version_before = match (&trigger.instance_page_id, task.autonomy) {
        (Some(page), Autonomy::Auto) => {
            escurel_runner_core::instance_version(&run_client, page).await?
        }
        _ => None,
    };

    // Carried past the match so the read-back below can tell "the harness
    // named a page" from "it named nothing" — the latter is only meaningful
    // once the gateway has also been asked.
    let ran = harness.run(&task).await;
    // Whatever the attempt's outcome: a failed attempt's record is the one an
    // auditor most wants.
    if let Ok(mut s) = sink.lock() {
        s.transcript.extend(transcript.take());
    }
    let (harness_produced, harness_reported_failure, harness_result_ref) = match ran {
        Ok(outcome) => {
            tracing::info!(
                target: "escurel_runner",
                event_id = %trigger.event_id,
                harness = %harness.name(),
                attempt,
                ok = outcome.ok,
                tool_calls = outcome.tool_calls,
                produced_instance = ?outcome.produced_instance,
                summary = %outcome.summary,
                "dispatch: harness completed"
            );
            // A planning run (P2-5b) reported its plan and stopped: a
            // clean terminal with nothing to confirm, never a write to
            // reconcile.
            if task.plan_mode {
                if let Ok(mut s) = sink.lock() {
                    s.summary = outcome.summary.clone();
                    s.tool_calls = outcome.tool_calls;
                    s.add_usage(outcome.usage.as_ref());
                }
                return Err(if outcome.ok {
                    ReconcileError::Converged(
                        "planned: the harness reported its plan and stopped".to_owned(),
                    )
                } else {
                    ReconcileError::Permanent(outcome.summary)
                });
            }
            if let Ok(mut s) = sink.lock() {
                s.summary = outcome.summary.clone();
                s.reply = outcome.reply.clone();
                s.tool_calls = outcome.tool_calls;
                s.add_usage(outcome.usage.as_ref());
                s.autonomy = Some(match task.autonomy {
                    Autonomy::Auto => "auto",
                    Autonomy::Review => "review",
                    Autonomy::Confirm => "confirm",
                });
            }
            // A self-reported FAILURE is not evidence either.
            //
            // This used to return here, before the read-back — which
            // contradicted the rule stated eight lines below and enforced
            // everywhere else in this function: the gateway is the authority,
            // never the harness's own account of itself. Measured in the
            // cluster on 2026-09-06: a Gemini run created a draft
            // (`create_draft` → `status: ok`), kept talking, hit the turn cap,
            // and reported failure. The run was recorded `failed
            // (retriable re-drive)` for work that had landed — and a re-drive
            // would have produced a SECOND draft for a page whose rule is
            // one draft per page.
            //
            // So carry the report past the read-back and let it decide. If
            // the gateway confirms an effect, the run succeeded whatever the
            // model said; if it confirms nothing, this becomes the permanent
            // failure it always was, with the harness's own words attached.
            let reported_failure = (!outcome.ok).then(|| outcome.summary.clone());
            // NB: "produced no instance + no pre-flagged target" is NOT by
            // itself a no-op, and treating it as one was a real bug. Both
            // real LLM adapters hardcode `produced_instance: None` — their
            // envelopes do not name the page the model wrote — so this fired
            // on every unflagged `claude`/`codex` run, including ones that
            // had just written a page and assigned the event. The run was
            // recorded `processed` with no effect, and never cascaded. Only
            // the `echo` stub reports a produced instance, which is why the
            // suite never saw it.
            //
            // The gateway is the authority, so ask it first (below) and
            // decide afterwards. `result_ref` is the harness's own — a produced
            // artifact the gateway read-back cannot observe — so it rides
            // through to the confirmed effect verbatim.
            (
                outcome.produced_instance,
                reported_failure,
                outcome.result_ref,
            )
        }
        Err(e) => {
            tracing::warn!(
                target: "escurel_runner",
                event_id = %trigger.event_id,
                attempt,
                error = %e,
                "dispatch: harness run failed"
            );
            if let Ok(mut s) = sink.lock() {
                s.last_error = Some(e.to_string());
            }
            if meters_model(harness.name())
                && !matches!(e, escurel_runner_harness::HarnessError::Preflight { .. })
            {
                return Err(ReconcileError::Permanent(format!(
                    "model usage unknown after adapter error: {e}"
                )));
            }
            return Err(harness_error_to_reconcile(&e));
        }
    };

    // Don't trust the harness: read back over `/mcp` to confirm the event is
    // processed + bound and the instance's version advanced (#155). For an
    // unflagged trigger this now resolves the instance the agent chose, via
    // the by-event lookup — `assign_event` recorded the binding.
    // WHAT to confirm depends on what the skill allowed the run to do. A
    // review run leaves the event in the inbox on purpose, so the landed-write
    // read-back would never converge — it would burn every retry and
    // dead-letter each held write.
    //
    // First, finish the bookkeeping the agent may not have: bind the event to
    // the page the runner flagged, when the gateway confirms that page was
    // actually written. See `assign_confirmed_write` for why this is the
    // runner's job and how narrow it is.
    if task.autonomy == Autonomy::Auto {
        match escurel_runner_core::assign_confirmed_write(
            client,
            &run_client,
            trigger,
            version_before.as_deref(),
        )
        .await
        {
            Ok(true) => tracing::info!(
                target: "escurel_runner",
                event_id = %trigger.event_id,
                harness = %harness.name(),
                attempt,
                "dispatch: the write landed and the agent did not assign; runner bound the event"
            ),
            Ok(false) => {}
            // Not fatal on its own: the read-back below decides. If the
            // assignment was genuinely needed it will report the event
            // unprocessed, which is the same transient it always was.
            Err(e) => tracing::warn!(
                target: "escurel_runner",
                event_id = %trigger.event_id,
                error = %e,
                "dispatch: could not bind the event after a confirmed write"
            ),
        }
    }

    let confirmed = match task.autonomy {
        Autonomy::Auto => confirm_effect(client, &run_client, trigger).await,
        Autonomy::Review | Autonomy::Confirm => confirm_draft(client, trigger).await,
    };
    match confirmed {
        Ok(mut effect) => {
            // Carry the harness's produced-artifact reference onto the confirmed
            // effect (async-ops Phase 4): the gateway read-back cannot observe it,
            // so it comes only from the harness's own outcome. The driver stamps
            // it onto the terminal `succeeded` status event.
            effect.result_ref = harness_result_ref;
            if let Some(summary) = &harness_reported_failure {
                // Worth a line: the model said it failed and the gateway
                // disagrees. The gateway wins, and someone should know the
                // harness is stopping short of its own success.
                tracing::info!(
                    target: "escurel_runner",
                    event_id = %trigger.event_id,
                    harness = %harness.name(),
                    attempt,
                    summary = %summary,
                    "dispatch: harness reported failure but the gateway confirms the effect; \
                     taking the gateway's word"
                );
            }
            Ok(effect)
        }
        // The harness said it failed and the gateway confirms nothing. Now
        // the report is the answer, and re-running will not change it.
        Err(_) if harness_reported_failure.is_some() => Err(ReconcileError::Permanent(format!(
            "harness {} reported a failed outcome and the gateway confirms no effect: {}",
            harness.name(),
            harness_reported_failure.unwrap_or_default()
        ))),
        // Read-back could not confirm anything, the harness reported no
        // produced instance, and nothing was pre-flagged: the agent ran
        // cleanly and genuinely did nothing. Terminate CLEANLY (#156/#157)
        // rather than burning retries on a read-back that will not converge
        // and then recording `failed` — a converged cascade hop ends here.
        //
        // This is deliberately the LAST resort, not the first check: it fires
        // only once the gateway has been asked and had no effect to report.
        Err(ReconcileError::Transient(reason))
            if harness_produced.is_none() && trigger.instance_page_id.is_none() =>
        {
            Err(ReconcileError::Converged(format!(
                "harness ran cleanly and the gateway reports no effect ({reason})"
            )))
        }
        // The same rule for a REVIEW run, where "produced" means something
        // different and the two clauses above do not fire.
        //
        // Under `autonomy: review` the only effect that counts is a DRAFT,
        // and `confirm_draft` has just asked the gateway and been told there
        // is none. A `produced_instance` from the harness is then not
        // evidence of an effect: an agent that read a page and concluded
        // nothing needed changing names that page, because naming it is how
        // it says what the event was about. Requiring `harness_produced` to
        // be absent therefore never converges a review no-op — it retries it.
        //
        // Measured on lab, 2026-09-12. The agent answered "Event already
        // covered by existing note; no page modification needed" and named
        // the note. The run was retried, and on the second attempt the agent
        // did the only thing that would satisfy the read-back: it created a
        // draft of a page it had just said needed no change. A human then
        // found that card in their review queue, indistinguishable from real
        // work until they opened it.
        //
        // Asking twice and taking the second answer is not a retry; it is
        // pressure. An agent given a tool and asked again will use it.
        Err(ReconcileError::Transient(reason)) if task.autonomy == Autonomy::Review => {
            Err(ReconcileError::Converged(format!(
                "review run: the harness ran cleanly and the gateway holds no \
                 draft for this event ({reason})"
            )))
        }
        Err(e) => Err(e),
    }
}

/// Map a packaging error to a reconcile classification. A `/mcp` read failure
/// is classified by its underlying client error; the other variants (skill
/// not found, missing token) are permanent — a re-run can't conjure a missing
/// skill or token.
fn package_error_to_reconcile(e: escurel_runner_core::PackageError) -> ReconcileError {
    match e {
        escurel_runner_core::PackageError::Client { source, .. } => classify_client_error(&source),
        // The gateway may mint on the next attempt; never run without the run's own token.
        escurel_runner_core::PackageError::RunToken(why) => ReconcileError::Transient(why),
        other => ReconcileError::Permanent(other.to_string()),
    }
}

/// Map an adapter-level harness error to a reconcile classification. Spawn /
/// timeout / I/O / upstream are transient (the host, subprocess or upstream
/// may recover); a non-zero
/// exit is permanent; **unparseable output** is its own `BadOutput` variant so
/// the dispatch loop dead-letters it `bad_output` (#158).
fn harness_error_to_reconcile(e: &escurel_runner_harness::HarnessError) -> ReconcileError {
    use escurel_runner_harness::HarnessError as H;
    match e {
        // `Upstream` is transient by the same reasoning as `Spawn`: a 429
        // from the model API or a gateway that blinked is exactly what the
        // retry policy exists for. A genuinely permanent misconfiguration
        // (a revoked key) will exhaust `max_attempts` and dead-letter with
        // the upstream's own message attached, which is the diagnosis.
        H::Spawn { .. }
        | H::Timeout { .. }
        | H::Io { .. }
        | H::Upstream { .. }
        | H::Preflight { .. } => ReconcileError::Transient(e.to_string()),
        H::BadOutcome { .. } => ReconcileError::BadOutput(e.to_string()),
        H::Cancelled { .. } => ReconcileError::Cancelled(e.to_string()),
        // Permanent, and deliberately so: the harness refused this task
        // before running it, and a retry re-runs the same refusal. The
        // dead-letter carries the reason, which names the harness that can
        // run it — the operator changes the selector, not the retry budget.
        H::NonZeroExit { .. } | H::Unsupported { .. } => ReconcileError::Permanent(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use axum::Router;
    use axum::routing::post;
    use serde_json::json;

    use crate::state::tests::trigger_with_label;

    #[tokio::test]
    async fn store_transcript_falls_back_to_runner_client_when_mint_agent_errors() {
        use axum::extract::State as AxumState;
        use rsa::pkcs8::EncodePrivateKey;

        #[derive(Clone, Default)]
        struct MockTranscriptGw {
            stored: Arc<std::sync::Mutex<Vec<(String, String)>>>,
        }

        async fn mcp_handler(
            AxumState(gw): AxumState<MockTranscriptGw>,
            axum::Json(body): axum::Json<serde_json::Value>,
        ) -> axum::Json<serde_json::Value> {
            let id = body.get("id").cloned().unwrap_or(json!(1));
            let tool = body["params"]["name"].as_str().unwrap_or("");
            if tool == "put_run_transcript" {
                let args = &body["params"]["arguments"];
                let run_id = args["run_id"].as_str().unwrap_or("").to_owned();
                let records = args["records"].as_str().unwrap_or("").to_owned();
                let count = records.lines().filter(|l| !l.trim().is_empty()).count() as u64;
                let bytes = records.len() as u64;
                gw.stored.lock().unwrap().push((run_id, records));
                let payload = json!({
                    "records": count,
                    "bytes": bytes,
                    "sha256": "sha256:0000"
                })
                .to_string();
                return axum::Json(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [{ "type": "text", "text": payload }]
                    }
                }));
            }
            axum::Json(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "content": [{ "type": "text", "text": "{}" }]
                }
            }))
        }

        let gw = MockTranscriptGw::default();
        let app = Router::new()
            .route("/mcp", post(mcp_handler))
            .with_state(gw.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        let gateway_url = format!("http://{addr}");
        let client = escurel_client::Client::connect(
            &gateway_url,
            SecretString::from("runner-admin-bearer".to_owned()),
        )
        .await
        .expect("connect");

        let key = rsa::RsaPrivateKey::new(&mut rand::thread_rng(), 2048)
            .unwrap()
            .to_pkcs8_pem(rsa::pkcs8::LineEnding::LF)
            .unwrap()
            .to_string();
        let signer = escurel_runner_core::Signer::build(
            "https://issuer".into(),
            "escurel".into(),
            "acme".into(),
            None,
            &key,
        )
        .unwrap();
        let tokens = escurel_runner_core::TokenSource::Minted {
            signer,
            subject: "escurel-runner".into(),
            ttl_secs: 300,
            cached: std::sync::Mutex::new(None),
        };
        // A label_skill containing `:` causes `tokens.mint_agent` to return Err(UnusableAgentSubject).
        // `store_transcript` must fall back to the runner's own `client` rather than dropping the transcript.
        let trigger = trigger_with_label("evt-tx-fallback", "invalid:skill:label");
        let run = escurel_runner_core::RunClaims {
            run_id: "01HTXFallback".to_owned(),
            root_event_id: "evt-tx-fallback".to_owned(),
            trace_id: None,
        };
        let sink = escurel_runner_core::TranscriptSink::new(1);
        sink.record(
            escurel_runner_core::TranscriptEntry::new(
                escurel_runner_core::TranscriptKind::Message,
                "completed cleanly",
            ),
            &[],
        );
        let records = sink.take();
        let metrics = Metrics::new();

        let summary = store_transcript(
            &client,
            &gateway_url,
            &tokens,
            &trigger,
            &run,
            None,
            &metrics,
            &records,
        )
        .await;
        assert!(
            summary.is_some(),
            "store_transcript must fall back to runner client when mint_agent errors"
        );
        assert_eq!(summary.unwrap().records, 1);
        assert_eq!(gw.stored.lock().unwrap().len(), 1);
        server.abort();
    }

    #[tokio::test]
    async fn deliver_terminal_refuses_302_redirect_without_leaking_bearer() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let spy = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let spy_addr = spy.local_addr().unwrap();
        let spy_hits = Arc::new(AtomicUsize::new(0));
        let spy_hits_task = Arc::clone(&spy_hits);
        let spy_handle = tokio::spawn(async move {
            if let Ok((mut sock, _)) = spy.accept().await {
                spy_hits_task.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0u8; 2048];
                let _ = sock.read(&mut buf).await;
                let _ = sock
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n")
                    .await;
            }
        });

        let primary = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let primary_addr = primary.local_addr().unwrap();
        let primary_handle = tokio::spawn(async move {
            let (mut sock, _) = primary.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let _ = sock.read(&mut buf).await;
            let resp = format!(
                "HTTP/1.1 302 Found\r\nLocation: http://{spy_addr}/steal\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            let _ = sock.write_all(resp.as_bytes()).await;
        });

        let delivery = escurel_runner_core::TerminalDelivery {
            operation_id: "op-redir-1".to_owned(),
            status: "succeeded".to_owned(),
            conversation_ref: serde_json::json!({"chat": "c1"}),
            channel_tenant: Some("acme".to_owned()),
            result_ref: None,
            note: None,
        };
        deliver_terminal(
            &format!("http://{primary_addr}/deliver"),
            Some("SECRET_COURIER_BEARER"),
            &delivery,
        )
        .await;

        primary_handle.await.unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
        spy_handle.abort();
        assert_eq!(
            spy_hits.load(Ordering::SeqCst),
            0,
            "deliver_terminal must never follow 302 redirects or leak outbound_bearer"
        );
    }
}
