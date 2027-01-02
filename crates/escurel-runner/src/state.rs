//! Shared runner state, admission gate, requeue helper, and run-event metrics.
//!
//! Holds [`AppState`], [`ControlDecisions`], [`InflightSlots`], and
//! [`AttemptSink`], plus the single admission chokepoint ([`gate_and_enqueue`])
//! shared by webhook and poller ingress and the single requeue helper
//! ([`enqueue_requeued`]) shared by `/dlq/requeue` and `escurel:run-control`.

use std::sync::Arc;
use std::time::Instant;

use escurel_client::{ListEventsRequest, SecretString};
use escurel_obs::Metrics;
use escurel_runner_core::runtime::RuntimeGate;
use escurel_runner_core::{
    Admission, DispatchQueue, EnqueueOutcome, Governor, Ledger, LedgerDecision, LoopLimits,
    QuotaDecision, RunStatus, Trigger, admit,
};
use escurel_runner_harness::Usage;
use tokio::sync::Notify;

use crate::harness_select::connect_now;
use crate::ws_wake;

/// In-flight quota slots keyed by `event_id` (#158). A slot is held for a
/// run's whole lifetime (queue → run → terminal) so the tenant's concurrency
/// budget reflects real in-flight work, not just the instant of admission.
pub(crate) type InflightSlots =
    Arc<std::sync::Mutex<std::collections::HashMap<String, escurel_runner_core::RunSlot>>>;

/// Shared listener state. Cheap to clone (an `Arc`-backed secret + a
/// cloneable dispatch-queue producer handle).
#[derive(Clone)]
pub(crate) struct AppState {
    /// Last result of the runner's reserved system-event write. A readable
    /// gateway alone cannot make Workbench plan review operational.
    pub(crate) control_plane_write: Arc<std::sync::atomic::AtomicU8>,
    /// Last successful system write, used to avoid reporting a stale green
    /// control plane when its status task has stopped making progress.
    pub(crate) control_plane_written_at: Arc<std::sync::Mutex<Option<Instant>>>,
    pub(crate) control_plane_max_age: std::time::Duration,
    /// Optional shared secret required on `POST /trigger`. When `Some`,
    /// the request must carry a valid HMAC-SHA256 signature of the body.
    pub(crate) webhook_secret: Option<Arc<str>>,
    /// The bounded dispatch queue both ingress paths converge on.
    pub(crate) queue: DispatchQueue,
    /// The durable run ledger — the idempotency authority (#149). The gate
    /// consults it before enqueueing so a re-delivered event is dropped.
    pub(crate) ledger: Arc<Ledger>,
    /// The live runs (workbench backend P2-3a, #820). `POST /debug/cancel`
    /// and the `escurel:run-control` subscriber cancel or steer a run
    /// through its entry.
    pub(crate) runs: escurel_runner_core::RunRegistry,
    /// Where and as whom to read the gateway when a requeue rebuilds a
    /// trigger from its event (`None` tokens = the dev/legacy path with no
    /// credentials: the bare trigger is enqueued as before).
    pub(crate) gateway_url: String,
    pub(crate) tokens: Option<Arc<escurel_runner_core::TokenSource>>,
    /// When the poller last completed a tick (epoch ms; 0 = never), for the
    /// status report's `last_poll_age_ms`.
    pub(crate) last_poll_ms: Arc<std::sync::atomic::AtomicU64>,
    /// The loop-control limits (#157) the gate enforces after idempotency:
    /// depth cap + per-root run budget. A trigger that would breach them is
    /// dead-lettered (with `cycle` checked against the lineage instance chain).
    pub(crate) limits: LoopLimits,
    /// The quota governor (#158): per-tenant runs/min + max-concurrent gates
    /// at admission. Over-quota triggers are throttled (held, not
    /// dead-lettered) so the event stays in the inbox for the poller backstop.
    pub(crate) governor: Governor,
    /// In-flight quota slots, keyed by `event_id`. The gate inserts a slot on
    /// admission (debiting the tenant's concurrency budget) and the dispatch
    /// loop removes it when the run terminates (releasing the budget). Held
    /// here so the slot's lifetime spans queue → run, not just the gate call.
    pub(crate) inflight: InflightSlots,
    /// The metrics registry rendered at `GET /metrics` (#158).
    pub(crate) metrics: Arc<Metrics>,
    /// Set once shutdown begins: the ingress paths stop admitting new triggers
    /// while in-flight runs drain.
    pub(crate) draining: Arc<std::sync::atomic::AtomicBool>,
    /// Wakes `status_loop` immediately when runner state (live runs, ledger
    /// counts, pause/throttle state, credential role, or drain) changes.
    pub(crate) status_notify: Arc<Notify>,
    /// The runner's own tenant (async-ops Phase 1, `/trigger` binding). This
    /// runner process is single-tenant by deployment (one runner per customer
    /// stack), so the authoritative tenant of an inbound webhook is THIS, never
    /// the request body — a party holding the webhook secret must not be able to
    /// name another tenant. `None` only on the dev/legacy path with no tenant
    /// configured, where the body value is accepted as before.
    pub(crate) tenant: Option<Arc<str>>,
    /// The runner's own subject — the identity a runner-emitted event is
    /// captured as. An inbound `/trigger` event's cascade lineage is trusted for
    /// loop control only when it was captured by this subject (runner-lineage-
    /// forge fix); `None` (static token with no readable `sub`) → trust-all.
    pub(crate) lineage_trust_subject: Option<Arc<str>>,
    /// Routing + claim leases across the tenant's runners (#818): an inbox
    /// event this runner cannot satisfy, or that another runner holds, is
    /// never admitted. `None` without a gateway credential (dev drain path).
    pub(crate) gate: Option<Arc<RuntimeGate>>,
    /// What this runner decided for each recent run-control request
    /// (`GET /debug/control`): with several runners reading every request
    /// and the result id first-writer-wins, the stored result alone cannot
    /// show that a runner which does not own the run stayed silent.
    pub(crate) control_decisions: ControlDecisions,
    /// The built-in role the runner credential holds (`admin` | `runner`), set by the boot
    /// preflight; `role` on the status record.
    pub(crate) credential_role: Arc<std::sync::OnceLock<&'static str>>,
    /// Push-first WebSocket wake subscriber state and per-loop catch-up
    /// generations (`GET /debug/ws-state`).
    pub(crate) wakes: ws_wake::WakeSignals,
}

