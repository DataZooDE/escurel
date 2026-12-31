use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use datazoo_link_core::{is_loopback_host, parse_url, ErrorCode, LinkError, Result};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio_rustls::TlsConnector;

use crate::proxy::{
    decide_proxy_async, make_proxy_auths, make_proxy_resolver, open_proxy_tunnel, ProxyAuthFactory,
    ProxyConfig, ProxyResolver,
};
use crate::tls::{build_tls_client_config, server_name_for_host};

pub const MAX_HTTP_RESPONSE_BYTES: usize = 4 << 20;

#[derive(Debug, Clone)]
pub struct HttpRequest {
    pub method: String,
    pub url: String,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
    pub timeout_ms: u64,
    pub ca_bundle_path: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

#[async_trait]
pub trait HttpClient: Send + Sync {
    async fn send(&self, req: &HttpRequest) -> Result<HttpResponse>;
}

#[derive(Clone)]
pub struct HyperlessHttpClient {
    pub resolver: Arc<dyn ProxyResolver>,
    pub auths: Vec<ProxyAuthFactory>,
    pub ca_bundle_path: Option<PathBuf>,
    pub allow_insecure_loopback: bool,
}

impl std::fmt::Debug for HyperlessHttpClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HyperlessHttpClient")
            .field("resolver_source", &self.resolver.source_name())
            .field("auth_count", &self.auths.len())
            .field("ca_bundle_path", &self.ca_bundle_path)
            .field("allow_insecure_loopback", &self.allow_insecure_loopback)
            .finish()
    }
}

impl Default for HyperlessHttpClient {
    fn default() -> Self {
        Self::new(&ProxyConfig::default(), false)
    }
}

impl HyperlessHttpClient {
    pub fn new(proxy_cfg: &ProxyConfig, allow_insecure_loopback: bool) -> Self {
        Self {
            resolver: make_proxy_resolver(proxy_cfg),
            auths: make_proxy_auths(proxy_cfg),
            ca_bundle_path: proxy_cfg.ca_bundle_path.clone(),
            allow_insecure_loopback,
        }
    }

    pub fn with_resolver(
        resolver: Arc<dyn ProxyResolver>,
        auths: Vec<ProxyAuthFactory>,
        ca_bundle_path: Option<PathBuf>,
        allow_insecure_loopback: bool,
    ) -> Self {
        Self {
            resolver,
            auths,
            ca_bundle_path,
            allow_insecure_loopback,
        }
    }

