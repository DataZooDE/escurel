use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use datazoo_link_core::{
    ApprovalV2Claims, Frame, FrameType, JsonValue, MAX_FRAME_RAW_BYTES, ToolGrammar, b64std_encode,
    is_valid_workspace_id, parse_strict_json,
};
use datazoo_link_node::{DispatchContext, FrameSender, LoopbackDispatcher, TrustDecision};
use tokio::sync::mpsc;

use crate::errors::AdapterError;
use crate::events::{SseHint, encode_sse_hint};
use crate::ingest::{
    ChunkedIngestService, IngestBeginRequest, IngestCommitRequest, IngestPartRequest,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpForwardRequest {
    pub workspace: String,
    pub method: String,
    pub path: String,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpForwardResponse {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

#[async_trait]
pub trait McpBackend: Send + Sync {
    async fn forward(
        &self,
        req: McpForwardRequest,
        authz: &TrustDecision,
    ) -> std::result::Result<McpForwardResponse, (u16, String)>;
}

#[async_trait]
pub trait EventHintSource: Send + Sync {
    async fn subscribe(
        &self,
        workspace: &str,
        authz: &TrustDecision,
    ) -> std::result::Result<mpsc::Receiver<SseHint>, (u16, String)>;
}

#[async_trait]
pub trait ApprovalHandler: Send + Sync {
    async fn apply(&self, approval: ApprovalV2Claims) -> std::result::Result<(), (u16, String)>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditRecord {
    pub workspace: String,
    pub subject: String,
    pub tool: String,
    pub status: u16,
    pub audited_valid_tool: bool,
}

pub trait AuditSink: Send + Sync {
    fn record(&self, rec: AuditRecord);
}

#[derive(Debug, Default)]
pub struct InMemoryAuditSink {
    pub records: Mutex<Vec<AuditRecord>>,
}

impl InMemoryAuditSink {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn snapshot(&self) -> Vec<AuditRecord> {
        self.records.lock().map(|g| g.clone()).unwrap_or_default()
    }
}

impl AuditSink for InMemoryAuditSink {
    fn record(&self, rec: AuditRecord) {
        if let Ok(mut g) = self.records.lock() {
            g.push(rec);
        }
    }
}

pub struct EscurelLinkDispatcher {
    mcp_backend: Arc<dyn McpBackend>,
    event_source: Arc<dyn EventHintSource>,
    ingest: Arc<ChunkedIngestService>,
    audit_sink: Arc<dyn AuditSink>,
    approval_handler: Option<Arc<dyn ApprovalHandler>>,
    tool_grammar: ToolGrammar,
}

impl std::fmt::Debug for EscurelLinkDispatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EscurelLinkDispatcher")
            .finish_non_exhaustive()
    }
}

fn header_ci(headers: &BTreeMap<String, String>, target_lower: &str) -> Option<String> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(target_lower))
        .map(|(_, v)| v.clone())
}

impl EscurelLinkDispatcher {
    pub fn new(
        mcp_backend: Arc<dyn McpBackend>,
        event_source: Arc<dyn EventHintSource>,
        ingest: Arc<ChunkedIngestService>,
        audit_sink: Arc<dyn AuditSink>,
    ) -> Self {
        Self {
            mcp_backend,
            event_source,
            ingest,
            audit_sink,
            approval_handler: None,
            tool_grammar: ToolGrammar::simple_identifier(128),
        }
    }

    pub fn with_approval_handler(mut self, handler: Arc<dyn ApprovalHandler>) -> Self {
        self.approval_handler = Some(handler);
        self
    }

    fn extract_mcp_tool(body: &[u8]) -> std::result::Result<String, ()> {
        if body.is_empty() {
            return Ok(String::new());
        }
        let val = parse_strict_json(body).map_err(|_| ())?;
        let obj = val.as_object().ok_or(())?;
        let method = obj.get("method").and_then(JsonValue::as_str).unwrap_or("");
        if method == "tools/call" {
            let name = obj
                .get("params")
                .and_then(JsonValue::as_object)
                .and_then(|p| p.get("name"))
                .and_then(JsonValue::as_str)
                .unwrap_or("");
            Ok(name.to_owned())
        } else {
            Ok(method.to_owned())
        }
    }

