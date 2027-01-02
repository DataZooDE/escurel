//! Relay adapter trait implementations: local MCP forwarding, SSE hint source, audit sink,
//! workspace ACL checker, and local-forwarding chunked ingest store.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Write as _};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use datazoo_link_node::TrustDecision;
use escurel_link_adapter::{
    AdapterError, AuditRecord, AuditSink, EventHintSource, FileIngestStore, IngestStore,
    McpBackend, McpForwardRequest, McpForwardResponse, OwnerReceipt, SseHint, WorkspaceAclChecker,
};
use escurel_offline_drop::GATEWAY_BOOTSTRAP_TOOL;
use tokio::sync::{Notify, mpsc};

use super::config::now_unix_s;
use super::drop_keys::GatewayBootstrapContext;
use super::local_http::{
    LocalEndpointResolver, MAX_LOCAL_INGEST_RAW_BYTES, MAX_LOCAL_RESPONSE_BYTES,
    build_local_mcp_headers, extract_validated_query_profile, ingest_to_local_server,
    node_offline_mcp_response, read_bounded_bytes,
};
use crate::local;

pub(super) struct LocalAclChecker {
    pub(super) allowed: BTreeSet<String>,
}

impl WorkspaceAclChecker for LocalAclChecker {
    fn can_read(&self, subject: &str, _device_id: &str, workspace: &str) -> bool {
        !subject.is_empty() && self.allowed.contains(workspace)
    }

    fn can_write(&self, subject: &str, _device_id: &str, workspace: &str) -> bool {
        !subject.is_empty() && self.allowed.contains(workspace)
    }
}

pub(super) struct LocalMcpBackend {
    pub(super) client: reqwest::Client,
    pub(super) cli_server: Option<String>,
    pub(super) cli_workspace: Option<String>,
    pub(super) cli_config: Option<PathBuf>,
    pub(super) fallback_url: String,
    pub(super) fallback_token: Option<String>,
    pub(super) tenant_id: String,
    pub(super) bootstrap: Option<Arc<GatewayBootstrapContext>>,
}

#[async_trait]
impl McpBackend for LocalMcpBackend {
    async fn forward(
        &self,
        req: McpForwardRequest,
        authz: &TrustDecision,
    ) -> std::result::Result<McpForwardResponse, (u16, String)> {
        if req.method == "POST"
            && let Some(ref bootstrap) = self.bootstrap
            && let Ok(val) = serde_json::from_slice::<serde_json::Value>(&req.body)
            && val.get("method").and_then(serde_json::Value::as_str) == Some("tools/call")
            && val
                .pointer("/params/name")
                .and_then(serde_json::Value::as_str)
                == Some(GATEWAY_BOOTSTRAP_TOOL)
        {
            let rpc_id = val.get("id").cloned().unwrap_or(serde_json::Value::Null);
            let args = val
                .pointer("/params/arguments")
                .cloned()
                .unwrap_or_else(|| serde_json::json!({}));
            return bootstrap.handle_tool_call(&req.workspace, authz, rpc_id, &args);
        }
        // Re-resolve live `server.lock` dynamically so daemon restarts on fallback ports work seamlessly!
        let (local_url, local_token) = match local::resolve_local_info(
            self.cli_server.as_deref(),
            None,
            self.cli_workspace.as_deref(),
            self.cli_config.as_deref(),
        ) {
            Ok(info) => (info.base_url.trim_end_matches('/').to_owned(), info.token),
            Err(_) => (self.fallback_url.clone(), self.fallback_token.clone()),
        };
        let query_profile =
            extract_validated_query_profile(&req.path).map_err(|code| (400, code.to_owned()))?;
        let headers =
            build_local_mcp_headers(local_token.as_deref(), authz, &self.tenant_id, &req.headers)
                .map_err(|e| {
                let msg = e.to_string();
                if msg.contains("ESC-INVALID-PROFILE") {
                    (400, "ESC-INVALID-PROFILE".to_owned())
                } else {
                    (500, msg)
                }
            })?;
        let url = match query_profile {
            Some(prof) => format!("{local_url}/w/{}/mcp?profile={prof}", req.workspace),
            None => format!("{local_url}/w/{}/mcp", req.workspace),
        };

        let builder = match req.method.as_str() {
            "POST" => self.client.post(&url).headers(headers).body(req.body),
            "DELETE" => self.client.delete(&url).headers(headers),
            _ => return Err((405, "EPL-AUTH-METHOD-DENIED".to_owned())),
        };
        let resp = match builder.send().await {
            Ok(r) => r,
            Err(e) => {
                return Ok(node_offline_mcp_response(&format!(
                    "local escurel-server unreachable: {e}"
                )));
            }
        };
        let status = resp.status().as_u16();
        let mut resp_headers = BTreeMap::new();
        for (k, v) in resp.headers() {
            let lower = k.as_str().to_ascii_lowercase();
            if matches!(
                lower.as_str(),
                "content-type" | "mcp-session-id" | "mcp-protocol-version"
            ) && let Ok(s) = v.to_str()
            {
                resp_headers.insert(lower, s.to_owned());
            }
        }
        let body = read_bounded_bytes(resp, MAX_LOCAL_RESPONSE_BYTES)
            .await
            .map_err(|e| (502, e.to_string()))?;
        Ok(McpForwardResponse {
            status,
            headers: resp_headers,
            body,
        })
    }
}

