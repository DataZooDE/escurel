//! WebSocket scaffolding on `/ws`.
//!
//! Wire shape follows `docs/spec/protocol.md §WebSocket framing`
//! verbatim. M3.6 shipped the presence-only path + the auth +
//! quota gates; M4.4 wires the live-CRDT `session` shape — a
//! `hello` frame with a `session` field attaches the socket to
//! an already-open [`SessionManager`] entry and the per-frame
//! handler dispatches `op` / `presence` / `close`.
//!
//! Auth and quota mirror the `POST /mcp` path:
//!
//! - **Auth.** When the gateway is configured with an
//!   [`OidcVerifier`], the upgrade request must carry
//!   `Authorization: Bearer <jwt>`. Missing / invalid is rejected
//!   with HTTP 401 *before* the upgrade — that way browser clients
//!   get a real status code instead of a half-open socket.
//! - **Quota.** Each accepted connection occupies one session-cap
//!   slot on the per-tenant [`QuotaManager`]. The slot is released
//!   on disconnect (a drop guard returned by `try_acquire_session`).
//!   At-cap upgrades are refused with HTTP 429. The attach path
//!   piggybacks on this slot — no extra acquire. Each `op` frame
//!   additionally debits the [`Dimension::Writes`] bucket, mirroring
//!   the HTTP `apply_op` policy in `mcp.rs`.
//!
//! After upgrade, the client sends a `hello` frame. Two shapes:
//!
//! ```jsonc
//! { "type": "hello", "presence_only": true }    // presence + search subs only
//! { "type": "hello", "session": "sess_..." }    // attach to an open CRDT session
//! ```
//!
//! In session mode, an `op` frame is base64-decoded and forwarded
//! to [`SessionManager::apply`]; the reply is an `op_ack` carrying
//! `merged_version` + the post-merge text content. A `close` frame
//! invokes [`SessionManager::close`] and replies with `closed`
//! before tearing down the socket. A WS disconnect *without* an
//! explicit `close` frame leaves the session open — the client
//! can reconnect and re-attach by id (transport disconnect ≠
//! session close).
//!
//! Unknown frame `type`s yield an `error` frame with code
//! `unknown_frame`; the connection stays open so a malformed
//! client can recover without re-handshaking.

use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use escurel_auth::ServiceRole;
use escurel_crdt::Op;
use escurel_index::{AclCaller, IndexerHandle};
use escurel_md::PageKind;
use escurel_quota::{Dimension, QuotaError, SessionGuard};
use serde_json::{Value, json};

use crate::live_dispatch::PeerRecv;
use crate::server::AppState;
use crate::session::SessionError;

/// `GET /ws` entry point. Authenticates the upgrade request,
/// acquires a per-tenant session slot from the [`QuotaManager`],
/// then upgrades and dispatches frames per the spec.
pub async fn ws_upgrade(
    State(state): State<AppState>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> axum::response::Response {
    // Auth gate — only enforced when a verifier is configured.
    // Unconfigured (dev) gateways skip auth and quota entirely;
    // production deployments always wire both.
    let principal = match crate::auth_gate::authenticate(&state, &headers).await {
        Ok(p) => p,
        Err(resp) => return resp,
    };
    if let Some(refused) = crate::role_gate::surface_refusal(&state, &principal, "/ws") {
        return refused;
    }

    // #247 suspend gate — the same rule `POST /mcp` applies, at the same
    // place (BEFORE the upgrade, so the client gets a real status code):
    // a suspended tenant rejects non-admin callers (including companion
    // devices), while an admin/local owner still connects (to `resume`).
    if state
        .tenant_suspended
        .load(std::sync::atomic::Ordering::Relaxed)
        && principal.is_suspended_blocked()
    {
        let tenant = principal.tenant_id();
        return (
            StatusCode::FORBIDDEN,
            axum::Json(json!({
                "error": "tenant_suspended",
                "message": format!("tenant `{tenant}` is suspended"),
            })),
        )
            .into_response();
    }

    // A QUARANTINED tenant has a half-built index: no live sessions or searches until it is
    // migrated (a live CRDT session would also make `migrate_kind --apply` refuse).
    if let Some(resp) = state
        .indexer
        .as_ref()
        .and_then(|h| crate::server::quarantine_refusal(&h.current()))
    {
        return resp;
    }

    // Quota gate — debit a session slot for any tenant-scoped principal (incl. companions).
    let session_guard = match state.quota.as_ref() {
        Some(q) if !principal.is_unauthenticated_dev() => {
            match q.try_acquire_session(principal.tenant_id()) {
                Some(g) => Some(g),
                None => return session_cap_response(),
            }
        }
        _ => None,
    };

    let caller = WsCaller::from_principal(&state, &principal);

    ws.on_upgrade(move |socket| handle_socket(socket, state, session_guard, caller))
}

/// The verified principal behind a WebSocket or SSE connection.
pub(crate) struct WsCaller {
    pub tenant_id: String,
    subject: String,
    groups: Vec<String>,
    is_admin: bool,
    is_suspended_blocked: bool,
    companion_device_id: Option<String>,
    companion_expires_at_unix: Option<u64>,
    event_acl: crate::server::EventAclMode,
    service: Option<ServiceRole>,
    actor: Option<String>,
    run_id: Option<String>,
    root_event_id: Option<String>,
    agent_skill: Option<String>,
    same_person: Option<Vec<String>>,
    unauthenticated: bool,
}

impl WsCaller {
    /// Build a [`WsCaller`] from an explicit non-optional [`Principal`].
    /// `CompanionDevice` and `Anonymous` always get `is_admin = false`.
    pub(crate) fn from_principal(
        state: &AppState,
        principal: &crate::auth_gate::Principal,
    ) -> Self {
        let auth_ctx = principal.auth_context();
        let (companion_device_id, companion_expires_at_unix) = match principal.companion_info() {
            Some((id, exp)) => (Some(id.to_owned()), Some(exp)),
            None => (None, None),
        };
        Self {
            subject: principal.subject(),
            groups: crate::auth_gate::rbac_groups(state, principal),
            is_admin: principal.is_admin(),
            is_suspended_blocked: principal.is_suspended_blocked(),
            companion_device_id,
            companion_expires_at_unix,
            event_acl: principal.effective_event_acl(state.event_acl),
            service: auth_ctx.and_then(|c| c.service),
            actor: auth_ctx.and_then(|c| c.actor.clone()),
            run_id: auth_ctx.and_then(|c| c.run.as_ref().map(|r| r.run_id.clone())),
            root_event_id: auth_ctx
                .and_then(|c| c.run.as_ref().and_then(|r| r.root_event_id.clone())),
            agent_skill: auth_ctx.and_then(|c| c.agent_skill.clone()),
            same_person: auth_ctx.and_then(|c| c.same_person.clone()),
            unauthenticated: principal.is_unauthenticated_dev(),
            tenant_id: principal.tenant_id().to_owned(),
        }
    }

    /// Re-check tenant suspension, companion expiry, and live revocation for an
    /// already-open WebSocket or SSE stream.
    pub(crate) fn stream_auth_ok(&self, state: &AppState) -> bool {
        if self.is_suspended_blocked
            && state
                .tenant_suspended
                .load(std::sync::atomic::Ordering::Relaxed)
        {
            return false;
        }
        if let Some(dev_id) = self.companion_device_id.as_deref() {
            let now = escurel_local::current_unix_secs();
            if self
                .companion_expires_at_unix
                .is_none_or(|exp| exp == 0 || now >= exp)
            {
                return false;
            }
            let Some(verifier) = state.companion_tokens.as_ref() else {
                return false;
            };
            if !verifier.is_device_active(dev_id, now) {
                return false;
            }
        }
        true
    }

    /// The verified subject behind this connection; empty on a gateway with
    /// no verifier wired (dev / on-host mode).
    pub(crate) fn subject(&self) -> &str {
        &self.subject
    }

    pub(crate) fn acl(&self) -> AclCaller<'_> {
        AclCaller {
            subject: &self.subject,
            is_admin: self.is_admin,
            token_groups: &self.groups,
            actor: self.actor.as_deref(),
            run_id: self.run_id.as_deref(),
            root_event_id: self.root_event_id.as_deref(),
            agent_skill: self.agent_skill.as_deref(),
            // Agent-profile tokens never reach `/ws` (`role_gate::surface_refusal`).
            agent: None,
            service: self.service,
            same_person: self.same_person.as_deref(),
            verified_identities: None,
            unauthenticated: self.unauthenticated,
        }
    }
}