/// The last [`ControlDecisions::KEEP`] run-control decisions, by request id.
#[derive(Clone, Default)]
pub(crate) struct ControlDecisions(
    Arc<std::sync::Mutex<std::collections::VecDeque<(String, String)>>>,
);

impl ControlDecisions {
    const KEEP: usize = 1000;

    pub(crate) fn note(&self, request: &str, decision: impl Into<String>) {
        let mut log = self.0.lock().unwrap_or_else(|e| e.into_inner());
        log.retain(|(r, _)| r != request);
        if log.len() >= Self::KEEP {
            log.pop_front();
        }
        log.push_back((request.to_owned(), decision.into()));
    }

    pub(crate) fn get(&self, request: &str) -> Option<String> {
        let log = self.0.lock().unwrap_or_else(|e| e.into_inner());
        log.iter()
            .rev()
            .find(|(r, _)| r == request)
            .map(|(_, d)| d.clone())
    }
}

/// The dispatch gate (lifecycle step 4). Consults the **durable run
/// ledger** — the authority that survives a restart — for idempotency
/// (#149), then enforces the **loop controls** (#157), then the in-memory
/// seen-set fast-path:
///
/// - `begin_run` returns [`LedgerDecision::Created`] → a fresh `pending` run
///   exists. Run the loop-control [`admit`] gate: if it denies (depth/cycle/
///   budget), **dead-letter** the just-created run with the reason and do NOT
///   enqueue — the cascade stops here. Otherwise enqueue the trigger.
/// - `AlreadyTerminal` (idempotency — `processed`/`dead_letter`) / `InFlight`
///   (dedup) → drop. (A prior `failed` run is re-claimed as `Created`.)
///
/// The seen-set collapses a webhook/poll overlap, but it is only a cache in
/// front of the ledger and it is **never** cleared on completion — so the
/// `Created` arm drops this event's entry before enqueueing. Reaching
/// `Created` is proof that no run for the event is in flight, so an entry
/// still present there is stale by construction; left in place it vetoed
/// every #157 re-claim, and the re-claimed row then sat `pending` for ever.
///
/// Returns `true` if the trigger was enqueued. Best-effort: a ledger error
/// is logged and the trigger dropped (the poller re-pulls on the next tick),
/// never panicking the process. A trigger that is admitted but never reaches
/// the channel is reset to retriable `failed`, never left `pending`: the row
/// exists before the enqueue, and a `pending` row with nothing queued to move
/// it cannot be re-driven by anything.
#[allow(clippy::too_many_arguments)]
pub(crate) fn gate_and_enqueue(
    ledger: &Ledger,
    queue: &DispatchQueue,
    limits: &LoopLimits,
    governor: &Governor,
    metrics: &Metrics,
    inflight: &InflightSlots,
    trigger: Trigger,
    via: &str,
) -> bool {
    // Fail-closed (async-ops F1, generalised for the workbench backend): a
    // `kind: system` event and anything under the reserved `escurel:` label
    // namespace is bookkeeping ABOUT a run — an operation-status record, a
    // `run-started` / `run-finished`, a review transition, runner health —
    // never a dispatchable run. Drop it BEFORE `begin_run` so it creates no
    // ledger row: the runner writes one such event per transition, and
    // without this each would spawn (and dead-letter) a run — a runner
    // dispatching its own `run-finished` hands itself a job per run, forever.
    // The gateway hides these from the inbox the poller reads; the webhook
    // path does not, which is why this is the single chokepoint both routes
    // pass through. (`OPERATION_STATUS_LABEL` is `escurel:run-status`, one
    // member of the namespace.)
    if trigger.is_system
        || trigger.label_skill.starts_with("escurel:")
        || escurel_types::evolve_labels::is_control_label(&trigger.label_skill)
        || (trigger.label_skill == escurel_types::evolve_labels::RUN_LABEL
            && trigger
                .manual
                .as_ref()
                .is_none_or(|manual| manual.mode != "plan"))
    {
        tracing::debug!(
            target: "escurel_runner",
            via,
            event_id = %trigger.event_id,
            label_skill = %trigger.label_skill,
            reason = if trigger.is_system { "system_kind" } else { "reserved_label" },
            "gate: dropping system / reserved-label event (not dispatchable)"
        );
        return false;
    }
    // A paused tenant (a `pause` control, workbench backend P2-3b) admits
    // nothing — checked BEFORE the ledger claim so a held event leaves no
    // row behind: it is not a run that failed, it is work not yet started.
    // The event stays in the inbox; the poller re-offers it after `resume`.
    if governor.is_paused(&trigger.tenant) {
        // Records the `paused` throttle (the only effect on a paused tenant).
        let _ = governor.try_admit(&trigger.tenant);
        tracing::debug!(
            target: "escurel_runner",
            via,
            tenant = %trigger.tenant,
            event_id = %trigger.event_id,
            "gate: tenant paused; holding (event stays in inbox)"
        );
        return false;
    }
    match ledger.begin_run(&trigger) {
        Ok(LedgerDecision::Created(run_id)) => {
            // Loop controls: depth/cycle/budget. The `pending` row already
            // exists (idempotency), so a denial dead-letters THAT row — making
            // it idempotency-terminal so a re-delivery of the same event drops.
            match admit(&trigger, limits, ledger) {
                Ok(Admission::DeadLetter(reason)) => {
                    if let Err(e) = ledger.dead_letter(&run_id, reason) {
                        tracing::error!(
                            target: "escurel_runner",
                            via,
                            event_id = %trigger.event_id,
                            error = %e,
                            "gate: could not record dead-letter"
                        );
                    }
                    record_run_terminal(metrics, &trigger.tenant, "dead_letter");
                    tracing::warn!(
                        target: "escurel_runner",
                        via,
                        tenant = %trigger.tenant,
                        event_id = %trigger.event_id,
                        run_id = %run_id,
                        reason = %reason,
                        depth = trigger.lineage.depth,
                        root_event_id = %trigger.lineage.root_event_id,
                        "gate: run dead-lettered by loop control; cascade stopped"
                    );
                    return false;
                }
                Err(e) => {
                    // A ledger read failed mid-gate: leave the row pending and
                    // drop; the poller re-pulls and re-evaluates next tick.
                    tracing::error!(
                        target: "escurel_runner",
                        via,
                        event_id = %trigger.event_id,
                        error = %e,
                        "gate: loop-control check errored; dropping (poller retries)"
                    );
                    return false;
                }
                Ok(Admission::Admit) => {}
            }

            // Quota gate (#158): per-tenant runs/min + max-concurrent. An
            // over-quota trigger is THROTTLED — held, NOT dead-lettered. We
            // reset the just-created row to retriable `failed` so the poller
            // re-claims the still-inbox event next cycle (a `failed` row is not
            // idempotency-terminal, #157); the event itself stays in the inbox.
            match governor.try_admit(&trigger.tenant) {
                (QuotaDecision::Admit, Some(slot)) => {
                    inflight
                        .lock()
                        .expect("inflight slots mutex")
                        .insert(trigger.event_id.clone(), slot);
                }
                (QuotaDecision::Throttle(reason), _) => {
                    if let Err(e) = ledger.mark(&run_id, RunStatus::Failed) {
                        tracing::error!(
                            target: "escurel_runner",
                            via,
                            event_id = %trigger.event_id,
                            error = %e,
                            "gate: could not reset throttled run to retriable"
                        );
                    }
                    metrics.inc_runner_throttled(reason.as_str());
                    tracing::warn!(
                        target: "escurel_runner",
                        via,
                        tenant = %trigger.tenant,
                        event_id = %trigger.event_id,
                        reason = %reason.as_str(),
                        throttled_total = governor.throttled_total(),
                        "gate: trigger throttled by quota; held for the poller to re-drive"
                    );
                    return false;
                }
                (QuotaDecision::Admit, None) => return false,
            }

            // Drop any stale seen-set entry for this event BEFORE enqueueing.
            //
            // Reaching `Created` proves no run for this event is in flight:
            // `begin_run` is one IMMEDIATE transaction with `ON CONFLICT DO
            // NOTHING`, so a concurrent delivery gets `InFlight` /
            // `AlreadyTerminal` and only one caller is ever handed `Created`.
            // So a seen-set hit here cannot be a live duplicate — it can only
            // be the residue of an earlier dispatch of the same event, and the
            // set is only ever cleared by an operator requeue, never on
            // completion.
            //
            // Without this, the #157 re-claim could not dispatch at all: the
            // ledger reset a `failed` row to `pending` and minted a fresh run
            // id, then `enqueue` answered `Duplicate` on the stale id and
            // nothing ran. That left the row `pending` for ever — unmovable,
            // because every later delivery read `pending` and dropped as
            // `InFlight` — with the `failed` verdict erased by the re-claim.
            queue.forget(&trigger.event_id);
            let outcome = queue.enqueue(trigger.clone());
            // If the trigger did not actually reach the channel, release the
            // quota slot we just took — the run won't dispatch under this
            // slot — and leave the row RETRIABLE so the poller re-drives it.
            //
            // Every non-`Enqueued` outcome is reset, not just `Full`: the row
            // is `pending` at this point and nothing is queued to move it, so
            // any outcome we leave unreset is a wedged run.
            if !matches!(outcome, EnqueueOutcome::Enqueued) {
                inflight
                    .lock()
                    .expect("inflight slots mutex")
                    .remove(&trigger.event_id);
                let _ = ledger.mark(&run_id, RunStatus::Failed);
            }
            tracing::info!(
                target: "escurel_runner",
                via,
                tenant = %trigger.tenant,
                event_id = %trigger.event_id,
                run_id = %run_id,
                outcome = ?outcome,
                "gate: run created + admitted; trigger enqueued"
            );
            matches!(outcome, EnqueueOutcome::Enqueued)
        }
        // Worth a line of its own, at info: a duplicate is a MODEL CALL not
        // made and a page not written twice, and it is the one drop that is
        // about the content rather than about the delivery. It names the run
        // that already did the work so "why did nothing happen?" is one
        // lookup.
        Ok(LedgerDecision::DuplicateContent(prior)) => {
            tracing::info!(
                target: "escurel_runner",
                via,
                tenant = %trigger.tenant,
                event_id = %trigger.event_id,
                instance = ?trigger.instance_page_id,
                already_run = %prior,
                "gate: identical content is already folded into this instance; not running again"
            );
            record_run_terminal(metrics, &trigger.tenant, "dead_letter");
            false
        }
        Ok(decision) => {
            tracing::debug!(
                target: "escurel_runner",
                via,
                event_id = %trigger.event_id,
                decision = ?decision,
                "gate: dropped re-delivery (idempotency/dedup)"
            );
            false
        }
        Err(e) => {
            tracing::error!(
                target: "escurel_runner",
                via,
                event_id = %trigger.event_id,
                error = %e,
                "gate: ledger error; dropping trigger (poller will retry)"
            );
            false
        }
    }
}

