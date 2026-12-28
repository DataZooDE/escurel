#![deny(unsafe_code)]

use std::fmt;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::sync::Arc;

use datazoo_link_core::{ErrorCode, LinkError, Result};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(any(windows, target_os = "macos")))]
mod unix;
#[cfg(windows)]
mod windows;

/// Canonical proxy selection mode matching C++ `ProxyMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyMode {
    #[default]
    Automatic,
    Manual,
    Direct,
}

/// Trust provenance of a resolved proxy endpoint.
///
/// Defaults to [`ProxyOrigin::Discovered`] (fail closed: WPAD proxies NEVER receive
/// SSPI/Negotiate/NTLM or Basic credentials).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyOrigin {
    Configured,
    Pac,
    #[default]
    Discovered,
}

impl ProxyOrigin {
    /// Returns `true` strictly for `Configured` and `Pac`; NEVER for `Discovered` (WPAD).
    pub const fn allows_sspi(self) -> bool {
        matches!(self, Self::Configured | Self::Pac)
    }
}

/// Closed enum of proxy resolution sources matching C++ `ProxySource` and `spec/vectors/proxy.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxySource {
    LoopbackBypass,
    ExplicitDirect,
    ExplicitManual,
    EnvHttpsProxy,
    EnvNoProxyBypass,
    OsWindowsManual,
    OsWindowsPac,
    OsWindowsWpad,
    OsWindowsServiceDefault,
    OsMacosManual,
    OsMacosPac,
    OsMacosWpad,
    OsLinuxSystem,
    OsAndroidSystem,
    OsBypass,
    DirectFallback,
}

impl ProxySource {
    /// Human-readable label derived from the source (never contains credentials).
    pub const fn source_label(self) -> &'static str {
        proxy_source_label(self)
    }

    /// Canonical snake_case identifier matching `spec/vectors/proxy.json`.
    pub const fn source_id(self) -> &'static str {
        proxy_source_id(self)
    }
}

/// Human-readable label for a [`ProxySource`] (never contains credentials).
pub const fn proxy_source_label(source: ProxySource) -> &'static str {
    match source {
        ProxySource::LoopbackBypass => "Direct (loopback)",
        ProxySource::ExplicitDirect => "Direct (configured)",
        ProxySource::ExplicitManual => "Manual proxy setting",
        ProxySource::EnvHttpsProxy => "Environment (HTTPS_PROXY)",
        ProxySource::EnvNoProxyBypass => "Direct (NO_PROXY)",
        ProxySource::OsWindowsManual => "Windows system proxy",
        ProxySource::OsWindowsPac => "Windows automatic proxy script (PAC)",
        ProxySource::OsWindowsWpad => "Windows auto-detected proxy (WPAD)",
        ProxySource::OsWindowsServiceDefault => "Windows WinHTTP default proxy (service)",
        ProxySource::OsMacosManual => "macOS system proxy",
        ProxySource::OsMacosPac => "macOS automatic proxy script (PAC)",
        ProxySource::OsMacosWpad => "macOS auto-detected proxy (WPAD)",
        ProxySource::OsLinuxSystem => "Linux system proxy",
        ProxySource::OsAndroidSystem => "Android system proxy",
        ProxySource::OsBypass => "Direct (system bypass list)",
        ProxySource::DirectFallback => "Direct (no proxy configured)",
    }
}

/// Canonical snake_case identifier for a [`ProxySource`] matching `spec/vectors/proxy.json`.
pub const fn proxy_source_id(source: ProxySource) -> &'static str {
    match source {
        ProxySource::LoopbackBypass => "loopback_bypass",
        ProxySource::ExplicitDirect => "explicit_direct",
        ProxySource::ExplicitManual => "explicit_manual",
        ProxySource::EnvHttpsProxy => "env_https_proxy",
        ProxySource::EnvNoProxyBypass => "env_no_proxy_bypass",
        ProxySource::OsWindowsManual => "os_windows_manual",
        ProxySource::OsWindowsPac => "os_windows_pac",
        ProxySource::OsWindowsWpad => "os_windows_wpad",
        ProxySource::OsWindowsServiceDefault => "os_windows_service_default",
        ProxySource::OsMacosManual => "os_macos_manual",
        ProxySource::OsMacosPac => "os_macos_pac",
        ProxySource::OsMacosWpad => "os_macos_wpad",
        ProxySource::OsLinuxSystem => "os_linux_system",
        ProxySource::OsAndroidSystem => "os_android_system",
        ProxySource::OsBypass => "os_bypass",
        ProxySource::DirectFallback => "direct_fallback",
    }
}