fn session_cap_response() -> axum::response::Response {
    (
        StatusCode::TOO_MANY_REQUESTS,
        axum::Json(json!({
            "error": "session_cap_reached",
            "message": "tenant concurrent-session cap exhausted; try again after another session closes",
        })),
    )
        .into_response()
}

/// Per-connection state machine. Owns the session guard for the
/// lifetime of the socket; drops it (releasing the quota slot)
/// on disconnect. The session guard is the *connection's* slot,
/// not the CRDT session's slot — the live `SessionManager` holds
/// its own guard for the lifetime of the live edit (acquired by
/// the HTTP `open_session` tool), so the attach path here debits
/// nothing extra on top of the upgrade.
async fn handle_socket(
    mut socket: WebSocket,
    state: AppState,
    _session_guard: Option<SessionGuard>,
    caller: WsCaller,
) {
    // Wait for the client's hello under a hard deadline while re-checking live
    // revocation, expiry, and suspension (P1 #6).
    let hello = match tokio::time::timeout(std::time::Duration::from_secs(10), async {
        let mut auth_tick = tokio::time::interval(std::time::Duration::from_millis(250));
        auth_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        auth_tick.tick().await;
        loop {
            if !caller.stream_auth_ok(&state) {
                return Err(NextStop::ProtocolError(
                    "stream authorization revoked or expired".to_owned(),
                ));
            }
            tokio::select! {
                _ = auth_tick.tick() => continue,
                frame = next_json(&mut socket) => return frame,
            }
        }
    })
    .await
    {
        Ok(Ok(v)) => v,
        Ok(Err(stop)) => {
            close_with(&mut socket, stop).await;
            return;
        }
        Err(_) => {
            let _ = send_json(
                &mut socket,
                json!({
                    "type": "error",
                    "code": "hello_timeout",
                    "message": "timed out waiting for hello frame",
                }),
            )
            .await;
            close(&mut socket).await;
            return;
        }
    };

    match classify_hello(&hello) {
        Hello::PresenceOnly => {}
        Hello::Session(session_id) => {
            session_loop(socket, &state, &caller, session_id).await;
            return;
        }
        Hello::Malformed(reason) => {
            let _ = send_json(
                &mut socket,
                json!({
                    "type": "error",
                    "code": "invalid_hello",
                    "message": reason,
                }),
            )
            .await;
            close(&mut socket).await;
            return;
        }
    }

    // presence-only main loop. Split so incoming frames and the event
    // bus (#333) can be awaited together, same shape as `session_loop`.
    let (mut sink, mut stream) = {
        use futures_util::StreamExt as _;
        socket.split()
    };
    let socket = &mut sink;
    // The event-bus subscription (#333). `None` until the client sends
    // `event_subscribe`; the select arm below is gated on it.
    let mut events_rx: Option<
        tokio::sync::broadcast::Receiver<std::sync::Arc<escurel_index::EventInfo>>,
    > = None;
    // Assignments of events the subscription can see (`event_assigned`
    // frames): subscribed and dropped together with `events_rx`.
    let mut assigned_rx: Option<
        tokio::sync::broadcast::Receiver<std::sync::Arc<escurel_index::EventInfo>>,
    > = None;
    let mut event_sub_id = Value::Null;
    // A chat subscription (`filters.chat_group_id`, FR-G1): `Some` instead
    // of `events_rx` once a subscribe names a group the caller may access.
    let mut chat_rx: Option<
        tokio::sync::broadcast::Receiver<std::sync::Arc<escurel_index::ChatMessage>>,
    > = None;
    // Live search subscription (#355): `Some((sub_id, args))` once the
    // client sends `search_subscribe` with a query; the ticker arm below
    // re-runs the search whenever the index's mutation epoch moves and
    // pushes the updated hits.
    let mut search_sub: Option<(Value, Value)> = None;
    // The current event subscription's predicate (match-all until a
    // subscribe frame narrows it).
    let mut event_filter = EventSubFilter::default();
    let mut search_epoch: u64 = 0;
    let mut search_tick = tokio::time::interval(std::time::Duration::from_millis(500));
    search_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut auth_tick = tokio::time::interval(std::time::Duration::from_millis(250));
    auth_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    auth_tick.tick().await;

    loop {
        if !caller.stream_auth_ok(&state) {
            let _ = send_json(
                socket,
                json!({ "type": "error", "code": "unauthorized", "message": "stream authorization revoked or expired" }),
            )
            .await;
            close(socket).await;
            break;
        }
        let frame = tokio::select! {
            _ = auth_tick.tick() => continue,
            incoming = next_json(&mut stream) => incoming,
            _ = search_tick.tick(), if search_sub.is_some() => {
                if !caller.stream_auth_ok(&state) {
                    let _ = send_json(
                        socket,
                        json!({ "type": "error", "code": "unauthorized", "message": "stream authorization revoked or expired" }),
                    )
                    .await;
                    close(socket).await;
                    break;
                }
                let Some(handle) = state.indexer.as_ref() else { continue };
                let indexer = handle.current();
                let epoch = indexer.mutation_epoch();
                if epoch == search_epoch {
                    continue;
                }
                search_epoch = epoch;
                if let Some(q) = state.quota.as_ref()
                    && !caller.unauthenticated
                    && q.try_consume(&caller.tenant_id, Dimension::Queries).is_err()
                {
                    continue;
                }
                let (sub_id, args) = search_sub.as_ref().expect("arm gated");
                match crate::mcp::ws_search(&state, &indexer, caller.acl(), args.clone()).await {
                    Ok(result) => {
                        if close_if_auth_revoked(socket, &state, &caller).await {
                            break;
                        }
                        let mut frame = json!({
                            "type": "search_event",
                            "subscription_id": sub_id,
                        });
                        frame["hits"] = result.get("hits").cloned().unwrap_or(json!([]));
                        if send_json(socket, frame).await.is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "live search re-run failed");
                    }
                }
                continue;
            }
            assigned = async {
                assigned_rx
                    .as_mut()
                    .expect("arm gated on assigned_rx.is_some()")
                    .recv()
                    .await
            }, if assigned_rx.is_some() => {
                use tokio::sync::broadcast::error::RecvError;
                match assigned {
                    // The same predicate and per-event ACL as an `event`
                    // push, on the event as it now stands (filed into its
                    // instance, so the instance's read ACL decides).
                    Ok(event) => {
                        if event_filter.matches(&event)
                            && event_push_allowed(&state, &caller, &event).await
                        {
                            if close_if_auth_revoked(socket, &state, &caller).await {
                                break;
                            }
                            let frame = json!({
                                "type": "event_assigned",
                                "subscription_id": event_sub_id,
                                "event_id": event.event_id,
                                "instance_page_id": event.instance_page_id,
                                "status": event.status,
                            });
                            if send_json(socket, frame).await.is_err() {
                                break;
                            }
                        }
                        continue;
                    }
                    // A missed assignment only leaves a stale row; the
                    // client's next refresh (or an `event_lagged` on the
                    // event bus) repairs it.
                    Err(RecvError::Lagged(_)) => continue,
                    Err(RecvError::Closed) => {
                        assigned_rx = None;
                        continue;
                    }
                }
            }
            pushed = async {
                events_rx
                    .as_mut()
                    .expect("arm gated on events_rx.is_some()")
                    .recv()
                    .await
            }, if events_rx.is_some() => {
                use tokio::sync::broadcast::error::RecvError;
                match pushed {
                    Ok(event) => {
                        if event_filter.matches(&event)
                            && event_push_allowed(&state, &caller, &event).await
                        {
                            if close_if_auth_revoked(socket, &state, &caller).await {
                                break;
                            }
                            let frame = json!({
                                "type": "event",
                                "subscription_id": event_sub_id,
                                "event": crate::mcp::event_to_json(&event),
                            });
                            if send_json(socket, frame).await.is_err() {
                                break;
                            }
                        }
                        continue;
                    }
                    // Fell behind the bus. Say so instead of silently
                    // dropping events — a consumer polling as fallback
                    // needs to know its push stream has gaps.
                    Err(RecvError::Lagged(skipped)) => {
                        if close_if_auth_revoked(socket, &state, &caller).await {
                            break;
                        }
                        let notice = json!({
                            "type": "event_lagged",
                            "subscription_id": event_sub_id,
                            "skipped": skipped,
                            "message": "fell behind the event stream; \
                                        poll list_inbox to catch up",
                        });
                        if send_json(socket, notice).await.is_err() {
                            break;
                        }
                        continue;
                    }
                    Err(RecvError::Closed) => {
                        events_rx = None;
                        continue;
                    }
                }
            }
            pushed = async {
                chat_rx
                    .as_mut()
                    .expect("arm gated on chat_rx.is_some()")
                    .recv()
                    .await
            }, if chat_rx.is_some() => {
                use tokio::sync::broadcast::error::RecvError;
                match pushed {
                    Ok(msg) => {
                        // Re-checked per message, not only at subscribe time: a
                        // page that changes hands (or a chat ACL that tightens)
                        // must stop the push to an open socket at once.
                        if event_filter.chat_group_id.as_deref() == Some(msg.chat_group_id.as_str())
                            && chat_subscribe_allowed(&state, &caller, &msg.chat_group_id).await
                        {
                            if close_if_auth_revoked(socket, &state, &caller).await {
                                break;
                            }
                            let frame = json!({
                                "type": "chat_message",
                                "subscription_id": event_sub_id,
                                "chat_group_id": msg.chat_group_id,
                                "msg": crate::mcp::chat_message_to_json(&msg),
                            });
                            if send_json(socket, frame).await.is_err() {
                                break;
                            }
                        }
                        continue;
                    }
                    Err(RecvError::Lagged(skipped)) => {
                        if close_if_auth_revoked(socket, &state, &caller).await {
                            break;
                        }
                        let notice = json!({
                            "type": "event_lagged",
                            "subscription_id": event_sub_id,
                            "skipped": skipped,
                            "message": "fell behind the chat stream; \
                                        poll list_messages to catch up",
                        });
                        if send_json(socket, notice).await.is_err() {
                            break;
                        }
                        continue;
                    }
                    Err(RecvError::Closed) => {
                        chat_rx = None;
                        continue;
                    }
                }
            }
        };
        // Re-check revocation/expiry/suspension immediately after waking from select! in presence loop.
        if !caller.stream_auth_ok(&state) {
            let _ = send_json(
                socket,
                json!({ "type": "error", "code": "unauthorized", "message": "stream authorization revoked or expired" }),
            )
            .await;
            close(socket).await;
            break;
        }
        let frame = match frame {
            Ok(v) => v,
            Err(NextStop::ClientClosed | NextStop::StreamEnded) => break,
            Err(NextStop::ProtocolError(msg)) => {
                let _ = send_json(
                    socket,
                    json!({
                        "type": "error",
                        "code": "protocol_error",
                        "message": msg,
                    }),
                )
                .await;
                break;
            }
        };

        let frame_type = frame.get("type").and_then(Value::as_str).unwrap_or("");
        match frame_type {
            "presence" => {
                // Placeholder: echo back the presence frame as
                // confirmation. M4 broadcasts to other connected
                // peers via the LiveSessionDispatcher.
                if send_json(socket, frame).await.is_err() {
                    break;
                }
            }
            // Event-bus subscription (#333): from here on, freshly
            // captured events this caller may read are PUSHED as
            // `{type: "event", …}` frames — the consumer for an agent
            // that cannot host the HTTP webhook. Idempotent: a second
            // subscribe replaces the first (fresh cursor, new id).
            "event_subscribe" => {
                let sub_id = frame.get("subscription_id").cloned().unwrap_or(Value::Null);
                // Filters (workbench backend P1): the fan-out predicate runs
                // server-side, before the per-event ACL. A malformed one
                // refuses the subscription outright and subscribes nothing.
                let filter = match EventSubFilter::parse(&frame) {
                    Ok(f) => f,
                    Err(message) => {
                        // "Subscribes nothing" includes what was subscribed
                        // before: a second subscribe replaces the first, and
                        // a refused replacement must not leave the old,
                        // possibly broader, subscription streaming.
                        events_rx = None;
                        assigned_rx = None;
                        chat_rx = None;
                        event_sub_id = Value::Null;
                        event_filter = EventSubFilter::default();
                        let _ = send_json(
                            socket,
                            json!({
                                "type": "error",
                                "code": "invalid_subscription",
                                "subscription_id": sub_id,
                                "message": format!("event_subscribe: {message}"),
                            }),
                        )
                        .await;
                        continue;
                    }
                };
                // A chat subscription: one group, gated by the chat ACL at
                // subscribe time, `chat_message` frames instead of events, no
                // replay (`list_messages` is the reconciliation path).
                if let Some(group) = filter.chat_group_id.clone() {
                    events_rx = None;
                    assigned_rx = None;
                    chat_rx = None;
                    event_sub_id = Value::Null;
                    event_filter = EventSubFilter::default();
                    if !chat_subscribe_allowed(&state, &caller, &group).await {
                        let _ = send_json(
                            socket,
                            json!({
                                "type": "error",
                                "code": "forbidden",
                                "subscription_id": sub_id,
                                "message": "event_subscribe: you may not read this chat group",
                            }),
                        )
                        .await;
                        continue;
                    }
                    event_sub_id = sub_id;
                    event_filter = filter;
                    chat_rx = Some(state.chat_tx.subscribe());
                    let ack = json!({
                        "type": "event_subscribe_ack",
                        "subscription_id": event_sub_id,
                    });
                    if send_json(socket, ack).await.is_err() {
                        break;
                    }
                    continue;
                }
                chat_rx = None;
                event_sub_id = sub_id;
                event_filter = filter;
                // Subscribe BEFORE the replay query below: an event that
                // lands between the two shows up in both, and the client
                // dedupes by `event_id` — a duplicate is recoverable, a
                // gap is not.
                events_rx = Some(state.events_tx.subscribe());
                assigned_rx = Some(state.assigned_tx.subscribe());
                let ack = json!({
                    "type": "event_subscribe_ack",
                    "subscription_id": event_sub_id,
                });
                if send_json(socket, ack).await.is_err() {
                    break;
                }
                // Resume with `since_event_id`. Two shapes:
                //
                // - LINEAGE-SCOPED (a `root_event_id` / `run_id` filter):
                //   replay from the lineage's own event log, any status —
                //   gap-free for that thread. A run event stored `processed`
                //   while the socket was down is exactly what a workbench
                //   must not miss, and it never was in the inbox.
                // - otherwise the best-effort INBOX-ONLY resume it always
                //   was (API review B4, narrowed in the 2026-08 security
                //   review): the still-inbox events after the id, oldest
                //   first. Not an event log — an event assigned/processed
                //   while the consumer was away has left the inbox and is
                //   NOT replayed; `list_events` is the reconciliation path.
                //
                // Both mark frames `replayed: true`, run the same per-event
                // ACL as the live push, and are bounded (the list caps).
                // The inbox path resumes by id (ULIDs sort by time); the
                // lineage path resumes by log POSITION — everything after
                // the row `since_event_id` names, everything when that row
                // is unknown — because run events carry deterministic
                // non-ULID ids (`run:X:finished` sorts BELOW
                // `run:X:started`) and an id compare would skip a run's
                // terminal for ever. Dedupe by id either way.
                if let Some(since) = frame.get("since_event_id").and_then(Value::as_str)
                    && let Some(handle) = state.indexer.as_ref()
                {
                    let indexer = handle.current();
                    let replay = if event_filter.is_lineage_scoped() {
                        indexer
                            .list_events_filtered_page(
                                &escurel_index::EventListFilter {
                                    root_event_id: event_filter.root_event_id.clone(),
                                    run_id: event_filter.run_id.clone(),
                                    include_system: event_filter.include_system.unwrap_or(true),
                                    ..Default::default()
                                },
                                true,
                                escurel_index::EVENTS_MAX_LIMIT,
                                None,
                            )
                            .await
                            .map(|page| page.events)
                    } else {
                        indexer.list_inbox(Some(10_000)).await.map(|mut events| {
                            events.sort_by(|a, b| a.event_id.cmp(&b.event_id));
                            events
                        })
                    };
                    match replay {
                        Ok(events) => {
                            let lineage = event_filter.is_lineage_scoped();
                            let start = if lineage {
                                events
                                    .iter()
                                    .position(|e| e.event_id == since)
                                    .map_or(0, |i| i + 1)
                            } else {
                                0
                            };
                            for e in events
                                .into_iter()
                                .skip(start)
                                .filter(|e| lineage || e.event_id.as_str() > since)
                                .filter(|e| event_filter.matches(e))
                            {
                                if event_push_allowed(&state, &caller, &e).await {
                                    if close_if_auth_revoked(socket, &state, &caller).await {
                                        return;
                                    }
                                    let frame = json!({
                                        "type": "event",
                                        "subscription_id": event_sub_id,
                                        "event": crate::mcp::event_to_json(&e),
                                        "replayed": true,
                                    });
                                    if send_json(socket, frame).await.is_err() {
                                        return;
                                    }
                                }
                            }
                        }
                        Err(e) => {
                            let _ = send_json(
                                socket,
                                json!({
                                    "type": "error",
                                    "code": "replay_failed",
                                    "subscription_id": event_sub_id,
                                    "message": format!("since_event_id replay: {e}"),
                                }),
                            )
                            .await;
                        }
                    }
                }
            }
            // Live search (#355): the subscription runs the REAL
            // ACL-fused search — the initial results are the ack — and
            // the ticker arm above re-runs it on every index mutation
            // epoch, pushing updated hits. Idempotent: a second
            // subscribe replaces the first.
            "search_subscribe" => {
                let sub_id = frame.get("subscription_id").cloned().unwrap_or(Value::Null);
                let Some(q) = frame
                    .get("q")
                    .and_then(Value::as_str)
                    .filter(|q| !q.is_empty())
                else {
                    let _ = send_json(
                        socket,
                        json!({
                            "type": "error",
                            "code": "invalid_subscription",
                            "subscription_id": sub_id,
                            "message": "search_subscribe requires a non-empty `q`",
                        }),
                    )
                    .await;
                    continue;
                };
                let mut args = json!({ "q": q });
                if let Some(k) = frame.get("k").and_then(Value::as_u64) {
                    args["k"] = json!(k);
                }
                if let Some(filter) = frame.get("filter").filter(|f| f.is_object()) {
                    args["filter"] = filter.clone();
                }
                let Some(handle) = state.indexer.as_ref() else {
                    let _ = send_json(
                        socket,
                        json!({
                            "type": "error",
                            "code": "invalid_subscription",
                            "subscription_id": sub_id,
                            "message": "no index wired on this server",
                        }),
                    )
                    .await;
                    continue;
                };
                let indexer = handle.current();
                if let Some(q) = state.quota.as_ref()
                    && !caller.unauthenticated
                    && let Err(err) = q.try_consume(&caller.tenant_id, Dimension::Queries)
                {
                    let _ = send_json(socket, quota_error_frame(&sub_id.to_string(), &err)).await;
                    continue;
                }
                search_epoch = indexer.mutation_epoch();
                match crate::mcp::ws_search(&state, &indexer, caller.acl(), args.clone()).await {
                    Ok(result) => {
                        let mut ack = json!({
                            "type": "search_event",
                            "subscription_id": sub_id,
                        });
                        ack["hits"] = result.get("hits").cloned().unwrap_or(json!([]));
                        if send_json(socket, ack).await.is_err() {
                            break;
                        }
                        search_sub = Some((sub_id, args));
                    }
                    Err(e) => {
                        let _ = send_json(
                            socket,
                            json!({
                                "type": "error",
                                "code": "invalid_subscription",
                                "subscription_id": sub_id,
                                "message": e,
                            }),
                        )
                        .await;
                    }
                }
            }
            "close" => {
                close(socket).await;
                break;
            }
            other => {
                let _ = send_json(
                    socket,
                    json!({
                        "type": "error",
                        "code": "unknown_frame",
                        "message": format!("unsupported frame `{other}`"),
                    }),
                )
                .await;
                // Keep the connection open — a malformed client
                // can recover without re-handshaking.
            }
        }
    }
}