    async fn exchange<S>(mut stream: S, host_header: &str, req: &HttpRequest, target: &str) -> Result<HttpResponse>
    where
        S: AsyncRead + AsyncWrite + Unpin,
    {
        if req.method.is_empty()
            || req
                .method
                .bytes()
                .any(|b| b == b'\r' || b == b'\n' || b == 0 || b == b' ')
        {
            return Err(LinkError::new(
                ErrorCode::InvalidArgument,
                "invalid HTTP method",
            ));
        }
        if host_header.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0)
            || target.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0)
        {
            return Err(LinkError::new(
                ErrorCode::InvalidArgument,
                "invalid characters in HTTP host or target",
            ));
        }
        let mut head = format!(
            "{} {target} HTTP/1.1\r\nHost: {host_header}\r\nConnection: close\r\nContent-Length: {}\r\n",
            req.method,
            req.body.len()
        );
        for (k, v) in &req.headers {
            if k.is_empty()
                || k.bytes()
                    .any(|b| b == b'\r' || b == b'\n' || b == 0 || b == b':')
                || v.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0)
            {
                return Err(LinkError::new(
                    ErrorCode::InvalidArgument,
                    "CRLF or NUL rejected in HTTP header",
                ));
            }
            if k.eq_ignore_ascii_case("transfer-encoding") {
                return Err(LinkError::new(
                    ErrorCode::InvalidArgument,
                    "caller Transfer-Encoding header is forbidden on outbound HTTP requests",
                ));
            }
            if k.eq_ignore_ascii_case("host")
                || k.eq_ignore_ascii_case("content-length")
                || k.eq_ignore_ascii_case("connection")
            {
                continue;
            }
            head.push_str(&format!("{k}: {v}\r\n"));
        }
        head.push_str("\r\n");

        stream
            .write_all(head.as_bytes())
            .await
            .map_err(|e| LinkError::new(ErrorCode::HttpTransport, format!("HTTP write header: {e}")))?;
        if !req.body.is_empty() {
            stream
                .write_all(&req.body)
                .await
                .map_err(|e| LinkError::new(ErrorCode::HttpTransport, format!("HTTP write body: {e}")))?;
        }
        stream
            .flush()
            .await
            .map_err(|e| LinkError::new(ErrorCode::HttpTransport, format!("HTTP flush: {e}")))?;

        let mut raw = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            match stream.read(&mut buf).await {
                Ok(0) => break,
                Ok(n) => {
                    if raw.len() + n > MAX_HTTP_RESPONSE_BYTES + 65536 {
                        return Err(LinkError::new(
                            ErrorCode::PayloadTooLarge,
                            "HTTP response exceeded maximum allowed size",
                        ));
                    }
                    raw.extend_from_slice(&buf[..n]);
                    if is_http1_response_complete(&raw) {
                        break;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                    // Some TLS relays tear down TCP right after Connection: close without close_notify.
                    // Accept ONLY if we already received a syntactically complete HTTP/1.1 response.
                    if is_http1_response_complete(&raw) {
                        break;
                    }
                    return Err(LinkError::new(
                        ErrorCode::HttpTransport,
                        format!("HTTP read: {e}"),
                    ));
                }
                Err(e) => {
                    return Err(LinkError::new(
                        ErrorCode::HttpTransport,
                        format!("HTTP read: {e}"),
                    ));
                }
            }
        }

        parse_http1_response(&raw)
    }
}

#[async_trait]
impl HttpClient for HyperlessHttpClient {
    async fn send(&self, req: &HttpRequest) -> Result<HttpResponse> {
        let u = parse_url(&req.url)?;
        if u.scheme != "https"
            && !(self.allow_insecure_loopback && u.scheme == "http" && is_loopback_host(&u.host))
        {
            return Err(LinkError::new(
                ErrorCode::InvalidArgument,
                "HTTP client requires https:// (http:// permitted only on loopback in test mode)",
            ));
        }
        let port = u.port_u16()?;
        let default_port = (u.scheme == "https" && port == 443) || (u.scheme == "http" && port == 80);
        let host_header = if default_port {
            u.host.clone()
        } else {
            format!("{}:{port}", u.host)
        };
        let timeout = Duration::from_millis(req.timeout_ms.max(100));
        let decision = decide_proxy_async(
            req.url.clone(),
            Some(self.resolver.clone()),
            self.auths.clone(),
            timeout,
        )
        .await?;
        let tcp = open_proxy_tunnel(u.host_unbracketed(), port, &decision, timeout).await?;

        if u.is_tls() {
            let ca_path = req
                .ca_bundle_path
                .as_deref()
                .or(self.ca_bundle_path.as_deref());
            let tls_cfg = build_tls_client_config(ca_path)?;
            let connector = TlsConnector::from(tls_cfg);
            let sni = server_name_for_host(&u.host)?;
            let tls_stream = tokio::time::timeout(timeout, connector.connect(sni, tcp))
                .await
                .map_err(|_| LinkError::new(ErrorCode::HttpTransport, "TLS handshake timed out"))?
                .map_err(|e| {
                    LinkError::new(ErrorCode::HttpTransport, format!("TLS handshake failed: {e}"))
                })?;
            tokio::time::timeout(timeout, Self::exchange(tls_stream, &host_header, req, &u.target))
                .await
                .map_err(|_| LinkError::new(ErrorCode::HttpTransport, "HTTP exchange timed out"))?
        } else {
            tokio::time::timeout(timeout, Self::exchange(tcp, &host_header, req, &u.target))
                .await
                .map_err(|_| LinkError::new(ErrorCode::HttpTransport, "HTTP exchange timed out"))?
        }
    }
}