/// Record a run reaching a terminal `status` on the metrics registry (#158).
/// Keeps cardinality sane: only tenant + status labels.
pub(crate) fn record_run_terminal(metrics: &Metrics, tenant: &str, status: &str) {
    metrics.inc_runner_run(tenant, status);
}

/// What the last attempt's harness reported, for `run-finished`.
#[derive(Debug, Default, Clone)]
pub(crate) struct AttemptSink {
    pub(crate) summary: String,
    /// The last attempt's user-facing answer, for a chat run's reply.
    pub(crate) reply: Option<String>,
    pub(crate) tool_calls: u32,
    pub(crate) autonomy: Option<&'static str>,
    /// The last attempt's harness error, for `run-finished`'s reason.
    pub(crate) last_error: Option<String>,
    /// Token usage summed over every attempt that reported one (P3-4).
    pub(crate) usage: Option<Usage>,
    /// Every attempt's transcript records, in order (#822).
    pub(crate) transcript: Vec<escurel_runner_core::TranscriptRecord>,
    /// The last attempt's run-bound token (when the gateway or runner minted
    /// one), held redacted in `SecretString` so `store_transcript` can prefer
    /// the run's own bearer before falling back to the runner's own client.
    pub(crate) run_token: Option<SecretString>,
}

impl AttemptSink {
    /// Fold one attempt's usage in; `None` leaves the sum untouched.
    pub(crate) fn add_usage(&mut self, usage: Option<&Usage>) {
        if let Some(u) = usage {
            self.usage.get_or_insert_with(Usage::default).accumulate(u);
        }
    }
}