/// Whether a captured event is pushed to THIS subscriber (#333):
/// exactly the `may_read_event` rule the polling surfaces enforce, under
/// the same `ESCUREL_EVENT_ACL` ladder — `off` is the legacy open bus,
/// `log` warns-and-delivers (the migration rung), `enforce` filters. A
/// gateway with no indexer (session-only dev shape) delivers everything,
/// mirroring `may_attach`'s fallback.
/// What an `event_subscribe` wants pushed (workbench backend P1, BRD
/// FR-W-1). Every `Some` narrows; the predicate runs server-side, BEFORE
/// the per-event ACL, so a thread's subscriber never sees the rest of the
/// bus. Absent = everything, which is what a subscription meant before.
#[derive(Debug, Clone, Default)]
struct EventSubFilter {
    /// The root and everything captured under it (a lineage).
    root_event_id: Option<String>,
    run_id: Option<String>,
    label_skill: Option<String>,
    kind: Option<escurel_index::EventKind>,
    instance_page_id: Option<String>,
    /// Whether `kind: system` events (`escurel:run`, `escurel:review`,
    /// `escurel:run-control`, …) are included. `None` defaults to `true`
    /// (preserving backwards compatibility with unfiltered subscriptions).
    include_system: Option<bool>,
    /// A chat subscription (FR-G1): pushes this group's appended messages
    /// as `chat_message` frames. Exclusive — it cannot be combined with the
    /// event filters above.
    chat_group_id: Option<String>,
}

