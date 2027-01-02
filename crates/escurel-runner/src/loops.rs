//! Work-driving and event-tail background loops: inbox polling, label-tail
//! cursor durability, draft-promotion cascades, run-control subscriber, and
//! scheduled skill triggers.

use std::sync::Arc;
use std::time::Instant;

use escurel_client::{Client, ListEventsRequest};
use escurel_obs::Metrics;
use escurel_runner_core::runtime::{Admit, RuntimeGate};
use escurel_runner_core::{CascadeOutcome, DispatchQueue, Governor, Ledger, LoopLimits, Trigger};
use escurel_types::ListInboxRequest;
use serde_json::json;
use tokio::sync::Notify;

use crate::harness_select::connect_now;
use crate::state::{
    AppState, InflightSlots, Requeued, enqueue_requeued, gate_and_enqueue, record_run_event,
};
use crate::ws_wake;

/// The inbox poller (lifecycle step 2 backstop). Every `interval` it calls
/// `list_inbox` on the gateway with a tenant-scoped bearer, normalises each
/// `Event` into a `Trigger`, and enqueues it. Dedup collapses anything a
/// webhook already delivered. Best-effort: a failed poll is logged and the
/// next tick retries — the poller's whole job is to be the self-healing
/// fallback, so it must never panic the process.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn poll_loop(
    gateway_url: String,
    tenant: String,
    tokens: Arc<escurel_runner_core::TokenSource>,
    interval: std::time::Duration,
    queue: DispatchQueue,
    ledger: Arc<Ledger>,
    limits: LoopLimits,
    governor: Governor,
    metrics: Arc<Metrics>,
    inflight: InflightSlots,
    draining: Arc<std::sync::atomic::AtomicBool>,
    last_poll_ms: Arc<std::sync::atomic::AtomicU64>,
    gate: Option<Arc<RuntimeGate>>,
    admit_concurrency: usize,
    wake: Arc<ws_wake::WakeSlot>,
    shutdown: Arc<Notify>,
    status_notify: Arc<Notify>,
) {
    // A boot probe only — the per-tick client is built inside the loop.
    // A hoisted one carries a 30-minute minted bearer for the life of the
    // process, which is how the poller came to log `ExpiredSignature` on
    // every tick for hours while /healthz stayed green.
    if connect_now(&gateway_url, &tokens).await.is_none() {
        tracing::error!(
            target: "escurel_runner",
            "inbox poller could not build a gateway client; poller disabled"
        );
        return;
    }
    tracing::info!(
        target: "escurel_runner",
        gateway = %gateway_url,
        tenant = %tenant,
        interval_ms = interval.as_millis() as u64,
        "inbox poller started"
    );

    // The runner's own identity: the cascade lineage on an inbox event is
    // trusted for loop control only when the event was captured by THIS subject
    // (a runner-emitted hop), so a caller cannot forge a shallow depth/root/path
    // (runner-lineage-forge fix). `None` (a static token with no readable `sub`)
    // falls back to trust-all — the pre-fix behaviour.
    let self_subject = tokens.subject();
    loop {
        // Stop pulling new work once shutdown drain begins so the dispatch
        // loop's queue can close and in-flight runs finish. Dropping the
        // poller's queue clone here lets the channel reach `None`.
        if draining.load(std::sync::atomic::Ordering::Acquire) {
            tracing::info!(
                target: "escurel_runner",
                "inbox poller stopping (drain); releasing queue handle"
            );
            return;
        }
        let tick_seq = wake.begin_tick();
        if let Some(client) = connect_now(&gateway_url, &tokens).await {
            last_poll_ms.store(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0),
                std::sync::atomic::Ordering::Relaxed,
            );
            if let Some(gate) = &gate {
                gate.prune();
            }
            match client.list_inbox(ListInboxRequest::default()).await {
                Ok(resp) => {
                    // Route and claim BEFORE the ledger sees it (#818): an event this runner cannot
                    // satisfy, or another holds, stays in the inbox untouched by this runner. Up to
                    // `admit_concurrency` claims are in flight at once (#828), and `buffered` hands
                    // the answers back in inbox order, so what is enqueued keeps that order.
                    let admitted = match &gate {
                        Some(gate) => {
                            admit_all(gate, &client, &resp.events, admit_concurrency).await
                        }
                        None => vec![true; resp.events.len()],
                    };
                    let mut gated_any = false;
                    for (event, take) in resp.events.iter().zip(admitted) {
                        if !take {
                            continue;
                        }
                        let trigger = match self_subject.as_deref() {
                            Some(subj) => Trigger::from_event_gated(event, tenant.clone(), subj),
                            None => Trigger::from_event(event, tenant.clone()),
                        };
                        // Route through the same loop-control + quota gate the
                        // webhook uses: the durable ledger decides create-vs-drop,
                        // the depth/cycle/budget controls admit-or-dead-letter, and
                        // the quota gate throttles (holds) an over-quota trigger.
                        gate_and_enqueue(
                            &ledger, &queue, &limits, &governor, &metrics, &inflight, trigger,
                            "poll",
                        );
                        gated_any = true;
                    }
                    if gated_any {
                        status_notify.notify_one();
                    }
                }
                Err(e) => tracing::warn!(
                    target: "escurel_runner",
                    error = %e,
                    "inbox poll failed; will retry next tick"
                ),
            }
        }
        wake.finish_tick(tick_seq);
        if !ws_wake::wait_for_wake_or_shutdown(interval, &wake, &draining, &shutdown).await {
            tracing::info!(
                target: "escurel_runner",
                "inbox poller stopping (drain); releasing queue handle"
            );
            return;
        }
    }
}

