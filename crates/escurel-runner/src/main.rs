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

mod attempt;
mod dispatch;
mod harness_select;
mod http_api;
mod loops;
mod runtime_status;
mod skill_improvement;
mod state;
mod ws_wake;

use std::sync::Arc;

use escurel_client::SecretString;
use escurel_obs::{Metrics, TelemetryConfig, init_telemetry};
use escurel_runner_core::runtime::RuntimeGate;
use escurel_runner_core::{
    DispatchQueue, Governor, Ledger, LoopLimits, QuotaLimits, RunnerConfig, recover_pending,
    recover_workflows,
};
use tokio::sync::Notify;

use crate::state::{AppState, ControlDecisions, InflightSlots};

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
    harness_select::refuse_misconfigured_presets(&config);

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
            .map(|name| harness_select::harness_spec(&config, name))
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
        tokio::spawn(runtime_status::claim_preflight(
            config.gateway_url.clone(),
            Arc::clone(source),
            Arc::clone(&credential_role),
            Arc::clone(&status_notify),
        ));
        tokio::spawn(runtime_status::lease_renewal_loop(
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
        match harness_select::pooled_client_with_token(
            &config.gateway_url,
            SecretString::from(token),
        )
        .await
        {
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
            let harness = harness_select::build_harness(&config);
            // A chat run is bounded for a waiting person: its own timeout and
            // attempts cap, read by the same `run_with_retry`.
            let mut chat_config = config.clone();
            chat_config.run_timeout = config.chat_timeout;
            chat_config.max_attempts = config.chat_max_attempts;
            for _ in 0..config.chat_concurrency {
                chat_lanes.push(tokio::spawn(dispatch::dispatch_loop(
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
            tokio::spawn(dispatch::dispatch_loop(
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
            chat_lanes.push(tokio::spawn(dispatch::drain_loop(
                chat_consumer,
                Arc::clone(&ledger),
            )));
            let ledger = Arc::clone(&ledger);
            tokio::spawn(async move {
                dispatch::drain_loop(consumer, ledger).await;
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
        tokio::spawn(loops::promotion_tail_loop(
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
            tokio::spawn(loops::poll_loop(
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
            tokio::spawn(loops::schedule_loop(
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
        tokio::spawn(loops::control_tail_loop(
            state.clone(),
            config.gateway_url.clone(),
            tenant.clone(),
            source.clone(),
            config.poll_interval,
            config.tail_max_age,
            Arc::clone(&wakes.control),
            Arc::clone(&shutdown),
        ));
        tokio::spawn(runtime_status::status_loop(
            state.clone(),
            config.gateway_url.clone(),
            tenant,
            source,
            runtime_status::StatusIdentity {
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
        tokio::spawn(runtime_status::runtime_loop(
            config.gateway_url.clone(),
            source,
            Arc::clone(gate),
            runtime_status::Registration {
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
    let app = http_api::router(state, version)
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