    fn forward_mcp_headers(src: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for (k, v) in src {
            let lower = k.to_ascii_lowercase();
            if matches!(
                lower.as_str(),
                "mcp-session-id" | "mcp-protocol-version" | "content-type" | "accept"
            ) {
                out.insert(lower, v.clone());
            }
        }
        out
    }

    /// Sends a response across `Res` + optional `Chunk` frames so bodies `> MAX_FRAME_RAW_BYTES`
    /// (256 KiB) always conform to `FrameCodec::encode` and respect `ctx.credit`.
    async fn send_json_response(
        sender: &FrameSender,
        stream_id: u64,
        status: u16,
        headers: BTreeMap<String, String>,
        body: &[u8],
        credit: Option<&datazoo_link_node::StreamCreditHandle>,
    ) {
        if body.len() <= MAX_FRAME_RAW_BYTES {
            if !body.is_empty()
                && let Some(c) = credit
                && !c.wait_and_consume(body.len()).await
            {
                return;
            }
            let mut res = Frame::new(FrameType::Res);
            res.stream_id = stream_id;
            res.http_status = status;
            res.headers = headers;
            res.eof = true;
            if !body.is_empty() {
                res.payload_b64 = b64std_encode(body);
            }
            let _ = sender.send(res).await;
            return;
        }

        let mut chunks = body.chunks(MAX_FRAME_RAW_BYTES).enumerate().peekable();
        let mut res = Frame::new(FrameType::Res);
        res.stream_id = stream_id;
        res.http_status = status;
        res.headers = headers;
        res.eof = false;
        if let Some((_, first)) = chunks.next() {
            if let Some(c) = credit
                && !c.wait_and_consume(first.len()).await
            {
                return;
            }
            res.seq = 0;
            res.payload_b64 = b64std_encode(first);
        }
        if !sender.send(res).await {
            return;
        }
        while let Some((idx, part)) = chunks.next() {
            if let Some(c) = credit
                && !c.wait_and_consume(part.len()).await
            {
                return;
            }
            let mut cf = Frame::new(FrameType::Chunk);
            cf.stream_id = stream_id;
            cf.seq = u32::try_from(idx).unwrap_or(u32::MAX);
            cf.payload_b64 = b64std_encode(part);
            cf.eof = chunks.peek().is_none();
            if !sender.send(cf).await {
                return;
            }
        }
    }

    async fn handle_events(
        &self,
        stream_id: u64,
        authz: TrustDecision,
        sender: FrameSender,
        ctx: DispatchContext,
    ) {
        let mut rx = match self.event_source.subscribe(&ctx.verified_res, &authz).await {
            Ok(r) => r,
            Err((status, code)) => {
                let _ = sender.send_error(stream_id, status, &code).await;
                return;
            }
        };

        let mut cancel_poll = tokio::time::interval(Duration::from_millis(25));
        cancel_poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

        loop {
            if ctx.cancelled.load(std::sync::atomic::Ordering::Acquire) {
                break;
            }
            let maybe_hint = tokio::select! {
                biased;
                _ = cancel_poll.tick() => {
                    if ctx.cancelled.load(std::sync::atomic::Ordering::Acquire) {
                        break;
                    }
                    continue;
                }
                h = rx.recv() => h,
            };
            let Some(hint) = maybe_hint else {
                break;
            };
            // Enforce compact {resource, cursor, acl_epoch} <= 1 KiB — drop oversized hints!
            let Ok(encoded) = encode_sse_hint(&hint) else {
                continue;
            };
            if let Some(ref credit) = ctx.credit
                && !credit.wait_and_consume(encoded.len()).await
            {
                break;
            }
            let mut ev = Frame::new(FrameType::Event);
            ev.stream_id = stream_id;
            ev.event_kind = "hint".to_owned();
            ev.payload_b64 = b64std_encode(encoded.as_bytes());
            if !sender.send(ev).await {
                break;
            }
        }

        let mut done = Frame::new(FrameType::Res);
        done.stream_id = stream_id;
        done.http_status = 200;
        done.eof = true;
        let _ = sender.send(done).await;
    }

