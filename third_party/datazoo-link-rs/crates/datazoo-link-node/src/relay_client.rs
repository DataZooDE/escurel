use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use datazoo_link_core::{
    b64std_decode, b64std_encode, b64url_encode, build_link_proof_message, compute_mcp_args_sha256,
    ct_equals_str, ec_private_from_pem, es256_sign, is_loopback_host, parse_strict_json,
    parse_url, rand_hex, verify_rotation, ApprovalV2Verifier, ApprovalV2VerifyContext,
    AssertionVerifier, AssertionVerifyContext, Clock, ConfirmVerifier, ConfirmVerifyContext,
    ErrorCode, Frame, FrameCodec, FrameType, JsonValue, LinkError, OutOfBandFrameQueue, Result,
    StreamFlowWindow, StreamSequenceTracker, SystemClock, ASSERTION_EXPIRY_LEEWAY_SEC,
    ASSERTION_SEEN_KEEP_SEC, CONFIRM_TYP, DEFAULT_INITIAL_WINDOW_BYTES, DEFAULT_MAX_WINDOW_BYTES,
    MAX_FRAME_RAW_BYTES, MAX_REQUEST_TOTAL_BYTES, MAX_RESPONSE_TOTAL_BYTES, PROTO_VERSION,
    SUBPROTOCOL,
};
use futures_util::{SinkExt, StreamExt};
use http::HeaderValue;
use tokio::sync::{mpsc, watch, Notify, Semaphore};
use tokio::task::{JoinHandle, JoinSet};
use tokio_rustls::TlsConnector;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{client_async_with_config, WebSocketStream};

use crate::control::{
    is_reserved_control_typ, peek_jws_typ, verify_signed_control_jws, NodeControlHandler,
    OpStreamRequest, OutboundStreamResult, CONTROL_EXPIRY_LEEWAY_SEC,
};
use crate::enrollment::{validate_enrollment, CloudEnrollment, EnrollmentStore};
use crate::policy::{
    resolve_consent_decision, DispatchContext, FrameSender, LoopbackDispatcher, McpCallMeta,
    NodeTrustPolicy, OutboundItem, StreamCreditHandle,
};
use crate::proxy::{
    decide_proxy_async, make_proxy_auths, make_proxy_resolver, open_proxy_tunnel, ProxyAuthFactory,
    ProxyConfig, ProxyResolution, ProxyResolver,
};
use crate::replay_ledger::{make_enrollment_scope, ReplayLedger};
use crate::signer::{map_keychain_error, DeviceSigner};
use crate::tls::{build_tls_client_config, server_name_for_host};

pub const MAX_HEARTBEAT_LEASE_MS: u64 = 30_000;
pub const DEFAULT_MAX_ACTIVE_STREAMS: usize = 64;
pub const DEFAULT_MAX_CONCURRENT_QUACK: usize = 8;
pub const DEFAULT_MAX_STREAMING_RESPONSE_BYTES: usize = 512 << 20; // 512 MiB streaming cap
pub const DEFAULT_MAX_TOTAL_BUFFERED_BYTES: usize = 16 << 20;
pub const DEFAULT_MAX_WRITE_QUEUE_DATA_FRAMES: usize = 256;
pub const DEFAULT_MAX_WRITE_QUEUE_OOB_FRAMES: usize = 1024;
pub const DEFAULT_DRAIN_GRACE_MS: u64 = 2_000;
pub const MAX_CONCURRENT_CTRL_TASKS: usize = 16;
pub const MAX_PENDING_TRUST_UPDATES: usize = 16;
pub const WAKE_DEBOUNCE_MS: u64 = 250;
pub const MAX_WIRE_MESSAGE_BYTES: usize = (MAX_FRAME_RAW_BYTES.div_ceil(3) * 4) + (64 << 10);

enum WsTransportStream {
    Plain(tokio::net::TcpStream),
    Tls(Box<tokio_rustls::client::TlsStream<tokio::net::TcpStream>>),
}

impl tokio::io::AsyncRead for WsTransportStream {
    fn poll_read(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        match self.get_mut() {
            Self::Plain(s) => std::pin::Pin::new(s).poll_read(cx, buf),
            Self::Tls(s) => std::pin::Pin::new(s.as_mut()).poll_read(cx, buf),
        }
    }
}

impl tokio::io::AsyncWrite for WsTransportStream {
    fn poll_write(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        match self.get_mut() {
            Self::Plain(s) => std::pin::Pin::new(s).poll_write(cx, buf),
            Self::Tls(s) => std::pin::Pin::new(s.as_mut()).poll_write(cx, buf),
        }
    }

    fn poll_flush(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        match self.get_mut() {
            Self::Plain(s) => std::pin::Pin::new(s).poll_flush(cx),
            Self::Tls(s) => std::pin::Pin::new(s.as_mut()).poll_flush(cx),
        }
    }

    fn poll_shutdown(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        match self.get_mut() {
            Self::Plain(s) => std::pin::Pin::new(s).poll_shutdown(cx),
            Self::Tls(s) => std::pin::Pin::new(s.as_mut()).poll_shutdown(cx),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelayLinkState {
    Disconnected,
    Connecting,
    Handshaking,
    Ready,
    Draining,
    Stopped,
}

#[derive(Debug, Clone)]
pub enum RelayEvent {
    StateChanged(RelayLinkState),
    Ready { session_id: String, bundle_version: u64 },
    Disconnected { reason: String },
    TrustUpdated { bundle_version: u64 },
    ClockSkewDetected { message: String },
    ProxyResolved(ProxyResolution),
    WakeTriggerProcessed,
}

pub type ApprovalContextProvider =
    Arc<dyn Fn(&Frame) -> Option<ApprovalV2VerifyContext> + Send + Sync>;
pub type ConfirmContextProvider =
    Arc<dyn Fn(&Frame) -> Option<ConfirmVerifyContext> + Send + Sync>;

#[derive(Clone)]
pub struct RelayLinkConfig {
    pub link_url: String,
    pub allow_insecure_transport: bool,
    pub outpost_version: String,
    pub min_gw_proto: u32,
    pub caps: Vec<String>,
    pub heartbeat_interval_ms: u64,
    pub heartbeat_lease_ms: u64,
    pub reconnect_base_ms: u64,
    pub reconnect_max_ms: u64,
    pub connect_timeout_ms: u64,
    pub handshake_timeout_ms: u64,
    pub write_timeout_ms: u64,
    pub drain_grace_ms: u64,
    pub ca_bundle_path: Option<PathBuf>,
    pub proxy_resolver: Option<Arc<dyn ProxyResolver>>,
    pub proxy_auths: Vec<ProxyAuthFactory>,
    pub initial_window_bytes: usize,
    pub max_active_streams: usize,
    /// Fallback per-channel concurrency cap for `"quack"` when absent from `max_concurrent_per_channel`.
    pub max_concurrent_quack: usize,
    /// Per-channel concurrency caps (e.g. `{"quack": 32, "quack-mesh": 16, "mcp": 64}`).
    pub max_concurrent_per_channel: BTreeMap<String, usize>,
    /// Max cumulative raw bytes emitted on a single streaming response (0 falls back to 64 MiB).
    pub max_streaming_response_bytes: usize,
    pub max_total_buffered_bytes: usize,
    pub expected_res: String,
    /// Optional explicit allowlist of workspace/resource IDs for multi-workspace nodes.
    /// When non-empty, takes precedence over `expected_res`: each incoming assertion's `res`
    /// claim MUST match one non-empty entry here and is then cryptographically verified via
    /// `AssertionVerifyContext::expected_res`.
    pub allowed_res: Vec<String>,
    /// Optional allowed assertion channels; empty defaults to `["mcp", "quack"]`.
    pub allowed_channels: Vec<String>,
    pub approval_context_provider: Option<ApprovalContextProvider>,
    pub confirm_context_provider: Option<ConfirmContextProvider>,
    pub on_event: Option<Arc<dyn Fn(RelayEvent) + Send + Sync>>,
    /// Optional OS keychain / hardware-backed ES256 signer.
    pub device_signer: Option<Arc<dyn DeviceSigner>>,
    /// Optional E2 local consent flags (strictly opt-in, default false).
    pub emit_approval_event: bool,
    pub enforce_interactive_consent: bool,
    /// Optional E3a handler for verified, replay-protected gateway-signed control JWS frames.
    pub control_handler: Option<Arc<dyn NodeControlHandler>>,
    /// Optional E3b cap for node-initiated (OP-opened) outbound stream uploads.
    pub max_outbound_stream_bytes: usize,
}

impl std::fmt::Debug for RelayLinkConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RelayLinkConfig")
            .field("link_url", &self.link_url)
            .field("allow_insecure_transport", &self.allow_insecure_transport)
            .field("outpost_version", &self.outpost_version)
            .field("has_proxy_resolver", &self.proxy_resolver.is_some())
            .field("proxy_auth_count", &self.proxy_auths.len())
            .field("expected_res", &self.expected_res)
            .finish()
    }
}

impl Default for RelayLinkConfig {
    fn default() -> Self {
        Self {
            link_url: String::new(),
            allow_insecure_transport: false,
            outpost_version: "0.1.0".to_owned(),
            min_gw_proto: 1,
            caps: vec![
                "mcp/1".to_owned(),
                "cancel/1".to_owned(),
                "chunks/1".to_owned(),
                "approval/2".to_owned(),
                "trust-bundle/1".to_owned(),
            ],
            heartbeat_interval_ms: 10_000,
            heartbeat_lease_ms: MAX_HEARTBEAT_LEASE_MS,
            reconnect_base_ms: 200,
            reconnect_max_ms: 30_000,
            connect_timeout_ms: 15_000,
            handshake_timeout_ms: 15_000,
            write_timeout_ms: 10_000,
            drain_grace_ms: DEFAULT_DRAIN_GRACE_MS,
            ca_bundle_path: None,
            proxy_resolver: None,
            proxy_auths: Vec::new(),
            initial_window_bytes: DEFAULT_INITIAL_WINDOW_BYTES,
            max_active_streams: DEFAULT_MAX_ACTIVE_STREAMS,
            max_concurrent_quack: DEFAULT_MAX_CONCURRENT_QUACK,
            max_concurrent_per_channel: BTreeMap::new(),
            max_streaming_response_bytes: DEFAULT_MAX_STREAMING_RESPONSE_BYTES,
            max_total_buffered_bytes: DEFAULT_MAX_TOTAL_BUFFERED_BYTES,
            expected_res: String::new(),
            allowed_res: Vec::new(),
            allowed_channels: Vec::new(),
            approval_context_provider: None,
            confirm_context_provider: None,
            on_event: None,
            device_signer: None,
            emit_approval_event: false,
            enforce_interactive_consent: false,
            control_handler: None,
            max_outbound_stream_bytes: MAX_REQUEST_TOTAL_BYTES,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StreamPhase {
    Receiving,
    Dispatched,
}

struct ActiveStream {
    stream_gen: u64,
    phase: StreamPhase,
    req_frame: Frame,
    body_accum: Vec<u8>,
    buffer_permit: BufferPermit,
    recv_window: StreamFlowWindow,
    cancelled: Arc<AtomicBool>,
    send_window: Arc<tokio::sync::Mutex<StreamFlowWindow>>,
    window_notify: Arc<Notify>,
    task: Option<JoinHandle<()>>,
    out_seq: u32,
    out_seq_exhausted: bool,
    headers_sent: bool,
    terminal_sent: bool,
    completed_cleanly: bool,
    bytes_sent: usize,
    channel_cap_tracked: bool,
}

impl Drop for ActiveStream {
    fn drop(&mut self) {
        if !self.completed_cleanly {
            self.cancelled.store(true, Ordering::Release);
            self.window_notify.notify_waiters();
            if let Some(t) = self.task.take() {
                t.abort();
            }
        }
    }
}

struct BufferPermit {
    bytes: usize,
    total: Arc<AtomicUsize>,
}

impl BufferPermit {
    fn new(total: Arc<AtomicUsize>, bytes: usize) -> Self {
        if bytes > 0 {
            total.fetch_add(bytes, Ordering::AcqRel);
        }
        Self { bytes, total }
    }

    fn grow(&mut self, add: usize) {
        if add > 0 {
            self.total.fetch_add(add, Ordering::AcqRel);
            self.bytes = self.bytes.saturating_add(add);
        }
    }

    fn take(&mut self) -> Self {
        Self {
            bytes: std::mem::take(&mut self.bytes),
            total: self.total.clone(),
        }
    }
}

impl Drop for BufferPermit {
    fn drop(&mut self) {
        if self.bytes > 0 {
            let mut cur = self.total.load(Ordering::Acquire);
            loop {
                let next = cur.saturating_sub(self.bytes);
                match self
                    .total
                    .compare_exchange_weak(cur, next, Ordering::AcqRel, Ordering::Acquire)
                {
                    Ok(_) => break,
                    Err(actual) => cur = actual,
                }
            }
        }
    }
}

#[derive(Clone)]
pub struct WakeHandle {
    notify: Arc<Notify>,
}

impl std::fmt::Debug for WakeHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WakeHandle").finish_non_exhaustive()
    }
}

impl WakeHandle {
    /// Signals OS sleep/wake or network-interface change.
    /// Rate-limited inside `RelayLinkClient` so repeated bursts never trigger a reconnect storm.
    pub fn notify_wake_or_network_change(&self) {
        self.notify.notify_one();
    }
}

pub struct RelayLinkClient {
    enrollment_store: Arc<dyn EnrollmentStore>,
    replay_ledger: Arc<dyn ReplayLedger>,
    approval_ledger: Option<Arc<dyn ReplayLedger>>,
    dispatcher: Arc<dyn LoopbackDispatcher>,
    trust_policy: Arc<dyn NodeTrustPolicy>,
    cfg: RelayLinkConfig,
    clock: Arc<dyn Clock>,
    stop_tx: watch::Sender<bool>,
    stop_rx: watch::Receiver<bool>,
    wake_notify: Arc<Notify>,
    reconnect_count: Arc<AtomicU64>,
    state: Arc<Mutex<(RelayLinkState, String, u64)>>,
    last_resolution: Arc<Mutex<Option<ProxyResolution>>>,
    op_stream_tx: Arc<Mutex<Option<mpsc::Sender<OpStreamRequest>>>>,
}

impl std::fmt::Debug for RelayLinkClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RelayLinkClient").finish_non_exhaustive()
    }
}

