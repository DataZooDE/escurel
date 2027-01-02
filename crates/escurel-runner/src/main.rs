//! The deployable `escurel-runner` process.
//!
//! This skeleton (#145) loads [`RunnerConfig`] from the environment,
//! installs the substrate JSON-log contract via `escurel-obs`, and
//! serves a dependency-free `GET /healthz` (liveness) + `GET /version`
//! on the configured listener, draining gracefully on SIGTERM / Ctrl-C.
//!
//! The inbox poller, dispatch queue, and harness dispatch arrive in
//! later work-items of the `escurel-agent-runner` epic (see
//! `docs/contract/agent-orchestration.md`). #146 added the `POST
//! /trigger` webhook listener; #147 hardens its ingress: the shared
//! secret is now an **HMAC-SHA256 signature over the raw request body**
//! (header `X-Escurel-Webhook-Signature: sha256=<hex>`), verified on the
//! raw bytes *before* JSON parsing, and the authoritative `tenant_id` is
//! read from the payload (the gateway stamps it). The listener parses the
//! gateway's serialized `Event`, normalises it into a `Trigger`, and
//! returns `202` without blocking (the gateway has a 5s timeout).
//!
//! #148 adds the **bounded dispatch queue** ([`DispatchQueue`]) and the
//! **inbox poller**. Both the webhook handler and the poller enqueue onto
//! the *same* queue; a shared dedup seen-set collapses the overlap
//! (effectively-once processing over at-least-once delivery). The poller
//! is the self-healing fallback for missed webhooks: every
//! `ESCUREL_RUNNER_POLL_INTERVAL` it calls `list_inbox` on the gateway and
//! enqueues each event. A small `GET /debug/seen` introspection endpoint
//! exposes the seen-set so ops (and the no-mock integration test) can
//! observe the queue's effect; the harness-side consumer arrives in a
//! later work-item, so for now a drain task empties the queue.

mod skill_improvement;
mod ws_wake;

use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use escurel_client::{AssignEventRequest, Client, ListEventsRequest, SecretString};
use escurel_obs::{Metrics, TelemetryConfig, init_telemetry};
use escurel_runner_core::runtime::{Admit, RuntimeGate};
use escurel_runner_core::{
    Admission, Autonomy, CascadeOutcome, ConfirmedEffect, DispatchConsumer, DispatchQueue,
    EnqueueOutcome, Governor, Ledger, LedgerDecision, LoopLimits, QuotaDecision, QuotaLimits,
    ReconcileError, RunFailure, RunStatus, RunnerConfig, TaskContext, Trigger, admit,
    classify_client_error, confirm_draft, confirm_effect, drive_workflow, emit_cascade,
    operation_has_terminal_status, recover_pending, recover_workflows, run_with_retry,
};
use escurel_runner_core::{DeadLetterReason, RunId, StepTerminal};
use escurel_runner_harness::{
    AgyHarness, ClaudeHarness, CodexHarness, DelegateHarness, EchoHarness, GeminiHarness, Harness,
    MuseHarness, OpenAiCompatHarness, OpenAiPreset, RefusingHarness, Usage,
};
use escurel_types::webhook_signature::{
    SIGNATURE_HEADER as WEBHOOK_SIGNATURE_HEADER, verify as verify_signature,
};
use escurel_types::{Event, ListInboxRequest};
use serde_json::json;
use tokio::sync::Notify;

/// In-flight quota slots keyed by `event_id` (#158). A slot is held for a
/// run's whole lifetime (queue → run → terminal) so the tenant's concurrency
/// budget reflects real in-flight work, not just the instant of admission.
type InflightSlots =
    Arc<std::sync::Mutex<std::collections::HashMap<String, escurel_runner_core::RunSlot>>>;

/// Shared listener state. Cheap to clone (an `Arc`-backed secret + a
/// cloneable dispatch-queue producer handle).
#[derive(Clone)]
struct AppState {
    /// Last result of the runner's reserved system-event write. A readable
    /// gateway alone cannot make Workbench plan review operational.
    control_plane_write: Arc<std::sync::atomic::AtomicU8>,
    /// Last successful system write, used to avoid reporting a stale green
    /// control plane when its status task has stopped making progress.
    control_plane_written_at: Arc<std::sync::Mutex<Option<Instant>>>,
    control_plane_max_age: std::time::Duration,
    /// Optional shared secret required on `POST /trigger`. When `Some`,
    /// the request must carry a valid HMAC-SHA256 signature of the body.
    webhook_secret: Option<Arc<str>>,
    /// The bounded dispatch queue both ingress paths converge on.
    queue: DispatchQueue,
    /// The durable run ledger — the idempotency authority (#149). The gate
    /// consults it before enqueueing so a re-delivered event is dropped.
    ledger: Arc<Ledger>,
    /// The live runs (workbench backend P2-3a, #820). `POST /debug/cancel`
    /// and the `escurel:run-control` subscriber cancel or steer a run
    /// through its entry.
    runs: escurel_runner_core::RunRegistry,
    /// Where and as whom to read the gateway when a requeue rebuilds a
    /// trigger from its event (`None` tokens = the dev/legacy path with no
    /// credentials: the bare trigger is enqueued as before).
    gateway_url: String,
    tokens: Option<Arc<escurel_runner_core::TokenSource>>,
    /// When the poller last completed a tick (epoch ms; 0 = never), for the
    /// status report's `last_poll_age_ms`.
    last_poll_ms: Arc<std::sync::atomic::AtomicU64>,
    /// The loop-control limits (#157) the gate enforces after idempotency:
    /// depth cap + per-root run budget. A trigger that would breach them is
    /// dead-lettered (with `cycle` checked against the lineage instance chain).
    limits: LoopLimits,
    /// The quota governor (#158): per-tenant runs/min + max-concurrent gates
    /// at admission. Over-quota triggers are throttled (held, not
    /// dead-lettered) so the event stays in the inbox for the poller backstop.
    governor: Governor,
    /// In-flight quota slots, keyed by `event_id`. The gate inserts a slot on
    /// admission (debiting the tenant's concurrency budget) and the dispatch
    /// loop removes it when the run terminates (releasing the budget). Held
    /// here so the slot's lifetime spans queue → run, not just the gate call.
    inflight: InflightSlots,
    /// The metrics registry rendered at `GET /metrics` (#158).
    metrics: Arc<Metrics>,
    /// Set once shutdown begins: the ingress paths stop admitting new triggers
    /// while in-flight runs drain.
    draining: Arc<std::sync::atomic::AtomicBool>,
    /// Wakes `status_loop` immediately when runner state (live runs, ledger
    /// counts, pause/throttle state, credential role, or drain) changes.
    status_notify: Arc<Notify>,
    /// The runner's own tenant (async-ops Phase 1, `/trigger` binding). This
    /// runner process is single-tenant by deployment (one runner per customer
    /// stack), so the authoritative tenant of an inbound webhook is THIS, never
    /// the request body — a party holding the webhook secret must not be able to
    /// name another tenant. `None` only on the dev/legacy path with no tenant
    /// configured, where the body value is accepted as before.
    tenant: Option<Arc<str>>,
    /// The runner's own subject — the identity a runner-emitted event is
    /// captured as. An inbound `/trigger` event's cascade lineage is trusted for
    /// loop control only when it was captured by this subject (runner-lineage-
    /// forge fix); `None` (static token with no readable `sub`) → trust-all.
    lineage_trust_subject: Option<Arc<str>>,
    /// Routing + claim leases across the tenant's runners (#818): an inbox
    /// event this runner cannot satisfy, or that another runner holds, is
    /// never admitted. `None` without a gateway credential (dev drain path).
    gate: Option<Arc<RuntimeGate>>,
    /// What this runner decided for each recent run-control request
    /// (`GET /debug/control`): with several runners reading every request
    /// and the result id first-writer-wins, the stored result alone cannot
    /// show that a runner which does not own the run stayed silent.
    control_decisions: ControlDecisions,
    /// The built-in role the runner credential holds (`admin` | `runner`), set by the boot
    /// preflight; `role` on the status record.
    credential_role: Arc<std::sync::OnceLock<&'static str>>,
    /// Push-first WebSocket wake subscriber state and per-loop catch-up
    /// generations (`GET /debug/ws-state`).
    wakes: ws_wake::WakeSignals,
}

/// The last [`ControlDecisions::KEEP`] run-control decisions, by request id.
#[derive(Clone, Default)]
struct ControlDecisions(Arc<std::sync::Mutex<std::collections::VecDeque<(String, String)>>>);

impl ControlDecisions {
    const KEEP: usize = 1000;

    fn note(&self, request: &str, decision: impl Into<String>) {
        let mut log = self.0.lock().unwrap_or_else(|e| e.into_inner());
        log.retain(|(r, _)| r != request);
        if log.len() >= Self::KEEP {
            log.pop_front();
        }
        log.push_back((request.to_owned(), decision.into()));
    }

    fn get(&self, request: &str) -> Option<String> {
        let log = self.0.lock().unwrap_or_else(|e| e.into_inner());
        log.iter()
            .rev()
            .find(|(r, _)| r == request)
            .map(|(_, d)| d.clone())
    }
}

const HELP: &str = "\
escurel-runner - runs agents on the events of an escurel gateway

USAGE:
    escurel-runner [--version | --help]

Without an option it starts the runner, configured by ESCUREL_* environment
variables (ESCUREL_RUNNER_GATEWAY_URL, ESCUREL_RUNNER_TOKEN, ESCUREL_RUNNER_LISTEN, ...).

OPTIONS:
    -V, --version    Print the version and exit
    -h, --help       Print this help and exit

