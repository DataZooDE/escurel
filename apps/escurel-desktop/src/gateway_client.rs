//! Pure-Rust Cloud Gateway OAuth 2.1 PKCE client and automatic RFC 9180 HPKE
//! offline-drop uploader (`POST /n/{node}/w/{ws}/drop/begin` -> `PUT .../part/{i}`
//! -> `POST .../commit`) for Escurel Desktop & Android.
//!
//! Security invariants:
//! - `#![forbid(unsafe_code)]`, zero OpenSSL, zero `danger_accept_invalid_certs`.
//! - Release builds stay pinned strictly to WebPKI roots; custom CA PEMs are loaded
//!   only from explicit `ESCUREL_CA_BUNDLE` or (`#[cfg(all(target_os = "android", debug_assertions))]`)
//!   `<data_dir>/user-cas.pem` exported by `MainActivity` in DEBUG builds only.
//! - Uses RFC 7636 PKCE (`S256`) + CSRF `state` verification + RFC 8252 exact-port loopback callback.
//! - Persists sealed offline-drop envelopes + parts keyed by `event_id` (`0600`) **before** upload
//!   so retries reuse identical ciphertext (zero `EVENT_ID_CONFLICT`).
//! - Never logs bearer tokens, client secrets, or plaintext note contents.

use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD as BASE64_STANDARD, URL_SAFE_NO_PAD};
pub use escurel_offline_drop::GATEWAY_BOOTSTRAP_TOOL;
use escurel_offline_drop::{
    DEFAULT_DROP_TTL_SEC, DropAad, DropEnvelope, DropPart, canonical_drop_key_descriptor_message,
    canonical_sender_bootstrap_pop_message, derive_sender_device_id, normalize_gateway_origin_key,
    seal_drop, sign_inner_capture_request,
};
use p256::PublicKey;
use p256::ecdsa::signature::{Signer as _, Verifier as _};
use p256::ecdsa::{Signature, SigningKey};
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, HeaderValue};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::http_client::{validate_gateway_url, validate_workspace_segment};
use crate::outbox::write_atomic_0600;

pub const DEFAULT_OAUTH_SCOPE: &str = "mcp ingest drop";
const MAX_OAUTH_HEADER_BYTES: usize = 16 * 1024;
/// Maximum HTTP response body size for small gateway control JSON endpoints
/// (`/oauth/register`, `/oauth/token`, `/api/me`, `/drop/begin`, `/drop/commit`, `/ingest/begin`, `/ingest/commit`).
pub const MAX_GATEWAY_CONTROL_BODY_BYTES: usize = 256 * 1024;
/// Maximum HTTP response body size for diagnostic error text on chunked part uploads.
pub const MAX_GATEWAY_ERROR_BODY_BYTES: usize = 64 * 1024;
/// Maximum HTTP response body size for gateway MCP JSON-RPC responses (`bootstrap`, `capture_event`).
pub const MAX_GATEWAY_MCP_BODY_BYTES: usize = 1024 * 1024;
/// Maximum HTTP response body size for paginated offline-drop receipt polling.
pub const MAX_GATEWAY_RECEIPTS_BODY_BYTES: usize = 2 * 1024 * 1024;
const TOKEN_REFRESH_MARGIN_SECS: i64 = 60;
const CACHED_DROP_EXPIRY_SAFETY_MARGIN_SECS: i64 = 300;

fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let digest = ring::digest::digest(&ring::digest::SHA256, data);
    let mut out = [0u8; 32];
    out.copy_from_slice(digest.as_ref());
    out
}

fn sha256_hex(data: &[u8]) -> String {
    hex::encode(sha256_bytes(data))
}

async fn read_json_limited<T: serde::de::DeserializeOwned>(
    resp: reqwest::Response,
    max_bytes: usize,
    context: &str,
) -> Result<T, String> {
    let bytes = escurel_net::read_body_limited(resp, max_bytes)
        .await
        .map_err(|e| format!("{context}: {e}"))?;
    serde_json::from_slice(&bytes).map_err(|e| format!("{context}: {e}"))
}

static DEBUG_DATA_DIR: RwLock<Option<PathBuf>> = RwLock::new(None);

/// Record the app data directory so `EscurelHttpClient::with_config` can locate
/// `<data_dir>/user-cas.pem` strictly in Android DEBUG builds.
pub fn set_debug_ca_data_dir(data_dir: PathBuf) {
    if let Ok(mut g) = DEBUG_DATA_DIR.write() {
        *g = Some(data_dir);
    }
}

/// Normalize a gateway URL by lowercasing scheme + host ONLY while preserving path case.
#[must_use]
pub fn normalize_gateway_url_key(raw: &str) -> String {
    normalize_gateway_origin_key(raw)
}

/// Deterministic, collision-free profile name scoped by gateway origin + workspace.
#[must_use]
pub fn gateway_profile_name(gateway_url: &str, workspace: &str) -> String {
    let norm = normalize_gateway_url_key(gateway_url);
    let hash = sha256_hex(norm.as_bytes());
    format!("gw-{}-{workspace}", &hash[..8])
}

/// Account-scoped profile name avoiding collisions across different users on the same gateway.
#[must_use]
pub fn gateway_profile_name_for_account(
    gateway_url: &str,
    account_sub: &str,
    workspace: &str,
) -> String {
    let norm = format!(
        "{}|{}",
        normalize_gateway_url_key(gateway_url),
        account_sub.trim()
    );
    let hash = sha256_hex(norm.as_bytes());
    format!("gw-{}-{workspace}", &hash[..10])
}

static OAUTH_REFRESH_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Serialize OAuth session reads/writes across refresh, login completion, and pin imports.
pub async fn lock_oauth_session() -> tokio::sync::MutexGuard<'static, ()> {
    OAUTH_REFRESH_LOCK.lock().await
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

/// Persisted OAuth 2.1 session (`0600`) enabling automatic token refresh after expiry.
#[derive(Clone, Serialize, Deserialize)]
pub struct StoredOAuthSession {
    pub gateway_url: String,
    pub workspace: String,
    pub client_id: String,
    pub access_token: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at_unix: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ca_bundle_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drop_target: Option<OfflineDropTarget>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_signing_pubkey_b64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_sub: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sender_registered_for_gen: Option<u64>,
}

impl StoredOAuthSession {
    #[must_use]
    pub fn from_tokens(session: &PkceSession, tokens: &OAuthTokenSet, now_s: i64) -> Self {
        let expires_at_unix = tokens
            .expires_in
            .map(|secs| now_s.saturating_add(i64::try_from(secs).unwrap_or(i64::MAX)));
        Self {
            gateway_url: session.gateway_url.clone(),
            workspace: session.workspace.clone(),
            client_id: session.client_id.clone(),
            access_token: tokens.access_token.clone(),
            refresh_token: tokens.refresh_token.clone(),
            expires_at_unix,
            ca_bundle_path: None,
            drop_target: None,
            owner_signing_pubkey_b64: None,
            account_sub: None,
            sender_registered_for_gen: None,
        }
    }

    pub fn save_0600(&self, path: &Path) -> Result<(), String> {
        let json =
            serde_json::to_vec_pretty(self).map_err(|e| format!("serialize OAuth session: {e}"))?;
        write_atomic_0600(path, &json)
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path)
            .map_err(|e| format!("read OAuth session {}: {e}", path.display()))?;
        serde_json::from_str(&raw)
            .map_err(|e| format!("parse OAuth session {}: {e}", path.display()))
    }

    #[must_use]
    pub fn needs_refresh(&self, now_s: i64) -> bool {
        self.expires_at_unix
            .is_some_and(|exp| now_s.saturating_add(TOKEN_REFRESH_MARGIN_SECS) >= exp)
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

/// Outcome of attempting online capture with automatic `503 NODE_OFFLINE` HPKE fallback.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum GatewayCaptureOutcome {
    Online { status: u16, body: Value },
    OfflineDrop(OfflineDropCommitResult),
}

fn now_unix_s() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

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

pub(crate) fn render_oauth_callback_html(ok: bool, is_android: bool) -> &'static str {
    match (ok, is_android) {
        (true, true) => {
            "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'><meta http-equiv=refresh content='0;url=escurel://oauth-done'><title>Escurel</title><body style='margin:0;min-height:100vh;display:grid;place-items:center;padding:24px;background:#F0F4F8;color:#091D2E;font-family:system-ui,-apple-system,sans-serif'><div style='max-width:420px;width:100%;background:#FFFFFF;border:1px solid rgba(9,29,46,.12);border-radius:12px;padding:24px;box-sizing:border-box'><h1 style='margin:0 0 8px;font-size:18px'>Signed in to Escurel</h1><p style='margin:0 0 16px;color:#42586B;font-size:14px;line-height:1.45'>Returning to Escurel now. If nothing happens, tap below.</p><a href='escurel://oauth-done' style='display:inline-block;padding:10px 16px;border-radius:8px;background:#0B5D56;color:#FFFFFF;text-decoration:none;font-weight:600;font-size:14px'>Open Escurel</a></div></body>"
        }
        (true, false) => {
            "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'><title>Escurel</title><p style='font-family:system-ui,-apple-system,sans-serif;padding:24px;color:#091D2E'>Signed in to Escurel Cloud Gateway. You can close this tab and return to Escurel.</p>"
        }
        (false, true) => {
            "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'><title>Escurel</title><body style='margin:0;min-height:100vh;display:grid;place-items:center;padding:24px;background:#F0F4F8;color:#091D2E;font-family:system-ui,-apple-system,sans-serif'><div style='max-width:420px;width:100%;background:#FFFFFF;border:1px solid rgba(9,29,46,.12);border-radius:12px;padding:24px;box-sizing:border-box'><h1 style='margin:0 0 8px;font-size:18px'>Sign-in could not be completed</h1><p style='margin:0 0 16px;color:#42586B;font-size:14px;line-height:1.45'>Return to Escurel to see what happened and try again.</p><a href='escurel://oauth-done' style='display:inline-block;padding:10px 16px;border-radius:8px;background:#0B5D56;color:#FFFFFF;text-decoration:none;font-weight:600;font-size:14px'>Open Escurel</a></div></body>"
        }
        (false, false) => {
            "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'><title>Escurel</title><p style='font-family:system-ui,-apple-system,sans-serif;padding:24px;color:#091D2E'>Sign-in could not be completed. Return to Escurel and try again.</p>"
        }
    }
}

