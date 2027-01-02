//! Remote gateway profile validation/persistence, pairing storage, and loopback/HTTP MCP transport.

use std::io::{Read as _, Write as _};
use std::net::ToSocketAddrs as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::paths::{
    connect_first_loopback, parse_loopback_http_host_port, replace_file_atomic,
    validate_workspace_name,
};
use super::redact_secret;
use super::types::McpCallError;
use crate::sanitize::sanitize_profile_name;

const MCP_MAX_RESPONSE_BYTES: u64 = 16 * 1024 * 1024;

/// Resolve the local loopback daemon URL (`server.lock`) and local bearer token strictly in Rust.
pub(crate) fn read_local_gateway_url_and_token(
    data_dir: &Path,
    token_path_override: Option<&Path>,
) -> Result<(String, String), String> {
    let base_url = read_server_lock_url(data_dir)?;
    let _ = parse_loopback_http_host_port(&base_url)
        .ok_or_else(|| format!("refusing non-loopback or non-HTTP daemon URL: {base_url}"))?;
    let token_path = token_path_override
        .map(Path::to_path_buf)
        .unwrap_or_else(|| data_dir.join("token"));
    let raw_token = std::fs::read_to_string(&token_path)
        .map_err(|_| "local daemon bearer token is missing or unreadable".to_owned())?;
    let token = raw_token.trim().to_owned();
    if token.is_empty() {
        return Err("local daemon bearer token is empty".to_owned());
    }
    Ok((base_url, token))
}

pub fn read_server_lock_url(data_dir: &Path) -> Result<String, String> {
    let lock_path = data_dir.join("server.lock");
    let raw = std::fs::read_to_string(&lock_path)
        .map_err(|_| "Escurel daemon is not running (server.lock not found)".to_owned())?;
    let val: Value =
        serde_json::from_str(&raw).map_err(|e| format!("invalid server.lock metadata: {e}"))?;
    if val.get("state").and_then(Value::as_str) == Some("stopped") {
        return Err("Escurel daemon is not running".to_owned());
    }
    val.get("url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| "Escurel daemon is not running (missing url in server.lock)".to_owned())
}

fn decode_chunked_body(raw: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    loop {
        let rest = &raw[pos..];
        let line_end = rest
            .windows(2)
            .position(|w| w == b"\r\n")
            .map(|i| (i, 2))
            .or_else(|| rest.iter().position(|&b| b == b'\n').map(|i| (i, 1)))
            .ok_or_else(|| "malformed chunked HTTP response (missing size line)".to_owned())?;
        let size_line = std::str::from_utf8(&rest[..line_end.0])
            .map_err(|_| "malformed chunked HTTP response (non-UTF8 size)".to_owned())?;
        let size_hex = size_line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_hex, 16)
            .map_err(|_| format!("malformed chunked HTTP response (bad size {size_hex:?})"))?;
        pos += line_end.0 + line_end.1;
        if size == 0 {
            break;
        }
        let end = pos
            .checked_add(size)
            .ok_or_else(|| "chunked HTTP response size overflow".to_owned())?;
        if end > raw.len() {
            return Err("truncated chunked HTTP response".to_owned());
        }
        out.extend_from_slice(&raw[pos..end]);
        pos = end;
        if raw[pos..].starts_with(b"\r\n") {
            pos += 2;
        } else if raw[pos..].starts_with(b"\n") {
            pos += 1;
        } else {
            return Err("malformed chunked HTTP response (missing chunk terminator)".to_owned());
        }
    }
    Ok(out)
}

fn find_header_end(buf: &[u8]) -> Option<(usize, usize)> {
    if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
        return Some((i, 4));
    }
    buf.windows(2).position(|w| w == b"\n\n").map(|i| (i, 2))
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

/// Metadata-only remote gateway profile safe to send to WebView JS.
/// NEVER includes `token_file` path or raw bearer token contents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteGatewayMetadata {
    pub name: String,
    pub url: String,
    pub workspace: Option<String>,
    pub has_token_file: bool,
}

