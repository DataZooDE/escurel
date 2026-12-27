use std::net::IpAddr;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use datazoo_link_core::{is_loopback_host, ErrorCode, LinkError, Result};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// RFC 3986 percent-decoding (preserves literal `+` so proxy passwords aren't corrupted!).
fn percent_decode_rfc3986(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push(((h << 4) | l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn format_host_port(host: &str, port: u16) -> String {
    let bare = host
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(host);
    if bare.contains(':') {
        format!("[{bare}]:{port}")
    } else {
        format!("{bare}:{port}")
    }
}

fn ip_in_cidr(ip: IpAddr, cidr: &str) -> bool {
    let Some((net_s, prefix_s)) = cidr.split_once('/') else {
        return false;
    };
    let (Ok(net_ip), Ok(prefix)) = (net_s.parse::<IpAddr>(), prefix_s.parse::<u8>()) else {
        return false;
    };
    match (ip, net_ip) {
        (IpAddr::V4(a), IpAddr::V4(n)) if prefix <= 32 => {
            let mask = if prefix == 0 {
                0
            } else {
                u32::MAX << (32 - prefix)
            };
            (u32::from(a) & mask) == (u32::from(n) & mask)
        }
        (IpAddr::V6(a), IpAddr::V6(n)) if prefix <= 128 => {
            let mask = if prefix == 0 {
                0
            } else {
                u128::MAX << (128 - prefix)
            };
            (u128::from(a) & mask) == (u128::from(n) & mask)
        }
        _ => false,
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct ProxyConfig {
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
}

impl std::fmt::Debug for ProxyConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProxyConfig")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("has_auth", &self.username.is_some())
            .finish()
    }
}

impl ProxyConfig {
    /// Parses an HTTP CONNECT proxy URL like `http://user:pass@proxy.corp:8080`.
    pub fn parse(raw: &str) -> Result<Self> {
        let trimmed = raw.trim();
        let Some(rest) = trimmed
            .strip_prefix("http://")
            .or_else(|| trimmed.strip_prefix("HTTP://"))
        else {
            return Err(LinkError::new(
                ErrorCode::ProxyInvalid,
                "proxy URL must use http:// scheme",
            ));
        };
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        if authority.is_empty() {
            return Err(LinkError::new(
                ErrorCode::ProxyInvalid,
                "proxy URL missing host",
            ));
        }
        let (userinfo, hostport) = match authority.rfind('@') {
            Some(at) => (Some(&authority[..at]), &authority[at + 1..]),
            None => (None, authority),
        };
        let (username, password) = match userinfo {
            Some(ui) => match ui.find(':') {
                Some(colon) => (
                    Some(percent_decode_rfc3986(&ui[..colon])),
                    Some(percent_decode_rfc3986(&ui[colon + 1..])),
                ),
                None => (Some(percent_decode_rfc3986(ui)), Some(String::new())),
            },
            None => (None, None),
        };
        let (host, port) = if hostport.starts_with('[') {
            let Some(close) = hostport.find(']') else {
                return Err(LinkError::new(
                    ErrorCode::ProxyInvalid,
                    "proxy URL malformed IPv6 host",
                ));
            };
            let h = hostport[1..close].to_owned();
            let after = &hostport[close + 1..];
            let p_str = after.strip_prefix(':').unwrap_or("8080");
            let p = p_str.parse::<u16>().map_err(|_| {
                LinkError::new(ErrorCode::ProxyInvalid, "proxy URL invalid port")
            })?;
            (h, p)
        } else {
            match hostport.rsplit_once(':') {
                Some((h, p_str)) => {
                    let p = p_str.parse::<u16>().map_err(|_| {
                        LinkError::new(ErrorCode::ProxyInvalid, "proxy URL invalid port")
                    })?;
                    (h.to_owned(), p)
                }
                None => (hostport.to_owned(), 8080),
            }
        };
        if host.is_empty() || port == 0 {
            return Err(LinkError::new(
                ErrorCode::ProxyInvalid,
                "proxy URL missing valid host or port",
            ));
        }
        Ok(Self {
            host,
            port,
            username,
            password,
        })
    }

    pub fn from_env() -> Option<Self> {
        for name in ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"] {
            if let Ok(v) = std::env::var(name) {
                if !v.trim().is_empty() {
                    if let Ok(cfg) = Self::parse(&v) {
                        return Some(cfg);
                    }
                }
            }
        }
        None
    }

    pub fn basic_auth_header(&self) -> Option<String> {
        let user = self.username.as_deref()?;
        let pass = self.password.as_deref().unwrap_or("");
        let encoded = B64.encode(format!("{user}:{pass}").as_bytes());
        Some(format!("Basic {encoded}"))
    }

    /// Returns true if `target_host` matches `NO_PROXY`/`no_proxy` env var entries.
    pub fn matches_no_proxy(&self, target_host: &str) -> bool {
        self.matches_no_proxy_with_port(target_host, None)
    }

    pub fn matches_no_proxy_with_port(&self, target_host: &str, target_port: Option<u16>) -> bool {
        if let Ok(no_proxy) = std::env::var("NO_PROXY").or_else(|_| std::env::var("no_proxy")) {
            let bare = target_host
                .strip_prefix('[')
                .and_then(|s| s.strip_suffix(']'))
                .unwrap_or(target_host);
            let low = bare.to_ascii_lowercase();
            let ip_opt = bare.parse::<IpAddr>().ok();
            for entry in no_proxy.split(',').map(|s| s.trim().to_ascii_lowercase()) {
                if entry.is_empty() {
                    continue;
                }
                if entry == "*" {
                    return true;
                }
                if let Some(ip) = ip_opt {
                    if ip_in_cidr(ip, &entry) {
                        return true;
                    }
                }
                let (e_host, e_port) = if entry.starts_with('[') {
                    if let Some((h, rest)) = entry.split_once(']') {
                        if rest.is_empty() {
                            (&h[1..], None)
                        } else if let Some(p_str) = rest.strip_prefix(':') {
                            let Ok(p) = p_str.parse::<u16>() else {
                                continue;
                            };
                            (&h[1..], Some(p))
                        } else {
                            continue;
                        }
                    } else {
                        continue;
                    }
                } else if entry.matches(':').count() == 1 {
                    let (h, p_str) = entry.split_once(':').unwrap();
                    let Ok(p) = p_str.parse::<u16>() else {
                        continue;
                    };
                    (h, Some(p))
                } else {
                    (entry.as_str(), None)
                };
                if let (Some(ep), Some(tp)) = (e_port, target_port) {
                    if ep != tp {
                        continue;
                    }
                }
                if let Some(suffix) = e_host.strip_prefix('.') {
                    if low == suffix || low.ends_with(&format!(".{suffix}")) {
                        return true;
                    }
                } else if low == e_host || low.ends_with(&format!(".{e_host}")) {
                    return true;
                }
            }
        }
        false
    }

    /// Returns true if `target_host` should bypass the proxy (NO_PROXY or loopback).
    pub fn should_bypass(&self, target_host: &str) -> bool {
        self.matches_no_proxy(target_host) || is_loopback_host(target_host)
    }
}

fn is_invalid_target_host(s: &str) -> bool {
    s.is_empty() || s.bytes().any(|b| b <= 0x20 || b == 0x7F)
}

/// Dials `target_host:target_port` either directly or through a corporate HTTP CONNECT proxy.
pub async fn connect_tcp_with_proxy(
    target_host: &str,
    target_port: u16,
    proxy: Option<&ProxyConfig>,
    timeout: Duration,
) -> Result<TcpStream> {
    if is_invalid_target_host(target_host) || target_port == 0 {
        return Err(LinkError::new(
            ErrorCode::ProxyInvalid,
            "invalid proxy target host or port",
        ));
    }
    let effective_proxy = proxy.filter(|p| !p.matches_no_proxy_with_port(target_host, Some(target_port)));
    let connect_fut = async {
        match effective_proxy {
            None => {
                let addr = format_host_port(target_host, target_port);
                TcpStream::connect(&addr).await.map_err(|e| {
                    LinkError::new(
                        ErrorCode::HttpTransport,
                        format!("TCP connect failed: {e}"),
                    )
                })
            }
            Some(p) => {
                let proxy_addr = format_host_port(&p.host, p.port);
                let mut stream = TcpStream::connect(&proxy_addr).await.map_err(|e| {
                    LinkError::new(
                        ErrorCode::ProxyConnectFailed,
                        format!("proxy TCP connect failed: {e}"),
                    )
                })?;
                let authority = format_host_port(target_host, target_port);
                let mut req = format!("CONNECT {authority} HTTP/1.1\r\nHost: {authority}\r\n");
                if let Some(auth) = p.basic_auth_header() {
                    req.push_str(&format!("Proxy-Authorization: {auth}\r\n"));
                }
                req.push_str("\r\n");
                stream.write_all(req.as_bytes()).await.map_err(|e| {
                    LinkError::new(
                        ErrorCode::ProxyConnectFailed,
                        format!("proxy CONNECT write failed: {e}"),
                    )
                })?;
                stream.flush().await.map_err(|e| {
                    LinkError::new(
                        ErrorCode::ProxyConnectFailed,
                        format!("proxy CONNECT flush failed: {e}"),
                    )
                })?;

                // Read HTTP/1.1 response headers byte-by-byte up to 8 KiB so we never over-read TLS ClientHello.
                let mut buf = Vec::with_capacity(256);
                let mut b = [0u8; 1];
                while !buf.ends_with(b"\r\n\r\n") {
                    if buf.len() >= 8192 {
                        return Err(LinkError::new(
                            ErrorCode::ProxyConnectFailed,
                            "proxy CONNECT response header exceeded 8 KiB",
                        ));
                    }
                    let n = stream.read(&mut b).await.map_err(|e| {
                        LinkError::new(
                            ErrorCode::ProxyConnectFailed,
                            format!("proxy CONNECT read failed: {e}"),
                        )
                    })?;
                    if n == 0 {
                        return Err(LinkError::new(
                            ErrorCode::ProxyConnectFailed,
                            "proxy closed connection during CONNECT handshake",
                        ));
                    }
                    buf.push(b[0]);
                }
                let head = String::from_utf8_lossy(&buf);
                let status_line = head.lines().next().unwrap_or("");
                let code: u16 = status_line
                    .split_whitespace()
                    .nth(1)
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0);
                if code == 407 {
                    return Err(LinkError::new(
                        ErrorCode::ProxyAuthRefused,
                        "proxy rejected authentication (HTTP 407)",
                    ));
                }
                if !(200..300).contains(&code) {
                    return Err(LinkError::new(
                        ErrorCode::ProxyConnectFailed,
                        format!("proxy CONNECT failed with HTTP {code}"),
                    ));
                }
                Ok(stream)
            }
        }
    };

    tokio::time::timeout(timeout, connect_fut)
        .await
        .map_err(|_| LinkError::new(ErrorCode::ProxyTimeout, "connect/proxy handshake timed out"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proxy_preserves_plus_in_password_and_brackets_ipv6() {
        let p = ProxyConfig::parse("http://user:p+a%2Bss@[::1]:8080").unwrap();
        assert_eq!(p.username.as_deref(), Some("user"));
        assert_eq!(p.password.as_deref(), Some("p+a+ss"));
        assert_eq!(p.host, "::1");
        assert_eq!(p.port, 8080);
        assert_eq!(format_host_port(&p.host, p.port), "[::1]:8080");
        assert_eq!(format_host_port("2001:db8::1", 443), "[2001:db8::1]:443");
    }

    #[test]
    fn cidr_and_leading_dot_matching() {
        assert!(ip_in_cidr("10.1.2.3".parse().unwrap(), "10.0.0.0/8"));
        assert!(!ip_in_cidr("192.168.1.1".parse().unwrap(), "10.0.0.0/8"));
        assert!(ip_in_cidr("fd00::5".parse().unwrap(), "fd00::/16"));
    }
}
