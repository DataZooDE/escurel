//! Shared MCP-over-HTTP + WebSocket transport for [`crate::Client`]
//! and [`crate::AdminClient`].
//!
//! Holds the `reqwest` client, the `<base>/mcp` URL, and the bearer
//! token (in `SecretString` custody). Every typed method on the public
//! clients funnels through [`McpTransport::call`] (raw JSON-RPC) or
//! [`McpTransport::call_typed`] (decode the `result` into an
//! `escurel-types` struct). The live channel is [`McpTransport::live_session`].

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use futures_util::{SinkExt as _, Stream, StreamExt as _};
use secrecy::{ExposeSecret as _, SecretString};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

use crate::error::Error;
use escurel_types::{LiveAck, LiveOp};

/// #569: `reqwest` has no default request timeout — a bare `Client::new()`
/// would let a hung server call block a caller of this SDK forever. 60s is
/// generous for the plain JSON-RPC `call`/`call_typed` methods below (which
/// can legitimately cover slow operations like `search`/`list_instances`
/// over a large corpus); it does NOT apply to [`McpTransport::live_session`],
/// which connects over raw `tokio_tungstenite`, not this `reqwest::Client`.
const REQUEST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);

/// Maximum response body size for MCP JSON-RPC and `/ingest/upload` calls
/// (64 MiB — accommodates base64-encoded 25 MiB `fetch_blob` and `tenant_export`
/// payloads while rejecting unbounded streams).
const MAX_MCP_RESPONSE_BYTES: usize = 64 * 1024 * 1024;

/// Maximum response body size for plain-text control endpoints (`/version`, `/healthz`).
const MAX_TEXT_RESPONSE_BYTES: usize = 4 * 1024 * 1024;

fn format_bearer(token: &SecretString) -> Result<String, Error> {
    let secret = token.expose_secret();
    if secret.is_empty() {
        return Ok(String::new());
    }
    let value = format!("Bearer {secret}");
    // Reject tokens that can't be a legal HTTP header value, to
    // match the old client's `Error::InvalidToken` surface.
    if reqwest::header::HeaderValue::from_str(&value).is_err() {
        return Err(Error::InvalidToken);
    }
    Ok(value)
}

async fn read_text_bounded(resp: reqwest::Response, max_bytes: usize) -> Result<String, Error> {
    escurel_net::read_text_limited_lossy(resp, max_bytes)
        .await
        .map_err(|e| match e {
            escurel_net::BodyReadError::Transport(err) => Error::Transport(err),
            other => Error::Decode(other.to_string()),
        })
}

/// How long [`McpTransport::call`] keeps re-dialling a gateway that is not
/// listening.
///
/// Escurel runs `strategy: Recreate` at `replicaCount: 1` — it holds a
/// single-writer lease on the DuckLake catalog, so a rolling update
/// deadlocks (the replacement cannot boot while the incumbent holds the
/// lease). Every deploy is therefore a short window with no listener, and
/// callers get `Connection refused` rather than a slow response. Observed on
/// lab 2026-09-11: refusals at 18:25:39 and 18:25:43, replacement serving by
/// 18:25:45 — about six seconds, and a user was told the service was
/// unreachable.
///
/// Ten seconds covers that with headroom while keeping a genuinely dead
/// gateway from reading as a hang.
const CONNECT_RETRY_BUDGET: std::time::Duration = std::time::Duration::from_secs(10);

/// Backoff between re-dials. Short: the window closes in seconds, and a
/// re-dial against a closed port costs nothing.
const CONNECT_RETRY_DELAY: std::time::Duration = std::time::Duration::from_millis(250);