    async fn handle_ingest(
        &self,
        stream_id: u64,
        req_frame: Frame,
        body: Vec<u8>,
        sender: FrameSender,
        ctx: DispatchContext,
    ) {
        let op = req_frame.path.trim_start_matches('/');
        let res = match op {
            "ingest.begin" => match parse_strict_json(&body) {
                Ok(_) => match serde_json::from_slice::<IngestBeginRequest>(&body) {
                    Ok(mut r) => {
                        if r.workspace.is_empty() {
                            r.workspace = ctx.verified_res.clone();
                        }
                        if r.workspace != ctx.verified_res {
                            Err(AdapterError::Forbidden("workspace mismatch".to_owned()))
                        } else {
                            self.ingest.begin(r).and_then(|resp| {
                                serde_json::to_vec(&resp)
                                    .map_err(|e| AdapterError::StorageError(e.to_string()))
                            })
                        }
                    }
                    Err(e) => Err(AdapterError::InvalidRequest(e.to_string())),
                },
                Err(e) => Err(AdapterError::InvalidRequest(e.to_string())),
            },
            "ingest.part" => {
                let upload_id = header_ci(&req_frame.headers, "x-upload-id").unwrap_or_default();
                let part_index = header_ci(&req_frame.headers, "x-part-index")
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or(u32::MAX);
                let sha256 = header_ci(&req_frame.headers, "x-content-sha256").unwrap_or_default();
                if upload_id.is_empty() || part_index == u32::MAX || sha256.is_empty() {
                    Err(AdapterError::InvalidRequest(
                        "missing x-upload-id, x-part-index, or x-content-sha256".to_owned(),
                    ))
                } else if !self
                    .ingest
                    .upload_belongs_to_workspace(&upload_id, &ctx.verified_res)
                {
                    Err(AdapterError::Forbidden(
                        "upload_id does not belong to authorized workspace".to_owned(),
                    ))
                } else {
                    self.ingest
                        .put_part(IngestPartRequest {
                            upload_id,
                            part_index,
                            sha256,
                            bytes: body,
                        })
                        .await
                        .and_then(|resp| {
                            serde_json::to_vec(&resp)
                                .map_err(|e| AdapterError::StorageError(e.to_string()))
                        })
                }
            }
            "ingest.commit" => match parse_strict_json(&body) {
                Ok(_) => match serde_json::from_slice::<IngestCommitRequest>(&body) {
                    Ok(mut r) => {
                        if r.workspace.is_empty() {
                            r.workspace = ctx.verified_res.clone();
                        }
                        if r.workspace != ctx.verified_res {
                            Err(AdapterError::Forbidden("workspace mismatch".to_owned()))
                        } else {
                            let now_s = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|d| d.as_secs() as i64)
                                .unwrap_or(0);
                            self.ingest.commit(r, now_s).and_then(|resp| {
                                serde_json::to_vec(&resp)
                                    .map_err(|e| AdapterError::StorageError(e.to_string()))
                            })
                        }
                    }
                    Err(e) => Err(AdapterError::InvalidRequest(e.to_string())),
                },
                Err(e) => Err(AdapterError::InvalidRequest(e.to_string())),
            },
            _ => Err(AdapterError::NotFound(format!("unknown ingest op '{op}'"))),
        };

        match res {
            Ok(bytes) => {
                let mut headers = BTreeMap::new();
                headers.insert("content-type".to_owned(), "application/json".to_owned());
                Self::send_json_response(
                    &sender,
                    stream_id,
                    200,
                    headers,
                    &bytes,
                    ctx.credit.as_ref(),
                )
                .await;
            }
            Err(err) => {
                let _ = sender
                    .send_error(stream_id, err.http_status(), err.error_code())
                    .await;
            }
        }
    }
}

