//! Pure-Rust HTTP/MCP and ingest upload client (Android-safe, zero OpenSSL).
//!
//! Uses `reqwest` with `rustls-tls-webpki-roots` only, disables redirects,
//! enforces strict URL validation (`https://` or loopback `http://`), and
//! redacts bearer tokens from every returned error.

use std::fmt;
use std::net::IpAddr;
use std::time::Duration;

use reqwest::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE, HeaderValue};
use reqwest::redirect::Policy;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

const MAX_ERROR_SNIPPET_CHARS: usize = 512;

/// Redacted error returned by [`EscurelHttpClient`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HttpMcpError {
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
}

impl HttpMcpError {
    fn new(message: impl AsRef<str>, code: Option<String>, token: Option<&str>) -> Self {
        Self::with_status(message, code, None, token)
    }

    fn with_status(
        message: impl AsRef<str>,
        code: Option<String>,
        status: Option<u16>,
        token: Option<&str>,
    ) -> Self {
        Self {
            message: redact_token(message.as_ref(), token),
            code: code.map(|c| redact_token(&c, token)),
            status,
        }
    }

    fn msg(message: impl AsRef<str>, token: Option<&str>) -> Self {
        Self::new(message, None, token)
    }
}

impl fmt::Display for HttpMcpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for HttpMcpError {}

/// Timeout and response-size limits for [`EscurelHttpClient`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EscurelHttpClientConfig {
    pub connect_timeout: Duration,
    pub request_timeout: Duration,
    pub max_response_bytes: usize,
}

impl Default for EscurelHttpClientConfig {
    fn default() -> Self {
        Self {
            connect_timeout: Duration::from_secs(5),
            request_timeout: Duration::from_secs(30),
            max_response_bytes: 16 * 1024 * 1024,
        }
    }
}

/// Direct upload payload for `POST /ingest/upload` (matches `escurel-server::IngestUploadRequest`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IngestUploadPayload {
    pub bytes: Vec<u8>,
    pub filename: String,
    pub mime: String,
    pub event_id: String,
    pub title: Option<String>,
    pub label_skill: Option<String>,
}

/// Pure-Rust HTTP client for Escurel MCP JSON-RPC and `POST /ingest/upload`.
#[derive(Debug, Clone)]
pub struct EscurelHttpClient {
    client: reqwest::Client,
    config: EscurelHttpClientConfig,
}

fn split_authority_and_path(rest: &str) -> (&str, &str) {
    match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, ""),
    }
}

fn parse_authority_host_port(authority: &str) -> Result<(&str, Option<u16>), String> {
    if authority.is_empty() {
        return Err("gateway URL is missing host".to_owned());
    }
    if authority.contains('@') {
        return Err("gateway URL must not contain userinfo (user@host)".to_owned());
    }
    let (host, port_opt) = if let Some(after_bracket) = authority.strip_prefix('[') {
        let Some((ipv6, tail)) = after_bracket.split_once(']') else {
            return Err("malformed IPv6 host in gateway URL".to_owned());
        };
        let port = if tail.is_empty() {
            None
        } else if let Some(p) = tail.strip_prefix(':') {
            Some(p)
        } else {
            return Err("malformed authority in gateway URL".to_owned());
        };
        (ipv6, port)
    } else if let Some((h, p)) = authority.rsplit_once(':') {
        if h.contains(':') {
            return Err("IPv6 host must be enclosed in brackets".to_owned());
        }
        (h, Some(p))
    } else {
        (authority, None)
    };
    if host.is_empty() {
        return Err("gateway URL is missing host".to_owned());
    }
    let port = match port_opt {
        Some(p) => {
            let parsed: u16 = p
                .parse()
                .map_err(|_| "invalid port number in gateway URL".to_owned())?;
            if parsed == 0 {
                return Err("port number must be > 0 in gateway URL".to_owned());
            }
            Some(parsed)
        }
        None => None,
    };
    Ok((host, port))
}

/// Strictly validate a gateway base URL.
///
/// - Allows `https://` for any valid host (optional port and path prefix).
/// - Allows `http://` only for loopback hosts (`127.0.0.1`, `[::1]`, `localhost`).
/// - Rejects empty host, userinfo (`user@host`), whitespace, control characters, query, and fragment.
pub fn validate_gateway_url(raw: &str) -> Result<String, String> {
    if raw.chars().any(char::is_control) {
        return Err(
            "gateway URL must not contain whitespace, control characters, backslashes, query, or fragment"
                .to_owned(),
        );
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("gateway URL must not be empty".to_owned());
    }
    if trimmed
        .chars()
        .any(|c| c.is_whitespace() || c == '?' || c == '#' || c == '\\')
    {
        return Err(
            "gateway URL must not contain whitespace, control characters, backslashes, query, or fragment"
                .to_owned(),
        );
    }

    let (is_https, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        (false, r)
    } else {
        return Err("gateway URL must start with https:// (or loopback http://)".to_owned());
    };

    let (authority, path_prefix) = split_authority_and_path(rest);
    let (host, _port) = parse_authority_host_port(authority)?;

    if !is_https {
        let is_loopback = host.eq_ignore_ascii_case("localhost")
            || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback());
        if !is_loopback {
            return Err(
                "plain http:// gateway URLs are only allowed for loopback hosts (127.0.0.1, [::1], localhost)"
                    .to_owned(),
            );
        }
    }

    let clean_path = path_prefix.trim_end_matches('/');
    let scheme = if is_https { "https" } else { "http" };
    Ok(format!("{scheme}://{authority}{clean_path}"))
}

/// Strictly validate a workspace path segment (`[a-zA-Z0-9_-]+`).
pub fn validate_workspace_segment(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("workspace name must not be empty".to_owned());
    }
    if !name
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(format!("invalid workspace name: {name:?}"));
    }
    Ok(())
}