impl EventSubFilter {
    /// Parse `frame.include_system` and `frame.filters`. A malformed filter is
    /// refused rather than ignored: a subscriber that silently got everything
    /// would be worse than one told no.
    fn parse(frame: &Value) -> Result<Self, String> {
        let mut out = Self::default();
        if let Some(top_inc) = frame.get("include_system") {
            match top_inc {
                Value::Null => {}
                Value::Bool(b) => out.include_system = Some(*b),
                other => return Err(format!("include_system must be a boolean, got {other}")),
            }
        }
        if let Some(v) = frame.get("filters")
            && !v.is_null()
        {
            let obj = v
                .as_object()
                .ok_or_else(|| "filters must be an object".to_owned())?;
            for (key, value) in obj {
                if key == "include_system" {
                    match value {
                        Value::Null => {}
                        Value::Bool(b) => {
                            if let Some(prev) = out.include_system
                                && prev != *b
                            {
                                return Err(
                                    "include_system and filters.include_system disagree".to_owned()
                                );
                            }
                            out.include_system = Some(*b);
                        }
                        other => {
                            return Err(format!(
                                "filters.include_system must be a boolean, got {other}"
                            ));
                        }
                    }
                    continue;
                }
                let text = match value {
                    Value::Null => None,
                    Value::String(s) if s.is_empty() => None,
                    Value::String(s) => Some(s.clone()),
                    other => return Err(format!("filters.{key} must be a string, got {other}")),
                };
                match key.as_str() {
                    "root_event_id" => out.root_event_id = text,
                    "run_id" => out.run_id = text,
                    "label_skill" => out.label_skill = text,
                    "instance_page_id" => out.instance_page_id = text,
                    "chat_group_id" => out.chat_group_id = text,
                    "kind" => {
                        out.kind = match text {
                            None => None,
                            Some(k) => {
                                Some(escurel_index::EventKind::parse(&k).ok_or_else(|| {
                                    format!("filters.kind must be user | system, got `{k}`")
                                })?)
                            }
                        }
                    }
                    other => return Err(format!("unknown filter `{other}`")),
                }
            }
        }
        if out.chat_group_id.is_some()
            && (out.root_event_id.is_some()
                || out.run_id.is_some()
                || out.label_skill.is_some()
                || out.kind.is_some()
                || out.instance_page_id.is_some()
                || out.include_system.is_some())
        {
            return Err("filters.chat_group_id cannot be combined with event filters".to_owned());
        }
        if out.include_system == Some(false) && out.kind == Some(escurel_index::EventKind::System) {
            return Err("include_system: false conflicts with filters.kind: system".to_owned());
        }
        Ok(out)
    }