/// Admit `events` through the gate with up to `concurrency` decisions (each a
/// claim call) in flight; whether each was taken, in the order given.
async fn admit_all(
    gate: &RuntimeGate,
    client: &escurel_client::Client,
    events: &[escurel_types::Event],
    concurrency: usize,
) -> Vec<bool> {
    use futures_util::StreamExt as _;
    let decisions: Vec<std::pin::Pin<Box<dyn std::future::Future<Output = Admit> + Send + '_>>> =
        events
            .iter()
            .map(|event| Box::pin(gate.admit(client, event)) as _)
            .collect();
    futures_util::stream::iter(decisions)
        .buffered(concurrency.max(1))
        .map(|admit| admit == Admit::Take)
        .collect()
        .await
}

/// A cursor over one label's event log — what the runner's subscribers
/// read (`escurel:review`, `escurel:run-control`). [`LabelTail::catch_up`]
/// pages to the END of the label without acting, so a fresh runner never
/// replays a tenant's history (a stale cancel must not fire after a
/// restart; a promotion made while no runner listened is not cascaded — a
/// durable cursor is the follow-up); [`LabelTail::poll`] returns what
/// arrived since. Best-effort: a failed read is retried next tick.
struct LabelTail {
    label: &'static str,
    cursor: Option<String>,
    /// Set once the tail is positioned: either resumed from the cursor the
    /// ledger kept (hardening H2), or caught up to the END of the label on
    /// a first boot. Until it is, `poll` keeps catching up and acts on
    /// nothing — a transient gateway error at boot must not turn history
    /// into fresh requests (codex second-opinion review of P2, P1).
    caught_up: bool,
    /// Where the cursor is persisted, so a restart resumes here.
    ledger: Arc<Ledger>,
    /// A request older than this is skipped, not acted on: the tail may
    /// resume days later, and a stale `cancel` must not fire.
    max_age: std::time::Duration,
    /// The id of the newest event this tail has read (persisted with the cursor). A cursor is signed with
    /// the gateway's key, so one issued before a restart without `ESCUREL_CURSOR_KEY` is refused; the mark
    /// is how the tail finds its place again instead of skipping to the end of the label.
    last_seen: Option<String>,
    /// Set when the gateway refused the cursor: the mark to re-find on the next poll.
    resync_after: Option<String>,
}

impl LabelTail {
    fn new(label: &'static str, ledger: Arc<Ledger>, max_age: std::time::Duration) -> Self {
        let persisted = ledger.tail_cursor(label).ok().flatten();
        let resumed = persisted.is_some();
        if resumed {
            tracing::info!(target: "escurel_runner", label, "tail: resuming from the persisted cursor");
        }
        let last_seen = ledger.tail_mark(label).ok().flatten();
        Self {
            label,
            cursor: persisted,
            caught_up: resumed,
            ledger,
            max_age,
            last_seen,
            resync_after: None,
        }
    }

