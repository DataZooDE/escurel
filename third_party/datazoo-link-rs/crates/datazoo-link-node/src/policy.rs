use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use async_trait::async_trait;
use datazoo_link_core::{
    ApprovalV2Claims, AssertionClaims, ConfirmClaims, Frame, FrameType, StreamFlowWindow,
};
use tokio::sync::{mpsc, Mutex, Notify, OwnedSemaphorePermit, Semaphore};

use crate::enrollment::CloudEnrollment;

/// Unified FIFO outbound item ensuring `WorkerDone` shares exact ordering with `Frame`
/// while holding a `data_permits` token inside each `Frame` so data frames stay strictly
/// bounded and `WorkerDone` can never be dropped.
#[derive(Debug)]
pub enum OutboundItem {
    Frame(Box<Frame>, OwnedSemaphorePermit),
    WorkerDone(u64),
    FrameWithGen(Box<Frame>, u64, OwnedSemaphorePermit),
    WorkerDoneWithGen(u64, u64),
}

/// Async credit-window handle allowing a dispatcher to stream multi-window responses
/// (> 512 KiB) under real backpressure without exceeding the peer's credit window.
#[derive(Clone)]
pub struct StreamCreditHandle {
    window: Arc<Mutex<StreamFlowWindow>>,
    notify: Arc<Notify>,
    cancelled: Arc<AtomicBool>,
}

impl std::fmt::Debug for StreamCreditHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StreamCreditHandle").finish_non_exhaustive()
    }
}

impl StreamCreditHandle {
    pub fn new(
        window: Arc<Mutex<StreamFlowWindow>>,
        notify: Arc<Notify>,
        cancelled: Arc<AtomicBool>,
    ) -> Self {
        Self {
            window,
            notify,
            cancelled,
        }
    }

    /// Blocks until `bytes` of send credit are available and atomically consumes them.
    /// Returns `false` if the stream was cancelled.
    pub async fn wait_and_consume(&self, bytes: usize) -> bool {
        loop {
            let notified = self.notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.cancelled.load(std::sync::atomic::Ordering::Acquire) {
                return false;
            }
            {
                let mut w = self.window.lock().await;
                if w.consume(bytes) {
                    return true;
                }
            }
            notified.await;
        }
    }

    pub async fn remaining(&self) -> usize {
        self.window.lock().await.remaining()
    }
}

#[derive(Debug, Clone, Default)]
pub struct TrustDecision {
    pub allowed: bool,
    pub error_code: String,
    pub error_message: String,
    pub paired_subject: String,
    pub effective_issuer: String,
    pub effective_subject: String,
    pub roles: Vec<String>,
    /// INVARIANT: ALWAYS forced to `false` by `RelayLinkClient` for relayed calls!
    pub is_admin: bool,
}

#[derive(Debug, Clone, Default)]
pub struct McpCallMeta {
    pub method: String,
    pub tool_name: String,
    pub resource_uri: Option<String>,
    pub args_sha256: String,
}

#[derive(Debug, Clone)]
pub struct DispatchContext {
    pub cloud_exp_s: i64,
    pub deadline_ms: i64,
    pub cancelled: Arc<AtomicBool>,
    pub verified_res: String,
    pub credit: Option<StreamCreditHandle>,
}

/// Local interactive consent & standing-approval outcome (E2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsentDecision {
    pub allowed: bool,
    pub reason: String,
    pub standing: bool,
    pub error_code: String,
    pub error_message: String,
}

impl Default for ConsentDecision {
    fn default() -> Self {
        Self::not_required()
    }
}

impl ConsentDecision {
    pub fn not_required() -> Self {
        Self {
            allowed: true,
            reason: "none".to_owned(),
            standing: false,
            error_code: String::new(),
            error_message: String::new(),
        }
    }

    pub fn allow(reason: impl Into<String>, standing: bool) -> Self {
        Self {
            allowed: true,
            reason: reason.into(),
            standing,
            error_code: String::new(),
            error_message: String::new(),
        }
    }

    pub fn deny(reason: impl Into<String>, error_code: impl Into<String>) -> Self {
        Self {
            allowed: false,
            reason: reason.into(),
            standing: false,
            error_code: error_code.into(),
            error_message: String::new(),
        }
    }
}