/// Keeps the SSE hint channel open for the lifetime of the relay (no premature EOF churn).
pub(super) struct OpenEventHintSource {
    pub(super) keepalive: Arc<Notify>,
}

#[async_trait]
impl EventHintSource for OpenEventHintSource {
    async fn subscribe(
        &self,
        _workspace: &str,
        _authz: &TrustDecision,
    ) -> std::result::Result<mpsc::Receiver<SseHint>, (u16, String)> {
        let (tx, rx) = mpsc::channel(16);
        let notify = self.keepalive.clone();
        tokio::spawn(async move {
            tokio::select! {
                _ = tx.closed() => {}
                _ = notify.notified() => {}
            }
        });
        Ok(rx)
    }
}

pub(super) struct StderrAuditSink;

impl AuditSink for StderrAuditSink {
    fn record(&self, rec: AuditRecord) {
        let line = serde_json::json!({
            "event": "gateway_mcp_audit",
            "ts": now_unix_s(),
            "workspace": rec.workspace,
            "subject": rec.subject,
            "tool": rec.tool,
            "status": rec.status,
            "audited_valid_tool": rec.audited_valid_tool,
        });
        let _ = writeln!(io::stderr(), "{line}");
    }
}

/// Wraps `FileIngestStore` so every committed chunked ingest is pushed into local
/// `escurel-server` `/w/{ws}/ingest/upload` **before** persisting/returning the signed receipt,
/// attributed to the verified caller's `effective_subject`.
pub(super) struct ForwardingIngestStore {
    pub(super) inner: Arc<FileIngestStore>,
    pub(super) staging_root: PathBuf,
    pub(super) client: reqwest::Client,
    pub(super) endpoint_resolver: Option<LocalEndpointResolver>,
    pub(super) local_server_url: String,
    pub(super) local_token: Option<String>,
    pub(super) tenant_id: String,
    pub(super) upload_subjects: Mutex<BTreeMap<String, String>>,
    pub(super) event_subjects: Mutex<BTreeMap<(String, String), String>>,
}