    /// Note the newest event of a page as the place to resume from.
    fn note_seen(&mut self, events: &[escurel_types::Event]) {
        if let Some(last) = events.last() {
            if let Err(e) = self.ledger.put_tail_mark(self.label, &last.event_id) {
                tracing::warn!(target: "escurel_runner", label = self.label, error = %e, "tail: position not persisted");
            }
            self.last_seen = Some(last.event_id.clone());
        }
    }

    /// The gateway refused our cursor. Read the label from its start WITHOUT acting until the mark is found,
    /// then return everything after it: the requests filed since our last read are not history. When the
    /// mark is gone (the event was purged) fall back to the end of the label, as before.
    async fn resync(&mut self, client: &Client, mark: String) -> Vec<escurel_types::Event> {
        let mut cursor = String::new();
        let mut found = false;
        let mut after: Vec<escurel_types::Event> = Vec::new();
        loop {
            let req = ListEventsRequest {
                cursor: cursor.clone(),
                ..self.request()
            };
            match client.list_events(req).await {
                Ok(page) => {
                    if found {
                        after.extend(page.events.iter().cloned());
                    } else if let Some(i) = page.events.iter().position(|e| e.event_id == mark) {
                        found = true;
                        after.extend(page.events[i + 1..].iter().cloned());
                    }
                    self.note_seen(&page.events);
                    self.remember(page.next_cursor.clone());
                    if !page.has_more {
                        break;
                    }
                    cursor = page.next_cursor.unwrap_or_default();
                }
                Err(e) => {
                    // Keep the mark: the next poll tries the whole resync again.
                    tracing::warn!(target: "escurel_runner", label = self.label, error = %e, "tail: resync read failed; will retry");
                    return Vec::new();
                }
            }
        }
        self.resync_after = None;
        self.caught_up = true;
        if !found {
            tracing::warn!(target: "escurel_runner", label = self.label, mark = %mark, "tail: the last event read is gone from the label; positioned at its end");
            return Vec::new();
        }
        tracing::info!(target: "escurel_runner", label = self.label, resumed = after.len(), "tail: cursor was refused; resumed after the last event read");
        after
    }

    fn request(&self) -> ListEventsRequest {
        ListEventsRequest {
            label_skill: self.label.to_owned(),
            include_system: true,
            limit: 1000,
            cursor: self.cursor.clone().unwrap_or_default(),
            ..Default::default()
        }
    }

    fn remember(&mut self, cursor: Option<String>) {
        if let Some(c) = cursor {
            if let Err(e) = self.ledger.put_tail_cursor(self.label, &c) {
                tracing::warn!(target: "escurel_runner", label = self.label, error = %e, "tail: cursor not persisted");
            }
            self.cursor = Some(c);
        }
    }

    async fn catch_up(&mut self, client: &Client) {
        // A tail resumed from its persisted cursor is already positioned:
        // paging to the end here would swallow, as history, exactly the
        // requests filed while the runner was down.
        if self.caught_up {
            return;
        }
        loop {
            match client.list_events(self.request()).await {
                Ok(page) => {
                    self.note_seen(&page.events);
                    self.remember(page.next_cursor.clone());
                    if !page.has_more {
                        self.caught_up = true;
                        return;
                    }
                }
                Err(e) => {
                    tracing::warn!(target: "escurel_runner", label = self.label, error = %e, "tail: catch-up failed; will retry before acting");
                    return;
                }
            }
        }
    }

    /// Is this event too old to act on? Unparseable or missing `at` is
    /// treated as fresh: the gateway stamps every reserved-label event, so
    /// that is a bug to see, not a request to drop.
    fn too_old(&self, event: &escurel_types::Event) -> bool {
        let at = event.at.trim();
        if at.is_empty() {
            return false;
        }
        let parsed = chrono::DateTime::parse_from_rfc3339(at)
            .map(|d| d.with_timezone(&chrono::Utc))
            .or_else(|_| {
                chrono::NaiveDateTime::parse_from_str(at, "%Y-%m-%d %H:%M:%S%.f")
                    .or_else(|_| chrono::NaiveDateTime::parse_from_str(at, "%Y-%m-%dT%H:%M:%S%.f"))
                    .map(|n| n.and_utc())
            });
        match parsed {
            Ok(t) => {
                let age = chrono::Utc::now().signed_duration_since(t);
                age.to_std().is_ok_and(|a| a > self.max_age)
            }
            Err(_) => false,
        }
    }