/// Structured non-fatal diagnostic warning emitted during proxy resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyWarningCode {
    #[default]
    None,
    WpadCredentialsBlocked,
    WindowsServiceAccountNote,
    PacFallbackDirect,
    UnsupportedSocksIgnored,
}

/// Resolved HTTP CONNECT proxy endpoint (never carries credentials).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyEndpoint {
    pub host: String,
    pub port: u16,
    pub origin: ProxyOrigin,
}

impl Default for ProxyEndpoint {
    fn default() -> Self {
        Self {
            host: String::new(),
            port: 0,
            origin: ProxyOrigin::Discovered,
        }
    }
}

impl ProxyEndpoint {
    /// Formats `host:port`, bracketing bare IPv6 literals. Never contains credentials.
    pub fn display_addr(&self) -> String {
        if self.host.contains(':') && !self.host.starts_with('[') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }
}

impl fmt::Display for ProxyEndpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.display_addr())
    }
}

/// One candidate route returned by a proxy resolver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProxyRoute {
    Direct,
    Via(ProxyEndpoint),
}

impl ProxyRoute {
    pub const fn is_direct(&self) -> bool {
        matches!(self, Self::Direct)
    }
}

/// Full resolution metadata returned by `ProxyResolver::resolve_detailed`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyResolution {
    pub routes: Vec<ProxyRoute>,
    pub source: ProxySource,
    pub source_label: &'static str,
    pub origin: Option<ProxyOrigin>,
    pub bypass_matched: bool,
    pub sspi_allowed: bool,
    pub warning_code: ProxyWarningCode,
    pub warning: Option<String>,
}

impl ProxyResolution {
    /// Builds a direct resolution with canonical source metadata.
    pub fn direct(
        source: ProxySource,
        bypass_matched: bool,
        warning_code: ProxyWarningCode,
        warning: Option<String>,
    ) -> Self {
        Self {
            routes: vec![ProxyRoute::Direct],
            source,
            source_label: proxy_source_label(source),
            origin: None,
            bypass_matched,
            sspi_allowed: false,
            warning_code,
            warning,
        }
    }
}

/// Challenge-response HTTP `407` proxy authenticator.
pub trait ProxyAuthenticator: Send {
    /// Given `Proxy-Authenticate` header values from HTTP 407, returns the next
    /// `Proxy-Authorization` value or `None` if no credentials can/should be offered.
    fn respond(
        &mut self,
        proxy: &ProxyEndpoint,
        challenges: &[String],
    ) -> Option<Zeroizing<String>>;

    fn scheme(&self) -> &str;

    fn declined_reason(&self) -> &str {
        ""
    }

    fn wpad_denied(&self) -> bool {
        false
    }
}

pub type ProxyAuthFactory =
    Arc<dyn Fn(&ProxyEndpoint) -> Option<Box<dyn ProxyAuthenticator>> + Send + Sync>;

struct OriginGuardedSspiAuth {
    inner: Box<dyn ProxyAuthenticator>,
    scheme_label: String,
    declined: String,
    wpad_denied: bool,
}

impl ProxyAuthenticator for OriginGuardedSspiAuth {
    fn respond(
        &mut self,
        proxy: &ProxyEndpoint,
        challenges: &[String],
    ) -> Option<Zeroizing<String>> {
        if !proxy.origin.allows_sspi() {
            self.wpad_denied = true;
            self.declined =
                "proxy was auto-discovered via WPAD; SSPI/Negotiate/NTLM credentials are refused"
                    .to_owned();
            return None;
        }
        let resp = self.inner.respond(proxy, challenges);
        if resp.is_none() {
            self.declined = self.inner.declined_reason().to_owned();
        }
        resp
    }