/// Encode bytes using RFC 4648 standard padded base64 (matches `escurel-server`'s `bytes_b64`).
fn encode_base64_standard(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 {
            u32::from(chunk[1])
        } else {
            0
        };
        let b2 = if chunk.len() > 2 {
            u32::from(chunk[2])
        } else {
            0
        };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Sanitize a filename for safe display or header metadata (strip path separators and control chars).
#[must_use]
pub fn sanitize_filename(raw: &str) -> String {
    let tail = raw
        .split(['/', '\\'])
        .rfind(|seg| !seg.trim().is_empty())
        .unwrap_or("");
    let cleaned: String = tail
        .chars()
        .filter(|c| !c.is_control() && *c != '"')
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        "upload.bin".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Redact `token` (if non-empty) from `text`.
#[must_use]
pub fn redact_token(text: &str, token: Option<&str>) -> String {
    match token.map(str::trim).filter(|t| !t.is_empty()) {
        Some(secret) => text.replace(secret, "[REDACTED]"),
        None => text.to_owned(),
    }
}

fn truncate_snippet(text: &str) -> String {
    let trimmed = text.trim();
    match trimmed.char_indices().nth(MAX_ERROR_SNIPPET_CHARS) {
        Some((idx, _)) => format!("{}...", &trimmed[..idx]),
        None => trimmed.to_owned(),
    }
}

fn extract_sse_json_value(body: &str) -> Result<Value, String> {
    let mut last_json: Option<Value> = None;
    let normalized = body.replace("\r\n", "\n");
    for block in normalized.split("\n\n") {
        let mut data_lines = Vec::new();
        for line in block.lines() {
            if let Some(rest) = line.strip_prefix("data:") {
                data_lines.push(rest.trim_start());
            }
        }
        if data_lines.is_empty() {
            continue;
        }
        let payload = data_lines.join("\n");
        let parsed: Value = serde_json::from_str(&payload)
            .map_err(|e| format!("invalid JSON inside SSE MCP event: {e}"))?;
        if parsed.get("result").is_some() || parsed.get("error").is_some() {
            return Ok(parsed);
        }
        last_json = Some(parsed);
    }
    last_json.ok_or_else(|| "SSE MCP response contained no JSON-RPC data event".to_owned())
}

fn extract_jsonrpc_error(envelope: &Value, token: Option<&str>) -> Option<HttpMcpError> {
    // Only treat `error` as a JSON-RPC error when it is an object; REST auth
    // bodies like `{"error":"unauthorized","message":"..."}` must keep their HTTP status.
    let err_val = envelope.get("error").filter(|v| v.is_object())?;
    let rpc_code = err_val
        .get("code")
        .and_then(Value::as_i64)
        .map(|c| format!(" ({c})"))
        .unwrap_or_default();
    let message = err_val
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("unknown MCP error");
    let data_code = err_val
        .pointer("/data/code")
        .and_then(Value::as_str)
        .map(str::to_owned);
    Some(HttpMcpError::new(
        format!("MCP error{rpc_code}: {message}"),
        data_code,
        token,
    ))
}

fn build_bearer_header(token: Option<&str>) -> Result<Option<HeaderValue>, HttpMcpError> {
    let Some(raw) = token.map(str::trim).filter(|t| !t.is_empty()) else {
        return Ok(None);
    };
    if raw.chars().any(char::is_control) {
        return Err(HttpMcpError::msg(
            "bearer token must not contain control characters",
            None,
        ));
    }
    let val = HeaderValue::from_str(&format!("Bearer {raw}")).map_err(|_| {
        HttpMcpError::msg("bearer token contains invalid HTTP header characters", None)
    })?;
    Ok(Some(val))
}

fn build_endpoint_url(
    base_url: &str,
    workspace: Option<&str>,
    suffix: &str,
    token: Option<&str>,
) -> Result<String, HttpMcpError> {
    let clean_base = validate_gateway_url(base_url).map_err(|e| HttpMcpError::msg(e, token))?;
    match workspace.map(str::trim).filter(|w| !w.is_empty()) {
        Some(ws) => {
            validate_workspace_segment(ws).map_err(|e| HttpMcpError::msg(e, token))?;
            Ok(format!("{clean_base}/w/{ws}{suffix}"))
        }
        None => Ok(format!("{clean_base}{suffix}")),
    }
}

/// Validated response returned by `POST /w/<ws>/pair/exchange` or `/pair/refresh`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairingExchangeResponse {
    pub id: Option<String>,
    pub label: Option<String>,
    pub workspace: String,
    pub role: String,
    pub expires_at_unix: u64,
    pub token: String,
    pub refresh_supported: bool,
    pub owner_node: Option<String>,
    pub owner_signing_pubkey_b64: Option<String>,
    pub hpke_public_key_b64: Option<String>,
    pub hpke_thumbprint: Option<String>,
}

/// Response returned by `GET /w/<ws>/sync/delta`.
#[derive(Debug, Clone, PartialEq)]
pub struct SyncDeltaResponse {
    pub workspace: String,
    pub acl_epoch: u64,
    pub events: Vec<Value>,
    pub removed_event_ids: Vec<String>,
    pub next_cursor: String,
    pub has_more: bool,
}

/// Error returned by [`EscurelHttpClient::fetch_sync_delta`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeltaError {
    Unauthorized(String),
    Forbidden(String),
    CursorExpired(String),
    Transport(String),
}

fn validate_pairing_token_response(
    parsed: &Value,
    expected_workspace: &str,
    redact_secret: Option<&str>,
) -> Result<PairingExchangeResponse, HttpMcpError> {
    let resp_ws = parsed
        .get("workspace")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if resp_ws != expected_workspace.trim() {
        return Err(HttpMcpError::msg(
            "pairing exchange response workspace mismatch",
            redact_secret,
        ));
    }
    let resp_role = parsed
        .get("role")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if resp_role != "device" {
        return Err(HttpMcpError::msg(
            "pairing exchange response returned unexpected role",
            redact_secret,
        ));
    }
    let expires_at = parsed
        .get("expires_at_unix")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let now_unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    if expires_at <= now_unix {
        return Err(HttpMcpError::msg(
            "pairing exchange response returned missing or expired token",
            redact_secret,
        ));
    }
    let token = parsed
        .get("token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            HttpMcpError::msg("pairing exchange response missing token", redact_secret)
        })?;
    if token.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(HttpMcpError::msg(
            "pairing exchange response returned malformed token",
            redact_secret,
        ));
    }
    let opt_str = |k: &str| {
        parsed
            .get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    Ok(PairingExchangeResponse {
        id: opt_str("id"),
        label: opt_str("label"),
        workspace: resp_ws.to_owned(),
        role: resp_role.to_owned(),
        expires_at_unix: expires_at,
        token: token.to_owned(),
        refresh_supported: parsed
            .get("refresh_supported")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        owner_node: opt_str("owner_node"),
        owner_signing_pubkey_b64: opt_str("owner_signing_pubkey_b64"),
        hpke_public_key_b64: opt_str("hpke_public_key_b64"),
        hpke_thumbprint: opt_str("hpke_thumbprint"),
    })
}

impl EscurelHttpClient {
    pub fn new() -> Result<Self, HttpMcpError> {
        Self::with_config(EscurelHttpClientConfig::default())
    }

    pub fn with_config(config: EscurelHttpClientConfig) -> Result<Self, HttpMcpError> {
        Self::with_config_and_ca(config, None)
    }

    pub fn with_config_and_ca(
        config: EscurelHttpClientConfig,
        ca_bundle_override: Option<&std::path::Path>,
    ) -> Result<Self, HttpMcpError> {
        let ca_opt = ca_bundle_override
            .map(std::path::PathBuf::from)
            .or_else(|| crate::gateway_client::resolve_debug_ca_bundle_path(None));
        let proxy_cfg = escurel_net::load_effective_proxy_config(None, None, ca_opt.as_deref())
            .map_err(|e| HttpMcpError::msg(format!("invalid proxy configuration: {e}"), None))?;
        let client = escurel_net::build_multi_url_reqwest_client(
            &proxy_cfg,
            Some(config.request_timeout),
            config.connect_timeout,
            Policy::none(),
        )
        .map_err(|e| HttpMcpError::msg(format!("failed to build HTTP client: {e}"), None))?;
        Ok(Self { client, config })
    }