/// Persisted remote Team / Org gateway profile stored in `<data_dir>/remote_gateways.json` (0600).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteGatewayProfile {
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub workspace: Option<String>,
    #[serde(default)]
    pub token_file: Option<String>,
}

impl RemoteGatewayProfile {
    /// Convert to WebView-safe metadata without any token secret or file path.
    #[must_use]
    pub fn to_metadata(&self) -> RemoteGatewayMetadata {
        RemoteGatewayMetadata {
            name: self.name.clone(),
            url: self.url.clone(),
            workspace: self.workspace.clone(),
            has_token_file: self
                .token_file
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty()),
        }
    }
}

/// Active MCP routing target (local Solo daemon vs remote Team/Org gateway).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GatewayTarget {
    Local,
    Remote(RemoteGatewayProfile),
}

/// Return `<data_dir>/remote_gateways.json`.
#[must_use]
pub fn remote_gateways_config_path(data_dir: &Path) -> PathBuf {
    data_dir.join("remote_gateways.json")
}

pub(super) fn split_url_authority_and_path(rest: &str) -> (&str, &str) {
    match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, ""),
    }
}

/// Validate a remote Team / Org gateway URL:
/// - Allows `https://` for any valid host (optional port and path prefix).
/// - Allows `http://` ONLY for loopback hosts (`127.0.0.1`, `[::1]`, `localhost`).
/// - Rejects userinfo (`user@host`), whitespace, control characters, query strings, and fragments.
pub fn validate_remote_gateway_url(url: &str) -> Result<String, String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err("gateway URL must not be empty".to_owned());
    }
    if trimmed
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || c == '?' || c == '#')
    {
        return Err(
            "gateway URL must not contain whitespace, control characters, query, or fragment"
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

    let (authority, path_prefix) = split_url_authority_and_path(rest);
    if authority.is_empty() {
        return Err("gateway URL is missing host".to_owned());
    }
    if authority.contains('@') {
        return Err("gateway URL must not contain userinfo (user@host)".to_owned());
    }

    if !is_https {
        let loopback_check = format!("http://{authority}");
        if parse_loopback_http_host_port(&loopback_check).is_none() {
            return Err(
                "plain http:// gateway URLs are only allowed for loopback hosts (127.0.0.1, [::1], localhost)"
                    .to_owned(),
            );
        }
    } else {
        // Basic host[:port] sanity check for https://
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
            (h, Some(p))
        } else {
            (authority, None)
        };
        if host.is_empty() {
            return Err("gateway URL is missing host".to_owned());
        }
        if let Some(p) = port_opt {
            let parsed: u16 = p
                .parse()
                .map_err(|_| "invalid port number in gateway URL".to_owned())?;
            if parsed == 0 {
                return Err("port number must be > 0 in gateway URL".to_owned());
            }
        }
    }

    let clean_path = path_prefix.trim_end_matches('/');
    let scheme = if is_https { "https" } else { "http" };
    Ok(format!("{scheme}://{authority}{clean_path}"))
}

fn validate_remote_gateway_profile(
    mut profile: RemoteGatewayProfile,
) -> Result<RemoteGatewayProfile, String> {
    profile.name = profile.name.trim().to_owned();
    validate_workspace_name(&profile.name)
        .map_err(|_| format!("invalid gateway profile name: {:?}", profile.name))?;
    profile.url = validate_remote_gateway_url(&profile.url)?;
    profile.workspace = profile
        .workspace
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    if let Some(ref ws) = profile.workspace {
        validate_workspace_name(ws)?;
    }
    profile.token_file = profile
        .token_file
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    if let Some(ref tf) = profile.token_file
        && tf.chars().any(char::is_control)
    {
        return Err("token file path must not contain control characters".to_owned());
    }
    Ok(profile)
}