/dlq* and /debug/* answer loopback clients only, or, with
ESCUREL_WEBHOOK_SECRET set, requests signed like the gateway's webhook: the
HMAC of the body, or of the path and query when there is no body.
";

/// Answer the command line, before anything is configured, opened or bound.
/// `None` = start the runner.
fn answer_args(args: impl Iterator<Item = String>) -> Option<std::process::ExitCode> {
    use std::process::ExitCode;
    let args: Vec<String> = args.collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => None,
        ["--version" | "-V"] => {
            let version = std::env::var("VERSION")
                .or_else(|_| std::env::var("ESCUREL_VERSION"))
                .unwrap_or_else(|_| env!("CARGO_PKG_VERSION").to_owned());
            println!("escurel-runner {version}");
            Some(ExitCode::SUCCESS)
        }
        ["--help" | "-h"] => {
            print!("{HELP}");
            Some(ExitCode::SUCCESS)
        }
        _ => {
            eprintln!(
                "escurel-runner: unexpected arguments: {}\n\n{HELP}",
                args.join(" ")
            );
            Some(ExitCode::from(2))
        }
    }
}

fn main() -> anyhow::Result<std::process::ExitCode> {
    if let Some(code) = answer_args(std::env::args().skip(1)) {
        return Ok(code);
    }
    serve()?;
    Ok(std::process::ExitCode::SUCCESS)
}

#[tokio::main]
async fn serve() -> anyhow::Result<()> {
    let mut config = RunnerConfig::from_env()?;
    config.labels.push("escurel:skill-improvement-v1".into());

    // Hold the telemetry guard for the whole process lifetime so the
    // OTLP exporter (if any) is flushed on shutdown. `init_telemetry`
    // installs a process-global subscriber; errors here are fatal.
    let _telemetry = init_telemetry(TelemetryConfig {
        app: "escurel-runner".to_owned(),
        env: config.env.clone(),
        version: config.version.clone(),
        otlp_endpoint: std::env::var("ESCUREL_OTLP_ENDPOINT").ok(),
        json_logs: true,
    })?;
    refuse_misconfigured_presets(&config);

    // The durable run ledger — its own SQLite file, the idempotency
    // authority that survives a process restart (#149). Opening it is
    // fatal: without the ledger the gate cannot enforce effectively-once.
    let ledger = Arc::new(Ledger::open(&config.ledger_path)?);
    tracing::info!(
        target: "escurel_runner",
        path = %config.ledger_path,
        "run ledger opened"
    );

    // The loop-control limits (#157) the dispatch gate enforces after
    // idempotency: depth cap + per-root run budget (cycle is checked against
    // the lineage instance chain, needing no limit).
    let limits = LoopLimits {
        max_depth: config.max_depth,
        max_runs_per_root: config.max_runs_per_root,
    };

    // The quota governor (#158): per-tenant runs/min + max-concurrent gates,
    // plus the global harness-subprocess semaphore. Shared between the
    // admission gate (rate/concurrency) and the dispatch loop (harness cap).
    let governor = Governor::new(QuotaLimits {
        runs_per_min: config.tenant_runs_per_min,
        max_concurrent: config.tenant_max_concurrent,
        max_harness_procs: config.max_harness_procs,
    });

    // The metrics registry rendered at /metrics (#158).
    let metrics = Arc::new(Metrics::new());
    metrics.set_up(true);

    // Drain flag + instant shutdown broadcast: shutdown sets `draining` and wakes
    // all push-driven loops immediately so ingress stops admitting new triggers
    // and `poll_loop` drops its queue handle without waiting for a 30s fallback sleep.
    let draining = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let shutdown = Arc::new(Notify::new());
    let status_notify = Arc::new(Notify::new());
    let wakes = ws_wake::WakeSignals::new();
    // Which built-in role the runner credential holds (`admin` | `runner`), once the boot
    // preflight has asked the gateway; reported on the status record.
    let credential_role: Arc<std::sync::OnceLock<&'static str>> = Arc::default();

    // The runner's gateway credential, built once. A static
    // ESCUREL_RUNNER_TOKEN still wins; otherwise, given an issuer and a
    // signing key, the runner mints and re-mints its own — a pasted bearer
    // expires silently, and a runner whose token has lapsed still answers
    // /healthz while quietly filing nothing.
    //
    // The key is read HERE rather than carried on `RunnerConfig`, so it
    // cannot reach a log through that struct's derived `Debug`.
    let tokens: Option<Arc<escurel_runner_core::TokenSource>> = match config.token_source(
        std::env::var("ESCUREL_RUNNER_AUTH_SIGNING_KEY")
            .ok()
            .as_deref(),
    ) {
        Some(Ok(source)) => Some(Arc::new(source)),
        Some(Err(e)) => {
            // Refusing to start beats starting without a credential: the
            // second is indistinguishable from an empty inbox.
            tracing::error!(
                target: "escurel_runner",
                error = %e,
                "the runner credential (ESCUREL_RUNNER_TOKEN_FILE or \
                 ESCUREL_RUNNER_AUTH_SIGNING_KEY) is configured but unusable; refusing to start"
            );
            std::process::exit(2);
        }
        None => None,
    };
    // Chat runs answer as the asker with a minted run token (governed chat
    // agent); say once, at startup, that this runner will refuse them.
    if tokens.as_ref().is_some_and(|t| t.runs_without_own_token()) {
        tracing::warn!(
            target: "escurel_runner",
            "nothing can mint run tokens for this runner's credential: chat runs will fail with chat_requires_run_tokens \
             (set ESCUREL_RUNNER_AUTH_ISSUER + ESCUREL_RUNNER_AUTH_SIGNING_KEY to answer chat)"
        );
    }
    // The gateway mints a runner credential's run token only for a run whose `run-started` that
    // credential filed (`mint_run_token`), so a keyless runner that files none gets no run tokens.
    if !config.emit_run_events && tokens.as_ref().is_some_and(|t| t.mints_at_gateway()) {
        tracing::warn!(
            target: "escurel_runner",
            "ESCUREL_RUNNER_EMIT_EVENTS is off: the gateway refuses mint_run_token for a run with \
             no run-started (run_unknown) unless this runner's credential is an admin's"
        );
    }

    if config.dispatch != escurel_runner_core::runtime::DispatchPolicy::All {
        tracing::info!(
            target: "escurel_runner",
            dispatch = config.dispatch.as_str(),
            "ESCUREL_RUNNER_DISPATCH=agent: only events an agent profile is declared for are \
             dispatched (plus chat turns, workflow steps and manual starts)"
        );
    }
    config.labels.push(format!("ledger:{}", ledger.identity()?));
    config
        .labels
        .push(escurel_types::runtime::runner_identity_label(
            &config.runner_id,
        ));
    // The routing + claim gate (#818). Its holder id is the ledger's own
    // identity, so a restart on the same ledger keeps the leases it held.
    let gate: Option<Arc<RuntimeGate>> = match (config.tenant.as_ref(), tokens.as_ref()) {
        (Some(_), Some(source)) => Some(Arc::new(
            RuntimeGate::new(
                &ledger.identity()?,
                source.subject().as_deref(),
                escurel_runner_core::runtime::harness_set(&config.harness, &config.harness_allow),
                config.labels.clone(),
                config.claim_lease,
            )
            .exclusive(config.exclusive)
            .dispatch(config.dispatch),
        )),
        _ => None,
    };
    // The harness CLIs this runner offers, probed once before any work is
    // admitted: a CLI that is not there must not be routed `requires:` work.
    let harness_clis: Vec<escurel_runner_core::runtime::HarnessSpec> =
        escurel_runner_core::runtime::harness_set(&config.harness, &config.harness_allow)
            .into_iter()
            .map(|name| harness_spec(&config, name))
            .collect();
    if let (Some(gate), Some(source)) = (gate.as_ref(), tokens.as_ref()) {
        gate.apply_probe(&escurel_runner_core::runtime::probe_harnesses(&harness_clis).await);
        if !gate.is_lone() && config.webhook_secret.is_some() {
            tracing::warn!(
                target: "escurel_runner",
                "ESCUREL_RUNNER_LABELS / ESCUREL_RUNNER_EXCLUSIVE with webhook ingress: a webhook \
                 trigger this runner cannot route or claim at once is left to the poller; feed \
                 a fleet through the poller"
            );
        }
        tokio::spawn(claim_preflight(
            config.gateway_url.clone(),
            Arc::clone(source),
            Arc::clone(&credential_role),
            Arc::clone(&status_notify),
        ));
        tokio::spawn(lease_renewal_loop(
            config.gateway_url.clone(),
            Arc::clone(source),
            Arc::clone(gate),
            Arc::clone(&draining),
        ));
    }

    // In-flight quota slots, shared gate → dispatch loop (#158).
    let inflight: InflightSlots = Arc::new(std::sync::Mutex::new(std::collections::HashMap::new()));
    let runs = escurel_runner_core::RunRegistry::new();
    let last_poll_ms: Arc<std::sync::atomic::AtomicU64> =
        Arc::new(std::sync::atomic::AtomicU64::new(0));

    // Crash recovery (#158): before opening for traffic, reconcile any
    // orphaned `pending` rows left by a previous crash. A confirmed effect is
    // marked processed; an unconfirmed row is reset to retriable so the poller
    // backstops it. Best-effort, bounded; only runs with a gateway client.
    if let (Some(_), Some(source)) = (config.tenant.clone(), tokens.clone())
        && let Ok(token) = source.current()
    {
        match pooled_client_with_token(&config.gateway_url, SecretString::from(token)).await {
            Ok(client) => {
                let report = recover_pending(&ledger, &client, config.emit_run_events).await;
                if report.swept > 0 {
                    tracing::info!(
                        target: "escurel_runner",
                        swept = report.swept,
                        confirmed = report.confirmed,
                        reset = report.reset,
                        "crash recovery: reconciled orphaned pending runs on startup"
                    );
                }
                // Workflow-aware recovery: re-invoke the reducer for every
                // non-terminal workflow-run so a crash mid-barrier resumes from
                // KB state (§3.6 keys keep re-emission idempotent).
                match recover_workflows(&client, config.max_runs_per_root).await {
                    Ok(resumed) if resumed > 0 => tracing::info!(
                        target: "escurel_runner",
                        resumed,
                        "crash recovery: re-drove non-terminal workflow runs on startup"
                    ),
                    Ok(_) => {}
                    Err(e) => tracing::warn!(
                        target: "escurel_runner",
                        error = %e,
                        "crash recovery: workflow re-drive failed (non-fatal)"
                    ),
                }
            }
            Err(e) => tracing::warn!(
                target: "escurel_runner",
                error = %e,
                "crash recovery: could not build gateway client; skipping pending sweep"
            ),
        }
    }

    // The bounded dispatch queue both ingress paths converge on. The
    // consumer side runs the real package→harness→reconcile path (#151) when
    // a tenant + token are configured; without them the runner can't build a
    // gateway client, so it falls back to draining (terminal-marking) the
    // queue so the dedup seen-set still governs convergence.
    //
    // Chat triggers take a lane of their own (governed chat agent, FR-R3):
    // `ESCUREL_RUNNER_CHAT_CONCURRENCY` more loops of the same dispatch path,
    // so a person's question never waits behind a long workflow run. The
    // serial lane — and its cascade/workflow semantics — is unchanged.
    let (queue, consumer, chat_consumer) =
        DispatchQueue::with_chat_lane(config.queue_cap, config.seen_cap);
    let mut chat_lanes = Vec::new();
    // Notified once the dispatch loop observes the queue closed AND finished
    // its in-flight run — the drain-complete signal SIGTERM waits on.
    let drained = Arc::new(Notify::new());
    match (config.tenant.clone(), tokens.clone()) {
        (Some(_), Some(source)) => {
            let harness = build_harness(&config);
            // A chat run is bounded for a waiting person: its own timeout and
            // attempts cap, read by the same `run_with_retry`.
            let mut chat_config = config.clone();
            chat_config.run_timeout = config.chat_timeout;
            chat_config.max_attempts = config.chat_max_attempts;
            for _ in 0..config.chat_concurrency {
                chat_lanes.push(tokio::spawn(dispatch_loop(
                    chat_consumer.clone(),
                    Arc::clone(&ledger),
                    chat_config.clone(),
                    Arc::clone(&source),
                    Arc::clone(&harness),
                    governor.clone(),
                    Arc::clone(&metrics),
                    Arc::clone(&inflight),
                    runs.clone(),
                    gate.clone(),
                    Arc::new(Notify::new()),
                    Arc::clone(&status_notify),
                )));
            }
            tokio::spawn(dispatch_loop(
                consumer,
                Arc::clone(&ledger),
                config.clone(),
                source,
                harness,
                governor.clone(),
                Arc::clone(&metrics),
                Arc::clone(&inflight),
                runs.clone(),
                gate.clone(),
                Arc::clone(&drained),
                Arc::clone(&status_notify),
            ));
        }
        _ => {
            tracing::info!(
                target: "escurel_runner",
                "harness dispatch disabled (no tenant/token); draining queue instead"
            );
            let drained = Arc::clone(&drained);
            chat_lanes.push(tokio::spawn(drain_loop(chat_consumer, Arc::clone(&ledger))));
            let ledger = Arc::clone(&ledger);
            tokio::spawn(async move {
                drain_loop(consumer, ledger).await;
                drained.notify_one();
            });
        }
    }

    // Push-first WebSocket wake subscriber: receives gateway `event` frames
    // over `/ws` (or `/w/<workspace>/ws`) and wakes the matching loop instantly
    // instead of waiting for the fallback poll interval.
    if let (Some(_), Some(source)) = (config.tenant.as_ref(), tokens.clone()) {
        let proxy_cfg_path = std::env::var_os("ESCUREL_CONFIG")
            .filter(|v| !v.is_empty())
            .map(std::path::PathBuf::from);
        tokio::spawn(ws_wake::ws_wake_loop(
            config.gateway_url.clone(),
            source,
            wakes.clone(),
            Arc::clone(&draining),
            Arc::clone(&shutdown),
            proxy_cfg_path,
        ));
    }

    // The promotion tail (workbench backend P2-1): a human landing a held
    // write is the cascade the run could not emit itself. Same enablement
    // as the poller.
    if let (Some(tenant), Some(source)) = (config.tenant.clone(), tokens.clone()) {
        tokio::spawn(promotion_tail_loop(
            config.gateway_url.clone(),
            tenant,
            source,
            config.poll_interval,
            Arc::clone(&ledger),
            config.tail_max_age,
            Arc::clone(&draining),
            Arc::clone(&wakes.review),
            Arc::clone(&shutdown),
        ));
    }

    // The inbox poller: woken immediately by WebSocket push and backed up by
    // the fallback poll interval for self-healing. Enabled only when both a
    // tenant and a token are configured.
    match (config.tenant.clone(), tokens.clone()) {
        (Some(tenant), Some(source)) => {
            tokio::spawn(poll_loop(
                config.gateway_url.clone(),
                tenant,
                source,
                config.poll_interval,
                queue.clone(),
                Arc::clone(&ledger),
                limits,
                governor.clone(),
                Arc::clone(&metrics),
                Arc::clone(&inflight),
                Arc::clone(&draining),
                Arc::clone(&last_poll_ms),
                gate.clone(),
                config.admit_concurrency,
                Arc::clone(&wakes.inbox),
                Arc::clone(&shutdown),
                Arc::clone(&status_notify),
            ));
        }
        _ => {
            tracing::info!(
                target: "escurel_runner",
                "inbox poller disabled: set ESCUREL_RUNNER_TENANT + ESCUREL_RUNNER_TOKEN to enable"
            );
        }
    }

    // Scheduled triggers (#819): skills that declare `schedule:` are fired by
    // the runner itself, one deterministic-id event per window. The legacy
    // lint tick (ESCUREL_RUNNER_LINT_INTERVAL) rides the same loop as a
    // synthetic entry. Needs a tenant and a token, like the poller.
    match (config.tenant.clone(), tokens.clone()) {
        (Some(tenant), Some(source)) => {
            let extra: Vec<_> = config
                .lint_interval
                .map(|i| escurel_runner_core::schedule::ScheduleEntry::lint_interval(&tenant, i))
                .into_iter()
                .collect();
            // A window younger than one tick could open and close unseen.
            let grace = if config.schedule_grace < config.schedule_tick {
                tracing::warn!(
                    target: "escurel_runner",
                    grace_ms = config.schedule_grace.as_millis() as u64,
                    tick_ms = config.schedule_tick.as_millis() as u64,
                    "ESCUREL_RUNNER_SCHEDULE_GRACE is below the schedule tick; using the tick"
                );
                config.schedule_tick
            } else {
                config.schedule_grace
            };
            tokio::spawn(schedule_loop(
                config.gateway_url.clone(),
                source,
                config.schedule_tick,
                grace,
                extra,
                Arc::clone(&draining),
            ));
        }
        _ if config.lint_interval.is_some() => tracing::warn!(
            target: "escurel_runner",
            "schedules disabled: ESCUREL_RUNNER_LINT_INTERVAL set but tenant/token missing"
        ),
        _ => {}
    }

    let version = config.version.clone();
    let state = AppState {
        control_plane_write: Arc::new(std::sync::atomic::AtomicU8::new(
            if config.tenant.is_some() && tokens.is_some() {
                1
            } else {
                0
            },
        )),
        control_plane_written_at: Arc::new(std::sync::Mutex::new(None)),
        control_plane_max_age: config.status_interval.saturating_mul(2)
            + std::time::Duration::from_secs(5),
        webhook_secret: config.webhook_secret.clone().map(Arc::from),
        queue: queue.clone(),
        ledger,
        limits,
        governor,
        metrics: Arc::clone(&metrics),
        inflight: Arc::clone(&inflight),
        runs: runs.clone(),
        gateway_url: config.gateway_url.clone(),
        tokens: tokens.clone(),
        last_poll_ms: Arc::clone(&last_poll_ms),
        draining: Arc::clone(&draining),
        status_notify: Arc::clone(&status_notify),
        tenant: config.tenant.clone().map(Arc::from),
        lineage_trust_subject: tokens.as_ref().and_then(|t| t.subject()).map(Arc::from),
        gate: gate.clone(),
        control_decisions: ControlDecisions::default(),
        credential_role,
        wakes: wakes.clone(),
    };
    // The run-control subscriber (workbench backend P2-3b) and the status
    // reporter (P2-4). Same enablement as the poller and the promotion tail.
    if let (Some(tenant), Some(source)) = (config.tenant.clone(), tokens.clone()) {
        tokio::spawn(control_tail_loop(
            state.clone(),
            config.gateway_url.clone(),
            tenant.clone(),
            source.clone(),
            config.poll_interval,
            config.tail_max_age,
            Arc::clone(&wakes.control),
            Arc::clone(&shutdown),
        ));
        tokio::spawn(status_loop(
            state.clone(),
            config.gateway_url.clone(),
            tenant,
            source,
            StatusIdentity {
                runner_id: config.runner_id.clone(),
                version: config.version.clone(),
                harness: config.harness.clone(),
                harness_allow: config.harness_allow.clone(),
            },
            config.status_interval,
            Arc::clone(&shutdown),
        ));
    }
    if let (Some(source), Some(gate)) = (tokens.clone(), gate.as_ref()) {
        tokio::spawn(runtime_loop(
            config.gateway_url.clone(),
            source,
            Arc::clone(gate),
            Registration {
                runner_id: config.runner_id.clone(),
                holder: gate.holder().map(str::to_owned),
                clis: harness_clis.clone(),
                labels: config.labels.clone(),
                max_concurrent: config.max_harness_procs as u64,
                meta: escurel_runner_core::runtime::RuntimeMeta {
                    display_name: config.runner_name.clone(),
                    default_harness: Some(config.harness.clone()),
                    default_thinking: config.thinking,
                    exclusive: config.exclusive,
                    allowed_models: config.model_allow.clone(),
                },
            },
            config.probe_interval,
            Arc::clone(&draining),
        ));
    }
    // They cancel and requeue runs and name tenants, events and pages.
    let control = Router::new()
        .route("/dlq", get(dlq_list))
        .route("/dlq/requeue", post(dlq_requeue))
        .route("/debug/seen", get(debug_seen))
        .route("/debug/ledger", get(debug_ledger))
        .route("/debug/run", get(debug_run))
        .route("/debug/control", get(debug_control))
        .route("/debug/admission", get(debug_admission))
        .route("/debug/ws-state", get(debug_ws_state))
        .route("/debug/cancel", post(debug_cancel))
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            guard_control,
        ));
    let app = Router::new()
        .route("/healthz", get(healthz))
        .route("/readyz", get(readyz))
        .route("/version", get(move || version_handler(version.clone())))
        .route("/metrics", get(metrics_handler))
        .route("/trigger", post(trigger))
        .merge(control)
        .with_state(state)
        .into_make_service_with_connect_info::<std::net::SocketAddr>();

    let listener = tokio::net::TcpListener::bind(config.listen).await?;
    let local_addr = listener.local_addr()?;
    tracing::info!(addr = %local_addr, "escurel-runner listening");

    // Graceful shutdown (#158): on SIGTERM/SIGINT, stop the HTTP server from
    // accepting new connections AND flip the drain flag so the poller stops
    // enqueuing. Then drop the producer-side queue handle so the dispatch loop
    // sees the channel close, lets its current run finish, and signals
    // `drained` — bounded by the configured drain timeout.
    let drain_timeout = config.drain_timeout;
    axum::serve(listener, app)
        .with_graceful_shutdown(wait_for_shutdown(
            Arc::clone(&draining),
            Arc::clone(&shutdown),
        ))
        .await?;

    tracing::info!(
        target: "escurel_runner",
        "shutdown signalled; draining in-flight runs"
    );
    // Closing the producer side lets the dispatch loop's `recv()` return None
    // once its current run completes. The router (and its `AppState` clone of
    // the queue) was dropped when `serve` returned; the poller drops its clone
    // on the drain flag; this drops the last local one.
    drop(queue);
    let drain = tokio::time::timeout(drain_timeout, async {
        drained.notified().await;
        for lane in chat_lanes {
            let _ = lane.await;
        }
    })
    .await;
    match drain {
        Ok(()) => tracing::info!(target: "escurel_runner", "in-flight runs drained cleanly"),
        Err(_) => tracing::warn!(
            target: "escurel_runner",
            timeout_ms = drain_timeout.as_millis() as u64,
            "drain timeout elapsed; exiting (any still-pending run recovers on restart)"
        ),
    }

    tracing::info!("escurel-runner shut down cleanly");
    Ok(())
}

/// Render the Prometheus metrics registry (#158).
async fn metrics_handler(State(state): State<AppState>) -> impl IntoResponse {
    (
        StatusCode::OK,
        [("content-type", "text/plain; version=0.0.4")],
        state.metrics.render_prometheus(),
    )
}

/// Liveness probe. Dependency-free per CLAUDE.md principle 4.
async fn healthz() -> impl IntoResponse {
    (StatusCode::OK, "OK")
}

/// Operational readiness for the Workbench control plane. The status loop
/// proves that the configured credential can actually write a reserved
/// system event; a non-admin static bearer may still read and run jobs while
/// silently losing the plan and progress record needed by Evolve approval.
async fn readyz(State(state): State<AppState>) -> impl IntoResponse {
    use std::sync::atomic::Ordering;
    let (status, reason) = match state.control_plane_write.load(Ordering::Relaxed) {
        _ if state.draining.load(Ordering::Relaxed) => {
            (StatusCode::SERVICE_UNAVAILABLE, "draining")
        }
        2 => {
            let fresh = state
                .control_plane_written_at
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_ref()
                .is_some_and(|at| at.elapsed() <= state.control_plane_max_age);
            if fresh {
                (StatusCode::OK, "ready")
            } else {
                (StatusCode::SERVICE_UNAVAILABLE, "system_event_write_stale")
            }
        }
        0 => (
            StatusCode::SERVICE_UNAVAILABLE,
            "runner_tenant_or_token_missing",
        ),
        3 => (
            StatusCode::SERVICE_UNAVAILABLE,
            "system_event_write_refused",
        ),
        4 => (StatusCode::SERVICE_UNAVAILABLE, "system_event_write_failed"),
        _ => (
            StatusCode::SERVICE_UNAVAILABLE,
            "awaiting_system_event_write",
        ),
    };
    (
        status,
        axum::Json(json!({ "ready": status == StatusCode::OK, "reason": reason })),
    )
}

/// Reports the build version string.
async fn version_handler(version: String) -> impl IntoResponse {
    (StatusCode::OK, version)
}

/// Webhook listener (lifecycle step 2→3). Verifies the optional HMAC
/// signature **over the raw request body bytes** (before any JSON
/// parsing), then parses the gateway's serialized `Event`, normalises it
/// into a `Trigger` (with the authoritative `tenant_id` read from the
/// payload), hands it off (logged for now — the dispatch queue is #148),
/// and returns `202 Accepted` immediately so the gateway's POST never
/// blocks.
///
/// The body is extracted as raw `Bytes` so the signature is verified on
/// exactly what the gateway signed. When no secret is configured (dev),
/// no signature is required.
async fn trigger(State(state): State<AppState>, headers: HeaderMap, body: Bytes) -> StatusCode {
    // 0. Shutdown drain (#158): stop admitting new triggers while draining so
    //    the event stays in the inbox for the next process to re-drive.
    if state.draining.load(std::sync::atomic::Ordering::Relaxed) {
        return StatusCode::SERVICE_UNAVAILABLE;
    }
    // 1. Authenticate the raw body BEFORE parsing it (#147).
    if let Some(secret) = state.webhook_secret.as_deref() {
        let presented = headers
            .get(WEBHOOK_SIGNATURE_HEADER)
            .and_then(|v| v.to_str().ok());
        if !verify_signature(secret, &body, presented) {
            tracing::warn!(
                target: "escurel_runner",
                "POST /trigger rejected: missing or invalid webhook signature"
            );
            return StatusCode::UNAUTHORIZED;
        }
    }

    // 2. Parse the authenticated bytes as the gateway's serialized event.
    let event: Event = match serde_json::from_slice(&body) {
        Ok(event) => event,
        Err(e) => {
            tracing::warn!(
                target: "escurel_runner",
                error = %e,
                "POST /trigger rejected: malformed event body"
            );
            return StatusCode::BAD_REQUEST;
        }
    };

    // 3. The authoritative tenant is THIS runner's own (async-ops Phase 1):
    //    the process is single-tenant by deployment, so the tenant is never
    //    taken from the request body — a party holding the webhook secret must
    //    not be able to drive another tenant's runs through this runner. The
    //    body's `tenant_id` is only cross-checked: if present and disagreeing
    //    with the runner's tenant, the delivery was mis-routed → reject.
    let body_tenant = serde_json::from_slice::<serde_json::Value>(&body)
        .ok()
        .and_then(|v| {
            v.get("tenant_id")
                .and_then(|t| t.as_str())
                .map(str::to_owned)
        });
    let tenant = match resolve_trigger_tenant(state.tenant.as_deref(), body_tenant.as_deref()) {
        Ok(tenant) => tenant,
        Err(claimed) => {
            tracing::warn!(
                target: "escurel_runner",
                own_tenant = ?state.tenant,
                claimed_tenant = %claimed,
                "POST /trigger rejected: body tenant_id does not match this runner's tenant"
            );
            return StatusCode::FORBIDDEN;
        }
    };

    // 4. A body without an `event_id` is not an event. The gateway's webhook
    //    also carries `page_write` notifications (`emit_page_event`:
    //    "notification, not work"), which name no event; parsed leniently
    //    they would become a run for the written page's skill that can be
    //    neither claimed nor deduplicated (heron-escurel, 2026-11-18: the
    //    runner's own `runtime` page write dead-lettered a run). Acknowledge
    //    it so the gateway never retries, and take nothing.
    if event.event_id.trim().is_empty() {
        tracing::debug!(
            target: "escurel_runner",
            kind = %event.kind,
            label_skill = %event.label_skill,
            "POST /trigger: a notification without an event_id (page_write); not work, ignored"
        );
        return StatusCode::ACCEPTED;
    }

    let trigger = match state.lineage_trust_subject.as_deref() {
        Some(subj) => Trigger::from_event_gated(&event, tenant, subj),
        None => Trigger::from_event(&event, tenant),
    };
    // Route and claim first (#818), off the request path: the 202 must not
    // wait on the gateway it is answering.
    if let (Some(gate), Some(tokens)) = (state.gate.clone(), state.tokens.clone()) {
        tokio::spawn(async move {
            let Some(client) = connect_now(&state.gateway_url, &tokens).await else {
                return;
            };
            // A webhook trigger was already acknowledged (202). For a lone
            // runner it has no other durable hold, so an undecidable
            // admission (`Retry`: the gateway did not answer, the catalogue
            // is not read yet) keeps it on the ledger, where its run waits
            // for the gateway (#440) instead of being dropped. A fleet
            // member (labels, or exclusive) must not: another runtime may
            // hold the event or be the one it is routed to, and the event is
            // still in the gateway's inbox, so the poller routes and claims
            // it once the gateway answers.
            let admit = gate.admit(&client, &event).await;
            let hold = admit == Admit::Retry && gate.is_lone();
            if admit == Admit::Retry {
                if hold {
                    tracing::warn!(
                        target: "escurel_runner",
                        event_id = %event.event_id,
                        "webhook trigger admitted without a routing/claim answer from the gateway; \
                         held on the ledger until the gateway answers dispatch"
                    );
                } else {
                    tracing::warn!(
                        target: "escurel_runner",
                        event_id = %event.event_id,
                        "webhook trigger not decidable now (no routing/claim answer); left to \
                         the poller, which routes and claims it from the inbox"
                    );
                }
            }
            if admit == Admit::Take || hold {
                gate_and_enqueue(
                    &state.ledger,
                    &state.queue,
                    &state.limits,
                    &state.governor,
                    &state.metrics,
                    &state.inflight,
                    trigger,
                    "webhook",
                );
                state.status_notify.notify_one();
            }
            // Noted only once any enqueue is on the ledger, so a reader that
            // sees the outcome also sees the run it did (or did not) start.
            if admit == Admit::Retry {
                let outcome = if hold {
                    "webhook-held"
                } else {
                    "webhook-skipped"
                };
                gate.note_webhook(&event.event_id, outcome);
            }
        });
        return StatusCode::ACCEPTED;
    }
    // Loop-control gate (lifecycle step 4): the durable ledger is the
    // idempotency authority; the in-memory seen-set is a cheap fast-path in
    // front of it. Either way we acknowledge 202 immediately so the
    // gateway's POST never blocks.
    gate_and_enqueue(
        &state.ledger,
        &state.queue,
        &state.limits,
        &state.governor,
        &state.metrics,
        &state.inflight,
        trigger,
        "webhook",
    );
    state.status_notify.notify_one();
    StatusCode::ACCEPTED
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
fn gate_and_enqueue(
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
fn record_run_terminal(metrics: &Metrics, tenant: &str, status: &str) {
    metrics.inc_runner_run(tenant, status);
}

/// What the last attempt's harness reported, for `run-finished`.
#[derive(Debug, Default, Clone)]
struct AttemptSink {
    summary: String,
    /// The last attempt's user-facing answer, for a chat run's reply.
    reply: Option<String>,
    tool_calls: u32,
    autonomy: Option<&'static str>,
    /// The last attempt's harness error, for `run-finished`'s reason.
    last_error: Option<String>,
    /// Token usage summed over every attempt that reported one (P3-4).
    usage: Option<Usage>,
    /// Every attempt's transcript records, in order (#822).
    transcript: Vec<escurel_runner_core::TranscriptRecord>,
    /// The last attempt's run-bound token (when the gateway or runner minted
    /// one), held redacted in `SecretString` so `store_transcript` can prefer
    /// the run's own bearer before falling back to the runner's own client.
    run_token: Option<SecretString>,
}

impl AttemptSink {
    /// Fold one attempt's usage in; `None` leaves the sum untouched.
    fn add_usage(&mut self, usage: Option<&Usage>) {
        if let Some(u) = usage {
            self.usage.get_or_insert_with(Usage::default).accumulate(u);
        }
    }
}

/// [`escurel_runner_core::resolve_run_agent`], retried with the run's backoff up to its attempts
/// cap. `Err` names why the pages stayed unreadable.
async fn resolve_run_agent_retrying(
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
async fn store_transcript(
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

/// Log + count a refused run lifecycle event. The projection is
/// best-effort by contract: the ledger decided, the event only describes.
fn record_run_event(metrics: &Metrics, kind: &str, result: Result<(), escurel_client::Error>) {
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

/// Resolve the authoritative tenant for an inbound `POST /trigger` (async-ops
/// Phase 1). The runner is single-tenant by deployment, so its own configured
/// tenant is authoritative and the request body can never *name* a tenant — it
/// may only match. Returns the tenant to use, or `Err(claimed)` (the offending
/// body value) when the body names a different tenant than this runner serves.
///
/// - runner tenant set, body absent or equal → the runner's tenant;
/// - runner tenant set, body differs → `Err` (mis-routed / forged delivery);
/// - no runner tenant (dev/legacy) → the body value, or empty.
fn resolve_trigger_tenant(own: Option<&str>, body_tenant: Option<&str>) -> Result<String, String> {
    match own {
        Some(own) => match body_tenant {
            Some(claimed) if claimed != own => Err(claimed.to_owned()),
            _ => Ok(own.to_owned()),
        },
        None => Ok(body_tenant.unwrap_or_default().to_owned()),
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
async fn drive_workflow_or_deadletter(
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

/// Process-wide pooled client map keyed by `(endpoint/origin, ESCUREL_CONFIG)`.
type PooledClientMap<T> = std::sync::Mutex<std::collections::HashMap<(String, Option<String>), T>>;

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
async fn deliver_terminal(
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

/// Who may use `/dlq*` and `/debug/*`: a client on this host, or one that holds
/// the webhook secret. The runner listens on every interface by default, and
/// without this anyone who reaches the port could cancel its runs.
async fn guard_control(
    State(state): State<AppState>,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    let peer = request
        .extensions()
        .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
        .map(|c| c.0.ip());
    if peer.is_some_and(is_local_peer) {
        return next.run(request).await;
    }
    let path = request.uri().path().to_owned();
    let Some(secret) = state.webhook_secret.as_deref() else {
        tracing::warn!(target: "escurel_runner", %path, "refused: not a loopback client");
        return (
            StatusCode::FORBIDDEN,
            "only loopback clients may use this endpoint (or signed requests, with \
             ESCUREL_WEBHOOK_SECRET set)\n",
        )
            .into_response();
    };
    let (parts, body) = request.into_parts();
    let Ok(body) = axum::body::to_bytes(body, CONTROL_BODY_MAX_BYTES).await else {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    };
    // A request with no body signs what it asks for, so one signature is not
    // good for every read.
    let signed = if body.is_empty() {
        parts
            .uri
            .path_and_query()
            .map_or("", |p| p.as_str())
            .as_bytes()
    } else {
        &body[..]
    };
    let presented = parts
        .headers
        .get(WEBHOOK_SIGNATURE_HEADER)
        .and_then(|v| v.to_str().ok());
    if !verify_signature(secret, signed, presented) {
        tracing::warn!(target: "escurel_runner", %path, "refused: missing or invalid signature");
        return StatusCode::UNAUTHORIZED.into_response();
    }
    next.run(axum::extract::Request::from_parts(parts, body.into()))
        .await
}

/// The largest body a signed control request may carry: a few ids.
const CONTROL_BODY_MAX_BYTES: usize = 64 * 1024;

fn is_local_peer(peer: std::net::IpAddr) -> bool {
    // An IPv6 listener reports an IPv4 client as `::ffff:127.0.0.1`.
    peer.to_canonical().is_loopback()
}

/// Operator DLQ list (#158): every dead-lettered run with its reason +
/// originating event/instance. An ops/debug surface (like `/debug/*`), not
/// part of the gateway-facing contract.
async fn dlq_list(State(state): State<AppState>) -> impl IntoResponse {
    match state.ledger.list_dead_letters() {
        Ok(rows) => {
            let entries: Vec<_> = rows
                .into_iter()
                .map(|r| {
                    serde_json::json!({
                        "run_id": r.run_id,
                        "tenant": r.tenant,
                        "event_id": r.event_id,
                        "instance_page_id": r.instance_page_id,
                        "produced_instance_page_id": r.produced_instance_page_id,
                        "reason": r.reason,
                    })
                })
                .collect();
            (
                StatusCode::OK,
                axum::Json(serde_json::json!({ "dead_letters": entries })),
            )
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            axum::Json(serde_json::json!({ "error": e.to_string() })),
        ),
    }
}

/// Operator DLQ requeue (#158): body `{ "run_id": "..." }` or `{ "tenant":
/// "...", "event_id": "..." }`. Clears the dead-letter terminal block so the
/// originating (still-inbox) event can be re-driven, and re-enqueues a fresh
/// trigger so the runner picks it up immediately (the poller would too).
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
/// What a requeue (or a `retry` control) did with the run it re-drove.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Requeued {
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

async fn enqueue_requeued(state: &AppState, tenant: &str, event_id: &str) -> Requeued {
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

async fn dlq_requeue(
    State(state): State<AppState>,
    axum::Json(body): axum::Json<serde_json::Value>,
) -> impl IntoResponse {
    let requeued = if let Some(run_id) = body.get("run_id").and_then(|v| v.as_str()) {
        state.ledger.requeue_dead_letter(run_id)
    } else if let (Some(tenant), Some(event_id)) = (
        body.get("tenant").and_then(|v| v.as_str()),
        body.get("event_id").and_then(|v| v.as_str()),
    ) {
        state
            .ledger
            .requeue_dead_letter_by_event(tenant, event_id)
            .map(|_| (tenant.to_owned(), event_id.to_owned()))
    } else {
        return (
            StatusCode::BAD_REQUEST,
            axum::Json(serde_json::json!({
                "error": "provide run_id, or tenant + event_id"
            })),
        );
    };

    match requeued {
        Ok((tenant, event_id)) => {
            let body = match enqueue_requeued(&state, &tenant, &event_id).await {
                Requeued::NotRun(reason) => serde_json::json!({
                    "requeued": false,
                    "reason": reason,
                    "tenant": tenant,
                    "event_id": event_id,
                }),
                Requeued::Queued | Requeued::Parked => serde_json::json!({
                    "requeued": true,
                    "tenant": tenant,
                    "event_id": event_id,
                }),
            };
            (StatusCode::OK, axum::Json(body))
        }
        Err(e) => (
            StatusCode::NOT_FOUND,
            axum::Json(serde_json::json!({ "error": e.to_string() })),
        ),
    }
}

/// Introspection endpoint: the dedup seen-set's `event_id`s as JSON
/// `{"event_ids": [...]}`. A runner ops/observability surface (also the
/// no-mock observable the #148 integration test reads). Read-only; no
/// secrets. Not part of the gateway-facing contract.
async fn debug_seen(State(state): State<AppState>) -> impl IntoResponse {
    let event_ids = state.queue.seen_event_ids();
    axum::Json(serde_json::json!({ "event_ids": event_ids }))
}

/// Introspection endpoint over the **durable run ledger**: per-tenant run
/// counts as JSON `{"total": N, "terminal": M}`. The no-mock #149
/// integration test reads this to assert "exactly one terminal run row"
/// after a doubly-delivered event. Read-only; no secrets. Not part of the
/// gateway-facing contract. The single-tenant runner reports tenant-agnostic
/// totals (`terminal` = all rows that are not `pending`).
async fn debug_ledger(State(state): State<AppState>) -> impl IntoResponse {
    let counts = state.ledger.count_all_statuses().unwrap_or_default();
    let total = counts.total;
    let terminal = total.saturating_sub(counts.pending);
    // `succeeded` = runs recorded `processed` (the confirmed-effect terminal
    // status #155 records). The #155 integration test reads this to assert a
    // run converged to success after the transient failure cleared.
    let succeeded = counts.processed;
    let failed = counts.failed;
    // `dead_letter` = runs blocked by a loop control (#157). The no-mock
    // integration test reads this to assert the cascade was stopped.
    let dead_letter = counts.dead_letter;
    let cancelled = counts.cancelled;
    let planned = counts.planned;
    axum::Json(serde_json::json!({
        "total": total,
        "terminal": terminal,
        "cancelled": cancelled,
        "planned": planned,
        "succeeded": succeeded,
        "failed": failed,
        "dead_letter": dead_letter,
    }))
}

/// Introspection endpoint over a single ledger run row, keyed by
/// `?tenant=<t>&event_id=<e>`. Returns the run's terminal status plus the
/// produced instance + its confirmed version (the #155 read-back result), so
/// the no-mock integration test can assert the run was recorded `succeeded`
/// WITH the produced instance + version straight from the real sqlite ledger.
/// Read-only; no secrets. Not part of the gateway-facing contract.
/// `POST /debug/cancel {run_id} | {tenant, event_id}, reason?` — stop a live
/// run (workbench backend P2-3a). 200 `{run_id, cancelled: true}` when the
/// run was live and is now being stopped; 404 when no such run is live
/// (unknown, or already at a terminal — the ledger's answer stands). The
/// `escurel:run-control` subscriber (P2-3b) goes through the same registry.
async fn debug_cancel(
    State(state): State<AppState>,
    axum::Json(body): axum::Json<serde_json::Value>,
) -> impl IntoResponse {
    let reason = body
        .get("reason")
        .and_then(|v| v.as_str())
        .filter(|r| !r.is_empty());
    let run_id = if let Some(run_id) = body.get("run_id").and_then(|v| v.as_str()) {
        Some(run_id.to_owned())
    } else if let (Some(tenant), Some(event_id)) = (
        body.get("tenant").and_then(|v| v.as_str()),
        body.get("event_id").and_then(|v| v.as_str()),
    ) {
        match state.ledger.get_run(tenant, event_id) {
            Ok(Some(rec)) => Some(rec.run_id),
            _ => None,
        }
    } else {
        return (
            StatusCode::BAD_REQUEST,
            axum::Json(serde_json::json!({ "error": "provide run_id, or tenant + event_id" })),
        );
    };
    match run_id {
        Some(run_id) if state.runs.cancel(&run_id, reason) => {
            state.status_notify.notify_one();
            tracing::info!(target: "escurel_runner", run_id = %run_id, reason = ?reason, "run cancel requested");
            (
                StatusCode::OK,
                axum::Json(serde_json::json!({ "run_id": run_id, "cancelled": true })),
            )
        }
        _ => (
            StatusCode::NOT_FOUND,
            axum::Json(serde_json::json!({ "error": "no such live run" })),
        ),
    }
}

/// This runner's decision on one run-control request: `deferred` (a run it
/// does not know), `left_to_holder` (another runner holds the run's claim),
/// `already_answered` (another runner answered first) or `answered:<outcome>`.
async fn debug_control(
    State(state): State<AppState>,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> impl IntoResponse {
    let request = params
        .get("request_event_id")
        .map(String::as_str)
        .unwrap_or("");
    match state.control_decisions.get(request) {
        Some(decision) => (
            StatusCode::OK,
            axum::Json(serde_json::json!({ "request_event_id": request, "decision": decision })),
        ),
        None => (
            StatusCode::NOT_FOUND,
            axum::Json(serde_json::json!({ "error": "no decision for that request" })),
        ),
    }
}

/// This runner's last admission decision on an inbox event (#818): `take`,
/// `unroutable`, `elsewhere`, `done`, `retry`, `refused`, or what the webhook
/// path did with an undecidable one (`webhook-held` / `webhook-skipped`). The
/// webhook's outcome is also reported on its own (`webhook`), since the
/// poller's next tick replaces `decision`. A test's positive "this runner had
/// its chance" signal.
async fn debug_admission(
    State(state): State<AppState>,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> impl IntoResponse {
    let event_id = params.get("event_id").map(String::as_str).unwrap_or("");
    match state.gate.as_ref().and_then(|g| g.decision(event_id)) {
        Some((decision, webhook)) => (
            StatusCode::OK,
            axum::Json(serde_json::json!({
                "event_id": event_id, "decision": decision, "webhook": webhook,
            })),
        ),
        None => (
            StatusCode::NOT_FOUND,
            axum::Json(serde_json::json!({ "error": "no decision for that event" })),
        ),
    }
}

/// Introspection endpoint over the push-first WebSocket wake subscriber and
/// its three push-driven loops (`poll_loop`, `promotion_tail_loop`,
/// `control_tail_loop`). Read-only; no secrets. Loopback/signed-only like the
/// other `/debug/*` endpoints.
async fn debug_ws_state(State(state): State<AppState>) -> impl IntoResponse {
    let snap = state.wakes.snapshot();
    axum::Json(serde_json::json!({
        "subscribed": snap.subscribed,
        "ack_count": snap.ack_count,
        "frames_received": snap.frames_received,
        "quiesced": snap.quiesced(),
        "inbox": {
            "requested": snap.inbox_requested,
            "completed": snap.inbox_completed,
        },
        "review": {
            "requested": snap.review_requested,
            "completed": snap.review_completed,
        },
        "control": {
            "requested": snap.control_requested,
            "completed": snap.control_completed,
        },
    }))
}

async fn debug_run(
    State(state): State<AppState>,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> impl IntoResponse {
    let tenant = params.get("tenant").map(String::as_str).unwrap_or("");
    let event_id = params.get("event_id").map(String::as_str).unwrap_or("");
    match state.ledger.get_run(tenant, event_id) {
        Ok(Some(rec)) => (
            StatusCode::OK,
            axum::Json(serde_json::json!({
                "run_id": rec.run_id,
                "tenant": rec.tenant,
                "event_id": rec.event_id,
                "status": rec.status.as_str(),
                "instance_page_id": rec.produced_instance_page_id,
                "produced_version": rec.produced_version,
                // The loop-control dead-letter reason (#157), when dead-lettered.
                "reason": rec.reason,
            })),
        ),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            axum::Json(serde_json::json!({ "error": "run not found" })),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            axum::Json(serde_json::json!({ "error": e.to_string() })),
        ),
    }
}

/// Resolve the absolute path of the `escurel-echo-harness` sibling binary.
/// Deployments ship both binaries side by side, so it lives next to the
/// running `escurel-runner`; fall back to a bare name (`PATH` lookup) if the
/// current-exe directory can't be determined.
fn echo_harness_path() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("escurel-echo-harness")))
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| "escurel-echo-harness".to_owned())
}

/// An OpenAI-compatible preset that cannot run is a refusal to START, not a
/// run that dead-letters later: checked at boot — before the gateway is
/// needed — for the configured harness and for every preset a manual start or
/// a skill may ask for, so a missing key file shows at deploy time rather
/// than on the first request that needs it.
fn refuse_misconfigured_presets(config: &RunnerConfig) {
    for name in std::iter::once(&config.harness).chain(&config.harness_allow) {
        if let Some(preset) = OpenAiPreset::from_name(name)
            && let Err(error) = build_openai(config, preset)
        {
            tracing::error!(
                target: "escurel_runner",
                harness = %name,
                %error,
                "the OpenAI-compatible harness is misconfigured; refusing to start rather than \
                 falling back to the echo harness, which would write stand-in content into a \
                 real corpus"
            );
            // Also to stderr, synchronously: the JSON log writer is buffered,
            // and `exit` does not wait for it — the reason must not be lost.
            eprintln!("escurel-runner: harness {name} is misconfigured: {error}");
            std::process::exit(2);
        }
    }
}

/// Build the configured harness adapter. `echo` is the deterministic real
/// harness (#151); `claude` drives the real Claude Code CLI (#152); `codex`
/// drives the real Codex CLI (#153); `agy` drives the Antigravity CLI for
/// `autonomy: auto` runs; `gemini` drives Gemini over HTTP in process — the
/// one a container can run. An unknown selector REFUSES TO START rather than
/// falling back to `echo`: a typo'd `ESCUREL_RUNNER_HARNESS` that quietly became
/// `echo` would dispatch — writing echo's deterministic stand-in text into the
/// tenant's knowledge base and marking real events processed. Refusing to boot
/// is the recoverable failure (the same posture the `gemini` arm takes for a
/// missing key).
fn build_harness(config: &RunnerConfig) -> Arc<dyn Harness> {
    match build_harness_named(config, &config.harness) {
        Some(h) => h,
        None => {
            tracing::error!(
                target: "escurel_runner",
                selector = %config.harness,
                "unknown ESCUREL_RUNNER_HARNESS; refusing to start rather than falling back to \
                 the echo harness, which would write stand-in content into a real corpus"
            );
            std::process::exit(2);
        }
    }
}

/// The harness a workflow step declared, or the runner's own when it declared
/// none — the `harness:` key parsed at plan and phase level since the workflow
/// spec landed and, until now, propagated by nobody.
///
/// **An unbuildable declared harness FAILS CLOSED — it does not fall back to
/// the default.** A plan naming a harness this runner cannot build
/// (`build_harness_named` → `None`, e.g. `delegate` on a runner without it) must
/// NOT silently run the default: the default is a DIFFERENT harness, and running
/// `echo`/`gemini` for a step that asked for `delegate` would write a fabricated
/// stand-in result into a real corpus and mark the event processed. Instead the
/// step gets a [`RefusingHarness`] whose refusal maps to a PERMANENT reconcile
/// failure, so it dead-letters with a reason naming the harness the deployment
/// lacks — the operator fixes the selector, not the retry budget (the same
/// posture the `gemini` arm takes when its key is missing). A blank declaration,
/// or one equal to the runner's own harness, still resolves to the default.
fn resolve_harness(
    config: &RunnerConfig,
    default: &Arc<dyn Harness>,
    trigger: &Trigger,
    skill_harness: Option<&str>,
) -> Arc<dyn Harness> {
    let declared = trigger
        .workflow
        .as_ref()
        .map(|wf| wf.harness.as_str())
        .filter(|h| !h.is_empty());
    if let Some(name) = declared {
        if name == default.name() {
            return Arc::clone(default);
        }
        return match build_harness_named(config, name) {
            Some(h) => h,
            None => {
                tracing::error!(
                    target: "escurel_runner",
                    event_id = %trigger.event_id,
                    declared = %name,
                    "the workflow declares a harness this runner cannot build; failing the step \
                     closed rather than running the default harness, which would fabricate a result"
                );
                Arc::new(RefusingHarness::new(name))
            }
        };
    }
    // A manual start's ask (workbench backend P2-5), honoured only within
    // the allow-list: a name outside it fails the run closed — running the
    // default in its place would do something the requester did not ask.
    // Priority: a workflow step's declaration, then the manual ask, then
    // the agent/skill page's own `harness:` (P2-7) — the last two within the
    // allow-list.
    let manual = trigger
        .manual
        .as_ref()
        .and_then(|m| m.harness.as_deref())
        .filter(|h| !h.is_empty())
        .or(skill_harness.filter(|h| !h.is_empty()));
    if let Some(name) = manual {
        if !config.harness_allow.iter().any(|a| a == name) {
            tracing::warn!(
                target: "escurel_runner",
                event_id = %trigger.event_id,
                asked = %name,
                allow = ?config.harness_allow,
                "manual start asks for a harness outside ESCUREL_RUNNER_HARNESS_ALLOW; refusing"
            );
            return Arc::new(RefusingHarness::not_allowed(name));
        }
        if name == default.name() {
            return Arc::clone(default);
        }
        return match build_harness_named(config, name) {
            Some(h) => h,
            None => Arc::new(RefusingHarness::new(name)),
        };
    }
    Arc::clone(default)
}

/// The model the runner itself configures for harness `name` — what a skill
/// may name without an allow-list entry; `None` for a harness without one.
fn configured_model(config: &RunnerConfig, name: &str) -> Option<String> {
    match name {
        "claude" => config.claude_model.clone(),
        "codex" => config.codex_model.clone(),
        "agy" => config.agy_model.clone(),
        "muse" => config.muse_model.clone(),
        "gemini" => Some(
            config
                .gemini_model
                .clone()
                .unwrap_or_else(|| escurel_runner_harness::GEMINI_DEFAULT_MODEL.to_owned()),
        ),
        // The only model `build_harness_named` lets the Vertex arm run.
        "gemini-vertex" => Some("gemini-3.5-flash".to_owned()),
        n => OpenAiPreset::from_name(n).and_then(|p| {
            openai_settings(config, p)
                .model
                .clone()
                .or_else(|| p.default_model().map(str::to_owned))
        }),
    }
}

/// An in-process HTTP harness that meters the model against a token budget.
/// A failed or abandoned attempt of one leaves the provider's usage unknown,
/// so it is not retried: a retry could overrun the run's budget.
fn meters_model(name: &str) -> bool {
    matches!(name, "gemini" | "gemini-vertex") || OpenAiPreset::from_name(name).is_some()
}

/// The settings block of an OpenAI-compatible preset.
fn openai_settings(
    config: &RunnerConfig,
    preset: OpenAiPreset,
) -> &escurel_runner_core::OpenAiProviderConfig {
    match preset {
        OpenAiPreset::Alibaba => &config.alibaba,
        OpenAiPreset::Hetzner => &config.hetzner,
        OpenAiPreset::Generic => &config.openai_compatible,
    }
}

/// The model a LONG run — a workflow step, the runner's multi-step kind —
/// uses on harness `name`, when it differs from the ordinary one: the
/// preset's `…_LONG_MODEL`, else its default long model. `None` for every
/// other harness and when the long model is the ordinary one.
fn long_model(config: &RunnerConfig, name: &str) -> Option<String> {
    let preset = OpenAiPreset::from_name(name)?;
    let long = openai_settings(config, preset)
        .long_model
        .clone()
        .or_else(|| preset.default_long_model().map(str::to_owned))?;
    (Some(&long) != configured_model(config, name).as_ref()).then_some(long)
}

/// Which model a run uses, by priority:
/// `manual.model` > `agent.model` > `skill.model` (all within
/// `ESCUREL_RUNNER_MODEL_ALLOW`), else — for a chat run —
/// `ESCUREL_RUNNER_CHAT_MODEL`, else — for a workflow step — the harness's
/// long model, else the harness's configured one. The last two are the
/// operator's own settings, so they need no allow-list entry.
fn select_model(
    config: &RunnerConfig,
    harness: Arc<dyn Harness>,
    skill_model: Option<&str>,
    trigger: &Trigger,
) -> (Arc<dyn Harness>, Option<String>) {
    let requested_model = trigger
        .manual
        .as_ref()
        .and_then(|m| m.model.as_deref())
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .or_else(|| skill_model.map(str::trim).filter(|m| !m.is_empty()));
    if requested_model.is_none() {
        if let Some(model) = trigger.chat.as_ref().and(config.chat_model.as_deref()) {
            return override_model(config, harness, model);
        }
        if trigger.workflow.is_some()
            && let Some(model) = long_model(config, harness.name())
        {
            return override_model(config, harness, &model);
        }
    }
    apply_skill_model(config, harness, requested_model)
}

/// Build an OpenAI-compatible preset from the runner's configuration: the API
/// key is read from its file HERE, so it is never a config field.
fn build_openai(
    config: &RunnerConfig,
    preset: OpenAiPreset,
) -> Result<OpenAiCompatHarness, escurel_runner_harness::HarnessError> {
    let c = openai_settings(config, preset);
    let key_var = match preset {
        OpenAiPreset::Alibaba => "ESCUREL_RUNNER_ALIBABA_API_KEY_FILE",
        OpenAiPreset::Hetzner => "ESCUREL_RUNNER_HETZNER_API_KEY_FILE",
        OpenAiPreset::Generic => "ESCUREL_RUNNER_OPENAI_API_KEY_FILE",
    };
    let Some(path) = c.api_key_file.as_deref() else {
        return Err(escurel_runner_harness::HarnessError::Unsupported {
            harness: preset.name(),
            reason: format!("{key_var} is not set"),
        });
    };
    let api_key = escurel_runner_harness::read_api_key_file(preset.name(), path)?;
    OpenAiCompatHarness::new(
        preset,
        escurel_runner_harness::ProviderSettings {
            base_url: c.base_url.clone(),
            api_key,
            model: c.model.clone(),
            stream: c.stream,
            tools: c.tools,
            reasoning_effort: c.reasoning_effort.clone(),
            max_turns: config.harness_max_turns,
            max_total_tokens: c.max_total_tokens,
            // The runner's own bound is the one that matters; the adapter's
            // must not cut a long-model workflow step short of it.
            timeout: Some(config.run_timeout.max(config.chat_timeout)),
            request_timeout: config.chat_completions_request_timeout,
            max_retries: config.chat_completions_max_retries,
            retry_backoff: config.chat_completions_retry_backoff,
        },
    )
}

/// Apply a skill page's `model:` to the harness [`resolve_harness`] chose,
/// returning the harness to run and the model it runs (for the run's events).
///
/// The same posture as a skill `harness:`: a model outside
/// `ESCUREL_RUNNER_MODEL_ALLOW` **fails the run closed** — running the
/// runner's own model in its place would quietly change what the skill
/// asked for — and so does a model the chosen harness cannot take. A blank
/// declaration, or one equal to the runner's configured model, needs no
/// entry. The override is a config clone with that harness's model field
/// replaced, so the adapter is built exactly as the runner-wide one is.
fn apply_skill_model(
    config: &RunnerConfig,
    harness: Arc<dyn Harness>,
    skill_model: Option<&str>,
) -> (Arc<dyn Harness>, Option<String>) {
    let name = harness.name().to_owned();
    let configured = configured_model(config, &name);
    let Some(model) = skill_model
        .map(str::trim)
        .filter(|m| !m.is_empty() && Some(*m) != configured.as_deref())
        .filter(|_| name != "refusing")
    else {
        return (harness, configured);
    };
    if !config.allows_model(model) {
        tracing::warn!(
            target: "escurel_runner",
            asked = %model,
            allow = ?config.model_allow,
            "the run asks for a model outside ESCUREL_RUNNER_MODEL_ALLOW; refusing"
        );
        return (Arc::new(RefusingHarness::model_not_allowed(model)), None);
    }
    override_model(config, harness, model)
}

/// Clone `config` with harness `name`'s model slot overridden to `model`.
/// Returns `None` for harnesses without a configurable model slot (`echo`,
/// `delegate`, `gemini-vertex`).
fn config_with_model(config: &RunnerConfig, name: &str, model: &str) -> Option<RunnerConfig> {
    let mut overridden = config.clone();
    let slot = match name {
        "claude" => &mut overridden.claude_model,
        "codex" => &mut overridden.codex_model,
        "agy" => &mut overridden.agy_model,
        "muse" => &mut overridden.muse_model,
        "gemini" => &mut overridden.gemini_model,
        "alibaba" => &mut overridden.alibaba.model,
        "hetzner" => &mut overridden.hetzner.model,
        "openai-compatible" => &mut overridden.openai_compatible.model,
        _ => return None,
    };
    *slot = Some(model.to_owned());
    Some(overridden)
}

/// Rebuild `harness` with `model` in its model slot. A harness with no slot
/// (echo, gemini-vertex) cannot honour it and fails the run closed.
fn override_model(
    config: &RunnerConfig,
    harness: Arc<dyn Harness>,
    model: &str,
) -> (Arc<dyn Harness>, Option<String>) {
    let name = harness.name().to_owned();
    let configured = configured_model(config, &name);
    if name == "refusing" || configured.as_deref() == Some(model) {
        return (harness, configured);
    }
    let Some(overridden) = config_with_model(config, &name, model) else {
        return (
            Arc::new(RefusingHarness::model_unsupported(&name, model)),
            None,
        );
    };
    if let Some(preset) = OpenAiPreset::from_name(&name) {
        // Rebuilt (the key file is re-read, so a rotated key is picked up);
        // a failure is reported as what it is, not as an unsupported model.
        return match build_openai(&overridden, preset) {
            Ok(h) => (Arc::new(h), Some(model.to_owned())),
            Err(error) => (
                Arc::new(RefusingHarness::unbuildable(&name, error.to_string())),
                None,
            ),
        };
    }
    match build_harness_named(&overridden, &name) {
        Some(h) => (h, Some(model.to_owned())),
        None => (
            Arc::new(RefusingHarness::model_unsupported(&name, model)),
            None,
        ),
    }
}

/// Resolve the explicit thinking override by strict precedence:
/// `provenance.manual.thinking` > `agent.thinking` > `skill.thinking`.
fn resolve_explicit_thinking(
    trigger: &Trigger,
    agent_thinking: Option<escurel_types::runtime::ThinkingLevel>,
    skill_thinking: Option<escurel_types::runtime::ThinkingLevel>,
) -> Option<escurel_types::runtime::ThinkingLevel> {
    trigger
        .manual
        .as_ref()
        .and_then(|m| m.thinking)
        .or(agent_thinking)
        .or(skill_thinking)
}

/// Apply canonical thinking effort to the chosen `(harness, step_model)`:
/// `explicit_thinking` (`manual > agent > skill`) > `ESCUREL_RUNNER_THINKING`
/// (thinking-capable harnesses/models only, when `apply_runner_default` is true)
/// > CLI default.
///
/// Non-thinking harnesses (`echo`, `muse`, `delegate`) ignore the runner
/// default and fail closed via [`RefusingHarness::thinking_unsupported`] when
/// an explicit override is requested.
fn select_thinking(
    config: &RunnerConfig,
    harness: Arc<dyn Harness>,
    step_model: Option<&str>,
    explicit_thinking: Option<escurel_types::runtime::ThinkingLevel>,
    apply_runner_default: bool,
) -> (
    Arc<dyn Harness>,
    Option<escurel_types::runtime::ThinkingLevel>,
) {
    let name = harness.name().to_owned();
    if name == "refusing" {
        return (harness, None);
    }
    let supported = !escurel_types::runtime::harness_thinking_levels(&name).is_empty();
    if !supported {
        if let Some(level) = explicit_thinking {
            tracing::warn!(
                target: "escurel_runner",
                harness = %name,
                thinking = %level,
                "explicit thinking override requested on harness without thinking support; refusing"
            );
            return (
                Arc::new(RefusingHarness::thinking_unsupported(&name, level)),
                None,
            );
        }
        return (harness, None);
    }
    let resolved = if let Some(level) = explicit_thinking {
        Some(level)
    } else if apply_runner_default {
        if matches!(name.as_str(), "gemini" | "gemini-vertex")
            && step_model.is_some_and(|m| !GeminiHarness::model_supports_thinking(m))
        {
            None
        } else {
            config.thinking
        }
    } else {
        None
    };
    let Some(level) = resolved else {
        return (harness, None);
    };
    let effective_config = match step_model {
        Some(model) if configured_model(config, &name).as_deref() != Some(model) => {
            match config_with_model(config, &name, model) {
                Some(overridden) => std::borrow::Cow::Owned(overridden),
                None => std::borrow::Cow::Borrowed(config),
            }
        }
        _ => std::borrow::Cow::Borrowed(config),
    };
    if let Some(preset) = OpenAiPreset::from_name(&name) {
        return match build_openai(&effective_config, preset) {
            Ok(h) => (Arc::new(h.with_thinking(Some(level))), Some(level)),
            Err(error) => (
                Arc::new(RefusingHarness::unbuildable(&name, error.to_string())),
                None,
            ),
        };
    }
    match build_harness_named_with_thinking(&effective_config, &name, Some(level)) {
        Some(h) => (h, Some(level)),
        None => (
            Arc::new(RefusingHarness::thinking_unsupported(&name, level)),
            None,
        ),
    }
}

/// Build one adapter by name, or `None` when the name is unknown.
fn build_harness_named(config: &RunnerConfig, name: &str) -> Option<Arc<dyn Harness>> {
    build_harness_named_with_thinking(config, name, None)
}

/// Build one adapter by name with an optional canonical thinking override.
fn build_harness_named_with_thinking(
    config: &RunnerConfig,
    name: &str,
    thinking: Option<escurel_types::runtime::ThinkingLevel>,
) -> Option<Arc<dyn Harness>> {
    let built: Arc<dyn Harness> = match name {
        "echo" => Arc::new(EchoHarness::new(echo_harness_path())),
        // The A2A delegate harness (async-ops Phase 4 slice 3c): stateless —
        // the agent endpoint + capability + per-requester delegation token ride
        // on the TaskContext the packager builds. A delegate step with no
        // delegation params (unconfigured deploy / static-bearer runner) fails
        // closed at the harness, never delegating with the runner's identity.
        n if n == escurel_runner_core::DELEGATE_HARNESS => Arc::new(DelegateHarness::new()),
        "claude" => Arc::new(
            ClaudeHarness::new(config.claude_bin.clone())
                .with_model(config.claude_model.clone())
                .with_thinking(thinking),
        ),
        "codex" => Arc::new(
            CodexHarness::new(config.codex_bin.clone())
                .with_model(config.codex_model.clone())
                .with_thinking(thinking),
        ),
        // A CLI harness for a HOST with agy installed and logged in — not for
        // the cluster, which has neither. It runs `autonomy: auto` skills
        // only: see `AgyHarness`, which refuses a narrowed surface rather
        // than pretending to enforce one.
        "agy" => Arc::new(
            AgyHarness::new(config.agy_bin.clone())
                .with_model(config.agy_model.clone())
                .with_thinking(thinking)
                .with_home(config.agy_home.clone()),
        ),
        // Muse Code, on a HOST with `muse` installed and logged in. Like
        // `agy` it runs `autonomy: auto` skills only: `muse exec` has no MCP
        // tool allow-list, so `MuseHarness` refuses a narrowed surface rather
        // than pretending to enforce one. Buildable since Muse 1.1.1 became
        // an MCP client (#451 recorded the 1.0.1 negative).
        "muse" => Arc::new(
            MuseHarness::new(config.muse_bin.clone())
                .with_model(config.muse_model.clone())
                .with_real_config_home(
                    config
                        .muse_config_home
                        .clone()
                        .map(std::path::PathBuf::from)
                        .or_else(|| {
                            std::env::var_os("XDG_CONFIG_HOME")
                                .map(std::path::PathBuf::from)
                                .or_else(|| {
                                    std::env::var_os("HOME")
                                        .map(|h| std::path::PathBuf::from(h).join(".config"))
                                })
                        }),
                ),
        ),
        // The one harness a container can run: HTTP to the model, no CLI, no
        // node runtime, no interactive login.
        "gemini" => match config.gemini_api_key.clone() {
            Some(key) => {
                let mut h = GeminiHarness::new(key)
                    .with_model(config.gemini_model.clone())
                    .with_thinking(thinking)
                    .with_base_url(config.gemini_base_url.clone());
                if let Some(turns) = config.harness_max_turns {
                    h = h.with_max_turns(turns);
                }
                if let Some(tokens) = config.gemini_max_total_tokens {
                    h = h.with_max_total_tokens(tokens);
                }
                Arc::new(h)
            }
            // Deliberately NOT the echo fallback below. A misconfigured
            // `gemini` selector that quietly became `echo` would keep
            // dispatching — writing echo's deterministic stand-in text into
            // the tenant's knowledge base and marking real events processed.
            // Refusing to start is the recoverable failure.
            None => {
                tracing::error!(
                    target: "escurel_runner",
                    "ESCUREL_RUNNER_HARNESS=gemini needs ESCUREL_GEMINI_API_KEY; refusing to \
                     start rather than falling back to the echo harness, which would write \
                     stand-in content into a real corpus"
                );
                std::process::exit(2);
            }
        },
        "gemini-vertex" => {
            let (Some(project), Some(location)) = (
                config.gemini_vertex_project.as_deref(),
                config.gemini_vertex_location.as_deref(),
            ) else {
                tracing::error!(target: "escurel_runner", "gemini-vertex needs GOOGLE_CLOUD_PROJECT and a model location");
                std::process::exit(2);
            };
            let mut h = match GeminiHarness::vertex(project, location) {
                Ok(h) => h,
                Err(error) => {
                    tracing::error!(target: "escurel_runner", %error, "invalid Vertex configuration");
                    std::process::exit(2);
                }
            };
            if config
                .gemini_model
                .as_deref()
                .is_some_and(|model| model != "gemini-3.5-flash")
            {
                tracing::error!(target: "escurel_runner", "gemini-vertex requires gemini-3.5-flash");
                std::process::exit(2);
            }
            if !cfg!(feature = "vertex-test-endpoints")
                && (config.gemini_base_url.is_some() || config.gemini_metadata_url.is_some())
            {
                tracing::error!(target: "escurel_runner", "Vertex endpoint overrides require vertex-test-endpoints");
                std::process::exit(2);
            }
            for override_url in [
                config.gemini_base_url.as_deref(),
                config.gemini_metadata_url.as_deref(),
            ]
            .into_iter()
            .flatten()
            {
                let loopback = reqwest::Url::parse(override_url).ok().is_some_and(|url| {
                    url.scheme() == "http"
                        && matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "::1"))
                });
                if !loopback {
                    tracing::error!(target: "escurel_runner", "Vertex endpoint overrides require local HTTP");
                    std::process::exit(2);
                }
            }
            h = h
                .with_thinking(thinking)
                .with_base_url(config.gemini_base_url.clone());
            if let Some(url) = config.gemini_metadata_url.clone() {
                h = h.with_metadata_url(url);
            }
            if let Some(turns) = config.harness_max_turns {
                h = h.with_max_turns(turns);
            }
            if let Some(tokens) = config.gemini_max_total_tokens {
                h = h.with_max_total_tokens(tokens);
            }
            Arc::new(h)
        }
        // A misconfigured preset was refused at boot (`build_harness`); one
        // that still fails here — a model override, a key file gone since —
        // is `None`, which fails the run closed rather than running another.
        n => match OpenAiPreset::from_name(n)
            .map(|p| build_openai(config, p).map(|h| h.with_thinking(thinking)))
        {
            Some(Ok(h)) => Arc::new(h),
            Some(Err(error)) => {
                tracing::error!(target: "escurel_runner", harness = %n, %error, "cannot build the OpenAI-compatible harness");
                return None;
            }
            None => return None,
        },
    };
    Some(built)
}

/// Process-wide pooled base gateway clients keyed by `(normalized_url, ESCUREL_CONFIG)`.
///
/// The cached entry holds an empty sentinel token (zero credential stored in
/// the cache) and a single pooled `reqwest::Client` (shared TCP keep-alive pool,
/// TLS roots, and resolved `[network.proxy]`). Every tick/run derives a client
/// carrying its current or minted bearer via [`Client::with_bearer`], avoiding
/// per-tick disk config reloads and `reqwest::Client` pool teardown.
static POOLED_GATEWAY_CLIENTS: std::sync::OnceLock<PooledClientMap<Client>> =
    std::sync::OnceLock::new();

async fn pooled_client_with_token(
    gateway_url: &str,
    token: SecretString,
) -> Result<Client, escurel_client::Error> {
    let key = (
        gateway_url.trim_end_matches('/').to_owned(),
        std::env::var("ESCUREL_CONFIG").ok(),
    );
    let cache = POOLED_GATEWAY_CLIENTS
        .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let cached = cache
        .lock()
        .expect("pooled gateway clients mutex")
        .get(&key)
        .cloned();
    if let Some(base) = cached {
        return base.with_bearer(token);
    }
    let base = Client::connect(gateway_url, SecretString::from(String::new())).await?;
    let client = base.with_bearer(token)?;
    cache
        .lock()
        .expect("pooled gateway clients mutex")
        .insert(key, base);
    Ok(client)
}

/// A gateway client carrying a CURRENT bearer on a pooled HTTP transport.
///
/// Called wherever a loop is about to use its client, not once at boot: a
/// minted token is re-minted before it lapses, and a client holding an
/// expired one fails every call while the process stays healthy. Reusing the
/// pooled base [`Client`] via [`Client::with_bearer`] keeps the TCP keep-alive
/// pool and TLS roots warm with zero disk config reloads per tick.
async fn connect_now(
    gateway_url: &str,
    tokens: &escurel_runner_core::TokenSource,
) -> Option<Client> {
    let token = match tokens.current() {
        Ok(t) => t,
        Err(e) => {
            tracing::error!(target: "escurel_runner", error = %e, "could not mint a gateway bearer");
            return None;
        }
    };
    match pooled_client_with_token(gateway_url, SecretString::from(token)).await {
        Ok(client) => Some(client),
        Err(e) => {
            tracing::error!(target: "escurel_runner", error = %e, "could not build a gateway client");
            None
        }
    }
}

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
async fn dispatch_loop(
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
async fn attempt_run(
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

/// Drain the dispatch queue. A placeholder consumer until the harness
/// dispatcher + reconciler work-items land: it pulls each trigger off and —
/// standing in for the reconciler (lifecycle step 7) — moves the run to a
/// terminal `processed` status in the durable ledger. That terminal row is
/// what makes a later re-delivery of the same event idempotent (#149).
async fn drain_loop(mut consumer: DispatchConsumer, ledger: Arc<Ledger>) {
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

/// The inbox poller (lifecycle step 2 backstop). Every `interval` it calls
/// `list_inbox` on the gateway with a tenant-scoped bearer, normalises each
/// `Event` into a `Trigger`, and enqueues it. Dedup collapses anything a
/// webhook already delivered. Best-effort: a failed poll is logged and the
/// next tick retries — the poller's whole job is to be the self-healing
/// fallback, so it must never panic the process.
#[allow(clippy::too_many_arguments)]
async fn poll_loop(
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
async fn promotion_tail_loop(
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
async fn control_tail_loop(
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

/// Who is reporting, for `escurel:runner-status`.
struct StatusIdentity {
    runner_id: String,
    version: String,
    harness: String,
    /// The harness names a manual start may ask for (`ESCUREL_RUNNER_HARNESS_ALLOW`).
    /// Names only — never paths, commands, env or secrets.
    harness_allow: Vec<String>,
}

/// The runner's health as one JSON body (workbench backend P2-4). Split
/// into the part that means "something changed" (`stable`) and the
/// clock-derived rest, so a change is detected by comparing `stable`.
fn status_snapshot(
    state: &AppState,
    tenant: &str,
    who: &StatusIdentity,
    started: Instant,
) -> (serde_json::Value, serde_json::Value) {
    let counts = state.ledger.count_all_statuses().unwrap_or_default();
    let mut live: Vec<serde_json::Value> = state
        .runs
        .live()
        .into_iter()
        .map(|run_id| {
            let rec = state.ledger.find_run(&run_id).ok().flatten();
            json!({
                "run_id": run_id,
                "event_id": rec.as_ref().map(|r| r.event_id.clone()),
                "instance_page_id": rec.as_ref().and_then(|r| r.instance_page_id.clone()),
            })
        })
        .collect();
    live.sort_by(|a, b| a["run_id"].as_str().cmp(&b["run_id"].as_str()));
    // Names only, sorted, so the workbench can offer exactly the harnesses a
    // manual start may ask for (BACKEND_GAPS PR-10). The allow-list holds no
    // paths, commands, env or secrets — only the selectable names.
    let mut harness_allow = who.harness_allow.clone();
    harness_allow.sort();
    let stable = json!({
        "runner_id": who.runner_id,
        "version": who.version,
        "harness": who.harness,
        "harness_allow": harness_allow,
        "tenant": tenant,
        "live_runs": live,
        "paused_tenants": state.governor.paused_tenants(),
        "runs": {
            "pending": counts.pending,
            "processed": counts.processed,
            "failed": counts.failed,
            "dead_letter": counts.dead_letter,
            "cancelled": counts.cancelled,
            "planned": counts.planned,
            "total": counts.total,
        },
        "throttled": {
            "runs_per_min": state.governor.throttled(escurel_runner_core::ThrottleReason::RunsPerMin),
            "max_concurrent": state.governor.throttled(escurel_runner_core::ThrottleReason::MaxConcurrent),
            "paused": state.governor.throttled(escurel_runner_core::ThrottleReason::Paused),
        },
        "harness_permits_available": state.governor.harness_permits_available(),
        "role": state.credential_role.get(),
        "draining": state.draining.load(std::sync::atomic::Ordering::Relaxed),
    });
    let last = state
        .last_poll_ms
        .load(std::sync::atomic::Ordering::Relaxed);
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let mut body = stable.clone();
    body["uptime_s"] = json!(started.elapsed().as_secs());
    body["last_poll_age_ms"] = if last == 0 {
        serde_json::Value::Null
    } else {
        json!(now_ms.saturating_sub(last))
    };
    (stable, body)
}

/// The status reporter (workbench backend P2-4). Writes this runner's
/// health as ONE overwritten record, `runner-status:<runner_id>`, through the
/// gateway's `report_runner_status` tool: `started` once, `changed` as soon
/// as a state transition notifies `state.status_notify` and the stable part
/// of the snapshot differs, `heartbeat` every `interval` while idle,
/// `stopping` on drain. Sleeps silently between heartbeats so an idle runner
/// executes zero DuckDB queries.
///
/// A gateway that does not know the tool (an image older than it) answers
/// JSON-RPC `-32601`; the runner then logs it once and, for the rest of its
/// life, files the same status as `escurel:runner-status` system events
/// through `capture_event` (the gateway keeps a tenant's newest 50). Either
/// way a successful write is what readiness means. Best-effort: a refused
/// write is retried after a bounded delay.
#[allow(clippy::too_many_arguments)]
async fn status_loop(
    state: AppState,
    gateway_url: String,
    tenant: String,
    tokens: Arc<escurel_runner_core::TokenSource>,
    who: StatusIdentity,
    interval: std::time::Duration,
    shutdown: Arc<Notify>,
) {
    const RETRY_DELAY: std::time::Duration = std::time::Duration::from_millis(500);
    let started = Instant::now();
    let started_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let mut last_change_at = started_at.clone();
    // Cleared for good when the gateway answers `-32601` to `report_runner_status`.
    let mut record_supported = true;
    let mut last_stable: Option<serde_json::Value> = None;
    let mut last_sent = Instant::now();
    let mut last_write_failed = false;

    loop {
        // Register the wake future BEFORE reading `status_snapshot()` so a
        // transition occurring concurrently with the snapshot or HTTP write
        // is never missed.
        let notified = state.status_notify.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();

        let draining = state.draining.load(std::sync::atomic::Ordering::Acquire);
        let (stable, body) = status_snapshot(&state, &tenant, &who, started);
        let title = if draining {
            Some("stopping")
        } else if last_stable.is_none() {
            Some("started")
        } else if last_stable.as_ref() != Some(&stable) {
            Some("changed")
        } else if last_sent.elapsed() >= interval {
            Some("heartbeat")
        } else {
            None
        };

        if let Some(title) = title {
            let Some(client) = connect_now(&gateway_url, &tokens).await else {
                state
                    .control_plane_write
                    .store(4, std::sync::atomic::Ordering::Relaxed);
                last_write_failed = true;
                if draining {
                    return;
                }
                let retry_wait = RETRY_DELAY
                    .min(interval)
                    .max(std::time::Duration::from_millis(50));
                tokio::select! {
                    _ = ws_wake::wait_shutdown(&state.draining, &shutdown) => {}
                    _ = &mut notified => {}
                    _ = tokio::time::sleep(retry_wait) => {}
                }
                continue;
            };
            if title != "heartbeat" {
                last_change_at =
                    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
            }
            let mut written = if record_supported {
                client
                    .report_runner_status(escurel_client::ReportRunnerStatusRequest {
                        runner_id: who.runner_id.clone(),
                        state: title.to_owned(),
                        status_interval_s: interval.as_secs().max(1),
                        started_at: started_at.clone(),
                        last_change_at: last_change_at.clone(),
                        body: body.to_string(),
                    })
                    .await
                    .map(|_| ())
            } else {
                Ok(())
            };
            if matches!(
                &written,
                Err(escurel_client::Error::JsonRpc { code: -32601, .. })
            ) {
                tracing::warn!(
                    target: "escurel_runner",
                    "runner-status: the gateway has no `report_runner_status` (an older image); \
                     falling back to heartbeat events for the rest of this run"
                );
                record_supported = false;
            }
            if !record_supported {
                written = client
                    .capture_event(escurel_client::CaptureEventRequest {
                        source: "escurel-runner".to_owned(),
                        mime: "application/json".to_owned(),
                        label_skill: "escurel:runner-status".to_owned(),
                        title: title.to_owned(),
                        body: body.to_string(),
                        provenance: json!({ "runner_status": { "runner_id": who.runner_id, "tenant": tenant } }),
                        kind: "system".to_owned(),
                        ..Default::default()
                    })
                    .await
                    .map(|_| ());
            }
            match written {
                Ok(_) => {
                    *state
                        .control_plane_written_at
                        .lock()
                        .unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
                    state
                        .control_plane_write
                        .store(2, std::sync::atomic::Ordering::Relaxed);
                    last_stable = Some(stable);
                    last_sent = Instant::now();
                    last_write_failed = false;
                }
                Err(e) => {
                    let refused = matches!(
                        &e,
                        escurel_client::Error::Refused(_)
                            | escurel_client::Error::JsonRpc {
                                code: -32602 | -32001,
                                ..
                            }
                            | escurel_client::Error::Http {
                                status: 401 | 403,
                                ..
                            }
                    );
                    state.control_plane_write.store(
                        if refused { 3 } else { 4 },
                        std::sync::atomic::Ordering::Relaxed,
                    );
                    last_write_failed = true;
                    tracing::warn!(
                        target: "escurel_runner",
                        error = %e,
                        title,
                        "runner-status: system-event write failed (readiness degraded; will retry)"
                    );
                }
            }
            if draining {
                return;
            }
        }

        if state.draining.load(std::sync::atomic::Ordering::Acquire) {
            continue;
        }

        let wait_dur = if last_write_failed {
            RETRY_DELAY
                .min(interval)
                .max(std::time::Duration::from_millis(50))
        } else {
            interval.saturating_sub(last_sent.elapsed())
        };
        tokio::select! {
            _ = ws_wake::wait_shutdown(&state.draining, &shutdown) => {}
            _ = &mut notified => {}
            _ = tokio::time::sleep(wait_dur) => {}
        }
    }
}

/// The schedule loop (#819). Every `tick` it re-reads the skill catalogue
/// and fires each schedule's latest window while it is within `grace` (see
/// [`escurel_runner_core::schedule`] for the no-backfill and budget rules).
/// The gateway stays automation-free: the *runner* owns the decision to act,
/// and the captured trigger re-enters its own dispatch via the inbox.
/// Best-effort and non-panicking, like the poller.
async fn schedule_loop(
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

/// What a runner registers as its `runtime` page (#818).
struct Registration {
    runner_id: String,
    holder: Option<String>,
    /// The harnesses offered, with the CLI `--version` is probed on.
    clis: Vec<escurel_runner_core::runtime::HarnessSpec>,
    labels: Vec<String>,
    max_concurrent: u64,
    meta: escurel_runner_core::runtime::RuntimeMeta,
}

/// Renew the leases this runner holds every third of the lease, on its own
/// ticker (crew C-F2): renewal tied to the inbox loop let a running event's
/// lease lapse whenever a tick ran long, and a second runner then took it.
async fn lease_renewal_loop(
    gateway_url: String,
    tokens: Arc<escurel_runner_core::TokenSource>,
    gate: Arc<RuntimeGate>,
    draining: Arc<std::sync::atomic::AtomicBool>,
) {
    let period = (gate.lease() / 3).max(std::time::Duration::from_millis(200));
    let mut ticker = tokio::time::interval(period);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        ticker.tick().await;
        if draining.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        if let Some(client) = connect_now(&gateway_url, &tokens).await {
            gate.renew_held(&client).await;
        }
    }
}

/// Say at boot, loudly, when this runner's credential cannot claim (crew
/// U-F3; owner decision 2026-11-13): without `escurel:runner` or
/// `escurel:admin` every claim is refused, so the runner takes no inbox work at
/// all. The role it does hold is recorded for the status record (`role`), so
/// the Runtimes view can say which a runner runs as. It is not a reason to
/// refuse to start: the runner keeps serving `/healthz`, so the operator sees
/// this error instead of a crash loop.
async fn claim_preflight(
    gateway_url: String,
    tokens: Arc<escurel_runner_core::TokenSource>,
    role: Arc<std::sync::OnceLock<&'static str>>,
    status_notify: Arc<Notify>,
) {
    let Some(client) = connect_now(&gateway_url, &tokens).await else {
        return;
    };
    match client.whoami().await {
        Ok(me) if me.is_admin => {
            let _ = role.set("admin");
            status_notify.notify_one();
        }
        Ok(me) if me.service.as_deref() == Some("runner") => {
            let _ = role.set("runner");
            status_notify.notify_one();
        }
        Ok(me) => tracing::error!(
            target: "escurel_runner",
            subject = %me.subject,
            "the runner credential needs escurel:runner or escurel:admin to claim events: \
             {CLAIM_CREDENTIAL_FIX}"
        ),
        // A credential the gateway refuses outright cannot claim either: the same error, the same fix.
        Err(e) if escurel_runner_core::runtime::is_identity_refusal(&e) => tracing::error!(
            target: "escurel_runner",
            error = %e,
            "the gateway refused the runner credential's whoami, so it cannot claim events either: \
             {CLAIM_CREDENTIAL_FIX}"
        ),
        // Anything else (a timeout, a 5xx) says nothing about the credential; the claims will tell.
        Err(e) => tracing::warn!(
            target: "escurel_runner",
            error = %e,
            "claim preflight: whoami failed, so whether this runner may claim events is unknown"
        ),
    }
}

/// What an operator does about a runner credential that cannot claim.
const CLAIM_CREDENTIAL_FIX: &str = "this runner takes no inbox work until it has escurel:runner \
    or escurel:admin — give it a runner credential (ESCUREL_RUNNER_TOKEN / \
    ESCUREL_RUNNER_TOKEN_FILE with the escurel:runner role; no signing key needed, the gateway \
    mints its per-run tokens) or an admin one, or make it a minting runner";

/// What the runtime page says about harness `name`. Its inject support is
/// asked of the harness itself, built the way a run builds it, for the CLI
/// harnesses only: building an in-process one (gemini without its key) can
/// end the process, and none of them holds a live session to inject into.
fn harness_spec(config: &RunnerConfig, name: String) -> escurel_runner_core::runtime::HarnessSpec {
    let cli = harness_cli(config, &name);
    let supports_inject =
        cli.is_some() && build_harness_named(config, &name).is_some_and(|h| h.supports_inject());
    let default_model = configured_model(config, &name);
    let thinking_levels = escurel_types::runtime::harness_thinking_levels(&name).to_vec();
    escurel_runner_core::runtime::HarnessSpec {
        name,
        cli,
        supports_inject,
        default_model,
        thinking_levels,
    }
}

/// The CLI a harness runs, for its `--version` probe; `None` for one that
/// runs in process (gemini, the OpenAI-compatible presets, delegate).
fn harness_cli(config: &RunnerConfig, name: &str) -> Option<String> {
    match name {
        "echo" => Some(echo_harness_path()),
        "claude" => Some(config.claude_bin.clone()),
        "codex" => Some(config.codex_bin.clone()),
        "agy" => Some(config.agy_bin.clone()),
        "muse" => Some(config.muse_bin.clone()),
        _ => None,
    }
}

/// The runtime registration (#818): write this runner's `runtime` page on
/// boot, then re-probe the harness CLIs every `interval` and rewrite it only
/// when something a reader sees changed. Liveness is NOT written here: the
/// status record already carries it, and a page version per heartbeat is
/// lake snapshot churn. A runner whose identity may not write the page (it
/// needs `escurel:admin`, not a run token) says so once and keeps working.
async fn runtime_loop(
    gateway_url: String,
    tokens: Arc<escurel_runner_core::TokenSource>,
    gate: Arc<RuntimeGate>,
    reg: Registration,
    interval: std::time::Duration,
    draining: Arc<std::sync::atomic::AtomicBool>,
) {
    use escurel_runner_core::runtime::{probe_harnesses, registration, runtime_page};
    let page_id = escurel_types::runtime::runtime_page_id(&reg.runner_id);
    let mut written: Option<serde_json::Value> = None;
    let mut told = false;
    let mut ticker = tokio::time::interval(interval);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        ticker.tick().await;
        if draining.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let harnesses = probe_harnesses(&reg.clis).await;
        gate.apply_probe(&harnesses);
        let seen = registration(&harnesses, &reg.labels, reg.max_concurrent, &reg.meta);
        if written.as_ref() == Some(&seen) {
            continue;
        }
        let Some(client) = connect_now(&gateway_url, &tokens).await else {
            continue;
        };
        let content = runtime_page(
            &reg.runner_id,
            reg.holder.as_deref(),
            &harnesses,
            &reg.labels,
            reg.max_concurrent,
            &reg.meta,
        );
        match client
            .update_page(escurel_client::UpdatePageRequest {
                page_id: page_id.clone(),
                content,
                ..Default::default()
            })
            .await
        {
            Ok(_) => {
                tracing::info!(target: "escurel_runner", page_id = %page_id, registration = %seen, "runtime registered");
                written = Some(seen);
            }
            Err(e) if !told => {
                told = true;
                tracing::warn!(
                    target: "escurel_runner",
                    page_id = %page_id,
                    error = %e,
                    "could not write this runner's runtime page (it needs the runner's own \
                     escurel:admin identity); routing and claims keep working, retrying quietly"
                );
            }
            Err(e) => {
                tracing::debug!(target: "escurel_runner", error = %e, "runtime page write failed")
            }
        }
    }
}

/// Block until SIGTERM (the orchestrator's graceful-stop signal) or SIGINT
/// (Ctrl-C in a dev shell), then flip the `draining` flag so ingress stops
/// admitting new triggers and the poller releases its queue handle (#158). On
/// non-unix targets, only Ctrl-C.
#[cfg(unix)]
async fn wait_for_shutdown(draining: Arc<std::sync::atomic::AtomicBool>, shutdown: Arc<Notify>) {
    use tokio::signal::unix::{SignalKind, signal};

    let mut sigterm = signal(SignalKind::terminate()).expect("install SIGTERM handler");
    let mut sigint = signal(SignalKind::interrupt()).expect("install SIGINT handler");
    tokio::select! {
        _ = sigterm.recv() => {}
        _ = sigint.recv() => {}
    }
    draining.store(true, std::sync::atomic::Ordering::Release);
    shutdown.notify_waiters();
}

#[cfg(not(unix))]
async fn wait_for_shutdown(draining: Arc<std::sync::atomic::AtomicBool>, shutdown: Arc<Notify>) {
    let _ = tokio::signal::ctrl_c().await;
    draining.store(true, std::sync::atomic::Ordering::Release);
    shutdown.notify_waiters();
}

#[cfg(test)]
mod tests {
    use super::*;
    use escurel_runner_core::{Lineage, OPERATION_STATUS_LABEL, QuotaLimits};

    /// Build the minimal `gate_and_enqueue` dependency set with limits generous
    /// enough that only the reserved-label guard can reject a trigger. The
    /// [`DispatchConsumer`] is returned so the caller keeps it alive — dropping
    /// it closes the queue channel and every `enqueue` then reports not-sent.
    #[allow(clippy::type_complexity)]
    fn gate_deps() -> (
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

    fn trigger_with_label(event_id: &str, label: &str) -> Trigger {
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

    /// The run-kind distinction for the OpenAI-compatible presets: ordinary
    /// runs take `…_MODEL` (qwen3.8-flash on alibaba), a workflow step — the
    /// runner's long, multi-step kind — takes `…_LONG_MODEL` (qwen3.8-max), a
    /// chat run takes `ESCUREL_RUNNER_CHAT_MODEL`, and a skill's own `model:`
    /// beats all of them within the allow-list.
    #[test]
    fn openai_presets_pick_the_model_by_run_kind() {
        let dir = escurel_test_support::private_tempdir().expect("tempdir");
        let key = dir.path().join("key");
        std::fs::write(&key, "sk-test\n").expect("key");
        let key = key.to_str().expect("utf8").to_owned();
        let config = RunnerConfig::from_env_with(|k| match k {
            "ESCUREL_RUNNER_HARNESS" => Some("alibaba".to_owned()),
            "ESCUREL_RUNNER_ALIBABA_API_KEY_FILE" => Some(key.clone()),
            "ESCUREL_RUNNER_HETZNER_API_KEY_FILE" => Some(key.clone()),
            "ESCUREL_RUNNER_CHAT_MODEL" => Some("qwen3.6-flash".to_owned()),
            "ESCUREL_RUNNER_MODEL_ALLOW" => Some("qwen3.7-plus".to_owned()),
            _ => None,
        })
        .expect("config");
        let harness = build_harness_named(&config, "alibaba").expect("alibaba builds");
        assert_eq!(harness.name(), "alibaba");

        let plain = trigger_with_label("01PLAIN", "customer");
        let mut step = trigger_with_label("01STEP", "customer");
        step.workflow = Some(escurel_types::WorkflowProvenance::default());
        let mut chat = trigger_with_label("01CHAT", "customer");
        chat.chat = Some(escurel_runner_core::ChatContext {
            chat_group_id: "g".to_owned(),
            user_msg_id: "m".to_owned(),
            focus: Vec::new(),
            asker: Some("u".to_owned()),
            asker_groups: Vec::new(),
            received_at: std::time::Instant::now(),
        });

        let model = |t: &Trigger, skill: Option<&str>| {
            let (h, m) = select_model(&config, Arc::clone(&harness), skill, t);
            (h.name().to_owned(), m)
        };
        assert_eq!(
            model(&plain, None),
            ("alibaba".into(), Some("qwen3.8-flash".into()))
        );
        assert_eq!(
            model(&step, None),
            ("alibaba".into(), Some("qwen3.8-max".into()))
        );
        assert_eq!(
            model(&chat, None),
            ("alibaba".into(), Some("qwen3.6-flash".into()))
        );
        assert_eq!(
            model(&step, Some("qwen3.7-plus")),
            ("alibaba".into(), Some("qwen3.7-plus".into()))
        );
        // Outside the allow-list a skill's model fails closed.
        assert_eq!(model(&plain, Some("qwen-unknown")).0, "refusing");

        // A preset without a distinct long model runs its ordinary one.
        let hetzner = build_harness_named(&config, "hetzner").expect("hetzner builds");
        let (_, m) = select_model(&config, hetzner, None, &step);
        assert_eq!(m.as_deref(), Some("Qwen3.8-27B"));
        // Gemini has no long model.
        assert_eq!(long_model(&config, "gemini"), None);
    }

    /// Every name `validate` and the runner's allow-list accept (`KNOWN_HARNESSES`) is a harness
    /// this runner can build once configured, and nothing it builds is missing from the list (crew
    /// review PR-1, F17): the two lists used to agree only by convention.
    #[test]
    fn every_known_harness_is_buildable_once_configured() {
        let dir = escurel_test_support::private_tempdir().expect("tempdir");
        let key = dir.path().join("key");
        std::fs::write(&key, "sk-test\n").expect("key");
        let key = key.to_str().expect("utf8").to_owned();
        let config = RunnerConfig::from_env_with(|k| match k {
            "ESCUREL_GEMINI_API_KEY" => Some("g-test".to_owned()),
            "GOOGLE_CLOUD_PROJECT" => Some("p".to_owned()),
            "ESCUREL_RUNNER_ALIBABA_API_KEY_FILE"
            | "ESCUREL_RUNNER_HETZNER_API_KEY_FILE"
            | "ESCUREL_RUNNER_OPENAI_API_KEY_FILE" => Some(key.clone()),
            "ESCUREL_RUNNER_OPENAI_BASE_URL" => Some("http://127.0.0.1:1/v1".to_owned()),
            "ESCUREL_RUNNER_OPENAI_MODEL" => Some("m".to_owned()),
            _ => None,
        })
        .expect("config");
        for name in escurel_types::harness::KNOWN_HARNESSES {
            assert!(
                build_harness_named(&config, name).is_some(),
                "`{name}` is a known harness the runner cannot build"
            );
        }
        for unknown in ["openai", "gpt", ""] {
            assert!(
                !escurel_types::harness::is_known_harness(unknown)
                    && build_harness_named(&config, unknown).is_none(),
                "`{unknown}`"
            );
        }
    }

    /// A preset with no key file cannot be built; the run fails closed.
    #[test]
    fn an_openai_preset_without_a_key_file_is_not_buildable() {
        let config = RunnerConfig::from_env_with(|_| None).expect("config");
        let err = build_openai(&config, OpenAiPreset::Alibaba).expect_err("no key");
        assert!(
            err.to_string()
                .contains("ESCUREL_RUNNER_ALIBABA_API_KEY_FILE is not set"),
            "{err}"
        );
        assert!(build_harness_named(&config, "openai-compatible").is_none());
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

    /// Phase 1 (`/trigger` binding): a single-tenant runner takes its OWN
    /// tenant as authoritative and refuses a body that names a different one, so
    /// a party holding the webhook secret cannot drive another tenant's runs
    /// through this runner. Absent/equal body tenant is accepted; with no
    /// configured tenant the body value passes through (dev/legacy).
    #[test]
    fn trigger_tenant_is_bound_to_the_runner_not_the_body() {
        // Configured runner: own tenant wins; a matching or absent body is fine.
        assert_eq!(
            resolve_trigger_tenant(Some("acme"), Some("acme")).unwrap(),
            "acme"
        );
        assert_eq!(resolve_trigger_tenant(Some("acme"), None).unwrap(), "acme");
        // A body naming a DIFFERENT tenant is rejected (mis-routed / forged).
        assert_eq!(
            resolve_trigger_tenant(Some("acme"), Some("evil")),
            Err("evil".to_owned())
        );
        // Dev/legacy: no configured tenant → body value (or empty) passes.
        assert_eq!(resolve_trigger_tenant(None, Some("acme")).unwrap(), "acme");
        assert_eq!(resolve_trigger_tenant(None, None).unwrap(), "");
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

    #[tokio::test]
    async fn status_loop_executes_zero_idle_ledger_queries_and_wakes_immediately_on_change() {
        use axum::extract::State as AxumState;

        #[derive(Clone)]
        struct MockStatusGw {
            reports: Arc<std::sync::Mutex<Vec<(String, serde_json::Value)>>>,
            notify: Arc<Notify>,
        }

        async fn mcp_handler(
            AxumState(gw): AxumState<MockStatusGw>,
            axum::Json(body): axum::Json<serde_json::Value>,
        ) -> axum::Json<serde_json::Value> {
            let id = body.get("id").cloned().unwrap_or(json!(1));
            let tool = body["params"]["name"].as_str().unwrap_or("");
            if tool == "report_runner_status" {
                let args = &body["params"]["arguments"];
                let state = args["state"].as_str().unwrap_or("").to_owned();
                let parsed: serde_json::Value =
                    serde_json::from_str(args["body"].as_str().unwrap_or("{}"))
                        .unwrap_or(json!({}));
                gw.reports.lock().unwrap().push((state, parsed));
                gw.notify.notify_waiters();
            }
            axum::Json(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "content": [{ "type": "text", "text": "{\"ok\":true}" }]
                }
            }))
        }

        let gw = MockStatusGw {
            reports: Arc::new(std::sync::Mutex::new(Vec::new())),
            notify: Arc::new(Notify::new()),
        };
        let app = Router::new()
            .route("/mcp", post(mcp_handler))
            .with_state(gw.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        let (ledger, queue, limits, governor, metrics, inflight, _consumer) = gate_deps();
        let ledger = Arc::new(ledger);
        let metrics = Arc::new(metrics);
        let status_notify = Arc::new(Notify::new());
        let shutdown = Arc::new(Notify::new());
        let draining = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let state = AppState {
            control_plane_write: Arc::new(std::sync::atomic::AtomicU8::new(1)),
            control_plane_written_at: Arc::new(std::sync::Mutex::new(None)),
            control_plane_max_age: Duration::from_secs(65),
            webhook_secret: None,
            queue,
            ledger: Arc::clone(&ledger),
            limits,
            governor: governor.clone(),
            metrics,
            inflight,
            runs: escurel_runner_core::RunRegistry::new(),
            gateway_url: format!("http://{addr}"),
            tokens: None,
            last_poll_ms: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            draining: Arc::clone(&draining),
            status_notify: Arc::clone(&status_notify),
            tenant: Some(Arc::from("acme")),
            lineage_trust_subject: None,
            gate: None,
            control_decisions: ControlDecisions::default(),
            credential_role: Arc::default(),
            wakes: ws_wake::WakeSignals::new(),
        };
        let tokens = Arc::new(escurel_runner_core::TokenSource::Static(
            "unit-test-token".to_owned(),
        ));
        let who = StatusIdentity {
            runner_id: "runner-idle-test".to_owned(),
            version: "1.0.0".to_owned(),
            harness: "echo".to_owned(),
            harness_allow: vec!["echo".to_owned()],
        };

        let loop_task = tokio::spawn(status_loop(
            state.clone(),
            format!("http://{addr}"),
            "acme".to_owned(),
            tokens,
            who,
            Duration::from_secs(30),
            Arc::clone(&shutdown),
        ));

        // Wait for initial `started` report.
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if !gw.reports.lock().unwrap().is_empty() {
                    break;
                }
                gw.notify.notified().await;
            }
        })
        .await
        .expect("initial status publish timed out");
        assert_eq!(gw.reports.lock().unwrap()[0].0, "started");

        // Let the loop settle and verify ZERO ledger status queries occur over 2s idle.
        tokio::time::sleep(Duration::from_millis(50)).await;
        let queries_after_boot = ledger.status_query_count();
        tokio::time::sleep(Duration::from_secs(2)).await;
        let queries_after_idle = ledger.status_query_count();
        assert_eq!(
            queries_after_idle - queries_after_boot,
            0,
            "idle status_loop must execute 0 ledger queries over 2s window"
        );

        // A real state transition must wake status_loop immediately (< 500ms) and publish `changed`.
        let t0 = Instant::now();
        governor.pause("acme");
        status_notify.notify_one();
        tokio::time::timeout(Duration::from_millis(500), async {
            loop {
                if gw
                    .reports
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|(st, body)| st == "changed" && body["paused_tenants"] == json!(["acme"]))
                {
                    break;
                }
                gw.notify.notified().await;
            }
        })
        .await
        .expect("status_loop did not publish `changed` within 500ms of state transition");
        assert!(t0.elapsed() < Duration::from_millis(500));

        // Draining must wake status_loop immediately (< 500ms) via shutdown, publish `stopping`, and exit.
        draining.store(true, std::sync::atomic::Ordering::Release);
        shutdown.notify_waiters();
        tokio::time::timeout(Duration::from_millis(500), loop_task)
            .await
            .expect("status_loop did not exit promptly on draining")
            .unwrap();
        assert_eq!(gw.reports.lock().unwrap().last().unwrap().0, "stopping");
        server.abort();
    }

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

    #[test]
    fn routing_precedence_for_harness_model_allow_and_thinking() {
        use escurel_types::runtime::ThinkingLevel;

        let dir = escurel_test_support::private_tempdir().expect("tempdir");
        let key = dir.path().join("key");
        std::fs::write(&key, "sk-test\n").expect("key");
        let key = key.to_str().expect("utf8").to_owned();

        // 1. Harness precedence: workflow > manual > agent > skill > default,
        // even when workflow names the runner's default harness.
        let config = RunnerConfig::from_env_with(|k| match k {
            "ESCUREL_RUNNER_HARNESS" => Some("echo".to_owned()),
            "ESCUREL_RUNNER_HARNESS_ALLOW" => {
                Some("echo,claude,codex,agy,gemini,alibaba,muse".to_owned())
            }
            "ESCUREL_GEMINI_API_KEY" => Some("g-test".to_owned()),
            "ESCUREL_RUNNER_ALIBABA_API_KEY_FILE" => Some(key.clone()),
            "ESCUREL_RUNNER_CLAUDE_MODEL" => Some("claude-sonnet-4-6".to_owned()),
            "ESCUREL_RUNNER_THINKING" => Some("medium".to_owned()),
            _ => None,
        })
        .expect("config");
        let default = build_harness(&config);

        let mut wf_trigger = trigger_with_label("evt-wf", "note");
        wf_trigger.workflow = Some(escurel_types::WorkflowProvenance {
            harness: "echo".to_owned(),
            ..Default::default()
        });
        wf_trigger.manual = Some(escurel_runner_core::ManualStart {
            harness: Some("claude".to_owned()),
            model: None,
            thinking: None,
            mode: "run".to_owned(),
            requested_by: Some("alice".to_owned()),
            approved_plan_run_id: None,
        });
        assert_eq!(
            resolve_harness(&config, &default, &wf_trigger, Some("codex")).name(),
            "echo",
            "workflow.harness beats manual and skill even when it equals default"
        );

        let mut manual_trigger = trigger_with_label("evt-man", "note");
        manual_trigger.manual = Some(escurel_runner_core::ManualStart {
            harness: Some("claude".to_owned()),
            model: None,
            thinking: None,
            mode: "run".to_owned(),
            requested_by: Some("alice".to_owned()),
            approved_plan_run_id: None,
        });
        assert_eq!(
            resolve_harness(&config, &default, &manual_trigger, Some("codex")).name(),
            "claude",
            "manual.harness beats agent/skill harness"
        );
        let plain = trigger_with_label("evt-plain", "note");
        assert_eq!(
            resolve_harness(&config, &default, &plain, Some("codex")).name(),
            "codex",
            "agent/skill harness beats runner default"
        );
        assert_eq!(
            resolve_harness(&config, &default, &plain, None).name(),
            "echo",
            "runner default wins when nothing overrides"
        );

        // 2. Model precedence & uniform ESCUREL_RUNNER_MODEL_ALLOW enforcement:
        // default model_allow is empty (fail-closed) for manual, agent, and skill models,
        // while the runner's own configured model is allowed.
        let claude = build_harness_named(&config, "claude").expect("claude");
        let (h, m) = select_model(&config, Arc::clone(&claude), None, &plain);
        assert_eq!(
            (h.name(), m.as_deref()),
            ("claude", Some("claude-sonnet-4-6"))
        );
        let (h, m) = select_model(
            &config,
            Arc::clone(&claude),
            Some("claude-sonnet-4-6"),
            &plain,
        );
        assert_eq!(
            (h.name(), m.as_deref()),
            ("claude", Some("claude-sonnet-4-6")),
            "matching the runner's own configured model needs no allow-list entry"
        );
        // Empty model_allow refuses both skill/agent model and manual.model.
        let (h, _) = select_model(
            &config,
            Arc::clone(&claude),
            Some("claude-opus-4-6"),
            &plain,
        );
        assert_eq!(h.name(), "refusing");
        let mut manual_model_trigger = trigger_with_label("evt-man-model", "note");
        manual_model_trigger.manual = Some(escurel_runner_core::ManualStart {
            harness: Some("claude".to_owned()),
            model: Some("claude-opus-4-6".to_owned()),
            thinking: None,
            mode: "run".to_owned(),
            requested_by: Some("alice".to_owned()),
            approved_plan_run_id: None,
        });
        let (h, _) = select_model(
            &config,
            Arc::clone(&claude),
            Some("claude-sonnet-4-6"),
            &manual_model_trigger,
        );
        assert_eq!(
            h.name(),
            "refusing",
            "manual.model beats configured/skill model and fails closed when disallowed"
        );

        // Wildcard ESCUREL_RUNNER_MODEL_ALLOW=* permits manual, agent, and skill models,
        // with manual.model taking precedence over agent/skill model.
        let mut wildcard_cfg = config.clone();
        wildcard_cfg.model_allow = vec!["*".to_owned()];
        let (h, m) = select_model(
            &wildcard_cfg,
            Arc::clone(&claude),
            Some("claude-haiku-4-5"),
            &manual_model_trigger,
        );
        assert_eq!(
            (h.name(), m.as_deref()),
            ("claude", Some("claude-opus-4-6")),
            "manual.model beats skill/agent model under wildcard allow"
        );
        // Even with wildcard allow, a harness without a model slot (echo) fails closed.
        let (h, m) = select_model(
            &wildcard_cfg,
            Arc::clone(&default),
            None,
            &manual_model_trigger,
        );
        assert_eq!((h.name(), m), ("refusing", None));

        // 3. Thinking precedence: manual > agent > skill > ESCUREL_RUNNER_THINKING > CLI default.
        let mut t_manual = trigger_with_label("evt-t", "note");
        t_manual.manual = Some(escurel_runner_core::ManualStart {
            harness: None,
            model: None,
            thinking: Some(ThinkingLevel::Max),
            mode: "run".to_owned(),
            requested_by: Some("alice".to_owned()),
            approved_plan_run_id: None,
        });
        assert_eq!(
            resolve_explicit_thinking(
                &t_manual,
                Some(ThinkingLevel::High),
                Some(ThinkingLevel::Low)
            ),
            Some(ThinkingLevel::Max)
        );
        assert_eq!(
            resolve_explicit_thinking(&plain, Some(ThinkingLevel::High), Some(ThinkingLevel::Low)),
            Some(ThinkingLevel::High)
        );
        assert_eq!(
            resolve_explicit_thinking(&plain, None, Some(ThinkingLevel::Low)),
            Some(ThinkingLevel::Low)
        );
        assert_eq!(resolve_explicit_thinking(&plain, None, None), None);

        // Thinking-capable harness applies runner default when explicit is None and apply_runner_default=true,
        // and preserves None when apply_runner_default=false (retained policy retry).
        let (h, t) = select_thinking(
            &wildcard_cfg,
            Arc::clone(&claude),
            Some("claude-opus-4-6"),
            None,
            true,
        );
        assert_eq!((h.name(), t), ("claude", Some(ThinkingLevel::Medium)));
        let (h, t) = select_thinking(
            &wildcard_cfg,
            Arc::clone(&claude),
            Some("claude-opus-4-6"),
            None,
            false,
        );
        assert_eq!((h.name(), t), ("claude", None));

        // Non-thinking harnesses (echo, muse, delegate) ignore ESCUREL_RUNNER_THINKING default
        // and fail closed via RefusingHarness::thinking_unsupported on explicit override.
        for name in ["echo", "muse", escurel_runner_core::DELEGATE_HARNESS] {
            let h = build_harness_named(&wildcard_cfg, name).expect(name);
            let (out_h, out_t) = select_thinking(&wildcard_cfg, Arc::clone(&h), None, None, true);
            assert_eq!(
                (out_h.name(), out_t),
                (name, None),
                "{name} ignores runner default thinking"
            );
            let (refused, out_t) =
                select_thinking(&wildcard_cfg, h, None, Some(ThinkingLevel::High), true);
            assert_eq!(
                (refused.name(), out_t),
                ("refusing", None),
                "{name} refuses explicit thinking override"
            );
        }

        // Gemini with an older model ignores runner default thinking, but passes an explicit
        // override through so GeminiHarness fails closed with HarnessError::Unsupported.
        let gemini = build_harness_named(&wildcard_cfg, "gemini").expect("gemini");
        let (h, t) = select_thinking(
            &wildcard_cfg,
            Arc::clone(&gemini),
            Some("gemini-2.0-flash"),
            None,
            true,
        );
        assert_eq!((h.name(), t), ("gemini", None));
        let (h, t) = select_thinking(
            &wildcard_cfg,
            gemini,
            Some("gemini-2.0-flash"),
            Some(ThinkingLevel::High),
            true,
        );
        assert_eq!((h.name(), t), ("gemini", Some(ThinkingLevel::High)));

        // 4. harness_spec advertises default_model and thinking_levels accurately.
        let spec_claude = harness_spec(&config, "claude".to_owned());
        assert_eq!(
            spec_claude.default_model.as_deref(),
            Some("claude-sonnet-4-6")
        );
        assert_eq!(spec_claude.thinking_levels, ThinkingLevel::ALL);
        let spec_alibaba = harness_spec(&config, "alibaba".to_owned());
        assert_eq!(spec_alibaba.default_model.as_deref(), Some("qwen3.8-flash"));
        assert_eq!(
            spec_alibaba.thinking_levels,
            vec![
                ThinkingLevel::Low,
                ThinkingLevel::Medium,
                ThinkingLevel::High
            ]
        );
        let spec_echo = harness_spec(&config, "echo".to_owned());
        assert_eq!(spec_echo.default_model, None);
        assert!(spec_echo.thinking_levels.is_empty());
    }

    #[tokio::test]
    async fn connect_now_reuses_pooled_keep_alive_socket_across_ticks_and_token_swaps() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        async fn read_req(sock: &mut tokio::net::TcpStream) -> Option<String> {
            let mut buf = Vec::new();
            let mut tmp = [0u8; 1024];
            let header_end = loop {
                let n = sock.read(&mut tmp).await.ok()?;
                if n == 0 {
                    return None;
                }
                buf.extend_from_slice(&tmp[..n]);
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    break pos + 4;
                }
            };
            let header_str = String::from_utf8_lossy(&buf[..header_end]).into_owned();
            let content_length: usize = header_str
                .lines()
                .find_map(|line| {
                    let (k, v) = line.split_once(':')?;
                    k.eq_ignore_ascii_case("content-length")
                        .then(|| v.trim().parse::<usize>().ok())
                        .flatten()
                })
                .unwrap_or(0);
            while buf.len() < header_end + content_length {
                let n = sock.read(&mut tmp).await.ok()?;
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&tmp[..n]);
            }
            Some(String::from_utf8_lossy(&buf[..header_end + content_length]).into_owned())
        }

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let conns = Arc::new(AtomicUsize::new(0));
        let auths = Arc::new(tokio::sync::Mutex::new(Vec::<String>::new()));

        let conns_task = Arc::clone(&conns);
        let auths_task = Arc::clone(&auths);
        let srv = tokio::spawn(async move {
            let mut served = 0usize;
            while served < 2 {
                let (mut sock, _) = listener.accept().await.unwrap();
                conns_task.fetch_add(1, Ordering::SeqCst);
                while served < 2 {
                    let Some(raw) = read_req(&mut sock).await else {
                        break;
                    };
                    let auth = raw
                        .lines()
                        .find_map(|l| {
                            let (k, v) = l.split_once(':')?;
                            k.eq_ignore_ascii_case("authorization")
                                .then(|| v.trim().to_owned())
                        })
                        .unwrap_or_default();
                    auths_task.lock().await.push(auth);
                    served += 1;
                    let body = format!(
                        r#"{{"jsonrpc":"2.0","id":{served},"result":{{"subject":"runner","tenant":"acme","is_admin":true,"roles":[]}}}}"#
                    );
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    sock.write_all(resp.as_bytes()).await.unwrap();
                }
            }
        });

        let url = format!("http://{addr}");
        let ts1 = escurel_runner_core::TokenSource::Static("tick-token-1".to_owned());
        let c1 = connect_now(&url, &ts1).await.expect("tick 1 client");
        assert_eq!(c1.whoami().await.unwrap().subject, "runner");

        let ts2 = escurel_runner_core::TokenSource::Static("tick-token-2".to_owned());
        let c2 = connect_now(&url, &ts2).await.expect("tick 2 client");
        assert_eq!(c2.whoami().await.unwrap().subject, "runner");

        srv.await.unwrap();
        assert_eq!(
            conns.load(Ordering::SeqCst),
            1,
            "connect_now must reuse the pooled keep-alive TCP connection across ticks/token swaps"
        );
        assert_eq!(
            *auths.lock().await,
            vec!["Bearer tick-token-1", "Bearer tick-token-2"]
        );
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
