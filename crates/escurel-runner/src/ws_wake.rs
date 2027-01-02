//! Push-first WebSocket wake subscriber for `escurel-runner`.
//!
//! Connects to `<gateway_url>/ws` (or `<gateway_url>/w/<workspace>/ws`),
//! authenticates with the runner's `TokenSource` bearer, sends the presence-only
//! `hello` + `event_subscribe` (`include_system: true`), and wakes the runner's
//! `poll_loop`, `promotion_tail_loop`, and `control_tail_loop` immediately on
//! incoming frames.

use std::ops::ControlFlow;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use futures_util::{SinkExt as _, StreamExt as _};
use serde_json::{Value, json};
use tokio::sync::Notify;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest as _;
use tokio_tungstenite::tungstenite::http::HeaderValue;

pub(crate) const INITIAL_BACKOFF: Duration = Duration::from_millis(500);
pub(crate) const MAX_BACKOFF: Duration = Duration::from_secs(30);
const STABLE_SESSION_THRESHOLD: Duration = Duration::from_secs(5);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const CLOSE_TIMEOUT: Duration = Duration::from_millis(200);

/// Generation-tracked wake primitive for one push-driven loop.
///
/// Pairing monotonic `requested` / `completed` counters with
/// `Notify::notify_waiters()` (which stores no permit) guarantees:
/// - a wake arriving before a loop's first tick or while a tick is in flight
///   is never lost (`requested > completed` triggers an immediate catch-up tick);
/// - once a tick started at `begin_tick() == r` finishes via `finish_tick(r)`
///   and no newer wake arrived (`completed == requested`), there is no stale
///   stored permit that could cause an unexpected extra poll during idle time.
pub(crate) struct WakeSlot {
    requested: AtomicU64,
    completed: AtomicU64,
    notify: Notify,
}

impl WakeSlot {
    pub(crate) fn new() -> Self {
        Self {
            requested: AtomicU64::new(0),
            completed: AtomicU64::new(0),
            notify: Notify::new(),
        }
    }

    pub(crate) fn wake(&self) {
        self.requested.fetch_add(1, Ordering::SeqCst);
        self.notify.notify_waiters();
    }

    /// Snapshot the current wake generation before executing a poll tick.
    pub(crate) fn begin_tick(&self) -> u64 {
        self.requested.load(Ordering::SeqCst)
    }

    /// Record that the poll tick covering `seq` has completed.
    pub(crate) fn finish_tick(&self, seq: u64) {
        self.completed.fetch_max(seq, Ordering::SeqCst);
    }

    /// Whether a wake arrived after the most recent completed tick began.
    pub(crate) fn has_pending(&self) -> bool {
        let completed = self.completed.load(Ordering::SeqCst);
        let requested = self.requested.load(Ordering::SeqCst);
        requested > completed
    }

    /// Read `(requested, completed)` loading `completed` before `requested` so
    /// `completed >= requested` cannot observe a false-positive quiesced state
    /// across a concurrent `wake()`.
    pub(crate) fn counts(&self) -> (u64, u64) {
        let completed = self.completed.load(Ordering::SeqCst);
        let requested = self.requested.load(Ordering::SeqCst);
        (requested, completed)
    }