    fn scheme(&self) -> &str {
        let s = self.inner.scheme();
        if s.is_empty() {
            &self.scheme_label
        } else {
            s
        }
    }

    fn declined_reason(&self) -> &str {
        &self.declined
    }

    fn wpad_denied(&self) -> bool {
        self.wpad_denied
    }
}

/// Wraps an SSPI/Negotiate/NTLM authenticator so `ProxyOrigin::Discovered` (WPAD)
/// is unconditionally refused BEFORE the inner authenticator is ever invoked.
pub fn make_origin_guarded_sspi_auth(
    inner: Box<dyn ProxyAuthenticator>,
    scheme_label: &str,
) -> Box<dyn ProxyAuthenticator> {
    Box::new(OriginGuardedSspiAuth {
        inner,
        scheme_label: scheme_label.to_owned(),
        declined: String::new(),
        wpad_denied: false,
    })
}

/// Parsed proxy URL components with zeroized transient credentials.
#[derive(Clone)]
pub struct ParsedProxy {
    pub endpoint: ProxyEndpoint,
    pub user: Zeroizing<String>,
    pub password: Zeroizing<String>,
}

impl fmt::Debug for ParsedProxy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ParsedProxy")
            .field("endpoint", &self.endpoint)
            .field(
                "has_auth",
                &(!self.user.is_empty() || !self.password.is_empty()),
            )
            .finish()
    }
}

/// RFC 3986 percent-decoding (preserves literal `+` so passwords are not corrupted).
fn rfc3986_decode(input: &str) -> Zeroizing<String> {
    let bytes = input.as_bytes();
    let mut out = Zeroizing::new(Vec::with_capacity(bytes.len()));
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
    let s = String::from_utf8_lossy(&out).into_owned();
    Zeroizing::new(s)
}

fn parse_port_strict(port_str: &str) -> Option<u16> {
    if port_str.is_empty() || port_str.len() > 5 || !port_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let p: u32 = port_str.parse().ok()?;
    if (1..=65535).contains(&p) {
        Some(p as u16)
    } else {
        None
    }
}

fn bare_host(h: &str) -> &str {
    h.strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(h)
}

fn is_valid_proxy_host_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b':' | b'[' | b']')
}

