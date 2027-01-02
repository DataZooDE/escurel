use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use datazoo_link_core::{
    ApprovalV2Claims, Frame, FrameType, JsonValue, MAX_FRAME_RAW_BYTES, ToolGrammar, b64std_encode,
    is_valid_workspace_id, parse_strict_json,
};
use datazoo_link_node::{DispatchContext, FrameSender, LoopbackDispatcher, TrustDecision};
use escurel_types::ToolProfile;
use tokio::sync::{Semaphore, mpsc};
use tokio::task::AbortHandle;

use crate::errors::AdapterError;
use crate::events::{SseHint, encode_sse_hint};
use crate::ingest::{
    ChunkedIngestService, IngestBeginRequest, IngestCommitRequest, IngestPartRequest,
};

pub const MAX_IN_FLIGHT_MCP_TASKS: usize = 64;
pub const MAX_MCP_TASK_TIMEOUT_MS: u64 = 60_000;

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
    mcp_tasks: Arc<Mutex<HashMap<u64, (u64, AbortHandle)>>>,
    next_task_id: AtomicU64,
    mcp_task_sem: Arc<Semaphore>,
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

fn decode_query_component(raw: &str) -> std::result::Result<String, ()> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' => {
                if i + 2 >= bytes.len() {
                    return Err(());
                }
                let hi = (bytes[i + 1] as char).to_digit(16).ok_or(())?;
                let lo = (bytes[i + 2] as char).to_digit(16).ok_or(())?;
                out.push(((hi << 4) | lo) as u8);
                i += 3;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).map_err(|_| ())
}