impl IngestStore for ForwardingIngestStore {
    fn record_upload_subject(&self, upload_id: &str, subject: &str) {
        let trimmed = subject.trim();
        if !trimmed.is_empty()
            && let Ok(mut g) = self.upload_subjects.lock()
        {
            g.entry(upload_id.to_owned())
                .or_insert_with(|| trimmed.to_owned());
        }
    }
    fn verify_upload_subject(
        &self,
        upload_id: &str,
        subject: &str,
    ) -> escurel_link_adapter::Result<()> {
        let trimmed = subject.trim();
        let g = self
            .upload_subjects
            .lock()
            .map_err(|_| AdapterError::StorageError("upload subject map poisoned".to_owned()))?;
        let Some(recorded) = g.get(upload_id) else {
            return Err(AdapterError::Forbidden(
                "missing verified caller subject for ingest commit".to_owned(),
            ));
        };
        if recorded != trimmed {
            return Err(AdapterError::Forbidden(
                "ingest commit caller does not match upload initiator".to_owned(),
            ));
        }
        Ok(())
    }
    fn verify_event_subject(
        &self,
        workspace: &str,
        event_id: &str,
        subject: &str,
    ) -> escurel_link_adapter::Result<()> {
        let trimmed = subject.trim();
        // Durable disk check first so restarts never lose uploader attribution on committed events.
        if let Some(meta) = self.inner.load_committed_meta(workspace, event_id)? {
            return match meta.uploader_subject.as_deref() {
                Some(uploader) if uploader == trimmed => Ok(()),
                _ => Err(AdapterError::Forbidden(
                    "ingest replay caller does not match original uploader".to_owned(),
                )),
            };
        }
        let g = self
            .event_subjects
            .lock()
            .map_err(|_| AdapterError::StorageError("event subject map poisoned".to_owned()))?;
        if let Some(recorded) = g.get(&(workspace.to_owned(), event_id.to_owned()))
            && recorded != trimmed
        {
            return Err(AdapterError::Forbidden(
                "ingest replay caller does not match original uploader".to_owned(),
            ));
        }
        Ok(())
    }
    fn get_committed(
        &self,
        workspace: &str,
        event_id: &str,
    ) -> escurel_link_adapter::Result<Option<OwnerReceipt>> {
        self.inner.get_committed(workspace, event_id)
    }

    fn stage_part(
        &self,
        upload_id: &str,
        part_index: u32,
        sha256: &str,
        bytes: &[u8],
    ) -> escurel_link_adapter::Result<()> {
        self.inner.stage_part(upload_id, part_index, sha256, bytes)
    }

    fn verify_staged_stream(
        &self,
        upload_id: &str,
        total_parts: u32,
    ) -> escurel_link_adapter::Result<(u64, String)> {
        self.inner.verify_staged_stream(upload_id, total_parts)
    }

    fn discard_staged(&self, upload_id: &str) -> escurel_link_adapter::Result<()> {
        self.inner.discard_staged(upload_id)
    }