    /// A lineage-scoped subscription resumes from the lineage's event log,
    /// not the inbox (see the `event_subscribe` arm).
    fn is_lineage_scoped(&self) -> bool {
        self.root_event_id.is_some() || self.run_id.is_some()
    }

    fn matches(&self, e: &escurel_index::EventInfo) -> bool {
        (self.include_system.unwrap_or(true) || e.kind != escurel_index::EventKind::System)
            && self
                .root_event_id
                .as_deref()
                .is_none_or(|r| e.event_id == r || e.root_event_id.as_deref() == Some(r))
            && self
                .run_id
                .as_deref()
                .is_none_or(|r| e.run_id.as_deref() == Some(r))
            && self
                .label_skill
                .as_deref()
                .is_none_or(|l| e.label_skill == l)
            && self.kind.is_none_or(|k| e.kind == k)
            && self
                .instance_page_id
                .as_deref()
                .is_none_or(|p| e.instance_page_id.as_deref() == Some(p))
    }
}

/// Whether this caller may subscribe to `group`'s messages: the same
/// `may_access_chat` rule `list_messages` enforces, under the same
/// `ESCUREL_WRITE_ACL` ladder (`off` = legacy open chat, `log` warns and
/// allows). Fail-closed when there is no indexer or the check errors.
async fn chat_subscribe_allowed(state: &AppState, caller: &WsCaller, group: &str) -> bool {
    use crate::server::WriteAclMode;
    if state.write_acl == WriteAclMode::Off {
        return true;
    }
    let Some(indexer) = state.indexer.as_ref().map(IndexerHandle::current) else {
        return false;
    };
    let allowed = indexer
        .may_access_chat(&caller.acl(), group)
        .await
        .unwrap_or(false);
    if !allowed && state.write_acl == WriteAclMode::Log {
        tracing::warn!(
            subject = %caller.subject, chat_group_id = %group,
            "chat-ACL would deny this subscription (log mode) — allowing"
        );
        return true;
    }
    allowed
}