/// Whether a `reqwest` failure means **the request never reached the
/// server** — the only failure that is safe to replay.
///
/// `is_connect()` is true when the connection itself was never established.
/// Nothing was sent, so no write can have been applied, and re-dialling is
/// indistinguishable from having dialled a moment later.
///
/// Everything else is deliberately excluded, and the exclusion is the point.
/// A timeout, a dropped response, a body that failed mid-read: the bytes may
/// already have arrived and `promote_draft` or `start_operation` may already
/// have run. Replaying those applies them twice. Widening this predicate by
/// one variant turns every write on this transport into an at-least-once
/// write, silently.
fn never_reached_the_server(e: &reqwest::Error) -> bool {
    if e.is_connect() {
        return true;
    }
    // reqwest reports the connect failure on the SOURCE error when the
    // failure happened while building the connection (hyper wraps it), so
    // walk the chain rather than trusting the top-level flags alone.
    let mut src = std::error::Error::source(e);
    while let Some(e) = src {
        if let Some(re) = e.downcast_ref::<reqwest::Error>()
            && re.is_connect()
        {
            return true;
        }
        if let Some(io) = e.downcast_ref::<std::io::Error>() {
            return matches!(
                io.kind(),
                std::io::ErrorKind::ConnectionRefused
                    | std::io::ErrorKind::ConnectionReset
                    | std::io::ErrorKind::AddrNotAvailable
            );
        }
        src = std::error::Error::source(e);
    }
    false
}

/// Cheap-to-clone transport handle. Wraps an arc-internal
/// `reqwest::Client`, the resolved URLs, and the bearer token.
#[derive(Clone)]
pub(crate) struct McpTransport {
    http: reqwest::Client,
    /// HTTP base, e.g. `http://127.0.0.1:8080` (no trailing slash).
    base: String,
    /// `<base>/mcp`.
    mcp_url: String,
    /// Pre-formatted `Bearer <jwt>` header value; empty when the token
    /// was empty (dev / unauthenticated gateways ignore it).
    bearer: String,
    // Kept in `SecretString` custody for the lifetime of the transport
    // so the token honours the zeroisation contract on drop.
    _token: SecretString,
    next_id: Arc<AtomicI64>,
    /// The run this client is acting for, when it is acting for one.
    ///
    /// Sent as `X-Escurel-Run-Id`, with `X-Request-Id` as
    /// `<run_id>.<seq>`. The gateway already hoists `request_id` to the top
    /// level of its JSON log record, so one grep joins every tool call a run
    /// made to the run itself — which is the question "a run went missing,
    /// where is it?" reduces to. Before this, the runner minted its own
    /// trace id into event provenance and the client sent neither header, so
    /// no gateway line could be joined to a runner line at all.
    run_id: Option<String>,
    /// Optional explicit path to `config.toml` for `[network.proxy]` resolution (falls back to
    /// `ESCUREL_CONFIG` env var and then the OS default config path).
    config_path: Option<std::path::PathBuf>,
}

impl McpTransport {
    /// Tag every subsequent request with the run it belongs to.
    pub(crate) fn set_run_id(&mut self, run_id: impl Into<String>) {
        self.run_id = Some(run_id.into());
    }

    /// Override the `config.toml` path used to load `[network.proxy]` for HTTP and WebSocket calls.
    #[allow(dead_code)]
    pub(crate) fn with_config_path(mut self, path: Option<std::path::PathBuf>) -> Self {
        self.config_path = path;
        if let Ok(opts) =
            escurel_net::OutboundClientOptions::from_effective_config(self.config_path.as_deref())
            && let Ok(http) = escurel_net::build_outbound_client(
                Some(&self.base),
                opts.with_timeout(Some(REQUEST_TIMEOUT)),
            )
        {
            self.http = http;
        }
        self
    }

    /// Derive a transport sharing this transport's pooled `reqwest::Client`
    /// (TCP keep-alive pool, TLS roots, and resolved proxy config) while
    /// replacing only the bearer token. Performs zero disk config reads and
    /// zero `reqwest::Client` rebuilds.
    pub(crate) fn with_bearer(&self, token: SecretString) -> Result<Self, Error> {
        let bearer = format_bearer(&token)?;
        Ok(Self {
            http: self.http.clone(),
            base: self.base.clone(),
            mcp_url: self.mcp_url.clone(),
            bearer,
            _token: token,
            next_id: Arc::clone(&self.next_id),
            run_id: self.run_id.clone(),
            config_path: self.config_path.clone(),
        })
    }