    fn commit_staged_atomic(
        &self,
        workspace: &str,
        event_id: &str,
        upload_id: &str,
        filename: &str,
        mime: &str,
        label_skill: Option<&str>,
        total_parts: u32,
        content_sha256: &str,
        receipt: &OwnerReceipt,
    ) -> escurel_link_adapter::Result<OwnerReceipt> {
        // Idempotent replay: already ingested and committed locally.
        if let Some(existing) = self.inner.get_committed(workspace, event_id)? {
            return Ok(existing);
        }
        let upload_dir = self.staging_root.join(upload_id);
        let mut content = Vec::new();
        for idx in 0..total_parts {
            let p = upload_dir.join(format!("part-{idx:08}.bin"));
            let chunk = std::fs::read(&p).map_err(|e| {
                AdapterError::StorageError(format!("read staged part {idx} for ingest: {e}"))
            })?;
            if content.len().saturating_add(chunk.len()) > MAX_LOCAL_INGEST_RAW_BYTES {
                return Err(AdapterError::PayloadTooLarge(format!(
                    "relayed upload exceeds local JSON ingest limit ({MAX_LOCAL_INGEST_RAW_BYTES} bytes)"
                )));
            }
            content.extend_from_slice(&chunk);
        }
        let client = self.client.clone();
        let (url, tok) = match &self.endpoint_resolver {
            Some(resolver) => resolver.resolve()?,
            None => (self.local_server_url.clone(), self.local_token.clone()),
        };
        let tid = self.tenant_id.clone();
        let ws = workspace.to_owned();
        let sub = self
            .upload_subjects
            .lock()
            .map_err(|_| AdapterError::StorageError("upload subject map poisoned".to_owned()))?
            .get(upload_id)
            .filter(|s| !s.is_empty())
            .cloned()
            .ok_or_else(|| {
                AdapterError::Forbidden(
                    "missing verified caller subject for ingest commit".to_owned(),
                )
            })?;
        let ev = event_id.to_owned();
        let fname = filename.to_owned();
        let ctype = mime.to_owned();
        let skill = label_skill.map(str::to_owned);
        let sub_for_req = sub.clone();
        tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current().block_on(async move {
                ingest_to_local_server(
                    &client,
                    &url,
                    tok.as_deref(),
                    &tid,
                    &ws,
                    &sub_for_req,
                    &ev,
                    &fname,
                    &ctype,
                    skill.as_deref(),
                    &content,
                )
                .await
            })
        })?;

        let committed = self.inner.commit_staged_atomic_with_uploader(
            workspace,
            event_id,
            upload_id,
            filename,
            mime,
            label_skill,
            total_parts,
            content_sha256,
            receipt,
            Some(&sub),
        )?;
        // Retain recorded upload & event subjects so idempotent commit replays still enforce caller match.
        if let Ok(mut eg) = self.event_subjects.lock() {
            eg.entry((workspace.to_owned(), event_id.to_owned()))
                .or_insert(sub);
        }
        Ok(committed)
    }

    fn next_revision(&self, workspace: &str) -> escurel_link_adapter::Result<u64> {
        self.inner.next_revision(workspace)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use datazoo_link_core::{LocalSigner, sha256_hex};

    use super::*;
    use crate::gateway::local_http::build_loopback_reqwest_client;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn forwarding_ingest_store_attributes_verified_caller_and_server_fields() {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        use tokio::net::TcpListener;

        let captured: Arc<Mutex<(String, serde_json::Value)>> =
            Arc::new(Mutex::new((String::new(), serde_json::Value::Null)));
        let cap_clone = captured.clone();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = Vec::new();
            let mut tmp = [0u8; 4096];
            let header_end = loop {
                let n = sock.read(&mut tmp).await.unwrap();
                buf.extend_from_slice(&tmp[..n]);
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    break pos + 4;
                }
            };
            let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
            let clen = head
                .lines()
                .find_map(|l| {
                    l.to_ascii_lowercase()
                        .strip_prefix("content-length:")
                        .and_then(|v| v.trim().parse::<usize>().ok())
                })
                .unwrap_or(0);
            while buf.len() - header_end < clen {
                let n = sock.read(&mut tmp).await.unwrap();
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&tmp[..n]);
            }
            let body: serde_json::Value =
                serde_json::from_slice(&buf[header_end..header_end + clen]).unwrap();
            *cap_clone.lock().unwrap() = (head, body);
            let resp = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"ok\":true}";
            sock.write_all(resp).await.unwrap();
        });

        let tmp = tempfile::TempDir::new().unwrap();
        let ingest_dir = tmp.path().join("ingest");
        let file_ingest = Arc::new(FileIngestStore::new(&ingest_dir).unwrap());
        let store = ForwardingIngestStore {
            inner: file_ingest,
            staging_root: ingest_dir.join("staging"),
            client: build_loopback_reqwest_client(Duration::from_secs(5)).unwrap(),
            endpoint_resolver: None,
            local_server_url: format!("http://{addr}"),
            local_token: Some("local-tok".to_owned()),
            tenant_id: "t_acme".to_owned(),
            upload_subjects: Mutex::new(BTreeMap::new()),
            event_subjects: Mutex::new(BTreeMap::new()),
        };
        let bytes = b"Carol note for team-ops";
        let sha = sha256_hex(bytes);
        store.record_upload_subject("upl-1", "carol@acme.test");
        store.stage_part("upl-1", 0, &sha, bytes).unwrap();
        let signer = LocalSigner::generate().unwrap();
        let receipt = escurel_link_adapter::sign_owner_receipt(
            &signer,
            "evt-carol-1",
            "team-ops",
            "node-1",
            1,
            &sha,
            1_700_000_000,
        )
        .unwrap();
        store
            .commit_staged_atomic(
                "team-ops",
                "evt-carol-1",
                "upl-1",
                "carol.md",
                "text/markdown",
                Some("note"),
                1,
                &sha,
                &receipt,
            )
            .unwrap();
        server.await.unwrap();

        let (head, body) = captured.lock().unwrap().clone();
        assert!(
            head.to_ascii_lowercase()
                .contains("x-escurel-gateway-subject: carol@acme.test")
        );
        assert!(
            head.to_ascii_lowercase()
                .contains("x-escurel-gateway-tenant: t_acme")
        );
        assert_eq!(body["content_type"], "text/markdown");
        assert_eq!(body["skill"], "note");
        assert_eq!(body["park_in_inbox"], true);
        assert_eq!(body["event_id"], "evt-carol-1");
        // Verify completed event replay rejects a different caller while allowing Carol.
        assert!(
            store
                .verify_event_subject("team-ops", "evt-carol-1", "carol@acme.test")
                .is_ok()
        );
        // Verify restart durability: fresh FileIngestStore + ForwardingIngestStore (empty RAM maps)
        // over the same directory still allows Carol and rejects Alice.
        // Under parallel Linux test fork/exec, a transient inherited fd can briefly hold the flock;
        // retry only in this test while keeping production FileIngestStore strictly fail-closed.
        drop(store);
        let mut reopened = None;
        for attempt in 0..40 {
            match FileIngestStore::new(&ingest_dir) {
                Ok(s) => {
                    reopened = Some(s);
                    break;
                }
                Err(e) => {
                    let msg = e.to_string();
                    let transient_lock = msg.contains("is locked by another instance")
                        || msg.contains("os error 11")
                        || msg.contains("EAGAIN");
                    if transient_lock && attempt + 1 < 40 {
                        std::thread::sleep(Duration::from_millis(25));
                        continue;
                    }
                    panic!("reopen FileIngestStore after drop failed: {e}");
                }
            }
        }
        let restarted_inner = Arc::new(reopened.unwrap());
        let restarted = ForwardingIngestStore {
            inner: restarted_inner,
            staging_root: ingest_dir.join("staging"),
            client: build_loopback_reqwest_client(Duration::from_secs(5)).unwrap(),
            endpoint_resolver: None,
            local_server_url: format!("http://{addr}"),
            local_token: Some("local-tok".to_owned()),
            tenant_id: "t_acme".to_owned(),
            upload_subjects: Mutex::new(BTreeMap::new()),
            event_subjects: Mutex::new(BTreeMap::new()),
        };
        assert!(
            restarted
                .verify_event_subject("team-ops", "evt-carol-1", "carol@acme.test")
                .is_ok()
        );
        assert!(
            restarted
                .verify_event_subject("team-ops", "evt-carol-1", "alice@acme.test")
                .is_err()
        );
    }

    #[tokio::test]
    async fn local_mcp_backend_returns_503_node_offline_when_server_unreachable() {
        // Bind then drop an ephemeral port so loopback connect fails immediately with ECONNREFUSED.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let closed_addr = listener.local_addr().unwrap();
        drop(listener);

        let backend = LocalMcpBackend {
            client: build_loopback_reqwest_client(Duration::from_secs(2)).unwrap(),
            cli_server: Some(format!("http://{closed_addr}")),
            cli_workspace: Some("personal".to_owned()),
            cli_config: None,
            fallback_url: format!("http://{closed_addr}"),
            fallback_token: None,
            tenant_id: "t_acme".to_owned(),
            bootstrap: None,
        };
        let authz = TrustDecision {
            allowed: true,
            effective_subject: "alice@acme.test".to_owned(),
            ..Default::default()
        };
        let req = McpForwardRequest {
            workspace: "personal".to_owned(),
            method: "POST".to_owned(),
            path: "/w/personal/mcp".to_owned(),
            headers: BTreeMap::new(),
            body: br#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#.to_vec(),
        };
        let resp = backend
            .forward(req, &authz)
            .await
            .expect("unreachable local server should return structured 503 NODE_OFFLINE response");
        assert_eq!(resp.status, 503);
        let body_str = String::from_utf8_lossy(&resp.body);
        assert!(
            body_str.contains("NODE_OFFLINE"),
            "expected NODE_OFFLINE in 503 body, got: {body_str}"
        );
    }

    #[tokio::test]
    async fn local_mcp_backend_forwards_validated_profile_header_and_query_and_rejects_invalid() {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

        let captured: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let cap_clone = captured.clone();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            for _ in 0..2 {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = Vec::new();
                let mut tmp = [0u8; 4096];
                let header_end = loop {
                    let n = sock.read(&mut tmp).await.unwrap();
                    if n == 0 {
                        break buf.len();
                    }
                    buf.extend_from_slice(&tmp[..n]);
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        break pos + 4;
                    }
                };
                let head = String::from_utf8_lossy(&buf[..header_end]).into_owned();
                cap_clone.lock().unwrap().push(head);
                let body = r#"{"jsonrpc":"2.0","id":1,"result":{"tools":[]}}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                sock.write_all(resp.as_bytes()).await.unwrap();
            }
        });

        let backend = LocalMcpBackend {
            client: build_loopback_reqwest_client(Duration::from_secs(5)).unwrap(),
            cli_server: Some(format!("http://{addr}")),
            cli_workspace: Some("personal".to_owned()),
            cli_config: None,
            fallback_url: format!("http://{addr}"),
            fallback_token: None,
            tenant_id: "t_acme".to_owned(),
            bootstrap: None,
        };
        let authz = TrustDecision {
            allowed: true,
            effective_subject: "alice@acme.test".to_owned(),
            ..Default::default()
        };

        // 1) Valid X-Escurel-Profile header + ?profile= query forwarded (lowercased, extra query dropped).
        let mut hdrs = BTreeMap::new();
        hdrs.insert("X-Escurel-Profile".to_owned(), "  Personal ".to_owned());
        let r1 = backend
            .forward(
                McpForwardRequest {
                    workspace: "personal".to_owned(),
                    method: "POST".to_owned(),
                    path: "/w/personal/mcp?profile=KnOwLeDgE&untrusted=evil".to_owned(),
                    headers: hdrs,
                    body: br#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#.to_vec(),
                },
                &authz,
            )
            .await
            .expect("valid profile request must forward");
        assert_eq!(r1.status, 200);

        // 2) Bare path without profile stays clean /w/personal/mcp with no profile header.
        let r2 = backend
            .forward(
                McpForwardRequest {
                    workspace: "personal".to_owned(),
                    method: "POST".to_owned(),
                    path: "/w/personal/mcp".to_owned(),
                    headers: BTreeMap::new(),
                    body: br#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#.to_vec(),
                },
                &authz,
            )
            .await
            .expect("bare request must forward");
        assert_eq!(r2.status, 200);

        // 3) Invalid profile values in header or query MUST fail closed with 400 (never reach local server).
        let mut bad_hdrs = BTreeMap::new();
        bad_hdrs.insert("x-escurel-profile".to_owned(), "superadmin".to_owned());
        let bad1 = backend
            .forward(
                McpForwardRequest {
                    workspace: "personal".to_owned(),
                    method: "POST".to_owned(),
                    path: "/w/personal/mcp".to_owned(),
                    headers: bad_hdrs,
                    body: br#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#.to_vec(),
                },
                &authz,
            )
            .await
            .expect_err("invalid X-Escurel-Profile must fail closed");
        assert_eq!(bad1.0, 400);

        let bad2 = backend
            .forward(
                McpForwardRequest {
                    workspace: "personal".to_owned(),
                    method: "POST".to_owned(),
                    path: "/w/personal/mcp?profile=invalid".to_owned(),
                    headers: BTreeMap::new(),
                    body: br#"{"jsonrpc":"2.0","id":4,"method":"tools/list"}"#.to_vec(),
                },
                &authz,
            )
            .await
            .expect_err("invalid ?profile= must fail closed");
        assert_eq!(bad2.0, 400);

        srv.await.unwrap();
        let reqs = captured.lock().unwrap();
        assert_eq!(reqs.len(), 2);
        let first_line = reqs[0].lines().next().unwrap_or("");
        assert!(
            first_line.starts_with("POST /w/personal/mcp?profile=knowledge "),
            "expected validated ?profile=knowledge without untrusted params, got: {first_line}"
        );
        assert!(
            reqs[0]
                .to_ascii_lowercase()
                .contains("x-escurel-profile: personal"),
            "expected lowercased x-escurel-profile: personal header, got:\n{}",
            reqs[0]
        );
        assert!(
            reqs[1]
                .lines()
                .next()
                .unwrap_or("")
                .starts_with("POST /w/personal/mcp "),
            "bare path should stay bare"
        );
        assert!(
            !reqs[1].to_ascii_lowercase().contains("x-escurel-profile:"),
            "bare request must not synthesize x-escurel-profile"
        );
    }
}