    #[cfg(test)]
    pub(crate) async fn wait_next(&self) {
        loop {
            let fut = self.notify.notified();
            tokio::pin!(fut);
            fut.as_mut().enable();
            let seq = self.begin_tick();
            if seq > self.completed.load(Ordering::SeqCst) {
                self.finish_tick(seq);
                return;
            }
            fut.await;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WakeSnapshot {
    pub(crate) subscribed: bool,
    pub(crate) ack_count: u64,
    pub(crate) frames_received: u64,
    pub(crate) inbox_requested: u64,
    pub(crate) inbox_completed: u64,
    pub(crate) review_requested: u64,
    pub(crate) review_completed: u64,
    pub(crate) control_requested: u64,
    pub(crate) control_completed: u64,
}

impl WakeSnapshot {
    /// True once an active WS session has received `event_subscribe_ack` AND
    /// every push-driven loop has completed a tick covering all wakes issued
    /// so far (including the post-ack catch-up wake).
    pub(crate) fn quiesced(&self) -> bool {
        self.subscribed
            && self.ack_count > 0
            && self.inbox_completed >= self.inbox_requested
            && self.review_completed >= self.review_requested
            && self.control_completed >= self.control_requested
    }
}

#[derive(Clone)]
pub(crate) struct WakeSignals {
    pub(crate) inbox: Arc<WakeSlot>,
    pub(crate) review: Arc<WakeSlot>,
    pub(crate) control: Arc<WakeSlot>,
    subscribed: Arc<AtomicBool>,
    ack_count: Arc<AtomicU64>,
    frames_received: Arc<AtomicU64>,
}

impl WakeSignals {
    pub(crate) fn new() -> Self {
        Self {
            inbox: Arc::new(WakeSlot::new()),
            review: Arc::new(WakeSlot::new()),
            control: Arc::new(WakeSlot::new()),
            subscribed: Arc::new(AtomicBool::new(false)),
            ack_count: Arc::new(AtomicU64::new(0)),
            frames_received: Arc::new(AtomicU64::new(0)),
        }
    }

    pub(crate) fn wake_all(&self) {
        self.inbox.wake();
        self.review.wake();
        self.control.wake();
    }

    pub(crate) fn dispatch(&self, target: WakeTarget) {
        match target {
            WakeTarget::None => {}
            WakeTarget::Inbox => self.inbox.wake(),
            WakeTarget::Review => self.review.wake(),
            WakeTarget::Control => self.control.wake(),
            WakeTarget::All => self.wake_all(),
        }
    }

    /// Mark an `event_subscribe_ack` processed. Must be called *after*
    /// `dispatch(WakeTarget::All)` so any reader observing `subscribed == true`
    /// and the incremented `ack_count` is guaranteed to see the incremented
    /// `requested` counters across all three loops.
    pub(crate) fn mark_subscribed(&self) {
        self.ack_count.fetch_add(1, Ordering::SeqCst);
        self.subscribed.store(true, Ordering::SeqCst);
    }

    pub(crate) fn mark_disconnected(&self) {
        self.subscribed.store(false, Ordering::SeqCst);
    }

    pub(crate) fn note_frame_received(&self) {
        self.frames_received.fetch_add(1, Ordering::SeqCst);
    }

    pub(crate) fn snapshot(&self) -> WakeSnapshot {
        // Load `frames_received`, `subscribed`, and `ack_count` BEFORE slot
        // counts (mirroring `handle_json_frame`'s dispatch -> mark_subscribed
        // -> note_frame_received order) so observing a new frame or ack
        // implies the matching `requested` increments are already visible.
        let frames_received = self.frames_received.load(Ordering::SeqCst);
        let subscribed = self.subscribed.load(Ordering::SeqCst);
        let ack_count = self.ack_count.load(Ordering::SeqCst);
        let (inbox_requested, inbox_completed) = self.inbox.counts();
        let (review_requested, review_completed) = self.review.counts();
        let (control_requested, control_completed) = self.control.counts();
        WakeSnapshot {
            subscribed,
            ack_count,
            frames_received,
            inbox_requested,
            inbox_completed,
            review_requested,
            review_completed,
            control_requested,
            control_completed,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WakeTarget {
    None,
    Inbox,
    Review,
    Control,
    All,
}

/// Convert the runner's HTTP(S) gateway base URL to its WebSocket endpoint URL.
///
/// Examples:
/// - `http://127.0.0.1:8080/w/personal` -> `ws://127.0.0.1:8080/w/personal/ws`
/// - `https://host/w/ws/` -> `wss://host/w/ws/ws`
/// - `http://127.0.0.1:18420` -> `ws://127.0.0.1:18420/ws`
pub(crate) fn ws_url_from_gateway_url(gateway_url: &str) -> Result<String, String> {
    let mut url = reqwest::Url::parse(gateway_url.trim())
        .map_err(|e| format!("invalid gateway URL `{gateway_url}`: {e}"))?;
    match url.scheme() {
        "http" => {
            url.set_scheme("ws")
                .map_err(|()| "failed to switch scheme http -> ws".to_owned())?;
        }
        "https" => {
            url.set_scheme("wss")
                .map_err(|()| "failed to switch scheme https -> wss".to_owned())?;
        }
        "ws" | "wss" => {}
        other => return Err(format!("unsupported gateway URL scheme `{other}`")),
    }
    url.set_query(None);
    url.set_fragment(None);
    let base_path = url.path().trim_end_matches('/').to_owned();
    url.set_path(&format!("{base_path}/ws"));
    Ok(url.into())
}

/// Route a decoded gateway WebSocket frame to the loop(s) that must wake.
pub(crate) fn classify_ws_frame(frame: &Value) -> WakeTarget {
    match frame.get("type").and_then(Value::as_str) {
        Some("event_subscribe_ack") | Some("event_lagged") => WakeTarget::All,
        Some("event") => {
            let Some(ev) = frame.get("event") else {
                return WakeTarget::None;
            };
            let label = ev.get("label_skill").and_then(Value::as_str);
            let kind = ev.get("kind").and_then(Value::as_str);
            match label {
                Some("escurel:review") => WakeTarget::Review,
                Some("escurel:run-control") => WakeTarget::Control,
                // Bookkeeping under `escurel:*` (`escurel:run`, `escurel:runner-status`,
                // `escurel:run-control-result`, `escurel:operation-status`, ...) never
                // appears in `list_inbox`; ignoring it avoids self-induced idle wakeups.
                Some(l) if l.starts_with("escurel:") => WakeTarget::None,
                // Non-reserved `kind: system` events are also excluded from `list_inbox`.
                _ if kind == Some("system") => WakeTarget::None,
                _ => WakeTarget::Inbox,
            }
        }
        Some("event_assigned") => match frame.get("status").and_then(Value::as_str) {
            Some("inbox") => WakeTarget::Inbox,
            _ => WakeTarget::None,
        },
        _ => WakeTarget::None,
    }
}

/// Exponential backoff step, doubling up to `max`.
pub(crate) fn next_backoff(current: Duration, max: Duration) -> Duration {
    current.saturating_mul(2).min(max)
}

/// Wait until shutdown (`draining` flag + `shutdown` notify) fires.
/// Uses `Notified::enable()` before re-checking `draining` to eliminate lost-wakeup races.
pub(crate) async fn wait_shutdown(draining: &AtomicBool, shutdown: &Notify) {
    if draining.load(Ordering::Acquire) {
        return;
    }
    let notified = shutdown.notified();
    tokio::pin!(notified);
    notified.as_mut().enable();
    if draining.load(Ordering::Acquire) {
        return;
    }
    notified.await;
}

/// Wait until `sleep_dur` elapses, `wake` is signalled, or shutdown is signalled.
///
/// Returns `true` when the loop should execute its next tick, or `false` when
/// `draining` is active and the loop must terminate cleanly.
pub(crate) async fn wait_for_wake_or_shutdown(
    sleep_dur: Duration,
    wake: &WakeSlot,
    draining: &AtomicBool,
    shutdown: &Notify,
) -> bool {
    if draining.load(Ordering::Acquire) {
        return false;
    }
    if wake.has_pending() {
        return !draining.load(Ordering::Acquire);
    }
    let shutdown_fut = shutdown.notified();
    tokio::pin!(shutdown_fut);
    shutdown_fut.as_mut().enable();
    if draining.load(Ordering::Acquire) {
        return false;
    }
    let wake_fut = wake.notify.notified();
    tokio::pin!(wake_fut);
    wake_fut.as_mut().enable();
    if wake.has_pending() {
        return !draining.load(Ordering::Acquire);
    }
    tokio::select! {
        _ = &mut shutdown_fut => false,
        _ = tokio::time::sleep(sleep_dur) => !draining.load(Ordering::Acquire),
        _ = &mut wake_fut => !draining.load(Ordering::Acquire),
    }
}

/// Resilient background WebSocket subscriber that wakes `poll_loop`,
/// `promotion_tail_loop`, and `control_tail_loop` immediately on gateway push
/// frames and triggers catch-up wakes on initial subscribe ack, reconnect, and
/// `event_lagged`.
pub(crate) async fn ws_wake_loop(
    gateway_url: String,
    tokens: Arc<escurel_runner_core::TokenSource>,
    wakes: WakeSignals,
    draining: Arc<AtomicBool>,
    shutdown: Arc<Notify>,
    config_path: Option<std::path::PathBuf>,
) {
    let ws_url = match ws_url_from_gateway_url(&gateway_url) {
        Ok(u) => u,
        Err(e) => {
            tracing::warn!(
                target: "escurel_runner",
                gateway = %gateway_url,
                error = %e,
                "ws wake subscriber disabled: invalid gateway URL (falling back to polling)"
            );
            return;
        }
    };
    tracing::info!(
        target: "escurel_runner",
        ws_url = %ws_url,
        "ws wake subscriber started"
    );

    let mut backoff = INITIAL_BACKOFF;
    let mut attempt: u64 = 0;

    loop {
        if draining.load(Ordering::Acquire) {
            tracing::info!(target: "escurel_runner", "ws wake subscriber stopping (drain)");
            return;
        }

        attempt += 1;
        let sub_id = format!("runner-wake-{attempt}");
        let acked_at = run_one_ws_session(
            &ws_url,
            &sub_id,
            &tokens,
            &wakes,
            &draining,
            &shutdown,
            config_path.as_deref(),
        )
        .await;
        wakes.mark_disconnected();

        if draining.load(Ordering::Acquire) {
            tracing::info!(target: "escurel_runner", "ws wake subscriber stopping (drain)");
            return;
        }

        if acked_at.is_some_and(|at| at.elapsed() >= STABLE_SESSION_THRESHOLD) {
            backoff = INITIAL_BACKOFF;
        }
        let wait = backoff;
        backoff = next_backoff(backoff, MAX_BACKOFF);

        tracing::debug!(
            target: "escurel_runner",
            ws_url = %ws_url,
            backoff_ms = wait.as_millis() as u64,
            "ws wake subscriber reconnecting after backoff"
        );

        tokio::select! {
            _ = wait_shutdown(&draining, &shutdown) => {
                tracing::info!(target: "escurel_runner", "ws wake subscriber stopping (drain)");
                return;
            }
            _ = tokio::time::sleep(wait) => {}
        }
    }
}

async fn run_one_ws_session(
    ws_url: &str,
    sub_id: &str,
    tokens: &escurel_runner_core::TokenSource,
    wakes: &WakeSignals,
    draining: &AtomicBool,
    shutdown: &Notify,
    config_path: Option<&std::path::Path>,
) -> Option<Instant> {
    let token = match tokens.current() {
        Ok(t) => t,
        Err(e) => {
            tracing::warn!(
                target: "escurel_runner",
                error = %e,
                "ws wake could not obtain gateway bearer; will retry"
            );
            return None;
        }
    };

    let mut request = match ws_url.into_client_request() {
        Ok(req) => req,
        Err(e) => {
            tracing::warn!(
                target: "escurel_runner",
                ws_url = %ws_url,
                error = %e,
                "ws wake could not build upgrade request; will retry"
            );
            return None;
        }
    };

    if !token.is_empty() {
        let header = match HeaderValue::from_str(&format!("Bearer {token}")) {
            Ok(v) => v,
            Err(_) => {
                tracing::warn!(
                    target: "escurel_runner",
                    "ws wake bearer token contains invalid HTTP header bytes; will retry"
                );
                return None;
            }
        };
        request.headers_mut().insert("authorization", header);
    }

    let proxy_cfg = match escurel_net::load_effective_proxy_config(config_path, None, None) {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!(
                target: "escurel_runner",
                ws_url = %ws_url,
                error = %e,
                "ws wake proxy configuration invalid; will retry"
            );
            return None;
        }
    };

    let (stream, _resp) = tokio::select! {
        _ = wait_shutdown(draining, shutdown) => return None,
        res = escurel_net::connect_ws_with_proxy(request, &proxy_cfg, CONNECT_TIMEOUT) => match res {
            Ok(pair) => pair,
            Err(e) => {
                tracing::warn!(
                    target: "escurel_runner",
                    ws_url = %ws_url,
                    error = %e,
                    "ws wake connect failed; will retry"
                );
                return None;
            }
        }
    };

    let (mut writer, mut reader) = stream.split();

    let hello = json!({
        "type": "hello",
        "presence_only": true,
    });
    let subscribe = json!({
        "type": "event_subscribe",
        "subscription_id": sub_id,
        "include_system": true,
    });

    for frame in [hello, subscribe] {
        let send_res = tokio::select! {
            _ = wait_shutdown(draining, shutdown) => return None,
            res = writer.send(Message::Text(frame.to_string())) => res,
        };
        if let Err(e) = send_res {
            tracing::warn!(
                target: "escurel_runner",
                ws_url = %ws_url,
                error = %e,
                "ws wake handshake send failed; reconnecting"
            );
            return None;
        }
    }

    let mut acked_at: Option<Instant> = None;
    loop {
        let next = tokio::select! {
            _ = wait_shutdown(draining, shutdown) => {
                let _ = tokio::time::timeout(CLOSE_TIMEOUT, writer.send(Message::Close(None))).await;
                return acked_at;
            }
            msg = reader.next() => msg,
        };

        match next {
            Some(Ok(Message::Text(text))) => match serde_json::from_str::<Value>(&text) {
                Ok(frame) => {
                    if handle_json_frame(&frame, ws_url, sub_id, wakes, &mut acked_at).is_break() {
                        let _ =
                            tokio::time::timeout(CLOSE_TIMEOUT, writer.send(Message::Close(None)))
                                .await;
                        break;
                    }
                }
                Err(e) => {
                    tracing::debug!(
                        target: "escurel_runner",
                        error = %e,
                        "ws wake ignoring non-JSON text frame"
                    );
                }
            },
            Some(Ok(Message::Binary(bytes))) => {
                if let Ok(frame) = serde_json::from_slice::<Value>(&bytes)
                    && handle_json_frame(&frame, ws_url, sub_id, wakes, &mut acked_at).is_break()
                {
                    let _ = tokio::time::timeout(CLOSE_TIMEOUT, writer.send(Message::Close(None)))
                        .await;
                    break;
                }
            }
            Some(Ok(Message::Ping(payload))) => {
                let pong = tokio::select! {
                    _ = wait_shutdown(draining, shutdown) => return acked_at,
                    res = writer.send(Message::Pong(payload)) => res,
                };
                if pong.is_err() {
                    break;
                }
            }
            Some(Ok(Message::Pong(_))) | Some(Ok(Message::Frame(_))) => {}
            Some(Ok(Message::Close(_))) | None => {
                tracing::info!(
                    target: "escurel_runner",
                    ws_url = %ws_url,
                    "ws wake stream closed; reconnecting"
                );
                break;
            }
            Some(Err(e)) => {
                tracing::warn!(
                    target: "escurel_runner",
                    ws_url = %ws_url,
                    error = %e,
                    "ws wake stream error; reconnecting"
                );
                break;
            }
        }
    }

    acked_at
}

fn handle_json_frame(
    frame: &Value,
    ws_url: &str,
    sub_id: &str,
    wakes: &WakeSignals,
    acked_at: &mut Option<Instant>,
) -> ControlFlow<()> {
    let frame_type = frame.get("type").and_then(Value::as_str);
    match frame_type {
        Some("event_subscribe_ack") => {
            *acked_at = Some(Instant::now());
            tracing::info!(
                target: "escurel_runner",
                ws_url = %ws_url,
                subscription_id = %sub_id,
                "ws wake subscription active"
            );
        }
        Some("event_lagged") => {
            let skipped = frame.get("skipped").and_then(Value::as_u64).unwrap_or(0);
            tracing::warn!(
                target: "escurel_runner",
                ws_url = %ws_url,
                skipped,
                "ws wake fell behind gateway event stream; triggering catch-up wake"
            );
        }
        Some("error") => {
            let code = frame.get("code").and_then(Value::as_str).unwrap_or("");
            let message = frame.get("message").and_then(Value::as_str).unwrap_or("");
            let should_reconnect = acked_at.is_none()
                || matches!(
                    code,
                    "invalid_subscription" | "forbidden" | "invalid_hello" | "protocol_error"
                );
            tracing::warn!(
                target: "escurel_runner",
                ws_url = %ws_url,
                code,
                message,
                reconnecting = should_reconnect,
                "ws wake received server error frame"
            );
            if should_reconnect {
                // Force exponential backoff rather than treating a fatally rejected
                // session as stable.
                *acked_at = None;
                wakes.mark_disconnected();
                wakes.note_frame_received();
                return ControlFlow::Break(());
            }
        }
        _ => {}
    }
    wakes.dispatch(classify_ws_frame(frame));
    if frame_type == Some("event_subscribe_ack") {
        wakes.mark_subscribed();
    }
    wakes.note_frame_received();
    ControlFlow::Continue(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn converts_gateway_urls_to_ws_endpoints() {
        assert_eq!(
            ws_url_from_gateway_url("http://127.0.0.1:8080/w/personal").unwrap(),
            "ws://127.0.0.1:8080/w/personal/ws"
        );
        assert_eq!(
            ws_url_from_gateway_url("https://host/w/ws/").unwrap(),
            "wss://host/w/ws/ws"
        );
        assert_eq!(
            ws_url_from_gateway_url("http://127.0.0.1:18420").unwrap(),
            "ws://127.0.0.1:18420/ws"
        );
        assert_eq!(
            ws_url_from_gateway_url("http://127.0.0.1:18420/").unwrap(),
            "ws://127.0.0.1:18420/ws"
        );
        assert_eq!(
            ws_url_from_gateway_url("https://example.com:8443/w/team").unwrap(),
            "wss://example.com:8443/w/team/ws"
        );
        assert_eq!(
            ws_url_from_gateway_url("http://[::1]:18420/w/personal/").unwrap(),
            "ws://[::1]:18420/w/personal/ws"
        );
        assert_eq!(
            ws_url_from_gateway_url("ws://127.0.0.1:8080/w/personal").unwrap(),
            "ws://127.0.0.1:8080/w/personal/ws"
        );
        assert_eq!(
            ws_url_from_gateway_url("wss://host/w/ws/").unwrap(),
            "wss://host/w/ws/ws"
        );
        assert!(ws_url_from_gateway_url("ftp://host/w/personal").is_err());
        assert!(ws_url_from_gateway_url("not-a-url").is_err());
    }

    #[test]
    fn classifies_ws_frames_to_expected_wake_targets() {
        assert_eq!(
            classify_ws_frame(&json!({
                "type": "event_subscribe_ack",
                "subscription_id": "runner-wake"
            })),
            WakeTarget::All
        );
        assert_eq!(
            classify_ws_frame(&json!({
                "type": "event_lagged",
                "subscription_id": "runner-wake",
                "skipped": 5
            })),
            WakeTarget::All
        );
        assert_eq!(
            classify_ws_frame(&json!({
                "type": "event",
                "event": {
                    "event_id": "REV-1",
                    "kind": "system",
                    "label_skill": "escurel:review",
                    "title": "draft-promoted"
                }
            })),
            WakeTarget::Review
        );
        assert_eq!(
            classify_ws_frame(&json!({
                "type": "event",
                "event": {
                    "event_id": "CTL-1",
                    "kind": "system",
                    "label_skill": "escurel:run-control",
                    "title": "cancel"
                }
            })),
            WakeTarget::Control
        );
        assert_eq!(
            classify_ws_frame(&json!({
                "type": "event",
                "event": {
                    "event_id": "EVT-1",
                    "kind": "user",
                    "label_skill": "note",
                    "status": "inbox"
                }
            })),
            WakeTarget::Inbox
        );
        // Self-emitted runner/system bookkeeping events must NOT cause spurious inbox polls.
        assert_eq!(
            classify_ws_frame(&json!({
                "type": "event",
                "event": {
                    "event_id": "RUN-1",
                    "kind": "system",
                    "label_skill": "escurel:run"
                }
            })),
            WakeTarget::None
        );
        assert_eq!(
            classify_ws_frame(&json!({
                "type": "event",
                "event": {
                    "event_id": "STAT-1",
                    "kind": "system",
                    "label_skill": "escurel:runner-status"
                }
            })),
            WakeTarget::None
        );
        assert_eq!(
            classify_ws_frame(&json!({
                "type": "event",
                "event": {
                    "event_id": "RES-1",
                    "kind": "system",
                    "label_skill": "escurel:run-control-result"
                }
            })),
            WakeTarget::None
        );
        assert_eq!(
            classify_ws_frame(&json!({
                "type": "event",
                "event": {
                    "event_id": "SYS-1",
                    "kind": "system",
                    "label_skill": "note"
                }
            })),
            WakeTarget::None
        );
        // Processed/dismissed event_assigned frames do not add inbox work.
        assert_eq!(
            classify_ws_frame(&json!({
                "type": "event_assigned",
                "event_id": "EVT-1",
                "status": "processed"
            })),
            WakeTarget::None
        );
        assert_eq!(
            classify_ws_frame(&json!({
                "type": "event_assigned",
                "event_id": "EVT-2",
                "status": "inbox"
            })),
            WakeTarget::Inbox
        );
    }

    #[test]
    fn backoff_doubles_and_caps_at_max() {
        let mut d = INITIAL_BACKOFF;
        assert_eq!(d, Duration::from_millis(500));
        d = next_backoff(d, MAX_BACKOFF);
        assert_eq!(d, Duration::from_secs(1));
        d = next_backoff(d, MAX_BACKOFF);
        assert_eq!(d, Duration::from_secs(2));
        d = next_backoff(d, MAX_BACKOFF);
        assert_eq!(d, Duration::from_secs(4));
        d = next_backoff(d, MAX_BACKOFF);
        assert_eq!(d, Duration::from_secs(8));
        d = next_backoff(d, MAX_BACKOFF);
        assert_eq!(d, Duration::from_secs(16));
        d = next_backoff(d, MAX_BACKOFF);
        assert_eq!(d, Duration::from_secs(30));
        d = next_backoff(d, MAX_BACKOFF);
        assert_eq!(d, Duration::from_secs(30));
    }

    #[tokio::test]
    async fn ws_wake_loop_reconnects_and_exits_promptly_on_draining() {
        use axum::Router;
        use axum::extract::State;
        use axum::extract::ws::{Message as AxumMessage, WebSocket, WebSocketUpgrade};
        use axum::http::HeaderMap;
        use axum::response::IntoResponse;
        use axum::routing::get;
        use std::sync::atomic::AtomicUsize;

        #[derive(Clone)]
        struct MockState {
            connects: Arc<AtomicUsize>,
            connected_notify: Arc<Notify>,
            drop_first: Arc<Notify>,
        }

        async fn ws_handler(
            State(st): State<MockState>,
            headers: HeaderMap,
            ws: WebSocketUpgrade,
        ) -> impl IntoResponse {
            assert_eq!(
                headers.get("authorization").and_then(|v| v.to_str().ok()),
                Some("Bearer unit-test-token")
            );
            ws.on_upgrade(move |mut socket: WebSocket| async move {
                let n = st.connects.fetch_add(1, Ordering::SeqCst) + 1;
                let hello = match socket.next().await {
                    Some(Ok(AxumMessage::Text(t))) => serde_json::from_str::<Value>(&t).unwrap(),
                    other => panic!("expected hello text frame, got {other:?}"),
                };
                assert_eq!(hello["type"], "hello");
                assert_eq!(hello["presence_only"], true);

                let sub = match socket.next().await {
                    Some(Ok(AxumMessage::Text(t))) => serde_json::from_str::<Value>(&t).unwrap(),
                    other => panic!("expected event_subscribe text frame, got {other:?}"),
                };
                assert_eq!(sub["type"], "event_subscribe");
                assert_eq!(sub["include_system"], true);
                let sub_id = sub["subscription_id"].clone();

                socket
                    .send(AxumMessage::Text(
                        json!({
                            "type": "event_subscribe_ack",
                            "subscription_id": sub_id,
                        })
                        .to_string()
                        .into(),
                    ))
                    .await
                    .unwrap();
                st.connected_notify.notify_waiters();

                if n == 1 {
                    st.drop_first.notified().await;
                    let _ = socket.close().await;
                    return;
                }
                while let Some(Ok(_)) = socket.next().await {}
            })
        }

        let state = MockState {
            connects: Arc::new(AtomicUsize::new(0)),
            connected_notify: Arc::new(Notify::new()),
            drop_first: Arc::new(Notify::new()),
        };
        let app = Router::new()
            .route("/w/personal/ws", get(ws_handler))
            .with_state(state.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        let wakes = WakeSignals::new();
        let draining = Arc::new(AtomicBool::new(false));
        let shutdown = Arc::new(Notify::new());
        let tokens = Arc::new(escurel_runner_core::TokenSource::Static(
            "unit-test-token".to_owned(),
        ));

        let task = tokio::spawn(ws_wake_loop(
            format!("http://{addr}/w/personal"),
            tokens,
            wakes.clone(),
            Arc::clone(&draining),
            Arc::clone(&shutdown),
            None,
        ));

        // 1. Initial subscribe ack wakes all 3 loops.
        tokio::time::timeout(Duration::from_secs(2), async {
            wakes.inbox.wait_next().await;
            wakes.review.wait_next().await;
            wakes.control.wait_next().await;
        })
        .await
        .expect("initial subscribe ack must wake all 3 loops");
        assert_eq!(state.connects.load(Ordering::SeqCst), 1);

        // 2. Drop connection -> backs off -> reconnects -> wakes all 3 loops again.
        let drop_at = Instant::now();
        state.drop_first.notify_waiters();
        tokio::time::timeout(Duration::from_secs(3), async {
            wakes.inbox.wait_next().await;
            wakes.review.wait_next().await;
            wakes.control.wait_next().await;
        })
        .await
        .expect("reconnect subscribe ack must wake all 3 loops");
        assert!(
            drop_at.elapsed() >= Duration::from_millis(400),
            "reconnect must back off before redialing, elapsed={:?}",
            drop_at.elapsed()
        );
        assert_eq!(state.connects.load(Ordering::SeqCst), 2);

        // 3. Setting draining + shutdown terminates promptly without hanging.
        draining.store(true, Ordering::Release);
        shutdown.notify_waiters();
        tokio::time::timeout(Duration::from_millis(500), task)
            .await
            .expect("ws_wake_loop must exit promptly on draining")
            .unwrap();
        server.abort();
    }

    #[tokio::test]
    async fn ws_wake_loop_exits_promptly_during_connect_backoff_on_draining() {
        // Bind and immediately drop a loopback listener so connect fails with connection refused.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let closed_addr = listener.local_addr().unwrap();
        drop(listener);

        let wakes = WakeSignals::new();
        let draining = Arc::new(AtomicBool::new(false));
        let shutdown = Arc::new(Notify::new());
        let tokens = Arc::new(escurel_runner_core::TokenSource::Static(
            "unit-test-token".to_owned(),
        ));

        let task = tokio::spawn(ws_wake_loop(
            format!("http://{closed_addr}/w/personal"),
            tokens,
            wakes,
            Arc::clone(&draining),
            Arc::clone(&shutdown),
            None,
        ));

        // Let the first connect fail and enter the 500ms backoff sleep.
        tokio::time::sleep(Duration::from_millis(100)).await;
        let stop_at = Instant::now();
        draining.store(true, Ordering::Release);
        shutdown.notify_waiters();

        tokio::time::timeout(Duration::from_millis(250), task)
            .await
            .expect("ws_wake_loop must exit promptly while sleeping in backoff")
            .unwrap();
        assert!(
            stop_at.elapsed() < Duration::from_millis(250),
            "shutdown during backoff took too long: {:?}",
            stop_at.elapsed()
        );
    }

    #[tokio::test]
    async fn ws_wake_loop_reconnects_after_server_error_frame_without_close() {
        use axum::Router;
        use axum::extract::State;
        use axum::extract::ws::{Message as AxumMessage, WebSocket, WebSocketUpgrade};
        use axum::response::IntoResponse;
        use axum::routing::get;
        use std::sync::atomic::AtomicUsize;

        #[derive(Clone)]
        struct MockState {
            connects: Arc<AtomicUsize>,
        }

        async fn ws_handler(
            State(st): State<MockState>,
            ws: WebSocketUpgrade,
        ) -> impl IntoResponse {
            ws.on_upgrade(move |mut socket: WebSocket| async move {
                let n = st.connects.fetch_add(1, Ordering::SeqCst) + 1;
                let _hello = socket.next().await;
                let sub = match socket.next().await {
                    Some(Ok(AxumMessage::Text(t))) => serde_json::from_str::<Value>(&t).unwrap(),
                    other => panic!("expected event_subscribe frame, got {other:?}"),
                };
                let sub_id = sub["subscription_id"].clone();

                if n == 1 {
                    // Server rejects event_subscribe with an error frame and intentionally
                    // keeps the socket open (matching escurel-server/src/ws.rs behavior).
                    socket
                        .send(AxumMessage::Text(
                            json!({
                                "type": "error",
                                "code": "forbidden",
                                "subscription_id": sub_id,
                                "message": "subscription refused",
                            })
                            .to_string()
                            .into(),
                        ))
                        .await
                        .unwrap();
                    // Keep reading until the client drops/closes the socket.
                    while let Some(Ok(msg)) = socket.next().await {
                        if matches!(msg, AxumMessage::Close(_)) {
                            break;
                        }
                    }
                    return;
                }

                socket
                    .send(AxumMessage::Text(
                        json!({
                            "type": "event_subscribe_ack",
                            "subscription_id": sub_id,
                        })
                        .to_string()
                        .into(),
                    ))
                    .await
                    .unwrap();
                while let Some(Ok(msg)) = socket.next().await {
                    if matches!(msg, AxumMessage::Close(_)) {
                        break;
                    }
                }
            })
        }

        let state = MockState {
            connects: Arc::new(AtomicUsize::new(0)),
        };
        let app = Router::new()
            .route("/w/personal/ws", get(ws_handler))
            .with_state(state.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        let wakes = WakeSignals::new();
        let draining = Arc::new(AtomicBool::new(false));
        let shutdown = Arc::new(Notify::new());
        let tokens = Arc::new(escurel_runner_core::TokenSource::Static(
            "unit-test-token".to_owned(),
        ));

        let started = Instant::now();
        let task = tokio::spawn(ws_wake_loop(
            format!("http://{addr}/w/personal"),
            tokens,
            wakes.clone(),
            Arc::clone(&draining),
            Arc::clone(&shutdown),
            None,
        ));

        // Must detect the server error frame, break out of the open unsubscribed socket,
        // back off, reconnect (#2), and wake all 3 loops on event_subscribe_ack.
        tokio::time::timeout(Duration::from_secs(3), async {
            wakes.inbox.wait_next().await;
            wakes.review.wait_next().await;
            wakes.control.wait_next().await;
        })
        .await
        .expect("ws_wake_loop must reconnect and re-subscribe after server error frame");
        assert_eq!(state.connects.load(Ordering::SeqCst), 2);
        assert!(
            started.elapsed() >= Duration::from_millis(400),
            "reconnect after server error must back off, elapsed={:?}",
            started.elapsed()
        );

        draining.store(true, Ordering::Release);
        shutdown.notify_waiters();
        tokio::time::timeout(Duration::from_millis(500), task)
            .await
            .expect("ws_wake_loop must exit promptly")
            .unwrap();
        server.abort();
    }

    #[test]
    fn handle_json_frame_breaks_on_pre_ack_or_fatal_server_error() {
        let wakes = WakeSignals::new();

        // Any error before subscribe ack forces reconnect.
        let mut acked = None;
        let flow = handle_json_frame(
            &json!({"type": "error", "code": "temporary", "message": "try again"}),
            "ws://127.0.0.1/ws",
            "sub-1",
            &wakes,
            &mut acked,
        );
        assert!(flow.is_break());
        assert!(acked.is_none());

        // Fatal codes force reconnect even after subscribe ack and clear acked_at.
        for code in [
            "invalid_subscription",
            "forbidden",
            "invalid_hello",
            "protocol_error",
        ] {
            let mut acked = Some(Instant::now());
            let flow = handle_json_frame(
                &json!({"type": "error", "code": code, "message": "fatal"}),
                "ws://127.0.0.1/ws",
                "sub-1",
                &wakes,
                &mut acked,
            );
            assert!(flow.is_break(), "expected Break for fatal code `{code}`");
            assert!(acked.is_none(), "expected acked_at cleared for `{code}`");
        }

        // Non-fatal error after subscribe ack keeps the live subscription open.
        let mut acked = Some(Instant::now());
        let flow = handle_json_frame(
            &json!({"type": "error", "code": "replay_failed", "message": "transient"}),
            "ws://127.0.0.1/ws",
            "sub-1",
            &wakes,
            &mut acked,
        );
        assert!(flow.is_continue());
        assert!(acked.is_some());
    }

    #[tokio::test]
    async fn wake_snapshot_tracks_ack_quiescence_without_stale_permits() {
        let wakes = WakeSignals::new();
        let draining = AtomicBool::new(false);
        let shutdown = Notify::new();

        // Initially unsubscribed and not quiesced.
        let snap = wakes.snapshot();
        assert!(!snap.subscribed);
        assert_eq!(snap.ack_count, 0);
        assert!(!snap.quiesced());

        // Case A: inbox begins a boot tick BEFORE event_subscribe_ack arrives.
        let inbox_boot = wakes.inbox.begin_tick();
        assert_eq!(inbox_boot, 0);

        // event_subscribe_ack arrives while inbox tick #1 is in flight, and
        // BEFORE review/control start their first tick.
        let mut acked = None;
        assert!(
            handle_json_frame(
                &json!({"type": "event_subscribe_ack", "subscription_id": "sub-1"}),
                "ws://127.0.0.1/ws",
                "sub-1",
                &wakes,
                &mut acked,
            )
            .is_continue()
        );
        let snap = wakes.snapshot();
        assert!(snap.subscribed);
        assert_eq!(snap.ack_count, 1);
        assert_eq!(snap.frames_received, 1);
        assert!(
            !snap.quiesced(),
            "must not be quiesced before catch-up ticks"
        );

        // inbox finishes boot tick #1 (covering seq=0): still NOT quiesced, and
        // wait_for_wake_or_shutdown returns immediately for the catch-up tick.
        wakes.inbox.finish_tick(inbox_boot);
        assert!(wakes.inbox.has_pending());
        assert!(!wakes.snapshot().quiesced());
        let woke = tokio::time::timeout(
            Duration::from_millis(50),
            wait_for_wake_or_shutdown(Duration::from_secs(30), &wakes.inbox, &draining, &shutdown),
        )
        .await
        .expect("mid-tick ack must wake immediately for catch-up");
        assert!(woke);

        // inbox runs catch-up tick #2 covering seq=1; review & control run their
        // first ticks after ack covering seq=1.
        let inbox_catchup = wakes.inbox.begin_tick();
        assert_eq!(inbox_catchup, 1);
        wakes.inbox.finish_tick(inbox_catchup);

        let review_tick = wakes.review.begin_tick();
        assert_eq!(review_tick, 1);
        wakes.review.finish_tick(review_tick);

        let control_tick = wakes.control.begin_tick();
        assert_eq!(control_tick, 1);
        wakes.control.finish_tick(control_tick);

        assert!(wakes.snapshot().quiesced());

        // None of the loops may spuriously wake now (no stale stored permit).
        for slot in [&wakes.inbox, &wakes.review, &wakes.control] {
            let timed_out = tokio::time::timeout(
                Duration::from_millis(80),
                wait_for_wake_or_shutdown(Duration::from_secs(30), slot, &draining, &shutdown),
            )
            .await
            .is_err();
            assert!(
                timed_out,
                "quiesced loop must sleep without stale wake permit"
            );
        }

        // Ignored bookkeeping frames increment frames_received without waking loops.
        assert!(
            handle_json_frame(
                &json!({
                    "type": "event",
                    "event": {"event_id": "R1", "kind": "system", "label_skill": "escurel:run"}
                }),
                "ws://127.0.0.1/ws",
                "sub-1",
                &wakes,
                &mut acked,
            )
            .is_continue()
        );
        let snap = wakes.snapshot();
        assert_eq!(snap.frames_received, 2);
        assert_eq!(snap.inbox_requested, 1);
        assert!(snap.quiesced());

        // Disconnect clears subscribed/quiesced; reconnect bumps ack_count to 2
        // and requires all 3 loops to catch up again.
        wakes.mark_disconnected();
        assert!(!wakes.snapshot().subscribed);
        assert!(!wakes.snapshot().quiesced());

        assert!(
            handle_json_frame(
                &json!({"type": "event_subscribe_ack", "subscription_id": "sub-2"}),
                "ws://127.0.0.1/ws",
                "sub-2",
                &wakes,
                &mut acked,
            )
            .is_continue()
        );
        let snap = wakes.snapshot();
        assert!(snap.subscribed);
        assert_eq!(snap.ack_count, 2);
        assert!(!snap.quiesced());
        for slot in [&wakes.inbox, &wakes.review, &wakes.control] {
            let seq = slot.begin_tick();
            assert_eq!(seq, 2);
            slot.finish_tick(seq);
        }
        assert!(wakes.snapshot().quiesced());
    }
}
