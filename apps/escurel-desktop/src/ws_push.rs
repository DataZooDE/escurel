//! Push-first WebSocket event subscriber for Escurel Desktop.
//!
//! Connects to `/ws` or `/w/{workspace}/ws` strictly inside Rust using the
//! gateway bearer token on the HTTP upgrade header (never exposed to WebView JS),
//! subscribes via `hello` + `event_subscribe` (`include_system: true`), parses
//! server push frames, and reconnects with exponential backoff (`500ms -> 30s`).

use std::fmt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Once};
use std::time::Duration;

use futures_util::{SinkExt as _, StreamExt as _};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::watch;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest as _;
use tokio_tungstenite::tungstenite::http::HeaderValue;

use crate::cli_bridge::{
    self, GatewayTarget, read_local_gateway_url_and_token, redact_secret,
    validate_remote_gateway_url, validate_workspace_name,
};

const SUBSCRIPTION_ID: &str = "desktop-push";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// Default exponential backoff settings (`500ms -> 30s`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackoffConfig {
    pub initial: Duration,
    pub max: Duration,
}

impl Default for BackoffConfig {
    fn default() -> Self {
        Self {
            initial: Duration::from_millis(500),
            max: Duration::from_secs(30),
        }
    }
}

/// Apply bounded ±25% jitter to `base` using a uniform sample `unit_sample` in `[0.0, 1.0]`.
#[must_use]
pub fn jittered_backoff_delay_with_unit(base: Duration, unit_sample: f64) -> Duration {
    if base.is_zero() {
        return Duration::ZERO;
    }
    let u = if unit_sample.is_finite() {
        unit_sample.clamp(0.0, 1.0)
    } else {
        0.5
    };
    let factor = 0.75 + 0.5 * u;
    let nanos = (base.as_nanos() as f64 * factor).round().max(1.0);
    if nanos >= u64::MAX as f64 {
        Duration::from_nanos(u64::MAX)
    } else {
        Duration::from_nanos(nanos as u64)
    }
}

/// Apply bounded ±25% CSPRNG-seeded jitter to a reconnect backoff delay so clients do not
/// stampede the gateway simultaneously after a restart.
#[must_use]
pub fn jittered_backoff_delay(base: Duration) -> Duration {
    let mut bytes = [0u8; 8];
    bytes.copy_from_slice(&uuid::Uuid::new_v4().as_bytes()[..8]);
    let raw = u64::from_le_bytes(bytes);
    let unit = ((raw >> 11) as f64) / ((1u64 << 53) as f64);
    jittered_backoff_delay_with_unit(base, unit)
}

/// Resolved WebSocket endpoint, optional bearer token (redacted in `Debug`), and config path.
#[derive(Clone, PartialEq, Eq)]
pub struct WsConnectionConfig {
    pub url: String,
    pub bearer_token: Option<String>,
    pub workspace: Option<String>,
    pub config_path: Option<std::path::PathBuf>,
}

impl fmt::Debug for WsConnectionConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WsConnectionConfig")
            .field("url", &self.url)
            .field(
                "bearer_token",
                &self.bearer_token.as_ref().map(|_| "[REDACTED]"),
            )
            .field("workspace", &self.workspace)
            .field("config_path", &self.config_path)
            .finish()
    }
}

/// Lightweight payload emitted to WebView JS as `escurel://push-state`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PushStatePayload {
    pub connected: bool,
    pub workspace: Option<String>,
}

/// Lightweight payload emitted to WebView JS as `escurel://push-event`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PushEventPayload {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event_kind: Option<String>,
    pub event_id: Option<String>,
    pub label_skill: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub root_event_id: Option<String>,
    pub instance_page_id: Option<String>,
    pub workspace: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_outcome: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_error_summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sync_state: Option<String>,
}

/// Outcome of parsing a single JSON WebSocket frame from the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedServerFrame {
    SubscribeAck,
    Push(Box<PushEventPayload>),
    Error { code: String, message: String },
    Ignored,
}

/// Callback sink for push state transitions and incoming push events.
pub trait PushSink: Send + Sync + 'static {
    fn on_state(&self, state: PushStatePayload);
    fn on_event(&self, event: PushEventPayload);
}

/// Wraps a [`PushSink`] so emissions from superseded subscriber generations are ignored.
pub struct GenerationPushSink<S> {
    inner: S,
    generation: u64,
    active_generation: Arc<AtomicU64>,
    connected: Arc<AtomicBool>,
}

impl<S> GenerationPushSink<S> {
    #[must_use]
    pub fn new(
        inner: S,
        generation: u64,
        active_generation: Arc<AtomicU64>,
        connected: Arc<AtomicBool>,
    ) -> Self {
        Self {
            inner,
            generation,
            active_generation,
            connected,
        }
    }

    fn is_current(&self) -> bool {
        self.active_generation.load(Ordering::SeqCst) == self.generation
    }
}

impl<S: PushSink> PushSink for GenerationPushSink<S> {
    fn on_state(&self, state: PushStatePayload) {
        if !self.is_current() {
            return;
        }
        self.connected.store(state.connected, Ordering::SeqCst);
        self.inner.on_state(state);
    }

    fn on_event(&self, event: PushEventPayload) {
        if !self.is_current() {
            return;
        }
        self.inner.on_event(event);
    }
}