    /// Split events into those to act on and those too old to, warning about the latter.
    fn only_fresh(&self, events: Vec<escurel_types::Event>) -> Vec<escurel_types::Event> {
        let (fresh, stale): (Vec<_>, Vec<_>) = events.into_iter().partition(|e| !self.too_old(e));
        for e in &stale {
            tracing::warn!(
                target: "escurel_runner",
                label = self.label,
                event_id = %e.event_id,
                at = %e.at,
                "tail: request older than ESCUREL_RUNNER_TAIL_MAX_AGE; skipped, not replayed"
            );
        }
        fresh
    }

    async fn poll(&mut self, client: &Client) -> Vec<escurel_types::Event> {
        if let Some(mark) = self.resync_after.clone() {
            let events = self.resync(client, mark).await;
            return self.only_fresh(events);
        }
        if !self.caught_up {
            self.catch_up(client).await;
            // Whatever was read while catching up is history, not requests.
            return Vec::new();
        }
        match client.list_events(self.request()).await {
            Ok(page) => {
                self.note_seen(&page.events);
                self.remember(page.next_cursor.clone());
                let (fresh, stale): (Vec<_>, Vec<_>) =
                    page.events.into_iter().partition(|e| !self.too_old(e));
                for e in &stale {
                    tracing::warn!(
                        target: "escurel_runner",
                        label = self.label,
                        event_id = %e.event_id,
                        at = %e.at,
                        "tail: request older than ESCUREL_RUNNER_TAIL_MAX_AGE; skipped, not replayed"
                    );
                }
                fresh
            }
            Err(e) => {
                let msg = e.to_string();
                if msg.contains("cursor") {
                    // The gateway no longer understands our cursor (a listing changed shape under us — H3
                    // moved the tails to ingestion order — or the gateway restarted without a shared
                    // `ESCUREL_CURSOR_KEY`). Do not retry the same refusal for ever, and do not skip to the
                    // end of the label either: that would drop every request filed since our last read.
                    // Find the last event we read and carry on after it; with no such mark, start over from
                    // the end of the label.
                    self.cursor = None;
                    if let Some(mark) = self.last_seen.clone() {
                        tracing::warn!(target: "escurel_runner", label = self.label, error = %msg, "tail: cursor refused; resuming after the last event read");
                        self.resync_after = Some(mark);
                    } else {
                        tracing::warn!(target: "escurel_runner", label = self.label, error = %msg, "tail: cursor refused; re-positioning at the end of the label");
                        self.caught_up = false;
                    }
                } else {
                    tracing::warn!(target: "escurel_runner", label = self.label, error = %msg, "tail: poll failed; will retry");
                }
                Vec::new()
            }
        }
    }
}