#[async_trait]
impl LoopbackDispatcher for EscurelLinkDispatcher {
    async fn dispatch_mcp(
        &self,
        stream_id: u64,
        mut authz: TrustDecision,
        req_frame: Frame,
        body: Vec<u8>,
        sender: FrameSender,
        ctx: DispatchContext,
    ) {
        // Defensive invariants: relayed calls NEVER execute as admin and MUST have a valid workspace.
        authz.is_admin = false;
        if !is_valid_workspace_id(&ctx.verified_res) {
            let _ = sender
                .send_error(stream_id, 403, "EPL-AUTH-INVALID-WORKSPACE")
                .await;
            return;
        }
        let Ok(tool_or_method) = Self::extract_mcp_tool(&body) else {
            let _ = sender
                .send_error(stream_id, 400, "EPL-MALFORMED-INPUT")
                .await;
            return;
        };

        let fwd = McpForwardRequest {
            workspace: ctx.verified_res.clone(),
            method: req_frame.method.clone(),
            path: req_frame.path.clone(),
            headers: Self::forward_mcp_headers(&req_frame.headers),
            body,
        };

        let (status, headers, resp_body) = match self.mcp_backend.forward(fwd, &authz).await {
            Ok(r) => (r.status, Self::forward_mcp_headers(&r.headers), r.body),
            Err((code, msg)) => {
                self.audit_sink.record(AuditRecord {
                    workspace: ctx.verified_res,
                    subject: authz.effective_subject,
                    tool: tool_or_method.clone(),
                    status: code,
                    audited_valid_tool: self.tool_grammar.is_valid(&tool_or_method),
                });
                let _ = sender.send_error(stream_id, code, &msg).await;
                return;
            }
        };

        self.audit_sink.record(AuditRecord {
            workspace: ctx.verified_res,
            subject: authz.effective_subject,
            tool: tool_or_method.clone(),
            status,
            audited_valid_tool: self.tool_grammar.is_valid(&tool_or_method),
        });
        Self::send_json_response(
            &sender,
            stream_id,
            status,
            headers,
            &resp_body,
            ctx.credit.as_ref(),
        )
        .await;
    }

    async fn dispatch_channel(
        &self,
        channel: &str,
        stream_id: u64,
        mut authz: TrustDecision,
        req_frame: Frame,
        body: Vec<u8>,
        sender: FrameSender,
        ctx: DispatchContext,
    ) {
        authz.is_admin = false;
        if !is_valid_workspace_id(&ctx.verified_res) {
            let _ = sender
                .send_error(stream_id, 403, "EPL-AUTH-INVALID-WORKSPACE")
                .await;
            return;
        }
        match channel {
            "events" => self.handle_events(stream_id, authz, sender, ctx).await,
            "ingest" => {
                self.handle_ingest(stream_id, req_frame, body, sender, ctx)
                    .await
            }
            _ => {
                let _ = sender
                    .send_error(stream_id, 400, "EPL-AUTH-CHANNEL-MISMATCH")
                    .await;
            }
        }
    }

    /// MCP 2025-11-25 rule: transport disconnect MUST NOT implicitly cancel in-flight MCP work
    /// (only an explicit `notifications/cancelled` message cancels tool execution).
    async fn cancel_stream(&self, stream_id: u64, reason: &str) -> Frame {
        let mut ack = Frame::new(FrameType::CancelAck);
        ack.stream_id = stream_id;
        ack.cancel_state = if reason == "notifications/cancelled" {
            "cancelled".to_owned()
        } else {
            "not_cancelled".to_owned()
        };
        ack
    }

    async fn apply_approval_v2(&self, approval: ApprovalV2Claims) -> Frame {
        let mut f = Frame::new(FrameType::Res);
        f.stream_id = 1;
        f.eof = true;
        let Some(ref handler) = self.approval_handler else {
            f.http_status = 501;
            f.meta = Some(serde_json::json!({ "error_code": "ESC-APPROVAL-HANDLER-MISSING" }));
            return f;
        };
        match handler.apply(approval).await {
            Ok(()) => {
                f.http_status = 200;
            }
            Err((status, code)) => {
                f.http_status = status;
                f.meta = Some(serde_json::json!({ "error_code": code }));
            }
        }
        f
    }
}