    /// The correlation headers for one outbound request, if this client is
    /// acting for a run. The sequence makes each call individually
    /// addressable while keeping the run prefix greppable.
    fn correlation(&self) -> Option<(String, String)> {
        let run = self.run_id.as_ref()?;
        let seq = self.next_id.load(std::sync::atomic::Ordering::Relaxed);
        Some((run.clone(), format!("{run}.{seq}")))
    }

    /// Replace the total per-request deadline (`None` = no deadline). For the operator calls that
    /// legitimately run for minutes (`migrate_kind` on a tenant with thousands of pages), where the
    /// default would cut the request while the server is still working.
    pub(crate) fn with_timeout(mut self, timeout: Option<std::time::Duration>) -> Self {
        let opts = escurel_net::OutboundClientOptions::from_effective_config_or_default(
            self.config_path.as_deref(),
        )
        .with_timeout(timeout);
        if let Ok(http) = escurel_net::build_outbound_client(Some(&self.base), opts) {
            self.http = http;
        }
        self
    }

    pub(crate) fn new(endpoint: &str, token: SecretString) -> Result<Self, Error> {
        let base = endpoint.trim_end_matches('/').to_owned();
        if !(base.starts_with("http://") || base.starts_with("https://")) {
            return Err(Error::InvalidEndpoint(endpoint.to_owned()));
        }
        let bearer = format_bearer(&token)?;
        let mcp_url = format!("{base}/mcp");
        let opts = escurel_net::OutboundClientOptions::from_effective_config(None)
            .map_err(|e| Error::Decode(format!("proxy config: {e}")))?
            .with_timeout(Some(REQUEST_TIMEOUT));
        let http = escurel_net::build_outbound_client(Some(&base), opts)
            .map_err(|e| Error::Decode(format!("build http client: {e}")))?;
        Ok(Self {
            http,
            base,
            mcp_url,
            bearer,
            _token: token,
            next_id: Arc::new(AtomicI64::new(1)),
            run_id: None,
            config_path: None,
        })
    }

    /// Call an MCP tool and decode the `result` JSON into `T`.
    pub(crate) async fn call_typed<T: serde::de::DeserializeOwned>(
        &self,
        tool: &str,
        arguments: Value,
    ) -> Result<T, Error> {
        let result = self.call(tool, arguments).await?;
        serde_json::from_value(result).map_err(|e| Error::Decode(format!("{tool}: {e}")))
    }

    /// Like [`Self::call`] for the tools whose payload is a REPORT that may say `ok: false` (a pack
    /// rebase with conflicts): the payload is returned whether or not the gateway flagged it.
    pub(crate) async fn call_outcome(&self, tool: &str, arguments: Value) -> Result<Value, Error> {
        let result = self.call_result(tool, arguments).await?;
        Ok(escurel_types::call_result::payload_of(&result))
    }

    /// Like [`Self::call_typed`] for the tools whose RESPONSE TYPE models `ok`/`issues` itself (the
    /// write family and `validate`): a refusal is the typed response with `ok: false`, which callers
    /// already branch on, not an `Err`.
    pub(crate) async fn call_typed_outcome<T: serde::de::DeserializeOwned>(
        &self,
        tool: &str,
        arguments: Value,
    ) -> Result<T, Error> {
        let result = self.call_result(tool, arguments).await?;
        serde_json::from_value(escurel_types::call_result::payload_of(&result))
            .map_err(|e| Error::Decode(format!("{tool}: {e}")))
    }

    /// Low-level JSON-RPC `tools/call` driver. Returns the tool's
    /// payload, or maps the JSON-RPC error envelope to
    /// [`Error::JsonRpc`] and a non-success HTTP status to
    /// [`Error::Http`].
    ///
    /// The gateway MCP-shapes a `tools/call` success into a spec
    /// `CallToolResult` (`{content, structuredContent, isError}`); we
    /// unwrap `structuredContent` (the raw payload) when present so
    /// every typed/raw consumer sees the payload directly, falling back
    /// to the whole `result` for back-compat with any non-wrapped shape.
    pub(crate) async fn call(&self, tool: &str, arguments: Value) -> Result<Value, Error> {
        let result = self.call_result(tool, arguments).await?;
        // A refusal is an error here, never a payload: see `Error::Refused`.
        escurel_types::call_result::unwrap_call_result(result).map_err(Error::Refused)
    }

