//! Pure-Rust Cloud Gateway OAuth 2.1 PKCE client and automatic RFC 9180 HPKE
//! offline-drop uploader (`POST /n/{node}/w/{ws}/drop/begin` -> `PUT .../part/{i}`
//! -> `POST .../commit`) for Escurel Desktop & Android.
//!
//! Security invariants:
//! - `#![forbid(unsafe_code)]`, zero OpenSSL, zero `danger_accept_invalid_certs`.
//! - Release builds stay pinned strictly to WebPKI roots; custom CA PEMs are loaded
//!   only from explicit `ESCUREL_CA_BUNDLE` or (`#[cfg(all(target_os = "android", debug_assertions))]`)
//!   `<data_dir>/user-cas.pem` exported by `MainActivity` in DEBUG builds only.
//! - Uses RFC 7636 PKCE (`S256`) + CSRF `state` verification.
//! - Never logs bearer tokens, client secrets, or plaintext note contents.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use escurel_offline_drop::{DEFAULT_DROP_TTL_SEC, DropAad, seal_drop, sign_inner_capture_request};
use p256::PublicKey;
use p256::ecdsa::SigningKey;
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, HeaderValue};
use reqwest::redirect::Policy;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use crate::http_client::{validate_gateway_url, validate_workspace_segment};

pub const OAUTH_REDIRECT_URI_ANDROID: &str = "escurel://oauth/callback";
pub const DEFAULT_OAUTH_SCOPE: &str = "mcp drop";

/// Bind an ephemeral RFC 8252 loopback listener (`http://127.0.0.1:<port>/callback`)
/// accepted by `escurel-gateway`'s strict `OAuthAsService` DCR redirect-URI allowlist.
pub async fn bind_loopback_oauth_listener() -> Result<(tokio::net::TcpListener, String), String> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("failed to bind OAuth loopback listener: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("failed to inspect OAuth loopback port: {e}"))?
        .port();
    Ok((listener, format!("http://127.0.0.1:{port}/callback")))
}

/// Wait for a single `GET /callback?code=...&state=...` redirect on the bound RFC 8252
/// loopback listener, verify CSRF `state`, respond with a minimal confirmation page,
/// and return the authorization code.
pub async fn await_loopback_oauth_callback(
    listener: tokio::net::TcpListener,
    expected_state: &str,
    timeout: Duration,
) -> Result<String, String> {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    let (mut stream, _) = tokio::time::timeout(timeout, listener.accept())
        .await
        .map_err(|_| "timed out waiting for OAuth browser sign-in".to_owned())?
        .map_err(|e| format!("OAuth loopback accept failed: {e}"))?;

    let mut buf = vec![0u8; 8192];
    let n = tokio::time::timeout(Duration::from_secs(5), stream.read(&mut buf))
        .await
        .map_err(|_| "timed out reading OAuth callback request".to_owned())?
        .map_err(|e| format!("OAuth loopback read failed: {e}"))?;
    let req_text = String::from_utf8_lossy(&buf[..n]);
    let request_line = req_text.lines().next().unwrap_or("");
    let target = request_line.split_whitespace().nth(1).unwrap_or("");
    let fake_uri = format!("http://127.0.0.1{target}");
    let code_res = parse_oauth_callback(&fake_uri, expected_state);

    let (status, html) = match &code_res {
        Ok(_) => (
            "200 OK",
            "<!doctype html><meta charset=utf-8><title>Escurel</title><p style='font-family:system-ui;padding:24px'>Signed in to Escurel Cloud Gateway. You can close this tab and return to Escurel.</p>",
        ),
        Err(_) => (
            "400 Bad Request",
            "<!doctype html><meta charset=utf-8><title>Escurel</title><p style='font-family:system-ui;padding:24px'>Sign-in could not be completed. Return to Escurel and try again.</p>",
        ),
    };
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nX-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
        html.len()
    );
    let _ = stream.write_all(resp.as_bytes()).await;
    code_res
}