/// Strictly parses `"http://[user:pass@]host[:port][/]"` or `"host:port"`.
///
/// Bare host without `http://` scheme or `:port` is rejected.
/// IPv6 hosts retain brackets (matching `spec/vectors/proxy.json`).
/// Returns `ProxyOrigin::Discovered` by default (fail closed); callers promote `Configured`/`Pac`.
/// Error messages NEVER echo the raw input value or credentials.
pub fn parse_proxy_url(value: &str) -> Result<ParsedProxy> {
    let trimmed = Zeroizing::new(value.trim().to_owned());
    if trimmed.is_empty() {
        return Err(LinkError::new(
            ErrorCode::ProxyInvalid,
            "proxy URL is empty",
        ));
    }
    if trimmed
        .bytes()
        .any(|b| b <= 0x20 || b == 0x7f || b == b'\\')
    {
        return Err(LinkError::new(
            ErrorCode::ProxyInvalid,
            "proxy URL contains invalid character",
        ));
    }

    let mut work: &str = &trimmed;
    let mut has_scheme = false;
    if let Some(sch_idx) = work.find("://") {
        has_scheme = true;
        let scheme = work[..sch_idx].to_ascii_lowercase();
        if scheme.starts_with("socks") {
            return Err(LinkError::new(
                ErrorCode::ProxyInvalid,
                "SOCKS proxies are not supported yet; use an HTTP proxy (http://host:port) or Direct",
            ));
        }
        if scheme != "http" {
            return Err(LinkError::new(
                ErrorCode::ProxyInvalid,
                "unsupported proxy scheme (only http:// is supported)",
            ));
        }
        work = &work[sch_idx + 3..];
    }

    if let Some(slash) = work.find('/') {
        if work[slash..].bytes().any(|b| b != b'/') {
            return Err(LinkError::new(
                ErrorCode::ProxyInvalid,
                "proxy URL must not contain a path",
            ));
        }
        work = &work[..slash];
    }

    let (user, password) = if let Some(at) = work.rfind('@') {
        let ui = &work[..at];
        work = &work[at + 1..];
        match ui.find(':') {
            Some(colon) => (
                rfc3986_decode(&ui[..colon]),
                rfc3986_decode(&ui[colon + 1..]),
            ),
            None => (rfc3986_decode(ui), Zeroizing::new(String::new())),
        }
    } else {
        (Zeroizing::new(String::new()), Zeroizing::new(String::new()))
    };

    if work.contains(['?', '#']) {
        return Err(LinkError::new(
            ErrorCode::ProxyInvalid,
            "proxy URL must not contain query or fragment",
        ));
    }

    if work.ends_with(':') {
        return Err(LinkError::new(
            ErrorCode::ProxyInvalid,
            "proxy address: empty port",
        ));
    }

    let (host, port_str): (&str, Option<&str>) = if work.starts_with('[') {
        let Some(close) = work.find(']') else {
            return Err(LinkError::new(
                ErrorCode::ProxyInvalid,
                "proxy address: malformed IPv6 host",
            ));
        };
        let h = &work[..=close];
        let after = &work[close + 1..];
        if after.is_empty() {
            (h, None)
        } else if let Some(p) = after.strip_prefix(':') {
            (h, Some(p))
        } else {
            return Err(LinkError::new(
                ErrorCode::ProxyInvalid,
                "proxy address: malformed host",
            ));
        }
    } else {
        if work.contains(['[', ']']) {
            return Err(LinkError::new(
                ErrorCode::ProxyInvalid,
                "proxy address: invalid brackets in host",
            ));
        }
        match work.find(':') {
            Some(colon) => {
                let p = &work[colon + 1..];
                if p.contains(':') {
                    return Err(LinkError::new(
                        ErrorCode::ProxyInvalid,
                        "proxy address: IPv6 host must be bracketed",
                    ));
                }
                (&work[..colon], Some(p))
            }
            None => (work, None),
        }
    };

    if host.is_empty() || host == "[]" {
        return Err(LinkError::new(
            ErrorCode::ProxyInvalid,
            "proxy address: missing host",
        ));
    }
    if !host.bytes().all(is_valid_proxy_host_char) {
        return Err(LinkError::new(
            ErrorCode::ProxyInvalid,
            "proxy address: invalid host name",
        ));
    }

    let port = match port_str {
        None => {
            if !has_scheme {
                return Err(LinkError::new(
                    ErrorCode::ProxyInvalid,
                    "proxy address without http:// scheme must include :port",
                ));
            }
            80
        }
        Some(ps) => parse_port_strict(ps).ok_or_else(|| {
            LinkError::new(ErrorCode::ProxyInvalid, "proxy address: invalid port")
        })?,
    };

    Ok(ParsedProxy {
        endpoint: ProxyEndpoint {
            host: host.to_owned(),
            port,
            origin: ProxyOrigin::Discovered,
        },
        user,
        password,
    })
}

fn is_short_ipv4_loopback(h: &str) -> bool {
    if h.is_empty() {
        return false;
    }
    let mut parts = [0u32; 4];
    let mut count = 0usize;
    for seg in h.split('.') {
        if count == 4 || seg.is_empty() {
            return false;
        }
        let (base, digits) =
            if let Some(rest) = seg.strip_prefix("0x").or_else(|| seg.strip_prefix("0X")) {
                if rest.is_empty() {
                    return false;
                }
                (16u64, rest)
            } else if seg.len() >= 2 && seg.starts_with('0') {
                (8u64, &seg[1..])
            } else {
                (10u64, seg)
            };
        let mut val = 0u64;
        for b in digits.bytes() {
            let d = match b {
                b'0'..=b'9' => (b - b'0') as u64,
                b'a'..=b'f' if base == 16 => (b - b'a' + 10) as u64,
                b'A'..=b'F' if base == 16 => (b - b'A' + 10) as u64,
                _ => return false,
            };
            if d >= base {
                return false;
            }
            val = val * base + d;
            if val > u32::MAX as u64 {
                return false;
            }
        }
        parts[count] = val as u32;
        count += 1;
    }
    match count {
        1 => (parts[0] & 0xFF00_0000) == 0x7F00_0000,
        2 => parts[0] == 127 && parts[1] <= 0x00FF_FFFF,
        3 => parts[0] == 127 && parts[1] <= 0xFF && parts[2] <= 0xFFFF,
        4 => parts[0] == 127 && parts[1] <= 0xFF && parts[2] <= 0xFF && parts[3] <= 0xFF,
        _ => false,
    }
}