    async fn read_bounded_text(
        &self,
        mut response: reqwest::Response,
        token: Option<&str>,
    ) -> Result<(reqwest::StatusCode, String, String), HttpMcpError> {
        let status = response.status();
        let content_type = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();

        if let Some(len) = response.content_length()
            && len > self.config.max_response_bytes as u64
        {
            return Err(HttpMcpError::with_status(
                format!(
                    "response body ({len} bytes) exceeds limit ({} bytes)",
                    self.config.max_response_bytes
                ),
                None,
                Some(status.as_u16()),
                token,
            ));
        }

        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|e| {
            HttpMcpError::with_status(
                format!("failed reading HTTP response: {e}"),
                None,
                Some(status.as_u16()),
                token,
            )
        })? {
            if bytes.len().saturating_add(chunk.len()) > self.config.max_response_bytes {
                return Err(HttpMcpError::with_status(
                    format!(
                        "response body exceeds limit ({} bytes)",
                        self.config.max_response_bytes
                    ),
                    None,
                    Some(status.as_u16()),
                    token,
                ));
            }
            bytes.extend_from_slice(&chunk);
        }
        let body = String::from_utf8_lossy(&bytes).into_owned();
        Ok((status, content_type, body))
    }

    /// Exchange a single-use QR pairing code for a scoped, expiring companion bearer token.
    pub async fn exchange_pairing_code(
        &self,
        base_url: &str,
        workspace: &str,
        code: &str,
        label: Option<&str>,
    ) -> Result<String, HttpMcpError> {
        let resp = self
            .exchange_pairing_code_with_proof(base_url, workspace, code, label, None)
            .await?;
        Ok(resp.token)
    }

    /// Exchange a single-use QR pairing code with optional ES256 device proof-of-possession.
    pub async fn exchange_pairing_code_with_proof(
        &self,
        base_url: &str,
        workspace: &str,
        code: &str,
        label: Option<&str>,
        device_key: Option<&crate::device_keys::DeviceSigningKeypair>,
    ) -> Result<PairingExchangeResponse, HttpMcpError> {
        self.exchange_pairing_code_with_proof_and_pin(
            base_url, workspace, code, label, device_key, None,
        )
        .await
    }

    /// Exchange a single-use QR pairing code with ES256 PoP and optional QR owner-key thumbprint pin (`ok=`).
    pub async fn exchange_pairing_code_with_proof_and_pin(
        &self,
        base_url: &str,
        workspace: &str,
        code: &str,
        label: Option<&str>,
        device_key: Option<&crate::device_keys::DeviceSigningKeypair>,
        expected_owner_key_thumbprint: Option<&str>,
    ) -> Result<PairingExchangeResponse, HttpMcpError> {
        let url = build_endpoint_url(base_url, Some(workspace), "/pair/exchange", Some(code))?;
        let mut payload = Map::new();
        payload.insert("code".to_owned(), Value::String(code.to_owned()));
        if let Some(lbl) = label.map(str::trim).filter(|s| !s.is_empty()) {
            payload.insert("label".to_owned(), Value::String(lbl.to_owned()));
        }
        if let Some(kp) = device_key {
            let now_unix = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let nonce = uuid::Uuid::new_v4().simple().to_string();
            let sig = kp.sign_exchange_proof(code, workspace, now_unix, &nonce);
            payload.insert(
                "device_pubkey_b64".to_owned(),
                Value::String(kp.public_key_b64()),
            );
            payload.insert("pop_timestamp_unix".to_owned(), Value::from(now_unix));
            payload.insert("pop_nonce".to_owned(), Value::String(nonce));
            payload.insert("pop_signature_b64".to_owned(), Value::String(sig));
        }
        let response = self
            .client
            .post(&url)
            .header(ACCEPT, "application/json")
            .json(&Value::Object(payload))
            .send()
            .await
            .map_err(|e| {
                HttpMcpError::msg(format!("pairing exchange request failed: {e}"), Some(code))
            })?;
        let (status, _ct, body) = self.read_bounded_text(response, Some(code)).await?;
        let parsed: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        if !status.is_success() {
            let msg = parsed
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("pairing code exchange rejected");
            let err_code = parsed
                .get("error")
                .and_then(Value::as_str)
                .map(str::to_owned);
            return Err(HttpMcpError::with_status(
                format!("{msg} (HTTP {})", status.as_u16()),
                err_code,
                Some(status.as_u16()),
                Some(code),
            ));
        }
        let validated = validate_pairing_token_response(&parsed, workspace, Some(code))?;
        if device_key.is_some()
            && (!validated.refresh_supported
                || validated.owner_node.is_none()
                || validated.owner_signing_pubkey_b64.is_none())
        {
            return Err(HttpMcpError::msg(
                "pairing exchange response downgraded or missing pinned owner keys",
                Some(code),
            ));
        }
        if let Some(expected_fp) = expected_owner_key_thumbprint
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let Some(ref actual_pub) = validated.owner_signing_pubkey_b64 else {
                return Err(HttpMcpError::msg(
                    "pairing exchange response missing owner signing key required by QR pin",
                    Some(code),
                ));
            };
            let actual_fp = crate::device_keys::sha256_hex(actual_pub.as_bytes());
            if !actual_fp.eq_ignore_ascii_case(expected_fp) {
                return Err(HttpMcpError::msg(
                    "pairing exchange owner signing key does not match QR thumbprint",
                    Some(code),
                ));
            }
        }
        Ok(validated)
    }

    /// Refresh a key-bound device's short-lived token using an ES256 PoP signature.
    pub async fn refresh_device_token(
        &self,
        base_url: &str,
        workspace: &str,
        device_id: &str,
        device_key: &crate::device_keys::DeviceSigningKeypair,
    ) -> Result<PairingExchangeResponse, HttpMcpError> {
        let url = build_endpoint_url(base_url, Some(workspace), "/pair/refresh", None)?;
        let now_unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let nonce = uuid::Uuid::new_v4().simple().to_string();
        let sig = device_key.sign_refresh_proof(device_id, workspace, now_unix, &nonce);
        let payload = serde_json::json!({
            "device_id": device_id,
            "timestamp_unix": now_unix,
            "nonce": nonce,
            "signature_b64": sig,
        });
        let response = self
            .client
            .post(&url)
            .header(ACCEPT, "application/json")
            .json(&payload)
            .send()
            .await
            .map_err(|e| {
                HttpMcpError::msg(format!("token refresh failed: {}", e.without_url()), None)
            })?;
        let status = response.status();
        // Classify HTTP 401/403 immediately before reading any body bytes so a stalled
        // error body can never convert a rejection into a cache-eligible transport timeout.
        if matches!(status.as_u16(), 401 | 403) {
            return Err(HttpMcpError::with_status(
                format!("token refresh rejected (HTTP {})", status.as_u16()),
                None,
                Some(status.as_u16()),
                None,
            ));
        }
        let (status, _ct, body) = self.read_bounded_text(response, None).await?;
        let parsed: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        if !status.is_success() {
            let msg = parsed
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("token refresh rejected");
            return Err(HttpMcpError::with_status(
                format!("{msg} (HTTP {})", status.as_u16()),
                None,
                Some(status.as_u16()),
                None,
            ));
        }
        validate_pairing_token_response(&parsed, workspace, None)
    }

    /// Notify the desktop that a QR pairing link was opened (`ready` -> `scanned`).
    pub async fn claim_pairing_code(
        &self,
        base_url: &str,
        workspace: &str,
        code: &str,
    ) -> Result<(), HttpMcpError> {
        let url = build_endpoint_url(base_url, Some(workspace), "/pair/claim", Some(code))?;
        let response = self
            .client
            .post(&url)
            .header(ACCEPT, "application/json")
            .json(&serde_json::json!({ "code": code }))
            .send()
            .await
            .map_err(|e| HttpMcpError::msg(format!("pairing claim failed: {e}"), Some(code)))?;
        let (status, _ct, _body) = self.read_bounded_text(response, Some(code)).await?;
        if !status.is_success() {
            return Err(HttpMcpError::msg(
                format!("pairing claim rejected (HTTP {})", status.as_u16()),
                Some(code),
            ));
        }
        Ok(())
    }

    /// Poll admin-only pairing session status (`GET /w/<ws>/pair/status/<id>`).
    pub async fn get_pair_status(
        &self,
        base_url: &str,
        workspace: &str,
        id: &str,
        bearer: &str,
    ) -> Result<Value, HttpMcpError> {
        let trimmed_id = id.trim();
        validate_workspace_segment(trimmed_id)
            .map_err(|e| HttpMcpError::msg(format!("invalid pairing id: {e}"), Some(bearer)))?;
        let suffix = format!("/pair/status/{trimmed_id}");
        let url = build_endpoint_url(base_url, Some(workspace), &suffix, Some(bearer))?;
        let auth_header = build_bearer_header(Some(bearer))?;
        let mut req = self.client.get(&url).header(ACCEPT, "application/json");
        if let Some(val) = auth_header {
            req = req.header(AUTHORIZATION, val);
        }
        let response = req.send().await.map_err(|e| {
            HttpMcpError::msg(format!("pair status request failed: {e}"), Some(bearer))
        })?;
        let (status, _ct, body) = self.read_bounded_text(response, Some(bearer)).await?;
        if !status.is_success() {
            return Err(HttpMcpError::msg(
                format!("pair status rejected (HTTP {})", status.as_u16()),
                Some(bearer),
            ));
        }
        serde_json::from_str(&body)
            .map_err(|_| HttpMcpError::msg("invalid pair status JSON", Some(bearer)))
    }

    /// Fetch workspace-scoped recoverable delta events (`GET /w/<ws>/sync/delta`).
    /// Returns typed [`DeltaError`] variants without leaking URLs/epochs into errors.
    pub async fn fetch_sync_delta(
        &self,
        base_url: &str,
        workspace: &str,
        token: &str,
        since_cursor: Option<&str>,
        limit: usize,
    ) -> Result<SyncDeltaResponse, DeltaError> {
        let url = build_endpoint_url(base_url, Some(workspace), "/sync/delta", Some(token))
            .map_err(|e| DeltaError::Transport(e.message))?;
        let mut params = vec![("limit", limit.clamp(1, 200).to_string())];
        if let Some(cur) = since_cursor.map(str::trim).filter(|s| !s.is_empty()) {
            params.push(("since_cursor", cur.to_owned()));
        }
        let auth_header =
            build_bearer_header(Some(token)).map_err(|e| DeltaError::Transport(e.message))?;
        let mut req = self
            .client
            .get(&url)
            .header(ACCEPT, "application/json")
            .query(&params);
        if let Some(val) = auth_header {
            req = req.header(AUTHORIZATION, val);
        }
        let response = req.send().await.map_err(|e| {
            DeltaError::Transport(format!("sync delta request failed: {}", e.without_url()))
        })?;
        // Classify definitive HTTP 401/403 from response status BEFORE reading body
        // so a truncated/interrupted auth error body is never downgraded to Transport.
        match response.status().as_u16() {
            401 => {
                return Err(DeltaError::Unauthorized(
                    "sync delta unauthorized (HTTP 401)".to_owned(),
                ));
            }
            403 => {
                return Err(DeltaError::Forbidden(
                    "sync delta forbidden (HTTP 403)".to_owned(),
                ));
            }
            _ => {}
        }
        let (status, _ct, body) = self
            .read_bounded_text(response, Some(token))
            .await
            .map_err(|e| DeltaError::Transport(e.message))?;
        let parsed: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        match status.as_u16() {
            401 => {
                return Err(DeltaError::Unauthorized(
                    "sync delta unauthorized (HTTP 401)".to_owned(),
                ));
            }
            403 => {
                return Err(DeltaError::Forbidden(
                    "sync delta forbidden (HTTP 403)".to_owned(),
                ));
            }
            410 => {
                let msg = parsed
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("cursor expired")
                    .to_owned();
                return Err(DeltaError::CursorExpired(msg));
            }
            code if !status.is_success() => {
                return Err(DeltaError::Transport(format!(
                    "sync delta rejected (HTTP {code})"
                )));
            }
            _ => {}
        }
        Ok(SyncDeltaResponse {
            workspace: parsed
                .get("workspace")
                .and_then(Value::as_str)
                .unwrap_or(workspace)
                .to_owned(),
            acl_epoch: parsed.get("acl_epoch").and_then(Value::as_u64).unwrap_or(1),
            events: parsed
                .get("events")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
            removed_event_ids: parsed
                .get("removed_event_ids")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default(),
            next_cursor: parsed
                .get("next_cursor")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            has_more: parsed
                .get("has_more")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        })
    }

    pub async fn mcp_post(
        &self,
        base_url: &str,
        workspace: Option<&str>,
        token: Option<&str>,
        req_body: &Value,
    ) -> Result<Value, HttpMcpError> {
        self.mcp_post_inner(base_url, workspace, token, req_body, false)
            .await
    }

    /// Like [`Self::mcp_post`], classifying HTTP `401`/`403` immediately from response
    /// headers before reading any body bytes so a stalled error body can never expire a
    /// federation deadline and masquerade as a cache-eligible timeout.
    pub async fn mcp_post_federated(
        &self,
        base_url: &str,
        workspace: Option<&str>,
        token: Option<&str>,
        req_body: &Value,
    ) -> Result<Value, HttpMcpError> {
        self.mcp_post_inner(base_url, workspace, token, req_body, true)
            .await
    }

    async fn mcp_post_inner(
        &self,
        base_url: &str,
        workspace: Option<&str>,
        token: Option<&str>,
        req_body: &Value,
        fast_auth_reject: bool,
    ) -> Result<Value, HttpMcpError> {
        let url = build_endpoint_url(base_url, workspace, "/mcp", token)?;
        let auth_header = build_bearer_header(token)?;

        let mut req = self
            .client
            .post(&url)
            .header(ACCEPT, "application/json, text/event-stream")
            .json(req_body);
        if let Some(val) = auth_header {
            req = req.header(AUTHORIZATION, val);
        }

        let response = req
            .send()
            .await
            .map_err(|e| HttpMcpError::msg(format!("MCP request failed: {e}"), token))?;

        let status = response.status();
        if status.is_redirection() {
            return Err(HttpMcpError::msg(
                format!("MCP redirect refused (HTTP {})", status.as_u16()),
                token,
            ));
        }
        if matches!(status.as_u16(), 401 | 403) {
            let code = status.as_u16();
            if fast_auth_reject {
                return Err(HttpMcpError::with_status(
                    format!("MCP HTTP {code}"),
                    None,
                    Some(code),
                    token,
                ));
            }
            let body_res = tokio::time::timeout(
                Duration::from_millis(100),
                self.read_bounded_text(response, token),
            )
            .await;
            let Ok(Ok((st, ct, body_text))) = body_res else {
                return Err(HttpMcpError::with_status(
                    format!("MCP HTTP {code}"),
                    None,
                    Some(code),
                    token,
                ));
            };
            let parsed = if ct.contains("text/event-stream") {
                extract_sse_json_value(&body_text)
            } else {
                serde_json::from_str::<Value>(&body_text)
                    .map_err(|e| format!("invalid JSON-RPC response from Escurel server: {e}"))
            };
            if let Ok(env) = parsed
                && let Some(mut rpc_err) = extract_jsonrpc_error(&env, token)
            {
                rpc_err.status = Some(st.as_u16());
                return Err(rpc_err);
            }
            let msg = if let Ok(v) = serde_json::from_str::<Value>(&body_text)
                && let Some(friendly) = v
                    .get("message")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            {
                let err_code = v.get("error").and_then(Value::as_str).unwrap_or("");
                if err_code.eq_ignore_ascii_case("NODE_OFFLINE") {
                    format!("NODE_OFFLINE: {friendly}")
                } else {
                    format!("MCP HTTP {code}: {friendly}")
                }
            } else {
                let snippet = truncate_snippet(&body_text);
                if snippet.is_empty() {
                    format!("MCP HTTP {code}")
                } else {
                    format!("MCP HTTP {code}: {snippet}")
                }
            };
            return Err(HttpMcpError::with_status(msg, None, Some(code), token));
        }

        let (status, content_type, body_text) = self.read_bounded_text(response, token).await?;
        let parse_envelope = || {
            if content_type.contains("text/event-stream") {
                extract_sse_json_value(&body_text)
            } else {
                serde_json::from_str::<Value>(&body_text)
                    .map_err(|e| format!("invalid JSON-RPC response from Escurel server: {e}"))
            }
        };

        if !status.is_success() {
            if let Ok(env) = parse_envelope()
                && let Some(mut rpc_err) = extract_jsonrpc_error(&env, token)
            {
                rpc_err.status = Some(status.as_u16());
                return Err(rpc_err);
            }
            let msg = if let Ok(v) = serde_json::from_str::<Value>(&body_text)
                && let Some(friendly) = v
                    .get("message")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            {
                let err_code = v.get("error").and_then(Value::as_str).unwrap_or("");
                if err_code.eq_ignore_ascii_case("NODE_OFFLINE") {
                    format!("NODE_OFFLINE: {friendly}")
                } else {
                    format!("MCP HTTP {}: {friendly}", status.as_u16())
                }
            } else {
                let snippet = truncate_snippet(&body_text);
                if snippet.is_empty() {
                    format!("MCP HTTP {}", status.as_u16())
                } else {
                    format!("MCP HTTP {}: {snippet}", status.as_u16())
                }
            };
            return Err(HttpMcpError::with_status(
                msg,
                None,
                Some(status.as_u16()),
                token,
            ));
        }

        let envelope = parse_envelope().map_err(|e| HttpMcpError::msg(e, token))?;
        if let Some(rpc_err) = extract_jsonrpc_error(&envelope, token) {
            return Err(rpc_err);
        }
        envelope
            .get("result")
            .cloned()
            .ok_or_else(|| HttpMcpError::msg("MCP response missing JSON-RPC result", token))
    }

    pub async fn ingest_upload(
        &self,
        base_url: &str,
        workspace: Option<&str>,
        token: Option<&str>,
        upload: IngestUploadPayload,
    ) -> Result<Value, HttpMcpError> {
        let url = build_endpoint_url(base_url, workspace, "/ingest/upload", token)?;
        let auth_header = build_bearer_header(token)?;

        let event_id = upload.event_id.trim();
        if event_id.is_empty() || event_id.chars().any(char::is_control) {
            return Err(HttpMcpError::msg(
                "upload event_id must be non-empty and contain no control characters",
                token,
            ));
        }
        let safe_mime: String = upload
            .mime
            .chars()
            .filter(|c| !c.is_control())
            .collect::<String>()
            .trim()
            .to_owned();
        let mime = if safe_mime.is_empty() {
            "application/octet-stream"
        } else {
            &safe_mime
        };

        let mut body = Map::with_capacity(5);
        body.insert("content_type".to_owned(), Value::String(mime.to_owned()));
        body.insert(
            "bytes_b64".to_owned(),
            Value::String(encode_base64_standard(&upload.bytes)),
        );
        body.insert("event_id".to_owned(), Value::String(event_id.to_owned()));
        if let Some(title) = upload.title.map(|s| s.trim().to_owned())
            && !title.is_empty()
        {
            body.insert("title".to_owned(), Value::String(title));
        }
        if let Some(label_skill) = upload.label_skill.map(|s| s.trim().to_owned())
            && !label_skill.is_empty()
        {
            body.insert("skill".to_owned(), Value::String(label_skill));
        }

        let mut req = self
            .client
            .post(&url)
            .header(ACCEPT, "application/json")
            .json(&Value::Object(body));
        if let Some(val) = auth_header {
            req = req.header(AUTHORIZATION, val);
        }

        let response = req
            .send()
            .await
            .map_err(|e| HttpMcpError::msg(format!("upload request failed: {e}"), token))?;

        let status = response.status();
        if status.is_redirection() {
            return Err(HttpMcpError::msg(
                format!("upload redirect refused (HTTP {})", status.as_u16()),
                token,
            ));
        }

        let (status, _content_type, body_text) = self.read_bounded_text(response, token).await?;
        if !status.is_success() {
            let snippet = truncate_snippet(&body_text);
            let msg = if snippet.is_empty() {
                format!("upload HTTP {}", status.as_u16())
            } else {
                format!("upload HTTP {}: {snippet}", status.as_u16())
            };
            return Err(HttpMcpError::with_status(
                msg,
                None,
                Some(status.as_u16()),
                token,
            ));
        }

        serde_json::from_str::<Value>(&body_text)
            .map_err(|e| HttpMcpError::msg(format!("invalid JSON upload response: {e}"), token))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use tokio::net::TcpListener;

    #[derive(Debug)]
    struct CapturedRequest {
        request_line: String,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    }

    impl CapturedRequest {
        fn header(&self, name: &str) -> Option<&str> {
            self.headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.as_str())
        }
    }

    async fn read_http_request(stream: &mut tokio::net::TcpStream) -> CapturedRequest {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 4096];
        let header_end = loop {
            let n = stream.read(&mut chunk).await.expect("read request");
            assert!(n > 0, "unexpected EOF before headers");
            buf.extend_from_slice(&chunk[..n]);
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break pos + 4;
            }
        };

        let header_str = String::from_utf8_lossy(&buf[..header_end - 4]).to_string();
        let mut lines = header_str.split("\r\n");
        let request_line = lines.next().unwrap_or_default().to_owned();
        let mut headers = Vec::new();
        let mut content_length = 0usize;
        for line in lines {
            if let Some((k, v)) = line.split_once(':') {
                let key = k.trim().to_owned();
                let val = v.trim().to_owned();
                if key.eq_ignore_ascii_case("content-length") {
                    content_length = val.parse().unwrap_or(0);
                }
                headers.push((key, val));
            }
        }

        while buf.len() < header_end + content_length {
            let n = stream.read(&mut chunk).await.expect("read body");
            assert!(n > 0, "unexpected EOF before body complete");
            buf.extend_from_slice(&chunk[..n]);
        }

        let body = buf[header_end..header_end + content_length].to_vec();
        CapturedRequest {
            request_line,
            headers,
            body,
        }
    }

    async fn spawn_mock_server(
        status: &'static str,
        content_type: &'static str,
        extra_headers: &'static [(&'static str, &'static str)],
        body: Vec<u8>,
    ) -> (String, tokio::task::JoinHandle<CapturedRequest>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("local_addr");
        let handle = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("accept");
            let req = read_http_request(&mut stream).await;
            let mut resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n",
                body.len()
            );
            for (k, v) in extra_headers {
                resp.push_str(&format!("{k}: {v}\r\n"));
            }
            resp.push_str("\r\n");
            stream.write_all(resp.as_bytes()).await.expect("write head");
            stream.write_all(&body).await.expect("write body");
            stream.shutdown().await.expect("shutdown");
            req
        });
        (format!("http://127.0.0.1:{}", addr.port()), handle)
    }

    #[test]
    fn validate_gateway_url_rules() {
        assert_eq!(
            validate_gateway_url("https://gw.example.com/").unwrap(),
            "https://gw.example.com"
        );
        assert_eq!(
            validate_gateway_url("https://gw.example.com:8443/api/").unwrap(),
            "https://gw.example.com:8443/api"
        );
        assert_eq!(
            validate_gateway_url("https://[::1]:8443").unwrap(),
            "https://[::1]:8443"
        );
        assert_eq!(
            validate_gateway_url("http://127.0.0.1:8080/").unwrap(),
            "http://127.0.0.1:8080"
        );
        assert_eq!(
            validate_gateway_url("http://[::1]:9000").unwrap(),
            "http://[::1]:9000"
        );
        assert_eq!(
            validate_gateway_url("http://localhost:3000").unwrap(),
            "http://localhost:3000"
        );

        assert!(validate_gateway_url("http://example.com").is_err());
        assert!(validate_gateway_url("http://192.168.1.10:8080").is_err());
        assert!(validate_gateway_url("http://0.0.0.0:8080").is_err());
        assert!(validate_gateway_url("https://user:pass@example.com").is_err());
        assert!(validate_gateway_url("https://example.com/\nheader").is_err());
        assert!(validate_gateway_url("https://example.com\r\n").is_err());
        assert!(validate_gateway_url("http://127.0.0.1:8080\n").is_err());
        assert!(validate_gateway_url("https://example.com?foo=bar").is_err());
        assert!(validate_gateway_url("https://example.com#frag").is_err());
        assert!(validate_gateway_url("https://").is_err());
        assert!(validate_gateway_url("ftp://example.com").is_err());
        assert!(validate_gateway_url("").is_err());
    }

    #[test]
    fn encode_base64_standard_rfc4648_vectors() {
        assert_eq!(encode_base64_standard(b""), "");
        assert_eq!(encode_base64_standard(b"f"), "Zg==");
        assert_eq!(encode_base64_standard(b"fo"), "Zm8=");
        assert_eq!(encode_base64_standard(b"foo"), "Zm9v");
        assert_eq!(encode_base64_standard(b"foob"), "Zm9vYg==");
        assert_eq!(encode_base64_standard(b"fooba"), "Zm9vYmE=");
        assert_eq!(encode_base64_standard(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn sanitize_filename_strips_paths_and_control_chars() {
        assert_eq!(sanitize_filename("../../etc/passwd"), "passwd");
        assert_eq!(sanitize_filename("C:\\tmp\\my\r\n\"doc.pdf"), "mydoc.pdf");
        assert_eq!(sanitize_filename("   "), "upload.bin");
        assert_eq!(sanitize_filename(".."), "upload.bin");
        assert_eq!(sanitize_filename("notes.md"), "notes.md");
    }

    #[tokio::test]
    async fn mcp_post_json_success() {
        let body = serde_json::to_vec(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "result": { "ok": true, "items": [1, 2, 3] }
        }))
        .unwrap();
        let (base, handle) = spawn_mock_server("200 OK", "application/json", &[], body).await;

        let client = EscurelHttpClient::new().unwrap();
        let result = client
            .mcp_post(
                &base,
                Some("team-alpha"),
                Some("esc_secret_tok_123"),
                &json!({"jsonrpc":"2.0","id":1,"method":"ping"}),
            )
            .await
            .expect("mcp_post should succeed");

        assert_eq!(result, json!({ "ok": true, "items": [1, 2, 3] }));
        let req = handle.await.unwrap();
        assert_eq!(req.request_line, "POST /w/team-alpha/mcp HTTP/1.1");
        assert_eq!(
            req.header("authorization"),
            Some("Bearer esc_secret_tok_123")
        );
        let accept = req.header("accept").unwrap_or_default();
        assert!(accept.contains("application/json"));
        assert!(accept.contains("text/event-stream"));
    }

    #[tokio::test]
    async fn mcp_post_sse_success_without_workspace() {
        let sse = "event: message\r\ndata: {\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"source\":\"sse\"}}\r\n\r\n";
        let (base, handle) =
            spawn_mock_server("200 OK", "text/event-stream", &[], sse.as_bytes().to_vec()).await;

        let client = EscurelHttpClient::new().unwrap();
        let result = client
            .mcp_post(
                &base,
                None,
                Some("tok_abc"),
                &json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
            )
            .await
            .expect("SSE mcp_post should succeed");

        assert_eq!(result, json!({ "source": "sse" }));
        let req = handle.await.unwrap();
        assert_eq!(req.request_line, "POST /mcp HTTP/1.1");
    }

    #[tokio::test]
    async fn mcp_post_jsonrpc_error_extracts_code_and_redacts_token() {
        let secret = "super-secret-bearer-token-999";
        let body = serde_json::to_vec(&json!({
            "jsonrpc": "2.0",
            "id": 3,
            "error": {
                "code": -32001,
                "message": format!("auth rejected for {secret}"),
                "data": { "code": "token_expired" }
            }
        }))
        .unwrap();
        let (base, _handle) = spawn_mock_server("200 OK", "application/json", &[], body).await;

        let client = EscurelHttpClient::new().unwrap();
        let err = client
            .mcp_post(
                &base,
                Some("ws1"),
                Some(secret),
                &json!({"jsonrpc":"2.0","id":3,"method":"x"}),
            )
            .await
            .expect_err("should surface JSON-RPC error");

        assert_eq!(err.code.as_deref(), Some("token_expired"));
        assert!(
            !err.message.contains(secret),
            "token leaked: {}",
            err.message
        );
        assert!(err.message.contains("[REDACTED]"));
        assert!(err.message.contains("-32001"));
    }

    #[tokio::test]
    async fn mcp_post_http_error_redacts_token() {
        let secret = "tok_http_err_leak_check";
        let body = format!("unauthorized token {secret}").into_bytes();
        let (base, _handle) = spawn_mock_server("401 Unauthorized", "text/plain", &[], body).await;

        let client = EscurelHttpClient::new().unwrap();
        let err = client
            .mcp_post(
                &base,
                None,
                Some(secret),
                &json!({"jsonrpc":"2.0","id":4,"method":"ping"}),
            )
            .await
            .expect_err("401 must fail");

        assert!(err.message.contains("401"));
        assert!(
            !err.message.contains(secret),
            "token leaked: {}",
            err.message
        );
        assert!(err.message.contains("[REDACTED]"));
    }

    #[tokio::test]
    async fn mcp_post_refuses_redirect() {
        let (base, _handle) = spawn_mock_server(
            "302 Found",
            "text/plain",
            &[("Location", "https://evil.example.com/steal")],
            b"redirect".to_vec(),
        )
        .await;

        let client = EscurelHttpClient::new().unwrap();
        let err = client
            .mcp_post(
                &base,
                None,
                Some("secret_tok"),
                &json!({"jsonrpc":"2.0","id":5,"method":"ping"}),
            )
            .await
            .expect_err("302 redirect must be refused");

        assert!(
            err.message.to_ascii_lowercase().contains("redirect"),
            "unexpected error: {}",
            err.message
        );
    }

    #[tokio::test]
    async fn mcp_post_rejects_non_loopback_http() {
        let client = EscurelHttpClient::new().unwrap();
        let err = client
            .mcp_post(
                "http://remote.example.com",
                Some("ws"),
                Some("tok"),
                &json!({"jsonrpc":"2.0","id":6,"method":"ping"}),
            )
            .await
            .expect_err("non-loopback http must be rejected");
        assert!(err.message.contains("loopback"));
    }

    #[tokio::test]
    async fn ingest_upload_sends_json_matching_server_contract() {
        let raw_bytes = vec![0x89, 0x50, 0x4E, 0x47, 0x00, 0x01, 0xFF, 0x42];
        let resp = serde_json::to_vec(&json!({ "ok": true, "event_id": "evt-upload-1" })).unwrap();
        let (base, handle) = spawn_mock_server("200 OK", "application/json", &[], resp).await;

        let client = EscurelHttpClient::new().unwrap();
        let result = client
            .ingest_upload(
                &base,
                Some("inbox-ws"),
                Some("tok_upload_77"),
                IngestUploadPayload {
                    bytes: raw_bytes,
                    filename: "../../evil/path/photo.png".to_owned(),
                    mime: "image/png".to_owned(),
                    event_id: "evt-upload-1".to_owned(),
                    title: Some("Receipt".to_owned()),
                    label_skill: Some("receipts".to_owned()),
                },
            )
            .await
            .expect("upload should succeed");

        assert_eq!(result, json!({ "ok": true, "event_id": "evt-upload-1" }));
        let req = handle.await.unwrap();
        assert_eq!(req.request_line, "POST /w/inbox-ws/ingest/upload HTTP/1.1");
        assert_eq!(req.header("authorization"), Some("Bearer tok_upload_77"));
        let ct = req.header("content-type").expect("content-type header");
        assert!(ct.starts_with("application/json"), "got {ct}");

        let body_json: Value = serde_json::from_slice(&req.body).expect("JSON upload body");
        assert_eq!(
            body_json,
            json!({
                "content_type": "image/png",
                "bytes_b64": "iVBORwAB/0I=",
                "event_id": "evt-upload-1",
                "title": "Receipt",
                "skill": "receipts"
            })
        );
    }

    #[tokio::test]
    async fn ingest_upload_omits_optional_fields_when_none() {
        let resp = serde_json::to_vec(&json!({ "ok": true, "event_id": "evt-upload-2" })).unwrap();
        let (base, handle) = spawn_mock_server("200 OK", "application/json", &[], resp).await;

        let client = EscurelHttpClient::new().unwrap();
        client
            .ingest_upload(
                &base,
                None,
                None,
                IngestUploadPayload {
                    bytes: b"foobar".to_vec(),
                    filename: "note.txt".to_owned(),
                    mime: "text/plain".to_owned(),
                    event_id: "evt-upload-2".to_owned(),
                    title: None,
                    label_skill: Some("   ".to_owned()),
                },
            )
            .await
            .expect("upload should succeed");

        let req = handle.await.unwrap();
        assert_eq!(req.request_line, "POST /ingest/upload HTTP/1.1");
        assert!(req.header("authorization").is_none());
        let body_json: Value = serde_json::from_slice(&req.body).expect("JSON upload body");
        assert_eq!(
            body_json,
            json!({
                "content_type": "text/plain",
                "bytes_b64": "Zm9vYmFy",
                "event_id": "evt-upload-2"
            })
        );
    }

    #[tokio::test]
    async fn exchange_pairing_code_handles_200_once_410_reuse_and_403_wrong_workspace() {
        let client = EscurelHttpClient::new().unwrap();

        // 200 OK once -> returns exchanged companion token and hits /w/<ws>/pair/exchange.
        let ok_body = serde_json::to_vec(&json!({
            "id": "dev_1",
            "label": "Pixel 9",
            "workspace": "personal",
            "role": "device",
            "expires_at_unix": 4_102_444_800u64,
            "token": "exchanged_tok_123"
        }))
        .unwrap();
        let (base_ok, h_ok) = spawn_mock_server("200 OK", "application/json", &[], ok_body).await;
        let tok = client
            .exchange_pairing_code(
                &base_ok,
                "personal",
                "one_time_code_secret",
                Some("Pixel 9"),
            )
            .await
            .expect("first exchange succeeds");
        assert_eq!(tok, "exchanged_tok_123");
        let req_ok = h_ok.await.unwrap();
        assert_eq!(
            req_ok.request_line,
            "POST /w/personal/pair/exchange HTTP/1.1"
        );
        assert!(req_ok.header("authorization").is_none());
        let sent: Value = serde_json::from_slice(&req_ok.body).unwrap();
        assert_eq!(
            sent,
            json!({ "code": "one_time_code_secret", "label": "Pixel 9" })
        );

        // 410 Gone reuse -> redacted error carrying code `pairing_code_already_used`.
        let reuse_body = serde_json::to_vec(&json!({
            "error": "pairing_code_already_used",
            "message": "pairing code one_time_code_secret has already been used"
        }))
        .unwrap();
        let (base_410, _h_410) =
            spawn_mock_server("410 Gone", "application/json", &[], reuse_body).await;
        let err_410 = client
            .exchange_pairing_code(&base_410, "personal", "one_time_code_secret", None)
            .await
            .expect_err("reused code must fail");
        assert_eq!(err_410.code.as_deref(), Some("pairing_code_already_used"));
        assert!(!err_410.message.contains("one_time_code_secret"));
        assert!(err_410.message.contains("[REDACTED]"));
        assert!(err_410.message.contains("410"));

        // 403 Forbidden wrong workspace -> redacted error carrying `forbidden`.
        let ws_body = serde_json::to_vec(&json!({
            "error": "forbidden",
            "message": "pairing code is scoped to workspace `personal`, not `work`"
        }))
        .unwrap();
        let (base_403, h_403) =
            spawn_mock_server("403 Forbidden", "application/json", &[], ws_body).await;
        let err_403 = client
            .exchange_pairing_code(&base_403, "work", "one_time_code_secret", None)
            .await
            .expect_err("wrong workspace must fail");
        assert_eq!(err_403.code.as_deref(), Some("forbidden"));
        assert!(err_403.message.contains("403"));
        let req_403 = h_403.await.unwrap();
        assert_eq!(req_403.request_line, "POST /w/work/pair/exchange HTTP/1.1");

        // 200 OK with mismatched workspace / unexpected role / zero expiry / malformed token must be rejected.
        for bad_payload in [
            json!({ "workspace": "other", "role": "device", "expires_at_unix": 4_102_444_800u64, "token": "tok" }),
            json!({ "workspace": "personal", "role": "admin", "expires_at_unix": 4_102_444_800u64, "token": "tok" }),
            json!({ "workspace": "personal", "role": "device", "expires_at_unix": 0u64, "token": "tok" }),
            json!({ "workspace": "personal", "role": "device", "expires_at_unix": 4_102_444_800u64, "token": "bad\ntok" }),
        ] {
            let body = serde_json::to_vec(&bad_payload).unwrap();
            let (base_bad, _h_bad) =
                spawn_mock_server("200 OK", "application/json", &[], body).await;
            assert!(
                client
                    .exchange_pairing_code(&base_bad, "personal", "code_1", None)
                    .await
                    .is_err(),
                "expected exchange_pairing_code to reject {bad_payload}"
            );
        }
    }

    #[tokio::test]
    async fn fetch_sync_delta_and_refresh_handle_200_and_410_cursor_expired() {
        let client = EscurelHttpClient::new().unwrap();
        let dev = crate::device_keys::DeviceSigningKeypair::generate();

        // Key-bound refresh round trip.
        let rf_body = serde_json::to_vec(&json!({
            "id": "dev-1",
            "label": "Pixel 9",
            "workspace": "personal",
            "role": "device",
            "expires_at_unix": 4_102_444_800u64,
            "token": "fresh_tok",
            "refresh_supported": true
        }))
        .unwrap();
        let (base_rf, h_rf) = spawn_mock_server("200 OK", "application/json", &[], rf_body).await;
        let rf = client
            .refresh_device_token(&base_rf, "personal", "dev-1", &dev)
            .await
            .unwrap();
        assert_eq!(rf.token, "fresh_tok");
        assert!(rf.refresh_supported);
        let rf_req = h_rf.await.unwrap();
        assert_eq!(
            rf_req.request_line,
            "POST /w/personal/pair/refresh HTTP/1.1"
        );

        // Delta sync 200 OK.
        let d_body = serde_json::to_vec(&json!({
            "workspace": "personal",
            "acl_epoch": 3,
            "events": [{ "event_id": "evt-1" }],
            "next_cursor": "v1:3:evt-1",
            "has_more": true
        }))
        .unwrap();
        let (base_d, h_d) = spawn_mock_server("200 OK", "application/json", &[], d_body).await;
        let delta = client
            .fetch_sync_delta(&base_d, "personal", "fresh_tok", Some("v1:3:head"), 20)
            .await
            .unwrap();
        assert_eq!(delta.acl_epoch, 3);
        assert_eq!(delta.events.len(), 1);
        assert!(delta.has_more);
        let d_req = h_d.await.unwrap();
        assert!(
            d_req
                .request_line
                .starts_with("GET /w/personal/sync/delta?limit=20&since_cursor=v1%3A3%3Ahead ")
        );

        // Delta sync 410 CursorExpired.
        let exp_body = serde_json::to_vec(&json!({
            "error": "cursor_expired",
            "message": "ACL changed since cursor"
        }))
        .unwrap();
        let (base_410, _h_410) =
            spawn_mock_server("410 Gone", "application/json", &[], exp_body).await;
        let err = client
            .fetch_sync_delta(&base_410, "personal", "fresh_tok", Some("v1:1:old"), 20)
            .await
            .unwrap_err();
        assert!(matches!(err, DeltaError::CursorExpired(_)));
    }

    #[tokio::test]
    async fn rest_401_downgrade_and_typed_delta_errors_preserve_status_without_url() {
        let client = EscurelHttpClient::new().unwrap();

        // REST 401 with string `error` field must preserve HTTP 401 status (not become "unknown MCP error").
        let rest_401 = serde_json::to_vec(&json!({
            "error": "unauthorized",
            "message": "token expired"
        }))
        .unwrap();
        let (base_401, _h_401) =
            spawn_mock_server("401 Unauthorized", "application/json", &[], rest_401).await;
        let rpc_req = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
        let mcp_err = client
            .mcp_post(&base_401, Some("personal"), Some("tok_secret"), &rpc_req)
            .await
            .unwrap_err();
        assert_eq!(mcp_err.status, Some(401));
        assert!(mcp_err.message.contains("401"));
        assert!(!mcp_err.message.contains("tok_secret"));

        // Exchange with device_key must reject downgraded non-PoP / missing-owner-key response.
        let dev = crate::device_keys::DeviceSigningKeypair::generate();
        let downgraded = serde_json::to_vec(&json!({
            "id": "dev-old",
            "label": "Phone",
            "workspace": "personal",
            "role": "device",
            "expires_at_unix": 4_102_444_800u64,
            "token": "long_lived_tok",
            "refresh_supported": false
        }))
        .unwrap();
        let (base_dg, _h_dg) =
            spawn_mock_server("200 OK", "application/json", &[], downgraded).await;
        let dg_err = client
            .exchange_pairing_code_with_proof(&base_dg, "personal", "code-123", None, Some(&dev))
            .await
            .unwrap_err();
        assert!(dg_err.message.contains("downgraded"));

        // Delta sync returns typed Unauthorized / Forbidden, and Transport strips URL/epoch.
        let (base_d401, _h_d401) =
            spawn_mock_server("401 Unauthorized", "application/json", &[], b"{}".to_vec()).await;
        assert!(matches!(
            client
                .fetch_sync_delta(&base_d401, "personal", "tok", Some("v1:401403:1"), 10)
                .await
                .unwrap_err(),
            DeltaError::Unauthorized(_)
        ));
        let (base_d403, _h_d403) =
            spawn_mock_server("403 Forbidden", "application/json", &[], b"{}".to_vec()).await;
        assert!(matches!(
            client
                .fetch_sync_delta(&base_d403, "personal", "tok", Some("v1:401403:1"), 10)
                .await
                .unwrap_err(),
            DeltaError::Forbidden(_)
        ));
        // Closed port -> Transport error must NOT embed the epoch-bearing URL.
        let closed_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let closed_addr = closed_listener.local_addr().unwrap();
        drop(closed_listener);
        let tr_err = client
            .fetch_sync_delta(
                &format!("http://{closed_addr}"),
                "personal",
                "tok",
                Some("v1:9940140399:1"),
                10,
            )
            .await
            .unwrap_err();
        match tr_err {
            DeltaError::Transport(msg) => {
                assert!(
                    !msg.contains("9940140399"),
                    "epoch leaked in transport error: {msg}"
                );
                assert!(!msg.contains("401"), "status-like substring leaked: {msg}");
                assert!(!msg.contains("403"), "status-like substring leaked: {msg}");
            }
            other => panic!("expected DeltaError::Transport, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn exchange_pairing_code_verifies_qr_owner_key_thumbprint_pin() {
        let client = EscurelHttpClient::new().unwrap();
        let dev = crate::device_keys::DeviceSigningKeypair::generate();
        let owner_pub = "owner-ed25519-pub-test-b64";
        let good_fp = crate::device_keys::sha256_hex(owner_pub.as_bytes());
        let bad_fp = "0".repeat(64);
        let ok_body = serde_json::to_vec(&json!({
            "id": "dev-pin",
            "label": "Phone",
            "workspace": "personal",
            "role": "device",
            "expires_at_unix": 4_102_444_800u64,
            "token": "tok_pin",
            "refresh_supported": true,
            "owner_node": "node-1",
            "owner_signing_pubkey_b64": owner_pub
        }))
        .unwrap();

        let (base_ok, _h_ok) =
            spawn_mock_server("200 OK", "application/json", &[], ok_body.clone()).await;
        let res = client
            .exchange_pairing_code_with_proof_and_pin(
                &base_ok,
                "personal",
                "code-ok",
                Some("Phone"),
                Some(&dev),
                Some(&good_fp),
            )
            .await
            .unwrap();
        assert_eq!(res.token, "tok_pin");

        let (base_bad, _h_bad) =
            spawn_mock_server("200 OK", "application/json", &[], ok_body).await;
        let err = client
            .exchange_pairing_code_with_proof_and_pin(
                &base_bad,
                "personal",
                "code-bad",
                Some("Phone"),
                Some(&dev),
                Some(&bad_fp),
            )
            .await
            .unwrap_err();
        assert!(err.message.contains("thumbprint"));
    }
}