/// Loop accepting loopback HTTP connections until a `GET /callback?code=...&state=...`
/// arrives (surviving empty browser preconnects, `/favicon.ico`, and chunked header reads).
pub async fn await_loopback_oauth_callback(
    listener: tokio::net::TcpListener,
    expected_state: &str,
    timeout: Duration,
) -> Result<String, String> {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        let rem = deadline.saturating_duration_since(tokio::time::Instant::now());
        if rem.is_zero() {
            return Err("timed out waiting for OAuth browser sign-in".to_owned());
        }
        let (mut stream, _) = tokio::time::timeout(rem, listener.accept())
            .await
            .map_err(|_| "timed out waiting for OAuth browser sign-in".to_owned())?
            .map_err(|e| format!("OAuth loopback accept failed: {e}"))?;

        let mut buf = Vec::with_capacity(2048);
        let mut tmp = [0u8; 2048];
        let read_res = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let n = stream.read(&mut tmp).await?;
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&tmp[..n]);
                if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.len() >= MAX_OAUTH_HEADER_BYTES {
                    break;
                }
            }
            Ok::<(), std::io::Error>(())
        })
        .await;
        if read_res.is_err() || buf.is_empty() {
            // Browser preconnect or dropped socket — keep listening.
            continue;
        }
        let req_text = String::from_utf8_lossy(&buf);
        let request_line = req_text.lines().next().unwrap_or("");
        let mut rl_parts = request_line.split_whitespace();
        let method = rl_parts.next().unwrap_or("");
        let target = rl_parts.next().unwrap_or("");
        let path = target.split('?').next().unwrap_or("");
        if path == "/favicon.ico" {
            let _ = stream
                .write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")
                .await;
            continue;
        }
        if method != "GET" || path != "/callback" {
            let _ = stream
                .write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n")
                .await;
            continue;
        }

        let fake_uri = format!("http://127.0.0.1{target}");
        let code_res = parse_oauth_callback(&fake_uri, expected_state);
        if let Err(ref e) = code_res
            && e.contains("state mismatch")
        {
            let _ = stream
                .write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Type: text/plain; charset=utf-8\r\nConnection: close\r\n\r\nInvalid state")
                .await;
            continue;
        }
        let status = if code_res.is_ok() {
            "200 OK"
        } else {
            "400 Bad Request"
        };
        let html = render_oauth_callback_html(code_res.is_ok(), cfg!(target_os = "android"));
        let resp = format!(
            "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nX-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
            html.len()
        );
        let _ = stream.write_all(resp.as_bytes()).await;
        return code_res;
    }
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
    let mut raw = [0u8; 32];
    raw[..16].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
    raw[16..].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
    let code_verifier = URL_SAFE_NO_PAD.encode(raw);
    let digest = sha256_bytes(code_verifier.as_bytes());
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
///
/// Requests the root `{gateway_url}/mcp` resource audience so the issued OAuth token
/// authorizes multi-KB switching across all exposed workspaces as well as full-node
/// offline-drop operations.
#[must_use]
pub fn build_authorize_url(session: &PkceSession) -> String {
    let resource = format!("{}/mcp", session.gateway_url);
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

/// Parse and verify the `code` from an OAuth callback URI.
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
    code.filter(|s| !s.is_empty())
        .ok_or_else(|| "OAuth callback missing authorization code".to_owned())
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

/// Returns `true` when a gateway HTTP response indicates the target desktop node or local daemon
/// is offline (`503` + `NODE_OFFLINE` / `ESC-UPSTREAM-ERROR` / empty relayed 503 body), triggering
/// automatic RFC 9180 HPKE offline-drop fallback.
#[must_use]
pub fn is_node_offline_error(status: Option<u16>, code: Option<&str>, body: &str) -> bool {
    if status != Some(503) {
        return false;
    }
    if let Some(c) = code {
        return c.eq_ignore_ascii_case("NODE_OFFLINE")
            || c.eq_ignore_ascii_case("ESC-UPSTREAM-ERROR");
    }
    body.contains("NODE_OFFLINE") || body.contains("ESC-UPSTREAM-ERROR") || body.trim().is_empty()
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
    {
        if let Some(dir) = data_dir {
            let p = dir.join("user-cas.pem");
            if p.exists() {
                return Some(p);
            }
        }
        if let Ok(g) = DEBUG_DATA_DIR.read()
            && let Some(ref dir) = *g
        {
            let p = dir.join("user-cas.pem");
            if p.exists() {
                return Some(p);
            }
        }
    }
    let _ = data_dir;
    None
}

/// Resolve a profile's persisted private CA bundle path from `oauth-<profile>.json`,
/// falling back to `ESCUREL_CA_BUNDLE` or the Android DEBUG user CA export.
pub fn resolve_profile_ca_bundle_path(data_dir: &Path, profile_name: &str) -> Option<PathBuf> {
    if crate::profiles::validate_profile_name(profile_name).is_ok() {
        let oauth_path = data_dir.join(format!("oauth-{profile_name}.json"));
        if let Ok(stored) = StoredOAuthSession::load(&oauth_path)
            && let Some(ref raw) = stored.ca_bundle_path
        {
            let p = PathBuf::from(raw.trim());
            if !raw.trim().is_empty() && p.exists() {
                return Some(p);
            }
        }
    }
    resolve_debug_ca_bundle_path(Some(data_dir))
}

/// Build a strict `reqwest::Client` (redirects disabled via `Policy::none()`, TLS verification
/// always enabled, honoring `[network.proxy]`, unconditional loopback bypass, and OS native roots
/// + additive custom/debug CA).
pub fn build_gateway_http_client(
    data_dir: Option<&Path>,
    ca_bundle_override: Option<&Path>,
) -> Result<reqwest::Client, String> {
    let owned_ca = ca_bundle_override
        .map(PathBuf::from)
        .or_else(|| resolve_debug_ca_bundle_path(data_dir));
    let proxy_cfg = escurel_net::load_effective_proxy_config(None, None, owned_ca.as_deref())
        .map_err(|e| format!("invalid proxy configuration: {e}"))?;
    let opts = escurel_net::OutboundClientOptions::new()
        .with_proxy_config(proxy_cfg)
        .with_timeout(Some(Duration::from_secs(60)));
    escurel_net::build_outbound_client(None, opts)
        .map_err(|e| format!("failed to build gateway HTTP client: {e}"))
}

fn format_reqwest_error_chain(prefix: &str, err: &reqwest::Error) -> String {
    let mut msg = format!("{prefix}: {err}");
    let mut src = std::error::Error::source(err);
    while let Some(cause) = src {
        msg.push_str(&format!(": {cause}"));
        src = cause.source();
    }
    msg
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
        .map_err(|e| format_reqwest_error_chain("OAuth registration request failed", &e))?;
    let status = resp.status();
    let val: Value = read_json_limited(
        resp,
        MAX_GATEWAY_CONTROL_BODY_BYTES,
        "invalid OAuth registration response",
    )
    .await?;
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
    // Retry transport-only failures (no HTTP response received) with bounded exponential backoff:
    // on Android the browser briefly holds foreground when redirecting back to loopback,
    // which can momentarily interrupt the backgrounded app's network socket/DNS lookup.
    const MAX_TRANSPORT_RETRIES: usize = 4;
    let mut backoff =
        escurel_net::BackoffConfig::new(Duration::from_millis(400), Duration::from_millis(2500))
            .into_state();
    let mut last_err = None;
    let mut resp_opt = None;
    for attempt in 0..=MAX_TRANSPORT_RETRIES {
        match client
            .post(&url)
            .header(
                CONTENT_TYPE,
                HeaderValue::from_static("application/x-www-form-urlencoded"),
            )
            .body(form.clone())
            .send()
            .await
        {
            Ok(r) => {
                resp_opt = Some(r);
                break;
            }
            Err(e) => {
                last_err = Some(e);
                if attempt < MAX_TRANSPORT_RETRIES {
                    tokio::time::sleep(backoff.next_delay()).await;
                }
            }
        }
    }
    let resp = match resp_opt {
        Some(r) => r,
        None => {
            let e = last_err.expect("at least one attempt ran");
            return Err(format_reqwest_error_chain(
                "OAuth token exchange failed",
                &e,
            ));
        }
    };
    let status = resp.status();
    let val: Value = read_json_limited(
        resp,
        MAX_GATEWAY_CONTROL_BODY_BYTES,
        "invalid OAuth token response",
    )
    .await?;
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
        .map_err(|e| format_reqwest_error_chain("OAuth token refresh failed", &e))?;
    let status = resp.status();
    let val: Value = read_json_limited(
        resp,
        MAX_GATEWAY_CONTROL_BODY_BYTES,
        "invalid OAuth refresh response",
    )
    .await?;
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

/// Best-effort RFC 7009 OAuth 2.1 token revocation (`POST /oauth/revoke`) with a bounded timeout.
/// Returns `true` when the gateway acknowledged revocation with 2xx; returns `false` on any
/// network/timeout/HTTP error so local sign-out is never blocked when offline.
pub async fn revoke_oauth_token_with_client(
    client: &reqwest::Client,
    gateway_url: &str,
    client_id: &str,
    token: &str,
    token_type_hint: Option<&str>,
    timeout: Duration,
) -> bool {
    let Ok(clean_gw) = validate_gateway_url(gateway_url) else {
        return false;
    };
    let clean_tok = token.trim();
    if clean_tok.is_empty() {
        return false;
    }
    let url = format!("{clean_gw}/oauth/revoke");
    let mut form = format!("token={}", pct_encode(clean_tok));
    let clean_cid = client_id.trim();
    if !clean_cid.is_empty() {
        form.push_str("&client_id=");
        form.push_str(&pct_encode(clean_cid));
    }
    if let Some(hint) = token_type_hint.map(str::trim).filter(|s| !s.is_empty()) {
        form.push_str("&token_type_hint=");
        form.push_str(&pct_encode(hint));
    }
    let req = client
        .post(&url)
        .header(
            CONTENT_TYPE,
            HeaderValue::from_static("application/x-www-form-urlencoded"),
        )
        .timeout(timeout)
        .body(form);
    matches!(
        tokio::time::timeout(timeout, req.send()).await,
        Ok(Ok(resp)) if resp.status().is_success()
    )
}

/// Best-effort revoke for a persisted [`StoredOAuthSession`] (prefers `refresh_token` per
/// `escurel-gateway` RFC 7009 grant-family revocation, falling back to `access_token`).
pub async fn revoke_oauth_session_best_effort(
    data_dir: &Path,
    session: &StoredOAuthSession,
    timeout: Duration,
) -> bool {
    let ca_override = session
        .ca_bundle_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.exists());
    let Ok(client) = build_gateway_http_client(Some(data_dir), ca_override.as_deref()) else {
        return false;
    };
    let (token, hint) = match session
        .refresh_token
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(rt) => (rt, Some("refresh_token")),
        None => (session.access_token.as_str(), Some("access_token")),
    };
    revoke_oauth_token_with_client(
        &client,
        &session.gateway_url,
        &session.client_id,
        token,
        hint,
        timeout,
    )
    .await
}

/// Synchronous wrapper around [`revoke_oauth_session_best_effort`] for blocking sign-out paths.
pub fn revoke_oauth_session_best_effort_blocking(
    data_dir: &Path,
    session: &StoredOAuthSession,
    timeout: Duration,
) -> bool {
    let dd = data_dir.to_path_buf();
    let sess = session.clone();
    let run = move || -> bool {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            return false;
        };
        rt.block_on(revoke_oauth_session_best_effort(&dd, &sess, timeout))
    };
    if tokio::runtime::Handle::try_current().is_ok() {
        std::thread::spawn(run).join().unwrap_or(false)
    } else {
        run()
    }
}

/// Collect persisted [`StoredOAuthSession`]s to revoke before sign-out (`Some(name)` for one
/// profile, or `None` for every `oauth-*.json` in `data_dir`).
#[must_use]
pub fn load_oauth_sessions_for_revoke(
    data_dir: &Path,
    name: Option<&str>,
) -> Vec<StoredOAuthSession> {
    if let Some(target_name) = name.map(str::trim).filter(|s| !s.is_empty()) {
        if crate::profiles::validate_profile_name(target_name).is_err() {
            return Vec::new();
        }
        return StoredOAuthSession::load(&data_dir.join(format!("oauth-{target_name}.json")))
            .into_iter()
            .collect();
    }
    let mut sessions = Vec::new();
    if let Ok(entries) = std::fs::read_dir(data_dir) {
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if !ft.is_file() {
                continue;
            }
            if let Some(fname) = entry.file_name().to_str()
                && fname.starts_with("oauth-")
                && fname.ends_with(".json")
                && let Ok(sess) = StoredOAuthSession::load(&entry.path())
            {
                sessions.push(sess);
            }
        }
    }
    sessions
}

/// Ensure a persisted OAuth session has a fresh access token, serialized across concurrent callers,
/// atomically updating both `oauth-*.json` and (if provided) `token-*.txt`.
pub async fn ensure_fresh_access_token(
    client: &reqwest::Client,
    session_path: &Path,
) -> Result<String, String> {
    ensure_fresh_access_token_with_mirror(client, session_path, None).await
}