/// Generated RFC 7636 PKCE (`S256`) challenge + CSRF state.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PkceSession {
    pub code_verifier: String,
    pub code_challenge: String,
    pub state: String,
    pub gateway_url: String,
    pub workspace: String,
    pub client_id: String,
    pub redirect_uri: String,
}

impl std::fmt::Debug for PkceSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PkceSession")
            .field("gateway_url", &self.gateway_url)
            .field("workspace", &self.workspace)
            .field("client_id", &self.client_id)
            .field("redirect_uri", &self.redirect_uri)
            .field("code_verifier", &"[REDACTED]")
            .field("state", &"[REDACTED]")
            .finish()
    }
}

/// OAuth 2.1 token set returned by `POST /oauth/token`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OAuthTokenSet {
    pub access_token: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_in: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_type: Option<String>,
}

impl std::fmt::Debug for OAuthTokenSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OAuthTokenSet")
            .field("has_access_token", &!self.access_token.is_empty())
            .field("has_refresh_token", &self.refresh_token.is_some())
            .field("expires_in", &self.expires_in)
            .field("scope", &self.scope)
            .finish()
    }
}

/// Target desktop node descriptor required to seal an RFC 9180 HPKE offline drop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfflineDropTarget {
    pub gateway_url: String,
    pub tenant_id: String,
    pub node_id: String,
    pub enrollment_gen: u64,
    pub enc_kid: String,
    pub hpke_public_key_b64url: String,
    pub workspace: String,
}

/// Plaintext capture request to seal with RFC 9180 HPKE and upload to the gateway mailbox.
#[derive(Clone)]
pub struct OfflineDropRequest {
    pub sender_device_id: String,
    pub sender_sub: String,
    pub event_id: String,
    pub filename: String,
    pub mime: String,
    pub bytes: Vec<u8>,
    pub label_skill: Option<String>,
    pub ttl_sec: i64,
}

/// Gateway response after committing an encrypted offline drop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfflineDropCommitResult {
    pub drop_id: String,
    pub event_id: String,
    pub expires_at_unix: i64,
    pub status: String,
    #[serde(default)]
    pub already_committed: bool,
}

fn now_unix_s() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// RFC 3986 unreserved-only percent encoder for OAuth query/form fields.
fn pct_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push('%');
            out.push_str(&format!("{b:02X}"));
        }
    }
    out
}

/// Generate a fresh RFC 7636 PKCE (`S256`) session with 256-bit verifier and 128-bit state.
pub fn create_pkce_session(
    gateway_url: &str,
    workspace: &str,
    client_id: &str,
    redirect_uri: &str,
) -> Result<PkceSession, String> {
    let clean_gw = validate_gateway_url(gateway_url)?;
    validate_workspace_segment(workspace)?;
    if client_id.trim().is_empty() {
        return Err("client_id must not be empty".to_owned());
    }
    if redirect_uri.trim().is_empty() {
        return Err("redirect_uri must not be empty".to_owned());
    }
    // 32 random bytes from UUIDv4 pair -> 43-char base64url verifier (RFC 7636 compliant).
    let mut raw = [0u8; 32];
    raw[..16].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
    raw[16..].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
    let code_verifier = URL_SAFE_NO_PAD.encode(raw);
    let digest = Sha256::digest(code_verifier.as_bytes());
    let code_challenge = URL_SAFE_NO_PAD.encode(digest);
    let state = uuid::Uuid::new_v4().simple().to_string();
    Ok(PkceSession {
        code_verifier,
        code_challenge,
        state,
        gateway_url: clean_gw,
        workspace: workspace.to_owned(),
        client_id: client_id.trim().to_owned(),
        redirect_uri: redirect_uri.trim().to_owned(),
    })
}