/// The promotion tail (workbench backend P2-1). Every `interval` it reads
/// what arrived under `escurel:review` and, for each `draft-promoted`,
/// cascades from the promoted page under the drafting run's lineage: the
/// ledger names the run by the draft's trigger event, the trigger event
/// itself (re-read by id, through the same lineage trust gate the poller
/// applies) is the parent, and the cascade id is one per draft, so a
/// retried decision, a changeset's paired event or a restart cascades once.
/// Best-effort and non-panicking, like the poller: the gateway stays the
/// record; this only notifies.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn promotion_tail_loop(
    gateway_url: String,
    tenant: String,
    tokens: Arc<escurel_runner_core::TokenSource>,
    interval: std::time::Duration,
    ledger: Arc<Ledger>,
    tail_max_age: std::time::Duration,
    draining: Arc<std::sync::atomic::AtomicBool>,
    wake: Arc<ws_wake::WakeSlot>,
    shutdown: Arc<Notify>,
) {
    use escurel_runner_core::{
        REVIEW_LABEL, cascade_event_id, emit_cascade_with_id, promoted_draft,
    };

    let Some(client) = connect_now(&gateway_url, &tokens).await else {
        tracing::error!(
            target: "escurel_runner",
            "promotion tail could not build a gateway client; promotions will not cascade"
        );
        return;
    };
    let self_subject = tokens.subject();
    let mut tail = LabelTail::new(REVIEW_LABEL, Arc::clone(&ledger), tail_max_age);
    tail.catch_up(&client).await;
    tracing::info!(target: "escurel_runner", tenant = %tenant, "promotion tail started");

    loop {
        if draining.load(std::sync::atomic::Ordering::Acquire) {
            return;
        }
        let tick_seq = wake.begin_tick();
        if let Some(client) = connect_now(&gateway_url, &tokens).await {
            for event in tail.poll(&client).await {
                let Some(promoted) = promoted_draft(&event) else {
                    continue;
                };
                // The run that proposed the draft, by its trigger event.
                let run = match ledger.get_run(&tenant, &promoted.trigger_event_id) {
                    Ok(Some(rec)) => rec,
                    Ok(None) => {
                        tracing::debug!(
                            target: "escurel_runner",
                            draft_id = %promoted.draft_id,
                            trigger = %promoted.trigger_event_id,
                            "promotion tail: no run of ours behind this draft; not cascading"
                        );
                        continue;
                    }
                    Err(e) => {
                        tracing::warn!(target: "escurel_runner", error = %e, "promotion tail: ledger lookup failed");
                        continue;
                    }
                };
                // The trigger event itself is the cascade's parent — re-read by
                // id so its lineage rides through the same trust gate the
                // poller applies.
                let trigger_event = match client
                    .list_events(ListEventsRequest {
                        event_id: Some(promoted.trigger_event_id.clone()),
                        ..Default::default()
                    })
                    .await
                {
                    Ok(page) => page.events.into_iter().next(),
                    Err(e) => {
                        tracing::warn!(target: "escurel_runner", error = %e, "promotion tail: trigger read failed");
                        continue;
                    }
                };
                let Some(trigger_event) = trigger_event else {
                    continue;
                };
                let trigger = match self_subject.as_deref() {
                    Some(subj) => Trigger::from_event_gated(&trigger_event, tenant.clone(), subj),
                    None => Trigger::from_event(&trigger_event, tenant.clone()),
                };
                let effect = escurel_runner_core::ConfirmedEffect {
                    instance_page_id: promoted.target_page_id.clone(),
                    version: "promoted".to_owned(),
                    held: false,
                    result_ref: None,
                };
                match emit_cascade_with_id(
                    &client,
                    &trigger,
                    &run.run_id,
                    &effect,
                    Some(cascade_event_id(&promoted.draft_id)),
                )
                .await
                {
                    Ok(CascadeOutcome::Emitted {
                        event_id,
                        label_skill,
                    }) => tracing::info!(
                        target: "escurel_runner",
                        draft_id = %promoted.draft_id,
                        parent_run_id = %run.run_id,
                        cascaded_event_id = %event_id,
                        label_skill = %label_skill,
                        "promotion tail: a promoted draft cascaded under its run's lineage"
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
                        draft_id = %promoted.draft_id,
                        "promotion tail: promoted page is not a cross-skill change; no follow-on"
                    ),
                    Err(e) => tracing::warn!(
                        target: "escurel_runner",
                        draft_id = %promoted.draft_id,
                        error = %e,
                        "promotion tail: cascade emit failed (will not retry)"
                    ),
                }
            }
        }
        wake.finish_tick(tick_seq);
        if !ws_wake::wait_for_wake_or_shutdown(interval, &wake, &draining, &shutdown).await {
            return;
        }
    }
}

/// The label a control request is captured under, and the one it is
/// answered under.
const RUN_CONTROL_LABEL: &str = "escurel:run-control";
const RUN_CONTROL_RESULT_LABEL: &str = "escurel:run-control-result";

/// What the runner did with a control request.
struct ControlOutcome {
    outcome: &'static str,
    detail: Option<String>,
    new_run_id: Option<String>,
}

impl ControlOutcome {
    fn done(outcome: &'static str) -> Self {
        Self {
            outcome,
            detail: None,
            new_run_id: None,
        }
    }
    fn refused(detail: impl Into<String>) -> Self {
        Self {
            outcome: "refused",
            detail: Some(detail.into()),
            new_run_id: None,
        }
    }
    /// A per-run verb for a run that is not live: the ledger says why.
    fn not_live(state: &AppState, run_id: &str) -> Self {
        let detail = match state.ledger.find_run(run_id) {
            Ok(Some(rec)) => format!("run is {}", rec.status.as_str()),
            Ok(None) => "unknown run".to_owned(),
            Err(e) => format!("ledger: {e}"),
        };
        Self {
            outcome: "not_live",
            detail: Some(detail),
            new_run_id: None,
        }
    }
}