fn is_stopped(rx: &watch::Receiver<bool>) -> bool {
    *rx.borrow()
}

async fn wait_for_stop(mut rx: watch::Receiver<bool>) {
    if *rx.borrow() {
        return;
    }
    let _ = rx.changed().await;
}

impl RelayLinkClient {
    pub fn new(
        enrollment_store: Arc<dyn EnrollmentStore>,
        replay_ledger: Arc<dyn ReplayLedger>,
        approval_ledger: Option<Arc<dyn ReplayLedger>>,
        dispatcher: Arc<dyn LoopbackDispatcher>,
        trust_policy: Arc<dyn NodeTrustPolicy>,
        cfg: RelayLinkConfig,
        clock: Option<Arc<dyn Clock>>,
    ) -> Self {
        let (stop_tx, stop_rx) = watch::channel(false);
        Self {
            enrollment_store,
            replay_ledger,
            approval_ledger,
            dispatcher,
            trust_policy,
            cfg,
            clock: clock.unwrap_or_else(|| Arc::new(SystemClock)),
            stop_tx,
            stop_rx,
            wake_notify: Arc::new(Notify::new()),
            reconnect_count: Arc::new(AtomicU64::new(0)),
            state: Arc::new(Mutex::new((
                RelayLinkState::Disconnected,
                String::new(),
                0,
            ))),
            last_resolution: Arc::new(Mutex::new(None)),
            op_stream_tx: Arc::new(Mutex::new(None)),
        }
    }

    pub fn wake_handle(&self) -> WakeHandle {
        WakeHandle {
            notify: self.wake_notify.clone(),
        }
    }

    /// Persistent cancellation safe at any point (before `run()`, during connect, handshake, or session).
    pub fn request_stop(&self) {
        let _ = self.stop_tx.send(true);
    }

    pub fn state(&self) -> RelayLinkState {
        self.state
            .lock()
            .map(|g| g.0)
            .unwrap_or(RelayLinkState::Stopped)
    }

    pub fn link_session_id(&self) -> String {
        self.state
            .lock()
            .map(|g| g.1.clone())
            .unwrap_or_default()
    }

    pub fn reconnect_count(&self) -> u64 {
        self.reconnect_count.load(Ordering::Acquire)
    }

    /// Returns the most recent proxy resolution computed on connect/reconnect.
    pub fn last_resolution(&self) -> Option<ProxyResolution> {
        self.last_resolution.lock().ok().and_then(|g| g.clone())
    }

    /// Opens a node-initiated (OP-opened) even-numbered stream (`stream_id = 2, 4, ...`)
    /// with `MAX_FRAME_RAW_BYTES` (256 KiB) slicing and `StreamFlowWindow` credit accounting.
    pub async fn open_outbound_stream(
        &self,
        channel: &str,
        meta: Option<serde_json::Value>,
        chunks: Vec<Vec<u8>>,
        timeout_ms: u64,
    ) -> OutboundStreamResult {
        if channel.is_empty() {
            return OutboundStreamResult {
                error_code: "EPL-INVALID-ARGUMENT".to_owned(),
                ..Default::default()
            };
        }
        let max_bytes = if self.cfg.max_outbound_stream_bytes > 0 {
            self.cfg.max_outbound_stream_bytes
        } else {
            MAX_REQUEST_TOTAL_BYTES
        };
        let mut total: usize = 0;
        for c in &chunks {
            if c.len() > max_bytes || total > max_bytes - c.len() {
                return OutboundStreamResult {
                    error_code: "EPL-PAYLOAD-TOO-LARGE".to_owned(),
                    ..Default::default()
                };
            }
            total += c.len();
        }
        let tx = self.op_stream_tx.lock().ok().and_then(|g| g.clone());
        let Some(tx) = tx else {
            return OutboundStreamResult {
                error_code: "EPL-LINK-OFFLINE".to_owned(),
                ..Default::default()
            };
        };
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        let req = OpStreamRequest {
            channel: channel.to_owned(),
            meta,
            chunks,
            timeout_ms: timeout_ms.max(1),
            reply_tx,
        };
        if tx.send(req).await.is_err() {
            return OutboundStreamResult {
                error_code: "EPL-LINK-OFFLINE".to_owned(),
                ..Default::default()
            };
        }
        match tokio::time::timeout(Duration::from_millis(timeout_ms.max(1) + 500), reply_rx).await {
            Ok(Ok(r)) => r,
            Ok(Err(_)) => OutboundStreamResult {
                error_code: "EPL-LINK-OFFLINE".to_owned(),
                ..Default::default()
            },
            Err(_) => OutboundStreamResult {
                error_code: "EPL-LINK-TIMEOUT".to_owned(),
                ..Default::default()
            },
        }
    }

    fn emit(&self, ev: RelayEvent) {
        if let Some(ref cb) = self.cfg.on_event {
            cb(ev);
        }
    }

    fn set_state(&self, next: RelayLinkState) {
        if let Ok(mut g) = self.state.lock() {
            g.0 = next;
        }
        self.emit(RelayEvent::StateChanged(next));
    }

    /// Runs the reconnect loop until `request_stop()` is called.
    pub async fn run(&self) {
        let base_backoff = self.cfg.reconnect_base_ms.max(20);
        let max_backoff = self.cfg.reconnect_max_ms.max(base_backoff);
        let mut backoff_ms = base_backoff;
        let mut connected_once = false;
        let mut last_wake_reconnect = Instant::now()
            .checked_sub(Duration::from_secs(10))
            .unwrap_or_else(Instant::now);

        while !is_stopped(&self.stop_rx) {
            let enrollment = match self.enrollment_store.load() {
                Ok(Some(e)) if e.active => e,
                _ => {
                    self.set_state(RelayLinkState::Disconnected);
                    tokio::select! {
                        biased;
                        _ = wait_for_stop(self.stop_rx.clone()) => break,
                        _ = self.wake_notify.notified() => continue,
                        _ = tokio::time::sleep(Duration::from_millis(backoff_ms)) => continue,
                    }
                }
            };

            if connected_once {
                self.reconnect_count.fetch_add(1, Ordering::AcqRel);
            }
            let (reached_ready, retry_after_ms) =
                match self.run_one_session(&enrollment, &mut last_wake_reconnect).await {
                    Ok(pair) => pair,
                    Err(err) => {
                        if err.code == ErrorCode::AuthClockSkew {
                            self.emit(RelayEvent::ClockSkewDetected {
                                message: err.message.clone(),
                            });
                        }
                        self.emit(RelayEvent::Disconnected {
                            reason: err.to_string(),
                        });
                        (false, 0)
                    }
                };
            connected_once = true;
            if is_stopped(&self.stop_rx) {
                break;
            }
            backoff_ms = if reached_ready {
                base_backoff
            } else {
                (backoff_ms.saturating_mul(2)).min(max_backoff)
            };
            let jitter_span = (backoff_ms / 4).max(1);
            let jitter = u64::from_le_bytes(
                datazoo_link_core::rand_bytes(8)
                    .try_into()
                    .unwrap_or([0; 8]),
            ) % jitter_span;
            let wait_ms = backoff_ms.max(retry_after_ms).saturating_add(jitter);

            self.set_state(RelayLinkState::Disconnected);
            let sleep_fut = tokio::time::sleep(Duration::from_millis(wait_ms));
            tokio::select! {
                biased;
                _ = wait_for_stop(self.stop_rx.clone()) => break,
                _ = self.wake_notify.notified() => {
                    let since = last_wake_reconnect.elapsed();
                    if since < Duration::from_millis(WAKE_DEBOUNCE_MS) {
                        tokio::select! {
                            _ = wait_for_stop(self.stop_rx.clone()) => break,
                            _ = tokio::time::sleep(Duration::from_millis(WAKE_DEBOUNCE_MS) - since) => {}
                        }
                    }
                    last_wake_reconnect = Instant::now();
                    self.emit(RelayEvent::WakeTriggerProcessed);
                }
                _ = sleep_fut => {}
            }
        }
        self.set_state(RelayLinkState::Stopped);
    }