/// Log + count a refused run lifecycle event. The projection is
/// best-effort by contract: the ledger decided, the event only describes.
pub(crate) fn record_run_event(
    metrics: &Metrics,
    kind: &str,
    result: Result<(), escurel_client::Error>,
) {
    if let Err(e) = result {
        metrics.inc_runner_run_event_failed(kind);
        tracing::warn!(
            target: "escurel_runner",
            kind,
            error = %e,
            "run event refused by the gateway (best-effort); run unaffected"
        );
    }
}

/// What a requeue (or a `retry` control) did with the run it re-drove.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Requeued {
    /// Queued: the run starts now.
    Queued,
    /// Not queued now; the row is left retriable for the poller.
    Parked,
    /// Nothing to run, and the reason: `event_processed` (the gateway already
    /// records the event processed, so a run could only repeat its effect) or
    /// `no_agent` (`ESCUREL_RUNNER_DISPATCH=agent` and no agent profile is
    /// declared for the event's skill).
    NotRun(&'static str),
}

/// Re-enqueue an event whose ledger row was just reset to `pending` (a DLQ
/// requeue, a `retry` control) so the runner re-drives it now rather than
/// at the next poll. Over quota, the poller re-drives it instead.
///
/// The trigger is rebuilt from the REAL event (re-read by id, through the
/// lineage trust gate the poller applies) when the gateway can be read:
/// a bare trigger with no label cannot be packaged (`resolve("[[]]")`
/// fails), which used to turn every requeue into a `failed` row the
/// poller then re-claimed — one extra failed run per requeue, and the
/// answer to "which run did the retry start?" was wrong.
pub(crate) async fn enqueue_requeued(state: &AppState, tenant: &str, event_id: &str) -> Requeued {
    // The row is pending under a fresh run id. If anything below fails to
    // queue it, put it back to retriable `failed` so the poller re-drives
    // it: a `pending` row with nothing queued is dropped as in-flight by
    // every later poll and wedges forever (codex second-opinion review of
    // P2, P1).
    let park = |why: &str| {
        if let Ok(Some(rec)) = state.ledger.get_run(tenant, event_id) {
            let _ = state
                .ledger
                .mark(&escurel_runner_core::RunId(rec.run_id), RunStatus::Failed);
        }
        tracing::info!(
            target: "escurel_runner",
            tenant = %tenant,
            event_id = %event_id,
            why,
            "requeue: not queued now; left retriable for the poller"
        );
    };
    let trigger = match &state.tokens {
        Some(tokens) => {
            // With credentials the trigger is rebuilt from the REAL event
            // (a bare one cannot be packaged); a read that fails leaves the
            // row for the poller rather than queueing something that would
            // fail at once.
            let Some(client) = connect_now(&state.gateway_url, tokens).await else {
                park("gateway unreachable");
                return Requeued::Parked;
            };
            let event = client
                .list_events(ListEventsRequest {
                    event_id: Some(event_id.to_owned()),
                    ..Default::default()
                })
                .await
                .ok()
                .and_then(|page| page.events.into_iter().next());
            let Some(event) = event else {
                park("event unreadable");
                return Requeued::Parked;
            };
            // An event the gateway already records processed has had its
            // effect: re-running it could only repeat that effect (one more
            // model run, one more write). The row is settled `processed`.
            if event.status == "processed" {
                if let Ok(Some(rec)) = state.ledger.get_run(tenant, event_id) {
                    let _ = state.ledger.mark(
                        &escurel_runner_core::RunId(rec.run_id),
                        RunStatus::Processed,
                    );
                }
                tracing::info!(
                    target: "escurel_runner",
                    tenant = %tenant,
                    event_id = %event_id,
                    "requeue: the event is already processed; nothing to run"
                );
                return Requeued::NotRun("event_processed");
            }
            // The dispatch policy holds for an operator's requeue too: an
            // event that is not this runner's work stays in the inbox.
            if let Some(gate) = &state.gate {
                match gate.dispatchable(&client, &event).await {
                    Some(true) => {}
                    Some(false) => {
                        park("no agent profile is declared for the event's skill");
                        return Requeued::NotRun("no_agent");
                    }
                    None => {
                        park("could not read whether an agent is declared");
                        return Requeued::Parked;
                    }
                }
            }
            let mut t = match tokens.subject() {
                Some(subj) => Trigger::from_event_gated(&event, tenant.to_owned(), &subj),
                None => Trigger::from_event(&event, tenant.to_owned()),
            };
            // A requeue is an OPERATOR saying "run this again". Carrying a
            // content hash would let the content dedup refuse the one
            // request that is explicitly a re-run.
            t.content_hash = None;
            t
        }
        // The credential-less dev path keeps the bare trigger it always had.
        None => Trigger {
            manual: None,
            is_system: false,
            chat: None,
            agent: None,
            tenant: tenant.to_owned(),
            event_id: event_id.to_owned(),
            label_skill: String::new(),
            instance_page_id: None,
            lineage: escurel_runner_core::Lineage::root(event_id.to_owned()),
            workflow: None,
            content_hash: None,
        },
    };
    // Evict from the in-memory seen-set FIRST. `enqueue` drops a
    // trigger whose event_id it has seen, so without this the
    // requeue below is a no-op for the life of the process — the
    // ledger says pending, the DLQ says clean, and nothing runs.
    state.queue.forget(event_id);
    match state.governor.try_admit(tenant) {
        (QuotaDecision::Admit, Some(slot)) => {
            state
                .inflight
                .lock()
                .expect("inflight slots mutex")
                .insert(event_id.to_owned(), slot);
            if !matches!(
                state.queue.enqueue(trigger),
                escurel_runner_core::EnqueueOutcome::Enqueued
            ) {
                state
                    .inflight
                    .lock()
                    .expect("inflight slots mutex")
                    .remove(event_id);
                park("queue full");
                state.status_notify.notify_one();
                return Requeued::Parked;
            }
        }
        _ => {
            park("over quota");
            state.status_notify.notify_one();
            return Requeued::Parked;
        }
    }
    state.status_notify.notify_one();
    tracing::info!(
        target: "escurel_runner",
        tenant = %tenant,
        event_id = %event_id,
        "requeued run; cleared terminal block"
    );
    Requeued::Queued
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use escurel_runner_core::{
        DispatchConsumer, Lineage, OPERATION_STATUS_LABEL, QuotaLimits, RunId,
    };

    /// Build the minimal `gate_and_enqueue` dependency set with limits generous
    /// enough that only the reserved-label guard can reject a trigger. The
    /// [`DispatchConsumer`] is returned so the caller keeps it alive — dropping
    /// it closes the queue channel and every `enqueue` then reports not-sent.
    #[allow(clippy::type_complexity)]
    pub(crate) fn gate_deps() -> (
        Ledger,
        DispatchQueue,
        LoopLimits,
        Governor,
        Metrics,
        InflightSlots,
        DispatchConsumer,
    ) {
        let dir = escurel_test_support::private_tempdir().expect("tempdir");
        // Leak the tempdir so the sqlite file outlives the test body; the
        // process exits at test end and reclaims it.
        let path = dir.keep().join("ledger.sqlite");
        let ledger = Ledger::open(path).expect("open ledger");
        let (queue, consumer) = DispatchQueue::new(16, 256);
        let limits = LoopLimits {
            max_depth: 16,
            max_runs_per_root: 64,
        };
        let governor = Governor::new(QuotaLimits {
            runs_per_min: 1000,
            max_concurrent: 1000,
            max_harness_procs: 1000,
        });
        let metrics = Metrics::new();
        let inflight: InflightSlots =
            Arc::new(std::sync::Mutex::new(std::collections::HashMap::new()));
        (ledger, queue, limits, governor, metrics, inflight, consumer)
    }

    pub(crate) fn trigger_with_label(event_id: &str, label: &str) -> Trigger {
        Trigger {
            manual: None,
            is_system: false,
            chat: None,
            agent: None,
            tenant: "acme".to_owned(),
            event_id: event_id.to_owned(),
            label_skill: label.to_owned(),
            instance_page_id: None,
            lineage: Lineage::root(event_id.to_owned()),
            workflow: None,
            content_hash: None,
        }
    }

    /// F1: a reserved operation-status event is dropped at the enqueue
    /// chokepoint and creates NO ledger row — so recording a status can never
    /// spawn (and dead-letter) a run. Deterministic: exercises the guard
    /// directly, independent of the poller/webhook timing race that hid the bug.
    #[test]
    fn operation_status_event_creates_no_ledger_row() {
        let (ledger, queue, limits, governor, metrics, inflight, _consumer) = gate_deps();
        let admitted = gate_and_enqueue(
            &ledger,
            &queue,
            &limits,
            &governor,
            &metrics,
            &inflight,
            trigger_with_label("evt-status-1", OPERATION_STATUS_LABEL),
            "test",
        );
        assert!(!admitted, "a status event must not be admitted");
        assert_eq!(
            ledger.count_all_runs().expect("count runs"),
            0,
            "a status event must create no ledger row"
        );
    }

    #[test]
    fn evolve_validation_control_event_creates_no_runner_run() {
        let (ledger, queue, limits, governor, metrics, inflight, _consumer) = gate_deps();
        let preflight = gate_and_enqueue(
            &ledger,
            &queue,
            &limits,
            &governor,
            &metrics,
            &inflight,
            trigger_with_label("evt-preflight-1", "evolve_preflight"),
            "webhook",
        );
        assert!(!preflight);
        let source = gate_and_enqueue(
            &ledger,
            &queue,
            &limits,
            &governor,
            &metrics,
            &inflight,
            trigger_with_label("evt-source-1", "evolve_prepare_source"),
            "webhook",
        );
        assert!(!source);
        let admitted = gate_and_enqueue(
            &ledger,
            &queue,
            &limits,
            &governor,
            &metrics,
            &inflight,
            trigger_with_label("evt-validation-1", "evolve_validate"),
            "webhook",
        );
        assert!(!admitted);
        let comparison = gate_and_enqueue(
            &ledger,
            &queue,
            &limits,
            &governor,
            &metrics,
            &inflight,
            trigger_with_label("evt-comparison-1", "evolve_compare"),
            "webhook",
        );
        assert!(!comparison);
        assert_eq!(ledger.count_all_runs().unwrap(), 0);
    }

    #[test]
    fn evolve_execution_approval_is_handled_by_evolve_but_plan_is_dispatchable() {
        let (ledger, queue, limits, governor, metrics, inflight, _consumer) = gate_deps();
        let mut approval = trigger_with_label("evt-evolve-approval", "evolve_run");
        approval.manual = Some(escurel_runner_core::ManualStart {
            harness: None,
            model: None,
            thinking: None,
            mode: "run".into(),
            requested_by: Some("dev-user".into()),
            approved_plan_run_id: Some("plan-1".into()),
        });
        assert!(!gate_and_enqueue(
            &ledger, &queue, &limits, &governor, &metrics, &inflight, approval, "webhook"
        ));
        assert_eq!(ledger.count_all_runs().unwrap(), 0);

        let mut plan = trigger_with_label("evt-evolve-plan", "evolve_run");
        plan.manual = Some(escurel_runner_core::ManualStart {
            harness: None,
            model: None,
            thinking: None,
            mode: "plan".into(),
            requested_by: Some("dev-user".into()),
            approved_plan_run_id: None,
        });
        assert!(gate_and_enqueue(
            &ledger, &queue, &limits, &governor, &metrics, &inflight, plan, "webhook"
        ));
        assert_eq!(ledger.count_all_runs().unwrap(), 1);
    }

    /// Positive control: an ordinary labelled trigger is NOT dropped by the
    /// guard — it creates exactly one ledger row. Proves the guard is scoped to
    /// the reserved label and does not swallow real work.
    #[test]
    fn ordinary_event_creates_one_ledger_row() {
        let (ledger, queue, limits, governor, metrics, inflight, _consumer) = gate_deps();
        let admitted = gate_and_enqueue(
            &ledger,
            &queue,
            &limits,
            &governor,
            &metrics,
            &inflight,
            trigger_with_label("evt-real-1", "research-angle"),
            "test",
        );
        assert!(admitted, "an ordinary event must be admitted");
        assert_eq!(
            ledger.count_all_runs().expect("count runs"),
            1,
            "an ordinary event must create exactly one ledger row"
        );
    }

    /// A `failed` run that is re-delivered must actually re-dispatch — and
    /// must never be left stranded `pending`.
    ///
    /// The ledger deliberately re-claims a `failed` row (reset to `pending`,
    /// fresh run id, `Created`) so a transient failure is re-drivable rather
    /// than wedged for ever (#157). But the in-memory seen-set is only ever
    /// cleared by an operator requeue, never on completion — so the event id
    /// of every run this process has dispatched stays in it. The re-claim
    /// therefore met a seen-set that still held the id, `enqueue` answered
    /// `Duplicate`, and nothing dispatched.
    ///
    /// The row was left `pending` by the re-claim, which is the trap: nothing
    /// can move it (no dispatch), and every later delivery reads `pending` and
    /// returns `InFlight` → dropped. The verdict a human would read is also
    /// gone, because the re-claim cleared it. Observed as
    /// `{"total":1,"terminal":0,"succeeded":0,"failed":0}` sitting unchanged
    /// for four minutes while the runner's own log said `recorded failed`.
    ///
    /// Deterministic: drives the gate directly, so it does not depend on the
    /// poller re-polling inside the window that made this a flake.
    #[test]
    fn a_failed_run_redelivered_dispatches_instead_of_wedging_pending() {
        let (ledger, queue, limits, governor, metrics, inflight, _consumer) = gate_deps();
        let deliver = || {
            gate_and_enqueue(
                &ledger,
                &queue,
                &limits,
                &governor,
                &metrics,
                &inflight,
                trigger_with_label("evt-redrive-1", "research-angle"),
                "test",
            )
        };

        assert!(deliver(), "the first delivery must dispatch");
        // The run finishes with a retriable failure — the state #157 makes
        // re-drivable, and the state this event is in when the poller,
        // finding the event still in the inbox, delivers it again.
        let run = ledger
            .get_run("acme", "evt-redrive-1")
            .expect("get run")
            .expect("a row for the first delivery");
        let run_id = run.run_id.clone();
        ledger
            .mark(&RunId(run.run_id), RunStatus::Failed)
            .expect("mark failed");

        assert!(
            deliver(),
            "a re-delivered failed run must dispatch: the ledger is the \
             idempotency authority and it re-claimed the row, so the seen-set \
             fast-path in front of it must not veto the retry"
        );
        let after = ledger
            .get_run("acme", "evt-redrive-1")
            .expect("get run")
            .expect("the row survives the re-claim");
        assert_eq!(
            after.status,
            RunStatus::Pending,
            "the re-claimed row is in flight again under a fresh run id"
        );
        assert_ne!(
            after.run_id, run_id,
            "the re-claim mints a fresh run id, so the retry is a run of its \
             own rather than an edit of the one that failed"
        );
    }

    /// A trigger the gate admits but cannot queue must be left RETRIABLE.
    ///
    /// The row is already `pending` when `enqueue` is reached, so an outcome
    /// that never reaches the channel and is not reset leaves a run nothing
    /// can move: the dispatch loop never sees it, and every later delivery
    /// reads `pending` and drops it as `InFlight`.
    ///
    /// A regression guard rather than a reproduction: the reachable not-sent
    /// outcomes (`Full`, and a closed channel, which reports as `Full`) were
    /// already reset before the `Duplicate` fix, and with the stale seen-set
    /// entry now dropped ahead of the enqueue, `Duplicate` is no longer
    /// reachable from this arm at all. What this pins is the invariant that
    /// made the wedge possible — a row must never be left `pending` with
    /// nothing queued to move it — so an outcome added to `EnqueueOutcome`
    /// later cannot quietly reintroduce it.
    ///
    /// Dropping the consumer closes the channel, which is the cheapest way to
    /// make every `enqueue` report not-sent.
    #[test]
    fn a_trigger_that_cannot_be_queued_is_left_retriable_not_pending() {
        let (ledger, queue, limits, governor, metrics, inflight, consumer) = gate_deps();
        drop(consumer);

        let admitted = gate_and_enqueue(
            &ledger,
            &queue,
            &limits,
            &governor,
            &metrics,
            &inflight,
            trigger_with_label("evt-unqueueable-1", "research-angle"),
            "test",
        );
        assert!(
            !admitted,
            "a trigger that never reached the channel is not admitted"
        );
        let row = ledger
            .get_run("acme", "evt-unqueueable-1")
            .expect("get run")
            .expect("the gate created a row before enqueueing");
        assert_eq!(
            row.status,
            RunStatus::Failed,
            "an un-queueable trigger must be reset to retriable `failed` so \
             the poller re-drives it; left `pending` it is wedged for ever"
        );
    }
}