/// Validate MCP path (`/mcp` or `/w/{workspace}/mcp`) and optional `?profile=<valid>` query.
/// Returns the canonical path (with lowercased `?profile=` when present), or `(403, ...)` on
/// disallowed path and `(400, ...)` on malformed/invalid query parameters.
fn validate_and_normalize_mcp_path(
    path: &str,
    workspace: &str,
) -> std::result::Result<String, (u16, &'static str)> {
    if path.contains('#') || path.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Err((403, "EPL-AUTH-PATH-DENIED"));
    }
    let (base, query) = match path.split_once('?') {
        Some((b, q)) => (b, Some(q)),
        None => (path, None),
    };
    if base != "/mcp" && base != format!("/w/{workspace}/mcp") {
        return Err((403, "EPL-AUTH-PATH-DENIED"));
    }
    let Some(q) = query else {
        return Ok(base.to_owned());
    };
    if q.is_empty() {
        return Ok(base.to_owned());
    }
    let mut effective_profile: Option<ToolProfile> = None;
    for pair in q.split('&') {
        if pair.is_empty() {
            continue;
        }
        let Some((raw_k, raw_v)) = pair.split_once('=') else {
            return Err((400, "EPL-MALFORMED-INPUT"));
        };
        let key = decode_query_component(raw_k).map_err(|()| (400, "EPL-MALFORMED-INPUT"))?;
        if key != "profile" {
            return Err((400, "EPL-MALFORMED-INPUT"));
        }
        let val = decode_query_component(raw_v).map_err(|()| (400, "EPL-MALFORMED-INPUT"))?;
        let parsed = ToolProfile::parse(&val).map_err(|_| (400, "EPL-MALFORMED-INPUT"))?;
        effective_profile = Some(match effective_profile {
            Some(cur) => cur.min(parsed),
            None => parsed,
        });
    }
    match effective_profile {
        Some(p) => Ok(format!("{base}?profile={}", p.as_str())),
        None => Ok(base.to_owned()),
    }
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
            mcp_tasks: Arc::new(Mutex::new(HashMap::new())),
            next_task_id: AtomicU64::new(1),
            mcp_task_sem: Arc::new(Semaphore::new(MAX_IN_FLIGHT_MCP_TASKS)),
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

    fn forward_mcp_request_headers(
        src: &BTreeMap<String, String>,
    ) -> std::result::Result<BTreeMap<String, String>, (u16, &'static str)> {
        let mut out = BTreeMap::new();
        let mut effective_profile: Option<ToolProfile> = None;
        for (k, v) in src {
            let lower = k.to_ascii_lowercase();
            match lower.as_str() {
                "mcp-session-id" | "mcp-protocol-version" | "content-type" | "accept" => {
                    out.insert(lower, v.clone());
                }
                "x-escurel-profile" => {
                    if v.bytes().any(|b| b < 0x20 || b == 0x7f) {
                        return Err((400, "EPL-MALFORMED-INPUT"));
                    }
                    let parsed = ToolProfile::parse(v).map_err(|_| (400, "EPL-MALFORMED-INPUT"))?;
                    effective_profile = Some(match effective_profile {
                        Some(cur) => cur.min(parsed),
                        None => parsed,
                    });
                }
                _ => {}
            }
        }
        if let Some(p) = effective_profile {
            out.insert("x-escurel-profile".to_owned(), p.as_str().to_owned());
        }
        Ok(out)
    }

    fn forward_mcp_response_headers(src: &BTreeMap<String, String>) -> BTreeMap<String, String> {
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
        authz: &TrustDecision,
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
                            self.ingest
                                .verify_event_subject(
                                    &r.workspace,
                                    &r.event_id,
                                    &authz.effective_subject,
                                )
                                .and_then(|()| self.ingest.begin(r))
                                .and_then(|resp| {
                                    if !resp.upload_id.is_empty() {
                                        self.ingest.record_upload_subject(
                                            &resp.upload_id,
                                            &authz.effective_subject,
                                        );
                                        self.ingest.verify_upload_subject(
                                            &resp.upload_id,
                                            &authz.effective_subject,
                                        )?;
                                    }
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
                } else if let Err(err) = self
                    .ingest
                    .verify_upload_subject(&upload_id, &authz.effective_subject)
                {
                    Err(err)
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
                            let resolved_uid = self.ingest.resolve_upload_id(
                                &r.workspace,
                                &r.event_id,
                                r.upload_id.as_deref(),
                            );
                            let subject_check = match resolved_uid.as_deref() {
                                Some(uid) => self
                                    .ingest
                                    .verify_upload_subject(uid, &authz.effective_subject),
                                None => Ok(()),
                            }
                            .and_then(|()| {
                                self.ingest.verify_event_subject(
                                    &r.workspace,
                                    &r.event_id,
                                    &authz.effective_subject,
                                )
                            });
                            let now_s = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|d| d.as_secs() as i64)
                                .unwrap_or(0);
                            subject_check
                                .and_then(|()| self.ingest.commit(r, now_s))
                                .and_then(|resp| {
                                    serde_json::to_vec(&resp)
                                        .map_err(|e| AdapterError::StorageError(e.to_string()))
                                })
                        }
                    }
                    Err(e) => Err(AdapterError::InvalidRequest(e.to_string())),
                },
                Err(e) => Err(AdapterError::InvalidRequest(e.to_string())),
            },
            "ingest.abort" => {
                let upload_id = header_ci(&req_frame.headers, "x-upload-id").unwrap_or_default();
                if upload_id.is_empty() {
                    Err(AdapterError::InvalidRequest(
                        "missing x-upload-id".to_owned(),
                    ))
                } else if !self
                    .ingest
                    .upload_belongs_to_workspace(&upload_id, &ctx.verified_res)
                {
                    Err(AdapterError::Forbidden(
                        "upload_id does not belong to authorized workspace".to_owned(),
                    ))
                } else if let Err(err) = self
                    .ingest
                    .verify_upload_subject(&upload_id, &authz.effective_subject)
                {
                    Err(err)
                } else {
                    self.ingest.abort_session(&upload_id).and_then(|aborted| {
                        serde_json::to_vec(&serde_json::json!({ "aborted": aborted }))
                            .map_err(|e| AdapterError::StorageError(e.to_string()))
                    })
                }
            }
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
        // Defensive invariants: never admin, valid workspace, allowlisted method & path!
        authz.is_admin = false;
        if !is_valid_workspace_id(&ctx.verified_res) {
            let _ = sender
                .send_error(stream_id, 403, "EPL-AUTH-INVALID-WORKSPACE")
                .await;
            return;
        }
        if !matches!(req_frame.method.as_str(), "POST" | "DELETE") {
            let _ = sender
                .send_error(stream_id, 405, "EPL-AUTH-METHOD-DENIED")
                .await;
            return;
        }
        if req_frame.method == "DELETE" && !body.is_empty() {
            let _ = sender
                .send_error(stream_id, 400, "EPL-MALFORMED-INPUT")
                .await;
            return;
        }
        let normalized_path =
            match validate_and_normalize_mcp_path(&req_frame.path, &ctx.verified_res) {
                Ok(p) => p,
                Err((status, code)) => {
                    let _ = sender.send_error(stream_id, status, code).await;
                    return;
                }
            };
        let forward_headers = match Self::forward_mcp_request_headers(&req_frame.headers) {
            Ok(h) => h,
            Err((status, code)) => {
                let _ = sender.send_error(stream_id, status, code).await;
                return;
            }
        };
        let Ok(tool_or_method) = Self::extract_mcp_tool(&body) else {
            let _ = sender
                .send_error(stream_id, 400, "EPL-MALFORMED-INPUT")
                .await;
            return;
        };
        let Ok(permit) = self.mcp_task_sem.clone().try_acquire_owned() else {
            let _ = sender
                .send_error(stream_id, 429, "ESC-RESOURCE-EXHAUSTED")
                .await;
            return;
        };

        let timeout_ms = if ctx.deadline_ms > 0 {
            let now_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            let rem = ctx.deadline_ms.saturating_sub(now_ms);
            if rem <= 0 {
                let _ = sender
                    .send_error(stream_id, 504, "ESC-DEADLINE-EXCEEDED")
                    .await;
                return;
            }
            (rem as u64).min(MAX_MCP_TASK_TIMEOUT_MS)
        } else {
            MAX_MCP_TASK_TIMEOUT_MS
        };

        let fwd = McpForwardRequest {
            workspace: ctx.verified_res.clone(),
            method: req_frame.method.clone(),
            path: normalized_path,
            headers: forward_headers,
            body,
        };
        let backend = self.mcp_backend.clone();
        let audit = self.audit_sink.clone();
        let grammar = self.tool_grammar;
        let tasks = self.mcp_tasks.clone();
        let ws = ctx.verified_res.clone();
        let sub = authz.effective_subject.clone();
        let task_id = self.next_task_id.fetch_add(1, Ordering::Relaxed);

        struct TaskGuard {
            tasks: Arc<Mutex<HashMap<u64, (u64, AbortHandle)>>>,
            stream_id: u64,
            task_id: u64,
            audit: Arc<dyn AuditSink>,
            workspace: String,
            subject: String,
            tool: String,
            audited_valid_tool: bool,
            audited: bool,
        }
        impl Drop for TaskGuard {
            fn drop(&mut self) {
                if let Ok(mut g) = self.tasks.lock()
                    && g.get(&self.stream_id)
                        .is_some_and(|(id, _)| *id == self.task_id)
                {
                    g.remove(&self.stream_id);
                }
                if !self.audited {
                    self.audit.record(AuditRecord {
                        workspace: std::mem::take(&mut self.workspace),
                        subject: std::mem::take(&mut self.subject),
                        tool: std::mem::take(&mut self.tool),
                        status: 499,
                        audited_valid_tool: self.audited_valid_tool,
                    });
                }
            }
        }

        // Hold `mcp_tasks` lock across spawn+insert so fast tasks can never race ahead of insert
        // and leak map entries; RAII TaskGuard guarantees identity-safe cleanup & audit on cancel/panic!
        let spawned = {
            if let Ok(mut tasks_guard) = self.mcp_tasks.lock() {
                let tasks_c = tasks.clone();
                let tool_c = tool_or_method.clone();
                let h = tokio::spawn(async move {
                    let _permit = permit;
                    let mut guard = TaskGuard {
                        tasks: tasks_c,
                        stream_id,
                        task_id,
                        audit: audit.clone(),
                        workspace: ws.clone(),
                        subject: sub.clone(),
                        tool: tool_c.clone(),
                        audited_valid_tool: grammar.is_valid(&tool_c),
                        audited: false,
                    };
                    let result = match tokio::time::timeout(
                        Duration::from_millis(timeout_ms),
                        backend.forward(fwd, &authz),
                    )
                    .await
                    {
                        Ok(res) => res,
                        Err(_) => Err((504, "ESC-DEADLINE-EXCEEDED".to_owned())),
                    };
                    let status = match &result {
                        Ok(r) => r.status,
                        Err((code, _)) => *code,
                    };
                    guard.audited = true;
                    audit.record(AuditRecord {
                        workspace: ws,
                        subject: sub,
                        tool: tool_c.clone(),
                        status,
                        audited_valid_tool: grammar.is_valid(&tool_c),
                    });
                    drop(guard);
                    result
                });
                tasks_guard.insert(stream_id, (task_id, h.abort_handle()));
                Some(h)
            } else {
                drop(permit);
                None
            }
        };
        let Some(handle) = spawned else {
            let _ = sender
                .send_error(stream_id, 500, "ESC-INTERNAL-ERROR")
                .await;
            return;
        };

        // Wait for result to send over stream; if this future is cancelled by transport drop,
        // the detached task keeps running and still writes the audit record!
        if let Ok(res) = handle.await {
            match res {
                Ok(r) => {
                    let hdrs = Self::forward_mcp_response_headers(&r.headers);
                    Self::send_json_response(
                        &sender,
                        stream_id,
                        r.status,
                        hdrs,
                        &r.body,
                        ctx.credit.as_ref(),
                    )
                    .await;
                }
                Err((code, msg)) => {
                    let _ = sender.send_error(stream_id, code, &msg).await;
                }
            }
        }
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
                self.handle_ingest(stream_id, &authz, req_frame, body, sender, ctx)
                    .await
            }
            _ => {
                let _ = sender
                    .send_error(stream_id, 400, "EPL-AUTH-CHANNEL-MISMATCH")
                    .await;
            }
        }
    }

    /// MCP 2025-11-25 rule: transport disconnect MUST NOT implicitly cancel in-flight MCP work.
    /// Uses closed `datazoo-link/1` cancel states: `cancelled | in_flight_rfc | already_done`.
    async fn cancel_stream(&self, stream_id: u64, reason: &str) -> Frame {
        let mut ack = Frame::new(FrameType::CancelAck);
        ack.stream_id = stream_id;
        let state = if reason == "notifications/cancelled" {
            let removed = self
                .mcp_tasks
                .lock()
                .ok()
                .and_then(|mut g| g.remove(&stream_id));
            if let Some((_tid, ah)) = removed {
                ah.abort();
                "cancelled"
            } else {
                "already_done"
            }
        } else {
            let still_running = self
                .mcp_tasks
                .lock()
                .ok()
                .is_some_and(|g| g.contains_key(&stream_id));
            if still_running {
                "in_flight_rfc"
            } else {
                "already_done"
            }
        };
        ack.cancel_state = state.to_owned();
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