fn is_http1_response_complete(raw: &[u8]) -> bool {
    let mut headers_buf = [httparse::EMPTY_HEADER; 128];
    let mut resp = httparse::Response::new(&mut headers_buf);
    let Ok(httparse::Status::Complete(body_offset)) = resp.parse(raw) else {
        return false;
    };
    let mut is_chunked = false;
    let mut content_length: Option<usize> = None;
    for h in resp.headers {
        let val = String::from_utf8_lossy(h.value);
        if h.name.eq_ignore_ascii_case("transfer-encoding")
            && val.to_ascii_lowercase().contains("chunked")
        {
            is_chunked = true;
        } else if h.name.eq_ignore_ascii_case("content-length") {
            content_length = val.trim().parse::<usize>().ok();
        }
    }
    let body_raw = &raw[body_offset..];
    if is_chunked {
        decode_chunked_body(body_raw).is_ok()
    } else if let Some(cl) = content_length {
        body_raw.len() >= cl
    } else {
        false
    }
}

fn parse_http1_response(raw: &[u8]) -> Result<HttpResponse> {
    let mut headers_buf = [httparse::EMPTY_HEADER; 128];
    let mut resp = httparse::Response::new(&mut headers_buf);
    let body_offset = match resp.parse(raw) {
        Ok(httparse::Status::Complete(n)) => n,
        Ok(httparse::Status::Partial) => {
            return Err(LinkError::new(
                ErrorCode::HttpTransport,
                "incomplete HTTP response headers",
            ));
        }
        Err(_) => {
            return Err(LinkError::new(
                ErrorCode::HttpTransport,
                "malformed HTTP response",
            ));
        }
    };
    let status = resp.code.ok_or_else(|| {
        LinkError::new(ErrorCode::HttpTransport, "HTTP response missing status code")
    })?;
    let mut headers = BTreeMap::new();
    let mut is_chunked = false;
    let mut has_te = false;
    let mut content_length: Option<usize> = None;
    for h in resp.headers {
        let name = h.name.to_ascii_lowercase();
        let val = String::from_utf8_lossy(h.value).trim().to_owned();
        if name == "transfer-encoding" {
            if has_te {
                return Err(LinkError::new(
                    ErrorCode::HttpTransport,
                    "duplicate Transfer-Encoding header rejected",
                ));
            }
            has_te = true;
            let tokens: Vec<String> = val
                .split(',')
                .map(|t| t.trim().to_ascii_lowercase())
                .filter(|t| !t.is_empty())
                .collect();
            if tokens.len() != 1 || tokens[0] != "chunked" {
                return Err(LinkError::new(
                    ErrorCode::HttpTransport,
                    "unsupported or compound Transfer-Encoding (only sole chunked allowed)",
                ));
            }
            is_chunked = true;
        }
        if name == "content-length" {
            let parsed = val.parse::<usize>().map_err(|_| {
                LinkError::new(ErrorCode::HttpTransport, "invalid Content-Length header")
            })?;
            if let Some(prev) = content_length {
                if prev != parsed {
                    return Err(LinkError::new(
                        ErrorCode::HttpTransport,
                        "conflicting duplicate Content-Length headers",
                    ));
                }
                return Err(LinkError::new(
                    ErrorCode::HttpTransport,
                    "duplicate Content-Length headers rejected",
                ));
            }
            content_length = Some(parsed);
        }
        headers.insert(name, val);
    }
    if has_te && content_length.is_some() {
        return Err(LinkError::new(
            ErrorCode::HttpTransport,
            "conflicting Transfer-Encoding and Content-Length headers rejected",
        ));
    }
    let body_raw = &raw[body_offset..];
    let body = if is_chunked {
        decode_chunked_body(body_raw)?
    } else if let Some(cl) = content_length {
        if cl > MAX_HTTP_RESPONSE_BYTES {
            return Err(LinkError::new(
                ErrorCode::PayloadTooLarge,
                "HTTP response body exceeds cap",
            ));
        }
        if body_raw.len() < cl {
            return Err(LinkError::new(
                ErrorCode::HttpTransport,
                "truncated HTTP response body",
            ));
        }
        body_raw[..cl].to_vec()
    } else {
        if body_raw.len() > MAX_HTTP_RESPONSE_BYTES {
            return Err(LinkError::new(
                ErrorCode::PayloadTooLarge,
                "close-delimited HTTP response body exceeds cap",
            ));
        }
        body_raw.to_vec()
    };
    Ok(HttpResponse {
        status,
        headers,
        body,
    })
}