/// Act on one authorised control request (the gateway already decided who
/// may ask what — P2-2; this trusts `provenance.control`, which only the
/// gateway writes).
async fn act_on_control(
    state: &AppState,
    client: &Client,
    tenant: &str,
    control: &serde_json::Value,
) -> ControlOutcome {
    let text = |k: &str| {
        control[k]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let Some(action) = text("action") else {
        return ControlOutcome::refused("no action");
    };
    match action.as_str() {
        "cancel" => {
            let Some(run_id) = text("run_id") else {
                return ControlOutcome::refused("cancel names a run_id");
            };
            if state.runs.cancel(&run_id, text("reason").as_deref()) {
                state.status_notify.notify_one();
                return ControlOutcome::done("cancelled");
            }
            ControlOutcome::not_live(state, &run_id)
        }
        "inject" => {
            let Some(run_id) = text("run_id") else {
                return ControlOutcome::refused("inject names a run_id");
            };
            let Some(message) = text("text") else {
                return ControlOutcome::refused("inject carries a text");
            };
            // The text goes to the session as it is: a human's own message,
            // through the run's existing harness, token and tool surface.
            match state.runs.inject(&run_id, &message) {
                escurel_runner_core::Injection::Queued { n, run } => {
                    let by = control["requested_by"].as_str().unwrap_or_default();
                    record_run_event(
                        &state.metrics,
                        "inject",
                        run.emit_inject(client, n, &message, by).await,
                    );
                    ControlOutcome {
                        outcome: "injected",
                        detail: Some(format!("injection {n}")),
                        new_run_id: None,
                    }
                }
                escurel_runner_core::Injection::Unsupported { harness } => ControlOutcome {
                    outcome: "unsupported",
                    detail: Some(format!(
                        "the {harness} harness cannot take a message mid-run"
                    )),
                    new_run_id: None,
                },
                escurel_runner_core::Injection::NotLive => ControlOutcome::not_live(state, &run_id),
            }
        }
        "retry" => {
            let Some(run_id) = text("run_id") else {
                return ControlOutcome::refused("retry names a run_id");
            };
            match state.ledger.retry_run(&run_id) {
                Ok((run_tenant, event_id)) => {
                    if let Requeued::NotRun(reason) =
                        enqueue_requeued(state, &run_tenant, &event_id).await
                    {
                        return ControlOutcome {
                            outcome: "not_run",
                            detail: Some(reason.to_owned()),
                            new_run_id: None,
                        };
                    }
                    let new_run_id = state
                        .ledger
                        .get_run(&run_tenant, &event_id)
                        .ok()
                        .flatten()
                        .map(|r| r.run_id);
                    ControlOutcome {
                        outcome: "requeued",
                        detail: None,
                        new_run_id,
                    }
                }
                Err(e) => ControlOutcome::refused(format!("not retriable: {e}")),
            }
        }
        "pause" => {
            state.governor.pause(tenant);
            state.status_notify.notify_one();
            ControlOutcome::done("paused")
        }
        "resume" => {
            state.governor.resume(tenant);
            state.status_notify.notify_one();
            ControlOutcome::done("resumed")
        }
        "requeue" => {
            let Some(event_id) = text("event_id") else {
                return ControlOutcome::refused("requeue names an event_id");
            };
            match state.ledger.requeue_dead_letter_by_event(tenant, &event_id) {
                Ok(_) => {
                    if let Requeued::NotRun(reason) =
                        enqueue_requeued(state, tenant, &event_id).await
                    {
                        return ControlOutcome {
                            outcome: "not_run",
                            detail: Some(reason.to_owned()),
                            new_run_id: None,
                        };
                    }
                    let new_run_id = state
                        .ledger
                        .get_run(tenant, &event_id)
                        .ok()
                        .flatten()
                        .map(|r| r.run_id);
                    ControlOutcome {
                        outcome: "requeued",
                        detail: None,
                        new_run_id,
                    }
                }
                Err(e) => ControlOutcome::refused(format!("not dead-lettered: {e}")),
            }
        }
        other => ControlOutcome::refused(format!("unknown action `{other}`")),
    }
}

/// The least a runner waits before answering for a run it does not know.
const CONTROL_STRANGER_GRACE_FLOOR: std::time::Duration = std::time::Duration::from_secs(2);

/// The run a run-scoped control (`cancel` / `inject` / `retry`) names.
fn run_scoped(control: &serde_json::Value) -> Option<&str> {
    match control["action"].as_str()? {
        "cancel" | "inject" | "retry" => control["run_id"].as_str().filter(|s| !s.is_empty()),
        _ => None,
    }
}

/// Whether this runner holds `run_id` live or has it in its ledger.
fn knows_run(state: &AppState, run_id: &str) -> bool {
    state.runs.contains(run_id) || matches!(state.ledger.find_run(run_id), Ok(Some(_)))
}

/// The run-control subscriber (workbench backend P2-3b). Every `interval`
/// it reads what arrived under `escurel:run-control` since the last poll,
/// acts on each request, and answers it once under
/// `escurel:run-control-result` — a system event in the run's own record
/// (`provenance.runner.run_id`), on the page the request was filed on, with
/// a deterministic id per request so a re-read never answers twice. Like
/// the promotion tail it catches up to the end of the label on boot
/// without acting: a stale cancel must not fire after a restart.
///
/// Every runner of the tenant reads every request, and the result id is
/// first-writer-wins. So a run-scoped request for a run this runner neither
/// holds nor has in its ledger is answered only after a grace (3 ticks, at
/// least [`CONTROL_STRANGER_GRACE_FLOOR`]), and only when no result exists by
/// then: the runner that owns the run answers first, and a lone runner still
/// says `not_live`. While another runner holds the claim lease on the run's
/// trigger event (#818), the stranger keeps waiting: the holder answers.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn control_tail_loop(
    state: AppState,
    gateway_url: String,
    tenant: String,
    tokens: Arc<escurel_runner_core::TokenSource>,
    interval: std::time::Duration,
    tail_max_age: std::time::Duration,
    wake: Arc<ws_wake::WakeSlot>,
    shutdown: Arc<Notify>,
) {
    let Some(client) = connect_now(&gateway_url, &tokens).await else {
        tracing::error!(
            target: "escurel_runner",
            "run-control tail could not build a gateway client; controls will not be acted on"
        );
        return;
    };
    let mut tail = LabelTail::new(RUN_CONTROL_LABEL, Arc::clone(&state.ledger), tail_max_age);
    tail.catch_up(&client).await;
    tracing::info!(target: "escurel_runner", tenant = %tenant, "run-control tail started");

    let grace = interval.saturating_mul(3).max(CONTROL_STRANGER_GRACE_FLOOR);
    let mut deferred: Vec<(Instant, escurel_types::Event)> = Vec::new();
    loop {
        if state.draining.load(std::sync::atomic::Ordering::Acquire) {
            return;
        }
        let tick_seq = wake.begin_tick();
        if let Some(client) = connect_now(&gateway_url, &tokens).await {
            let now = Instant::now();
            let (due, waiting): (Vec<_>, Vec<_>) =
                deferred.drain(..).partition(|(at, _)| *at <= now);
            deferred = waiting;
            for (_, event) in due {
                if control_answered(&client, &event.event_id).await {
                    state
                        .control_decisions
                        .note(&event.event_id, "already_answered");
                    continue;
                }
                // The runner holding the run's claim answers it (#818); look
                // again later while it does. A run nobody holds falls through
                // to this runner's `not_live`.
                if let (Some(run_id), Some(gate)) =
                    (run_scoped(&event.provenance["control"]), &state.gate)
                    && let Some(holder) =
                        escurel_runner_core::runtime::run_claim_holder(&client, run_id).await
                    && Some(holder.as_str()) != gate.holder()
                {
                    state
                        .control_decisions
                        .note(&event.event_id, "left_to_holder");
                    deferred.push((now + grace, event));
                    continue;
                }
                answer_control(&state, &client, &tenant, &event).await;
            }
            for event in tail.poll(&client).await {
                let control = &event.provenance["control"];
                if !control.is_object() {
                    continue;
                }
                if let Some(run_id) = run_scoped(control)
                    && !knows_run(&state, run_id)
                {
                    state.control_decisions.note(&event.event_id, "deferred");
                    deferred.push((now + grace, event));
                    continue;
                }
                answer_control(&state, &client, &tenant, &event).await;
            }
        }
        wake.finish_tick(tick_seq);
        let sleep_dur = deferred
            .iter()
            .map(|(at, _)| at.saturating_duration_since(Instant::now()))
            .min()
            .map_or(interval, |next_due| next_due.min(interval));
        if !ws_wake::wait_for_wake_or_shutdown(sleep_dur, &wake, &state.draining, &shutdown).await {
            return;
        }
    }
}