/// Extract the authenticated account `sub` from the JWT payload first (avoiding
/// unnecessary `401 /api/me` requests on gateways where `/api/me` requires an SSO cookie),
/// falling back to `GET /api/me` for opaque tokens. Fails closed if neither yields a subject.
pub async fn fetch_account_sub(
    client: &reqwest::Client,
    gateway_url: &str,
    access_token: &str,
) -> Result<String, String> {
    let parts: Vec<&str> = access_token.trim().split('.').collect();
    if parts.len() == 3
        && let Ok(raw) = URL_SAFE_NO_PAD.decode(parts[1])
        && let Ok(claims) = serde_json::from_slice::<Value>(&raw)
        && let Some(sub) = claims
            .get("sub")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    {
        return Ok(sub.to_owned());
    }
    let clean_gw = validate_gateway_url(gateway_url)?;
    let url = format!("{clean_gw}/api/me");
    let bearer = HeaderValue::from_str(&format!("Bearer {}", access_token.trim()))
        .map_err(|_| "access token contains invalid HTTP header characters".to_owned())?;
    if let Ok(resp) = client.get(&url).header(AUTHORIZATION, bearer).send().await
        && resp.status().is_success()
        && let Ok(val) = read_json_limited::<Value>(
            resp,
            MAX_GATEWAY_CONTROL_BODY_BYTES,
            "invalid /api/me response",
        )
        .await
        && let Some(sub) = val
            .get("sub")
            .or_else(|| val.get("user").and_then(|u| u.get("sub")))
            .or_else(|| val.get("email"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    {
        return Ok(sub.to_owned());
    }
    Err("could not determine authenticated gateway account subject (`sub`)".to_owned())
}

/// Remove cached offline-drop envelope and part files once a drop reaches a terminal receipt state.
pub fn clear_cached_offline_drop(
    cache_dir: Option<&Path>,
    target: &OfflineDropTarget,
    event_id: &str,
) {
    let Some(dir) = cache_dir else {
        return;
    };
    let stem = cache_stem(event_id, &target.enc_kid, target.enrollment_gen);
    let prefix = format!("{stem}.");
    if let Ok(rd) = std::fs::read_dir(dir) {
        for entry in rd.flatten() {
            if let Some(name) = entry.file_name().to_str()
                && name.starts_with(&prefix)
            {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

pub async fn ensure_fresh_access_token_with_mirror(
    client: &reqwest::Client,
    session_path: &Path,
    token_file_mirror: Option<&Path>,
) -> Result<String, String> {
    ensure_fresh_access_token_with_mirror_opts(client, session_path, token_file_mirror, false, None)
        .await
}

pub async fn ensure_fresh_access_token_with_mirror_opts(
    client: &reqwest::Client,
    session_path: &Path,
    token_file_mirror: Option<&Path>,
    force_refresh: bool,
    rejected_token: Option<&str>,
) -> Result<String, String> {
    let _guard = OAUTH_REFRESH_LOCK.lock().await;
    let mut stored = StoredOAuthSession::load(session_path)?;
    let now_s = now_unix_s();
    let should_refresh = stored.needs_refresh(now_s)
        || (force_refresh
            && rejected_token.is_none_or(|rej| rej.trim() == stored.access_token.trim()));
    if should_refresh {
        let Some(ref rt) = stored.refresh_token else {
            return Err(
                "OAuth refresh rejected: session expired; please sign in again.".to_owned(),
            );
        };
        let refreshed =
            refresh_oauth_token(client, &stored.gateway_url, &stored.client_id, rt).await?;
        stored.access_token = refreshed.access_token;
        if refreshed.refresh_token.is_some() {
            stored.refresh_token = refreshed.refresh_token;
        }
        stored.expires_at_unix = refreshed
            .expires_in
            .map(|secs| now_s.saturating_add(i64::try_from(secs).unwrap_or(i64::MAX)));
        stored.save_0600(session_path)?;
    }
    if let Some(mirror) = token_file_mirror {
        write_atomic_0600(mirror, stored.access_token.as_bytes())?;
    }
    Ok(stored.access_token)
}

fn cache_stem(event_id: &str, enc_kid: &str, enrollment_gen: u64) -> String {
    let key = format!("{event_id}|{enc_kid}|{enrollment_gen}");
    sha256_hex(key.as_bytes())
}

pub fn has_cached_offline_drop(
    cache_dir: Option<&Path>,
    target: &OfflineDropTarget,
    event_id: &str,
) -> bool {
    cache_dir.is_some_and(|dir| {
        dir.join(format!(
            "{}.envelope.json",
            cache_stem(event_id, &target.enc_kid, target.enrollment_gen)
        ))
        .exists()
    })
}

/// Return `(expires_at_unix, ciphertext_sha256)` for a cached offline-drop envelope if present.
pub fn cached_offline_drop_info(
    cache_dir: Option<&Path>,
    target: &OfflineDropTarget,
    event_id: &str,
) -> Option<(i64, String)> {
    let dir = cache_dir?;
    let env_path = dir.join(format!(
        "{}.envelope.json",
        cache_stem(event_id, &target.enc_kid, target.enrollment_gen)
    ));
    let raw = std::fs::read_to_string(env_path).ok()?;
    let env: DropEnvelope = serde_json::from_str(&raw).ok()?;
    Some((env.aad.expires_at_unix, env.ciphertext_sha256))
}

fn load_or_seal_drop(
    cache_dir: Option<&Path>,
    target: &OfflineDropTarget,
    sender_signing_key: &SigningKey,
    req: &OfflineDropRequest,
) -> Result<(DropEnvelope, Vec<DropPart>, i64), String> {
    let now_s = now_unix_s();
    let ttl_s = if req.ttl_sec > 0 {
        req.ttl_sec
    } else {
        DEFAULT_DROP_TTL_SEC
    };
    let safety_margin = CACHED_DROP_EXPIRY_SAFETY_MARGIN_SECS.min(ttl_s / 4);
    let stem = cache_stem(&req.event_id, &target.enc_kid, target.enrollment_gen);
    if let Some(dir) = cache_dir {
        let env_path = dir.join(format!("{stem}.envelope.json"));
        if env_path.exists() {
            let raw = std::fs::read_to_string(&env_path)
                .map_err(|e| format!("read cached offline-drop envelope: {e}"))?;
            let env: DropEnvelope = serde_json::from_str(&raw)
                .map_err(|e| format!("parse cached offline-drop envelope: {e}"))?;
            // Check expiry (with safety margin) so items queued while offline >7 days
            // re-seal fresh instead of wedging permanently on an expired ciphertext!
            if env.aad.expires_at_unix > now_s.saturating_add(safety_margin) {
                let mut parts = Vec::with_capacity(env.parts.len());
                for meta in &env.parts {
                    let p_path = dir.join(format!("{stem}.part.{}.bin", meta.index));
                    let bytes = std::fs::read(&p_path).map_err(|e| {
                        format!(
                            "corrupt offline-drop cache: missing part {} ({e}); refusing to re-seal",
                            meta.index
                        )
                    })?;
                    parts.push(DropPart {
                        index: meta.index,
                        sha256: meta.sha256.clone(),
                        bytes,
                    });
                }
                return Ok((env, parts, ttl_s));
            }
            clear_cached_offline_drop(cache_dir, target, &req.event_id);
        }
    }

    let pub_bytes = URL_SAFE_NO_PAD
        .decode(target.hpke_public_key_b64url.trim())
        .map_err(|e| format!("invalid desktop HPKE public key base64url: {e}"))?;
    let recipient_pub = PublicKey::from_sec1_bytes(&pub_bytes)
        .map_err(|e| format!("invalid desktop HPKE P-256 public key: {e}"))?;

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

    // Persist sealed ciphertext BEFORE upload so retries reuse identical bytes (zero EVENT_ID_CONFLICT).
    if let Some(dir) = cache_dir {
        let env_bytes = serde_json::to_vec(&envelope)
            .map_err(|e| format!("serialize offline-drop envelope: {e}"))?;
        for p in &parts {
            write_atomic_0600(&dir.join(format!("{stem}.part.{}.bin", p.index)), &p.bytes)?;
        }
        write_atomic_0600(&dir.join(format!("{stem}.envelope.json")), &env_bytes)?;
    }
    Ok((envelope, parts, ttl_s))
}

/// Seal (or load persisted ciphertext for idempotent retry) and upload via `begin -> part -> commit`.
pub async fn seal_and_upload_offline_drop(
    client: &reqwest::Client,
    access_token: &str,
    target: &OfflineDropTarget,
    sender_signing_key: &SigningKey,
    req: &OfflineDropRequest,
) -> Result<OfflineDropCommitResult, String> {
    seal_and_upload_offline_drop_cached(client, access_token, target, sender_signing_key, req, None)
        .await
}

/// Idempotent variant that persists sealed envelope + parts under `cache_dir` before uploading.
pub async fn seal_and_upload_offline_drop_cached(
    client: &reqwest::Client,
    access_token: &str,
    target: &OfflineDropTarget,
    sender_signing_key: &SigningKey,
    req: &OfflineDropRequest,
    cache_dir: Option<&Path>,
) -> Result<OfflineDropCommitResult, String> {
    let clean_gw = validate_gateway_url(&target.gateway_url)?;
    validate_workspace_segment(&target.workspace)?;
    let (envelope, parts, ttl_s) = load_or_seal_drop(cache_dir, target, sender_signing_key, req)?;
    let now_s = now_unix_s();

    let bearer = HeaderValue::from_str(&format!("Bearer {}", access_token.trim()))
        .map_err(|_| "access token contains invalid HTTP header characters".to_owned())?;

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
    let begin_json: Value = read_json_limited(
        begin_resp,
        MAX_GATEWAY_CONTROL_BODY_BYTES,
        "invalid offline drop begin response",
    )
    .await?;
    if !begin_status.is_success() {
        let code = begin_json
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("");
        let msg = begin_json
            .get("message")
            .or_else(|| begin_json.get("error"))
            .and_then(Value::as_str)
            .unwrap_or("unknown");
        return Err(format!(
            "offline drop begin rejected (HTTP {begin_status} {code}): {msg}"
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
            let txt = escurel_net::read_text_limited_lossy(resp, MAX_GATEWAY_ERROR_BODY_BYTES)
                .await
                .map_err(|e| {
                    format!(
                        "offline drop part {} rejected (HTTP {st}, unreadable body: {e})",
                        part.index
                    )
                })?;
            // Treat explicit "already committed" responses as `on_its_way` so receipt polling
            // completes them; propagate all other `DROP_PART_FAILED` errors cleanly.
            if st.as_u16() == 400
                && (txt.contains("already committed") || txt.contains("already_committed"))
            {
                return Ok(OfflineDropCommitResult {
                    drop_id,
                    event_id: req.event_id.clone(),
                    expires_at_unix,
                    status: "on_its_way".to_owned(),
                    already_committed: true,
                });
            }
            return Err(format!(
                "offline drop part {} rejected (HTTP {st}): {txt}",
                part.index
            ));
        }
    }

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
    let commit_json: Value = read_json_limited(
        commit_resp,
        MAX_GATEWAY_CONTROL_BODY_BYTES,
        "invalid offline drop commit response",
    )
    .await?;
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

/// Validated desktop drop-key descriptor returned by `escurel_gateway_bootstrap` or
/// `escurel gateway export-drop-key`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedDropKeyDescriptor {
    pub drop_target: OfflineDropTarget,
    pub owner_signing_pubkey_b64: String,
    pub sender_registered: bool,
}

/// Outcome of attempting automatic zero-CLI drop-key & sender-key bootstrap over `/w/{ws}/mcp`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BootstrapDropKeyOutcome {
    /// Desktop returned a valid signed descriptor; caller may TOFU-pin (if empty) or verify match.
    Descriptor(ValidatedDropKeyDescriptor),
    /// Desktop is online, but does not yet implement `escurel_gateway_bootstrap` (older desktop).
    UnsupportedByDesktop,
    /// Desktop is offline (`503 NODE_OFFLINE`) or unreachable right now.
    DesktopOffline,
}

/// Structured failure from automatic drop-key bootstrap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BootstrapDropKeyError {
    AuthRejected(u16, String),
    AmbiguousNode,
    InvalidDescriptor(String),
    Other(String),
}

impl std::fmt::Display for BootstrapDropKeyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AuthRejected(401, _) => {
                f.write_str("Your sign-in expired. Please sign in again.")
            }
            Self::AuthRejected(403, _) => {
                f.write_str("This account doesn't have permission to post to this workspace.")
            }
            Self::AuthRejected(_, msg) => f.write_str(msg),
            Self::AmbiguousNode => f.write_str(
                "Multiple computers are connected to this workspace. Reconnect in Settings.",
            ),
            Self::InvalidDescriptor(msg) | Self::Other(msg) => f.write_str(msg),
        }
    }
}

/// Structured failure from online workspace-routed capture (when no drop-key is pinned yet).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OnlineWorkspaceSendError {
    DesktopOffline,
    AuthRejected(u16, String),
    PayloadTooLarge,
    AmbiguousNode,
    Other(String),
}

impl std::fmt::Display for OnlineWorkspaceSendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DesktopOffline => f.write_str("Waiting for your computer to reconnect"),
            Self::AuthRejected(401, _) => {
                f.write_str("Your sign-in expired. Please sign in again.")
            }
            Self::AuthRejected(403, _) => {
                f.write_str("This account doesn't have permission to post to this workspace.")
            }
            Self::AuthRejected(_, msg) => f.write_str(msg),
            Self::PayloadTooLarge => f.write_str("This file is too large to send."),
            Self::AmbiguousNode => f.write_str(
                "Multiple computers are connected to this workspace. Reconnect in Settings.",
            ),
            Self::Other(msg) => f.write_str(msg),
        }
    }
}

fn canonical_p256_b64url(raw_b64: &str) -> Result<(p256::ecdsa::VerifyingKey, String), String> {
    let vk = crate::device_keys::parse_p256_public_key_b64(raw_b64)?;
    let canon = URL_SAFE_NO_PAD.encode(vk.to_encoded_point(false).as_bytes());
    Ok((vk, canon))
}