/// Returns `true` for all loopback forms (`localhost`, `localhost.`, `127.0.0.0/8`,
/// short/octal/hex/decimal `inet_aton` IPv4 loopback, `::1`, and `::ffff:127.0.0.0/104`).
pub fn is_loopback_host_extended(host: &str) -> bool {
    let mut h = bare_host(host.trim()).to_ascii_lowercase();
    if h == "localhost" || h == "localhost." {
        return true;
    }
    if h.ends_with('.') {
        h.pop();
    }
    if let Ok(ip6) = h.parse::<Ipv6Addr>() {
        return ip6.is_loopback() || ip6.to_ipv4_mapped().is_some_and(|v4| v4.octets()[0] == 127);
    }
    if let Ok(ip4) = h.parse::<Ipv4Addr>() {
        return ip4.octets()[0] == 127;
    }
    is_short_ipv4_loopback(&h)
}

fn match_ipv4_cidr(host: &str, entry: &str) -> bool {
    let Some((net_s, prefix_s)) = entry.split_once('/') else {
        return false;
    };
    if prefix_s.is_empty() || prefix_s.len() > 2 || !prefix_s.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let (Ok(ip), Ok(net), Ok(prefix)) = (
        host.parse::<Ipv4Addr>(),
        net_s.parse::<Ipv4Addr>(),
        prefix_s.parse::<u8>(),
    ) else {
        return false;
    };
    if prefix > 32 {
        return false;
    }
    if prefix == 0 {
        return true;
    }
    let mask = u32::MAX << (32 - prefix);
    (u32::from(ip) & mask) == (u32::from(net) & mask)
}

fn match_ipv6_cidr(host: &str, entry: &str) -> bool {
    let Some((net_s, prefix_s)) = entry.split_once('/') else {
        return false;
    };
    if prefix_s.is_empty() || prefix_s.len() > 3 || !prefix_s.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let (Ok(ip), Ok(net), Ok(prefix)) = (
        bare_host(host).parse::<Ipv6Addr>(),
        bare_host(net_s).parse::<Ipv6Addr>(),
        prefix_s.parse::<u8>(),
    ) else {
        return false;
    };
    if prefix > 128 {
        return false;
    }
    if prefix == 0 {
        return true;
    }
    let mask = u128::MAX << (128 - prefix);
    (u128::from(ip) & mask) == (u128::from(net) & mask)
}

fn split_host_optional_port(input: &str) -> Option<(&str, Option<u16>)> {
    if input.is_empty() {
        return None;
    }
    if input.starts_with('[') {
        let close = input.find(']')?;
        let h = &input[1..close];
        let rest = &input[close + 1..];
        if rest.is_empty() {
            return Some((h, None));
        }
        let p = parse_port_strict(rest.strip_prefix(':')?)?;
        return Some((h, Some(p)));
    }
    if let Some((h, p_str)) = input.split_once(':') {
        if !p_str.contains(':') {
            let p = parse_port_strict(p_str)?;
            return Some((h, Some(p)));
        }
    }
    Some((input, None))
}