/// Build the `GET /oauth/authorize` URL for an initialized [`PkceSession`].
#[must_use]
pub fn build_authorize_url(session: &PkceSession) -> String {
    let resource = format!("{}/w/{}/mcp", session.gateway_url, session.workspace);
    format!(
        "{}/oauth/authorize?response_type=code&client_id={}&redirect_uri={}&scope={}&resource={}&state={}&code_challenge={}&code_challenge_method=S256",
        session.gateway_url,
        pct_encode(&session.client_id),
        pct_encode(&session.redirect_uri),
        pct_encode(DEFAULT_OAUTH_SCOPE),
        pct_encode(&resource),
        pct_encode(&session.state),
        pct_encode(&session.code_challenge),
    )
}

/// Parse and verify the `code` from an `escurel://oauth/callback?code=...&state=...` URI.
pub fn parse_oauth_callback(raw_uri: &str, expected_state: &str) -> Result<String, String> {
    let trimmed = raw_uri.trim();
    let (_, query) = trimmed
        .split_once('?')
        .ok_or_else(|| "OAuth callback URI is missing query parameters".to_owned())?;
    let query = query.split('#').next().unwrap_or(query);
    let mut code: Option<String> = None;
    let mut state: Option<String> = None;
    let mut error: Option<String> = None;
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            match k {
                "code" => code = Some(pct_decode(v)?),
                "state" => state = Some(pct_decode(v)?),
                "error" => error = Some(pct_decode(v)?),
                _ => {}
            }
        }
    }
    if let Some(err) = error {
        return Err(format!("OAuth authorization failed: {err}"));
    }
    let got_state = state.ok_or_else(|| "OAuth callback missing state parameter".to_owned())?;
    if !constant_time_eq(got_state.as_bytes(), expected_state.as_bytes()) {
        return Err("OAuth callback state mismatch (possible CSRF)".to_owned());
    }
    let got_code = code
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "OAuth callback missing authorization code".to_owned())?;
    Ok(got_code)
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn pct_decode(raw: &str) -> Result<String, String> {
    let b = raw.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            if i + 2 >= b.len() {
                return Err("truncated percent escape in OAuth callback".to_owned());
            }
            let hi = hex_nibble(b[i + 1]).ok_or_else(|| "invalid percent escape".to_owned())?;
            let lo = hex_nibble(b[i + 2]).ok_or_else(|| "invalid percent escape".to_owned())?;
            out.push((hi << 4) | lo);
            i += 3;
        } else if b[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| "OAuth callback parameter is not valid UTF-8".to_owned())
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Returns `true` when a gateway HTTP response indicates the target desktop node is offline
/// (`503` + `NODE_OFFLINE`), triggering automatic RFC 9180 HPKE offline-drop fallback.
#[must_use]
pub fn is_node_offline_error(status: Option<u16>, code: Option<&str>, body: &str) -> bool {
    if status != Some(503) {
        return false;
    }
    if code.is_some_and(|c| c.eq_ignore_ascii_case("NODE_OFFLINE")) {
        return true;
    }
    body.contains("NODE_OFFLINE")
}

/// Resolve an optional PEM CA bundle path:
/// - Explicit `ESCUREL_CA_BUNDLE` env var (when set), OR
/// - Strictly under `#[cfg(all(target_os = "android", debug_assertions))]`, `<data_dir>/user-cas.pem`
///   exported by `MainActivity.exportDebugUserCaBundle()` in DEBUG builds only.
///
/// Release builds NEVER trust user-installed CA stores automatically.
#[must_use]
pub fn resolve_debug_ca_bundle_path(data_dir: Option<&Path>) -> Option<PathBuf> {
    if let Ok(env_path) = std::env::var("ESCUREL_CA_BUNDLE") {
        let p = PathBuf::from(env_path.trim());
        if p.exists() {
            return Some(p);
        }
    }
    #[cfg(all(target_os = "android", debug_assertions))]
    if let Some(dir) = data_dir {
        let p = dir.join("user-cas.pem");
        if p.exists() {
            return Some(p);
        }
    }
    let _ = data_dir;
    None
}