/// Strictly validate a desktop drop-key descriptor JSON object (`gateway_origin` binding,
/// positive `enrollment_gen`, valid uncompressed P-256 keys, and optional/required ES256
/// proof-of-possession signature `descriptor_sig`).
pub fn parse_and_validate_drop_key_descriptor(
    val: &Value,
    expected_gateway_url: &str,
    workspace: &str,
    require_signature: bool,
) -> Result<ValidatedDropKeyDescriptor, String> {
    let clean_gw = validate_gateway_url(expected_gateway_url)?;
    validate_workspace_segment(workspace)?;
    let req_str = |k: &str| -> Result<String, String> {
        let s = val
            .get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("drop-key descriptor missing `{k}`"))?;
        if s.chars().any(char::is_control) {
            return Err(format!(
                "drop-key descriptor field `{k}` contains control characters"
            ));
        }
        Ok(s.to_owned())
    };
    let node_id = req_str("node_id")?;
    let tenant_id = req_str("tenant_id")?;
    let enc_kid = req_str("enc_kid")?;
    let hpke_pub_raw = req_str("hpke_public_key_b64url")?;
    let owner_sig_raw = req_str("owner_signing_pubkey_b64")?;
    let (owner_vk, owner_sig_canon) = canonical_p256_b64url(&owner_sig_raw)
        .map_err(|e| format!("invalid owner_signing_pubkey_b64: {e}"))?;
    let (_, hpke_pub_canon) = canonical_p256_b64url(&hpke_pub_raw)
        .map_err(|e| format!("invalid hpke_public_key_b64url: {e}"))?;

    let expected_gw_key = normalize_gateway_url_key(&clean_gw);
    let mut saw_url_field = false;
    let mut signed_origin_str: Option<String> = None;
    for key in ["gateway_origin", "gateway_url"] {
        if let Some(raw_val) = val.get(key) {
            let Some(s) = raw_val.as_str().map(str::trim).filter(|s| !s.is_empty()) else {
                return Err(format!(
                    "drop-key descriptor field `{key}` must be a non-empty URL string"
                ));
            };
            if s.chars().any(char::is_control) {
                return Err(format!(
                    "drop-key descriptor field `{key}` contains control characters"
                ));
            }
            if normalize_gateway_url_key(s) != expected_gw_key {
                return Err(format!(
                    "drop-key descriptor `{key}` does not match this profile's gateway URL"
                ));
            }
            if signed_origin_str.is_none() {
                signed_origin_str = Some(s.trim_end_matches('/').to_owned());
            }
            saw_url_field = true;
        }
    }
    if !saw_url_field {
        return Err(
            "drop-key descriptor missing `gateway_url` / `gateway_origin` binding".to_owned(),
        );
    }
    let enrollment_gen = val
        .get("enrollment_gen")
        .and_then(Value::as_u64)
        .filter(|&g| g > 0)
        .ok_or_else(|| "drop-key descriptor missing valid `enrollment_gen`".to_owned())?;

    let hpke_alg_opt = match val.get("hpke_alg") {
        Some(raw) => {
            let alg = raw
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    "drop-key descriptor `hpke_alg` must be a non-empty string".to_owned()
                })?;
            if alg != escurel_offline_drop::keypair::HPKE_ALG_LABEL {
                return Err(format!(
                    "drop-key descriptor uses unsupported `hpke_alg` `{alg}`"
                ));
            }
            Some(alg.to_owned())
        }
        None => None,
    };

    let sig_opt = val
        .get("descriptor_sig")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if require_signature && sig_opt.is_none() {
        return Err("desktop security descriptor missing signature".to_owned());
    }
    if let Some(sig_b64) = sig_opt {
        let hpke_alg =
            hpke_alg_opt.ok_or_else(|| "drop-key descriptor missing `hpke_alg`".to_owned())?;
        let origin_for_sig = signed_origin_str.as_deref().unwrap_or(clean_gw.as_str());
        let msg = canonical_drop_key_descriptor_message(
            origin_for_sig,
            &tenant_id,
            &node_id,
            enrollment_gen,
            &enc_kid,
            &hpke_pub_raw,
            &hpke_alg,
            &owner_sig_raw,
        )
        .map_err(|e| format!("invalid drop-key descriptor transcript: {e}"))?;
        let sig_bytes = URL_SAFE_NO_PAD
            .decode(sig_b64)
            .map_err(|_| "desktop security descriptor signature encoding invalid".to_owned())?;
        if sig_bytes.len() != 64 {
            return Err("desktop security descriptor signature length invalid".to_owned());
        }
        let sig = Signature::from_slice(&sig_bytes)
            .map_err(|_| "desktop security descriptor signature invalid".to_owned())?;
        owner_vk
            .verify(msg.as_bytes(), &sig)
            .map_err(|_| "desktop security descriptor signature verification failed".to_owned())?;
    }

    let sender_registered = val
        .get("sender_registered")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    Ok(ValidatedDropKeyDescriptor {
        drop_target: OfflineDropTarget {
            gateway_url: clean_gw,
            tenant_id,
            node_id,
            enrollment_gen,
            enc_kid,
            hpke_public_key_b64url: hpke_pub_canon,
            workspace: workspace.to_owned(),
        },
        owner_signing_pubkey_b64: owner_sig_canon,
        sender_registered,
    })
}

fn descriptors_match_pin(
    existing_target: &OfflineDropTarget,
    existing_owner_pk: &str,
    candidate: &ValidatedDropKeyDescriptor,
) -> bool {
    let existing_pk_canon = canonical_p256_b64url(existing_owner_pk)
        .map(|(_, c)| c)
        .unwrap_or_else(|_| existing_owner_pk.trim().to_owned());
    let existing_hpke_canon = canonical_p256_b64url(&existing_target.hpke_public_key_b64url)
        .map(|(_, c)| c)
        .unwrap_or_else(|_| existing_target.hpke_public_key_b64url.trim().to_owned());
    existing_target.tenant_id == candidate.drop_target.tenant_id
        && existing_target.node_id == candidate.drop_target.node_id
        && existing_target.enrollment_gen == candidate.drop_target.enrollment_gen
        && existing_target.enc_kid == candidate.drop_target.enc_kid
        && existing_hpke_canon == candidate.drop_target.hpke_public_key_b64url
        && existing_pk_canon == candidate.owner_signing_pubkey_b64
}

/// Strictly enforce TOFU pinning for a gateway OAuth profile:
/// - Pins ONLY when both `drop_target` and `owner_signing_pubkey_b64` are currently empty.
/// - Succeeds idempotently if already pinned to the EXACT same desktop identity/keys (updating
///   `sender_registered_for_gen` when newly registered).
/// - Fails closed without modifying disk if pinned to any DIFFERENT key or in a partial pin state!
pub async fn tofu_pin_drop_key(
    data_dir: &Path,
    profile_name: &str,
    validated: &ValidatedDropKeyDescriptor,
) -> Result<(), String> {
    crate::profiles::validate_profile_name(profile_name)?;
    let oauth_path = data_dir.join(format!("oauth-{profile_name}.json"));
    let _oauth_guard = lock_oauth_session().await;
    let mut stored = StoredOAuthSession::load(&oauth_path)?;
    if normalize_gateway_url_key(&stored.gateway_url)
        != normalize_gateway_url_key(&validated.drop_target.gateway_url)
    {
        return Err(
            "Could not verify your computer's security key. Sign out in Settings and sign in again to reconnect."
                .to_owned(),
        );
    }

    match (&stored.drop_target, &stored.owner_signing_pubkey_b64) {
        (None, None) => {
            let mut pinned_target = validated.drop_target.clone();
            pinned_target.gateway_url = stored.gateway_url.clone();
            pinned_target.workspace = stored.workspace.clone();
            stored.drop_target = Some(pinned_target.clone());
            stored.owner_signing_pubkey_b64 = Some(validated.owner_signing_pubkey_b64.clone());
            if validated.sender_registered {
                stored.sender_registered_for_gen = Some(pinned_target.enrollment_gen);
            }
            stored.save_0600(&oauth_path)?;

            let store_lock = crate::profiles::profile_store_lock(data_dir);
            let _sguard = store_lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let pstore = crate::profiles::ProfileStore::new(data_dir.to_path_buf());
            let mut all = pstore.load()?;
            if let Some(rec) = all.iter_mut().find(|r| r.name == profile_name) {
                rec.owner_node = Some(pinned_target.node_id.clone());
                rec.owner_signing_pubkey_b64 = Some(validated.owner_signing_pubkey_b64.clone());
                rec.hpke_public_key_b64 = Some(pinned_target.hpke_public_key_b64url.clone());
                rec.hpke_thumbprint = Some(pinned_target.enc_kid.clone());
                pstore.save(&all)?;
            }
            Ok(())
        }
        (Some(existing_dt), Some(existing_pk)) => {
            if !descriptors_match_pin(existing_dt, existing_pk, validated) {
                return Err(
                    "Your computer's security key changed. Sign out in Settings and sign in again to reconnect."
                        .to_owned(),
                );
            }
            if validated.sender_registered
                && stored.sender_registered_for_gen != Some(existing_dt.enrollment_gen)
            {
                stored.sender_registered_for_gen = Some(existing_dt.enrollment_gen);
                stored.save_0600(&oauth_path)?;
            }
            Ok(())
        }
        _ => Err(
            "Your computer's security key is incomplete. Sign out in Settings and sign in again to reconnect."
                .to_owned(),
        ),
    }
}

/// Call `escurel_gateway_bootstrap` over `POST {gateway_url}/w/{workspace}/mcp` (or
/// `POST {gateway_url}/n/{node}/w/{workspace}/mcp` when `explicit_node_id` is pinned) with a
/// signed sender proof-of-possession so the desktop auto-registers this device's sender key and
/// returns its ES256-signed drop-key descriptor in a single round-trip (works on live
/// `escurel-gateway` with zero gateway changes!).
pub async fn bootstrap_drop_key_over_mcp(
    client: &reqwest::Client,
    gateway_url: &str,
    workspace: &str,
    explicit_node_id: Option<&str>,
    access_token: &str,
    sender_signing_key: &SigningKey,
    sender_device_id: &str,
) -> Result<BootstrapDropKeyOutcome, BootstrapDropKeyError> {
    let clean_gw = validate_gateway_url(gateway_url).map_err(BootstrapDropKeyError::Other)?;
    validate_workspace_segment(workspace).map_err(BootstrapDropKeyError::Other)?;
    let bearer = HeaderValue::from_str(&format!("Bearer {}", access_token.trim()))
        .map_err(|_| BootstrapDropKeyError::Other("invalid access token header".to_owned()))?;

    let pub_sec1 = sender_signing_key
        .verifying_key()
        .to_encoded_point(false)
        .as_bytes()
        .to_vec();
    let pub_std_b64 = BASE64_STANDARD.encode(&pub_sec1);
    let ts = now_unix_s();
    let nonce = uuid::Uuid::new_v4().simple().to_string();
    let pop_msg = canonical_sender_bootstrap_pop_message(
        &clean_gw,
        workspace,
        sender_device_id,
        &pub_std_b64,
        ts,
        &nonce,
    )
    .map_err(|e| BootstrapDropKeyError::Other(e.to_string()))?;
    let pop_sig: Signature = sender_signing_key.sign(pop_msg.as_bytes());
    let pop_sig_b64 = URL_SAFE_NO_PAD.encode(pop_sig.to_bytes());

    let url = match explicit_node_id.map(str::trim).filter(|s| !s.is_empty()) {
        Some(node_id) => format!(
            "{clean_gw}/n/{}/w/{}/mcp",
            pct_encode(node_id),
            pct_encode(workspace)
        ),
        None => format!("{clean_gw}/w/{}/mcp", pct_encode(workspace)),
    };
    let rpc = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": GATEWAY_BOOTSTRAP_TOOL,
            "arguments": {
                "sender_device_id": sender_device_id,
                "sender_pubkey_sec1_b64": pub_std_b64,
                "sender_pop_ts": ts,
                "sender_pop_nonce": nonce,
                "sender_pop_sig": pop_sig_b64,
            }
        }
    });
    let resp = match client
        .post(&url)
        .header(AUTHORIZATION, bearer)
        .header(CONTENT_TYPE, HeaderValue::from_static("application/json"))
        .json(&rpc)
        .send()
        .await
    {
        Ok(r) => r,
        Err(_) => return Ok(BootstrapDropKeyOutcome::DesktopOffline),
    };
    let status = resp.status().as_u16();
    let text = escurel_net::read_text_limited_lossy(resp, MAX_GATEWAY_MCP_BODY_BYTES)
        .await
        .map_err(|e| {
            BootstrapDropKeyError::Other(format!("gateway bootstrap response failed: {e}"))
        })?;
    let parsed: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({ "raw": text }));
    let err_code = parsed.get("error").and_then(Value::as_str);

    if is_node_offline_error(Some(status), err_code, &text) || status == 502 || status == 504 {
        return Ok(BootstrapDropKeyOutcome::DesktopOffline);
    }
    if status == 401 || status == 403 {
        return Err(BootstrapDropKeyError::AuthRejected(status, text));
    }
    if status == 400 && (err_code == Some("AMBIGUOUS_NODE") || text.contains("AMBIGUOUS_NODE")) {
        return Err(BootstrapDropKeyError::AmbiguousNode);
    }
    if matches!(status, 404 | 405 | 501) {
        return Ok(BootstrapDropKeyOutcome::UnsupportedByDesktop);
    }
    if !(200..300).contains(&status) {
        return Err(BootstrapDropKeyError::Other(format!(
            "Could not reach your computer (HTTP {status})."
        )));
    }

    if let Some(err_obj) = parsed.get("error").filter(|v| v.is_object()) {
        let code_num = err_obj.get("code").and_then(Value::as_i64);
        let msg = err_obj
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        if matches!(code_num, Some(-32601) | Some(-32602))
            || msg.contains("unknown tool")
            || msg.contains("not found")
            || msg.contains("not enabled")
            || msg.contains("unknown method")
        {
            return Ok(BootstrapDropKeyOutcome::UnsupportedByDesktop);
        }
        return Err(BootstrapDropKeyError::Other(
            "Could not sync with your computer right now.".to_owned(),
        ));
    }

    if parsed.pointer("/result/isError").and_then(Value::as_bool) == Some(true) {
        let err_txt = parsed
            .pointer("/result/content/0/text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        if err_txt.contains("unknown tool")
            || err_txt.contains("not found")
            || err_txt.contains("not enabled")
        {
            return Ok(BootstrapDropKeyOutcome::UnsupportedByDesktop);
        }
        return Err(BootstrapDropKeyError::InvalidDescriptor(
            "Could not verify your computer's security key. Sign out in Settings and sign in again to reconnect."
                .to_owned(),
        ));
    }

    let desc_val = parsed
        .pointer("/result/structuredContent")
        .filter(|v| v.is_object())
        .cloned()
        .or_else(|| {
            parsed
                .pointer("/result/content/0/text")
                .and_then(Value::as_str)
                .and_then(|s| serde_json::from_str::<Value>(s).ok())
                .filter(|v| v.is_object())
        })
        .ok_or_else(|| {
            BootstrapDropKeyError::InvalidDescriptor(
                "Could not verify your computer's security key. Sign out in Settings and sign in again to reconnect."
                    .to_owned(),
            )
        })?;

    let validated = parse_and_validate_drop_key_descriptor(&desc_val, &clean_gw, workspace, true)
        .map_err(|_| {
            BootstrapDropKeyError::InvalidDescriptor(
                "Could not verify your computer's security key. Sign out in Settings and sign in again to reconnect."
                    .to_owned(),
            )
        })?;
    Ok(BootstrapDropKeyOutcome::Descriptor(validated))
}