/// Checks unconditional loopback bypass and `NO_PROXY` rules (exact host, `.domain`,
/// `*.domain`, `*`, IPv4/IPv6 CIDR, and `:port`). Pass `port = 0` when unknown.
pub fn proxy_bypass(host: &str, port: u16, no_proxy: &str) -> bool {
    let trimmed = host.trim();
    let (target_host, inline_port) =
        split_host_optional_port(trimmed).unwrap_or((bare_host(trimmed), None));
    let target_port = if port != 0 {
        port
    } else {
        inline_port.unwrap_or(0)
    };

    if is_loopback_host_extended(target_host) {
        return true;
    }

    let h = bare_host(target_host).to_ascii_lowercase();
    let h6 = h.parse::<Ipv6Addr>().ok();

    for raw_entry in no_proxy.split(',') {
        let entry = raw_entry.trim().to_ascii_lowercase();
        if entry.is_empty() {
            continue;
        }
        if entry == "*" {
            return true;
        }
        if entry.contains('/') {
            if match_ipv4_cidr(&h, &entry) || match_ipv6_cidr(&h, &entry) {
                return true;
            }
            continue;
        }
        let Some((e_host, e_port)) = split_host_optional_port(&entry) else {
            continue;
        };
        if let Some(ep) = e_port {
            if target_port == 0 || target_port != ep {
                continue;
            }
        }
        if let Some(ip6) = h6 {
            if let Ok(e6) = bare_host(e_host).parse::<Ipv6Addr>() {
                if ip6 == e6 {
                    return true;
                }
            }
        }
        let mut d = bare_host(e_host);
        if let Some(rest) = d.strip_prefix("*.") {
            d = &d[1..];
            let _ = rest;
        }
        if h == d
            || (d.len() > 1 && d.starts_with('.') && h.len() > d.len() && h.ends_with(d))
            || (!d.is_empty()
                && !d.starts_with('.')
                && h.len() > d.len() + 1
                && h.ends_with(&format!(".{d}")))
        {
            return true;
        }
    }
    false
}

fn split_winhttp_tokens(list: &str) -> Vec<&str> {
    list.split(|c: char| c == ';' || c.is_ascii_whitespace())
        .filter(|s| !s.is_empty())
        .collect()
}

fn normalize_proxy_scheme(s: &str) -> String {
    match s.to_ascii_lowercase().as_str() {
        "wss" => "https".to_owned(),
        "ws" => "http".to_owned(),
        other => other.to_owned(),
    }
}

/// Parses a WinHTTP proxy list (`"http=p1:8080;https=p2:8443"` or `"p1:8080"`) and bypass list.
pub fn parse_winhttp_proxy_list(
    list: &str,
    bypass: &str,
    target_scheme: &str,
    target_host: &str,
    origin: ProxyOrigin,
) -> Result<Vec<ProxyRoute>> {
    if list.trim().is_empty() {
        return Ok(vec![ProxyRoute::Direct]);
    }

    let host_l = target_host.to_ascii_lowercase();
    if !bypass.is_empty() {
        for raw_entry in split_winhttp_tokens(bypass) {
            let entry = raw_entry.to_ascii_lowercase();
            if entry == "<local>" && !host_l.contains('.') && !host_l.contains(':') {
                return Ok(vec![ProxyRoute::Direct]);
            }
            if !entry.is_empty() && entry != "<local>" && proxy_bypass(&host_l, 0, &entry) {
                return Ok(vec![ProxyRoute::Direct]);
            }
        }
    }

    let want = normalize_proxy_scheme(target_scheme);
    let mut exact_routes = Vec::new();
    let mut generic_routes = Vec::new();
    let mut saw_scheme_specific = false;
    let mut saw_unsupported_only = false;

    for token in split_winhttp_tokens(list) {
        let (item_scheme, item) = if let Some((s, rest)) = token.split_once('=') {
            saw_scheme_specific = true;
            let s_low = s.to_ascii_lowercase();
            let rest_t = rest.trim();
            if s_low.is_empty() || rest_t.is_empty() {
                return Err(LinkError::new(
                    ErrorCode::ProxyInvalid,
                    "malformed WinHTTP proxy entry",
                ));
            }
            if s_low != want {
                if matches!(s_low.as_str(), "socks" | "socks4" | "socks5") {
                    saw_unsupported_only = true;
                }
                continue;
            }
            (Some(s_low), rest_t)
        } else {
            (None, token)
        };

        let mut parsed = parse_proxy_url(item)?;
        parsed.endpoint.origin = origin;
        if item_scheme.is_some() {
            exact_routes.push(ProxyRoute::Via(parsed.endpoint));
        } else {
            generic_routes.push(ProxyRoute::Via(parsed.endpoint));
        }
    }

    if !exact_routes.is_empty() {
        return Ok(exact_routes);
    }
    if !generic_routes.is_empty() {
        return Ok(generic_routes);
    }
    if saw_unsupported_only {
        return Err(LinkError::new(
            ErrorCode::ProxyInvalid,
            "unsupported WinHTTP SOCKS proxy configuration",
        ));
    }
    if saw_scheme_specific {
        return Ok(vec![ProxyRoute::Direct]);
    }
    Err(LinkError::new(
        ErrorCode::ProxyInvalid,
        "WinHTTP proxy list yielded no valid entries",
    ))
}