/// Load persisted remote gateway profiles from `<data_dir>/remote_gateways.json`.
pub fn load_remote_gateways(data_dir: &Path) -> Result<Vec<RemoteGatewayProfile>, String> {
    let path = remote_gateways_config_path(data_dir);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let raw = std::fs::read_to_string(&path)
        .map_err(|e| format!("failed to read remote_gateways.json: {e}"))?;
    let profiles: Vec<RemoteGatewayProfile> =
        serde_json::from_str(&raw).map_err(|e| format!("invalid remote_gateways.json: {e}"))?;
    Ok(profiles)
}

/// Atomically persist remote gateway profiles to `<data_dir>/remote_gateways.json` (0600 on Unix).
pub fn save_remote_gateways(
    data_dir: &Path,
    profiles: &[RemoteGatewayProfile],
) -> Result<(), String> {
    std::fs::create_dir_all(data_dir)
        .map_err(|e| format!("failed to create app data directory: {e}"))?;
    let target = remote_gateways_config_path(data_dir);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let tmp = data_dir.join(format!(
        ".remote_gateways.{}.{nanos}.tmp",
        std::process::id()
    ));
    let json = serde_json::to_string_pretty(profiles)
        .map_err(|e| format!("failed to serialize remote gateways: {e}"))?;

    let mut open_opts = std::fs::OpenOptions::new();
    open_opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        open_opts.mode(0o600);
    }
    let mut file = open_opts
        .open(&tmp)
        .map_err(|e| format!("failed to create temp remote_gateways.json: {e}"))?;
    let write_res = (|| -> std::io::Result<()> {
        file.write_all(json.as_bytes())?;
        file.write_all(b"\n")?;
        file.sync_all()
    })();
    drop(file);
    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("failed to write remote_gateways.json: {e}"));
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if let Ok(meta) = std::fs::metadata(&tmp) {
            let mut perms = meta.permissions();
            perms.set_mode(0o600);
            let _ = std::fs::set_permissions(&tmp, perms);
        }
    }

    if let Err(e) = replace_file_atomic(&tmp, &target) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("failed to finalize remote_gateways.json: {e}"));
    }
    Ok(())
}

/// Validate and insert or update a remote gateway profile in `<data_dir>/remote_gateways.json`.
/// Preserves existing Phase 1 pairing metadata (`token_id`, pinned owner keys, `hpke_*`,
/// `expires_at_unix`, `refresh_supported`) on all other profiles and when updating the same URL/workspace.
pub fn upsert_remote_gateway(
    data_dir: &Path,
    profile: RemoteGatewayProfile,
) -> Result<Vec<RemoteGatewayProfile>, String> {
    let valid = validate_remote_gateway_profile(profile)?;
    let store_lock = crate::profiles::profile_store_lock(data_dir);
    let _guard = store_lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let store = crate::profiles::ProfileStore::new(data_dir.to_path_buf());
    let mut records = store.load()?;
    let mut wipe_name: Option<String> = None;
    if let Some(existing) = records.iter_mut().find(|p| p.name == valid.name) {
        let same_dest = existing.url == valid.url
            && existing.workspace == valid.workspace
            && existing.token_file == valid.token_file;
        existing.url = valid.url;
        existing.workspace = valid.workspace;
        existing.token_file = valid.token_file;
        if !same_dest {
            existing.token_id = None;
            existing.owner_node = None;
            existing.owner_signing_pubkey_b64 = None;
            existing.hpke_public_key_b64 = None;
            existing.hpke_thumbprint = None;
            existing.expires_at_unix = None;
            existing.refresh_supported = false;
            wipe_name = Some(existing.name.clone());
        }
    } else {
        records.push(crate::profiles::ProfileRecord {
            name: valid.name,
            url: valid.url,
            workspace: valid.workspace,
            token_file: valid.token_file,
            label: None,
            token_id: None,
            owner_node: None,
            owner_signing_pubkey_b64: None,
            hpke_public_key_b64: None,
            hpke_thumbprint: None,
            expires_at_unix: None,
            refresh_supported: false,
        });
    }
    store.save(&records)?;
    // Invalidate cache AFTER saving new profile so concurrent readers never pair
    // the new invalidation generation with the old profile/token!
    if let Some(name) = wipe_name
        && let Ok(cache) = crate::read_cache::EncryptedReadCache::open(data_dir.to_path_buf())
    {
        let _ = cache.invalidate_on_revocation(&format!("remote:{name}"));
    }
    load_remote_gateways(data_dir)
}