/// Resolved enforcement result returned by `resolve_consent_decision`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedConsent {
    pub allowed: bool,
    pub dispatch: bool,
    pub emit_event: bool,
    pub reason: String,
    pub http_status: u16,
    pub error_code: String,
    pub error_message: String,
}

/// Pure canonical state-transition evaluator shared across C++ and Rust conformance tests.
pub fn resolve_consent_decision(
    decision: &ConsentDecision,
    enforce_interactive: bool,
    emit_approval_event: bool,
    cancelled: bool,
) -> ResolvedConsent {
    if cancelled {
        return ResolvedConsent {
            allowed: false,
            dispatch: false,
            emit_event: false,
            reason: "cancelled".to_owned(),
            http_status: 0,
            error_code: String::new(),
            error_message: String::new(),
        };
    }
    let is_standing = decision.standing || decision.reason == "standing";
    if decision.allowed && enforce_interactive && (is_standing || decision.reason != "approved") {
        return ResolvedConsent {
            allowed: false,
            dispatch: false,
            emit_event: emit_approval_event,
            reason: if is_standing {
                "standing_rejected".to_owned()
            } else {
                "consent_required".to_owned()
            },
            http_status: 403,
            error_code: "EPL-CONSENT-REQUIRED".to_owned(),
            error_message: decision.error_message.clone(),
        };
    }
    let reason = if decision.reason.is_empty() {
        if decision.allowed {
            "none".to_owned()
        } else {
            "denied".to_owned()
        }
    } else {
        decision.reason.clone()
    };
    if decision.allowed {
        ResolvedConsent {
            allowed: true,
            dispatch: true,
            emit_event: emit_approval_event,
            reason,
            http_status: 0,
            error_code: String::new(),
            error_message: String::new(),
        }
    } else {
        let (http_status, default_code) = if reason == "expired" {
            (408, "EPL-CONSENT-EXPIRED")
        } else {
            (403, "EPL-CONSENT-DENIED")
        };
        let error_code = if decision.error_code.is_empty() {
            default_code.to_owned()
        } else {
            decision.error_code.clone()
        };
        ResolvedConsent {
            allowed: false,
            dispatch: false,
            emit_event: emit_approval_event,
            reason,
            http_status,
            error_code,
            error_message: decision.error_message.clone(),
        }
    }
}

/// Narrow Layer-3 authorization policy hook.
/// INVARIANT: Layer 2 (`RelayLinkClient`) ALWAYS runs cryptographic verification +
/// enrollment-to-bundle issuer/tenant consistency + atomic `ReplayLedger` reservation
/// BEFORE invoking any method on this trait!
#[async_trait]
pub trait NodeTrustPolicy: Send + Sync {
    fn compute_channel_args_sha256(
        &self,
        _channel: &str,
        _body: &[u8],
    ) -> std::result::Result<String, (u16, String)> {
        Err((400, "EPL-AUTH-CHANNEL-MISMATCH".to_owned()))
    }

    fn authorize_mcp(
        &self,
        enrollment: &CloudEnrollment,
        verified_claims: &AssertionClaims,
        meta: &McpCallMeta,
    ) -> TrustDecision;

    /// Optional local interactive consent & standing-approval gate invoked AFTER
    /// `authorize_mcp` and BEFORE `dispatcher.dispatch_mcp`.
    /// Default returns `Ok(ConsentDecision::not_required())` with zero overhead.
    async fn authorize_local_consent(
        &self,
        _enrollment: &CloudEnrollment,
        _verified_claims: &AssertionClaims,
        _meta: &McpCallMeta,
        _ctx: &DispatchContext,
    ) -> datazoo_link_core::Result<ConsentDecision> {
        Ok(ConsentDecision::not_required())
    }

    fn authorize_channel(
        &self,
        _channel: &str,
        _enrollment: &CloudEnrollment,
        _verified_claims: &AssertionClaims,
        _body: &[u8],
    ) -> TrustDecision {
        TrustDecision {
            allowed: false,
            error_code: "EPL-AUTH-CHANNEL-MISMATCH".to_owned(),
            ..Default::default()
        }
    }