/// Build a strict `reqwest::Client` (redirects disabled, TLS verification always enabled).
pub fn build_gateway_http_client(
    data_dir: Option<&Path>,
    ca_bundle_override: Option<&Path>,
) -> Result<reqwest::Client, String> {
    let mut builder = reqwest::Client::builder()
        .redirect(Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(60));
    let owned_ca = ca_bundle_override
        .map(PathBuf::from)
        .or_else(|| resolve_debug_ca_bundle_path(data_dir));
    if let Some(ca_path) = owned_ca {
        let pem = std::fs::read(&ca_path)
            .map_err(|e| format!("failed to read CA bundle {}: {e}", ca_path.display()))?;
        let certs = reqwest::Certificate::from_pem_bundle(&pem)
            .map_err(|e| format!("failed to parse CA bundle {}: {e}", ca_path.display()))?;
        if certs.is_empty() {
            return Err(format!(
                "CA bundle {} contains no certificates",
                ca_path.display()
            ));
        }
        for cert in certs {
            builder = builder.add_root_certificate(cert);
        }
    }
    builder
        .build()
        .map_err(|e| format!("failed to build gateway HTTP client: {e}"))
}

/// Dynamically register this client via `POST /oauth/register` (OAuth 2.1 DCR).
pub async fn register_dynamic_client(
    client: &reqwest::Client,
    gateway_url: &str,
    client_name: &str,
    redirect_uri: &str,
) -> Result<String, String> {
    let clean_gw = validate_gateway_url(gateway_url)?;
    let url = format!("{clean_gw}/oauth/register");
    let body = json!({
        "client_name": client_name,
        "redirect_uris": [redirect_uri],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
    });
    let resp = client
        .post(&url)
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("OAuth registration request failed: {e}"))?;
    let status = resp.status();
    let val: Value = resp
        .json()
        .await
        .map_err(|e| format!("invalid OAuth registration response: {e}"))?;
    if !status.is_success() {
        return Err(format!(
            "OAuth registration rejected (HTTP {status}): {}",
            val.get("error")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
        ));
    }
    val.get("client_id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| "OAuth registration response missing client_id".to_owned())
}

/// Exchange an authorization code for OAuth 2.1 tokens using the session's PKCE verifier.
pub async fn exchange_auth_code(
    client: &reqwest::Client,
    session: &PkceSession,
    code: &str,
) -> Result<OAuthTokenSet, String> {
    let url = format!("{}/oauth/token", session.gateway_url);
    let form = format!(
        "grant_type=authorization_code&code={}&redirect_uri={}&client_id={}&code_verifier={}",
        pct_encode(code),
        pct_encode(&session.redirect_uri),
        pct_encode(&session.client_id),
        pct_encode(&session.code_verifier),
    );
    let resp = client
        .post(&url)
        .header(
            CONTENT_TYPE,
            HeaderValue::from_static("application/x-www-form-urlencoded"),
        )
        .body(form)
        .send()
        .await
        .map_err(|e| format!("OAuth token exchange failed: {e}"))?;
    let status = resp.status();
    let val: Value = resp
        .json()
        .await
        .map_err(|e| format!("invalid OAuth token response: {e}"))?;
    if !status.is_success() {
        return Err(format!(
            "OAuth token exchange rejected (HTTP {status}): {}",
            val.get("error")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
        ));
    }
    serde_json::from_value(val).map_err(|e| format!("malformed OAuth token JSON: {e}"))
}