fn ensure_rustls_crypto_provider() {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        // Intentionally use pure-Rust `ring` rather than `aws-lc-rs` so desktop builds
        // remain self-contained across Linux, macOS, and Windows without CMake/NASM/OpenSSL.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

/// Derive a `ws://` or `wss://` endpoint URL from a validated gateway HTTP(S) URL.
///
/// Mirrors the server's `/ws` and `/w/{workspace}/ws` routing:
/// - `https://...` -> `wss://...`
/// - loopback `http://...` -> `ws://...` (non-loopback plain HTTP is rejected)
/// - strips any trailing `/` or `/mcp` suffix before appending `/ws` or `/w/{workspace}/ws`
pub fn derive_ws_url(gateway_url: &str, workspace: Option<&str>) -> Result<String, String> {
    let validated = validate_remote_gateway_url(gateway_url)?;
    let trimmed = validated.trim_end_matches('/');
    let base = trimmed
        .strip_suffix("/mcp")
        .unwrap_or(trimmed)
        .trim_end_matches('/');
    let ws_base = if let Some(rest) = base.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = base.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        return Err("gateway URL must start with https:// or loopback http://".to_owned());
    };

    let clean_ws = workspace.map(str::trim).filter(|s| !s.is_empty());
    match clean_ws {
        Some(ws) => {
            validate_workspace_name(ws)?;
            Ok(format!("{ws_base}/w/{ws}/ws"))
        }
        None => Ok(format!("{ws_base}/ws")),
    }
}

/// Resolve the active WebSocket connection target and bearer token strictly in Rust.
pub fn resolve_ws_connection(
    data_dir: &Path,
    local_token_override: Option<&Path>,
    target: &GatewayTarget,
    workspace: Option<&str>,
) -> Result<WsConnectionConfig, String> {
    let clean_ws = workspace
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    if let Some(ref ws) = clean_ws {
        validate_workspace_name(ws)?;
    }

    match target {
        GatewayTarget::Local => {
            let (base_url, token) =
                read_local_gateway_url_and_token(data_dir, local_token_override)?;
            let url = derive_ws_url(&base_url, clean_ws.as_deref())?;
            Ok(WsConnectionConfig {
                url,
                bearer_token: Some(token),
                workspace: clean_ws,
                config_path: Some(data_dir.join("config.toml")).filter(|p| p.exists()),
            })
        }
        GatewayTarget::Remote(profile) => {
            if data_dir
                .join(format!("oauth-{}.json", profile.name))
                .exists()
            {
                return Err(
                    "direct WebSocket push is unavailable for OAuth Cloud Gateway profiles"
                        .to_owned(),
                );
            }
            let effective_ws = clean_ws
                .as_deref()
                .or(profile.workspace.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            let url = derive_ws_url(&profile.url, effective_ws.as_deref())?;
            let _ = crate::cli_bridge::ensure_fresh_remote_token(
                data_dir,
                &profile.name,
                effective_ws.as_deref(),
                false,
            );
            let bearer_token = if let Some(tf) = profile
                .token_file
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let raw = std::fs::read_to_string(tf).map_err(|_| {
                    "remote gateway bearer token file is missing or unreadable".to_owned()
                })?;
                let trimmed = raw.trim().to_owned();
                if trimmed.is_empty() {
                    return Err("remote gateway bearer token file is empty".to_owned());
                }
                Some(trimmed)
            } else {
                None
            };
            Ok(WsConnectionConfig {
                url,
                bearer_token,
                workspace: effective_ws,
                config_path: Some(data_dir.join("config.toml")).filter(|p| p.exists()),
            })
        }
    }
}