    /// The whole `CallToolResult` (`{content, structuredContent, isError}`), unopened. Everything
    /// that reads a payload goes through [`Self::call`] or [`Self::call_typed_outcome`].
    async fn call_result(&self, tool: &str, arguments: Value) -> Result<Value, Error> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let envelope = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": { "name": tool, "arguments": arguments },
        });
        // Re-dial while the gateway is not listening — a deploy window, not a
        // failure. Only a connection that was never established is replayed;
        // see `never_reached_the_server`.
        //
        // It SAYS so, both when it starts waiting and when the gateway comes
        // back. A silent retry cannot be verified where it matters: across a
        // real deploy, a working retry and a restart that never overlapped a
        // call leave identical logs, and the only evidence available is an
        // absence of failure. `waited_ms` on recovery is what tells an
        // operator whether the budget is sized for their rollout.
        let began = std::time::Instant::now();
        let deadline = began + CONNECT_RETRY_BUDGET;
        let mut waiting = false;
        let resp = loop {
            let mut req = self.http.post(&self.mcp_url).json(&envelope);
            if !self.bearer.is_empty() {
                req = req.header("authorization", &self.bearer);
            }
            if let Some((run, request)) = self.correlation() {
                req = req
                    .header("x-escurel-run-id", run)
                    .header("x-request-id", request);
            }
            match req.send().await {
                Ok(resp) => {
                    if waiting {
                        tracing::info!(
                            tool,
                            waited_ms = began.elapsed().as_millis() as u64,
                            "escurel gateway came back; the call went through"
                        );
                    }
                    break resp;
                }
                Err(e) if never_reached_the_server(&e) && std::time::Instant::now() < deadline => {
                    if !waiting {
                        waiting = true;
                        tracing::warn!(
                            tool,
                            budget_ms = CONNECT_RETRY_BUDGET.as_millis() as u64,
                            "escurel gateway is not listening; re-dialling \
                             (a restart is stop-first, so this is expected \
                             during a deploy)"
                        );
                    }
                    tokio::time::sleep(CONNECT_RETRY_DELAY).await;
                }
                Err(e) => {
                    if waiting {
                        tracing::warn!(
                            tool,
                            waited_ms = began.elapsed().as_millis() as u64,
                            "escurel gateway did not come back within the \
                             re-dial budget; giving up"
                        );
                    }
                    return Err(e.into());
                }
            }
        };
        let status = resp.status();
        let body_text = read_text_bounded(resp, MAX_MCP_RESPONSE_BYTES).await?;
        if !status.is_success() {
            return Err(Error::Http {
                status: status.as_u16(),
                body: body_text,
            });
        }
        let body: Value =
            serde_json::from_str(&body_text).map_err(|e| Error::Decode(e.to_string()))?;
        if let Some(err) = body.get("error") {
            let code = err.get("code").and_then(Value::as_i64).unwrap_or(0);
            let message = err
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            // Typed refusals carry `error.data = {code, retryable, …}` —
            // the stable app-level code the docs tell callers to branch
            // on. Surface both instead of dropping them at the boundary.
            let data = err.get("data");
            let data_code = data
                .and_then(|d| d.get("code"))
                .and_then(Value::as_str)
                .map(str::to_owned);
            let retryable = data
                .and_then(|d| d.get("retryable"))
                .and_then(Value::as_bool);
            return Err(Error::JsonRpc {
                code,
                message,
                data_code,
                retryable,
                data: data.cloned().map(Box::new),
            });
        }
        let result = body.get("result").cloned().ok_or_else(|| {
            Error::Decode(format!("response missing `result` field: {body_text}"))
        })?;
        Ok(result)
    }

    /// GET a plain-text endpoint relative to the base (e.g.
    /// `/version`, `/healthz`). Carries the bearer if set. Used by the
    /// admin `health` synthesis, since the MCP surface has no `health`
    /// tool.
    pub(crate) async fn get_text(&self, path: &str) -> Result<String, Error> {
        let url = format!("{}{}", self.base, path);
        let mut req = self.http.get(&url);
        if !self.bearer.is_empty() {
            req = req.header("authorization", &self.bearer);
            if let Some((run, request)) = self.correlation() {
                req = req
                    .header("x-escurel-run-id", run)
                    .header("x-request-id", request);
            }
        }
        let resp = req.send().await?;
        let status = resp.status();
        let body = read_text_bounded(resp, MAX_TEXT_RESPONSE_BYTES).await?;
        if !status.is_success() {
            return Err(Error::Http {
                status: status.as_u16(),
                body,
            });
        }
        Ok(body)
    }

    /// POST a JSON body to an endpoint relative to the base (e.g.
    /// `/ingest/upload`) and decode the JSON response. Carries the
    /// bearer if set. Used by the non-MCP HTTP surfaces the JSON-RPC
    /// `call` path can't reach.
    pub(crate) async fn post_json(&self, path: &str, body: Value) -> Result<Value, Error> {
        let url = format!("{}{}", self.base, path);
        let mut req = self.http.post(&url).json(&body);
        if !self.bearer.is_empty() {
            req = req.header("authorization", &self.bearer);
            if let Some((run, request)) = self.correlation() {
                req = req
                    .header("x-escurel-run-id", run)
                    .header("x-request-id", request);
            }
        }
        let resp = req.send().await?;
        let status = resp.status();
        let text = read_text_bounded(resp, MAX_MCP_RESPONSE_BYTES).await?;
        if !status.is_success() {
            return Err(Error::Http {
                status: status.as_u16(),
                body: text,
            });
        }
        serde_json::from_str(&text).map_err(|e| Error::Decode(e.to_string()))
    }

    /// Open the `/ws` live-session channel and drive it with `ops`.
    /// Sends a `hello` for the first op's session, forwards each op as
    /// `{type:"op", op:<base64>}`, and yields a [`LiveAck`] per
    /// `op_ack` frame.
    pub(crate) async fn live_session<S>(
        &self,
        ops: S,
    ) -> Result<impl Stream<Item = Result<LiveAck, Error>>, Error>
    where
        S: Stream<Item = LiveOp> + Send + 'static,
    {
        let ws_url = self.ws_url();
        let mut request = ws_url
            .into_client_request()
            .map_err(|e| Error::LiveSession(format!("build ws request: {e}")))?;
        if !self.bearer.is_empty() {
            let value = reqwest::header::HeaderValue::from_str(&self.bearer)
                .map_err(|_| Error::InvalidToken)?;
            request.headers_mut().insert(
                "authorization",
                http_header_value(value.as_bytes())
                    .map_err(|e| Error::LiveSession(format!("auth header: {e}")))?,
            );
        }
        let proxy_cfg =
            escurel_net::load_effective_proxy_config(self.config_path.as_deref(), None, None)
                .map_err(|e| Error::LiveSession(format!("proxy config: {e}")))?;
        let (stream, _resp) =
            escurel_net::connect_ws_with_proxy(request, &proxy_cfg, REQUEST_TIMEOUT)
                .await
                .map_err(|e| Error::LiveSession(format!("ws connect: {e}")))?;
        let (mut writer, mut reader) = stream.split();

        // The output channel the caller's stream reads from.
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<Result<LiveAck, Error>>();

        tokio::spawn(async move {
            futures_util::pin_mut!(ops);
            let mut said_hello = false;
            while let Some(op) = ops.next().await {
                // First op carries the session id we attach to.
                if !said_hello {
                    let hello = json!({ "type": "hello", "session": op.session });
                    if writer.send(Message::Text(hello.to_string())).await.is_err() {
                        let _ = tx.send(Err(Error::LiveSession("ws send hello failed".to_owned())));
                        return;
                    }
                    said_hello = true;
                    // The first LiveOp may be a bare attach (empty op);
                    // skip forwarding it as an op frame in that case.
                    if op.op.is_empty() {
                        continue;
                    }
                }
                let frame = json!({ "type": "op", "op": B64.encode(&op.op) });
                if writer.send(Message::Text(frame.to_string())).await.is_err() {
                    let _ = tx.send(Err(Error::LiveSession("ws send op failed".to_owned())));
                    return;
                }
                // Read frames until we get the matching op_ack (or error).
                match read_ack(&mut reader).await {
                    Ok(Some(ack)) => {
                        if tx.send(Ok(ack)).is_err() {
                            return;
                        }
                    }
                    Ok(None) => return,
                    Err(e) => {
                        let _ = tx.send(Err(e));
                        return;
                    }
                }
            }
            // Caller's op stream ended — close politely.
            let close = json!({ "type": "close", "commit": true });
            let _ = writer.send(Message::Text(close.to_string())).await;
        });

        Ok(tokio_stream_from(rx))
    }

    fn ws_url(&self) -> String {
        let trimmed = self
            .base
            .strip_prefix("http://")
            .or_else(|| self.base.strip_prefix("https://"))
            .unwrap_or(&self.base);
        let scheme = if self.base.starts_with("https://") {
            "wss"
        } else {
            "ws"
        };
        format!("{scheme}://{trimmed}/ws")
    }
}