/// Refresh an OAuth 2.1 access token using a refresh token.
pub async fn refresh_oauth_token(
    client: &reqwest::Client,
    gateway_url: &str,
    client_id: &str,
    refresh_token: &str,
) -> Result<OAuthTokenSet, String> {
    let clean_gw = validate_gateway_url(gateway_url)?;
    let url = format!("{clean_gw}/oauth/token");
    let form = format!(
        "grant_type=refresh_token&refresh_token={}&client_id={}",
        pct_encode(refresh_token),
        pct_encode(client_id),
    );
    let resp = client
        .post(&url)
        .header(
            CONTENT_TYPE,
            HeaderValue::from_static("application/x-www-form-urlencoded"),
        )
        .body(form)
        .send()
        .await
        .map_err(|e| format!("OAuth token refresh failed: {e}"))?;
    let status = resp.status();
    let val: Value = resp
        .json()
        .await
        .map_err(|e| format!("invalid OAuth refresh response: {e}"))?;
    if !status.is_success() {
        return Err(format!(
            "OAuth token refresh rejected (HTTP {status}): {}",
            val.get("error")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
        ));
    }
    serde_json::from_value(val).map_err(|e| format!("malformed OAuth refresh JSON: {e}"))
}

/// Seal a note or file with RFC 9180 Mode-Base HPKE (`escurel-offline-drop`) and upload it
/// via the real `escurel-gateway` offline-drop protocol (`begin` -> `part/{i}` -> `commit`).
pub async fn seal_and_upload_offline_drop(
    client: &reqwest::Client,
    access_token: &str,
    target: &OfflineDropTarget,
    sender_signing_key: &SigningKey,
    req: &OfflineDropRequest,
) -> Result<OfflineDropCommitResult, String> {
    let clean_gw = validate_gateway_url(&target.gateway_url)?;
    validate_workspace_segment(&target.workspace)?;
    let pub_bytes = URL_SAFE_NO_PAD
        .decode(target.hpke_public_key_b64url.trim())
        .map_err(|e| format!("invalid desktop HPKE public key base64url: {e}"))?;
    let recipient_pub = PublicKey::from_sec1_bytes(&pub_bytes)
        .map_err(|e| format!("invalid desktop HPKE P-256 public key: {e}"))?;

    let now_s = now_unix_s();
    let ttl_s = if req.ttl_sec > 0 {
        req.ttl_sec
    } else {
        DEFAULT_DROP_TTL_SEC
    };
    let aad = DropAad {
        tenant: target.tenant_id.clone(),
        target_node_id: target.node_id.clone(),
        enc_kid: target.enc_kid.clone(),
        enrollment_gen: target.enrollment_gen,
        workspace: target.workspace.clone(),
        sender_device_id: req.sender_device_id.clone(),
        event_id: req.event_id.clone(),
        expires_at_unix: now_s.saturating_add(ttl_s),
    };
    let inner = sign_inner_capture_request(
        sender_signing_key,
        &aad,
        &req.sender_device_id,
        &req.sender_sub,
        &target.workspace,
        &req.event_id,
        now_s,
        &req.bytes,
        &req.filename,
        &req.mime,
        req.label_skill.clone(),
    )
    .map_err(|e| format!("failed to sign inner offline-drop request: {e}"))?;

    let (envelope, parts) = seal_drop(
        &recipient_pub,
        &target.enc_kid,
        aad,
        &inner,
        &req.bytes,
        now_s,
    )
    .map_err(|e| format!("failed to seal RFC 9180 HPKE offline drop: {e}"))?;

    let bearer = HeaderValue::from_str(&format!("Bearer {}", access_token.trim()))
        .map_err(|_| "access token contains invalid HTTP header characters".to_owned())?;

    // Step 1: POST /n/{node}/w/{ws}/drop/begin
    let begin_url = format!(
        "{clean_gw}/n/{}/w/{}/drop/begin",
        pct_encode(&target.node_id),
        pct_encode(&target.workspace),
    );
    let begin_body = json!({
        "event_id": req.event_id,
        "total_ciphertext_bytes": envelope.total_ciphertext_bytes,
        "ciphertext_sha256": envelope.ciphertext_sha256,
        "enc_kid": target.enc_kid,
        "enrollment_gen": target.enrollment_gen,
        "total_parts": parts.len(),
        "ttl_s": ttl_s,
        "envelope": envelope,
    });
    let begin_resp = client
        .post(&begin_url)
        .header(AUTHORIZATION, bearer.clone())
        .json(&begin_body)
        .send()
        .await
        .map_err(|e| format!("offline drop begin failed: {e}"))?;
    let begin_status = begin_resp.status();
    let begin_json: Value = begin_resp
        .json()
        .await
        .map_err(|e| format!("invalid offline drop begin response: {e}"))?;
    if !begin_status.is_success() {
        return Err(format!(
            "offline drop begin rejected (HTTP {begin_status}): {}",
            begin_json
                .get("message")
                .or_else(|| begin_json.get("error"))
                .and_then(Value::as_str)
                .unwrap_or("unknown")
        ));
    }
    let drop_id = begin_json
        .get("drop_id")
        .and_then(Value::as_str)
        .ok_or_else(|| "offline drop begin missing drop_id".to_owned())?
        .to_owned();
    let expires_at_unix = begin_json
        .get("expires_at_unix")
        .and_then(Value::as_i64)
        .unwrap_or(now_s.saturating_add(ttl_s));
    if begin_json.get("already_committed").and_then(Value::as_bool) == Some(true) {
        return Ok(OfflineDropCommitResult {
            drop_id,
            event_id: req.event_id.clone(),
            expires_at_unix,
            status: "acked".to_owned(),
            already_committed: true,
        });
    }

    // Step 2: PUT /n/{node}/w/{ws}/drop/{drop_id}/part/{part_index}
    for part in parts {
        let part_url = format!(
            "{clean_gw}/n/{}/w/{}/drop/{}/part/{}",
            pct_encode(&target.node_id),
            pct_encode(&target.workspace),
            pct_encode(&drop_id),
            part.index,
        );
        let resp = client
            .put(&part_url)
            .header(AUTHORIZATION, bearer.clone())
            .header(
                CONTENT_TYPE,
                HeaderValue::from_static("application/octet-stream"),
            )
            .header("x-content-sha256", &part.sha256)
            .body(part.bytes)
            .send()
            .await
            .map_err(|e| format!("offline drop part {} upload failed: {e}", part.index))?;
        if !resp.status().is_success() {
            let st = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!(
                "offline drop part {} rejected (HTTP {st}): {txt}",
                part.index
            ));
        }
    }

    // Step 3: POST /n/{node}/w/{ws}/drop/{drop_id}/commit
    let commit_url = format!(
        "{clean_gw}/n/{}/w/{}/drop/{}/commit",
        pct_encode(&target.node_id),
        pct_encode(&target.workspace),
        pct_encode(&drop_id),
    );
    let commit_resp = client
        .post(&commit_url)
        .header(AUTHORIZATION, bearer)
        .send()
        .await
        .map_err(|e| format!("offline drop commit failed: {e}"))?;
    let commit_status = commit_resp.status();
    let commit_json: Value = commit_resp
        .json()
        .await
        .map_err(|e| format!("invalid offline drop commit response: {e}"))?;
    if !commit_status.is_success() {
        return Err(format!(
            "offline drop commit rejected (HTTP {commit_status}): {}",
            commit_json
                .get("message")
                .or_else(|| commit_json.get("error"))
                .and_then(Value::as_str)
                .unwrap_or("unknown")
        ));
    }
    Ok(OfflineDropCommitResult {
        drop_id,
        event_id: req.event_id.clone(),
        expires_at_unix: commit_json
            .get("expires_at_unix")
            .and_then(Value::as_i64)
            .unwrap_or(expires_at_unix),
        status: commit_json
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("on_its_way")
            .to_owned(),
        already_committed: false,
    })
}