pub(crate) async fn event_push_allowed(
    state: &AppState,
    caller: &WsCaller,
    event: &escurel_index::EventInfo,
) -> bool {
    let Some(indexer) = state.indexer.as_ref().map(IndexerHandle::current) else {
        return false;
    };
    let private = indexer
        .requires_private_event_acl(event)
        .await
        .unwrap_or(true);
    let effective_mode = caller.event_acl;
    if effective_mode == crate::server::EventAclMode::Off && !private {
        return true;
    }
    let allowed = indexer
        .may_read_event(&caller.acl(), event)
        .await
        .unwrap_or(false);
    if !allowed && effective_mode == crate::server::EventAclMode::Log && !private {
        tracing::warn!(
            subject = %caller.subject(), event_id = %event.event_id,
            "event-ACL would withhold this push (log mode) — delivering"
        );
        return true;
    }
    allowed
}

/// Whether `caller` may attach to a session on `page_id`.
///
/// Mirrors the HTTP read path: only `kind: instance` pages carry an instance
/// ACL, and `may_read_instance` is the same predicate `expand` applies to the
/// same bytes.
///
/// Fails OPEN in exactly two cases, both of which mean "there is no ACL to
/// enforce", not "enforcement is optional":
///
/// * **No indexer.** A session-only gateway (`indexer = None`) has no page
///   corpus, so no ACL exists. `tool_open_session`'s layer guard reasons the
///   same way about the same deployment.
/// * **The page is not an instance.** Only `kind: instance` pages carry an
///   instance ACL; skill pages are readable by any tenant member on the HTTP
///   path too, so refusing here would be stricter than `expand`, not safer.
///
/// Everything else fails CLOSED, including a page the indexer cannot find.
/// An earlier version allowed that case on the reasoning that an unknown page
/// has no stored content to disclose — which contradicted this function's own
/// rule and left a real window: a page that HAD an owner-private ACL and was
/// then deleted expands to `None`, so a session still open on it would have
/// become attachable by anyone (codex review).
///
/// The cost is that a session opened on a page that does not exist yet is not
/// attachable over `/ws`. Write the page first (`update_page`, then
/// `open_session`), which is the ordinary order anyway.
///
/// A **draft** session is the one target that is not a page, and its authority
/// is identity rather than a page ACL: the held bytes are personal until the
/// draft is promoted, so only its author (admin aside) may attach. Without this
/// arm the key `draft:<id>` reached `expand`, which does not index drafts, and
/// every draft session failed closed — safe, but it made live editing of a
/// draft unreachable over `/ws`, which is the whole point of opening one.
async fn may_attach(state: &AppState, caller: &WsCaller, page_id: &str) -> bool {
    let Some(indexer) = state.indexer.as_ref().map(IndexerHandle::current) else {
        // A session-only gateway has no drafts either: `open_session` refuses a
        // `draft_id` without an indexer, so no draft key can reach this arm.
        return true;
    };
    if let Some(draft_id) = crate::session::draft_id_of_key(page_id) {
        if caller.is_admin {
            return true;
        }
        return matches!(
            indexer.get_draft(draft_id).await,
            Ok(Some(d)) if d.author == caller.subject()
        );
    }
    match indexer.expand(page_id, None, None).await {
        Ok(Some(e)) if e.page.page_kind == PageKind::Instance => indexer
            .may_read_instance(&caller.acl(), &e.page.skill, &e.frontmatter)
            .await
            .unwrap_or(false),
        Ok(Some(_)) => true,
        Ok(None) | Err(_) => false,
    }
}