/// Normalizes macOS short IPv4 CIDR exception entries (e.g. `"169.254/16"` → `"169.254.0.0/16"`).
pub fn normalize_macos_exception(entry: &str) -> String {
    let Some((net, prefix)) = entry.split_once('/') else {
        return entry.to_owned();
    };
    if net.contains(':') {
        return entry.to_owned();
    }
    let mut dots = net.chars().filter(|&c| c == '.').count();
    if dots >= 3 {
        return entry.to_owned();
    }
    let mut out = net.to_owned();
    while dots < 3 {
        out.push_str(".0");
        dots += 1;
    }
    out.push('/');
    out.push_str(prefix);
    out
}

/// Queries the OS system proxy configuration for `url` (`https://` or `http://`).
pub fn resolve_os_system_proxy(url: &str) -> Result<ProxyResolution> {
    #[cfg(windows)]
    {
        windows::resolve_windows_system_proxy(url)
    }
    #[cfg(target_os = "macos")]
    {
        macos::resolve_macos_system_proxy(url)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        unix::resolve_unix_system_proxy(url)
    }
}

/// Returns a platform SSPI authenticator factory wrapped in [`make_origin_guarded_sspi_auth`],
/// or `None` on non-Windows platforms.
pub fn make_os_sspi_proxy_auth_factory() -> Option<ProxyAuthFactory> {
    #[cfg(windows)]
    {
        Some(Arc::new(|_ep| Some(windows::make_win32_sspi_proxy_auth())))
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Returns the detected Windows service account name (e.g. `"LocalSystem"`), or `None`.
pub fn detect_windows_service_account() -> Option<String> {
    #[cfg(windows)]
    {
        windows::detect_windows_service_account()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_short_cidr_normalization() {
        assert_eq!(normalize_macos_exception("169.254/16"), "169.254.0.0/16");
        assert_eq!(normalize_macos_exception("10/8"), "10.0.0.0/8");
        assert_eq!(normalize_macos_exception("192.168.1/24"), "192.168.1.0/24");
        assert_eq!(normalize_macos_exception("10.0.0.0/8"), "10.0.0.0/8");
        assert_eq!(normalize_macos_exception("2001:db8::/32"), "2001:db8::/32");
        assert_eq!(normalize_macos_exception("*.local"), "*.local");
    }

    #[test]
    fn winhttp_local_bypass_does_not_match_ipv6_literal() {
        let routes = parse_winhttp_proxy_list(
            "p1.corp:8080",
            "<local>",
            "https",
            "[2001:db8::1]",
            ProxyOrigin::Configured,
        )
        .unwrap();
        assert_eq!(
            routes,
            vec![ProxyRoute::Via(ProxyEndpoint {
                host: "p1.corp".to_owned(),
                port: 8080,
                origin: ProxyOrigin::Configured,
            })]
        );
    }

    #[test]
    fn endpoint_display_brackets_bare_ipv6() {
        let ep = ProxyEndpoint {
            host: "2001:db8::1".to_owned(),
            port: 8080,
            origin: ProxyOrigin::Configured,
        };
        assert_eq!(ep.to_string(), "[2001:db8::1]:8080");
        let ep2 = ProxyEndpoint {
            host: "[2001:db8::1]".to_owned(),
            port: 8080,
            origin: ProxyOrigin::Configured,
        };
        assert_eq!(ep2.to_string(), "[2001:db8::1]:8080");
    }
}