/// Remove a named remote gateway profile locally (without performing network revocation;
/// used by async callers that already ran best-effort `POST /oauth/revoke`).
pub(crate) fn remove_remote_gateway_local(
    data_dir: &Path,
    name: &str,
) -> Result<Vec<RemoteGatewayProfile>, String> {
    let trimmed = name.trim();
    let store_lock = crate::profiles::profile_store_lock(data_dir);
    let _guard = store_lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let store = crate::profiles::ProfileStore::new(data_dir.to_path_buf());
    let mut records = store.load()?;
    records.retain(|p| p.name != trimmed);
    store.save(&records)?;
    if let Ok(cache) = crate::read_cache::EncryptedReadCache::open(data_dir.to_path_buf()) {
        let _ = cache.invalidate_on_revocation(&format!("remote:{trimmed}"));
    }
    if !trimmed.is_empty()
        && !trimmed.contains('/')
        && !trimmed.contains('\\')
        && !trimmed.contains("..")
    {
        let _ = std::fs::remove_file(data_dir.join(format!("oauth-{trimmed}.json")));
        let _ = std::fs::remove_file(data_dir.join(format!("token-{trimmed}.txt")));
    }
    load_remote_gateways(data_dir)
}

/// Remove a named remote gateway profile from `<data_dir>/remote_gateways.json`,
/// performing best-effort bounded `POST /oauth/revoke` before deleting local OAuth tokens
/// while preserving all Phase 1 metadata on remaining paired profiles.
pub fn remove_remote_gateway(
    data_dir: &Path,
    name: &str,
) -> Result<Vec<RemoteGatewayProfile>, String> {
    let trimmed = name.trim();
    if crate::profiles::validate_profile_name(trimmed).is_ok() {
        let oauth_path = data_dir.join(format!("oauth-{trimmed}.json"));
        if let Ok(session) = crate::gateway_client::StoredOAuthSession::load(&oauth_path) {
            let _ = crate::gateway_client::revoke_oauth_session_best_effort_blocking(
                data_dir,
                &session,
                Duration::from_secs(3),
            );
        }
    }
    remove_remote_gateway_local(data_dir, trimmed)
}

/// Resolve a target identifier (`"local"`, `"remote:<name>"`, or `"<name>"`).
pub fn resolve_gateway_target(
    target_id: &str,
    profiles: &[RemoteGatewayProfile],
) -> Result<GatewayTarget, String> {
    let trimmed = target_id.trim();
    if trimmed.is_empty() || trimmed == "local" {
        return Ok(GatewayTarget::Local);
    }
    let name = trimmed.strip_prefix("remote:").unwrap_or(trimmed);
    profiles
        .iter()
        .find(|p| p.name == name)
        .cloned()
        .map(GatewayTarget::Remote)
        .ok_or_else(|| format!("unknown remote gateway target: {name}"))
}