/// Session-mode per-frame loop. Entered after a `hello` with a
/// `session` field that resolves to an open entry in the
/// [`SessionManager`]. Dispatches `op` / `presence` / `close`
/// and replies per the spec; falls through to `unknown_frame`
/// for anything else (the connection stays open).
///
/// Returns when the client sends a `close` frame, when the
/// stream ends (transport disconnect), or when the registry no
/// longer knows the session id (e.g. another transport closed
/// it concurrently).
async fn session_loop(
    mut socket: WebSocket,
    state: &AppState,
    caller: &WsCaller,
    session_id: String,
) {
    let socket = &mut socket;
    // Reject the attach if the session id is unknown. The
    // registry's `page_id_of` is the cheapest membership probe;
    // any subsequent `apply` / `close` re-checks the same map,
    // so the rare race where the session is closed mid-attach
    // surfaces as an `unknown_session` from the apply path.
    let Some(page_id) = state.sessions.page_id_of(&session_id) else {
        let _ = send_json(
            socket,
            json!({
                "type": "error",
                "code": "unknown_session",
                "message": format!("session `{session_id}` is not open on this gateway"),
            }),
        )
        .await;
        close(socket).await;
        return;
    };

    // ACL gate (#352). Attaching is a READ: `op_ack` carries the session's
    // current content, so a principal who may not read the page must not
    // join a session on it. Without this the session was a side channel
    // around the instance ACL — verified by
    // `tests/ws_attach_acl.rs`, where a non-owner received the owner's live
    // draft text verbatim from a page HTTP `expand` denies them.
    //
    // Enforced at attach rather than per frame. Per-frame evaluation would
    // put a DuckDB round trip in front of every keystroke; the cost of
    // attach-time enforcement is that an ACL revoked mid-session takes
    // effect when the peer next attaches, which is documented in
    // `docs/spec/protocol.md`.
    if !may_attach(state, caller, &page_id).await {
        let _ = send_json(
            socket,
            json!({
                "type": "error",
                "code": "forbidden",
                // A draft key is not named back: the caller holds a session
                // id, and telling them which draft it belongs to would hand
                // them the second identifier for free.
                "message": if crate::session::draft_id_of_key(&page_id).is_some() {
                    "not permitted to attach to this session".to_owned()
                } else {
                    format!("not permitted to attach to a session on page `{page_id}`")
                },
                "session": session_id,
            }),
        )
        .await;
        close(socket).await;
        return;
    }

    // Split so incoming frames and peer broadcasts can be awaited together;
    // a single `&mut WebSocket` cannot be borrowed by both arms of a
    // `select!`. The sink half is what every reply and every delivered peer
    // frame is written to.
    let (mut sink, mut stream) = {
        use futures_util::StreamExt as _;
        socket.split()
    };
    let me = state.dispatcher.next_peer_id();
    let mut peers = state.dispatcher.subscribe(&session_id);
    // Disables the broadcast arm once the channel is gone. Without the guard
    // the arm would complete instantly forever and starve the socket read.
    let mut peers_open = true;
    let socket = &mut sink;
    let mut auth_tick = tokio::time::interval(std::time::Duration::from_millis(250));
    auth_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    auth_tick.tick().await;

    loop {
        if !caller.stream_auth_ok(state) {
            let _ = send_json(
                socket,
                json!({ "type": "error", "code": "unauthorized", "message": "stream authorization revoked or expired" }),
            )
            .await;
            close(socket).await;
            break;
        }
        let frame = tokio::select! {
            _ = auth_tick.tick() => continue,
            incoming = next_json(&mut stream) => incoming,
            peer = peers.recv(me), if peers_open => {
                if close_if_auth_revoked(socket, state, caller).await {
                    break;
                }
                match peer {
                    PeerRecv::Frame(f) => {
                        if send_json(socket, (*f).clone()).await.is_err() {
                            break;
                        }
                        continue;
                    }
                    // This peer fell behind the channel. Tell it rather than
                    // silently dropping frames: a client showing stale
                    // content confidently is worse than one told to re-read.
                    PeerRecv::Lagged { skipped } => {
                        let notice = json!({
                            "type": "resync_required",
                            "session": session_id,
                            "skipped": skipped,
                            "message": "fell behind the session broadcast; \
                                        re-read the page and re-attach",
                        });
                        if send_json(socket, notice).await.is_err() {
                            break;
                        }
                        continue;
                    }
                    // No senders remain; nothing further can arrive on this
                    // channel. Stop polling it — the client's own frames must
                    // keep working, and an always-ready arm would starve the
                    // socket read and wedge the connection.
                    PeerRecv::Closed => {
                        peers_open = false;
                        continue;
                    }
                }
            }
        };
        let frame = match frame {
            Ok(v) => v,
            // Transport disconnect (with or without a close
            // frame from the client) leaves the session open —
            // the spec's session lifetime is decoupled from the
            // WS transport. Only an explicit `close` frame or
            // an HTTP `close_session` tool call closes the
            // session.
            Err(NextStop::ClientClosed | NextStop::StreamEnded) => break,
            Err(NextStop::ProtocolError(msg)) => {
                let _ = send_json(
                    socket,
                    json!({
                        "type": "error",
                        "code": "protocol_error",
                        "message": msg,
                    }),
                )
                .await;
                break;
            }
        };

        let frame_type = frame.get("type").and_then(Value::as_str).unwrap_or("");
        match frame_type {
            "op" => {
                if !caller.stream_auth_ok(state) {
                    let _ = send_json(
                        socket,
                        json!({ "type": "error", "code": "unauthorized", "message": "stream authorization revoked or expired" }),
                    )
                    .await;
                    close(socket).await;
                    break;
                }
                if !may_write_session(state, caller, &page_id).await {
                    if send_json(
                        socket,
                        json!({
                            "type": "error",
                            "code": "forbidden",
                            "message": "not permitted to edit this session",
                            "session": session_id,
                        }),
                    )
                    .await
                    .is_err()
                    {
                        break;
                    }
                    continue;
                }
                if handle_op(socket, state, caller, &session_id, &frame, me)
                    .await
                    .is_err()
                {
                    break;
                }
            }
            "presence" => {
                // Broadcast to the other peers — this is what makes live
                // cursors possible (#352) — and still echo to the sender,
                // which clients rely on to confirm round-trip.
                //
                // The outbound frame is REBUILT server-side rather than
                // relayed. Forwarding the client's object verbatim let an
                // attached peer choose the `session` other peers saw, and
                // attach any keys it liked: delivery stayed on the right
                // channel while the payload lied about its origin (codex
                // review). Only the fields a peer legitimately reports are
                // copied through.
                let mut out = json!({
                    "type": "presence",
                    "session": session_id,
                });
                for key in ["cursor", "anchor", "user"] {
                    if let Some(v) = frame.get(key) {
                        out[key] = v.clone();
                    }
                }
                state.dispatcher.publish(&session_id, me, out.clone());
                if send_json(socket, out).await.is_err() {
                    break;
                }
            }
            "close" => {
                if !caller.stream_auth_ok(state) {
                    let _ = send_json(
                        socket,
                        json!({ "type": "error", "code": "unauthorized", "message": "stream authorization revoked or expired" }),
                    )
                    .await;
                    close(socket).await;
                    break;
                }
                let commit = frame.get("commit").and_then(Value::as_bool).unwrap_or(true);
                if !may_write_session(state, caller, &page_id).await {
                    let _ = send_json(
                        socket,
                        json!({
                            "type": "error",
                            "code": "forbidden",
                            "message": if commit {
                                "not permitted to close this session"
                            } else {
                                "not permitted to discard this session"
                            },
                            "session": session_id,
                        }),
                    )
                    .await;
                    continue;
                }
                match state.sessions.close(&session_id, commit).await {
                    Ok(v) => {
                        let _ = send_json(
                            socket,
                            json!({
                                "type": "closed",
                                "session": session_id,
                                "final_version": v.as_str(),
                            }),
                        )
                        .await;
                    }
                    Err(e) => {
                        let _ = send_json(socket, session_error_frame(&session_id, &e)).await;
                    }
                }
                close(socket).await;
                break;
            }
            other => {
                let _ = send_json(
                    socket,
                    json!({
                        "type": "error",
                        "code": "unknown_frame",
                        "message": format!("unsupported frame `{other}`"),
                    }),
                )
                .await;
                // Keep the connection open — a malformed client
                // can recover without re-handshaking.
            }
        }
    }

    // Release the broadcast channel once this was the last peer watching.
    drop(peers);
    state.dispatcher.release(&session_id);
}

/// Handle one `op` frame in session mode. Debits the per-tenant
/// `Writes` budget, base64-decodes the payload, forwards to
/// [`SessionManager::apply`], and replies with an `op_ack`. On
/// failure (quota, decode, apply) sends a typed `error` frame
/// and returns `Ok(())` so the connection stays open — the
/// client can retry. `Err` signals a transport write failure
/// (the socket is dead).
async fn may_write_session(state: &AppState, caller: &WsCaller, page_id: &str) -> bool {
    if caller.is_admin {
        return true;
    }
    let Some(indexer) = state.indexer.as_ref().map(IndexerHandle::current) else {
        // Session-only gateway (indexer = None) has no page corpus / ACL to enforce.
        return true;
    };
    if let Some(draft_id) = crate::session::draft_id_of_key(page_id) {
        return matches!(
            indexer.get_draft(draft_id).await,
            Ok(Some(d)) if d.author == caller.subject()
        );
    }
    let acl_caller = caller.acl();
    let mode = if caller.companion_device_id.is_some() {
        crate::server::WriteAclMode::Enforce
    } else {
        state.write_acl_for(&acl_caller).for_page(page_id, "")
    };
    if mode == crate::server::WriteAclMode::Off {
        return true;
    }
    // Reuse HTTP's `session_write_allowed` (judges stored page markdown, never
    // transient mid-edit CRDT text) so WS and HTTP write-ACL parity is exact.
    let allowed = crate::mcp::session_write_allowed_bool(&indexer, &acl_caller, page_id).await;
    if !allowed && mode == crate::server::WriteAclMode::Log {
        tracing::warn!(
            subject = %caller.subject(), page_id,
            "write-ACL would deny WS session write/close (log mode) — allowing"
        );
        return true;
    }
    allowed
}