/// Poll signed delivery receipts from `GET /n/{node}/w/{ws}/drop/receipts`.
pub async fn fetch_drop_receipts(
    client: &reqwest::Client,
    access_token: &str,
    target: &OfflineDropTarget,
    since_seq: u64,
) -> Result<Value, String> {
    let clean_gw = validate_gateway_url(&target.gateway_url)?;
    validate_workspace_segment(&target.workspace)?;
    let url = format!(
        "{clean_gw}/n/{}/w/{}/drop/receipts?since_seq={since_seq}",
        pct_encode(&target.node_id),
        pct_encode(&target.workspace),
    );
    let bearer = HeaderValue::from_str(&format!("Bearer {}", access_token.trim()))
        .map_err(|_| "access token contains invalid HTTP header characters".to_owned())?;
    let resp = client
        .get(&url)
        .header(AUTHORIZATION, bearer)
        .send()
        .await
        .map_err(|e| format!("fetch drop receipts failed: {e}"))?;
    if !resp.status().is_success() {
        let st = resp.status();
        return Err(format!("fetch drop receipts rejected (HTTP {st})"));
    }
    resp.json()
        .await
        .map_err(|e| format!("invalid drop receipts JSON: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use escurel_offline_drop::{ExpectedDropContext, HpkeKeypair, open_drop};
    use p256::elliptic_curve::rand_core::OsRng;

    #[test]
    fn pkce_session_and_callback_validation() {
        let s = create_pkce_session(
            "https://gateway.escurel.sim:18443",
            "team-ops",
            "cli-123",
            OAUTH_REDIRECT_URI_ANDROID,
        )
        .unwrap();
        assert!(s.code_verifier.len() >= 43);
        let url = build_authorize_url(&s);
        assert!(url.starts_with("https://gateway.escurel.sim:18443/oauth/authorize?"));
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.contains(&pct_encode(
            "https://gateway.escurel.sim:18443/w/team-ops/mcp"
        )));

        let ok_cb = format!("escurel://oauth/callback?code=abc_123&state={}", s.state);
        assert_eq!(parse_oauth_callback(&ok_cb, &s.state).unwrap(), "abc_123");

        let bad_state = "escurel://oauth/callback?code=abc_123&state=wrong";
        assert!(parse_oauth_callback(bad_state, &s.state).is_err());

        let err_cb = format!(
            "escurel://oauth/callback?error=access_denied&state={}",
            s.state
        );
        assert!(parse_oauth_callback(&err_cb, &s.state).is_err());
    }

    #[test]
    fn node_offline_detection_matches_gateway_503() {
        assert!(is_node_offline_error(
            Some(503),
            Some("NODE_OFFLINE"),
            r#"{"error":"NODE_OFFLINE"}"#
        ));
        assert!(is_node_offline_error(
            Some(503),
            None,
            r#"{"error":"NODE_OFFLINE","message":"Desktop offline"}"#
        ));
        assert!(!is_node_offline_error(Some(502), Some("NODE_OFFLINE"), ""));
        assert!(!is_node_offline_error(Some(503), None, "maintenance"));
    }

    #[tokio::test]
    async fn offline_drop_seals_uploads_and_desktop_decrypts_roundtrip() {
        use std::sync::{Arc, Mutex};
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        use tokio::net::TcpListener;

        let kp = HpkeKeypair::generate("node-laptop-1", 1).unwrap();
        let desc = kp.public_descriptor();
        let sender_sk = SigningKey::random(&mut OsRng);
        let sender_vk = *sender_sk.verifying_key();

        let captured_begin: Arc<Mutex<Option<Value>>> = Arc::new(Mutex::new(None));
        let captured_part: Arc<Mutex<Option<Vec<u8>>>> = Arc::new(Mutex::new(None));
        let b_clone = captured_begin.clone();
        let p_clone = captured_part.clone();

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            for _ in 0..3 {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = Vec::new();
                let mut tmp = [0u8; 4096];
                let header_end = loop {
                    let n = sock.read(&mut tmp).await.unwrap();
                    if n == 0 {
                        break 0;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        break pos + 4;
                    }
                };
                let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
                let content_len = head
                    .lines()
                    .find_map(|l| {
                        let lower = l.to_ascii_lowercase();
                        lower
                            .strip_prefix("content-length:")
                            .and_then(|v| v.trim().parse::<usize>().ok())
                    })
                    .unwrap_or(0);
                while buf.len() - header_end < content_len {
                    let n = sock.read(&mut tmp).await.unwrap();
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                }
                let body = buf[header_end..header_end + content_len].to_vec();
                let resp_json = if head.starts_with("POST ") && head.contains("/drop/begin") {
                    *b_clone.lock().unwrap() = Some(serde_json::from_slice(&body).unwrap());
                    json!({
                        "drop_id": "drop-001",
                        "expires_at_unix": now_unix_s() + 3600,
                        "chunk_size_bytes": 2097152,
                    })
                } else if head.starts_with("PUT ") && head.contains("/part/0") {
                    *p_clone.lock().unwrap() = Some(body);
                    json!({ "ok": true, "part_index": 0 })
                } else {
                    json!({
                        "drop_id": "drop-001",
                        "event_id": "evt-hpke-1",
                        "expires_at_unix": now_unix_s() + 3600,
                        "status": "on_its_way",
                    })
                };
                let resp_body = serde_json::to_vec(&resp_json).unwrap();
                let status_line = if head.contains("/commit") {
                    "HTTP/1.1 202 Accepted"
                } else {
                    "HTTP/1.1 200 OK"
                };
                let raw = format!(
                    "{status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    resp_body.len()
                );
                sock.write_all(raw.as_bytes()).await.unwrap();
                sock.write_all(&resp_body).await.unwrap();
            }
        });

        let client = build_gateway_http_client(None, None).unwrap();
        let target = OfflineDropTarget {
            gateway_url: format!("http://{addr}"),
            tenant_id: "t_acme".to_owned(),
            node_id: "node-laptop-1".to_owned(),
            enrollment_gen: 1,
            enc_kid: desc.enc_kid,
            hpke_public_key_b64url: desc.public_key_b64url,
            workspace: "personal".to_owned(),
        };
        let note = b"Offline meeting note with umlauts: \xc3\x9cbersicht & Plan".to_vec();
        let res = seal_and_upload_offline_drop(
            &client,
            "tok-test",
            &target,
            &sender_sk,
            &OfflineDropRequest {
                sender_device_id: "android-pixel9".to_owned(),
                sender_sub: "alice@acme.test".to_owned(),
                event_id: "evt-hpke-1".to_owned(),
                filename: "note.md".to_owned(),
                mime: "text/markdown".to_owned(),
                bytes: note.clone(),
                label_skill: None,
                ttl_sec: 3600,
            },
        )
        .await
        .unwrap();
        server.await.unwrap();

        assert_eq!(res.drop_id, "drop-001");
        assert_eq!(res.status, "on_its_way");

        let begin_val = captured_begin.lock().unwrap().clone().unwrap();
        let env: escurel_offline_drop::DropEnvelope =
            serde_json::from_value(begin_val["envelope"].clone()).unwrap();
        let part_bytes = captured_part.lock().unwrap().clone().unwrap();
        let part = escurel_offline_drop::DropPart {
            index: 0,
            sha256: env.parts[0].sha256.clone(),
            bytes: part_bytes,
        };
        let (inner, plaintext) = open_drop(
            &kp,
            &env,
            &[part],
            &ExpectedDropContext {
                tenant: "t_acme".to_owned(),
                target_node_id: "node-laptop-1".to_owned(),
            },
            &sender_vk,
            now_unix_s(),
        )
        .unwrap();
        assert_eq!(inner.sender_sub, "alice@acme.test");
        assert_eq!(inner.event_id, "evt-hpke-1");
        assert_eq!(plaintext, note);
    }
}