/// Read WS frames until an `op_ack` (→ `Some(ack)`), a `closed`
/// (→ `None`), or an `error` frame (→ `Err`). Other frame types
/// (presence, etc.) are skipped.
async fn read_ack<R>(reader: &mut R) -> Result<Option<LiveAck>, Error>
where
    R: Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    while let Some(msg) = reader.next().await {
        let msg = msg.map_err(|e| Error::LiveSession(format!("ws recv: {e}")))?;
        let text = match msg {
            Message::Text(t) => t,
            Message::Binary(b) => String::from_utf8_lossy(&b).into_owned(),
            Message::Close(_) => return Ok(None),
            _ => continue,
        };
        let v: Value = match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(_) => continue,
        };
        match v.get("type").and_then(Value::as_str) {
            Some("op_ack") => {
                return Ok(Some(LiveAck {
                    session: str_field(&v, "session"),
                    merged_version: str_field(&v, "merged_version"),
                    content: str_field(&v, "content"),
                    issues: Vec::new(),
                }));
            }
            Some("closed") => return Ok(None),
            Some("error") => {
                let code = v.get("code").and_then(Value::as_str).unwrap_or_default();
                let message = v.get("message").and_then(Value::as_str).unwrap_or_default();
                return Err(Error::LiveSession(format!("{code}: {message}")));
            }
            _ => continue,
        }
    }
    Ok(None)
}

