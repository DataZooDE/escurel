//! Real-time MCP resource subscriptions (`resources/subscribe`,
//! `resources/unsubscribe`) and Streamable-HTTP `GET /mcp` SSE stream.
//!
//! Shares the exact same `event_push_allowed` ACL predicate as `/ws`
//! (`crate::ws::event_push_allowed`) so a subscriber never observes an update
//! notification for an inbox item or review event it may not read.

use std::collections::{HashMap, HashSet, VecDeque};
use std::convert::Infallible;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::extract::{RawQuery, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::response::sse::{Event, KeepAlive, Sse};
use escurel_index::EventKind;
use serde_json::{Value, json};
use tokio::sync::broadcast::error::RecvError;

use super::ui_resources::{
    INBOX_DRAFTS_URI, INBOX_PENDING_URI, RESOURCE_NOT_FOUND_CODE, is_subscribable_resource,
};
use super::{JsonRpcError, decode_query_component};
use crate::server::AppState;

/// Hard upper bound on live MCP sessions tracked per gateway.
const MAX_MCP_SESSIONS: usize = 1024;
/// Idle timeout after which an inactive MCP session is evicted.
const SESSION_IDLE_TTL: Duration = Duration::from_secs(3600);
/// SSE keepalive interval.
const SSE_KEEPALIVE_INTERVAL: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SessionOpError {
    NotFound,
    Forbidden,
}

#[derive(Debug)]
struct McpSession {
    subject: String,
    #[allow(dead_code)]
    tenant_id: String,
    subscriptions: HashSet<String>,
    last_seen: Instant,
}

/// Bounded, TTL-evicting in-memory store for MCP Streamable-HTTP sessions
/// and their `resources/subscribe` URI sets.
#[derive(Debug, Default)]
pub(crate) struct McpSessionStore {
    inner: Mutex<HashMap<String, McpSession>>,
}

impl McpSessionStore {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    fn evict_expired(map: &mut HashMap<String, McpSession>, now: Instant) {
        map.retain(|_, s| now.saturating_duration_since(s.last_seen) < SESSION_IDLE_TTL);
    }

    /// Mint a new session owned by `(subject, tenant_id)`.
    pub(crate) fn create_session(&self, subject: &str, tenant_id: &str) -> String {
        let now = Instant::now();
        let mut map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Self::evict_expired(&mut map, now);
        if map.len() >= MAX_MCP_SESSIONS
            && let Some(oldest_key) = map
                .iter()
                .min_by_key(|(_, s)| s.last_seen)
                .map(|(k, _)| k.clone())
        {
            map.remove(&oldest_key);
        }
        let id = format!("mcp_{}", ulid::Ulid::new());
        map.insert(
            id.clone(),
            McpSession {
                subject: subject.to_owned(),
                tenant_id: tenant_id.to_owned(),
                subscriptions: HashSet::new(),
                last_seen: now,
            },
        );
        id
    }

    /// Record a resource subscription for `session_id` (must belong to `subject`).
    pub(super) fn subscribe(
        &self,
        session_id: &str,
        subject: &str,
        uri: &str,
    ) -> Result<(), SessionOpError> {
        let now = Instant::now();
        let mut map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Self::evict_expired(&mut map, now);
        let session = map.get_mut(session_id).ok_or(SessionOpError::NotFound)?;
        if session.subject != subject {
            return Err(SessionOpError::Forbidden);
        }
        session.last_seen = now;
        session.subscriptions.insert(uri.to_owned());
        Ok(())
    }

    /// Remove a resource subscription for `session_id` (must belong to `subject`).
    pub(super) fn unsubscribe(
        &self,
        session_id: &str,
        subject: &str,
        uri: &str,
    ) -> Result<(), SessionOpError> {
        let now = Instant::now();
        let mut map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Self::evict_expired(&mut map, now);
        let session = map.get_mut(session_id).ok_or(SessionOpError::NotFound)?;
        if session.subject != subject {
            return Err(SessionOpError::Forbidden);
        }
        session.last_seen = now;
        session.subscriptions.remove(uri);
        Ok(())
    }

    /// Verify `session_id` exists and belongs to `subject`, refreshing `last_seen`.
    pub(super) fn verify_owner(
        &self,
        session_id: &str,
        subject: &str,
    ) -> Result<(), SessionOpError> {
        let now = Instant::now();
        let mut map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Self::evict_expired(&mut map, now);
        let session = map.get_mut(session_id).ok_or(SessionOpError::NotFound)?;
        if session.subject != subject {
            return Err(SessionOpError::Forbidden);
        }
        session.last_seen = now;
        Ok(())
    }

    /// Delete `session_id` if it exists and belongs to `subject` (Streamable-HTTP `DELETE /mcp`).
    pub(super) fn delete_session(
        &self,
        session_id: &str,
        subject: &str,
    ) -> Result<(), SessionOpError> {
        let now = Instant::now();
        let mut map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Self::evict_expired(&mut map, now);
        let session = map.get(session_id).ok_or(SessionOpError::NotFound)?;
        if session.subject != subject {
            return Err(SessionOpError::Forbidden);
        }
        map.remove(session_id);
        Ok(())
    }

    /// Snapshot the current subscribed URI set for `session_id`.
    pub(crate) fn subscriptions_for(&self, session_id: &str) -> HashSet<String> {
        let now = Instant::now();
        let mut map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Self::evict_expired(&mut map, now);
        match map.get_mut(session_id) {
            Some(s) => {
                s.last_seen = now;
                s.subscriptions.clone()
            }
            None => HashSet::new(),
        }
    }
}

/// Canonical session ownership key shared across `POST /mcp` (`initialize`,
/// `resources/subscribe`, `resources/unsubscribe`) and `GET /mcp` SSE.
pub(super) fn session_subject(principal: &crate::auth_gate::Principal) -> String {
    let subj = principal.subject();
    if subj.is_empty() {
        "anonymous".to_owned()
    } else {
        subj
    }
}

/// Extract a non-empty `Mcp-Session-Id` header value, if present.
pub(super) fn session_id_from_headers(headers: &HeaderMap) -> Option<String> {
    headers
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn validate_subscribable_uri(method: &str, params: &Value) -> Result<String, JsonRpcError> {
    let uri = params
        .get("uri")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            JsonRpcError::invalid_params(format!("{method} requires a non-empty string `uri`"))
        })?;
    if !is_subscribable_resource(uri) {
        return Err(JsonRpcError {
            code: RESOURCE_NOT_FOUND_CODE,
            message: format!("resource not found: `{uri}`"),
            data: Some(json!({ "uri": uri })),
        });
    }
    Ok(uri.to_owned())
}