/// Whether some runner already answered the request `request_event_id`.
async fn control_answered(client: &Client, request_event_id: &str) -> bool {
    client
        .list_events(ListEventsRequest {
            event_id: Some(format!("run-control-result:{request_event_id}")),
            ..Default::default()
        })
        .await
        .is_ok_and(|page| !page.events.is_empty())
}

/// Act on one control request and file its `escurel:run-control-result`.
async fn answer_control(
    state: &AppState,
    client: &Client,
    tenant: &str,
    event: &escurel_types::Event,
) {
    let control = &event.provenance["control"];
    let action = control["action"].as_str().unwrap_or("").to_owned();
    let result = act_on_control(state, client, tenant, control).await;
    state
        .control_decisions
        .note(&event.event_id, format!("answered:{}", result.outcome));
    tracing::info!(
        target: "escurel_runner",
        request = %event.event_id,
        action = %action,
        outcome = result.outcome,
        detail = ?result.detail,
        "run-control: acted"
    );
    let run_id = result
        .new_run_id
        .clone()
        .or_else(|| control["run_id"].as_str().map(str::to_owned));
    let mut body = json!({
        "action": action,
        "outcome": result.outcome,
        "run_id": control["run_id"],
        "detail": result.detail,
    });
    if let Some(n) = &result.new_run_id {
        body["new_run_id"] = json!(n);
    }
    let mut runner = json!({});
    if let Some(r) = &run_id {
        runner["run_id"] = json!(r);
    }
    if !event.root_event_id.is_empty() {
        runner["root_event_id"] = json!(event.root_event_id);
    }
    let answer = client
        .capture_event(escurel_client::CaptureEventRequest {
            event_id: format!("run-control-result:{}", event.event_id),
            source: "escurel-runner".to_owned(),
            mime: "application/json".to_owned(),
            label_skill: RUN_CONTROL_RESULT_LABEL.to_owned(),
            instance_page_id: event.instance_page_id.clone(),
            title: action.clone(),
            body: body.to_string(),
            provenance: json!({
                "runner": runner,
                "control": {
                    "request_event_id": event.event_id,
                    "requested_by": control["requested_by"],
                    "action": action,
                },
            }),
            kind: "system".to_owned(),
            ..Default::default()
        })
        .await;
    if let Err(e) = answer {
        tracing::warn!(
            target: "escurel_runner",
            request = %event.event_id,
            error = %e,
            "run-control: could not write the result (acted anyway)"
        );
    }
}