fn str_field(v: &Value, k: &str) -> String {
    v.get(k)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or_default()
}

fn http_header_value(
    bytes: &[u8],
) -> Result<tokio_tungstenite::tungstenite::http::HeaderValue, String> {
    tokio_tungstenite::tungstenite::http::HeaderValue::from_bytes(bytes).map_err(|e| e.to_string())
}

/// Wrap an mpsc receiver as a `Stream`. Avoids depending on
/// `tokio-stream` for the one wrapper we need.
fn tokio_stream_from<T>(mut rx: tokio::sync::mpsc::UnboundedReceiver<T>) -> impl Stream<Item = T> {
    futures_util::stream::poll_fn(move |cx| rx.poll_recv(cx))
}

impl crate::Client {
    /// Derive a client sharing this client's pooled HTTP transport (TCP
    /// keep-alive pool, TLS roots, and resolved proxy config) while
    /// authenticating subsequent requests with `token`.
    ///
    /// Performs zero disk config reloads and zero `reqwest::Client` rebuilds.
    ///
    /// # Errors
    /// - [`Error::InvalidToken`] if `token` contains bytes that are not legal
    ///   in an HTTP header value.
    pub fn with_bearer(&self, token: SecretString) -> Result<Self, Error> {
        Ok(Self {
            transport: self.transport.with_bearer(token)?,
        })
    }
}