fn session_err_to_rpc(err: SessionOpError, session_id: &str) -> JsonRpcError {
    match err {
        SessionOpError::NotFound => JsonRpcError {
            code: RESOURCE_NOT_FOUND_CODE,
            message: format!("MCP session not found: `{session_id}`"),
            data: Some(json!({ "code": "session_not_found", "retryable": false })),
        },
        SessionOpError::Forbidden => {
            JsonRpcError::forbidden("MCP session belongs to another caller".to_owned())
        }
    }
}

/// Handle MCP `resources/subscribe`.
pub(super) fn handle_subscribe(
    state: &AppState,
    session_id: Option<&str>,
    subject: &str,
    params: &Value,
) -> Result<Value, JsonRpcError> {
    let uri = validate_subscribable_uri("resources/subscribe", params)?;
    if let Some(sid) = session_id {
        state
            .mcp_sessions
            .subscribe(sid, subject, &uri)
            .map_err(|e| session_err_to_rpc(e, sid))?;
    }
    Ok(json!({}))
}

/// Handle MCP `resources/unsubscribe`.
pub(super) fn handle_unsubscribe(
    state: &AppState,
    session_id: Option<&str>,
    subject: &str,
    params: &Value,
) -> Result<Value, JsonRpcError> {
    let uri = validate_subscribable_uri("resources/unsubscribe", params)?;
    if let Some(sid) = session_id {
        state
            .mcp_sessions
            .unsubscribe(sid, subject, &uri)
            .map_err(|e| session_err_to_rpc(e, sid))?;
    }
    Ok(json!({}))
}

fn parse_query_uris(
    raw_query: Option<&str>,
) -> Result<Option<HashSet<String>>, (StatusCode, Value)> {
    let Some(q) = raw_query else {
        return Ok(None);
    };
    let mut uris = HashSet::new();
    for pair in q.split('&') {
        if pair.is_empty() {
            continue;
        }
        let Some((k, v)) = pair.split_once('=') else {
            if pair == "uri" {
                return Err((
                    StatusCode::BAD_REQUEST,
                    json!({
                        "error": "invalid_uri",
                        "message": "query parameter `uri` must be non-empty",
                    }),
                ));
            }
            continue;
        };
        let key = decode_query_component(k).map_err(|msg| {
            (
                StatusCode::BAD_REQUEST,
                json!({ "error": "invalid_query", "message": msg }),
            )
        })?;
        if key != "uri" {
            continue;
        }
        let decoded = decode_query_component(v).map_err(|msg| {
            (
                StatusCode::BAD_REQUEST,
                json!({ "error": "invalid_query", "message": msg }),
            )
        })?;
        if decoded.is_empty() {
            return Err((
                StatusCode::BAD_REQUEST,
                json!({
                    "error": "invalid_uri",
                    "message": "query parameter `uri` must be non-empty",
                }),
            ));
        }
        if !is_subscribable_resource(&decoded) {
            return Err((
                StatusCode::NOT_FOUND,
                json!({
                    "error": "resource_not_found",
                    "message": format!("resource not found: `{decoded}`"),
                    "uri": decoded,
                }),
            ));
        }
        uris.insert(decoded);
    }
    Ok((!uris.is_empty()).then_some(uris))
}

