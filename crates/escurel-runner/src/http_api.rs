//! HTTP listener surface: probes, Prometheus metrics, `/trigger` webhook,
//! loopback/signed control middleware, `/dlq*`, and `/debug/*` endpoints.

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use escurel_runner_core::Trigger;
use escurel_runner_core::runtime::Admit;
use escurel_types::Event;
use escurel_types::webhook_signature::{
    SIGNATURE_HEADER as WEBHOOK_SIGNATURE_HEADER, verify as verify_signature,
};
use serde_json::json;

use crate::harness_select::connect_now;
use crate::state::{AppState, Requeued, enqueue_requeued, gate_and_enqueue};

/// Build the runner's HTTP router with loopback/signed middleware on `/dlq*`
/// and `/debug/*`.
pub(crate) fn router(state: AppState, version: String) -> Router {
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
    Router::new()
        .route("/healthz", get(healthz))
        .route("/readyz", get(readyz))
        .route("/version", get(move || version_handler(version.clone())))
        .route("/metrics", get(metrics_handler))
        .route("/trigger", post(trigger))
        .merge(control)
        .with_state(state)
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

/// Introspection endpoint over a single ledger run row, keyed by
/// `?tenant=<t>&event_id=<e>`. Returns the run's terminal status plus the
/// produced instance + its confirmed version (the #155 read-back result), so
/// the no-mock integration test can assert the run was recorded `succeeded`
/// WITH the produced instance + version straight from the real sqlite ledger.
/// Read-only; no secrets. Not part of the gateway-facing contract.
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