fn str_field(obj: &Value, key: &str) -> Option<String> {
    obj.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn parse_event_body_json(ev: &Value) -> Option<Value> {
    match ev.get("body") {
        Some(Value::String(raw)) => serde_json::from_str::<Value>(raw).ok(),
        Some(Value::Object(_)) => ev.get("body").cloned(),
        _ => None,
    }
}

pub(crate) fn sanitize_summary_text(
    raw: &str,
    max_chars: usize,
    secret_to_redact: Option<&str>,
) -> String {
    let cleaned = raw
        .chars()
        .map(|c| {
            if c == '\r' || c == '\n' || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let redacted = match secret_to_redact.map(str::trim).filter(|s| !s.is_empty()) {
        Some(tok) => redact_secret(&cleaned, tok),
        None => cleaned,
    };
    let redacted = redact_bearer_tokens(&redacted);
    redacted.chars().take(max_chars).collect()
}

pub(crate) fn redact_bearer_tokens(text: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut prev_bearer = false;
    for part in text.split_whitespace() {
        if prev_bearer {
            out.push("[REDACTED]".to_owned());
            prev_bearer = false;
            continue;
        }
        if part.eq_ignore_ascii_case("bearer") {
            out.push(part.to_owned());
            prev_bearer = true;
        } else {
            out.push(part.to_owned());
        }
    }
    out.join(" ")
}

/// Parse an incoming JSON WebSocket frame per the Escurel `/ws` protocol.
#[must_use]
pub fn parse_server_frame(frame: &Value, workspace: Option<&str>) -> ParsedServerFrame {
    parse_server_frame_with_secret(frame, workspace, None)
}

/// Parse an incoming JSON WebSocket frame and scrub `secret_to_redact` from extracted summaries.
#[must_use]
pub fn parse_server_frame_with_secret(
    frame: &Value,
    workspace: Option<&str>,
    secret_to_redact: Option<&str>,
) -> ParsedServerFrame {
    let ws = workspace
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    match frame.get("type").and_then(Value::as_str) {
        Some("event_subscribe_ack") => ParsedServerFrame::SubscribeAck,
        Some("event") => {
            let ev = frame.get("event").unwrap_or(&Value::Null);
            let label_skill = str_field(ev, "label_skill");
            let title = str_field(ev, "title");
            let body_json = parse_event_body_json(ev);

            let (run_outcome, run_error_summary) = if label_skill.as_deref() == Some("escurel:run")
                && title.as_deref() == Some("run-finished")
            {
                let outcome = body_json.as_ref().and_then(|b| str_field(b, "status"));
                let err_summary = if matches!(outcome.as_deref(), Some("failed" | "dead_letter")) {
                    body_json
                        .as_ref()
                        .and_then(|b| str_field(b, "error").or_else(|| str_field(b, "reason")))
                        .map(|raw| sanitize_summary_text(&raw, 120, secret_to_redact))
                        .filter(|s| !s.is_empty())
                } else {
                    None
                };
                (outcome, err_summary)
            } else {
                (None, None)
            };

            let sync_state = if label_skill.as_deref() == Some("escurel:sync") {
                body_json.as_ref().and_then(|b| str_field(b, "state"))
            } else {
                None
            };

            ParsedServerFrame::Push(Box::new(PushEventPayload {
                kind: "event".to_owned(),
                event_kind: str_field(ev, "kind"),
                event_id: str_field(ev, "event_id"),
                label_skill,
                title,
                status: str_field(ev, "status"),
                run_id: str_field(ev, "run_id"),
                root_event_id: str_field(ev, "root_event_id"),
                instance_page_id: str_field(ev, "instance_page_id"),
                workspace: ws,
                run_outcome,
                run_error_summary,
                sync_state,
            }))
        }
        Some("event_assigned") => ParsedServerFrame::Push(Box::new(PushEventPayload {
            kind: "event_assigned".to_owned(),
            event_kind: None,
            event_id: str_field(frame, "event_id"),
            label_skill: None,
            title: None,
            status: str_field(frame, "status"),
            run_id: None,
            root_event_id: None,
            instance_page_id: str_field(frame, "instance_page_id"),
            workspace: ws,
            run_outcome: None,
            run_error_summary: None,
            sync_state: None,
        })),
        Some("event_lagged") => ParsedServerFrame::Push(Box::new(PushEventPayload {
            kind: "event_lagged".to_owned(),
            event_kind: None,
            event_id: None,
            label_skill: None,
            title: None,
            status: None,
            run_id: None,
            root_event_id: None,
            instance_page_id: None,
            workspace: ws,
            run_outcome: None,
            run_error_summary: None,
            sync_state: None,
        })),
        Some("error") => ParsedServerFrame::Error {
            code: str_field(frame, "code").unwrap_or_default(),
            message: str_field(frame, "message").unwrap_or_default(),
        },
        _ => ParsedServerFrame::Ignored,
    }
}

fn build_ws_request(
    cfg: &WsConnectionConfig,
) -> Result<tokio_tungstenite::tungstenite::http::Request<()>, String> {
    let redact = |s: String| match cfg.bearer_token.as_deref() {
        Some(t) => redact_secret(&s, t),
        None => s,
    };
    let mut request = cfg
        .url
        .as_str()
        .into_client_request()
        .map_err(|e| redact(format!("invalid WebSocket URL: {e}")))?;
    if let Some(tok) = cfg
        .bearer_token
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let header_val = HeaderValue::from_str(&format!("Bearer {tok}"))
            .map_err(|_| "invalid gateway bearer token header".to_owned())?;
        request.headers_mut().insert("authorization", header_val);
    }
    Ok(request)
}

fn handle_json_frame<S: PushSink>(
    val: &Value,
    workspace: Option<&str>,
    bearer_token: Option<&str>,
    subscribed: &mut bool,
    sink: &S,
) -> bool {
    match parse_server_frame_with_secret(val, workspace, bearer_token) {
        ParsedServerFrame::SubscribeAck => {
            if !*subscribed {
                *subscribed = true;
                sink.on_state(PushStatePayload {
                    connected: true,
                    workspace: workspace.map(str::to_owned),
                });
            }
            true
        }
        ParsedServerFrame::Push(payload) => {
            if *subscribed {
                sink.on_event(*payload);
            }
            true
        }
        ParsedServerFrame::Error { code, .. } => {
            *subscribed
                && !matches!(
                    code.as_str(),
                    "invalid_subscription" | "forbidden" | "invalid_hello" | "protocol_error"
                )
        }
        ParsedServerFrame::Ignored => true,
    }
}

async fn run_single_connection<S: PushSink>(
    cfg: &WsConnectionConfig,
    sink: &S,
    shutdown: &mut watch::Receiver<bool>,
) -> bool {
    ensure_rustls_crypto_provider();
    let Ok(request) = build_ws_request(cfg) else {
        return false;
    };

    let Ok(proxy_cfg) =
        escurel_net::load_effective_proxy_config(cfg.config_path.as_deref(), None, None)
    else {
        return false;
    };

    let connect_res = tokio::select! {
        biased;
        changed = shutdown.changed() => {
            if changed.is_err() || *shutdown.borrow() {
                return false;
            }
            return false;
        }
        res = escurel_net::connect_ws_with_proxy(request, &proxy_cfg, CONNECT_TIMEOUT) => res,
    };

    let Ok((ws_stream, _resp)) = connect_res else {
        return false;
    };

    let (mut writer, mut reader) = ws_stream.split();

    let hello = json!({
        "type": "hello",
        "presence_only": true,
    });
    if writer.send(Message::Text(hello.to_string())).await.is_err() {
        return false;
    }

    let subscribe = json!({
        "type": "event_subscribe",
        "subscription_id": SUBSCRIPTION_ID,
        "include_system": true,
    });
    if writer
        .send(Message::Text(subscribe.to_string()))
        .await
        .is_err()
    {
        return false;
    }

    let mut subscribed = false;

    loop {
        let next_msg = tokio::select! {
            biased;
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    let _ = writer.send(Message::Close(None)).await;
                    break;
                }
                continue;
            }
            msg = reader.next() => msg,
        };

        let Some(Ok(msg)) = next_msg else {
            break;
        };

        match msg {
            Message::Text(text) => {
                if let Ok(val) = serde_json::from_str::<Value>(&text)
                    && !handle_json_frame(
                        &val,
                        cfg.workspace.as_deref(),
                        cfg.bearer_token.as_deref(),
                        &mut subscribed,
                        sink,
                    )
                {
                    break;
                }
            }
            Message::Binary(bytes) => {
                if let Ok(val) = serde_json::from_slice::<Value>(&bytes)
                    && !handle_json_frame(
                        &val,
                        cfg.workspace.as_deref(),
                        cfg.bearer_token.as_deref(),
                        &mut subscribed,
                        sink,
                    )
                {
                    break;
                }
            }
            Message::Ping(payload) => {
                if writer.send(Message::Pong(payload)).await.is_err() {
                    break;
                }
            }
            Message::Pong(_) | Message::Frame(_) => {}
            Message::Close(_) => break,
        }
    }

    if subscribed {
        sink.on_state(PushStatePayload {
            connected: false,
            workspace: cfg.workspace.clone(),
        });
    }
    subscribed
}