const MAX_CHUNKED_TRAILERS_BYTES: usize = 8192;

fn decode_chunked_body(mut data: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let Some(pos) = data.windows(2).position(|w| w == b"\r\n") else {
            return Err(LinkError::new(
                ErrorCode::HttpTransport,
                "malformed chunked response",
            ));
        };
        let size_line = std::str::from_utf8(&data[..pos]).map_err(|_| {
            LinkError::new(ErrorCode::HttpTransport, "invalid chunk size encoding")
        })?;
        let size_hex = size_line.split(';').next().unwrap_or("").trim();
        let chunk_len = usize::from_str_radix(size_hex, 16)
            .map_err(|_| LinkError::new(ErrorCode::HttpTransport, "invalid chunk size hex"))?;
        data = &data[pos + 2..];
        if chunk_len == 0 {
            // RFC 9112 §7.1.2: empty trailer section (`\r\n`) or bounded trailer lines ending in `\r\n\r\n`.
            if data.starts_with(b"\r\n") {
                break;
            }
            let scan = &data[..data.len().min(MAX_CHUNKED_TRAILERS_BYTES)];
            if scan.windows(4).any(|w| w == b"\r\n\r\n") {
                break;
            }
            return Err(LinkError::new(
                ErrorCode::HttpTransport,
                "missing or oversized terminating CRLF after final zero chunk",
            ));
        }
        if chunk_len > MAX_HTTP_RESPONSE_BYTES.saturating_sub(out.len()) {
            return Err(LinkError::new(
                ErrorCode::PayloadTooLarge,
                "chunked HTTP response exceeded cap",
            ));
        }
        let Some(frame_len) = chunk_len.checked_add(2) else {
            return Err(LinkError::new(
                ErrorCode::PayloadTooLarge,
                "chunk size overflow",
            ));
        };
        if data.len() < frame_len {
            return Err(LinkError::new(
                ErrorCode::HttpTransport,
                "truncated chunked response payload",
            ));
        }
        if &data[chunk_len..frame_len] != b"\r\n" {
            return Err(LinkError::new(
                ErrorCode::HttpTransport,
                "missing trailing CRLF after chunk payload",
            ));
        }
        out.extend_from_slice(&data[..chunk_len]);
        data = &data[frame_len..];
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_size_overflow_returns_err_without_panic() {
        let raw = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n1\r\nA\r\nffffffffffffffff\r\nXX";
        let err = parse_http1_response(raw).unwrap_err();
        assert_eq!(err.code, ErrorCode::PayloadTooLarge);
    }

    #[test]
    fn http_framing_rejects_te_cl_conflict_and_allows_bounded_trailers() {
        let conflict = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: gzip\r\nContent-Length: 4\r\n\r\ntest";
        assert!(parse_http1_response(conflict).is_err());

        let non_final = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked, gzip\r\n\r\n0\r\n\r\n";
        assert!(parse_http1_response(non_final).is_err());

        let dup_cl = b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nContent-Length: 4\r\n\r\ntest";
        assert!(parse_http1_response(dup_cl).is_err());

        let with_trailer =
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n0\r\nX-Check: ok\r\n\r\n";
        let resp = parse_http1_response(with_trailer).unwrap();
        assert_eq!(resp.body, b"abc");

        let oversized_close = format!(
            "HTTP/1.1 200 OK\r\n\r\n{}",
            "A".repeat(MAX_HTTP_RESPONSE_BYTES + 1)
        );
        assert_eq!(
            parse_http1_response(oversized_close.as_bytes()).unwrap_err().code,
            ErrorCode::PayloadTooLarge
        );
    }
}