    async fn run_one_session(
        &self,
        enrollment: &CloudEnrollment,
        last_wake_reconnect: &mut Instant,
    ) -> Result<(bool, u64)> {
        // Unconditional Layer-2 enrollment validation (never trust custom EnrollmentStore impls!).
        validate_enrollment(
            enrollment,
            self.cfg.device_signer.is_none(),
            self.cfg.allow_insecure_transport,
        )?;
        if is_stopped(&self.stop_rx) {
            return Ok((false, 0));
        }

        self.set_state(RelayLinkState::Connecting);
        let link_url = if self.cfg.link_url.is_empty() {
            enrollment.link_url.as_str()
        } else {
            self.cfg.link_url.as_str()
        };
        let u = parse_url(link_url)?;
        if u.scheme != "wss"
            && !(self.cfg.allow_insecure_transport
                && u.scheme == "ws"
                && is_loopback_host(&u.host))
        {
            return Err(LinkError::new(
                ErrorCode::InvalidArgument,
                "relay: link_url must use wss://",
            ));
        }
        let port = u.port_u16()?;
        let timeout = Duration::from_millis(self.cfg.connect_timeout_ms.max(500));
        let default_cfg = ProxyConfig::default();
        let resolver = self
            .cfg
            .proxy_resolver
            .clone()
            .unwrap_or_else(|| make_proxy_resolver(&default_cfg));
        let default_auths = if self.cfg.proxy_resolver.is_none() && self.cfg.proxy_auths.is_empty() {
            make_proxy_auths(&default_cfg)
        } else {
            Vec::new()
        };
        let auths: Vec<ProxyAuthFactory> = if !self.cfg.proxy_auths.is_empty() {
            self.cfg.proxy_auths.clone()
        } else {
            default_auths
        };
        if let Ok(mut g) = self.last_resolution.lock() {
            *g = None;
        }
        let decision = tokio::select! {
            biased;
            _ = wait_for_stop(self.stop_rx.clone()) => return Ok((false, 0)),
            res = decide_proxy_async(link_url.to_owned(), Some(resolver), auths, timeout) => res?,
        };
        let resolution = decision.to_resolution();
        if let Ok(mut g) = self.last_resolution.lock() {
            *g = Some(resolution.clone());
        }
        self.emit(RelayEvent::ProxyResolved(resolution));
        let tcp = tokio::select! {
            biased;
            _ = wait_for_stop(self.stop_rx.clone()) => return Ok((false, 0)),
            res = open_proxy_tunnel(u.host_unbracketed(), port, &decision, timeout) => res?,
        };

        let mut ws_req = link_url
            .into_client_request()
            .map_err(|e| LinkError::new(ErrorCode::WsConnectFailed, format!("ws request: {e}")))?;
        ws_req.headers_mut().insert(
            "Sec-WebSocket-Protocol",
            HeaderValue::from_static(SUBPROTOCOL),
        );

        let transport = if u.is_tls() {
            let tls_cfg = build_tls_client_config(self.cfg.ca_bundle_path.as_deref())?;
            let connector = TlsConnector::from(tls_cfg);
            let sni = server_name_for_host(&u.host)?;
            let tls_stream = tokio::select! {
                biased;
                _ = wait_for_stop(self.stop_rx.clone()) => return Ok((false, 0)),
                res = tokio::time::timeout(timeout, connector.connect(sni, tcp)) => {
                    res.map_err(|_| LinkError::new(ErrorCode::WsConnectFailed, "TLS handshake timed out"))?
                        .map_err(|e| LinkError::new(ErrorCode::WsConnectFailed, format!("TLS handshake failed: {e}")))?
                }
            };
            WsTransportStream::Tls(Box::new(tls_stream))
        } else {
            WsTransportStream::Plain(tcp)
        };

        let ws_cfg = WebSocketConfig {
            max_message_size: Some(MAX_WIRE_MESSAGE_BYTES),
            max_frame_size: Some(MAX_WIRE_MESSAGE_BYTES),
            ..Default::default()
        };

        let (mut ws, upgrade_resp) = tokio::select! {
            biased;
            _ = wait_for_stop(self.stop_rx.clone()) => return Ok((false, 0)),
            res = tokio::time::timeout(timeout, client_async_with_config(ws_req, transport, Some(ws_cfg))) => {
                res.map_err(|_| LinkError::new(ErrorCode::WsConnectFailed, "WS handshake timed out"))?
                    .map_err(|e| LinkError::new(ErrorCode::WsConnectFailed, format!("WS connect: {e}")))?
            }
        };

        // Enforce negotiated WebSocket subprotocol matches datazoo-link.v1 when echoed.
        if let Some(proto_hdr) = upgrade_resp.headers().get("sec-websocket-protocol") {
            let val = proto_hdr.to_str().unwrap_or("").trim();
            if val != SUBPROTOCOL {
                return Err(LinkError::new(
                    ErrorCode::ProtocolViolation,
                    format!("WS server negotiated unexpected subprotocol '{val}'"),
                ));
            }
        }

        self.set_state(RelayLinkState::Handshaking);
        let hs_timeout = Duration::from_millis(self.cfg.handshake_timeout_ms.max(500));
        let (session_id, reconnect_before_s) = tokio::select! {
            biased;
            _ = wait_for_stop(self.stop_rx.clone()) => return Ok((false, 0)),
            res = tokio::time::timeout(hs_timeout, self.handshake(&mut ws, enrollment)) => {
                res.map_err(|_| LinkError::new(ErrorCode::WsConnectFailed, "link handshake timed out"))??
            }
        };

        let mut session_enrollment = enrollment.clone();
        let mut pinned_bundle = session_enrollment.trust_bundle.clone();
        let assertion_verifier = Arc::new(AssertionVerifier::with_allowed_channels(
            pinned_bundle.clone(),
            Some(self.clock.clone()),
            &self.cfg.allowed_channels,
        )?);
        let approval_verifier = Arc::new(ApprovalV2Verifier::new(
            pinned_bundle.clone(),
            Some(self.clock.clone()),
        )?);
        let confirm_verifier = Arc::new(ConfirmVerifier::new(
            pinned_bundle.clone(),
            Some(self.clock.clone()),
        )?);

        if let Ok(mut g) = self.state.lock() {
            g.0 = RelayLinkState::Ready;
            g.1 = session_id.clone();
            g.2 = pinned_bundle.bundle_version;
        }
        self.emit(RelayEvent::Ready {
            session_id: session_id.clone(),
            bundle_version: pinned_bundle.bundle_version,
        });

        let write_timeout = Duration::from_millis(self.cfg.write_timeout_ms.max(500));

        // Push initial catalog snapshot (promoting catalog_hash/policy_fp/sap_sid/sap_client to top-level frame fields).
        let snap = self.dispatcher.build_catalog_snapshot();
        let mut cat = Frame::new(FrameType::Catalog);
        if let Some(obj) = snap.as_object() {
            if let Some(s) = obj.get("catalog_hash").and_then(serde_json::Value::as_str) {
                cat.catalog_hash = s.to_owned();
            }
            if let Some(s) = obj.get("policy_fp").and_then(serde_json::Value::as_str) {
                cat.policy_fp = s.to_owned();
            }
            if let Some(s) = obj.get("sap_sid").and_then(serde_json::Value::as_str) {
                cat.sap_sid = s.to_owned();
            }
            if let Some(s) = obj.get("sap_client").and_then(serde_json::Value::as_str) {
                cat.sap_client = s.to_owned();
            }
        }
        cat.catalog = Some(snap);
        if let Ok(cat_wire) = FrameCodec::encode(&cat) {
            send_text_bounded(&mut ws, cat_wire, write_timeout).await?;
        }

        let (mut ws_sink, mut ws_stream) = ws.split();
        let (out_tx, mut out_rx) = mpsc::unbounded_channel::<OutboundItem>();
        let data_permits = Arc::new(Semaphore::new(DEFAULT_MAX_WRITE_QUEUE_DATA_FRAMES));
        let (ctrl_tx, mut ctrl_rx) = mpsc::channel::<Frame>(64);
        let ctrl_sem = Arc::new(Semaphore::new(MAX_CONCURRENT_CTRL_TASKS));
        let mut ctrl_tasks: JoinSet<()> = JoinSet::new();
        let (trust_done_tx, mut trust_done_rx) =
            mpsc::channel::<(Frame, Result<datazoo_link_core::TrustBundle>)>(8);
        let mut trust_update_busy = false;
        let mut trust_update_queue: VecDeque<Frame> = VecDeque::new();
        let mut oob_queue = OutOfBandFrameQueue::new(
            DEFAULT_MAX_WRITE_QUEUE_OOB_FRAMES,
            DEFAULT_MAX_WRITE_QUEUE_DATA_FRAMES,
        );

        let hb_interval = Duration::from_millis(self.cfg.heartbeat_interval_ms.max(500));
        let hb_lease = Duration::from_millis(
            self.cfg
                .heartbeat_lease_ms
                .clamp(1000, MAX_HEARTBEAT_LEASE_MS),
        );
        let mut last_rx = Instant::now();
        let mut hb_tick = tokio::time::interval_at(
            tokio::time::Instant::now() + hb_interval,
            hb_interval,
        );
        hb_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

        let drain_grace = Duration::from_millis(self.cfg.drain_grace_ms.max(50));
        let mut draining = false;
        let mut drain_deadline: Option<tokio::time::Instant> = None;
        let planned_reconnect_at: Option<tokio::time::Instant> = if reconnect_before_s > 0 {
            let delay_s = u64::try_from(reconnect_before_s)
                .unwrap_or(1)
                .clamp(1, 86_400 * 30);
            tokio::time::Instant::now().checked_add(Duration::from_secs(delay_s))
        } else {
            None
        };

        let mut seq_tracker = StreamSequenceTracker::default();
        let mut streams: BTreeMap<u64, ActiveStream> = BTreeMap::new();
        struct AbortOnDrop(Option<JoinHandle<()>>);
        impl Drop for AbortOnDrop {
            fn drop(&mut self) {
                if let Some(t) = self.0.take() {
                    t.abort();
                }
            }
        }
        struct PendingOpOutbound {
            window: Arc<tokio::sync::Mutex<StreamFlowWindow>>,
            notify: Arc<Notify>,
            deadline: tokio::time::Instant,
            resp: OutboundStreamResult,
            reply_tx: Option<tokio::sync::oneshot::Sender<OutboundStreamResult>>,
            _upload_task: AbortOnDrop,
            seq_tracker: StreamSequenceTracker,
        }
        let mut op_outbound: BTreeMap<u64, PendingOpOutbound> = BTreeMap::new();
        let (op_tx, mut op_rx) = mpsc::channel::<OpStreamRequest>(32);
        if let Ok(mut g) = self.op_stream_tx.lock() {
            *g = Some(op_tx);
        }
        struct OpTxGuard(Arc<Mutex<Option<mpsc::Sender<OpStreamRequest>>>>);
        impl Drop for OpTxGuard {
            fn drop(&mut self) {
                if let Ok(mut g) = self.0.lock() {
                    *g = None;
                }
            }
        }
        let _op_tx_guard = OpTxGuard(self.op_stream_tx.clone());
        let mut active_channel_counts: BTreeMap<String, usize> = BTreeMap::new();
        let total_buffered_bytes = Arc::new(AtomicUsize::new(0));
        let effective_resp_cap = if self.cfg.max_streaming_response_bytes > 0 {
            self.cfg.max_streaming_response_bytes
        } else {
            MAX_RESPONSE_TOTAL_BYTES
        };
        let mut next_op_stream_id: u64 = 2;
        let mut next_stream_gen: u64 = 1;
        let mut goaway_retry_ms: u64 = 0;
        let mut prefer_inbound = true;

        enum DataEvent {
            Inbound(Option<std::result::Result<Message, tokio_tungstenite::tungstenite::Error>>),
            Outbound(Option<OutboundItem>),
        }

        let close_result: Result<()> = loop {
            // Drain any pending OOB frames immediately with bounded write timeout.
            let mut oob_err: Option<LinkError> = None;
            while let Some(f) = oob_queue.pop() {
                if let Ok(wire) = FrameCodec::encode(&f) {
                    if let Err(e) = send_sink_bounded(&mut ws_sink, Message::Text(wire), write_timeout).await {
                        oob_err = Some(e);
                        break;
                    }
                }
            }
            if let Some(e) = oob_err {
                break Err(e);
            }

            // Start the next queued TrustUpdate strictly one at a time so validation, persistence,
            // and verifier/bundle publication are serialized with zero rollback races.
            let mut tu_write_err: Option<LinkError> = None;
            while !trust_update_busy {
                let Some(tu_frame) = trust_update_queue.pop_front() else {
                    break;
                };
                match verify_rotation(&tu_frame.bundle_jwt, &pinned_bundle, self.clock.now_s()) {
                    Ok(next) => {
                        trust_update_busy = true;
                        let store = self.enrollment_store.clone();
                        let tdone = trust_done_tx.clone();
                        let next_c = next.clone();
                        ctrl_tasks.spawn(async move {
                            let res = tokio::task::spawn_blocking(move || {
                                store.update_trust_bundle_atomic(&next_c)?;
                                Ok::<_, LinkError>(next_c)
                            })
                            .await
                            .unwrap_or_else(|_| {
                                Err(LinkError::new(
                                    ErrorCode::InternalError,
                                    "trust update task panicked",
                                ))
                            });
                            let _ = tdone.send((tu_frame, res)).await;
                        });
                    }
                    Err(e) => {
                        let op_sid = next_op_stream_id;
                        next_op_stream_id = next_op_stream_id.saturating_add(2);
                        let mut er = make_error_res(op_sid, 403, e.code_str());
                        er.id = tu_frame.id;
                        if let Ok(w) = FrameCodec::encode(&er) {
                            if let Err(we) = send_sink_bounded(&mut ws_sink, Message::Text(w), write_timeout).await {
                                tu_write_err = Some(we);
                                break;
                            }
                        }
                    }
                }
            }
            if let Some(e) = tu_write_err {
                break Err(e);
            }

            if draining
                && streams.is_empty()
                && !trust_update_busy
                && trust_update_queue.is_empty()
                && ctrl_tasks.is_empty()
                && ctrl_rx.is_empty()
            {
                let _ = tokio::time::timeout(Duration::from_millis(250), ws_sink.close()).await;
                break Ok(());
            }

            tokio::select! {
                biased;

                _ = wait_for_stop(self.stop_rx.clone()) => {
                    let mut goaway = Frame::new(FrameType::Goaway);
                    goaway.reason = "stop".to_owned();
                    if let Ok(w) = FrameCodec::encode(&goaway) {
                        let _ = send_sink_bounded(&mut ws_sink, Message::Text(w), Duration::from_millis(500)).await;
                    }
                    let _ = tokio::time::timeout(Duration::from_millis(500), ws_sink.close()).await;
                    break Ok(());
                }

                _ = self.wake_notify.notified() => {
                    if last_wake_reconnect.elapsed() >= Duration::from_millis(WAKE_DEBOUNCE_MS) {
                        *last_wake_reconnect = Instant::now();
                        let mut ping = Frame::new(FrameType::Ping);
                        ping.ts_ms = self.clock.now_ms();
                        let _ = oob_queue.push(ping);
                        self.emit(RelayEvent::WakeTriggerProcessed);
                    }
                }

                _ = async {
                    if let Some(dl) = drain_deadline {
                        tokio::time::sleep_until(dl).await;
                    } else {
                        std::future::pending::<()>().await;
                    }
                }, if drain_deadline.is_some() => {
                    let _ = tokio::time::timeout(Duration::from_millis(250), ws_sink.close()).await;
                    break Ok(());
                }

                _ = async {
                    if let Some(pr) = planned_reconnect_at {
                        tokio::time::sleep_until(pr).await;
                    } else {
                        std::future::pending::<()>().await;
                    }
                }, if planned_reconnect_at.is_some() && !draining => {
                    let mut goaway = Frame::new(FrameType::Goaway);
                    goaway.reason = "ttl_refresh".to_owned();
                    if let Ok(w) = FrameCodec::encode(&goaway) {
                        let _ = send_sink_bounded(&mut ws_sink, Message::Text(w), Duration::from_millis(500)).await;
                    }
                    self.set_state(RelayLinkState::Draining);
                    draining = true;
                    drain_deadline = Some(tokio::time::Instant::now() + drain_grace);
                }

                Some((op_frame, res)) = trust_done_rx.recv() => {
                    trust_update_busy = false;
                    let op_sid = next_op_stream_id;
                    next_op_stream_id = next_op_stream_id.saturating_add(2);
                    match res {
                        Ok(next) => {
                            let ver = next.bundle_version;
                            let av_ok = assertion_verifier.update_bundle(next.clone());
                            let apv_ok = approval_verifier.update_bundle(next.clone());
                            let cv_ok = confirm_verifier.update_bundle(next.clone());
                            if let (Ok(()), Ok(()), Ok(())) = (av_ok, apv_ok, cv_ok) {
                                session_enrollment.trust_bundle = next.clone();
                                pinned_bundle = next;
                                if let Ok(mut g) = self.state.lock() {
                                    g.2 = ver;
                                }
                                self.emit(RelayEvent::TrustUpdated { bundle_version: ver });
                                let mut ack = Frame::new(FrameType::Res);
                                ack.stream_id = op_sid;
                                ack.id = op_frame.id;
                                ack.http_status = 200;
                                ack.bundle_version = ver;
                                ack.eof = true;
                                if let Ok(w) = FrameCodec::encode(&ack) {
                                    if let Err(e) = send_sink_bounded(&mut ws_sink, Message::Text(w), write_timeout).await {
                                        break Err(e);
                                    }
                                }
                            } else {
                                let mut err_res = make_error_res(op_sid, 500, "EPL-TRUST-INVALID");
                                err_res.id = op_frame.id;
                                if let Ok(w) = FrameCodec::encode(&err_res) {
                                    let _ = send_sink_bounded(&mut ws_sink, Message::Text(w), write_timeout).await;
                                }
                                break Err(LinkError::new(
                                    ErrorCode::TrustInvalid,
                                    "failed to publish persisted trust bundle to verifiers",
                                ));
                            }
                        }
                        Err(e) => {
                            let mut err_res = make_error_res(op_sid, 500, e.code_str());
                            err_res.id = op_frame.id;
                            if let Ok(w) = FrameCodec::encode(&err_res) {
                                let _ = send_sink_bounded(&mut ws_sink, Message::Text(w), write_timeout).await;
                            }
                            // Fail closed: abort session on persistence failure so revoked keys aren't retained.
                            break Err(e);
                        }
                    }
                }

                Some(ctrl_res) = ctrl_rx.recv() => {
                    let wire = match FrameCodec::encode(&ctrl_res) {
                        Ok(w) => w,
                        Err(e) => break Err(e),
                    };
                    if let Err(e) = send_sink_bounded(&mut ws_sink, Message::Text(wire), write_timeout).await {
                        break Err(e);
                    }
                }

                Some(op_req) = op_rx.recv(), if !draining => {
                    if op_outbound.len() >= self.cfg.max_active_streams {
                        let _ = op_req.reply_tx.send(OutboundStreamResult {
                            error_code: "EPL-QUACK-CAP-EXCEEDED".to_owned(),
                            ..Default::default()
                        });
                        continue;
                    }
                    let op_sid = next_op_stream_id;
                    next_op_stream_id = next_op_stream_id.saturating_add(2);
                    let mut req_frame = Frame::new(FrameType::Req);
                    req_frame.stream_id = op_sid;
                    req_frame.seq = 0;
                    req_frame.channel = op_req.channel;
                    req_frame.meta = op_req.meta;
                    req_frame.credit_bytes = self.cfg.initial_window_bytes as u32;
                    req_frame.deadline_ms = self.clock.now_ms().saturating_add(op_req.timeout_ms as i64);
                    req_frame.eof = op_req.chunks.is_empty();
                    let wire = match FrameCodec::encode_with_options(&req_frame, true) {
                        Ok(w) => w,
                        Err(e) => {
                            let _ = op_req.reply_tx.send(OutboundStreamResult {
                                stream_id: op_sid,
                                error_code: e.code_str().to_owned(),
                                ..Default::default()
                            });
                            continue;
                        }
                    };
                    if let Err(e) = send_sink_bounded(&mut ws_sink, Message::Text(wire), write_timeout).await {
                        let _ = op_req.reply_tx.send(OutboundStreamResult {
                            stream_id: op_sid,
                            error_code: "EPL-LINK-OFFLINE".to_owned(),
                            ..Default::default()
                        });
                        break Err(e);
                    }
                    let win = Arc::new(tokio::sync::Mutex::new(StreamFlowWindow::new(
                        self.cfg.initial_window_bytes,
                        DEFAULT_MAX_WINDOW_BYTES,
                    )));
                    let notify = Arc::new(Notify::new());
                    let op_deadline = tokio::time::Instant::now() + Duration::from_millis(op_req.timeout_ms);
                    let upload_task = if !op_req.chunks.is_empty() {
                        let out_tx_c = out_tx.clone();
                        let dp_c = data_permits.clone();
                        let chunks = op_req.chunks;
                        let dl_ms = req_frame.deadline_ms;
                        let win_c = win.clone();
                        let notify_c = notify.clone();
                        Some(tokio::spawn(async move {
                            let mut all_bytes = Vec::new();
                            for c in chunks {
                                all_bytes.extend_from_slice(&c);
                            }
                            let mut offset = 0usize;
                            let mut seq: u32 = 1;
                            if all_bytes.is_empty() {
                                if let Ok(permit) = dp_c.acquire_owned().await {
                                    let mut ch = Frame::new(FrameType::Chunk);
                                    ch.stream_id = op_sid;
                                    ch.seq = seq;
                                    ch.deadline_ms = dl_ms;
                                    ch.eof = true;
                                    let _ = out_tx_c.send(OutboundItem::Frame(Box::new(ch), permit));
                                }
                                return;
                            }
                            while offset < all_bytes.len() {
                                let rem = all_bytes.len() - offset;
                                let wait_res = tokio::time::timeout_at(op_deadline, async {
                                    loop {
                                        let notified = notify_c.notified();
                                        tokio::pin!(notified);
                                        notified.as_mut().enable();
                                        {
                                            let mut w = win_c.lock().await;
                                            let avail = w.remaining();
                                            if avail > 0 {
                                                let take = avail.min(MAX_FRAME_RAW_BYTES).min(rem);
                                                if w.consume(take) {
                                                    return take;
                                                }
                                            }
                                        }
                                        notified.await;
                                    }
                                })
                                .await;
                                let Ok(take) = wait_res else {
                                    return;
                                };
                                let Ok(permit) = dp_c.clone().acquire_owned().await else {
                                    return;
                                };
                                let mut ch = Frame::new(FrameType::Chunk);
                                ch.stream_id = op_sid;
                                ch.seq = seq;
                                seq = seq.saturating_add(1);
                                ch.deadline_ms = dl_ms;
                                ch.eof = offset + take >= all_bytes.len();
                                ch.payload_b64 = b64std_encode(&all_bytes[offset..offset + take]);
                                offset += take;
                                if out_tx_c.send(OutboundItem::Frame(Box::new(ch), permit)).is_err() {
                                    return;
                                }
                            }
                        }))
                    } else {
                        None
                    };
                    op_outbound.insert(
                        op_sid,
                        PendingOpOutbound {
                            window: win,
                            notify,
                            deadline: op_deadline,
                            resp: OutboundStreamResult {
                                stream_id: op_sid,
                                ..Default::default()
                            },
                            reply_tx: Some(op_req.reply_tx),
                            _upload_task: AbortOnDrop(upload_task),
                            seq_tracker: StreamSequenceTracker::default(),
                        },
                    );
                }

                _ = hb_tick.tick() => {
                    if last_rx.elapsed() > hb_lease {
                        break Err(LinkError::new(ErrorCode::WsClosed, "heartbeat lease expired"));
                    }
                    let now_ti = tokio::time::Instant::now();
                    let expired_ops: Vec<u64> = op_outbound
                        .iter()
                        .filter(|(_, op)| now_ti >= op.deadline)
                        .map(|(&sid, _)| sid)
                        .collect();
                    for sid in expired_ops {
                        if let Some(mut op) = op_outbound.remove(&sid) {
                            op.resp.ok = false;
                            op.resp.error_code = "EPL-LINK-TIMEOUT".to_owned();
                            if let Some(tx) = op.reply_tx.take() {
                                let _ = tx.send(op.resp);
                            }
                            let mut cancel = Frame::new(FrameType::Cancel);
                            cancel.stream_id = sid;
                            cancel.reason = "timeout".to_owned();
                            let _ = oob_queue.push(cancel);
                        }
                    }
                    let mut ping = Frame::new(FrameType::Ping);
                    ping.ts_ms = self.clock.now_ms();
                    let _ = oob_queue.push(ping);
                }

                Some(_) = ctrl_tasks.join_next(), if !ctrl_tasks.is_empty() => {}

                // Alternate priority between inbound WS reads and outbound data frames so
                // neither direction can starve the other while keeping stop/timers/ctrl above both.
                data_ev = async {
                    if prefer_inbound {
                        tokio::select! {
                            biased;
                            m = ws_stream.next() => DataEvent::Inbound(m),
                            o = out_rx.recv() => DataEvent::Outbound(o),
                        }
                    } else {
                        tokio::select! {
                            biased;
                            o = out_rx.recv() => DataEvent::Outbound(o),
                            m = ws_stream.next() => DataEvent::Inbound(m),
                        }
                    }
                } => {
                    prefer_inbound = !prefer_inbound;
                    match data_ev {
                        DataEvent::Inbound(maybe_msg) => {
                    let msg = match maybe_msg {
                        Some(Ok(m)) => m,
                        Some(Err(e)) => break Err(LinkError::new(ErrorCode::WsClosed, format!("WS read: {e}"))),
                        None => break Err(LinkError::new(ErrorCode::WsClosed, "WS closed by gateway")),
                    };
                    last_rx = Instant::now();
                    let text = match msg {
                        Message::Text(t) => t,
                        Message::Ping(p) => {
                            if let Err(e) = send_sink_bounded(&mut ws_sink, Message::Pong(p), write_timeout).await {
                                break Err(e);
                            }
                            continue;
                        }
                        Message::Pong(_) => continue,
                        Message::Close(_) => break Err(LinkError::new(ErrorCode::WsClosed, "WS close frame")),
                        _ => break Err(LinkError::new(ErrorCode::ProtocolViolation, "unexpected binary WS frame")),
                    };
                    let frame = match FrameCodec::decode(&text) {
                        Ok(f) => f,
                        Err(e) => break Err(e),
                    };

                    match frame.frame_type {
                        FrameType::Ping => {
                            let mut pong = Frame::new(FrameType::Pong);
                            pong.ts_ms = frame.ts_ms;
                            let _ = oob_queue.push(pong);
                        }
                        FrameType::Pong => {}
                        FrameType::Goaway => {
                            goaway_retry_ms = if frame.retry_after_ms > 0 {
                                u64::try_from(frame.retry_after_ms).unwrap_or(0).min(60_000)
                            } else {
                                0
                            };
                            if !draining {
                                self.set_state(RelayLinkState::Draining);
                                draining = true;
                                drain_deadline = Some(tokio::time::Instant::now() + drain_grace);
                            }
                        }
                        FrameType::Window => {
                            if let Some(st) = streams.get(&frame.stream_id) {
                                let mut win = st.send_window.lock().await;
                                win.grant(frame.credit_bytes as usize);
                                drop(win);
                                st.window_notify.notify_waiters();
                            } else if let Some(op) = op_outbound.get(&frame.stream_id) {
                                let mut win = op.window.lock().await;
                                win.grant(frame.credit_bytes as usize);
                                drop(win);
                                op.notify.notify_waiters();
                            }
                        }
                        FrameType::Res => {
                            if let Some(op) = op_outbound.get_mut(&frame.stream_id) {
                                if !op.seq_tracker.accept(frame.stream_id, frame.seq) {
                                    if let Some(mut finished) = op_outbound.remove(&frame.stream_id) {
                                        finished.resp.ok = false;
                                        finished.resp.error_code = "EPL-PROTOCOL-VIOLATION".to_owned();
                                        if let Some(tx) = finished.reply_tx.take() {
                                            let _ = tx.send(finished.resp);
                                        }
                                    }
                                    continue;
                                }
                                if frame.http_status != 0 {
                                    op.resp.http_status = frame.http_status;
                                }
                                if let Some(ref mt) = frame.meta {
                                    op.resp.meta = Some(mt.clone());
                                    if let Some(code) = mt.get("error_code").and_then(|v| v.as_str()) {
                                        op.resp.error_code = code.to_owned();
                                    }
                                }
                                if !frame.payload_b64.is_empty() {
                                    match b64std_decode(&frame.payload_b64) {
                                        Ok(raw) => {
                                            if raw.len() > MAX_RESPONSE_TOTAL_BYTES
                                                || op.resp.body.len()
                                                    > MAX_RESPONSE_TOTAL_BYTES - raw.len()
                                            {
                                                if let Some(mut finished) =
                                                    op_outbound.remove(&frame.stream_id)
                                                {
                                                    finished.resp.ok = false;
                                                    finished.resp.error_code =
                                                        "EPL-PAYLOAD-TOO-LARGE".to_owned();
                                                    if let Some(tx) = finished.reply_tx.take() {
                                                        let _ = tx.send(finished.resp);
                                                    }
                                                }
                                                let mut cancel = Frame::new(FrameType::Cancel);
                                                cancel.stream_id = frame.stream_id;
                                                cancel.reason = "response_too_large".to_owned();
                                                let _ = oob_queue.push(cancel);
                                                continue;
                                            }
                                            op.resp.body.extend_from_slice(&raw);
                                        }
                                        Err(_) => {
                                            if let Some(mut finished) =
                                                op_outbound.remove(&frame.stream_id)
                                            {
                                                finished.resp.ok = false;
                                                finished.resp.error_code =
                                                    "EPL-MALFORMED-INPUT".to_owned();
                                                if let Some(tx) = finished.reply_tx.take() {
                                                    let _ = tx.send(finished.resp);
                                                }
                                            }
                                            continue;
                                        }
                                    }
                                }
                                if frame.eof {
                                    if let Some(mut finished) = op_outbound.remove(&frame.stream_id) {
                                        finished.resp.ok = (200..300).contains(&finished.resp.http_status)
                                            && finished.resp.error_code.is_empty();
                                        if let Some(tx) = finished.reply_tx.take() {
                                            let _ = tx.send(finished.resp);
                                        }
                                    }
                                }
                            }
                        }
                        FrameType::Cancel => {
                            let sid = frame.stream_id;
                            let reason = frame.reason.clone();
                            if let Some(mut op) = op_outbound.remove(&sid) {
                                op.resp.ok = false;
                                op.resp.error_code = "EPL-STREAM-CANCELLED".to_owned();
                                if let Some(tx) = op.reply_tx.take() {
                                    let _ = tx.send(op.resp);
                                }
                                let mut ack = Frame::new(FrameType::CancelAck);
                                ack.stream_id = sid;
                                ack.cancel_state = "cancelled".to_owned();
                                let _ = oob_queue.push(ack);
                                continue;
                            }
                            let had_stream = remove_active_stream(&mut streams, &mut active_channel_counts, sid).is_some();
                            seq_tracker.erase(sid);
                            if had_stream {
                                if let Ok(sem_permit) = ctrl_sem.clone().try_acquire_owned() {
                                    // Isolate cancel_stream().await off the main select! loop so a slow hook never stalls heartbeats!
                                    let disp = self.dispatcher.clone();
                                    let ctx_tx = ctrl_tx.clone();
                                    ctrl_tasks.spawn(async move {
                                        let _permit = sem_permit;
                                        let mut ack = disp.cancel_stream(sid, &reason).await;
                                        ack.frame_type = FrameType::CancelAck;
                                        ack.stream_id = sid;
                                        let _ = ctx_tx.send(ack).await;
                                    });
                                } else {
                                    let mut ack = Frame::new(FrameType::CancelAck);
                                    ack.stream_id = sid;
                                    ack.cancel_state = "in_flight_rfc".to_owned();
                                    let _ = oob_queue.push(ack);
                                }
                            } else {
                                let mut ack = Frame::new(FrameType::CancelAck);
                                ack.stream_id = sid;
                                ack.cancel_state = "already_done".to_owned();
                                let _ = oob_queue.push(ack);
                            }
                        }
                        FrameType::TrustUpdate => {
                            if trust_update_queue.len() >= MAX_PENDING_TRUST_UPDATES {
                                let op_sid = next_op_stream_id;
                                next_op_stream_id = next_op_stream_id.saturating_add(2);
                                let mut er = make_error_res(op_sid, 503, "EPL-INTERNAL-ERROR");
                                er.id = frame.id;
                                if let Ok(w) = FrameCodec::encode(&er) {
                                    let _ = send_sink_bounded(&mut ws_sink, Message::Text(w), write_timeout).await;
                                }
                            } else {
                                trust_update_queue.push_back(frame);
                            }
                        }
                        FrameType::Approval => {
                            let op_sid = next_op_stream_id;
                            next_op_stream_id = next_op_stream_id.saturating_add(2);
                            let Ok(sem_permit) = ctrl_sem.clone().try_acquire_owned() else {
                                let mut er = make_error_res(op_sid, 503, "EPL-INTERNAL-ERROR");
                                er.id = frame.id;
                                if let Ok(w) = FrameCodec::encode(&er) {
                                    let _ = send_sink_bounded(&mut ws_sink, Message::Text(w), write_timeout).await;
                                }
                                continue;
                            };
                            let enr_c = session_enrollment.clone();
                            let apv_c = approval_verifier.clone();
                            let cv_c = confirm_verifier.clone();
                            let frame_c = frame.clone();
                            let replay_c = self
                                .approval_ledger
                                .clone()
                                .unwrap_or_else(|| self.replay_ledger.clone());
                            let policy_c = self.trust_policy.clone();
                            let disp_c = self.dispatcher.clone();
                            let provider_c = self.cfg.approval_context_provider.clone();
                            let confirm_provider_c = self.cfg.confirm_context_provider.clone();
                            let control_handler_c = self.cfg.control_handler.clone();
                            let clock_c = self.clock.clone();
                            let pinned_bundle_c = pinned_bundle.clone();
                            let ctx_tx = ctrl_tx.clone();
                            ctrl_tasks.spawn(async move {
                                let _permit = sem_permit;
                                let typ = peek_jws_typ(&frame_c.token);
                                let mut res_frame = if let Some(ref t) = typ {
                                    if t == CONFIRM_TYP {
                                        handle_confirm_task(
                                            enr_c,
                                            cv_c,
                                            replay_c,
                                            policy_c,
                                            disp_c,
                                            confirm_provider_c,
                                            frame_c,
                                            op_sid,
                                        )
                                        .await
                                    } else if !is_reserved_control_typ(t) {
                                        handle_signed_control_task(
                                            enr_c,
                                            pinned_bundle_c,
                                            replay_c,
                                            control_handler_c,
                                            clock_c,
                                            frame_c,
                                            op_sid,
                                        )
                                        .await
                                    } else {
                                        handle_approval_task(
                                            enr_c, apv_c, replay_c, policy_c, disp_c, provider_c,
                                            frame_c, op_sid,
                                        )
                                        .await
                                    }
                                } else {
                                    handle_approval_task(
                                        enr_c, apv_c, replay_c, policy_c, disp_c, provider_c,
                                        frame_c, op_sid,
                                    )
                                    .await
                                };
                                res_frame.stream_id = op_sid;
                                res_frame.id = frame.id;
                                res_frame.eof = true;
                                let _ = ctx_tx.send(res_frame).await;
                            });
                        }
                        FrameType::Req => {
                            // Check duplicate stream_id FIRST before drain/capacity checks!
                            if streams.contains_key(&frame.stream_id) {
                                break Err(LinkError::new(
                                    ErrorCode::ProtocolViolation,
                                    "duplicate active req stream_id",
                                ));
                            }
                            if draining {
                                let err_w = FrameCodec::encode(&make_error_res(
                                    frame.stream_id,
                                    503,
                                    "EPL-LINK-DRAINING",
                                ))?;
                                let _ = send_sink_bounded(&mut ws_sink, Message::Text(err_w), write_timeout).await;
                                continue;
                            }
                            if streams.len() >= self.cfg.max_active_streams {
                                let err_w = FrameCodec::encode(&make_error_res(
                                    frame.stream_id,
                                    503,
                                    "EPL-QUACK-CAP-EXCEEDED",
                                ))?;
                                let _ = send_sink_bounded(&mut ws_sink, Message::Text(err_w), write_timeout).await;
                                continue;
                            }
                            let ch_limit = self
                                .cfg
                                .max_concurrent_per_channel
                                .get(&frame.channel)
                                .copied()
                                .or_else(|| {
                                    (frame.channel == "quack")
                                        .then_some(self.cfg.max_concurrent_quack)
                                });
                            if let Some(limit) = ch_limit {
                                let cur = active_channel_counts.get(&frame.channel).copied().unwrap_or(0);
                                if cur >= limit {
                                    let err_w = FrameCodec::encode(&make_error_res(
                                        frame.stream_id,
                                        503,
                                        "EPL-QUACK-CAP-EXCEEDED",
                                    ))?;
                                    let _ = send_sink_bounded(&mut ws_sink, Message::Text(err_w), write_timeout).await;
                                    continue;
                                }
                            }
                            if !seq_tracker.accept(frame.stream_id, frame.seq) {
                                break Err(LinkError::new(
                                    ErrorCode::ProtocolViolation,
                                    "req sequence violation",
                                ));
                            }
                            let mut body = Vec::new();
                            if !frame.payload_b64.is_empty() {
                                body = match b64std_decode(&frame.payload_b64) {
                                    Ok(b) => b,
                                    Err(_) => {
                                        let err_w = FrameCodec::encode(&make_error_res(
                                            frame.stream_id,
                                            400,
                                            "EPL-MALFORMED-INPUT",
                                        ))?;
                                        let _ = send_sink_bounded(&mut ws_sink, Message::Text(err_w), write_timeout).await;
                                        seq_tracker.erase(frame.stream_id);
                                        continue;
                                    }
                                };
                            }
                            let cur_buf = total_buffered_bytes.load(Ordering::Acquire);
                            if body.len() > MAX_REQUEST_TOTAL_BYTES
                                || cur_buf.saturating_add(body.len()) > self.cfg.max_total_buffered_bytes
                            {
                                let err_w = FrameCodec::encode(&make_error_res(
                                    frame.stream_id,
                                    413,
                                    "EPL-PAYLOAD-TOO-LARGE",
                                ))?;
                                let _ = send_sink_bounded(&mut ws_sink, Message::Text(err_w), write_timeout).await;
                                seq_tracker.erase(frame.stream_id);
                                continue;
                            }
                            let buffer_permit = BufferPermit::new(total_buffered_bytes.clone(), body.len());
                            let win_init = if frame.credit_bytes > 0 {
                                (frame.credit_bytes as usize).min(DEFAULT_MAX_WINDOW_BYTES)
                            } else {
                                self.cfg.initial_window_bytes
                            };
                            let sid = frame.stream_id;
                            let is_eof = frame.eof;
                            let body_len = body.len();
                            let cancelled = Arc::new(AtomicBool::new(false));
                            let send_window = Arc::new(tokio::sync::Mutex::new(StreamFlowWindow::new(
                                win_init,
                                DEFAULT_MAX_WINDOW_BYTES,
                            )));
                            let recv_window = StreamFlowWindow::new(
                                DEFAULT_INITIAL_WINDOW_BYTES,
                                DEFAULT_MAX_WINDOW_BYTES,
                            );
                            let window_notify = Arc::new(Notify::new());
                            let channel_cap_tracked = if ch_limit.is_some() {
                                *active_channel_counts.entry(frame.channel.clone()).or_insert(0) += 1;
                                true
                            } else {
                                false
                            };
                            let stream_gen = next_stream_gen;
                            next_stream_gen = next_stream_gen.wrapping_add(1).max(1);
                            streams.insert(
                                sid,
                                ActiveStream {
                                    stream_gen,
                                    phase: StreamPhase::Receiving,
                                    req_frame: frame,
                                    body_accum: body,
                                    buffer_permit,
                                    recv_window,
                                    cancelled,
                                    send_window,
                                    window_notify,
                                    task: None,
                                    out_seq: 0,
                                    out_seq_exhausted: false,
                                    headers_sent: false,
                                    terminal_sent: false,
                                    completed_cleanly: false,
                                    bytes_sent: 0,
                                    channel_cap_tracked,
                                },
                            );
                            if is_eof {
                                if let Some(st) = streams.get_mut(&sid) {
                                    st.phase = StreamPhase::Dispatched;
                                    let body_taken = std::mem::take(&mut st.body_accum);
                                    let permit = st.buffer_permit.take();
                                    let req_copy = st.req_frame.clone();
                                    let cancel_flag = st.cancelled.clone();
                                    let credit = StreamCreditHandle::new(
                                        st.send_window.clone(),
                                        st.window_notify.clone(),
                                        cancel_flag.clone(),
                                    );
                                    let task = self.spawn_dispatch(
                                        session_enrollment.clone(),
                                        assertion_verifier.clone(),
                                        req_copy,
                                        st.stream_gen,
                                        body_taken,
                                        permit,
                                        out_tx.clone(),
                                        data_permits.clone(),
                                        cancel_flag,
                                        credit,
                                    );
                                    st.task = Some(task);
                                }
                            } else if body_len > 0 {
                                if let Some(st) = streams.get_mut(&sid) {
                                    let _ = st.recv_window.consume(body_len);
                                    st.recv_window.grant(body_len);
                                }
                                let mut wf = Frame::new(FrameType::Window);
                                wf.stream_id = sid;
                                wf.credit_bytes = body_len as u32;
                                if let Ok(w) = FrameCodec::encode(&wf) {
                                    if let Err(e) = send_sink_bounded(&mut ws_sink, Message::Text(w), write_timeout).await {
                                        break Err(e);
                                    }
                                }
                            }
                        }
                        FrameType::Chunk => {
                            let sid = frame.stream_id;
                            if let Some(op) = op_outbound.get_mut(&sid) {
                                if !op.seq_tracker.accept(sid, frame.seq) {
                                    if let Some(mut finished) = op_outbound.remove(&sid) {
                                        finished.resp.ok = false;
                                        finished.resp.error_code = "EPL-PROTOCOL-VIOLATION".to_owned();
                                        if let Some(tx) = finished.reply_tx.take() {
                                            let _ = tx.send(finished.resp);
                                        }
                                    }
                                    continue;
                                }
                                match b64std_decode(&frame.payload_b64) {
                                    Ok(raw) => {
                                        if raw.len() > MAX_RESPONSE_TOTAL_BYTES
                                            || op.resp.body.len()
                                                > MAX_RESPONSE_TOTAL_BYTES - raw.len()
                                        {
                                            if let Some(mut finished) = op_outbound.remove(&sid) {
                                                finished.resp.ok = false;
                                                finished.resp.error_code =
                                                    "EPL-PAYLOAD-TOO-LARGE".to_owned();
                                                if let Some(tx) = finished.reply_tx.take() {
                                                    let _ = tx.send(finished.resp);
                                                }
                                            }
                                            let mut cancel = Frame::new(FrameType::Cancel);
                                            cancel.stream_id = sid;
                                            cancel.reason = "response_too_large".to_owned();
                                            let _ = oob_queue.push(cancel);
                                            continue;
                                        }
                                        op.resp.body.extend_from_slice(&raw);
                                    }
                                    Err(_) => {
                                        if let Some(mut finished) = op_outbound.remove(&sid) {
                                            finished.resp.ok = false;
                                            finished.resp.error_code = "EPL-MALFORMED-INPUT".to_owned();
                                            if let Some(tx) = finished.reply_tx.take() {
                                                let _ = tx.send(finished.resp);
                                            }
                                        }
                                        continue;
                                    }
                                }
                                if let Some(ref mt) = frame.meta {
                                    op.resp.meta = Some(mt.clone());
                                    if let Some(code) = mt.get("error_code").and_then(|v| v.as_str()) {
                                        op.resp.error_code = code.to_owned();
                                    }
                                }
                                if frame.eof {
                                    if let Some(mut finished) = op_outbound.remove(&sid) {
                                        finished.resp.ok = (200..300).contains(&finished.resp.http_status)
                                            && finished.resp.error_code.is_empty();
                                        if let Some(tx) = finished.reply_tx.take() {
                                            let _ = tx.send(finished.resp);
                                        }
                                    }
                                }
                                continue;
                            }
                            // Reject unopened stream chunks BEFORE touching StreamSequenceTracker!
                            let Some(st_phase) = streams.get(&sid).map(|s| s.phase) else {
                                continue;
                            };
                            // Reject post-EOF chunks arriving on an already-dispatched stream!
                            if st_phase != StreamPhase::Receiving {
                                break Err(LinkError::new(
                                    ErrorCode::ProtocolViolation,
                                    "received chunk after request EOF",
                                ));
                            }
                            if !seq_tracker.accept(sid, frame.seq) {
                                break Err(LinkError::new(
                                    ErrorCode::ProtocolViolation,
                                    "chunk sequence violation",
                                ));
                            }
                            let chunk_bytes = match b64std_decode(&frame.payload_b64) {
                                Ok(b) => b,
                                Err(_) => {
                                    remove_active_stream(&mut streams, &mut active_channel_counts, sid);
                                    seq_tracker.erase(sid);
                                    let err_w = FrameCodec::encode(&make_error_res(
                                        sid,
                                        400,
                                        "EPL-MALFORMED-INPUT",
                                    ))?;
                                    let _ = send_sink_bounded(&mut ws_sink, Message::Text(err_w), write_timeout).await;
                                    continue;
                                }
                            };
                            let cur_buf = total_buffered_bytes.load(Ordering::Acquire);
                            let Some(st) = streams.get_mut(&sid) else {
                                continue;
                            };
                            if st.body_accum.len().saturating_add(chunk_bytes.len()) > MAX_REQUEST_TOTAL_BYTES
                                || cur_buf.saturating_add(chunk_bytes.len()) > self.cfg.max_total_buffered_bytes
                            {
                                remove_active_stream(&mut streams, &mut active_channel_counts, sid);
                                seq_tracker.erase(sid);
                                let err_w = FrameCodec::encode(&make_error_res(
                                    sid,
                                    413,
                                    "EPL-PAYLOAD-TOO-LARGE",
                                ))?;
                                let _ = send_sink_bounded(&mut ws_sink, Message::Text(err_w), write_timeout).await;
                                continue;
                            }
                            let chunk_len = chunk_bytes.len();
                            st.buffer_permit.grow(chunk_len);
                            st.body_accum.extend_from_slice(&chunk_bytes);
                            if frame.eof {
                                st.phase = StreamPhase::Dispatched;
                                let body_taken = std::mem::take(&mut st.body_accum);
                                let permit = st.buffer_permit.take();
                                let req_copy = st.req_frame.clone();
                                let cancel_flag = st.cancelled.clone();
                                let credit = StreamCreditHandle::new(
                                    st.send_window.clone(),
                                    st.window_notify.clone(),
                                    cancel_flag.clone(),
                                );
                                let task = self.spawn_dispatch(
                                    session_enrollment.clone(),
                                    assertion_verifier.clone(),
                                    req_copy,
                                    st.stream_gen,
                                    body_taken,
                                    permit,
                                    out_tx.clone(),
                                    data_permits.clone(),
                                    cancel_flag,
                                    credit,
                                );
                                st.task = Some(task);
                            } else if chunk_len > 0 {
                                let _ = st.recv_window.consume(chunk_len);
                                st.recv_window.grant(chunk_len);
                                let mut wf = Frame::new(FrameType::Window);
                                wf.stream_id = sid;
                                wf.credit_bytes = chunk_len as u32;
                                if let Ok(w) = FrameCodec::encode(&wf) {
                                    if let Err(e) = send_sink_bounded(&mut ws_sink, Message::Text(w), write_timeout).await {
                                        break Err(e);
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
                        DataEvent::Outbound(Some(out_item)) => {
                    let (frame_opt, worker_done_opt) = match out_item {
                        OutboundItem::Frame(f, permit) => (Some((f, 0u64, permit)), None),
                        OutboundItem::FrameWithGen(f, g, permit) => (Some((f, g, permit)), None),
                        OutboundItem::WorkerDone(sid) => (None, Some((sid, 0u64))),
                        OutboundItem::WorkerDoneWithGen(sid, g) => (None, Some((sid, g))),
                    };
                    if let Some((out_frame, item_gen, _data_permit)) = frame_opt {
                            let mut to_send = *out_frame;
                            let stream_id = to_send.stream_id;
                            let is_stream_data = matches!(
                                to_send.frame_type,
                                FrameType::Chunk | FrameType::Res | FrameType::Event
                            );
                            if is_stream_data && stream_id != 0 && !stream_id.is_multiple_of(2) {
                                let Some(st) = streams.get_mut(&stream_id) else {
                                    // Stream was cancelled or already terminated — drop stale frame!
                                    continue;
                                };
                                if item_gen != 0 && st.stream_gen != item_gen {
                                    // Stale frame from a previous stream generation on the same ID!
                                    continue;
                                }
                                if st.terminal_sent || st.out_seq_exhausted {
                                    continue;
                                }
                                let charged_bytes = match to_send.frame_type {
                                    FrameType::Res | FrameType::Chunk => {
                                        if to_send.payload_b64.is_empty() {
                                            0
                                        } else if let Ok(raw) = b64std_decode(&to_send.payload_b64) {
                                            raw.len()
                                        } else {
                                            0
                                        }
                                    }
                                    FrameType::Event => {
                                        let data_len = if to_send.payload_b64.is_empty() {
                                            0
                                        } else if let Ok(raw) = b64std_decode(&to_send.payload_b64) {
                                            raw.len()
                                        } else {
                                            0
                                        };
                                        to_send.event_kind.len().saturating_add(data_len)
                                    }
                                    _ => 0,
                                };
                                if charged_bytes > 0 {
                                    if charged_bytes > effective_resp_cap
                                        || st.bytes_sent > effective_resp_cap - charged_bytes
                                    {
                                        st.terminal_sent = true;
                                        st.cancelled.store(true, Ordering::Release);
                                        let mut term = if st.headers_sent {
                                            let mut ch = Frame::new(FrameType::Chunk);
                                            ch.stream_id = stream_id;
                                            ch.eof = true;
                                            ch.meta = Some(serde_json::json!({
                                                "error_code": "EPL-RESPONSE-TOO-LARGE"
                                            }));
                                            ch
                                        } else {
                                            make_error_res(
                                                stream_id,
                                                413,
                                                "EPL-RESPONSE-TOO-LARGE",
                                            )
                                        };
                                        term.seq = st.out_seq;
                                        remove_active_stream(
                                            &mut streams,
                                            &mut active_channel_counts,
                                            stream_id,
                                        );
                                        seq_tracker.erase(stream_id);
                                        if let Ok(sem_permit) = ctrl_sem.clone().try_acquire_owned() {
                                            let disp = self.dispatcher.clone();
                                            ctrl_tasks.spawn(async move {
                                                let _permit = sem_permit;
                                                let _ = disp
                                                    .cancel_stream(stream_id, "response_too_large")
                                                    .await;
                                            });
                                        }
                                        if let Ok(w) = FrameCodec::encode(&term) {
                                            if let Err(e) = send_sink_bounded(
                                                &mut ws_sink,
                                                Message::Text(w),
                                                write_timeout,
                                            )
                                            .await
                                            {
                                                break Err(e);
                                            }
                                        }
                                        continue;
                                    }
                                    st.bytes_sent += charged_bytes;
                                }
                                // Convert post-headers Res (e.g. mid-stream error) to Chunk so C++ gateway marks ok=false.
                                if to_send.frame_type == FrameType::Res && st.headers_sent {
                                    to_send.frame_type = FrameType::Chunk;
                                    to_send.http_status = 0;
                                }
                                if to_send.frame_type == FrameType::Res {
                                    st.headers_sent = true;
                                }
                                to_send.seq = st.out_seq;
                                match st.out_seq.checked_add(1) {
                                    Some(next) => st.out_seq = next,
                                    None => {
                                        st.out_seq_exhausted = true;
                                        break Err(LinkError::new(
                                            ErrorCode::ProtocolViolation,
                                            "outbound stream sequence exhausted",
                                        ));
                                    }
                                }
                                if to_send.eof && matches!(to_send.frame_type, FrameType::Chunk | FrameType::Res) {
                                    st.terminal_sent = true;
                                }
                            }
                            let is_terminal = to_send.eof
                                && matches!(to_send.frame_type, FrameType::Chunk | FrameType::Res)
                                && stream_id != 0
                                && !stream_id.is_multiple_of(2);
                            let wire = match FrameCodec::encode(&to_send) {
                                Ok(w) => w,
                                Err(e) => break Err(e),
                            };
                            if let Err(e) = send_sink_bounded(&mut ws_sink, Message::Text(wire), write_timeout).await {
                                break Err(e);
                            }
                            if is_terminal {
                                if let Some(mut st) = remove_active_stream(&mut streams, &mut active_channel_counts, stream_id) {
                                    // Detach healthy worker without marking cancelled or aborting post-EOF cleanup!
                                    st.completed_cleanly = true;
                                    let _ = st.task.take();
                                }
                                seq_tracker.erase(stream_id);
                            }
                    } else if let Some((done_sid, done_gen)) = worker_done_opt {
                            let gen_matches = streams
                                .get(&done_sid)
                                .is_some_and(|st| done_gen == 0 || st.stream_gen == done_gen);
                            if !gen_matches {
                                continue;
                            }
                            // Unified FIFO channel guarantees every Frame sent by done_sid was
                            // already popped and written above.
                            if let Some(mut st) = remove_active_stream(&mut streams, &mut active_channel_counts, done_sid) {
                                st.completed_cleanly = true;
                                let _ = st.task.take();
                                if !st.terminal_sent {
                                    let mut term = if st.headers_sent {
                                        let mut ch = Frame::new(FrameType::Chunk);
                                        ch.stream_id = done_sid;
                                        ch.eof = true;
                                        ch.meta = Some(serde_json::json!({ "error_code": "EPL-INTERNAL-ERROR" }));
                                        ch
                                    } else {
                                        make_error_res(done_sid, 500, "EPL-INTERNAL-ERROR")
                                    };
                                    term.seq = st.out_seq;
                                    if let Ok(w) = FrameCodec::encode(&term) {
                                        let _ = send_sink_bounded(&mut ws_sink, Message::Text(w), write_timeout).await;
                                    }
                                }
                                seq_tracker.erase(done_sid);
                            }
                    }
                        }
                        DataEvent::Outbound(None) => {}
                    }
                }
            }
        };

        // Give in-flight control tasks (e.g., approval/cancel acks) a short bounded drain
        // window before aborting so already-reserved side effects can reply on teardown.
        if !ctrl_tasks.is_empty() || !ctrl_rx.is_empty() {
            let drain_end = tokio::time::Instant::now() + Duration::from_millis(250);
            loop {
                while let Ok(ctrl_res) = ctrl_rx.try_recv() {
                    if let Ok(wire) = FrameCodec::encode(&ctrl_res) {
                        let _ = send_sink_bounded(
                            &mut ws_sink,
                            Message::Text(wire),
                            Duration::from_millis(100),
                        )
                        .await;
                    }
                }
                if ctrl_tasks.is_empty() {
                    break;
                }
                tokio::select! {
                    biased;
                    _ = tokio::time::sleep_until(drain_end) => break,
                    Some(ctrl_res) = ctrl_rx.recv() => {
                        if let Ok(wire) = FrameCodec::encode(&ctrl_res) {
                            let _ = send_sink_bounded(
                                &mut ws_sink,
                                Message::Text(wire),
                                Duration::from_millis(100),
                            )
                            .await;
                        }
                    }
                    _ = ctrl_tasks.join_next() => {}
                }
            }
            while let Ok(ctrl_res) = ctrl_rx.try_recv() {
                if let Ok(wire) = FrameCodec::encode(&ctrl_res) {
                    let _ = send_sink_bounded(
                        &mut ws_sink,
                        Message::Text(wire),
                        Duration::from_millis(100),
                    )
                    .await;
                }
            }
        }

        // Drop owned control tasks, active streams, and pending outbound streams on session exit.
        for (_, mut op) in op_outbound {
            op.resp.ok = false;
            op.resp.error_code = "EPL-LINK-OFFLINE".to_owned();
            if let Some(tx) = op.reply_tx.take() {
                let _ = tx.send(op.resp);
            }
        }
        drop(ctrl_tasks);
        drop(streams);
        if let Err(e) = close_result {
            self.emit(RelayEvent::Disconnected {
                reason: e.to_string(),
            });
        }
        Ok((true, goaway_retry_ms))
    }

    async fn handshake<S>(
        &self,
        ws: &mut WebSocketStream<S>,
        enrollment: &CloudEnrollment,
    ) -> Result<(String, i64)>
    where
        S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
    {
        let mut hello = Frame::new(FrameType::Hello);
        hello.proto = PROTO_VERSION.to_owned();
        hello.outpost_id = enrollment.outpost_id.clone();
        hello.tenant_id = enrollment.tenant_id.clone();
        hello.enrollment_gen = enrollment.enrollment_gen;
        hello.outpost_version = self.cfg.outpost_version.clone();
        hello.min_gw_proto = self.cfg.min_gw_proto;
        hello.caps = self.cfg.caps.clone();
        hello.nonce_c = rand_hex(16);

        let hello_wire = FrameCodec::encode(&hello)?;
        ws.send(Message::Text(hello_wire))
            .await
            .map_err(|e| LinkError::new(ErrorCode::WsConnectFailed, format!("send hello: {e}")))?;

        let chal_text = read_ws_text(ws).await?;
        let chal = FrameCodec::decode(&chal_text)?;
        if chal.frame_type != FrameType::Challenge || chal.nonce_g.is_empty() {
            return Err(LinkError::new(
                ErrorCode::ProtocolViolation,
                "handshake: expected challenge frame with nonce_g",
            ));
        }
        if !chal.proto.is_empty() && chal.proto != PROTO_VERSION {
            return Err(LinkError::new(
                ErrorCode::ProtocolViolation,
                "handshake: unsupported gateway protocol version",
            ));
        }

        let proof_msg = build_link_proof_message(
            &enrollment.gateway_origin,
            &enrollment.tenant_id,
            &enrollment.outpost_id,
            enrollment.enrollment_gen,
            &chal.nonce_g,
            &hello.nonce_c,
        )?;
        let sig = if let Some(ref signer) = self.cfg.device_signer {
            signer
                .sign_es256(proof_msg.as_bytes())
                .map_err(map_keychain_error)?
        } else {
            let priv_key = ec_private_from_pem(&enrollment.outpost_privkey_pem)?;
            es256_sign(&priv_key, proof_msg.as_bytes())
        };
        let mut proof = Frame::new(FrameType::Proof);
        proof.sig = b64url_encode(&sig);
        let proof_wire = FrameCodec::encode(&proof)?;
        ws.send(Message::Text(proof_wire))
            .await
            .map_err(|e| LinkError::new(ErrorCode::WsConnectFailed, format!("send proof: {e}")))?;

        let ready_text = read_ws_text(ws).await?;
        let ready = FrameCodec::decode(&ready_text)?;
        if ready.frame_type != FrameType::Ready || ready.link_session_id.is_empty() {
            return Err(LinkError::new(
                ErrorCode::ProtocolViolation,
                "handshake: expected ready frame with link_session_id",
            ));
        }
        Ok((ready.link_session_id, ready.reconnect_before_s))
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_dispatch(
        &self,
        enrollment: CloudEnrollment,
        verifier: Arc<AssertionVerifier>,
        req_frame: Frame,
        stream_gen: u64,
        body: Vec<u8>,
        buffer_permit: BufferPermit,
        out_tx: mpsc::UnboundedSender<OutboundItem>,
        data_permits: Arc<Semaphore>,
        cancelled: Arc<AtomicBool>,
        credit: StreamCreditHandle,
    ) -> JoinHandle<()> {
        let replay = self.replay_ledger.clone();
        let policy = self.trust_policy.clone();
        let dispatcher = self.dispatcher.clone();
        let expected_res = self.cfg.expected_res.clone();
        let allowed_res = self.cfg.allowed_res.clone();
        let on_event = self.cfg.on_event.clone();
        let emit_approval_event = self.cfg.emit_approval_event;
        let enforce_interactive_consent = self.cfg.enforce_interactive_consent;
        let clock = self.clock.clone();

        tokio::spawn(async move {
            // Keep the buffered-byte permit alive until the worker exits so backpressure
            // accounts for in-flight request bodies rather than freeing on dispatch return.
            let _buffer_permit = buffer_permit;
            let sid = req_frame.stream_id;
            let sender = FrameSender::new_with_gen(out_tx.clone(), data_permits, stream_gen);
            struct DoneGuard {
                sid: u64,
                stream_gen: u64,
                tx: mpsc::UnboundedSender<OutboundItem>,
            }
            impl Drop for DoneGuard {
                fn drop(&mut self) {
                    let _ = self
                        .tx
                        .send(OutboundItem::WorkerDoneWithGen(self.sid, self.stream_gen));
                }
            }
            let _done_guard = DoneGuard {
                sid,
                stream_gen,
                tx: out_tx,
            };

            if !enrollment.active
                || enrollment.outpost_id.is_empty()
                || enrollment.tenant_id.is_empty()
                || enrollment.trust_bundle.issuer.is_empty()
            {
                let _ = sender.send_error(sid, 403, "EPL-AUTH-INVALID").await;
                return;
            }

            let is_mcp = req_frame.channel == "mcp";
            let (args_sha, mcp_meta) = if is_mcp {
                match parse_strict_mcp_meta(&req_frame, &body) {
                    Ok(meta) => (meta.args_sha256.clone(), Some(meta)),
                    Err(()) => {
                        let _ = sender.send_error(sid, 400, "EPL-MALFORMED-INPUT").await;
                        return;
                    }
                }
            } else {
                match policy.compute_channel_args_sha256(&req_frame.channel, &body) {
                    Ok(s) => (s, None),
                    Err((status, code)) => {
                        let _ = sender.send_error(sid, status, &code).await;
                        return;
                    }
                }
            };

            let resolved_res = if !allowed_res.is_empty() {
                match extract_assertion_res_hint(&req_frame.assertion).filter(|cand| {
                    allowed_res
                        .iter()
                        .any(|a| !a.is_empty() && ct_equals_str(a, cand))
                }) {
                    Some(matched) => matched,
                    None => {
                        let _ = sender.send_error(sid, 403, "EPL-AUTH-WRONG-AUDIENCE").await;
                        return;
                    }
                }
            } else {
                expected_res
            };

            // Layer 2 Invariant #1: Cryptographic assertion verification
            let vctx = AssertionVerifyContext {
                expected_outpost_id: enrollment.outpost_id.clone(),
                expected_enrollment_gen: enrollment.enrollment_gen,
                expected_request_id: req_frame.id.clone(),
                expected_channel: req_frame.channel.clone(),
                expected_args_sha256: args_sha,
                expected_res: resolved_res,
            };
            let claims = match verifier.verify(&req_frame.assertion, &vctx) {
                Ok(c) => c,
                Err(e) => {
                    if e.code == ErrorCode::AuthClockSkew {
                        if let Some(cb) = on_event {
                            cb(RelayEvent::ClockSkewDetected {
                                message: e.message.clone(),
                            });
                        }
                    }
                    let status = if e.code == ErrorCode::AuthClockSkew
                        || e.code == ErrorCode::AuthExpired
                    {
                        401
                    } else {
                        403
                    };
                    let _ = sender.send_error(sid, status, e.code_str()).await;
                    return;
                }
            };

            // Layer 2 Invariant #2: Enrollment-to-bundle issuer & tenant consistency BEFORE replay!
            if !ct_equals_str(&claims.iss, &enrollment.trust_bundle.issuer) {
                let _ = sender.send_error(sid, 403, "EPL-AUTH-WRONG-ISSUER").await;
                return;
            }
            if !ct_equals_str(&claims.tid, &enrollment.tenant_id) {
                let _ = sender.send_error(sid, 403, "EPL-AUTH-WRONG-TENANT").await;
                return;
            }

            // Layer 2 Invariant #3: Atomic replay reservation (spec §5.2 retention = 120s) BEFORE policy & dispatch!
            let scope = make_enrollment_scope(&enrollment.tenant_id, &enrollment.outpost_id);
            let exp_ms = claims
                .exp
                .saturating_add(ASSERTION_SEEN_KEEP_SEC)
                .saturating_mul(1000);
            if !replay.reserve_for_scope(
                &scope,
                &claims.iss,
                enrollment.enrollment_gen,
                &claims.jti,
                exp_ms,
            ) {
                let _ = sender.send_error(sid, 403, "EPL-AUTH-REPLAY").await;
                return;
            }

            // Layer 2 -> Layer 3: Delegate narrow product authorization policy (forcing is_admin=false!)
            let mut decision = if is_mcp {
                policy.authorize_mcp(&enrollment, &claims, mcp_meta.as_ref().unwrap())
            } else {
                policy.authorize_channel(&req_frame.channel, &enrollment, &claims, &body)
            };
            decision.is_admin = false;
            if !decision.allowed {
                let code = if decision.error_code.is_empty() {
                    "EPL-AUTH-INVALID"
                } else {
                    decision.error_code.as_str()
                };
                let _ = sender.send_error(sid, 403, code).await;
                return;
            }

            let dctx = DispatchContext {
                cloud_exp_s: claims.exp,
                deadline_ms: req_frame.deadline_ms,
                cancelled: cancelled.clone(),
                verified_res: claims.res.clone(),
                credit: Some(credit),
            };
            if is_mcp {
                let consent_res = policy
                    .authorize_local_consent(&enrollment, &claims, mcp_meta.as_ref().unwrap(), &dctx)
                    .await;
                let consent = match consent_res {
                    Ok(c) => c,
                    Err(e) => {
                        let _ = sender.send_error(sid, 403, e.code_str()).await;
                        return;
                    }
                };
                let is_cancelled = cancelled.load(Ordering::Acquire);
                let resolved = resolve_consent_decision(
                    &consent,
                    enforce_interactive_consent,
                    emit_approval_event,
                    is_cancelled,
                );
                if resolved.emit_event {
                    let mut ev = Frame::new(FrameType::Event);
                    ev.stream_id = sid;
                    ev.event_kind = "approval".to_owned();
                    ev.payload_b64 = b64std_encode(resolved.reason.as_bytes());
                    ev.deadline_ms = req_frame.deadline_ms;
                    let _ = sender.send(ev).await;
                }
                if !resolved.dispatch {
                    if !is_cancelled && !resolved.error_code.is_empty() {
                        let _ = sender
                            .send_error(sid, resolved.http_status, &resolved.error_code)
                            .await;
                    }
                    return;
                }
                if cancelled.load(Ordering::Acquire) {
                    return;
                }
                if !enrollment.active {
                    let _ = sender.send_error(sid, 403, "EPL-AUTH-INVALID").await;
                    return;
                }
                if claims.exp <= clock.now_s() - ASSERTION_EXPIRY_LEEWAY_SEC {
                    let _ = sender.send_error(sid, 403, "EPL-AUTH-EXPIRED").await;
                    return;
                }
                if req_frame.deadline_ms > 0 && clock.now_ms() >= req_frame.deadline_ms {
                    let _ = sender.send_error(sid, 504, "EPL-HTTP-TRANSPORT").await;
                    return;
                }
                dispatcher
                    .dispatch_mcp(sid, decision, req_frame, body, sender, dctx)
                    .await;
            } else {
                let ch = req_frame.channel.clone();
                dispatcher
                    .dispatch_channel(&ch, sid, decision, req_frame, body, sender, dctx)
                    .await;
            }
        })
    }
}

#[allow(clippy::too_many_arguments)]
async fn handle_approval_task(
    enrollment: CloudEnrollment,
    approval_verifier: Arc<ApprovalV2Verifier>,
    ledger: Arc<dyn ReplayLedger>,
    policy: Arc<dyn NodeTrustPolicy>,
    dispatcher: Arc<dyn LoopbackDispatcher>,
    provider: Option<ApprovalContextProvider>,
    frame: Frame,
    op_stream_id: u64,
) -> Frame {
    if !enrollment.active
        || enrollment.outpost_id.is_empty()
        || enrollment.tenant_id.is_empty()
        || enrollment.trust_bundle.issuer.is_empty()
    {
        return make_error_res(op_stream_id, 403, "EPL-APPROVAL-INVALID");
    }
    let Some(provider) = provider else {
        return make_error_res(op_stream_id, 403, "EPL-APPROVAL-INVALID");
    };
    let Some(ctx) = provider(&frame) else {
        return make_error_res(op_stream_id, 403, "EPL-APPROVAL-INVALID");
    };
    // Enforce context matches pinned enrollment identity/generation!
    if ctx.expected_outpost_id != enrollment.outpost_id
        || ctx.expected_enrollment_gen != enrollment.enrollment_gen
    {
        return make_error_res(op_stream_id, 403, "EPL-APPROVAL-WRONG-AUDIENCE");
    }
    let claims = match approval_verifier.verify(&frame.token, &ctx) {
        Ok(c) => c,
        Err(e) => return make_error_res(op_stream_id, 403, e.code_str()),
    };
    if !ct_equals_str(&claims.iss, &enrollment.trust_bundle.issuer) {
        return make_error_res(op_stream_id, 403, "EPL-AUTH-WRONG-ISSUER");
    }
    if !ct_equals_str(&claims.tid, &enrollment.tenant_id) {
        return make_error_res(op_stream_id, 403, "EPL-AUTH-WRONG-TENANT");
    }
    let scope = make_enrollment_scope(&enrollment.tenant_id, &enrollment.outpost_id);
    let ns_issuer = format!("approval-v2:{}", claims.iss);
    let exp_ms = claims
        .exp
        .saturating_add(ASSERTION_EXPIRY_LEEWAY_SEC)
        .saturating_mul(1000);
    if !ledger.reserve_for_scope(
        &scope,
        &ns_issuer,
        enrollment.enrollment_gen,
        &claims.jti,
        exp_ms,
    ) {
        return make_error_res(op_stream_id, 409, "GW-R002");
    }
    if let Some(code) = policy.authorize_approval(&enrollment, &claims) {
        return make_error_res(op_stream_id, 403, &code);
    }
    dispatcher.apply_approval_v2(claims).await
}

async fn handle_signed_control_task(
    enrollment: CloudEnrollment,
    pinned_bundle: datazoo_link_core::TrustBundle,
    ledger: Arc<dyn ReplayLedger>,
    handler: Option<Arc<dyn NodeControlHandler>>,
    clock: Arc<dyn Clock>,
    frame: Frame,
    op_stream_id: u64,
) -> Frame {
    let Some(handler) = handler else {
        return make_error_res(op_stream_id, 400, "EPL-UNSUPPORTED-CONTROL");
    };
    if !enrollment.active
        || enrollment.enrollment_gen == 0
        || enrollment.outpost_id.is_empty()
        || enrollment.tenant_id.is_empty()
        || pinned_bundle.issuer.is_empty()
    {
        return make_error_res(op_stream_id, 403, "EPL-AUTH-INVALID");
    }
    let claims = match verify_signed_control_jws(
        &frame.token,
        &pinned_bundle,
        &pinned_bundle.issuer,
        &enrollment.tenant_id,
        &enrollment.outpost_id,
        enrollment.enrollment_gen,
        clock.now_s(),
    ) {
        Ok(c) => c,
        Err(e) => return make_error_res(op_stream_id, 403, e.code_str()),
    };
    let scope = make_enrollment_scope(&enrollment.tenant_id, &enrollment.outpost_id);
    let ns_issuer = format!("control:{}:{}", claims.typ, claims.iss);
    let exp_ms = claims
        .exp
        .saturating_add(CONTROL_EXPIRY_LEEWAY_SEC)
        .saturating_mul(1000);
    if !ledger.reserve_for_scope(
        &scope,
        &ns_issuer,
        enrollment.enrollment_gen,
        &claims.jti,
        exp_ms,
    ) {
        return make_error_res(op_stream_id, 409, "GW-R002");
    }
    let mut res = handler.handle_control(&enrollment, &claims, &frame).await;
    res.frame_type = FrameType::Res;
    res
}

#[allow(clippy::too_many_arguments)]
async fn handle_confirm_task(
    enrollment: CloudEnrollment,
    confirm_verifier: Arc<ConfirmVerifier>,
    ledger: Arc<dyn ReplayLedger>,
    policy: Arc<dyn NodeTrustPolicy>,
    dispatcher: Arc<dyn LoopbackDispatcher>,
    provider: Option<ConfirmContextProvider>,
    frame: Frame,
    op_stream_id: u64,
) -> Frame {
    if !enrollment.active
        || enrollment.outpost_id.is_empty()
        || enrollment.tenant_id.is_empty()
        || enrollment.trust_bundle.issuer.is_empty()
    {
        return make_error_res(op_stream_id, 403, "EPL-APPROVAL-INVALID");
    }
    let Some(provider) = provider else {
        return make_error_res(op_stream_id, 403, "EPL-APPROVAL-INVALID");
    };
    let Some(ctx) = provider(&frame) else {
        return make_error_res(op_stream_id, 403, "EPL-APPROVAL-INVALID");
    };
    if ctx.expected_node_id != enrollment.outpost_id
        || ctx.expected_enrollment_gen != enrollment.enrollment_gen
    {
        return make_error_res(op_stream_id, 403, "EPL-APPROVAL-WRONG-AUDIENCE");
    }
    let claims = match confirm_verifier.verify(&frame.token, &ctx) {
        Ok(c) => c,
        Err(e) => return make_error_res(op_stream_id, 403, e.code_str()),
    };
    if !ct_equals_str(&claims.iss, &enrollment.trust_bundle.issuer) {
        return make_error_res(op_stream_id, 403, "EPL-AUTH-WRONG-ISSUER");
    }
    if !ct_equals_str(&claims.tid, &enrollment.tenant_id) {
        return make_error_res(op_stream_id, 403, "EPL-AUTH-WRONG-TENANT");
    }
    let scope = make_enrollment_scope(&enrollment.tenant_id, &enrollment.outpost_id);
    let ns_issuer = format!("confirm:{}", claims.iss);
    let exp_ms = claims
        .exp
        .saturating_add(ASSERTION_EXPIRY_LEEWAY_SEC)
        .saturating_mul(1000);
    if !ledger.reserve_for_scope(
        &scope,
        &ns_issuer,
        enrollment.enrollment_gen,
        &claims.jti,
        exp_ms,
    ) {
        return make_error_res(op_stream_id, 409, "GW-R002");
    }
    if let Some(code) = policy.authorize_confirm(&enrollment, &claims) {
        return make_error_res(op_stream_id, 403, &code);
    }
    dispatcher.apply_confirm(claims).await
}

/// Extracts the unverified `res` claim hint from a compact JWS payload using strict
/// duplicate-key-rejecting JSON parsing. Only used to pick a candidate from an explicit
/// `RelayLinkConfig::allowed_res` allowlist before full cryptographic verification via
/// `AssertionVerifier::verify()`.
fn extract_assertion_res_hint(token: &str) -> Option<String> {
    let mut parts = token.split('.');
    let _hdr = parts.next()?;
    let payload_b64 = parts.next()?;
    let _sig = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    let raw = datazoo_link_core::b64url_decode(payload_b64).ok()?;
    let parsed = parse_strict_json(&raw).ok()?;
    let JsonValue::Object(obj) = parsed else {
        return None;
    };
    obj.get("res")
        .and_then(JsonValue::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// Strict MCP metadata parser matching C++ `parse_strict_mcp_meta()` (`relay_link_client.cpp:84-142`).
fn parse_strict_mcp_meta(req_frame: &Frame, body: &[u8]) -> std::result::Result<McpCallMeta, ()> {
    if body.is_empty() {
        if req_frame.method == "GET" || req_frame.method == "DELETE" {
            let args_sha256 = compute_mcp_args_sha256(
                &req_frame.method,
                &req_frame.path,
                &JsonValue::Object(BTreeMap::new()),
            )
            .map_err(|_| ())?;
            return Ok(McpCallMeta {
                method: "ping".to_owned(),
                tool_name: String::new(),
                resource_uri: None,
                args_sha256,
            });
        }
        return Err(());
    }
    if !req_frame.method.is_empty() && req_frame.method != "POST" {
        return Err(());
    }
    let parsed = parse_strict_json(body).map_err(|_| ())?;
    let JsonValue::Object(obj) = parsed else {
        return Err(());
    };
    let method = match obj.get("method").and_then(JsonValue::as_str) {
        Some(m) if !m.is_empty() => m.to_owned(),
        _ => return Err(()),
    };
    let params_val = match obj.get("params") {
        None => JsonValue::Object(BTreeMap::new()),
        Some(v @ JsonValue::Object(_)) => v.clone(),
        Some(_) => return Err(()),
    };
    let mut tool_name = String::new();
    let mut resource_uri = None;
    let name_or_uri = match method.as_str() {
        "tools/call" => {
            let name = match params_val.get("name").and_then(JsonValue::as_str) {
                Some(n) if !n.is_empty() => n.to_owned(),
                _ => return Err(()),
            };
            tool_name = name.clone();
            name
        }
        "resources/read" => {
            let uri = match params_val.get("uri").and_then(JsonValue::as_str) {
                Some(u) if !u.is_empty() => u.to_owned(),
                _ => return Err(()),
            };
            resource_uri = Some(uri.clone());
            uri
        }
        _ => String::new(),
    };
    let args_sha256 = compute_mcp_args_sha256(&method, &name_or_uri, &params_val).map_err(|_| ())?;
    Ok(McpCallMeta {
        method,
        tool_name,
        resource_uri,
        args_sha256,
    })
}

async fn send_text_bounded<S>(
    ws: &mut WebSocketStream<S>,
    text: String,
    timeout: Duration,
) -> Result<()>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    tokio::time::timeout(timeout, ws.send(Message::Text(text)))
        .await
        .map_err(|_| LinkError::new(ErrorCode::WsClosed, "WS write timed out"))?
        .map_err(|e| LinkError::new(ErrorCode::WsClosed, format!("WS send: {e}")))
}

async fn send_sink_bounded<S>(
    sink: &mut futures_util::stream::SplitSink<WebSocketStream<S>, Message>,
    msg: Message,
    timeout: Duration,
) -> Result<()>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    tokio::time::timeout(timeout, sink.send(msg))
        .await
        .map_err(|_| LinkError::new(ErrorCode::WsClosed, "WS write timed out"))?
        .map_err(|e| LinkError::new(ErrorCode::WsClosed, format!("WS send: {e}")))
}

async fn read_ws_text<S>(ws: &mut WebSocketStream<S>) -> Result<String>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    match ws.next().await {
        Some(Ok(Message::Text(t))) => Ok(t),
        Some(Ok(Message::Close(_))) => Err(LinkError::new(
            ErrorCode::WsClosed,
            "WS closed during handshake",
        )),
        Some(Ok(_)) => Err(LinkError::new(
            ErrorCode::ProtocolViolation,
            "expected text frame during handshake",
        )),
        Some(Err(e)) => Err(LinkError::new(
            ErrorCode::WsConnectFailed,
            format!("WS handshake read: {e}"),
        )),
        None => Err(LinkError::new(
            ErrorCode::WsClosed,
            "WS EOF during handshake",
        )),
    }
}

fn remove_active_stream(
    streams: &mut BTreeMap<u64, ActiveStream>,
    active_channel_counts: &mut BTreeMap<String, usize>,
    stream_id: u64,
) -> Option<ActiveStream> {
    let st = streams.remove(&stream_id)?;
    if st.channel_cap_tracked {
        if let Some(cnt) = active_channel_counts.get_mut(&st.req_frame.channel) {
            if *cnt <= 1 {
                active_channel_counts.remove(&st.req_frame.channel);
            } else {
                *cnt -= 1;
            }
        }
    }
    Some(st)
}

fn make_error_res(stream_id: u64, status: u16, code: &str) -> Frame {
    let mut res = Frame::new(FrameType::Res);
    res.stream_id = stream_id;
    res.http_status = status;
    res.eof = true;
    res.meta = Some(if code.starts_with("GW-") {
        serde_json::json!({ "gw_code": code })
    } else {
        serde_json::json!({ "error_code": code })
    });
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_jws(payload: &[u8]) -> String {
        format!(
            "{}.{}.{}",
            b64url_encode(br#"{"alg":"ES256"}"#),
            b64url_encode(payload),
            b64url_encode(&[0u8; 64])
        )
    }

    #[test]
    fn extract_assertion_res_hint_uses_strict_json_and_rejects_bad_inputs() {
        assert_eq!(
            extract_assertion_res_hint(&fake_jws(br#"{"res":"team-ops"}"#)).as_deref(),
            Some("team-ops")
        );
        assert_eq!(extract_assertion_res_hint(&fake_jws(br#"{"res":""}"#)), None);
        assert_eq!(extract_assertion_res_hint(&fake_jws(br#"{}"#)), None);
        assert_eq!(
            extract_assertion_res_hint(&fake_jws(br#"{"res":123}"#)),
            None
        );
        // Duplicate "res" key MUST be rejected (strict JSON parser).
        assert_eq!(
            extract_assertion_res_hint(&fake_jws(br#"{"res":"evil","res":"personal"}"#)),
            None
        );
        assert_eq!(extract_assertion_res_hint("a.b"), None);
        assert_eq!(extract_assertion_res_hint("a.b.c.d"), None);
    }

    #[test]
    fn parse_strict_mcp_meta_handles_delete_get_post_and_rejects_invalid_combinations() {
        let make_frame = |method: &str, path: &str| {
            let mut f = Frame::new(FrameType::Req);
            f.channel = "mcp".to_owned();
            f.method = method.to_owned();
            f.path = path.to_owned();
            f
        };

        let del_path = "/w/personal/mcp";
        let expected_del_sha =
            compute_mcp_args_sha256("DELETE", del_path, &JsonValue::Object(BTreeMap::new()))
                .unwrap();
        let expected_get_sha =
            compute_mcp_args_sha256("GET", del_path, &JsonValue::Object(BTreeMap::new())).unwrap();
        assert_ne!(expected_del_sha, expected_get_sha);

        // Empty-body DELETE -> accepted with ping meta and DELETE-bound args_sha256.
        let del_meta = parse_strict_mcp_meta(&make_frame("DELETE", del_path), b"").unwrap();
        assert_eq!(del_meta.method, "ping");
        assert!(del_meta.tool_name.is_empty());
        assert_eq!(del_meta.resource_uri, None);
        assert_eq!(del_meta.args_sha256, expected_del_sha);

        // Empty-body GET -> accepted with GET-bound args_sha256.
        let get_meta = parse_strict_mcp_meta(&make_frame("GET", del_path), b"").unwrap();
        assert_eq!(get_meta.method, "ping");
        assert_eq!(get_meta.args_sha256, expected_get_sha);

        // Empty-body POST, PUT, empty method, and lowercase "delete" -> rejected.
        for bad_method in ["POST", "PUT", "PATCH", "", "delete", "get"] {
            assert!(
                parse_strict_mcp_meta(&make_frame(bad_method, del_path), b"").is_err(),
                "empty-body method {bad_method:?} must be rejected"
            );
        }

        let rpc_body = br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"core.ping","arguments":{}}}"#;

        // Non-empty DELETE / GET / PUT -> rejected even with valid JSON-RPC body.
        for bad_nonempty in ["DELETE", "GET", "PUT", "delete"] {
            assert!(
                parse_strict_mcp_meta(&make_frame(bad_nonempty, del_path), rpc_body).is_err(),
                "non-empty method {bad_nonempty:?} must be rejected"
            );
        }
        assert!(parse_strict_mcp_meta(&make_frame("DELETE", del_path), b"{}").is_err());

        // Non-empty POST and legacy empty method -> accepted.
        let post_meta = parse_strict_mcp_meta(&make_frame("POST", del_path), rpc_body).unwrap();
        assert_eq!(post_meta.method, "tools/call");
        assert_eq!(post_meta.tool_name, "core.ping");

        let legacy_meta = parse_strict_mcp_meta(&make_frame("", del_path), rpc_body).unwrap();
        assert_eq!(legacy_meta.args_sha256, post_meta.args_sha256);
    }
}