pub(super) fn send_loopback_mcp_post(
    host: &str,
    port: u16,
    path: &str,
    token: Option<&str>,
    req_body: &str,
) -> Result<Value, McpCallError> {
    let redact = |s: &str| match token {
        Some(t) => redact_secret(s, t),
        None => s.to_owned(),
    };

    let connect_timeout = Duration::from_secs(3);
    let io_timeout = Duration::from_secs(30);
    let addrs = (host, port)
        .to_socket_addrs()
        .map_err(|e| redact(&format!("failed to resolve loopback server: {e}")))?;
    let mut stream = connect_first_loopback(addrs, connect_timeout)
        .ok_or_else(|| "could not connect to Escurel daemon on loopback".to_owned())?;
    stream
        .set_read_timeout(Some(io_timeout))
        .and_then(|()| stream.set_write_timeout(Some(io_timeout)))
        .map_err(|e| redact(&format!("failed to configure socket timeout: {e}")))?;

    let host_header = if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    let auth_header = match token {
        Some(t) if !t.is_empty() => format!("Authorization: Bearer {t}\r\n"),
        _ => String::new(),
    };
    let http_req = format!(
        "POST {path} HTTP/1.1\r\n\
Host: {host_header}\r\n\
{auth_header}Content-Type: application/json\r\n\
Accept: application/json, text/event-stream\r\n\
Content-Length: {}\r\n\
Connection: close\r\n\
\r\n\
{req_body}",
        req_body.len()
    );
    stream
        .write_all(http_req.as_bytes())
        .and_then(|()| stream.flush())
        .map_err(|e| redact(&format!("failed to send MCP request: {e}")))?;

    let mut raw_buf = Vec::new();
    stream
        .take(MCP_MAX_RESPONSE_BYTES)
        .read_to_end(&mut raw_buf)
        .map_err(|e| redact(&format!("failed to read MCP response: {e}")))?;

    let (hdr_end, sep_len) = find_header_end(&raw_buf)
        .ok_or_else(|| "malformed HTTP response from Escurel server".to_owned())?;
    let header_text = std::str::from_utf8(&raw_buf[..hdr_end])
        .map_err(|_| "malformed HTTP headers from Escurel server".to_owned())?;
    let mut lines = header_text.lines();
    let status_line = lines.next().unwrap_or("");
    let status_code: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| "malformed HTTP status line from Escurel server".to_owned())?;

    let mut content_type = "";
    let mut is_chunked = false;
    let mut content_length: Option<usize> = None;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim();
            let val = v.trim();
            if key.eq_ignore_ascii_case("content-type") {
                content_type = val;
            } else if key.eq_ignore_ascii_case("transfer-encoding")
                && val.to_ascii_lowercase().contains("chunked")
            {
                is_chunked = true;
            } else if key.eq_ignore_ascii_case("content-length") {
                content_length = val.parse().ok();
            }
        }
    }

    let raw_body = &raw_buf[hdr_end + sep_len..];
    let decoded_body = if is_chunked {
        decode_chunked_body(raw_body).map_err(|e| redact(&e))?
    } else if let Some(len) = content_length {
        raw_body[..raw_body.len().min(len)].to_vec()
    } else {
        raw_body.to_vec()
    };
    let body_text = String::from_utf8(decoded_body)
        .map_err(|_| "MCP response body was not valid UTF-8".to_owned())?;

    parse_mcp_http_response(status_code, content_type, &body_text, token)
}

pub(super) fn parse_mcp_http_response(
    status_code: u16,
    content_type: &str,
    body_text: &str,
    token: Option<&str>,
) -> Result<Value, McpCallError> {
    let redact = |s: &str| match token {
        Some(t) => redact_secret(s, t),
        None => s.to_owned(),
    };

    if !(200..300).contains(&status_code) {
        let snippet: String = body_text.trim().chars().take(400).collect();
        let msg = if snippet.is_empty() {
            format!("MCP HTTP {status_code}")
        } else {
            format!("MCP HTTP {status_code}: {snippet}")
        };
        return Err(McpCallError {
            message: redact(&msg),
            code: None,
            status: Some(status_code),
        });
    }

    let envelope = if content_type
        .to_ascii_lowercase()
        .contains("text/event-stream")
    {
        extract_sse_json_value(body_text)
    } else {
        serde_json::from_str::<Value>(body_text)
            .map_err(|e| format!("invalid JSON-RPC response from Escurel server: {e}"))
    }
    .map_err(|e| redact(&e))?;

    if let Some(err_val) = envelope.get("error").filter(|v| !v.is_null()) {
        let code = err_val
            .get("code")
            .and_then(Value::as_i64)
            .map(|c| format!(" ({c})"))
            .unwrap_or_default();
        let message = err_val
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("unknown MCP error");
        return Err(McpCallError {
            message: redact(&format!("MCP error{code}: {message}")),
            code: err_val
                .pointer("/data/code")
                .and_then(Value::as_str)
                .map(redact),
            status: None,
        });
    }

    envelope
        .get("result")
        .cloned()
        .ok_or_else(|| "MCP response missing JSON-RPC result".to_owned().into())
}