fn updated_event(uri: &str) -> Event {
    let payload = json!({
        "jsonrpc": "2.0",
        "method": "notifications/resources/updated",
        "params": { "uri": uri },
    });
    Event::default().event("message").data(payload.to_string())
}

fn default_inbox_uris() -> HashSet<String> {
    HashSet::from([INBOX_PENDING_URI.to_owned(), INBOX_DRAFTS_URI.to_owned()])
}

struct SseState {
    app: AppState,
    caller: crate::ws::WsCaller,
    session_id: Option<String>,
    static_uris: Option<HashSet<String>>,
    events_rx: Option<tokio::sync::broadcast::Receiver<std::sync::Arc<escurel_index::EventInfo>>>,
    assigned_rx: Option<tokio::sync::broadcast::Receiver<std::sync::Arc<escurel_index::EventInfo>>>,
    pending: VecDeque<Event>,
}

impl SseState {
    fn active_uris(&self) -> HashSet<String> {
        if let Some(uris) = &self.static_uris {
            return uris.clone();
        }
        match &self.session_id {
            Some(sid) => self.app.mcp_sessions.subscriptions_for(sid),
            None => default_inbox_uris(),
        }
    }

    fn enqueue_lagged(&mut self) {
        let active = self.active_uris();
        for uri in [INBOX_PENDING_URI, INBOX_DRAFTS_URI] {
            if active.contains(uri) {
                self.pending.push_back(updated_event(uri));
            }
        }
    }
}

