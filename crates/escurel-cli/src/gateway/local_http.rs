//! Loopback HTTP helpers, identity/profile header forwarding, and local ingest upload client.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use base64::Engine as _;
use datazoo_link_node::TrustDecision;
use escurel_link_adapter::{AdapterError, McpForwardResponse};
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue};
use reqwest::redirect::Policy;

use super::config::is_reserved_identity;
use crate::local;

pub(super) const MAX_LOCAL_RESPONSE_BYTES: usize = 16 * 1024 * 1024;
/// Raw byte cap leaving headroom for base64 + JSON envelope under local server's 16 MiB body cap.
pub(super) const MAX_LOCAL_INGEST_RAW_BYTES: usize = 11 * 1024 * 1024;

pub const GATEWAY_SUBJECT_HEADER: &str = "x-escurel-gateway-subject";
pub const GATEWAY_TENANT_HEADER: &str = "x-escurel-gateway-tenant";
pub const GATEWAY_GROUPS_HEADER: &str = "x-escurel-gateway-groups";

/// Loopback-only HTTP client for local `escurel-server` calls: always sets `.no_proxy()`
/// so ambient `HTTP_PROXY`/`HTTPS_PROXY` can never capture the owner bearer token.
pub(super) fn build_loopback_reqwest_client(timeout: Duration) -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .redirect(Policy::none())
        .no_proxy()
        .connect_timeout(Duration::from_secs(5))
        .timeout(timeout)
        .build()
        .context("build loopback HTTP client")
}

pub(super) async fn read_bounded_bytes(
    mut resp: reqwest::Response,
    max_bytes: usize,
) -> Result<Vec<u8>> {
    if let Some(len) = resp.content_length()
        && len > max_bytes as u64
    {
        bail!("HTTP response ({len} bytes) exceeds limit ({max_bytes} bytes)");
    }
    let mut buf = Vec::new();
    while let Some(chunk) = resp.chunk().await.context("read HTTP response chunk")? {
        if buf.len().saturating_add(chunk.len()) > max_bytes {
            bail!("HTTP response exceeded limit ({max_bytes} bytes)");
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}

fn validate_mcp_profile_value(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "personal" => Some("personal"),
        "knowledge" => Some("knowledge"),
        "agent" => Some("agent"),
        "full" => Some("full"),
        _ => None,
    }
}

fn mcp_profile_rank(canonical: &str) -> u8 {
    match canonical {
        "personal" => 0,
        "knowledge" => 1,
        "agent" => 2,
        _ => 3,
    }
}

/// Extract and validate any `?profile=<value>` query parameter(s) from a relayed MCP path.
/// Untrusted query parameters are stripped; invalid `profile` values fail closed with Err.
/// Multiple valid `profile=` parameters narrow to the strictest profile (`personal < knowledge < agent < full`).
pub(super) fn extract_validated_query_profile(
    req_path: &str,
) -> std::result::Result<Option<&'static str>, &'static str> {
    let Some((_, raw_query)) = req_path.split_once('?') else {
        return Ok(None);
    };
    let mut selected: Option<&'static str> = None;
    for pair in raw_query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v_opt) = match pair.split_once('=') {
            Some((k, v)) => (k, Some(v)),
            None => (pair, None),
        };
        let key_decoded = datazoo_link_core::url_decode(k);
        if key_decoded == "profile" {
            let raw_val = v_opt.ok_or("ESC-INVALID-PROFILE")?;
            let val_decoded = datazoo_link_core::url_decode(raw_val);
            let canonical =
                validate_mcp_profile_value(&val_decoded).ok_or("ESC-INVALID-PROFILE")?;
            selected = Some(match selected {
                Some(prev) if mcp_profile_rank(prev) <= mcp_profile_rank(canonical) => prev,
                _ => canonical,
            });
        }
    }
    Ok(selected)
}