pub(super) fn run_http_client_blocking_http<F, Fut, T>(
    op: F,
) -> Result<T, crate::http_client::HttpMcpError>
where
    F: FnOnce(crate::http_client::EscurelHttpClient) -> Fut,
    Fut: std::future::Future<Output = Result<T, crate::http_client::HttpMcpError>>,
{
    run_http_client_blocking_http_with_ca(None, op)
}

fn run_http_client_blocking_http_with_ca<F, Fut, T>(
    ca_bundle_override: Option<&Path>,
    op: F,
) -> Result<T, crate::http_client::HttpMcpError>
where
    F: FnOnce(crate::http_client::EscurelHttpClient) -> Fut,
    Fut: std::future::Future<Output = Result<T, crate::http_client::HttpMcpError>>,
{
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| crate::http_client::HttpMcpError {
            message: format!("failed to initialize HTTP runtime: {e}"),
            code: None,
            status: None,
        })?;
    let client = crate::http_client::EscurelHttpClient::with_config_and_ca(
        crate::http_client::EscurelHttpClientConfig::default(),
        ca_bundle_override,
    )?;
    rt.block_on(op(client))
}

pub(super) fn send_http_mcp_post_http(
    base_url: &str,
    workspace: Option<&str>,
    token: Option<&str>,
    req_body: &Value,
) -> Result<Value, crate::http_client::HttpMcpError> {
    send_http_mcp_post_http_with_ca(base_url, workspace, token, None, req_body)
}

fn send_http_mcp_post_http_with_ca(
    base_url: &str,
    workspace: Option<&str>,
    token: Option<&str>,
    ca_bundle_override: Option<&Path>,
    req_body: &Value,
) -> Result<Value, crate::http_client::HttpMcpError> {
    run_http_client_blocking_http_with_ca(ca_bundle_override, |client| async move {
        client.mcp_post(base_url, workspace, token, req_body).await
    })
}

#[cfg(test)]
pub(super) fn send_http_mcp_post(
    base_url: &str,
    workspace: Option<&str>,
    token: Option<&str>,
    req_body: &Value,
) -> Result<Value, McpCallError> {
    send_http_mcp_post_http(base_url, workspace, token, req_body).map_err(McpCallError::from)
}

pub(super) fn send_http_mcp_post_with_ca(
    base_url: &str,
    workspace: Option<&str>,
    token: Option<&str>,
    ca_bundle_override: Option<&Path>,
    req_body: &Value,
) -> Result<Value, McpCallError> {
    send_http_mcp_post_http_with_ca(base_url, workspace, token, ca_bundle_override, req_body)
        .map_err(McpCallError::from)
}