/// Run the reconnecting WebSocket push loop until `shutdown` transitions to `true`.
pub async fn run_push_loop<F, S>(
    resolve_config: F,
    sink: Arc<S>,
    backoff: BackoffConfig,
    mut shutdown: watch::Receiver<bool>,
) where
    F: Fn() -> Result<WsConnectionConfig, String> + Send + Sync + 'static,
    S: PushSink,
{
    let initial = backoff.initial.max(Duration::from_millis(10));
    let max = backoff.max.max(initial);
    let mut delay = initial;

    let resolver = Arc::new(resolve_config);
    while !*shutdown.borrow() {
        let resolver_step = Arc::clone(&resolver);
        let cfg_res = tokio::task::spawn_blocking(move || resolver_step())
            .await
            .map_err(|e| format!("ws config resolver task failed: {e}"))
            .and_then(|r| r);
        let was_subscribed = match cfg_res {
            Ok(cfg) => run_single_connection(&cfg, sink.as_ref(), &mut shutdown).await,
            Err(_) => false,
        };

        if *shutdown.borrow() {
            break;
        }

        if was_subscribed {
            delay = initial;
        }

        let wait_delay = jittered_backoff_delay(delay);
        delay = delay.saturating_mul(2).min(max);

        tokio::select! {
            biased;
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    break;
                }
            }
            () = tokio::time::sleep(wait_delay) => {}
        }
    }
}