pub(super) fn node_offline_mcp_response(detail: &str) -> McpForwardResponse {
    let body = serde_json::to_vec(&serde_json::json!({
        "error": "NODE_OFFLINE",
        "error_code": "NODE_OFFLINE",
        "message": "Local Escurel daemon is offline.",
        "detail": detail,
    }))
    .unwrap_or_else(|_| br#"{"error":"NODE_OFFLINE"}"#.to_vec());
    let mut headers = BTreeMap::new();
    headers.insert("content-type".to_owned(), "application/json".to_owned());
    McpForwardResponse {
        status: 503,
        headers,
        body,
    }
}

pub(super) fn build_local_mcp_headers(
    local_token: Option<&str>,
    authz: &TrustDecision,
    tenant_id: &str,
    src_headers: &BTreeMap<String, String>,
) -> Result<HeaderMap> {
    let mut out = HeaderMap::new();
    if let Some(tok) = local_token.map(str::trim).filter(|s| !s.is_empty()) {
        let val = HeaderValue::from_str(&format!("Bearer {tok}"))
            .context("local bearer token invalid header value")?;
        out.insert(AUTHORIZATION, val);
    }
    // Forward only safe MCP protocol headers — never caller Authorization or x-escurel-gateway-*.
    // Validate and allowlist `x-escurel-profile` (personal|knowledge|agent|full, lowercased).
    for (k, v) in src_headers {
        let lower = k.to_ascii_lowercase();
        if lower == "x-escurel-profile" {
            let Some(canonical) = validate_mcp_profile_value(v) else {
                bail!("ESC-INVALID-PROFILE: invalid X-Escurel-Profile value");
            };
            out.insert(
                HeaderName::from_static("x-escurel-profile"),
                HeaderValue::from_static(canonical),
            );
        } else if matches!(
            lower.as_str(),
            "mcp-session-id" | "mcp-protocol-version" | "content-type" | "accept"
        ) && let (Ok(name), Ok(val)) = (
            HeaderName::from_bytes(lower.as_bytes()),
            HeaderValue::from_str(v),
        ) {
            out.insert(name, val);
        }
    }
    if !out.contains_key(CONTENT_TYPE) {
        out.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    }
    if !authz.effective_subject.is_empty() {
        out.insert(
            HeaderName::from_static(GATEWAY_SUBJECT_HEADER),
            HeaderValue::from_str(&authz.effective_subject)
                .context("gateway subject invalid header value")?,
        );
        out.insert(
            HeaderName::from_static(GATEWAY_TENANT_HEADER),
            HeaderValue::from_str(tenant_id).context("gateway tenant invalid header value")?,
        );
        let safe_groups: Vec<&str> = authz
            .roles
            .iter()
            .map(String::as_str)
            .filter(|r| !r.is_empty() && !is_reserved_identity(r))
            .collect();
        if !safe_groups.is_empty() {
            let joined = safe_groups.join(",");
            if let Ok(val) = HeaderValue::from_str(&joined) {
                out.insert(HeaderName::from_static(GATEWAY_GROUPS_HEADER), val);
            }
        }
    }
    Ok(out)
}

/// Build the exact JSON body expected by `escurel-server`'s `IngestUploadRequest`
/// (`content_type`, `skill`, `park_in_inbox: true`, `event_id`, `filename`, `bytes_b64`).
pub(crate) fn build_local_ingest_payload(
    content: &[u8],
    filename: &str,
    content_type: &str,
    event_id: &str,
    skill: Option<&str>,
) -> Result<serde_json::Value> {
    if content.len() > MAX_LOCAL_INGEST_RAW_BYTES {
        bail!(
            "upload ({} bytes) exceeds local JSON ingest limit ({MAX_LOCAL_INGEST_RAW_BYTES} bytes)",
            content.len()
        );
    }
    let b64 = base64::engine::general_purpose::STANDARD.encode(content);
    let mut obj = serde_json::json!({
        "bytes_b64": b64,
        "filename": filename,
        "content_type": content_type,
        "event_id": event_id,
        "park_in_inbox": true,
    });
    if let Some(sk) = skill.map(str::trim).filter(|s| !s.is_empty()) {
        obj["skill"] = serde_json::Value::String(sk.to_owned());
    }
    Ok(obj)
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn ingest_to_local_server(
    client: &reqwest::Client,
    local_server_url: &str,
    local_token: Option<&str>,
    tenant_id: &str,
    workspace: &str,
    sender_sub: &str,
    event_id: &str,
    filename: &str,
    content_type: &str,
    skill: Option<&str>,
    content: &[u8],
) -> escurel_link_adapter::Result<()> {
    if content.len() > MAX_LOCAL_INGEST_RAW_BYTES {
        return Err(AdapterError::PayloadTooLarge(format!(
            "upload ({} bytes) exceeds local JSON ingest limit ({MAX_LOCAL_INGEST_RAW_BYTES} bytes)",
            content.len()
        )));
    }
    let payload = build_local_ingest_payload(content, filename, content_type, event_id, skill)
        .map_err(|e| AdapterError::InvalidRequest(e.to_string()))?;
    let url = format!("{local_server_url}/w/{workspace}/ingest/upload");
    let authz = TrustDecision {
        allowed: true,
        paired_subject: format!("paired:{sender_sub}"),
        effective_subject: sender_sub.to_owned(),
        roles: vec!["device".to_owned()],
        is_admin: false,
        ..Default::default()
    };
    let headers = build_local_mcp_headers(local_token, &authz, tenant_id, &BTreeMap::new())
        .map_err(|e| AdapterError::StorageError(e.to_string()))?;
    let resp = client
        .post(&url)
        .headers(headers)
        .json(&payload)
        .send()
        .await
        .map_err(|e| {
            AdapterError::UpstreamError(format!(
                "NODE_OFFLINE: local ingest upload POST {url}: {e}"
            ))
        })?;
    if !resp.status().is_success() {
        let status = resp.status();
        let body = read_bounded_bytes(resp, 4096).await.unwrap_or_default();
        let msg = format!(
            "local ingest upload returned HTTP {status}: {}",
            String::from_utf8_lossy(&body)
        );
        return match status.as_u16() {
            403 => Err(AdapterError::Forbidden(msg)),
            413 => Err(AdapterError::PayloadTooLarge(msg)),
            400 | 404 | 405 | 409 | 415 | 422 => Err(AdapterError::InvalidRequest(msg)),
            502..=504 => Err(AdapterError::UpstreamError(format!("NODE_OFFLINE: {msg}"))),
            _ => Err(AdapterError::StorageError(msg)),
        };
    }
    Ok(())
}

#[derive(Clone)]
pub(super) struct LocalEndpointResolver {
    pub(super) cli_server: Option<String>,
    pub(super) cli_workspace: Option<String>,
    pub(super) cli_config: Option<PathBuf>,
}

impl LocalEndpointResolver {
    pub(super) fn resolve(&self) -> escurel_link_adapter::Result<(String, Option<String>)> {
        local::resolve_local_info(
            self.cli_server.as_deref(),
            None,
            self.cli_workspace.as_deref(),
            self.cli_config.as_deref(),
        )
        .map(|info| (info.base_url.trim_end_matches('/').to_owned(), info.token))
        .map_err(|e| {
            AdapterError::UpstreamError(format!("NODE_OFFLINE: resolve live local server: {e}"))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_mcp_headers_propagate_identity_and_strip_reserved_groups() {
        let mut src = BTreeMap::new();
        src.insert("Authorization".to_owned(), "Bearer attacker".to_owned());
        src.insert("x-escurel-gateway-subject".to_owned(), "spoofed".to_owned());
        src.insert("Mcp-Session-Id".to_owned(), "sess-9".to_owned());
        src.insert("Accept".to_owned(), "application/json".to_owned());

        let authz = TrustDecision {
            allowed: true,
            paired_subject: "paired:alice@acme.test".to_owned(),
            effective_subject: "alice@acme.test".to_owned(),
            roles: vec![
                "ops".to_owned(),
                "escurel:admin".to_owned(),
                "ADMIN".to_owned(),
                "Owner".to_owned(),
                "companion:dev1".to_owned(),
                "agent:bot".to_owned(),
                "reviewers".to_owned(),
            ],
            is_admin: false,
            ..Default::default()
        };

        let h = build_local_mcp_headers(Some("local-secret"), &authz, "t_acme", &src).unwrap();
        assert_eq!(h.get(AUTHORIZATION).unwrap(), "Bearer local-secret");
        assert_eq!(h.get(GATEWAY_SUBJECT_HEADER).unwrap(), "alice@acme.test");
        assert_eq!(h.get(GATEWAY_TENANT_HEADER).unwrap(), "t_acme");
        assert_eq!(h.get(GATEWAY_GROUPS_HEADER).unwrap(), "ops,reviewers");
        assert_eq!(h.get("mcp-session-id").unwrap(), "sess-9");
        assert_eq!(h.get("accept").unwrap(), "application/json");
    }

    #[test]
    fn local_ingest_payload_uses_server_field_names_and_size_cap() {
        let payload = build_local_ingest_payload(
            b"hello world",
            "note.md",
            "text/markdown",
            "evt-42",
            Some("note"),
        )
        .unwrap();
        assert_eq!(payload["content_type"], "text/markdown");
        assert_eq!(payload["skill"], "note");
        assert_eq!(payload["park_in_inbox"], true);
        assert_eq!(payload["event_id"], "evt-42");
        assert_eq!(payload["filename"], "note.md");
        assert!(payload.get("mime").is_none());
        assert!(payload.get("label_skill").is_none());

        let too_big = vec![0u8; MAX_LOCAL_INGEST_RAW_BYTES + 1];
        assert!(
            build_local_ingest_payload(&too_big, "big.bin", "application/octet-stream", "e", None)
                .is_err()
        );
    }

    #[tokio::test]
    async fn ingest_to_local_server_maps_unreachable_to_503_upstream_node_offline() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let closed_addr = listener.local_addr().unwrap();
        drop(listener);

        let client = build_loopback_reqwest_client(Duration::from_secs(2)).unwrap();
        let err = ingest_to_local_server(
            &client,
            &format!("http://{closed_addr}"),
            None,
            "t_acme",
            "personal",
            "alice@acme.test",
            "evt-offline-1",
            "note.md",
            "text/markdown",
            None,
            b"hello",
        )
        .await
        .expect_err("unreachable local server must fail");
        assert_eq!(
            err.http_status(),
            503,
            "expected 503 UpstreamError for offline local server, got: {err:?}"
        );
        assert!(
            err.to_string().contains("NODE_OFFLINE"),
            "expected NODE_OFFLINE marker in error: {err}"
        );
    }
}