/// High-level helper to bootstrap & TOFU-pin (or verify existing pin + register sender key)
/// for an OAuth gateway profile, retrying once on HTTP 401 with a forced OAuth refresh.
pub async fn bootstrap_and_pin_oauth_profile(
    data_dir: &Path,
    profile_name: &str,
    workspace_hint: Option<&str>,
) -> Result<BootstrapDropKeyOutcome, BootstrapDropKeyError> {
    crate::profiles::validate_profile_name(profile_name).map_err(BootstrapDropKeyError::Other)?;
    let oauth_path = data_dir.join(format!("oauth-{profile_name}.json"));
    let tok_path = data_dir.join(format!("token-{profile_name}.txt"));
    let stored = StoredOAuthSession::load(&oauth_path).map_err(BootstrapDropKeyError::Other)?;
    let workspace = workspace_hint
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(stored.workspace.as_str())
        .to_owned();
    let ca_path = stored.ca_bundle_path.as_deref().map(Path::new);
    let client =
        build_gateway_http_client(Some(data_dir), ca_path).map_err(BootstrapDropKeyError::Other)?;
    let key_store = crate::device_keys::FileDeviceKeyStore::new(data_dir.join("device.key"));
    let _kp = crate::device_keys::DeviceSigningKeypair::load_or_create(&key_store)
        .map_err(BootstrapDropKeyError::Other)?;
    let sk_bytes = crate::device_keys::DeviceKeyStore::load(&key_store)
        .map_err(BootstrapDropKeyError::Other)?
        .ok_or_else(|| BootstrapDropKeyError::Other("device signing key missing".to_owned()))?;
    let signing_key = SigningKey::from_slice(&sk_bytes)
        .map_err(|e| BootstrapDropKeyError::Other(format!("invalid device signing key: {e}")))?;
    let pub_sec1 = signing_key.verifying_key().to_encoded_point(false);
    let sender_device_id = derive_sender_device_id(pub_sec1.as_bytes())
        .map_err(|e| BootstrapDropKeyError::Other(e.to_string()))?;

    let access_token = ensure_fresh_access_token_with_mirror(&client, &oauth_path, Some(&tok_path))
        .await
        .map_err(|msg| {
            let low = msg.to_ascii_lowercase();
            if low.contains("invalid_grant")
                || low.contains("refresh rejected")
                || low.contains("http 401")
                || low.contains("expired")
            {
                BootstrapDropKeyError::AuthRejected(401, msg)
            } else {
                BootstrapDropKeyError::Other(msg)
            }
        })?;

    let explicit_node_id = stored.drop_target.as_ref().map(|t| t.node_id.clone());

    let outcome = match bootstrap_drop_key_over_mcp(
        &client,
        &stored.gateway_url,
        &workspace,
        explicit_node_id.as_deref(),
        &access_token,
        &signing_key,
        &sender_device_id,
    )
    .await
    {
        Err(BootstrapDropKeyError::AuthRejected(401, _)) => {
            let refreshed = ensure_fresh_access_token_with_mirror_opts(
                &client,
                &oauth_path,
                Some(&tok_path),
                true,
                Some(&access_token),
            )
            .await
            .map_err(|msg| BootstrapDropKeyError::AuthRejected(401, msg))?;
            bootstrap_drop_key_over_mcp(
                &client,
                &stored.gateway_url,
                &workspace,
                explicit_node_id.as_deref(),
                &refreshed,
                &signing_key,
                &sender_device_id,
            )
            .await?
        }
        other => other?,
    };

    if let BootstrapDropKeyOutcome::Descriptor(ref validated) = outcome {
        tofu_pin_drop_key(data_dir, profile_name, validated)
            .await
            .map_err(BootstrapDropKeyError::InvalidDescriptor)?;
    }
    Ok(outcome)
}

/// Online-only capture via workspace-routed gateway endpoints (`/w/{ws}/ingest/{begin,part,commit}`
/// for files/screenshots/non-empty text, and `/w/{ws}/mcp` `capture_event` for empty text).
/// Works against live `escurel-gateway` even before a desktop drop-key has been pinned.
/// NEVER attempts an unencrypted offline drop when the desktop is offline!
pub async fn send_capture_online_workspace(
    client: &reqwest::Client,
    gateway_url: &str,
    workspace: &str,
    access_token: &str,
    req: &OfflineDropRequest,
) -> Result<GatewayCaptureOutcome, OnlineWorkspaceSendError> {
    let clean_gw = validate_gateway_url(gateway_url).map_err(OnlineWorkspaceSendError::Other)?;
    validate_workspace_segment(workspace).map_err(OnlineWorkspaceSendError::Other)?;
    let bearer = HeaderValue::from_str(&format!("Bearer {}", access_token.trim()))
        .map_err(|_| OnlineWorkspaceSendError::Other("invalid access token header".to_owned()))?;
    let ws_enc = pct_encode(workspace);

    let map_status_err = |status: u16, body: &str| -> OnlineWorkspaceSendError {
        let parsed: Value = serde_json::from_str(body).unwrap_or_else(|_| json!({}));
        let code = parsed.get("error").and_then(Value::as_str);
        if is_node_offline_error(Some(status), code, body) || status == 502 || status == 504 {
            return OnlineWorkspaceSendError::DesktopOffline;
        }
        if status == 401 || status == 403 {
            return OnlineWorkspaceSendError::AuthRejected(status, body.to_owned());
        }
        if status == 413 {
            return OnlineWorkspaceSendError::PayloadTooLarge;
        }
        if status == 400 && (code == Some("AMBIGUOUS_NODE") || body.contains("AMBIGUOUS_NODE")) {
            return OnlineWorkspaceSendError::AmbiguousNode;
        }
        OnlineWorkspaceSendError::Other(format!("Could not deliver capture (HTTP {status})."))
    };

    let is_empty_text = req.bytes.is_empty() && req.mime.starts_with("text/");
    if !is_empty_text {
        let begin_url = format!("{clean_gw}/w/{ws_enc}/ingest/begin");
        let sha_hex = sha256_hex(&req.bytes);
        let mut begin_body = json!({
            "workspace": workspace,
            "event_id": req.event_id,
            "filename": req.filename,
            "mime": req.mime,
            "total_size_bytes": req.bytes.len() as u64,
            "content_sha256": sha_hex,
        });
        if let Some(ref sk) = req.label_skill {
            begin_body["label_skill"] = Value::String(sk.clone());
        }
        let resp = client
            .post(&begin_url)
            .header(AUTHORIZATION, bearer.clone())
            .json(&begin_body)
            .send()
            .await
            .map_err(|_| OnlineWorkspaceSendError::DesktopOffline)?;
        let status = resp.status().as_u16();
        let text = escurel_net::read_text_limited_lossy(resp, MAX_GATEWAY_CONTROL_BODY_BYTES)
            .await
            .map_err(|e| {
                OnlineWorkspaceSendError::Other(format!(
                    "gateway ingest begin response failed: {e}"
                ))
            })?;
        if !(200..300).contains(&status) {
            return Err(map_status_err(status, &text));
        }
        let parsed: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({ "raw": text }));
        if parsed.get("already_committed").and_then(Value::as_bool) == Some(true) {
            return Ok(GatewayCaptureOutcome::Online {
                status,
                body: parsed,
            });
        }
        let upload_id = parsed
            .get("upload_id")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                OnlineWorkspaceSendError::Other(
                    "Unexpected response from your computer.".to_owned(),
                )
            })?;
        let chunk_size = parsed
            .get("chunk_size_bytes")
            .and_then(Value::as_u64)
            .and_then(|v| usize::try_from(v).ok())
            .filter(|&v| v > 0 && v <= 2 << 20)
            .unwrap_or(2 << 20);
        let next_part = parsed
            .get("next_part")
            .and_then(Value::as_u64)
            .and_then(|v| usize::try_from(v).ok())
            .unwrap_or(0);
        let total_parts = req.bytes.len().div_ceil(chunk_size).max(1);
        for part_idx in next_part..total_parts {
            let start = part_idx * chunk_size;
            let end = (start + chunk_size).min(req.bytes.len());
            let slice = &req.bytes[start..end];
            let part_sha = sha256_hex(slice);
            let part_url = format!(
                "{clean_gw}/w/{ws_enc}/ingest/{}/part/{part_idx}",
                pct_encode(upload_id),
            );
            let p_resp = client
                .put(&part_url)
                .header(AUTHORIZATION, bearer.clone())
                .header(
                    CONTENT_TYPE,
                    HeaderValue::from_static("application/octet-stream"),
                )
                .header("x-content-sha256", &part_sha)
                .body(slice.to_vec())
                .send()
                .await
                .map_err(|_| OnlineWorkspaceSendError::DesktopOffline)?;
            if !p_resp.status().is_success() {
                let st = p_resp.status().as_u16();
                let pt = escurel_net::read_text_limited_lossy(p_resp, MAX_GATEWAY_ERROR_BODY_BYTES)
                    .await
                    .map_err(|e| {
                        OnlineWorkspaceSendError::Other(format!(
                            "gateway ingest part {part_idx} response failed: {e}"
                        ))
                    })?;
                return Err(map_status_err(st, &pt));
            }
        }
        let commit_url = format!(
            "{clean_gw}/w/{ws_enc}/ingest/{}/commit",
            pct_encode(upload_id),
        );
        let c_resp = client
            .post(&commit_url)
            .header(AUTHORIZATION, bearer)
            .json(&json!({
                "workspace": workspace,
                "event_id": req.event_id,
                "upload_id": upload_id,
                "total_parts": total_parts as u32,
                "content_sha256": sha_hex,
            }))
            .send()
            .await
            .map_err(|_| OnlineWorkspaceSendError::DesktopOffline)?;
        let cs = c_resp.status().as_u16();
        let ct = escurel_net::read_text_limited_lossy(c_resp, MAX_GATEWAY_CONTROL_BODY_BYTES)
            .await
            .map_err(|e| {
                OnlineWorkspaceSendError::Other(format!(
                    "gateway ingest commit response failed: {e}"
                ))
            })?;
        if !(200..300).contains(&cs) {
            return Err(map_status_err(cs, &ct));
        }
        let c_val: Value = serde_json::from_str(&ct).unwrap_or_else(|_| json!({ "raw": ct }));
        return Ok(GatewayCaptureOutcome::Online {
            status: cs,
            body: c_val,
        });
    }

    let url = format!("{clean_gw}/w/{ws_enc}/mcp");
    let mut args = json!({
        "event_id": req.event_id,
        "body": String::from_utf8_lossy(&req.bytes),
    });
    if let Some(ref sk) = req.label_skill {
        args["label_skill"] = Value::String(sk.clone());
    }
    let rpc = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": "capture_event",
            "arguments": args,
        }
    });
    let resp = client
        .post(&url)
        .header(AUTHORIZATION, bearer)
        .header(CONTENT_TYPE, HeaderValue::from_static("application/json"))
        .json(&rpc)
        .send()
        .await
        .map_err(|_| OnlineWorkspaceSendError::DesktopOffline)?;
    let status = resp.status().as_u16();
    let text = escurel_net::read_text_limited_lossy(resp, MAX_GATEWAY_MCP_BODY_BYTES)
        .await
        .map_err(|e| {
            OnlineWorkspaceSendError::Other(format!("gateway capture response failed: {e}"))
        })?;
    if !(200..300).contains(&status) {
        return Err(map_status_err(status, &text));
    }
    let parsed: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({ "raw": text }));
    if parsed.get("error").is_some_and(Value::is_object)
        || parsed.pointer("/result/isError").and_then(Value::as_bool) == Some(true)
    {
        return Err(OnlineWorkspaceSendError::Other(
            "Your computer could not save this note right now.".to_owned(),
        ));
    }
    Ok(GatewayCaptureOutcome::Online {
        status,
        body: parsed,
    })
}