/// The schedule loop (#819). Every `tick` it re-reads the skill catalogue
/// and fires each schedule's latest window while it is within `grace` (see
/// [`escurel_runner_core::schedule`] for the no-backfill and budget rules).
/// The gateway stays automation-free: the *runner* owns the decision to act,
/// and the captured trigger re-enters its own dispatch via the inbox.
/// Best-effort and non-panicking, like the poller.
pub(crate) async fn schedule_loop(
    gateway_url: String,
    tokens: Arc<escurel_runner_core::TokenSource>,
    tick: std::time::Duration,
    grace: std::time::Duration,
    extra: Vec<escurel_runner_core::schedule::ScheduleEntry>,
    draining: Arc<std::sync::atomic::AtomicBool>,
) {
    tracing::info!(target: "escurel_runner", tick_ms = tick.as_millis() as u64, lint_shim = !extra.is_empty(), "schedule loop started");
    let mut scheduler = escurel_runner_core::schedule::Scheduler::new(grace);
    let mut ticker = tokio::time::interval(tick);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        ticker.tick().await;
        if draining.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        // Rebuilt each tick so a minted bearer stays live (see `connect_now`).
        let Some(client) = connect_now(&gateway_url, &tokens).await else {
            continue;
        };
        let entries = scheduler.entries(&client, &extra).await;
        // Wall clock: the windows must agree across restarts and runners.
        scheduler.tick(&client, &entries, chrono::Utc::now()).await;
    }
}