async fn handle_op<S>(
    socket: &mut S,
    state: &AppState,
    caller: &WsCaller,
    session_id: &str,
    frame: &Value,
    me: crate::live_dispatch::PeerId,
) -> Result<(), axum::Error>
where
    S: futures_util::Sink<Message, Error = axum::Error> + Unpin,
{
    let tenant_id = caller.tenant_id.as_str();
    // Quota first — mirrors the HTTP `apply_op` ordering in
    // `mcp.rs`: refuse before doing any work.
    if let Some(q) = state.quota.as_ref()
        && let Err(err) = q.try_consume(tenant_id, Dimension::Writes)
    {
        return send_json(socket, quota_error_frame(session_id, &err)).await;
    }

    let op_b64 = match frame.get("op").and_then(Value::as_str) {
        Some(s) => s,
        None => {
            return send_json(
                socket,
                json!({
                    "type": "error",
                    "code": "invalid_op",
                    "message": "`op` frame missing string `op` field",
                    "session": session_id,
                }),
            )
            .await;
        }
    };
    let op_bytes = match B64.decode(op_b64.as_bytes()) {
        Ok(b) => b,
        Err(e) => {
            return send_json(
                socket,
                json!({
                    "type": "error",
                    "code": "invalid_op",
                    "message": format!("`op` field is not valid base64: {e}"),
                    "session": session_id,
                }),
            )
            .await;
        }
    };

    // Attribute the op to the connection's verified principal (#357 /
    // CR-6). The WS path is where in-room co-editing actually happens, so
    // leaving it unattributed would hollow out the whole feature: the Loro
    // peer id in the payload names the tab, not the person at it.
    let mut op = Op::new(op_bytes);
    if let Some(p) = crate::mcp::stamped_principal(caller.subject()) {
        op = op.by(p);
    }
    let merged = match state.sessions.apply(session_id, op).await {
        Ok(v) => v,
        Err(e) => {
            return send_json(socket, session_error_frame(session_id, &e)).await;
        }
    };

    // Read current content so the client can render without
    // round-tripping. `current_content` returns `None` only when
    // the session id is gone — which would have made the
    // `apply` above fail too — so an empty string is the safe
    // fallback for the edge case where another transport closed
    // the session between the apply and the read.
    let content = state
        .sessions
        .current_content(session_id)
        .await
        .unwrap_or_default();

    // Fan out to the other peers on this session (#352). They receive
    // `peer_op` rather than `op_ack`: an ack answers "your write landed",
    // which is only true for the originator. The merged content rides along
    // so a peer can render without a round trip — the same courtesy the
    // sender's `op_ack` already extends.
    //
    // Published BEFORE the sender's ack, deliberately. By this point
    // `sessions.apply` has succeeded, so the edit is already part of the
    // document — suppressing the fan-out because the originator's socket
    // died would hide a committed edit from the peers who are still
    // connected, which is the worse failure. A sender that never receives
    // its `op_ack` has lost its transport and reconciles by re-reading, the
    // same path `resync_required` uses.
    state.dispatcher.publish(
        session_id,
        me,
        json!({
            "type": "peer_op",
            "session": session_id,
            "merged_version": merged.as_str(),
            "content": content,
            "op": op_b64,
        }),
    );

    send_json(
        socket,
        json!({
            "type": "op_ack",
            "session": session_id,
            "merged_version": merged.as_str(),
            "content": content,
            "conflicts": [],
            "issues": [],
        }),
    )
    .await
}

fn quota_error_frame(session_id: &str, err: &QuotaError) -> Value {
    let QuotaError::Exhausted {
        dimension,
        retry_after_ms,
    } = err;
    let dim = format!("{dimension:?}").to_lowercase();
    json!({
        "type": "error",
        "code": "quota_exhausted",
        "message": format!("quota exhausted on {dim}; retry after {retry_after_ms} ms"),
        "session": session_id,
        "dimension": dim,
        "retry_after_ms": retry_after_ms,
    })
}

fn session_error_frame(session_id: &str, err: &SessionError) -> Value {
    let code = match err {
        SessionError::UnknownSession(_) => "unknown_session",
        SessionError::AlreadyOpen(_) => "session_already_open",
        SessionError::LiveDoc(_) => "livedoc_error",
    };
    json!({
        "type": "error",
        "code": code,
        "message": err.to_string(),
        "session": session_id,
    })
}

#[derive(Debug)]
enum NextStop {
    ClientClosed,
    StreamEnded,
    ProtocolError(String),
}

/// Read the next JSON frame.
///
/// Generic over the stream so the presence-only loop (which owns the whole
/// `WebSocket`) and the session loop (which owns a `SplitStream` half, so it
/// can await broadcasts concurrently) share one implementation instead of
/// two that must agree about framing.
async fn next_json<S>(socket: &mut S) -> Result<Value, NextStop>
where
    S: futures_util::Stream<Item = Result<Message, axum::Error>> + Unpin,
{
    use futures_util::StreamExt as _;
    loop {
        let msg = match socket.next().await {
            Some(Ok(m)) => m,
            Some(Err(e)) => return Err(NextStop::ProtocolError(format!("ws read failed: {e}"))),
            None => return Err(NextStop::StreamEnded),
        };
        match msg {
            Message::Text(t) => {
                return serde_json::from_str(&t)
                    .map_err(|e| NextStop::ProtocolError(format!("frame is not valid JSON: {e}")));
            }
            Message::Binary(b) => {
                return serde_json::from_slice(&b).map_err(|e| {
                    NextStop::ProtocolError(format!("binary frame is not valid UTF-8 JSON: {e}"))
                });
            }
            Message::Close(_) => return Err(NextStop::ClientClosed),
            // Ping/Pong are handled transparently by the axum WS
            // extractor at the transport layer, but the message
            // is still surfaced here. Ignore and keep reading.
            Message::Ping(_) | Message::Pong(_) => continue,
        }
    }
}

async fn send_json<S>(socket: &mut S, value: Value) -> Result<(), axum::Error>
where
    S: futures_util::Sink<Message, Error = axum::Error> + Unpin,
{
    use futures_util::SinkExt as _;
    socket.send(Message::Text(value.to_string().into())).await
}

async fn close_if_auth_revoked<S>(socket: &mut S, state: &AppState, caller: &WsCaller) -> bool
where
    S: futures_util::Sink<Message, Error = axum::Error> + Unpin,
{
    if caller.stream_auth_ok(state) {
        return false;
    }
    let _ = send_json(
        socket,
        json!({
            "type": "error",
            "code": "unauthorized",
            "message": "stream authorization revoked or expired",
        }),
    )
    .await;
    close(socket).await;
    true
}

async fn close<S>(socket: &mut S)
where
    S: futures_util::Sink<Message, Error = axum::Error> + Unpin,
{
    use futures_util::SinkExt as _;
    let _ = socket.send(Message::Close(None)).await;
}

async fn close_with<S>(socket: &mut S, _stop: NextStop)
where
    S: futures_util::Sink<Message, Error = axum::Error> + Unpin,
{
    close(socket).await;
}

#[derive(Debug)]
enum Hello {
    PresenceOnly,
    /// `{ type: "hello", session: <id> }`. Carries the session id
    /// the M4.4 attach path will look up in the registry.
    Session(String),
    Malformed(String),
}

fn classify_hello(v: &Value) -> Hello {
    if v.get("type").and_then(Value::as_str) != Some("hello") {
        return Hello::Malformed("first frame must be `{type: \"hello\", …}`".to_owned());
    }
    if let Some(true) = v.get("presence_only").and_then(Value::as_bool) {
        return Hello::PresenceOnly;
    }
    if let Some(s) = v.get("session").and_then(Value::as_str) {
        return Hello::Session(s.to_owned());
    }
    Hello::Malformed("hello must set either `presence_only: true` or `session: <id>`".to_owned())
}