/// Streamable-HTTP `GET /mcp` SSE endpoint delivering ACL-filtered
/// `notifications/resources/updated` frames.
pub(crate) async fn mcp_sse(
    State(state): State<AppState>,
    RawQuery(raw_query): RawQuery,
    headers: HeaderMap,
) -> axum::response::Response {
    // 1. Auth gate (401/403 before stream starts).
    let principal = match crate::auth_gate::authenticate(&state, &headers).await {
        Ok(p) => p,
        Err(resp) => return resp,
    };
    if let Some(refused) = crate::role_gate::surface_refusal(&state, &principal, "/mcp") {
        return refused;
    }

    // 2. Suspend gate — mirrors POST /mcp and GET /ws.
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

    // 3. Optional session ownership check.
    let session_id = session_id_from_headers(&headers);
    let subject = session_subject(&principal);
    if let Some(sid) = session_id.as_deref()
        && let Err(err) = state.mcp_sessions.verify_owner(sid, &subject)
    {
        return match err {
            SessionOpError::NotFound => (
                StatusCode::NOT_FOUND,
                axum::Json(json!({
                    "error": "session_not_found",
                    "message": format!("MCP session not found: `{sid}`"),
                })),
            )
                .into_response(),
            SessionOpError::Forbidden => (
                StatusCode::FORBIDDEN,
                axum::Json(json!({
                    "error": "forbidden",
                    "message": "MCP session belongs to another caller",
                })),
            )
                .into_response(),
        };
    }

    // 4. Optional `?uri=...` filter; otherwise use live session subs (or both inbox URIs when stateless).
    let query_uris = match parse_query_uris(raw_query.as_deref()) {
        Ok(u) => u,
        Err((status, body)) => return (status, axum::Json(body)).into_response(),
    };
    let static_uris = match (query_uris, session_id.as_deref()) {
        (Some(uris), _) => Some(uris),
        (None, Some(_)) => None,
        (None, None) => Some(default_inbox_uris()),
    };

    let caller = crate::ws::WsCaller::from_principal(&state, &principal);
    let events_rx = Some(state.events_tx.subscribe());
    let assigned_rx = Some(state.assigned_tx.subscribe());

    let sse_state = SseState {
        app: state,
        caller,
        session_id,
        static_uris,
        events_rx,
        assigned_rx,
        pending: VecDeque::new(),
    };

    let stream = futures_util::stream::unfold(sse_state, |mut st| async move {
        let mut auth_tick = tokio::time::interval(Duration::from_millis(250));
        auth_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        auth_tick.tick().await;
        loop {
            if !st.caller.stream_auth_ok(&st.app) {
                return None;
            }
            if let Some(ev) = st.pending.pop_front() {
                return Some((Ok::<Event, Infallible>(ev), st));
            }
            if st.events_rx.is_none() && st.assigned_rx.is_none() {
                return None;
            }
            enum BusMsg {
                Event(Result<std::sync::Arc<escurel_index::EventInfo>, RecvError>),
                Assigned(Result<std::sync::Arc<escurel_index::EventInfo>, RecvError>),
                AuthTick,
            }
            let msg = tokio::select! {
                _ = auth_tick.tick() => BusMsg::AuthTick,
                res = async {
                    st.events_rx
                        .as_mut()
                        .expect("arm gated on events_rx.is_some()")
                        .recv()
                        .await
                }, if st.events_rx.is_some() => BusMsg::Event(res),
                res = async {
                    st.assigned_rx
                        .as_mut()
                        .expect("arm gated on assigned_rx.is_some()")
                        .recv()
                        .await
                }, if st.assigned_rx.is_some() => BusMsg::Assigned(res),
            };
            if !st.caller.stream_auth_ok(&st.app) {
                return None;
            }
            match msg {
                BusMsg::AuthTick => continue,
                BusMsg::Event(Ok(ev)) => {
                    let candidates: &[&str] = if ev.label_skill == "escurel:review" {
                        &[INBOX_PENDING_URI, INBOX_DRAFTS_URI]
                    } else if ev.kind == EventKind::User && ev.status == "inbox" {
                        &[INBOX_PENDING_URI]
                    } else {
                        &[]
                    };
                    if candidates.is_empty() {
                        continue;
                    }
                    let active = st.active_uris();
                    let matching: Vec<&str> = candidates
                        .iter()
                        .copied()
                        .filter(|uri| active.contains(*uri))
                        .collect();
                    if matching.is_empty() {
                        continue;
                    }
                    if crate::ws::event_push_allowed(&st.app, &st.caller, &ev).await {
                        for uri in matching {
                            st.pending.push_back(updated_event(uri));
                        }
                    }
                }
                BusMsg::Event(Err(RecvError::Lagged(_))) => {
                    st.enqueue_lagged();
                }
                BusMsg::Event(Err(RecvError::Closed)) => {
                    st.events_rx = None;
                }
                BusMsg::Assigned(Ok(ev)) => {
                    let active = st.active_uris();
                    if !active.contains(INBOX_PENDING_URI) {
                        continue;
                    }
                    if crate::ws::event_push_allowed(&st.app, &st.caller, &ev).await {
                        st.pending.push_back(updated_event(INBOX_PENDING_URI));
                    }
                }
                BusMsg::Assigned(Err(RecvError::Lagged(_))) => {
                    st.enqueue_lagged();
                }
                BusMsg::Assigned(Err(RecvError::Closed)) => {
                    st.assigned_rx = None;
                }
            }
        }
    });

    Sse::new(stream)
        .keep_alive(
            KeepAlive::new()
                .interval(SSE_KEEPALIVE_INTERVAL)
                .text("keepalive"),
        )
        .into_response()
}

/// Streamable-HTTP `DELETE /mcp` session termination endpoint: authenticates
/// the caller, enforces ownership on `Mcp-Session-Id`, and evicts the session
/// from [`McpSessionStore`] (`204 No Content`).
pub(crate) async fn mcp_delete(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> axum::response::Response {
    let resp = mcp_delete_inner(&state, &headers).await;
    state.metrics.inc_request("/mcp", resp.status().as_u16());
    resp
}

async fn mcp_delete_inner(state: &AppState, headers: &HeaderMap) -> axum::response::Response {
    let principal = match crate::auth_gate::authenticate(state, headers).await {
        Ok(p) => p,
        Err(resp) => return resp,
    };
    if let Some(refused) = crate::role_gate::surface_refusal(state, &principal, "/mcp") {
        return refused;
    }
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
    let Some(sid) = session_id_from_headers(headers) else {
        return (
            StatusCode::BAD_REQUEST,
            axum::Json(json!({
                "error": "missing_session_id",
                "message": "Mcp-Session-Id header is required",
            })),
        )
            .into_response();
    };
    let subject = session_subject(&principal);
    match state.mcp_sessions.delete_session(&sid, &subject) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(SessionOpError::NotFound) => (
            StatusCode::NOT_FOUND,
            axum::Json(json!({
                "error": "session_not_found",
                "message": format!("MCP session not found: `{sid}`"),
            })),
        )
            .into_response(),
        Err(SessionOpError::Forbidden) => (
            StatusCode::FORBIDDEN,
            axum::Json(json!({
                "error": "forbidden",
                "message": "MCP session belongs to another caller",
            })),
        )
            .into_response(),
    }
}