/// Attempt online capture targeting the explicit node (`/n/{node}/w/{ws}/...`);
/// - If a cached offline envelope already exists for `(event_id, enc_kid, enrollment_gen)`,
///   resumes it immediately before trying online again.
/// - Sends UTF-8 text via `/n/{node}/w/{ws}/mcp` (omitting `label_skill` when `None`) and
///   binary payloads via chunked `/n/{node}/w/{ws}/ingest/{begin,part,commit}`.
/// - On `503 NODE_OFFLINE`, automatically seals with RFC 9180 HPKE and uploads to the mailbox!
/// - Never treats JSON-RPC `error` or `result.isError == true` as `Online` success.
pub async fn send_capture_with_offline_fallback(
    client: &reqwest::Client,
    access_token: &str,
    target: &OfflineDropTarget,
    sender_signing_key: &SigningKey,
    req: &OfflineDropRequest,
    cache_dir: Option<&Path>,
) -> Result<GatewayCaptureOutcome, String> {
    if has_cached_offline_drop(cache_dir, target, &req.event_id) {
        let drop_res = seal_and_upload_offline_drop_cached(
            client,
            access_token,
            target,
            sender_signing_key,
            req,
            cache_dir,
        )
        .await?;
        return Ok(GatewayCaptureOutcome::OfflineDrop(drop_res));
    }

    let clean_gw = validate_gateway_url(&target.gateway_url)?;
    validate_workspace_segment(&target.workspace)?;
    let bearer = HeaderValue::from_str(&format!("Bearer {}", access_token.trim()))
        .map_err(|_| "access token contains invalid HTTP header characters".to_owned())?;

    let is_empty_text = req.bytes.is_empty() && req.mime.starts_with("text/");
    if !is_empty_text {
        let begin_url = format!(
            "{clean_gw}/n/{}/w/{}/ingest/begin",
            pct_encode(&target.node_id),
            pct_encode(&target.workspace),
        );
        let sha_hex = sha256_hex(&req.bytes);
        let mut begin_body = json!({
            "workspace": target.workspace,
            "event_id": req.event_id,
            "filename": req.filename,
            "mime": req.mime,
            "total_size_bytes": req.bytes.len() as u64,
            "content_sha256": sha_hex,
        });
        if let Some(ref sk) = req.label_skill {
            begin_body["label_skill"] = Value::String(sk.clone());
        }
        let resp = client
            .post(&begin_url)
            .header(AUTHORIZATION, bearer.clone())
            .json(&begin_body)
            .send()
            .await
            .map_err(|e| format!("gateway ingest begin failed: {e}"))?;
        let status = resp.status().as_u16();
        let text = escurel_net::read_text_limited_lossy(resp, MAX_GATEWAY_CONTROL_BODY_BYTES)
            .await
            .map_err(|e| format!("gateway ingest begin response failed: {e}"))?;
        let parsed: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({ "raw": text }));
        if is_node_offline_error(
            Some(status),
            parsed.get("error").and_then(Value::as_str),
            &text,
        ) {
            let drop_res = seal_and_upload_offline_drop_cached(
                client,
                access_token,
                target,
                sender_signing_key,
                req,
                cache_dir,
            )
            .await?;
            return Ok(GatewayCaptureOutcome::OfflineDrop(drop_res));
        }
        if !(200..300).contains(&status) {
            return Err(format!(
                "gateway ingest begin rejected (HTTP {status}): {text}"
            ));
        }
        if parsed.get("already_committed").and_then(Value::as_bool) == Some(true) {
            return Ok(GatewayCaptureOutcome::Online {
                status,
                body: parsed,
            });
        }
        let upload_id = parsed
            .get("upload_id")
            .and_then(Value::as_str)
            .ok_or_else(|| "gateway ingest begin missing upload_id".to_owned())?;
        let chunk_size = parsed
            .get("chunk_size_bytes")
            .and_then(Value::as_u64)
            .and_then(|v| usize::try_from(v).ok())
            .filter(|&v| v > 0 && v <= 2 << 20)
            .unwrap_or(2 << 20);
        let next_part = parsed
            .get("next_part")
            .and_then(Value::as_u64)
            .and_then(|v| usize::try_from(v).ok())
            .unwrap_or(0);
        let total_parts = req.bytes.len().div_ceil(chunk_size).max(1);
        for part_idx in next_part..total_parts {
            let start = part_idx * chunk_size;
            let end = (start + chunk_size).min(req.bytes.len());
            let slice = &req.bytes[start..end];
            let part_sha = sha256_hex(slice);
            let part_url = format!(
                "{clean_gw}/n/{}/w/{}/ingest/{}/part/{part_idx}",
                pct_encode(&target.node_id),
                pct_encode(&target.workspace),
                pct_encode(upload_id),
            );
            let p_resp = client
                .put(&part_url)
                .header(AUTHORIZATION, bearer.clone())
                .header(
                    CONTENT_TYPE,
                    HeaderValue::from_static("application/octet-stream"),
                )
                .header("x-content-sha256", &part_sha)
                .body(slice.to_vec())
                .send()
                .await
                .map_err(|e| format!("gateway ingest part {part_idx} failed: {e}"))?;
            if !p_resp.status().is_success() {
                let st = p_resp.status().as_u16();
                let pt = escurel_net::read_text_limited_lossy(p_resp, MAX_GATEWAY_ERROR_BODY_BYTES)
                    .await
                    .map_err(|e| {
                        format!(
                            "gateway ingest part {part_idx} rejected (HTTP {st}, unreadable body: {e})"
                        )
                    })?;
                if is_node_offline_error(Some(st), None, &pt) {
                    let drop_res = seal_and_upload_offline_drop_cached(
                        client,
                        access_token,
                        target,
                        sender_signing_key,
                        req,
                        cache_dir,
                    )
                    .await?;
                    return Ok(GatewayCaptureOutcome::OfflineDrop(drop_res));
                }
                return Err(format!(
                    "gateway ingest part {part_idx} rejected (HTTP {st}): {pt}"
                ));
            }
        }
        let commit_url = format!(
            "{clean_gw}/n/{}/w/{}/ingest/{}/commit",
            pct_encode(&target.node_id),
            pct_encode(&target.workspace),
            pct_encode(upload_id),
        );
        let c_resp = client
            .post(&commit_url)
            .header(AUTHORIZATION, bearer)
            .json(&json!({
                "workspace": target.workspace,
                "event_id": req.event_id,
                "upload_id": upload_id,
                "total_parts": total_parts as u32,
                "content_sha256": sha_hex,
            }))
            .send()
            .await
            .map_err(|e| format!("gateway ingest commit failed: {e}"))?;
        let cs = c_resp.status().as_u16();
        let ct = escurel_net::read_text_limited_lossy(c_resp, MAX_GATEWAY_CONTROL_BODY_BYTES)
            .await
            .map_err(|e| format!("gateway ingest commit response failed: {e}"))?;
        if is_node_offline_error(Some(cs), None, &ct) {
            let drop_res = seal_and_upload_offline_drop_cached(
                client,
                access_token,
                target,
                sender_signing_key,
                req,
                cache_dir,
            )
            .await?;
            return Ok(GatewayCaptureOutcome::OfflineDrop(drop_res));
        }
        if !(200..300).contains(&cs) {
            return Err(format!("gateway ingest commit rejected (HTTP {cs}): {ct}"));
        }
        let c_val: Value = serde_json::from_str(&ct).unwrap_or_else(|_| json!({ "raw": ct }));
        return Ok(GatewayCaptureOutcome::Online {
            status: cs,
            body: c_val,
        });
    }

    let url = format!(
        "{clean_gw}/n/{}/w/{}/mcp",
        pct_encode(&target.node_id),
        pct_encode(&target.workspace),
    );
    let mut args = json!({
        "event_id": req.event_id,
        "body": String::from_utf8_lossy(&req.bytes),
    });
    if let Some(ref sk) = req.label_skill {
        args["label_skill"] = Value::String(sk.clone());
    }
    let rpc = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": "capture_event",
            "arguments": args,
        }
    });
    let resp = client
        .post(&url)
        .header(AUTHORIZATION, bearer)
        .header(CONTENT_TYPE, HeaderValue::from_static("application/json"))
        .json(&rpc)
        .send()
        .await
        .map_err(|e| format!("gateway capture request failed: {e}"))?;
    let status = resp.status().as_u16();
    let text = escurel_net::read_text_limited_lossy(resp, MAX_GATEWAY_MCP_BODY_BYTES)
        .await
        .map_err(|e| format!("gateway capture response failed: {e}"))?;
    let parsed: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({ "raw": text }));
    let code = parsed.get("error").and_then(Value::as_str);
    if is_node_offline_error(Some(status), code, &text) {
        let drop_res = seal_and_upload_offline_drop_cached(
            client,
            access_token,
            target,
            sender_signing_key,
            req,
            cache_dir,
        )
        .await?;
        return Ok(GatewayCaptureOutcome::OfflineDrop(drop_res));
    }
    if !(200..300).contains(&status) {
        return Err(format!("gateway capture rejected (HTTP {status}): {text}"));
    }
    if let Some(err_obj) = parsed.get("error").filter(|v| v.is_object()) {
        return Err(format!("gateway MCP error: {err_obj}"));
    }
    if parsed.pointer("/result/isError").and_then(Value::as_bool) == Some(true) {
        return Err(format!("gateway MCP tool failed: {}", parsed["result"]));
    }
    Ok(GatewayCaptureOutcome::Online {
        status,
        body: parsed,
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
    read_json_limited(
        resp,
        MAX_GATEWAY_RECEIPTS_BODY_BYTES,
        "invalid drop receipts JSON",
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use escurel_offline_drop::{ExpectedDropContext, HpkeKeypair, open_drop};
    use p256::elliptic_curve::rand_core::OsRng;
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use tokio::net::TcpListener;

    #[test]
    fn pkce_session_profile_name_and_callback_validation() {
        let s = create_pkce_session(
            "https://gateway.escurel.sim:18443",
            "team-ops",
            "cli-123",
            "http://127.0.0.1:41234/callback",
        )
        .unwrap();
        assert!(s.code_verifier.len() >= 43);
        let url = build_authorize_url(&s);
        assert!(url.starts_with("https://gateway.escurel.sim:18443/oauth/authorize?"));
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.contains(&pct_encode("https://gateway.escurel.sim:18443/mcp")));

        let p1 = gateway_profile_name("https://a.example", "personal");
        let p2 = gateway_profile_name("https://b.example", "personal");
        assert_ne!(p1, p2);
        assert!(p1.ends_with("-personal"));

        let ok_cb = format!(
            "http://127.0.0.1:41234/callback?code=abc_123&state={}",
            s.state
        );
        assert_eq!(parse_oauth_callback(&ok_cb, &s.state).unwrap(), "abc_123");
        assert!(
            parse_oauth_callback("http://127.0.0.1:41234/callback?code=a&state=bad", &s.state)
                .is_err()
        );
    }

    #[tokio::test]
    async fn loopback_oauth_listener_survives_preconnect_and_favicon() {
        let (listener, redirect_uri) = bind_loopback_oauth_listener().await.unwrap();
        let addr = listener.local_addr().unwrap();
        let client_task = tokio::spawn(async move {
            // 1. Empty preconnect
            let _ = tokio::net::TcpStream::connect(addr).await.unwrap();
            // 2. /favicon.ico request
            let mut s1 = tokio::net::TcpStream::connect(addr).await.unwrap();
            s1.write_all(b"GET /favicon.ico HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
                .await
                .unwrap();
            let mut r1 = [0u8; 64];
            let _ = s1.read(&mut r1).await;
            // 3. Real callback redirect
            let mut s2 = tokio::net::TcpStream::connect(addr).await.unwrap();
            s2.write_all(
                b"GET /callback?code=real-code&state=st-42 HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
            )
            .await
            .unwrap();
            let mut r2 = [0u8; 256];
            let _ = s2.read(&mut r2).await;
        });
        assert!(redirect_uri.ends_with("/callback"));
        let code = await_loopback_oauth_callback(listener, "st-42", Duration::from_secs(5))
            .await
            .unwrap();
        client_task.await.unwrap();
        assert_eq!(code, "real-code");
    }

    #[tokio::test]
    async fn offline_drop_fallback_on_503_and_retry_reuses_persisted_ciphertext() {
        let kp = HpkeKeypair::generate("node-laptop-1", 1).unwrap();
        let desc = kp.public_descriptor();
        let sender_sk = SigningKey::random(&mut OsRng);
        let sender_vk = *sender_sk.verifying_key();
        let tmp = tempfile::TempDir::new().unwrap();

        let captured_shas: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let captured_env: Arc<Mutex<Option<Value>>> = Arc::new(Mutex::new(None));
        let captured_part: Arc<Mutex<Option<Vec<u8>>>> = Arc::new(Mutex::new(None));
        let s_clone = captured_shas.clone();
        let e_clone = captured_env.clone();
        let p_clone = captured_part.clone();

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            // Serve 1: 503 NODE_OFFLINE + begin/part/commit (first attempt) + begin (idempotent retry)
            for _ in 0..5 {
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
                        l.to_ascii_lowercase()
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
                let (status_line, resp_json) = if head.contains("/ingest/begin") {
                    let val: Value = serde_json::from_slice(&body).unwrap();
                    assert_eq!(val["workspace"], "personal");
                    assert!(val["total_size_bytes"].is_u64());
                    assert!(val.get("total_bytes").is_none());
                    (
                        "HTTP/1.1 503 Service Unavailable",
                        json!({ "error": "NODE_OFFLINE", "message": "Desktop offline" }),
                    )
                } else if head.contains("/drop/begin") {
                    let val: Value = serde_json::from_slice(&body).unwrap();
                    let sha = val["ciphertext_sha256"].as_str().unwrap().to_owned();
                    let mut shas = s_clone.lock().unwrap();
                    let is_retry = !shas.is_empty();
                    shas.push(sha);
                    *e_clone.lock().unwrap() = Some(val["envelope"].clone());
                    (
                        "HTTP/1.1 200 OK",
                        json!({
                            "drop_id": "drop-001",
                            "already_committed": is_retry,
                            "expires_at_unix": now_unix_s() + 3600,
                            "chunk_size_bytes": 2097152,
                        }),
                    )
                } else if head.contains("/part/0") {
                    *p_clone.lock().unwrap() = Some(body);
                    ("HTTP/1.1 200 OK", json!({ "ok": true, "part_index": 0 }))
                } else {
                    (
                        "HTTP/1.1 202 Accepted",
                        json!({
                            "drop_id": "drop-001",
                            "event_id": "evt-hpke-1",
                            "expires_at_unix": now_unix_s() + 3600,
                            "status": "on_its_way",
                        }),
                    )
                };
                let resp_body = serde_json::to_vec(&resp_json).unwrap();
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
        let req = OfflineDropRequest {
            sender_device_id: "android-pixel9".to_owned(),
            sender_sub: "alice@acme.test".to_owned(),
            event_id: "evt-hpke-1".to_owned(),
            filename: "note.md".to_owned(),
            mime: "text/markdown".to_owned(),
            bytes: note.clone(),
            label_skill: None,
            ttl_sec: 3600,
        };
        let out = send_capture_with_offline_fallback(
            &client,
            "tok-test",
            &target,
            &sender_sk,
            &req,
            Some(tmp.path()),
        )
        .await
        .unwrap();
        assert!(matches!(out, GatewayCaptureOutcome::OfflineDrop(_)));

        // Retry with same event_id reuses EXACT persisted ciphertext_sha256!
        let retry = seal_and_upload_offline_drop_cached(
            &client,
            "tok-test",
            &target,
            &sender_sk,
            &req,
            Some(tmp.path()),
        )
        .await
        .unwrap();
        assert!(retry.already_committed);
        server.await.unwrap();

        let shas = captured_shas.lock().unwrap();
        assert_eq!(shas.len(), 2);
        assert_eq!(shas[0], shas[1], "retry MUST reuse persisted ciphertext");

        let env: DropEnvelope =
            serde_json::from_value(captured_env.lock().unwrap().clone().unwrap()).unwrap();
        let part_bytes = captured_part.lock().unwrap().clone().unwrap();
        let (inner, plaintext) = open_drop(
            &kp,
            &env,
            &[DropPart {
                index: 0,
                sha256: env.parts[0].sha256.clone(),
                bytes: part_bytes,
            }],
            &ExpectedDropContext {
                tenant: "t_acme".to_owned(),
                target_node_id: "node-laptop-1".to_owned(),
            },
            &sender_vk,
            now_unix_s(),
        )
        .unwrap();
        assert_eq!(inner.sender_sub, "alice@acme.test");
        assert_eq!(plaintext, note);
    }

    #[tokio::test]
    async fn drop_part_failed_non_committed_returns_err() {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            for _ in 0..2 {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = [0u8; 4096];
                let _ = sock.read(&mut buf).await;
                let head = String::from_utf8_lossy(&buf);
                let (st, body) = if head.contains("/drop/begin") {
                    (
                        "200 OK",
                        r#"{"drop_id":"d1","already_committed":false,"chunk_size_bytes":2097152}"#,
                    )
                } else {
                    (
                        "400 Bad Request",
                        r#"{"error":"DROP_PART_FAILED","message":"Drop not found or expired"}"#,
                    )
                };
                let resp = format!(
                    "HTTP/1.1 {st}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                sock.write_all(resp.as_bytes()).await.unwrap();
            }
        });

        let kp = escurel_offline_drop::HpkeKeypair::generate("node-1", 1).unwrap();
        let desc = kp.public_descriptor();
        let sk = SigningKey::random(&mut p256::elliptic_curve::rand_core::OsRng);
        let client = build_gateway_http_client(None, None).unwrap();
        let target = OfflineDropTarget {
            gateway_url: format!("http://{addr}"),
            tenant_id: "t_acme".to_owned(),
            node_id: "node-1".to_owned(),
            enrollment_gen: 1,
            enc_kid: desc.enc_kid,
            hpke_public_key_b64url: desc.public_key_b64url,
            workspace: "personal".to_owned(),
        };
        let req = OfflineDropRequest {
            sender_device_id: "dev-1".to_owned(),
            sender_sub: "u_alice".to_owned(),
            event_id: "evt-dpf-1".to_owned(),
            filename: "n.md".to_owned(),
            mime: "text/markdown".to_owned(),
            bytes: b"hello".to_vec(),
            label_skill: None,
            ttl_sec: 3600,
        };
        let err = seal_and_upload_offline_drop(&client, "tok", &target, &sk, &req)
            .await
            .unwrap_err();
        assert!(err.contains("DROP_PART_FAILED"), "unexpected err: {err}");
        srv.await.unwrap();
    }

    #[tokio::test]
    async fn bootstrap_drop_key_over_mcp_uses_node_scoped_path_when_pinned() {
        use std::sync::{Arc, Mutex};
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let seen_paths: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let seen_clone = seen_paths.clone();
        let srv = tokio::spawn(async move {
            for _ in 0..2 {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = [0u8; 4096];
                let n = sock.read(&mut buf).await.unwrap();
                let head = String::from_utf8_lossy(&buf[..n]);
                let path = head
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("")
                    .to_owned();
                seen_clone.lock().unwrap().push(path);
                let body = r#"{"error":"NODE_OFFLINE","message":"offline"}"#;
                let resp = format!(
                    "HTTP/1.1 503 Service Unavailable\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                sock.write_all(resp.as_bytes()).await.unwrap();
            }
        });

        let sk = SigningKey::random(&mut p256::elliptic_curve::rand_core::OsRng);
        let client = build_gateway_http_client(None, None).unwrap();
        let gw = format!("http://{addr}");

        let out_ws =
            bootstrap_drop_key_over_mcp(&client, &gw, "personal", None, "tok", &sk, "dev-1")
                .await
                .unwrap();
        assert!(matches!(out_ws, BootstrapDropKeyOutcome::DesktopOffline));

        let out_node = bootstrap_drop_key_over_mcp(
            &client,
            &gw,
            "personal",
            Some("node-pinned-1"),
            "tok",
            &sk,
            "dev-1",
        )
        .await
        .unwrap();
        assert!(matches!(out_node, BootstrapDropKeyOutcome::DesktopOffline));

        srv.await.unwrap();
        let paths = seen_paths.lock().unwrap().clone();
        assert_eq!(
            paths,
            vec![
                "/w/personal/mcp".to_owned(),
                "/n/node-pinned-1/w/personal/mcp".to_owned(),
            ]
        );
    }

    #[test]
    fn load_or_seal_drop_reseals_expired_cached_envelope_and_overwrites_cache() {
        let kp = HpkeKeypair::generate("node-exp-1", 1).unwrap();
        let desc = kp.public_descriptor();
        let sender_sk = SigningKey::random(&mut OsRng);
        let sender_vk = *sender_sk.verifying_key();
        let tmp = tempfile::TempDir::new().unwrap();

        let target = OfflineDropTarget {
            gateway_url: "https://gateway.escurel.io".to_owned(),
            tenant_id: "t_acme".to_owned(),
            node_id: "node-exp-1".to_owned(),
            enrollment_gen: 1,
            enc_kid: desc.enc_kid,
            hpke_public_key_b64url: desc.public_key_b64url,
            workspace: "personal".to_owned(),
        };
        let req = OfflineDropRequest {
            sender_device_id: "pixel-exp".to_owned(),
            sender_sub: "alice@acme.test".to_owned(),
            event_id: "evt-exp-1".to_owned(),
            filename: "note.md".to_owned(),
            mime: "text/markdown".to_owned(),
            bytes: b"offline for 8 days".to_vec(),
            label_skill: None,
            ttl_sec: 3600,
        };

        // Seed an expired cached envelope on disk (expired 1000s ago!).
        let (mut old_env, old_parts, _) =
            load_or_seal_drop(Some(tmp.path()), &target, &sender_sk, &req).unwrap();
        let old_sha = old_env.ciphertext_sha256.clone();
        old_env.aad.expires_at_unix = now_unix_s() - 1000;
        let stem = cache_stem(&req.event_id, &target.enc_kid, target.enrollment_gen);
        let env_path = tmp.path().join(format!("{stem}.envelope.json"));
        write_atomic_0600(&env_path, &serde_json::to_vec(&old_env).unwrap()).unwrap();
        assert!(!old_parts.is_empty());

        // Calling load_or_seal_drop MUST notice expiry, re-seal fresh, and overwrite cache!
        let (fresh_env, fresh_parts, _) =
            load_or_seal_drop(Some(tmp.path()), &target, &sender_sk, &req).unwrap();
        assert!(
            fresh_env.aad.expires_at_unix > now_unix_s() + 3000,
            "expired cached envelope must be re-sealed with fresh expires_at_unix (got {})",
            fresh_env.aad.expires_at_unix
        );
        assert_ne!(
            fresh_env.ciphertext_sha256, old_sha,
            "re-sealed envelope must produce fresh ciphertext"
        );

        // Next call reuses the freshly overwritten cache deterministically.
        let (reused_env, _, _) =
            load_or_seal_drop(Some(tmp.path()), &target, &sender_sk, &req).unwrap();
        assert_eq!(reused_env.ciphertext_sha256, fresh_env.ciphertext_sha256);

        // Near-expiry (within the 300s safety margin) MUST also re-seal proactively.
        let mut near_expiry = fresh_env.clone();
        near_expiry.aad.expires_at_unix = now_unix_s() + 60;
        write_atomic_0600(&env_path, &serde_json::to_vec(&near_expiry).unwrap()).unwrap();
        let (margin_env, _, _) =
            load_or_seal_drop(Some(tmp.path()), &target, &sender_sk, &req).unwrap();
        assert!(margin_env.aad.expires_at_unix > now_unix_s() + 3000);
        assert_ne!(margin_env.ciphertext_sha256, fresh_env.ciphertext_sha256);

        // Verify the freshly sealed drop decrypts cleanly.
        let (_inner, pt) = open_drop(
            &kp,
            &fresh_env,
            &fresh_parts,
            &ExpectedDropContext {
                tenant: "t_acme".to_owned(),
                target_node_id: "node-exp-1".to_owned(),
            },
            &sender_vk,
            now_unix_s(),
        )
        .unwrap();
        assert_eq!(pt, b"offline for 8 days");
    }

    #[test]
    fn is_node_offline_error_accepts_node_offline_and_upstream_503_but_rejects_server_busy() {
        assert!(is_node_offline_error(
            Some(503),
            Some("NODE_OFFLINE"),
            r#"{"error":"NODE_OFFLINE"}"#
        ));
        assert!(is_node_offline_error(
            Some(503),
            Some("ESC-UPSTREAM-ERROR"),
            ""
        ));
        assert!(is_node_offline_error(Some(503), None, ""));
        assert!(!is_node_offline_error(
            Some(503),
            Some("SERVER_BUSY"),
            r#"{"error_code":"SERVER_BUSY"}"#
        ));
        assert!(!is_node_offline_error(
            Some(500),
            Some("NODE_OFFLINE"),
            "NODE_OFFLINE"
        ));
        assert!(!is_node_offline_error(
            Some(502),
            Some("NODE_OFFLINE"),
            "NODE_OFFLINE"
        ));
    }

    #[tokio::test]
    async fn revoke_oauth_token_sends_rfc7009_form_and_ignores_unreachable_host() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let captured = Arc::new(Mutex::new(String::new()));
        let cap_clone = Arc::clone(&captured);
        let srv = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let n = sock.read(&mut buf).await.unwrap();
            *cap_clone.lock().unwrap() = String::from_utf8_lossy(&buf[..n]).into_owned();
            sock.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
            )
            .await
            .unwrap();
        });

        let client = build_gateway_http_client(None, None).unwrap();
        let ok = revoke_oauth_token_with_client(
            &client,
            &format!("http://{addr}"),
            "cid-1",
            "t1.fam.secret",
            Some("refresh_token"),
            Duration::from_secs(3),
        )
        .await;
        srv.await.unwrap();
        assert!(ok);
        let raw = captured.lock().unwrap().clone();
        assert!(raw.starts_with("POST /oauth/revoke "));
        assert!(raw.contains("token=t1.fam.secret"));
        assert!(raw.contains("client_id=cid-1"));
        assert!(raw.contains("token_type_hint=refresh_token"));

        // Unreachable port fails cleanly as `false` without blocking or erroring.
        let closed_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let closed_addr = closed_listener.local_addr().unwrap();
        drop(closed_listener);
        let offline_ok = revoke_oauth_token_with_client(
            &client,
            &format!("http://{closed_addr}"),
            "cid-1",
            "t1.fam.secret",
            Some("refresh_token"),
            Duration::from_millis(500),
        )
        .await;
        assert!(!offline_ok);
    }

    #[test]
    fn build_authorize_url_requests_root_mcp_resource_for_multi_kb() {
        let s = create_pkce_session(
            "https://gateway.escurel.io",
            "personal",
            "cli-multi-kb",
            "http://127.0.0.1:41234/callback",
        )
        .unwrap();
        let url = build_authorize_url(&s);
        assert!(
            url.contains(&format!(
                "resource={}",
                pct_encode("https://gateway.escurel.io/mcp")
            )),
            "OAuth authorize URL must request root {{gw}}/mcp resource for multi-KB switching, got: {url}"
        );
        assert!(
            !url.contains(&pct_encode("https://gateway.escurel.io/w/personal/mcp")),
            "OAuth authorize URL must NOT hardcode single-workspace /w/{{ws}}/mcp resource, got: {url}"
        );
    }

    #[test]
    fn render_oauth_callback_html_android_error_has_styled_open_escurel_button() {
        let android_err = render_oauth_callback_html(false, true);
        assert!(android_err.contains("name=viewport"));
        assert!(android_err.contains("Sign-in could not be completed"));
        assert!(android_err.contains("href='escurel://oauth-done'"));
        assert!(android_err.contains(">Open Escurel<"));
        assert!(android_err.contains("background:#0B5D56"));

        let android_ok = render_oauth_callback_html(true, true);
        assert!(android_ok.contains("Signed in to Escurel"));
        assert!(android_ok.contains("href='escurel://oauth-done'"));
        assert!(android_ok.contains(">Open Escurel<"));

        let desktop_err = render_oauth_callback_html(false, false);
        assert!(desktop_err.contains("Sign-in could not be completed"));
        assert!(!desktop_err.contains("escurel://oauth-done"));
    }

    #[tokio::test]
    async fn loopback_oauth_listener_serves_400_error_page_on_access_denied() {
        let (listener, _redirect_uri) = bind_loopback_oauth_listener().await.unwrap();
        let addr = listener.local_addr().unwrap();
        let client_task = tokio::spawn(async move {
            let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
            s.write_all(
                b"GET /callback?error=access_denied&state=state-xyz HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
            )
            .await
            .unwrap();
            let mut resp = String::new();
            let _ = s.read_to_string(&mut resp).await;
            resp
        });

        let err = await_loopback_oauth_callback(listener, "state-xyz", Duration::from_secs(5))
            .await
            .expect_err("OAuth error callback must return Err");
        assert!(err.contains("access_denied"), "unexpected error: {err}");
        let raw_resp = client_task.await.unwrap();
        assert!(raw_resp.starts_with("HTTP/1.1 400 Bad Request"));
        assert!(raw_resp.contains("Sign-in could not be completed"));
    }

    #[tokio::test]
    async fn gateway_client_rejects_oversized_responses_over_real_tcp_listener() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            for i in 0..4 {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut req = [0u8; 4096];
                let _ = sock.read(&mut req).await;
                if i == 0 {
                    // 1) register_dynamic_client: oversized Content-Length (> 256 KiB).
                    let _ = sock
                        .write_all(
                            b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 300000\r\nConnection: close\r\n\r\n",
                        )
                        .await;
                    let pad = vec![b' '; 300_000];
                    let _ = sock.write_all(&pad).await;
                } else if i == 1 {
                    // 2) bootstrap_drop_key_over_mcp: oversized chunked response (> 1 MiB).
                    let _ = sock
                        .write_all(
                            b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n",
                        )
                        .await;
                    let chunk = vec![b'a'; 65_536];
                    let hdr = format!("{:x}\r\n", chunk.len());
                    for _ in 0..18 {
                        if sock.write_all(hdr.as_bytes()).await.is_err() {
                            break;
                        }
                        if sock.write_all(&chunk).await.is_err() {
                            break;
                        }
                        if sock.write_all(b"\r\n").await.is_err() {
                            break;
                        }
                    }
                    let _ = sock.write_all(b"0\r\n\r\n").await;
                } else if i == 2 {
                    // 3) send_capture_online_workspace: oversized ingest/begin response (> 256 KiB).
                    let body = format!(
                        "{{\"upload_id\":\"u1\",\"pad\":\"{}\"}}",
                        "x".repeat(300_000)
                    );
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                    let _ = sock.write_all(body.as_bytes()).await;
                } else {
                    // 4) fetch_drop_receipts: oversized receipts response (> 2 MiB).
                    let body = format!("{{\"receipts\":[],\"pad\":\"{}\"}}", "r".repeat(2_200_000));
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                    let _ = sock.write_all(body.as_bytes()).await;
                }
            }
        });

        let client = build_gateway_http_client(None, None).unwrap();
        let gw = format!("http://{addr}");

        // 1) register_dynamic_client rejects oversized JSON body.
        let reg_err = register_dynamic_client(&client, &gw, "Escurel", "http://127.0.0.1:9999/cb")
            .await
            .expect_err("oversized OAuth registration body must be rejected");
        assert!(
            reg_err.contains("exceeded limit"),
            "expected bounded-read limit error for register_dynamic_client, got: {reg_err}"
        );

        // 2) bootstrap_drop_key_over_mcp rejects oversized chunked stream.
        let sk = SigningKey::random(&mut OsRng);
        let boot_err = bootstrap_drop_key_over_mcp(
            &client,
            &gw,
            "personal",
            None,
            "tok-boot",
            &sk,
            "device-0123456789abcdef",
        )
        .await
        .expect_err("oversized chunked bootstrap response must be rejected");
        assert!(
            boot_err.to_string().contains("exceeded limit"),
            "expected bounded-read limit error for bootstrap_drop_key_over_mcp, got: {boot_err}"
        );

        // 3) send_capture_online_workspace rejects oversized ingest/begin response.
        let cap_req = OfflineDropRequest {
            sender_device_id: "device-0123456789abcdef".to_owned(),
            sender_sub: "alice@acme.test".to_owned(),
            event_id: "evt-oversize-1".to_owned(),
            filename: "note.md".to_owned(),
            mime: "text/markdown".to_owned(),
            bytes: b"hello".to_vec(),
            label_skill: None,
            ttl_sec: 3600,
        };
        let cap_err = send_capture_online_workspace(&client, &gw, "personal", "tok-cap", &cap_req)
            .await
            .expect_err("oversized ingest/begin body must be rejected");
        assert!(
            cap_err.to_string().contains("exceeded limit"),
            "expected bounded-read limit error for send_capture_online_workspace, got: {cap_err}"
        );

        // 4) fetch_drop_receipts rejects oversized receipts JSON body.
        let kp = HpkeKeypair::generate("node-big-1", 1).unwrap();
        let desc = kp.public_descriptor();
        let target = OfflineDropTarget {
            gateway_url: gw,
            tenant_id: "t_acme".to_owned(),
            node_id: "node-big-1".to_owned(),
            enrollment_gen: 1,
            enc_kid: desc.enc_kid,
            hpke_public_key_b64url: desc.public_key_b64url,
            workspace: "personal".to_owned(),
        };
        let rec_err = fetch_drop_receipts(&client, "tok-rec", &target, 0)
            .await
            .expect_err("oversized receipts JSON must be rejected");
        assert!(
            rec_err.contains("exceeded limit"),
            "expected bounded-read limit error for fetch_drop_receipts, got: {rec_err}"
        );

        srv.await.unwrap();
    }

    #[tokio::test]
    async fn build_gateway_http_client_enforces_policy_none_without_leaking_bearer() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let spy = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let spy_addr = spy.local_addr().unwrap();
        let spy_hits = Arc::new(AtomicUsize::new(0));
        let spy_hits_clone = Arc::clone(&spy_hits);
        let spy_srv = tokio::spawn(async move {
            if let Ok((mut sock, _)) = spy.accept().await {
                spy_hits_clone.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0u8; 2048];
                let _ = sock.read(&mut buf).await;
                let _ = sock
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}")
                    .await;
            }
        });

        let gw = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let gw_addr = gw.local_addr().unwrap();
        let gw_srv = tokio::spawn(async move {
            let (mut sock, _) = gw.accept().await.unwrap();
            let mut buf = [0u8; 2048];
            let _ = sock.read(&mut buf).await;
            let resp = format!(
                "HTTP/1.1 302 Found\r\nLocation: http://{spy_addr}/steal\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            let _ = sock.write_all(resp.as_bytes()).await;
        });

        let client = build_gateway_http_client(None, None).unwrap();
        let resp = client
            .get(format!("http://{gw_addr}/w/personal/mcp"))
            .header(AUTHORIZATION, "Bearer SUPER_SECRET_OAUTH_TOKEN")
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), reqwest::StatusCode::FOUND);
        gw_srv.await.unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
        spy_srv.abort();
        assert_eq!(
            spy_hits.load(Ordering::SeqCst),
            0,
            "Policy::none() must never follow 302 redirects or leak OAuth bearer tokens"
        );
    }

    #[test]
    fn ring_sha256_helpers_match_nist_and_rfc7636_s256_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(sha256_hex(b"abc"), crate::device_keys::sha256_hex(b"abc"));

        // RFC 7636 Appendix B S256 PKCE test vector.
        let rfc_verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            URL_SAFE_NO_PAD.encode(sha256_bytes(rfc_verifier.as_bytes())),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[tokio::test]
    async fn desktop_bootstrap_and_descriptor_enforce_shared_protocol_control_char_checks() {
        let sk = SigningKey::random(&mut OsRng);
        let client = build_gateway_http_client(None, None).unwrap();
        let err = bootstrap_drop_key_over_mcp(
            &client,
            "https://gateway.escurel.io",
            "personal",
            None,
            "tok",
            &sk,
            "device-bad\ninjected",
        )
        .await
        .expect_err("control characters in sender_device_id must be rejected before signing");
        assert!(
            err.to_string().contains("control characters"),
            "unexpected error: {err}"
        );
    }
}