/// Validate a workspace name re-exported for callers wiring push subscriptions.
pub fn normalize_workspace_name(workspace: Option<&str>) -> Result<Option<String>, String> {
    let trimmed = workspace.map(str::trim).filter(|s| !s.is_empty());
    if let Some(ws) = trimmed {
        cli_bridge::validate_workspace_name(ws)?;
        Ok(Some(ws.to_owned()))
    } else {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli_bridge::RemoteGatewayProfile;
    use serde_json::json;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::net::TcpListener;
    use tokio_tungstenite::tungstenite::Message;
    use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};

    #[derive(Default)]
    struct RecordingSink {
        states: Mutex<Vec<PushStatePayload>>,
        events: Mutex<Vec<PushEventPayload>>,
    }

    impl RecordingSink {
        fn states(&self) -> Vec<PushStatePayload> {
            self.states.lock().expect("lock").clone()
        }

        fn events(&self) -> Vec<PushEventPayload> {
            self.events.lock().expect("lock").clone()
        }
    }

    impl PushSink for RecordingSink {
        fn on_state(&self, state: PushStatePayload) {
            self.states.lock().expect("lock").push(state);
        }

        fn on_event(&self, event: PushEventPayload) {
            self.events.lock().expect("lock").push(event);
        }
    }

    #[test]
    fn derive_ws_url_handles_local_remote_and_workspaces() {
        assert_eq!(
            derive_ws_url("http://127.0.0.1:8080", None).unwrap(),
            "ws://127.0.0.1:8080/ws"
        );
        assert_eq!(
            derive_ws_url("http://127.0.0.1:8080/", Some("personal")).unwrap(),
            "ws://127.0.0.1:8080/w/personal/ws"
        );
        assert_eq!(
            derive_ws_url("https://team.escurel.example/api/mcp", Some("ops")).unwrap(),
            "wss://team.escurel.example/api/w/ops/ws"
        );
        assert_eq!(
            derive_ws_url("https://team.escurel.example/", None).unwrap(),
            "wss://team.escurel.example/ws"
        );
        assert!(derive_ws_url("http://evil.example:8080", None).is_err());
        assert!(derive_ws_url("http://127.0.0.1:8080", Some("../bad")).is_err());
    }

    #[test]
    fn ws_connection_config_redacts_bearer_in_debug() {
        let cfg = WsConnectionConfig {
            url: "ws://127.0.0.1:8080/ws".to_owned(),
            bearer_token: Some("super-secret-token-value".to_owned()),
            workspace: Some("personal".to_owned()),
            config_path: None,
        };
        let dbg = format!("{cfg:?}");
        assert!(!dbg.contains("super-secret-token-value"));
        assert!(dbg.contains("[REDACTED]"));
    }

    #[test]
    fn resolve_ws_connection_reads_local_lock_and_remote_profile_tokens() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            dir.path().join("server.lock"),
            r#"{"state":"running","url":"http://127.0.0.1:18443"}"#,
        )
        .expect("write lock");
        std::fs::write(dir.path().join("token"), "local-secret-tok\n").expect("write token");

        let local_cfg =
            resolve_ws_connection(dir.path(), None, &GatewayTarget::Local, Some("personal"))
                .expect("resolve local");
        assert_eq!(local_cfg.url, "ws://127.0.0.1:18443/w/personal/ws");
        assert_eq!(local_cfg.bearer_token.as_deref(), Some("local-secret-tok"));
        assert_eq!(local_cfg.workspace.as_deref(), Some("personal"));

        let remote_tok = dir.path().join("remote.tok");
        std::fs::write(&remote_tok, "remote-jwt-xyz\n").expect("write remote token");
        let remote_cfg = resolve_ws_connection(
            dir.path(),
            None,
            &GatewayTarget::Remote(RemoteGatewayProfile {
                name: "team".to_owned(),
                url: "https://team.escurel.example/mcp".to_owned(),
                workspace: Some("ops".to_owned()),
                token_file: Some(remote_tok.to_string_lossy().into_owned()),
            }),
            None,
        )
        .expect("resolve remote");
        assert_eq!(remote_cfg.url, "wss://team.escurel.example/w/ops/ws");
        assert_eq!(remote_cfg.bearer_token.as_deref(), Some("remote-jwt-xyz"));
        assert_eq!(remote_cfg.workspace.as_deref(), Some("ops"));
    }

    #[test]
    fn parse_server_frame_maps_ack_events_assigned_and_lagged() {
        assert_eq!(
            parse_server_frame(
                &json!({"type": "event_subscribe_ack", "subscription_id": "desktop-push"}),
                Some("personal")
            ),
            ParsedServerFrame::SubscribeAck
        );

        assert_eq!(
            parse_server_frame(
                &json!({
                    "type": "event",
                    "subscription_id": "desktop-push",
                    "event": {
                        "event_id": "ev-run-1",
                        "kind": "system",
                        "label_skill": "escurel:run",
                        "title": "run-started",
                        "status": "processed",
                        "run_id": "run-42",
                        "root_event_id": "ev-root-1",
                        "instance_page_id": "markdown/instances/supplier/sup-04.md"
                    }
                }),
                Some("personal")
            ),
            ParsedServerFrame::Push(Box::new(PushEventPayload {
                kind: "event".to_owned(),
                event_kind: Some("system".to_owned()),
                event_id: Some("ev-run-1".to_owned()),
                label_skill: Some("escurel:run".to_owned()),
                title: Some("run-started".to_owned()),
                status: Some("processed".to_owned()),
                run_id: Some("run-42".to_owned()),
                root_event_id: Some("ev-root-1".to_owned()),
                instance_page_id: Some("markdown/instances/supplier/sup-04.md".to_owned()),
                workspace: Some("personal".to_owned()),
                run_outcome: None,
                run_error_summary: None,
                sync_state: None,
            }))
        );

        assert_eq!(
            parse_server_frame(
                &json!({
                    "type": "event_assigned",
                    "subscription_id": "desktop-push",
                    "event_id": "ev-inbox-9",
                    "instance_page_id": "markdown/instances/note/a.md",
                    "status": "processed"
                }),
                Some("personal")
            ),
            ParsedServerFrame::Push(Box::new(PushEventPayload {
                kind: "event_assigned".to_owned(),
                event_kind: None,
                event_id: Some("ev-inbox-9".to_owned()),
                label_skill: None,
                title: None,
                status: Some("processed".to_owned()),
                run_id: None,
                root_event_id: None,
                instance_page_id: Some("markdown/instances/note/a.md".to_owned()),
                workspace: Some("personal".to_owned()),
                run_outcome: None,
                run_error_summary: None,
                sync_state: None,
            }))
        );

        assert_eq!(
            parse_server_frame(
                &json!({
                    "type": "event_lagged",
                    "subscription_id": "desktop-push",
                    "skipped": 5,
                    "message": "fell behind"
                }),
                Some("personal")
            ),
            ParsedServerFrame::Push(Box::new(PushEventPayload {
                kind: "event_lagged".to_owned(),
                event_kind: None,
                event_id: None,
                label_skill: None,
                title: None,
                status: None,
                run_id: None,
                root_event_id: None,
                instance_page_id: None,
                workspace: Some("personal".to_owned()),
                run_outcome: None,
                run_error_summary: None,
                sync_state: None,
            }))
        );
    }

    #[tokio::test]
    async fn push_loop_connects_authenticates_subscribes_emits_and_reconnects_on_drop() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");

        let auth_headers = Arc::new(Mutex::new(Vec::<Option<String>>::new()));
        let paths = Arc::new(Mutex::new(Vec::<String>::new()));
        let received_frames = Arc::new(Mutex::new(Vec::<Value>::new()));
        let conn_count = Arc::new(AtomicUsize::new(0));

        let srv_auth = Arc::clone(&auth_headers);
        let srv_paths = Arc::clone(&paths);
        let srv_frames = Arc::clone(&received_frames);
        let srv_conns = Arc::clone(&conn_count);

        let server_task = tokio::spawn(async move {
            for attempt in 0..2 {
                let (tcp, _) = listener.accept().await.expect("accept");
                let a = Arc::clone(&srv_auth);
                let p = Arc::clone(&srv_paths);
                let ws = tokio_tungstenite::accept_hdr_async(
                    tcp,
                    move |req: &Request, resp: Response| -> Result<Response, ErrorResponse> {
                        let auth = req
                            .headers()
                            .get("authorization")
                            .and_then(|v| v.to_str().ok())
                            .map(str::to_owned);
                        a.lock().expect("lock").push(auth);
                        p.lock().expect("lock").push(req.uri().path().to_owned());
                        Ok(resp)
                    },
                )
                .await
                .expect("handshake");

                srv_conns.fetch_add(1, Ordering::SeqCst);
                let (mut tx, mut rx) = ws.split();

                for _ in 0..2 {
                    let msg = rx.next().await.expect("frame").expect("ok");
                    if let Message::Text(t) = msg {
                        let v: Value = serde_json::from_str(&t).expect("json");
                        srv_frames.lock().expect("lock").push(v);
                    }
                }

                tx.send(Message::Text(
                    json!({"type": "event_subscribe_ack", "subscription_id": "desktop-push"})
                        .to_string(),
                ))
                .await
                .expect("send ack");

                if attempt == 0 {
                    tx.send(Message::Text(
                        json!({
                            "type": "event",
                            "subscription_id": "desktop-push",
                            "event": {
                                "event_id": "ev-1",
                                "kind": "system",
                                "label_skill": "escurel:run",
                                "title": "run-started",
                                "run_id": "run-1",
                                "instance_page_id": "markdown/instances/note/a.md"
                            }
                        })
                        .to_string(),
                    ))
                    .await
                    .expect("send run event");
                    tx.send(Message::Text(
                        json!({
                            "type": "event_assigned",
                            "subscription_id": "desktop-push",
                            "event_id": "ev-2",
                            "instance_page_id": "markdown/instances/note/b.md",
                            "status": "processed"
                        })
                        .to_string(),
                    ))
                    .await
                    .expect("send assigned");
                    tokio::time::sleep(Duration::from_millis(40)).await;
                    drop(tx);
                    drop(rx);
                } else {
                    tx.send(Message::Text(
                        json!({
                            "type": "event",
                            "subscription_id": "desktop-push",
                            "event": {
                                "event_id": "ev-3",
                                "kind": "system",
                                "label_skill": "escurel:review",
                                "title": "draft-created",
                                "instance_page_id": "markdown/instances/note/c.md"
                            }
                        })
                        .to_string(),
                    ))
                    .await
                    .expect("send review event");
                    let _ = rx.next().await;
                }
            }
        });

        let sink = Arc::new(RecordingSink::default());
        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        let ws_url = format!("ws://{addr}/w/personal/ws");
        let loop_sink = Arc::clone(&sink);
        let client_task = tokio::spawn(run_push_loop(
            move || {
                Ok(WsConnectionConfig {
                    url: ws_url.clone(),
                    bearer_token: Some("tok-secret-123".to_owned()),
                    workspace: Some("personal".to_owned()),
                    config_path: None,
                })
            },
            loop_sink,
            BackoffConfig {
                initial: Duration::from_millis(20),
                max: Duration::from_millis(100),
            },
            shutdown_rx,
        ));

        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if sink.events().len() >= 3 && conn_count.load(Ordering::SeqCst) >= 2 {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(15)).await;
            }
        })
        .await
        .expect("timed out waiting for push events and reconnect");

        let _ = shutdown_tx.send(true);
        tokio::time::timeout(Duration::from_secs(2), client_task)
            .await
            .expect("client task did not exit cleanly on shutdown")
            .expect("client task panicked");
        let _ = server_task.await;

        assert_eq!(
            *auth_headers.lock().expect("lock"),
            vec![
                Some("Bearer tok-secret-123".to_owned()),
                Some("Bearer tok-secret-123".to_owned()),
            ]
        );
        assert_eq!(
            *paths.lock().expect("lock"),
            vec!["/w/personal/ws".to_owned(), "/w/personal/ws".to_owned()]
        );

        let frames = received_frames.lock().expect("lock");
        assert_eq!(frames.len(), 4);
        assert_eq!(frames[0], json!({"type": "hello", "presence_only": true}));
        assert_eq!(
            frames[1],
            json!({"type": "event_subscribe", "subscription_id": "desktop-push", "include_system": true})
        );
        assert_eq!(frames[2], json!({"type": "hello", "presence_only": true}));
        assert_eq!(
            frames[3],
            json!({"type": "event_subscribe", "subscription_id": "desktop-push", "include_system": true})
        );

        let events = sink.events();
        assert_eq!(events[0].event_id.as_deref(), Some("ev-1"));
        assert_eq!(events[0].label_skill.as_deref(), Some("escurel:run"));
        assert_eq!(events[1].kind, "event_assigned");
        assert_eq!(events[1].event_id.as_deref(), Some("ev-2"));
        assert_eq!(events[2].event_id.as_deref(), Some("ev-3"));
        assert_eq!(events[2].label_skill.as_deref(), Some("escurel:review"));

        let states = sink.states();
        assert!(
            states.len() >= 3,
            "expected state transitions, got {states:?}"
        );
        assert!(states[0].connected);
        assert!(!states[1].connected);
        assert!(states[2].connected);
    }

    #[test]
    fn generation_push_sink_drops_superseded_state_and_event_emissions() {
        let active_gen = Arc::new(AtomicU64::new(1));
        let conn1 = Arc::new(AtomicBool::new(false));
        let conn2 = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(RecordingSink::default());

        struct ArcSink(Arc<RecordingSink>);
        impl PushSink for ArcSink {
            fn on_state(&self, state: PushStatePayload) {
                self.0.on_state(state);
            }
            fn on_event(&self, event: PushEventPayload) {
                self.0.on_event(event);
            }
        }

        let sink1 = GenerationPushSink::new(
            ArcSink(Arc::clone(&shared)),
            1,
            Arc::clone(&active_gen),
            Arc::clone(&conn1),
        );
        let sink2 = GenerationPushSink::new(
            ArcSink(Arc::clone(&shared)),
            2,
            Arc::clone(&active_gen),
            Arc::clone(&conn2),
        );

        sink1.on_state(PushStatePayload {
            connected: true,
            workspace: None,
        });
        assert!(conn1.load(Ordering::SeqCst));
        assert_eq!(shared.states().len(), 1);

        // Supersede generation 1 with generation 2 (e.g. target switch or force_restart).
        active_gen.store(2, Ordering::SeqCst);
        sink2.on_state(PushStatePayload {
            connected: true,
            workspace: None,
        });

        // Stale disconnect and event from generation 1 must be dropped so gen 2 stays connected.
        sink1.on_state(PushStatePayload {
            connected: false,
            workspace: None,
        });
        sink1.on_event(PushEventPayload {
            kind: "event".to_owned(),
            event_kind: Some("system".to_owned()),
            event_id: Some("stale-ev".to_owned()),
            label_skill: Some("escurel:run".to_owned()),
            title: None,
            status: None,
            run_id: None,
            root_event_id: None,
            instance_page_id: None,
            workspace: None,
            run_outcome: None,
            run_error_summary: None,
            sync_state: None,
        });
        sink2.on_event(PushEventPayload {
            kind: "event".to_owned(),
            event_kind: Some("system".to_owned()),
            event_id: Some("live-ev".to_owned()),
            label_skill: Some("escurel:run".to_owned()),
            title: None,
            status: None,
            run_id: None,
            root_event_id: None,
            instance_page_id: None,
            workspace: None,
            run_outcome: None,
            run_error_summary: None,
            sync_state: None,
        });

        assert!(conn2.load(Ordering::SeqCst));
        let states = shared.states();
        assert_eq!(states.len(), 2, "stale gen 1 disconnect must be dropped");
        assert!(states.iter().all(|s| s.connected));
        let events = shared.events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event_id.as_deref(), Some("live-ev"));
    }

    #[test]
    fn parse_server_frame_extracts_run_outcome_sanitized_error_and_sync_state() {
        let secret = "sk-super-secret-token-987654";
        let long_err = format!(
            "  Runner\r\nfailed:\tusing {secret}\u{0007} while calling upstream  {}",
            "x".repeat(160)
        );
        let run_failed = parse_server_frame_with_secret(
            &json!({
                "type": "event",
                "event": {
                    "event_id": "ev-run-fail-1",
                    "kind": "system",
                    "label_skill": "escurel:run",
                    "title": "run-finished",
                    "run_id": "run-99",
                    "body": json!({
                        "status": "failed",
                        "error": long_err
                    }).to_string()
                }
            }),
            Some("personal"),
            Some(secret),
        );
        let ParsedServerFrame::Push(payload) = run_failed else {
            panic!("expected Push frame");
        };
        assert_eq!(payload.run_outcome.as_deref(), Some("failed"));
        let summary = payload
            .run_error_summary
            .as_deref()
            .expect("expected run_error_summary");
        assert!(!summary.contains(secret), "secret leaked: {summary}");
        assert!(
            summary.contains("[REDACTED]"),
            "expected redaction: {summary}"
        );
        assert!(
            !summary.contains('\n') && !summary.contains('\r') && !summary.contains('\u{0007}')
        );
        assert!(
            !summary.contains("  "),
            "whitespace should collapse: {summary}"
        );
        assert!(
            summary.chars().count() <= 120,
            "summary exceeded 120 chars: {}",
            summary.chars().count()
        );

        let dead_letter = parse_server_frame_with_secret(
            &json!({
                "type": "event",
                "event": {
                    "event_id": "ev-run-dl-1",
                    "kind": "system",
                    "label_skill": "escurel:run",
                    "title": "run-finished",
                    "run_id": "run-100",
                    "body": json!({
                        "status": "dead_letter",
                        "reason": "  max retries\nexceeded  "
                    }).to_string()
                }
            }),
            Some("personal"),
            None,
        );
        let ParsedServerFrame::Push(dl_payload) = dead_letter else {
            panic!("expected Push frame");
        };
        assert_eq!(dl_payload.run_outcome.as_deref(), Some("dead_letter"));
        assert_eq!(
            dl_payload.run_error_summary.as_deref(),
            Some("max retries exceeded")
        );

        let run_ok = parse_server_frame(
            &json!({
                "type": "event",
                "event": {
                    "event_id": "ev-run-ok-1",
                    "kind": "system",
                    "label_skill": "escurel:run",
                    "title": "run-finished",
                    "run_id": "run-101",
                    "body": json!({
                        "status": "ok",
                        "error": "should be ignored for ok outcome"
                    }).to_string()
                }
            }),
            Some("personal"),
        );
        let ParsedServerFrame::Push(ok_payload) = run_ok else {
            panic!("expected Push frame");
        };
        assert_eq!(ok_payload.run_outcome.as_deref(), Some("ok"));
        assert_eq!(ok_payload.run_error_summary, None);

        let sync_conflict = parse_server_frame(
            &json!({
                "type": "event",
                "event": {
                    "event_id": "ev-sync-1",
                    "kind": "system",
                    "label_skill": "escurel:sync",
                    "title": "Sync conflict",
                    "body": json!({
                        "state": "conflict",
                        "conflict_count": 2
                    }).to_string()
                }
            }),
            Some("personal"),
        );
        let ParsedServerFrame::Push(sync_payload) = sync_conflict else {
            panic!("expected Push frame");
        };
        assert_eq!(sync_payload.sync_state.as_deref(), Some("conflict"));

        let serialized = serde_json::to_value(&sync_payload).expect("serialize");
        assert_eq!(serialized.get("sync_state"), Some(&json!("conflict")));
        assert!(serialized.get("run_outcome").is_none());
        assert!(serialized.get("run_error_summary").is_none());
    }

    #[tokio::test]
    async fn run_push_loop_refreshes_expired_token_off_async_runtime_without_panic() {
        let dir = tempfile::TempDir::new().unwrap();
        let data_dir = dir.path().to_path_buf();
        let tok_file = data_dir.join("remote.tok");
        std::fs::write(&tok_file, "expired-tok").unwrap();

        // Mock refresh endpoint returning 200 OK with a fresh token.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let refresh_hit = Arc::new(AtomicBool::new(false));
        let hit_clone = Arc::clone(&refresh_hit);
        let srv = tokio::spawn(async move {
            use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0u8; 4096];
                let _ = sock.read(&mut buf).await;
                hit_clone.store(true, Ordering::SeqCst);
                let body = serde_json::json!({
                    "id": "dev-ws-1",
                    "label": "Phone",
                    "workspace": "personal",
                    "role": "device",
                    "expires_at_unix": 4_102_444_800u64,
                    "token": "fresh-ws-tok",
                    "refresh_supported": true
                })
                .to_string();
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            }
        });

        let store = crate::profiles::ProfileStore::new(data_dir.clone());
        store
            .upsert(crate::profiles::ProfileRecord {
                name: "mac".to_owned(),
                url: format!("http://{addr}"),
                workspace: Some("personal".to_owned()),
                token_file: Some(tok_file.to_string_lossy().into_owned()),
                label: Some("Mac".to_owned()),
                token_id: Some("dev-ws-1".to_owned()),
                owner_node: Some("node-1".to_owned()),
                owner_signing_pubkey_b64: Some("pub".to_owned()),
                hpke_public_key_b64: None,
                hpke_thumbprint: None,
                expires_at_unix: Some(1), // already expired!
                refresh_supported: true,
            })
            .unwrap();

        struct NoopSink;
        impl PushSink for NoopSink {
            fn on_state(&self, _state: PushStatePayload) {}
            fn on_event(&self, _event: PushEventPayload) {}
        }

        let (tx, rx) = watch::channel(false);
        let dd_for_resolve = data_dir.clone();
        let tx_done = tx.clone();
        let task = tokio::spawn(run_push_loop(
            move || {
                let profiles = cli_bridge::load_remote_gateways(&dd_for_resolve)?;
                let target = cli_bridge::resolve_gateway_target("remote:mac", &profiles)?;
                let cfg = resolve_ws_connection(&dd_for_resolve, None, &target, Some("personal"))?;
                let _ = tx_done.send(true);
                Ok(cfg)
            },
            Arc::new(NoopSink),
            BackoffConfig::default(),
            rx,
        ));
        tokio::time::timeout(Duration::from_secs(5), task)
            .await
            .expect("push loop should not hang")
            .expect("push loop must NOT panic on nested runtime block_on");
        let _ = srv.await;
        assert!(refresh_hit.load(Ordering::SeqCst));
        assert_eq!(
            std::fs::read_to_string(&tok_file).unwrap().trim(),
            "fresh-ws-tok"
        );
    }

    #[test]
    fn resolve_ws_connection_prefers_workspace_override_over_profile_default() {
        let dir = tempfile::tempdir().expect("tempdir");
        let remote_tok = dir.path().join("remote.tok");
        std::fs::write(&remote_tok, "remote-jwt-multi\n").expect("write remote token");
        let profile = RemoteGatewayProfile {
            name: "team".to_owned(),
            url: "https://team.escurel.example/mcp".to_owned(),
            workspace: Some("personal".to_owned()),
            token_file: Some(remote_tok.to_string_lossy().into_owned()),
        };

        let switched = resolve_ws_connection(
            dir.path(),
            None,
            &GatewayTarget::Remote(profile.clone()),
            Some("supplier-lead-times"),
        )
        .expect("resolve switched workspace");
        assert_eq!(
            switched.url,
            "wss://team.escurel.example/w/supplier-lead-times/ws"
        );
        assert_eq!(switched.workspace.as_deref(), Some("supplier-lead-times"));

        let fallback =
            resolve_ws_connection(dir.path(), None, &GatewayTarget::Remote(profile), None)
                .expect("resolve fallback workspace");
        assert_eq!(fallback.url, "wss://team.escurel.example/w/personal/ws");
        assert_eq!(fallback.workspace.as_deref(), Some("personal"));
    }

    #[test]
    fn jittered_backoff_delay_is_bounded_and_spreads_reconnects() {
        let base = Duration::from_secs(10);
        let min_bound = Duration::from_millis(7_500);
        let max_bound = Duration::from_millis(12_500);

        assert_eq!(
            jittered_backoff_delay_with_unit(Duration::ZERO, 0.5),
            Duration::ZERO
        );
        assert_eq!(jittered_backoff_delay_with_unit(base, 0.0), min_bound);
        assert_eq!(jittered_backoff_delay_with_unit(base, 0.5), base);
        assert_eq!(jittered_backoff_delay_with_unit(base, 1.0), max_bound);
        assert_eq!(jittered_backoff_delay_with_unit(base, f64::NAN), base);

        let mut distinct = std::collections::BTreeSet::new();
        for _ in 0..200 {
            let d = jittered_backoff_delay(base);
            assert!(
                d >= min_bound && d <= max_bound,
                "jittered delay {d:?} outside ±25% bounds [{min_bound:?}, {max_bound:?}]"
            );
            distinct.insert(d.as_nanos());
        }
        assert!(
            distinct.len() > 20,
            "expected CSPRNG jitter spread, got only {} distinct values",
            distinct.len()
        );
    }
}