/// Decode standard padded RFC 4648 base64 with a strict upper bound on output bytes.
pub fn decode_base64_bounded(raw: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    let input: Vec<u8> = raw
        .bytes()
        .filter(|b| !matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
        .collect();
    if input.is_empty() {
        return Ok(Vec::new());
    }
    if !input.len().is_multiple_of(4) {
        return Err("invalid base64 length".to_owned());
    }
    let pad = if input.ends_with(b"==") {
        2
    } else if input.ends_with(b"=") {
        1
    } else {
        0
    };
    let estimated = (input.len() / 4)
        .checked_mul(3)
        .and_then(|n| n.checked_sub(pad))
        .ok_or_else(|| "base64 size overflow".to_owned())?;
    if estimated > max_bytes {
        return Err(crate::outbox::format_file_too_large_error(
            Some(estimated as u64),
            max_bytes as u64,
        ));
    }

    let val = |b: u8| -> Result<u8, String> {
        match b {
            b'A'..=b'Z' => Ok(b - b'A'),
            b'a'..=b'z' => Ok(b - b'a' + 26),
            b'0'..=b'9' => Ok(b - b'0' + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err("invalid base64 character".to_owned()),
        }
    };

    let mut out = Vec::with_capacity(estimated);
    let chunks = input.chunks_exact(4);
    let total_chunks = chunks.len();
    for (idx, chunk) in chunks.enumerate() {
        let is_last = idx + 1 == total_chunks;
        let c0 = val(chunk[0])?;
        let c1 = val(chunk[1])?;
        match (chunk[2], chunk[3]) {
            (b'=', b'=') => {
                if !is_last {
                    return Err("unexpected base64 padding before end".to_owned());
                }
                let n = (u32::from(c0) << 18) | (u32::from(c1) << 12);
                out.push(((n >> 16) & 0xff) as u8);
            }
            (b'=', _) => {
                return Err("invalid base64 padding".to_owned());
            }
            (b2, b'=') => {
                if !is_last {
                    return Err("unexpected base64 padding before end".to_owned());
                }
                let c2 = val(b2)?;
                let n = (u32::from(c0) << 18) | (u32::from(c1) << 12) | (u32::from(c2) << 6);
                out.push(((n >> 16) & 0xff) as u8);
                out.push(((n >> 8) & 0xff) as u8);
            }
            (b2, b3) => {
                let c2 = val(b2)?;
                let c3 = val(b3)?;
                let n = (u32::from(c0) << 18)
                    | (u32::from(c1) << 12)
                    | (u32::from(c2) << 6)
                    | u32::from(c3);
                out.push(((n >> 16) & 0xff) as u8);
                out.push(((n >> 8) & 0xff) as u8);
                out.push((n & 0xff) as u8);
            }
        }
    }
    Ok(out)
}

fn short_endpoint_suffix(url: &str, workspace: &str) -> String {
    // Deterministic FNV-1a 64-bit hash to disambiguate colliding profile labels
    // without silently overwriting another desktop's URL/token or redirecting outbox.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in url
        .trim_end_matches('/')
        .bytes()
        .chain(std::iter::once(b'\n'))
        .chain(workspace.bytes())
    {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{:08x}", h & 0xffff_ffff)
}

fn resolve_paired_profile_name(
    existing: &[RemoteGatewayProfile],
    label: &str,
    url: &str,
    workspace: &str,
) -> String {
    let base_name = sanitize_profile_name(label);
    let normalized_url = url.trim_end_matches('/');
    let same_dest = |p: &RemoteGatewayProfile| {
        p.url.trim_end_matches('/') == normalized_url && p.workspace.as_deref() == Some(workspace)
    };
    let matches_or_unused = |cand: &str| match existing.iter().find(|p| p.name == cand) {
        None => true,
        Some(prev) => same_dest(prev),
    };
    if matches_or_unused(&base_name) {
        return base_name;
    }
    let suffix = short_endpoint_suffix(normalized_url, workspace);
    let first = format!("{base_name}-{suffix}");
    if matches_or_unused(&first) {
        return first;
    }
    let mut n = 2usize;
    loop {
        let cand = format!("{base_name}-{suffix}-{n}");
        if matches_or_unused(&cand) {
            return cand;
        }
        n += 1;
    }
}

/// Persist an exchanged companion bearer token for a parsed `escurel://pair?...` URI
/// into `<data_dir>/tokens/<name>.token` (`0600`) and `<data_dir>/remote_gateways.json` (`0600`).
/// Disambiguates colliding profile names whenever `(url, workspace)` differs so a new
/// pairing can NEVER silently overwrite another destination's credentials or redirect its outbox.
/// Returns `(active_target, workspace, metadata)` with zero bearer tokens.
pub fn save_paired_gateway_profile(
    data_dir: &Path,
    pair: &crate::profiles::PairUri,
    companion_token: &str,
) -> Result<(String, String, Vec<RemoteGatewayMetadata>), String> {
    let exchange = crate::http_client::PairingExchangeResponse {
        id: pair.pairing_id.clone(),
        label: Some(pair.label.clone()),
        workspace: pair.workspace.clone(),
        role: "device".to_owned(),
        expires_at_unix: 0,
        token: companion_token.to_owned(),
        refresh_supported: false,
        owner_node: None,
        owner_signing_pubkey_b64: None,
        hpke_public_key_b64: None,
        hpke_thumbprint: None,
    };
    save_paired_gateway_profile_with_exchange(data_dir, pair, &exchange)
}

/// Persist an exchanged key-bound companion token plus pinned owner signing/HPKE
/// metadata into `<data_dir>/tokens/<name>.token` (`0600`) and `<data_dir>/remote_gateways.json` (`0600`).
pub fn save_paired_gateway_profile_with_exchange(
    data_dir: &Path,
    pair: &crate::profiles::PairUri,
    exchange: &crate::http_client::PairingExchangeResponse,
) -> Result<(String, String, Vec<RemoteGatewayMetadata>), String> {
    let token = exchange.token.trim();
    if token.is_empty() {
        return Err("exchanged companion token must not be empty".to_owned());
    }
    let store_lock = crate::profiles::profile_store_lock(data_dir);
    let _sguard = store_lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    // Fail closed on corrupt remote_gateways.json rather than overwriting existing profiles/tokens.
    let existing = load_remote_gateways(data_dir)?;
    let profile_name =
        resolve_paired_profile_name(&existing, &pair.label, &pair.url, &pair.workspace);
    let token_path = data_dir
        .join("tokens")
        .join(format!("{profile_name}.token"));
    crate::outbox::write_atomic_0600(&token_path, token.as_bytes())?;

    let record = crate::profiles::ProfileRecord {
        name: profile_name.clone(),
        url: pair.url.clone(),
        workspace: Some(pair.workspace.clone()),
        token_file: Some(token_path.to_string_lossy().into_owned()),
        label: Some(pair.label.clone()),
        token_id: exchange.id.clone().or_else(|| pair.pairing_id.clone()),
        owner_node: exchange.owner_node.clone(),
        owner_signing_pubkey_b64: exchange.owner_signing_pubkey_b64.clone(),
        hpke_public_key_b64: exchange.hpke_public_key_b64.clone(),
        hpke_thumbprint: exchange.hpke_thumbprint.clone(),
        expires_at_unix: (exchange.expires_at_unix > 0).then_some(exchange.expires_at_unix),
        refresh_supported: exchange.refresh_supported,
    };
    let store = crate::profiles::ProfileStore::new(data_dir.to_path_buf());
    // Wipe any prior cached inbox/cursor if replacing an existing destination or pairing ID.
    let prior_match = store
        .load()
        .ok()
        .and_then(|recs| recs.into_iter().find(|r| r.name == profile_name));
    let replaced = prior_match.is_some_and(|prev| {
        prev.url != record.url
            || prev.workspace != record.workspace
            || prev.token_id != record.token_id
    });
    store.upsert(record)?;
    if replaced
        && let Ok(cache) = crate::read_cache::EncryptedReadCache::open(data_dir.to_path_buf())
    {
        let _ = cache.invalidate_on_revocation(&format!("remote:{profile_name}"));
    }
    let saved = load_remote_gateways(data_dir)?;
    let meta = saved
        .iter()
        .map(RemoteGatewayProfile::to_metadata)
        .collect();
    Ok((
        format!("remote:{profile_name}"),
        pair.workspace.clone(),
        meta,
    ))
}
