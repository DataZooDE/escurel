//! Runner presence, health reporting, claim lease renewal, credential
//! preflight, and runtime-page registration loops.

use std::sync::Arc;
use std::time::Instant;

use escurel_runner_core::runtime::RuntimeGate;
use serde_json::json;
use tokio::sync::Notify;

use crate::harness_select::connect_now;
use crate::state::AppState;
use crate::ws_wake;

/// Who is reporting, for `escurel:runner-status`.
pub(crate) struct StatusIdentity {
    pub(crate) runner_id: String,
    pub(crate) version: String,
    pub(crate) harness: String,
    /// The harness names a manual start may ask for (`ESCUREL_RUNNER_HARNESS_ALLOW`).
    /// Names only — never paths, commands, env or secrets.
    pub(crate) harness_allow: Vec<String>,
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
pub(crate) async fn status_loop(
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

/// What a runner registers as its `runtime` page (#818).
pub(crate) struct Registration {
    pub(crate) runner_id: String,
    pub(crate) holder: Option<String>,
    /// The harnesses offered, with the CLI `--version` is probed on.
    pub(crate) clis: Vec<escurel_runner_core::runtime::HarnessSpec>,
    pub(crate) labels: Vec<String>,
    pub(crate) max_concurrent: u64,
    pub(crate) meta: escurel_runner_core::runtime::RuntimeMeta,
}

/// Renew the leases this runner holds every third of the lease, on its own
/// ticker (crew C-F2): renewal tied to the inbox loop let a running event's
/// lease lapse whenever a tick ran long, and a second runner then took it.
pub(crate) async fn lease_renewal_loop(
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
pub(crate) async fn claim_preflight(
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

/// The runtime registration (#818): write this runner's `runtime` page on
/// boot, then re-probe the harness CLIs every `interval` and rewrite it only
/// when something a reader sees changed. Liveness is NOT written here: the
/// status record already carries it, and a page version per heartbeat is
/// lake snapshot churn. A runner whose identity may not write the page (it
/// needs `escurel:admin`, not a run token) says so once and keeps working.
pub(crate) async fn runtime_loop(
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    use axum::Router;
    use axum::routing::post;

    use crate::state::{ControlDecisions, tests::gate_deps};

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
}