    fn authorize_approval(
        &self,
        _enrollment: &CloudEnrollment,
        _verified_claims: &ApprovalV2Claims,
    ) -> Option<String> {
        None
    }

    fn authorize_confirm(
        &self,
        _enrollment: &CloudEnrollment,
        _verified_claims: &ConfirmClaims,
    ) -> Option<String> {
        None
    }
}

/// Handle passed to `LoopbackDispatcher` to send response/chunk/event frames with
/// bounded backpressure and credit-window awareness.
#[derive(Clone)]
pub struct FrameSender {
    tx: mpsc::UnboundedSender<OutboundItem>,
    data_permits: Arc<Semaphore>,
    stream_gen: u64,
}

impl std::fmt::Debug for FrameSender {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FrameSender").finish_non_exhaustive()
    }
}

impl FrameSender {
    pub fn new(tx: mpsc::UnboundedSender<OutboundItem>, data_permits: Arc<Semaphore>) -> Self {
        Self::new_with_gen(tx, data_permits, 0)
    }

    pub fn new_with_gen(
        tx: mpsc::UnboundedSender<OutboundItem>,
        data_permits: Arc<Semaphore>,
        stream_gen: u64,
    ) -> Self {
        Self {
            tx,
            data_permits,
            stream_gen,
        }
    }

    pub async fn send(&self, frame: Frame) -> bool {
        let Ok(permit) = self.data_permits.clone().acquire_owned().await else {
            return false;
        };
        let item = if self.stream_gen != 0 {
            OutboundItem::FrameWithGen(Box::new(frame), self.stream_gen, permit)
        } else {
            OutboundItem::Frame(Box::new(frame), permit)
        };
        self.tx.send(item).is_ok()
    }

    pub fn try_send(&self, frame: Frame) -> bool {
        let Ok(permit) = self.data_permits.clone().try_acquire_owned() else {
            return false;
        };
        let item = if self.stream_gen != 0 {
            OutboundItem::FrameWithGen(Box::new(frame), self.stream_gen, permit)
        } else {
            OutboundItem::Frame(Box::new(frame), permit)
        };
        self.tx.send(item).is_ok()
    }

    pub async fn send_error(&self, stream_id: u64, status: u16, code: &str) -> bool {
        let mut res = Frame::new(FrameType::Res);
        res.stream_id = stream_id;
        res.http_status = status;
        res.eof = true;
        res.meta = Some(if code.starts_with("GW-") {
            serde_json::json!({ "gw_code": code })
        } else {
            serde_json::json!({ "error_code": code })
        });
        self.send(res).await
    }
}

#[allow(clippy::too_many_arguments)]
#[async_trait]
pub trait LoopbackDispatcher: Send + Sync {
    async fn dispatch_mcp(
        &self,
        stream_id: u64,
        authz: TrustDecision,
        req_frame: Frame,
        body: Vec<u8>,
        sender: FrameSender,
        ctx: DispatchContext,
    );

    async fn dispatch_channel(
        &self,
        _channel: &str,
        stream_id: u64,
        _authz: TrustDecision,
        _req_frame: Frame,
        _body: Vec<u8>,
        sender: FrameSender,
        _ctx: DispatchContext,
    ) {
        let _ = sender
            .send_error(stream_id, 400, "EPL-AUTH-CHANNEL-MISMATCH")
            .await;
    }

    async fn cancel_stream(&self, stream_id: u64, _reason: &str) -> Frame {
        let mut ack = Frame::new(FrameType::CancelAck);
        ack.stream_id = stream_id;
        ack.cancel_state = "cancelled".to_owned();
        ack
    }

    async fn apply_approval_v2(&self, _approval: ApprovalV2Claims) -> Frame {
        let mut f = Frame::new(FrameType::Res);
        f.stream_id = 1;
        f.http_status = 501;
        f.eof = true;
        f
    }

    async fn apply_confirm(&self, _confirm: ConfirmClaims) -> Frame {
        let mut f = Frame::new(FrameType::Res);
        f.stream_id = 1;
        f.http_status = 501;
        f.eof = true;
        f
    }

    fn build_catalog_snapshot(&self) -> serde_json::Value {
        serde_json::json!({ "tools": [] })
    }
}
