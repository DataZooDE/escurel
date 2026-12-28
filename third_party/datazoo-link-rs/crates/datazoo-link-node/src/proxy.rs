use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use datazoo_link_core::{parse_url, ErrorCode, LinkError, Result};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use zeroize::Zeroizing;

pub use datazoo_link_os_proxy::{
    detect_windows_service_account, is_loopback_host_extended, make_origin_guarded_sspi_auth,
    make_os_sspi_proxy_auth_factory, normalize_macos_exception, parse_proxy_url,
    parse_winhttp_proxy_list, proxy_bypass, proxy_source_id, proxy_source_label,
    resolve_os_system_proxy, ParsedProxy, ProxyAuthFactory, ProxyAuthenticator, ProxyEndpoint,
    ProxyMode, ProxyOrigin, ProxyResolution, ProxyRoute, ProxySource, ProxyWarningCode,
};

/// Lazy secret loader (e.g. OS keychain / SecretStore) invoked only on HTTP `407 Basic`
/// challenges from a non-`Discovered` proxy.
pub type PasswordProvider = Arc<dyn Fn() -> Option<Zeroizing<String>> + Send + Sync>;

/// Canonical proxy & additive CA configuration matching C++ `ProxyConfig`.
#[derive(Clone, Default)]
pub struct ProxyConfig {
    pub mode: ProxyMode,
    /// Required when `mode == Manual`; `host:port` or `http://host[:port]` (NO userinfo!).
    pub manual_url: Option<String>,
    /// Comma-separated bypass rules (host, `.domain`, `*.domain`, IPv4/IPv6 CIDR, `host:port`).
    pub no_proxy: Option<String>,
    /// Optional Basic auth username for `Manual` mode.
    pub username: Option<String>,
    /// Lazy secret loader invoked only after a `407 Basic` challenge on a non-`Discovered` proxy.
    pub password_provider: Option<PasswordProvider>,
    /// Optional custom PEM root CA bundle APPENDED to OS system roots (never replaces OS roots).
    pub ca_bundle_path: Option<PathBuf>,
}

impl fmt::Debug for ProxyConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let manual_endpoint = self
            .manual_url
            .as_deref()
            .and_then(|s| parse_proxy_url(s).ok())
            .map(|p| p.endpoint.display_addr());
        f.debug_struct("ProxyConfig")
            .field("mode", &self.mode)
            .field("manual_endpoint", &manual_endpoint)
            .field(
                "has_no_proxy",
                &self.no_proxy.as_deref().is_some_and(|s| !s.is_empty()),
            )
            .field(
                "has_username",
                &self.username.as_deref().is_some_and(|s| !s.is_empty()),
            )
            .field("has_password_provider", &self.password_provider.is_some())
            .field("ca_bundle_path", &self.ca_bundle_path)
            .finish()
    }
}

/// Resolves ordered proxy routes and provenance metadata for an `https://` or `wss://` URL.
pub trait ProxyResolver: Send + Sync {
    fn resolve_detailed(&self, url: &str) -> Result<ProxyResolution>;

    fn resolve(&self, url: &str) -> Result<Vec<ProxyRoute>> {
        Ok(self.resolve_detailed(url)?.routes)
    }

    fn source_name(&self) -> &'static str;
}

/// Single-decision resolution + scoped authenticators passed to `open_proxy_tunnel`.
#[derive(Clone)]
pub struct ProxyDecision {
    pub routes: Vec<ProxyRoute>,
    pub source: &'static str,
    pub source_enum: ProxySource,
    pub origin: Option<ProxyOrigin>,
    pub bypass_matched: bool,
    pub sspi_allowed: bool,
    pub warning_code: ProxyWarningCode,
    pub warning: Option<String>,
    pub authenticators: Vec<ProxyAuthFactory>,
}

impl fmt::Debug for ProxyDecision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProxyDecision")
            .field("routes", &self.routes)
            .field("source", &self.source)
            .field("source_enum", &self.source_enum)
            .field("origin", &self.origin)
            .field("bypass_matched", &self.bypass_matched)
            .field("sspi_allowed", &self.sspi_allowed)
            .field("warning_code", &self.warning_code)
            .field("warning", &self.warning)
            .field("authenticator_count", &self.authenticators.len())
            .finish()
    }
}

impl ProxyDecision {
    pub fn to_resolution(&self) -> ProxyResolution {
        ProxyResolution {
            routes: self.routes.clone(),
            source: self.source_enum,
            source_label: self.source,
            origin: self.origin,
            bypass_matched: self.bypass_matched,
            sspi_allowed: self.sspi_allowed,
            warning_code: self.warning_code,
            warning: self.warning.clone(),
        }
    }
}

fn env_var_zeroizing(primary: &str, secondary: &str) -> Option<Zeroizing<String>> {
    if let Ok(v) = std::env::var(primary) {
        if !v.trim().is_empty() {
            return Some(Zeroizing::new(v));
        }
    }
    if let Ok(v) = std::env::var(secondary) {
        if !v.trim().is_empty() {
            return Some(Zeroizing::new(v));
        }
    }
    None
}

fn env_no_proxy() -> String {
    env_var_zeroizing("NO_PROXY", "no_proxy")
        .map(|z| z.to_string())
        .unwrap_or_default()
}

fn read_env_https_proxy() -> Result<Option<ParsedProxy>> {
    let Some(raw) = env_var_zeroizing("HTTPS_PROXY", "https_proxy") else {
        return Ok(None);
    };
    let parsed = parse_proxy_url(&raw)
        .map_err(|e| LinkError::new(e.code, format!("HTTPS_PROXY: {}", e.message)))?;
    Ok(Some(parsed))
}

fn normalize_http_scheme_url(url: &str, scheme: &str) -> String {
    if scheme == "wss" {
        format!("https{}", &url[3..])
    } else if scheme == "ws" {
        format!("http{}", &url[2..])
    } else {
        url.to_owned()
    }
}

const fn is_windows_platform() -> bool {
    cfg!(windows)
}

fn scheme_of(challenge: &str) -> &str {
    match challenge.find([' ', '\t']) {
        Some(idx) => challenge[..idx].trim(),
        None => challenge.trim(),
    }
}

struct LazyBasicProxyAuth {
    user: Zeroizing<String>,
    provider: PasswordProvider,
    declined: String,
    sent: bool,
}

impl ProxyAuthenticator for LazyBasicProxyAuth {
    fn respond(
        &mut self,
        proxy: &ProxyEndpoint,
        challenges: &[String],
    ) -> Option<Zeroizing<String>> {
        if self.sent || proxy.origin == ProxyOrigin::Discovered {
            return None;
        }
        for c in challenges {
            if scheme_of(c).eq_ignore_ascii_case("Basic") {
                self.sent = true;
                let Some(pw) = (self.provider)() else {
                    self.declined = "no proxy password available".to_owned();
                    return None;
                };
                let plain = Zeroizing::new(format!("{}:{}", *self.user, *pw));
                let encoded = Zeroizing::new(B64.encode(plain.as_bytes()));
                return Some(Zeroizing::new(format!("Basic {}", *encoded)));
            }
        }
        None
    }

    fn scheme(&self) -> &str {
        if self.sent {
            "Basic"
        } else {
            ""
        }
    }

    fn declined_reason(&self) -> &str {
        &self.declined
    }
}

struct BasicProxyAuth {
    user: Zeroizing<String>,
    password: Zeroizing<String>,
    sent: bool,
}

impl ProxyAuthenticator for BasicProxyAuth {
    fn respond(
        &mut self,
        _proxy: &ProxyEndpoint,
        challenges: &[String],
    ) -> Option<Zeroizing<String>> {
        if self.sent {
            return None;
        }
        for c in challenges {
            if scheme_of(c).eq_ignore_ascii_case("Basic") {
                self.sent = true;
                let plain = Zeroizing::new(format!("{}:{}", *self.user, *self.password));
                let encoded = Zeroizing::new(B64.encode(plain.as_bytes()));
                return Some(Zeroizing::new(format!("Basic {}", *encoded)));
            }
        }
        None
    }

    fn scheme(&self) -> &str {
        if self.sent {
            "Basic"
        } else {
            ""
        }
    }
}

struct EnvScopedCreds {
    user: Zeroizing<String>,
    password: Zeroizing<String>,
}

struct EnvScopedBasicProxyAuth {
    expected: ProxyEndpoint,
    creds: Arc<EnvScopedCreds>,
    sent: bool,
}

impl ProxyAuthenticator for EnvScopedBasicProxyAuth {
    fn respond(
        &mut self,
        proxy: &ProxyEndpoint,
        challenges: &[String],
    ) -> Option<Zeroizing<String>> {
        if self.sent {
            return None;
        }
        if proxy.origin != ProxyOrigin::Configured
            || proxy.host != self.expected.host
            || proxy.port != self.expected.port
        {
            return None;
        }
        for c in challenges {
            if scheme_of(c).eq_ignore_ascii_case("Basic") {
                self.sent = true;
                let plain =
                    Zeroizing::new(format!("{}:{}", *self.creds.user, *self.creds.password));
                let encoded = Zeroizing::new(B64.encode(plain.as_bytes()));
                return Some(Zeroizing::new(format!("Basic {}", *encoded)));
            }
        }
        None
    }

    fn scheme(&self) -> &str {
        if self.sent {
            "Basic"
        } else {
            ""
        }
    }
}

struct ConfiguredProxyResolver {
    mode: ProxyMode,
    manual_url: Option<String>,
    no_proxy: Option<String>,
}

impl ProxyResolver for ConfiguredProxyResolver {
    fn resolve_detailed(&self, url: &str) -> Result<ProxyResolution> {
        let u = parse_url(url)?;
        let target_port = u.port_u16()?;

        // 1. Loopback -> ALWAYS DIRECT (unconditional).
        if is_loopback_host_extended(&u.host) {
            return Ok(ProxyResolution::direct(
                ProxySource::LoopbackBypass,
                true,
                ProxyWarningCode::None,
                None,
            ));
        }

        // 2. Explicit ProxyConfig.mode.
        match self.mode {
            ProxyMode::Direct => {
                return Ok(ProxyResolution::direct(
                    ProxySource::ExplicitDirect,
                    false,
                    ProxyWarningCode::None,
                    None,
                ));
            }
            ProxyMode::Manual => {
                let bypass = match self.no_proxy.as_deref() {
                    Some(np) if !np.is_empty() => np.to_owned(),
                    _ => env_no_proxy(),
                };
                if !bypass.is_empty() && proxy_bypass(&u.host, target_port, &bypass) {
                    return Ok(ProxyResolution::direct(
                        ProxySource::EnvNoProxyBypass,
                        true,
                        ProxyWarningCode::None,
                        None,
                    ));
                }
                let raw_manual = self
                    .manual_url
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        LinkError::new(
                            ErrorCode::ProxyInvalid,
                            "manual proxy mode requires manual_url",
                        )
                    })?;
                let parsed = parse_proxy_url(raw_manual)?;
                if !parsed.user.is_empty() || !parsed.password.is_empty() {
                    return Err(LinkError::new(
                        ErrorCode::ProxyInvalid,
                        "manual proxy URL must not contain embedded credentials; configure username and password_provider instead",
                    ));
                }
                let mut ep = parsed.endpoint;
                ep.origin = ProxyOrigin::Configured;
                return Ok(ProxyResolution {
                    routes: vec![ProxyRoute::Via(ep)],
                    source: ProxySource::ExplicitManual,
                    source_label: proxy_source_label(ProxySource::ExplicitManual),
                    origin: Some(ProxyOrigin::Configured),
                    bypass_matched: false,
                    sspi_allowed: is_windows_platform(),
                    warning_code: ProxyWarningCode::None,
                    warning: None,
                });
            }
            ProxyMode::Automatic => {}
        }

        // 3. Environment variables (NO_PROXY checked BEFORE OS system proxy).
        let env_np = env_no_proxy();
        let cfg_np_hit = self
            .no_proxy
            .as_deref()
            .is_some_and(|np| !np.is_empty() && proxy_bypass(&u.host, target_port, np));
        let env_np_hit = !env_np.is_empty() && proxy_bypass(&u.host, target_port, &env_np);
        if cfg_np_hit || env_np_hit {
            return Ok(ProxyResolution::direct(
                ProxySource::EnvNoProxyBypass,
                true,
                ProxyWarningCode::None,
                None,
            ));
        }

        if let Some(parsed) = read_env_https_proxy()? {
            let mut ep = parsed.endpoint;
            ep.origin = ProxyOrigin::Configured;
            return Ok(ProxyResolution {
                routes: vec![ProxyRoute::Via(ep)],
                source: ProxySource::EnvHttpsProxy,
                source_label: proxy_source_label(ProxySource::EnvHttpsProxy),
                origin: Some(ProxyOrigin::Configured),
                bypass_matched: false,
                sspi_allowed: is_windows_platform(),
                warning_code: ProxyWarningCode::None,
                warning: None,
            });
        }

        // 4. OS system proxy (Windows WinHTTP / macOS SystemConfiguration+PAC / Linux direct).
        let norm_url = normalize_http_scheme_url(url, &u.scheme);
        resolve_os_system_proxy(&norm_url)
    }

    fn source_name(&self) -> &'static str {
        match self.mode {
            ProxyMode::Direct => "direct",
            ProxyMode::Manual => "manual",
            ProxyMode::Automatic => "automatic",
        }
    }
}

/// Primary factory: creates a [`ProxyResolver`] enforcing the canonical 5-step precedence.
/// Never retains `password_provider` callbacks.
pub fn make_proxy_resolver(cfg: &ProxyConfig) -> Arc<dyn ProxyResolver> {
    Arc::new(ConfiguredProxyResolver {
        mode: cfg.mode,
        manual_url: cfg.manual_url.clone(),
        no_proxy: cfg.no_proxy.clone(),
    })
}

/// Primary factory: creates proxy authenticator factories for `cfg`.
///
/// In `Automatic` mode, `HTTPS_PROXY` embedded `user:pass` credentials are NOT captured here;
/// instead they are attached strictly per decision inside [`decide_proxy`] when the resolved
/// source is `ProxySource::EnvHttpsProxy`.
pub fn make_proxy_auths(cfg: &ProxyConfig) -> Vec<ProxyAuthFactory> {
    let mut out = Vec::new();
    if cfg.mode == ProxyMode::Direct {
        return out;
    }
    if let Some(sspi) = make_os_sspi_proxy_auth_factory() {
        out.push(sspi);
    }
    if cfg.mode == ProxyMode::Manual {
        if let (Some(user), Some(provider)) = (
            cfg.username.as_deref().filter(|s| !s.is_empty()),
            cfg.password_provider.as_ref(),
        ) {
            let user_z = Zeroizing::new(user.to_owned());
            let prov = provider.clone();
            out.push(Arc::new(move |ep: &ProxyEndpoint| {
                if ep.origin == ProxyOrigin::Discovered {
                    return None;
                }
                Some(Box::new(LazyBasicProxyAuth {
                    user: user_z.clone(),
                    provider: prov.clone(),
                    declined: String::new(),
                    sent: false,
                }))
            }));
        }
    }
    out
}

/// Convenience resolver matching `ProxyConfig::default()` (`ProxyMode::Automatic`).
pub fn make_env_proxy_resolver() -> Arc<dyn ProxyResolver> {
    make_proxy_resolver(&ProxyConfig::default())
}

/// Basic proxy authenticator whose credentials are zeroized on drop.
pub fn make_basic_proxy_auth(
    user: String,
    password: Zeroizing<String>,
) -> Box<dyn ProxyAuthenticator> {
    Box::new(BasicProxyAuth {
        user: Zeroizing::new(user),
        password,
        sent: false,
    })
}

/// Resolves a single proxy decision for `url`, checking unconditional loopback bypass first,
/// then delegating to `resolver` (or default `Automatic`), and attaching per-decision
/// `HTTPS_PROXY` embedded Basic credentials strictly when `source == EnvHttpsProxy`.
pub fn decide_proxy(
    url: &str,
    resolver: Option<&dyn ProxyResolver>,
    extra_auths: &[ProxyAuthFactory],
) -> Result<ProxyDecision> {
    let u = parse_url(url)?;
    // Unconditional loopback bypass BEFORE invoking any resolver.
    if is_loopback_host_extended(&u.host) {
        let res = ProxyResolution::direct(
            ProxySource::LoopbackBypass,
            true,
            ProxyWarningCode::None,
            None,
        );
        return Ok(ProxyDecision {
            routes: res.routes,
            source: res.source_label,
            source_enum: res.source,
            origin: None,
            bypass_matched: true,
            sspi_allowed: false,
            warning_code: ProxyWarningCode::None,
            warning: None,
            authenticators: Vec::new(),
        });
    }

    let norm_url = normalize_http_scheme_url(url, &u.scheme);
    let res = match resolver {
        Some(r) => r.resolve_detailed(&norm_url)?,
        None => {
            let def = make_env_proxy_resolver();
            def.resolve_detailed(&norm_url)?
        }
    };

    let mut authenticators = extra_auths.to_vec();
    if res.source == ProxySource::EnvHttpsProxy {
        if let Ok(Some(parsed)) = read_env_https_proxy() {
            if !parsed.user.is_empty() || !parsed.password.is_empty() {
                let mut expected = parsed.endpoint;
                expected.origin = ProxyOrigin::Configured;
                let creds = Arc::new(EnvScopedCreds {
                    user: parsed.user,
                    password: parsed.password,
                });
                authenticators.push(Arc::new(move |ep: &ProxyEndpoint| {
                    if ep.origin != ProxyOrigin::Configured
                        || ep.host != expected.host
                        || ep.port != expected.port
                    {
                        return None;
                    }
                    Some(Box::new(EnvScopedBasicProxyAuth {
                        expected: expected.clone(),
                        creds: creds.clone(),
                        sent: false,
                    }))
                }));
            }
        }
    }

    Ok(ProxyDecision {
        routes: res.routes,
        source: res.source_label,
        source_enum: res.source,
        origin: res.origin,
        bypass_matched: res.bypass_matched,
        sspi_allowed: res.sspi_allowed,
        warning_code: res.warning_code,
        warning: res.warning,
        authenticators,
    })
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

fn is_safe_connect_host(host: &str) -> bool {
    if host.is_empty() {
        return false;
    }
    if host.bytes().any(|b| {
        b <= 0x20
            || b == 0x7f
            || matches!(b, b'\\' | b'/' | b'?' | b'#' | b'@')
            || !(b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b':' | b'[' | b']'))
    }) {
        return false;
    }
    if host.starts_with('[') {
        host.len() >= 3 && host.ends_with(']')
    } else {
        !host.contains(['[', ']'])
    }
}

fn is_safe_header_value(v: &str) -> bool {
    !v.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0)
}

/// Injectable async stream interface for the HTTP `CONNECT` + `407` handshake state machine.
#[async_trait]
pub trait ConnectStream: Send {
    async fn send_all(&mut self, data: &[u8]) -> bool;
    async fn read_some(
        &mut self,
        buf: &mut [u8],
        timeout: Duration,
    ) -> std::result::Result<usize, ()>;
    async fn reconnect(&mut self, timeout: Duration) -> bool;
}

struct TcpConnectStream {
    proxy_addr: String,
    stream: TcpStream,
}

#[async_trait]
impl ConnectStream for TcpConnectStream {
    async fn send_all(&mut self, data: &[u8]) -> bool {
        self.stream.write_all(data).await.is_ok() && self.stream.flush().await.is_ok()
    }

    async fn read_some(
        &mut self,
        buf: &mut [u8],
        timeout: Duration,
    ) -> std::result::Result<usize, ()> {
        match tokio::time::timeout(timeout, self.stream.read(buf)).await {
            Ok(Ok(n)) => Ok(n),
            _ => Err(()),
        }
    }

    async fn reconnect(&mut self, timeout: Duration) -> bool {
        match tokio::time::timeout(timeout, TcpStream::connect(&self.proxy_addr)).await {
            Ok(Ok(s)) => {
                self.stream = s;
                true
            }
            _ => false,
        }
    }
}

struct ProxyResponse {
    status: u16,
    headers: Vec<(String, String)>,
    reusable: bool,
}

impl ProxyResponse {
    fn all(&self, name: &str) -> Vec<String> {
        self.headers
            .iter()
            .filter(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
            .collect()
    }

    fn get(&self, name: &str) -> &str {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
            .unwrap_or("")
    }
}

fn remaining_timeout(deadline: Instant) -> Duration {
    deadline.saturating_duration_since(Instant::now())
}

async fn read_exact_stream<S: ConnectStream + ?Sized>(
    stream: &mut S,
    buf: &mut [u8],
    deadline: Instant,
) -> bool {
    let mut off = 0usize;
    while off < buf.len() {
        let left = remaining_timeout(deadline);
        if left.is_zero() {
            return false;
        }
        match stream.read_some(&mut buf[off..], left).await {
            Ok(0) | Err(()) => return false,
            Ok(n) => off += n,
        }
    }
    true
}

async fn read_line_stream<S: ConnectStream + ?Sized>(
    stream: &mut S,
    budget: &mut usize,
    deadline: Instant,
) -> Option<String> {
    let mut line = Vec::new();
    let mut b = [0u8; 1];
    while *budget > 0 {
        if !read_exact_stream(stream, &mut b, deadline).await {
            return None;
        }
        *budget -= 1;
        if b[0] == b'\n' {
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            return Some(String::from_utf8_lossy(&line).into_owned());
        }
        line.push(b[0]);
    }
    None
}

async fn read_proxy_response<S: ConnectStream + ?Sized>(
    stream: &mut S,
    deadline: Instant,
) -> Option<ProxyResponse> {
    let mut budget = 64 * 1024usize;
    let status_line = read_line_stream(stream, &mut budget, deadline).await?;
    let sb = status_line.as_bytes();
    if sb.len() < 12
        || !sb.starts_with(b"HTTP/1.")
        || !matches!(sb[7], b'0' | b'1')
        || sb[8] != b' '
        || !sb[9].is_ascii_digit()
        || !sb[10].is_ascii_digit()
        || !sb[11].is_ascii_digit()
        || (sb.len() > 12 && sb[12] != b' ')
    {
        return None;
    }
    let http11 = sb[7] == b'1';
    let status =
        u16::from(sb[9] - b'0') * 100 + u16::from(sb[10] - b'0') * 10 + u16::from(sb[11] - b'0');

    let mut headers = Vec::new();
    loop {
        let line = read_line_stream(stream, &mut budget, deadline).await?;
        if line.is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            headers.push((k.trim().to_ascii_lowercase(), v.trim().to_owned()));
        }
    }

    let mut resp = ProxyResponse {
        status,
        headers,
        reusable: false,
    };
    if (200..300).contains(&resp.status) {
        resp.reusable = true;
        return Some(resp);
    }
    let conn = format!(
        "{},{}",
        resp.get("connection"),
        resp.get("proxy-connection")
    )
    .to_ascii_lowercase();
    let keep = if http11 {
        !conn.contains("close")
    } else {
        conn.contains("keep-alive")
    };
    if !resp.all("transfer-encoding").is_empty() {
        resp.reusable = false;
        return Some(resp);
    }
    let cls = resp.all("content-length");
    let known = if cls.len() == 1 && cls[0].len() <= 7 && cls[0].bytes().all(|b| b.is_ascii_digit())
    {
        if let Ok(n) = cls[0].parse::<usize>() {
            if n <= (1 << 20) {
                if n == 0 {
                    true
                } else {
                    let mut body = vec![0u8; n];
                    read_exact_stream(stream, &mut body, deadline).await
                }
            } else {
                false
            }
        } else {
            false
        }
    } else {
        cls.is_empty() && matches!(resp.status, 204 | 304)
    };
    resp.reusable = keep && known;
    Some(resp)
}

fn format_offered_schemes(challenges: &[String]) -> String {
    let mut out = String::new();
    for c in challenges {
        let s: String = scheme_of(c).chars().take(32).collect();
        if s.is_empty() || out.contains(&s) {
            continue;
        }
        if !out.is_empty() {
            out.push_str(", ");
        }
        out.push_str(&s);
    }
    if out.is_empty() {
        "no scheme".to_owned()
    } else {
        out
    }
}

/// Executes the HTTP `CONNECT` handshake (up to 8 rounds of `407` auth) over `stream`.
///
/// Enforces the hard WPAD boundary FIRST on HTTP `407`: if `proxy.origin == ProxyOrigin::Discovered`,
/// aborts immediately with [`ErrorCode::ProxyWpadDenied`] before calling ANY authenticator.
pub async fn run_connect_handshake<S: ConnectStream + ?Sized>(
    stream: &mut S,
    proxy: &ProxyEndpoint,
    target_host: &str,
    target_port: u16,
    source: &str,
    auth_factories: &[ProxyAuthFactory],
    timeout: Duration,
) -> Result<()> {
    if !is_safe_connect_host(target_host) || target_port == 0 {
        return Err(LinkError::new(
            ErrorCode::ProxyInvalid,
            "invalid CONNECT target host or port",
        ));
    }
    let target = format_host_port(target_host, target_port);
    let via = format!(" ({proxy} -> {target}, proxy from {source})");
    let deadline = Instant::now() + timeout;

    let mut auths: Vec<Box<dyn ProxyAuthenticator>> = Vec::new();
    if proxy.origin.allows_sspi() {
        for f in auth_factories {
            if let Some(a) = f(proxy) {
                auths.push(a);
            }
        }
    }

    let mut active_idx: Option<usize> = None;
    let mut authz: Option<Zeroizing<String>> = None;

    for _round in 0..8 {
        if let Some(ref hdr) = authz {
            if !is_safe_header_value(hdr) {
                return Err(LinkError::new(
                    ErrorCode::ProxyInvalid,
                    "authenticator returned unsafe header value",
                ));
            }
        }
        let mut req_len = 128 + target.len() * 2;
        if let Some(ref hdr) = authz {
            req_len += "Proxy-Authorization: \r\n".len() + hdr.len();
        }
        let mut req = Zeroizing::new(String::with_capacity(req_len));
        req.push_str("CONNECT ");
        req.push_str(&target);
        req.push_str(" HTTP/1.1\r\nHost: ");
        req.push_str(&target);
        req.push_str("\r\nUser-Agent: epl-link/0.1\r\nProxy-Connection: Keep-Alive\r\n");
        if let Some(ref hdr) = authz {
            req.push_str("Proxy-Authorization: ");
            req.push_str(hdr);
            req.push_str("\r\n");
        }
        req.push_str("\r\n");

        let send_left = remaining_timeout(deadline);
        if send_left.is_zero() {
            return Err(LinkError::new(
                ErrorCode::ProxyTimeout,
                format!("proxy CONNECT timed out{via}"),
            ));
        }
        let sent = match tokio::time::timeout(send_left, stream.send_all(req.as_bytes())).await {
            Ok(ok) => ok,
            Err(_) => {
                return Err(LinkError::new(
                    ErrorCode::ProxyTimeout,
                    format!("proxy CONNECT write timed out{via}"),
                ));
            }
        };
        drop(req);
        let had_authz = authz.take().is_some();
        if !sent {
            return Err(LinkError::new(
                ErrorCode::ProxyConnectFailed,
                format!("proxy closed the connection{via}"),
            ));
        }

        let Some(res) = read_proxy_response(stream, deadline).await else {
            if remaining_timeout(deadline).is_zero() {
                return Err(LinkError::new(
                    ErrorCode::ProxyTimeout,
                    format!("proxy CONNECT timed out{via}"),
                ));
            }
            return Err(LinkError::new(
                ErrorCode::ProxyConnectFailed,
                format!("proxy sent invalid answer to CONNECT{via}"),
            ));
        };

        if (200..300).contains(&res.status) {
            return Ok(());
        }
        if res.status != 407 {
            return Err(LinkError::new(
                ErrorCode::ProxyConnectFailed,
                format!("proxy refused CONNECT {}{via}", res.status),
            ));
        }

        let challenges = res.all("proxy-authenticate");
        // Hard boundary guard: NEVER send ANY credentials to a WPAD-discovered proxy.
        if proxy.origin == ProxyOrigin::Discovered {
            return Err(LinkError::new(
                ErrorCode::ProxyWpadDenied,
                format!(
                    "Your network auto-detected a proxy (WPAD) that asked to sign in. \
                     For your security, automatic sign-in is blocked for auto-detected proxies. \
                     Ask your IT admin for the proxy address and enter it under Manual, or \
                     configure an administrator PAC URL.{via}"
                ),
            ));
        }

        let next: Option<Zeroizing<String>> = if let Some(idx) = active_idx {
            let resp = auths[idx].respond(proxy, &challenges);
            if resp.is_none() {
                return Err(LinkError::new(
                    ErrorCode::ProxyAuthRefused,
                    format!(
                        "proxy refused {} credentials (offers {}){via}",
                        auths[idx].scheme(),
                        format_offered_schemes(&challenges)
                    ),
                ));
            }
            resp
        } else {
            let mut chosen = None;
            let mut any_wpad_denied = false;
            let mut declined = String::new();
            for (i, a) in auths.iter_mut().enumerate() {
                if let Some(hdr) = a.respond(proxy, &challenges) {
                    active_idx = Some(i);
                    chosen = Some(hdr);
                    break;
                }
                if a.wpad_denied() {
                    any_wpad_denied = true;
                }
                let reason = a.declined_reason();
                if !reason.is_empty() {
                    if !declined.is_empty() {
                        declined.push_str("; ");
                    }
                    declined.push_str(reason);
                }
            }
            if chosen.is_none() {
                let code = if any_wpad_denied {
                    ErrorCode::ProxyWpadDenied
                } else {
                    ErrorCode::ProxyAuthRefused
                };
                let detail = if declined.is_empty() {
                    "no credentials are configured"
                } else {
                    &declined
                };
                return Err(LinkError::new(
                    code,
                    format!(
                        "proxy requires authentication (offers {}), and {detail}{via}",
                        format_offered_schemes(&challenges)
                    ),
                ));
            }
            chosen
        };

        if !res.reusable {
            if had_authz {
                let scheme = active_idx.map(|i| auths[i].scheme()).unwrap_or("proxy");
                return Err(LinkError::new(
                    ErrorCode::ProxyAuthRefused,
                    format!("proxy closed connection during {scheme} authentication{via}"),
                ));
            }
            let left = remaining_timeout(deadline);
            if left.is_zero() || !stream.reconnect(left).await {
                return Err(LinkError::new(
                    ErrorCode::ProxyConnectFailed,
                    format!("cannot reconnect to proxy{via}"),
                ));
            }
        }
        authz = next;
    }

    Err(LinkError::new(
        ErrorCode::ProxyAuthRefused,
        format!("proxy authentication did not complete{via}"),
    ))
}

async fn tcp_connect_bounded(
    addr: &str,
    timeout: Duration,
) -> std::result::Result<TcpStream, String> {
    match tokio::time::timeout(timeout, TcpStream::connect(addr)).await {
        Ok(Ok(s)) => Ok(s),
        Ok(Err(e)) => Err(e.to_string()),
        Err(_) => Err("timed out".to_owned()),
    }
}

/// Opens a direct TCP connection or authenticated HTTP `CONNECT` tunnel along `decision.routes`.
/// Loopback hosts unconditionally bypass all proxy routes.
pub async fn open_proxy_tunnel(
    host: &str,
    port: u16,
    decision: &ProxyDecision,
    timeout: Duration,
) -> Result<TcpStream> {
    if !is_safe_connect_host(host) || port == 0 {
        return Err(LinkError::new(
            ErrorCode::ProxyInvalid,
            "invalid proxy target host or port",
        ));
    }

    // Defensive loopback bypass: never send loopback traffic through any proxy.
    if is_loopback_host_extended(host) {
        let addr = format_host_port(host, port);
        return tcp_connect_bounded(&addr, timeout).await.map_err(|why| {
            LinkError::new(
                ErrorCode::ProxyConnectFailed,
                format!("direct loopback: {why}"),
            )
        });
    }

    let fallback_routes = [ProxyRoute::Direct];
    let routes: &[ProxyRoute] = if decision.routes.is_empty() {
        &fallback_routes
    } else {
        &decision.routes
    };

    let mut errors = String::new();
    for route in routes {
        match route {
            ProxyRoute::Direct => {
                let addr = format_host_port(host, port);
                match tcp_connect_bounded(&addr, timeout).await {
                    Ok(s) => return Ok(s),
                    Err(why) => {
                        if !errors.is_empty() {
                            errors.push_str("; ");
                        }
                        errors.push_str(&format!("direct: {why}"));
                    }
                }
            }
            ProxyRoute::Via(ep) => {
                let proxy_addr = format_host_port(&ep.host, ep.port);
                let tcp = match tcp_connect_bounded(&proxy_addr, timeout).await {
                    Ok(s) => s,
                    Err(why) => {
                        if !errors.is_empty() {
                            errors.push_str("; ");
                        }
                        errors.push_str(&format!("cannot reach proxy {ep} ({why})"));
                        continue;
                    }
                };
                let mut stream = TcpConnectStream {
                    proxy_addr,
                    stream: tcp,
                };
                run_connect_handshake(
                    &mut stream,
                    ep,
                    host,
                    port,
                    decision.source,
                    &decision.authenticators,
                    timeout,
                )
                .await?;
                return Ok(stream.stream);
            }
        }
    }

    Err(LinkError::new(
        ErrorCode::ProxyConnectFailed,
        if errors.is_empty() {
            "no route to host".to_owned()
        } else {
            errors
        },
    ))
}

/// Resolves a single proxy decision on a blocking worker thread so WinHTTP/PAC/WPAD/CFNetwork
/// calls never stall the Tokio async runtime.
pub async fn decide_proxy_async(
    url: String,
    resolver: Option<Arc<dyn ProxyResolver>>,
    extra_auths: Vec<ProxyAuthFactory>,
    timeout: Duration,
) -> Result<ProxyDecision> {
    let join =
        tokio::task::spawn_blocking(move || decide_proxy(&url, resolver.as_deref(), &extra_auths));
    match tokio::time::timeout(timeout, join).await {
        Ok(Ok(res)) => res,
        Ok(Err(_)) => Err(LinkError::new(
            ErrorCode::InternalError,
            "proxy resolution task panicked",
        )),
        Err(_) => Err(LinkError::new(
            ErrorCode::ProxyTimeout,
            "proxy resolution timed out",
        )),
    }
}

/// Convenience helper dialing `target_host:target_port` directly (for loopback or `None`)
/// or using `make_proxy_resolver`/`make_proxy_auths`/`decide_proxy`/`open_proxy_tunnel`.
pub async fn connect_tcp_with_proxy(
    target_host: &str,
    target_port: u16,
    proxy: Option<&ProxyConfig>,
    timeout: Duration,
) -> Result<TcpStream> {
    if !is_safe_connect_host(target_host) || target_port == 0 {
        return Err(LinkError::new(
            ErrorCode::ProxyInvalid,
            "invalid proxy target host or port",
        ));
    }
    if is_loopback_host_extended(target_host) {
        let addr = format_host_port(target_host, target_port);
        return tcp_connect_bounded(&addr, timeout).await.map_err(|why| {
            LinkError::new(
                ErrorCode::HttpTransport,
                format!("TCP connect failed: {why}"),
            )
        });
    }
    let Some(cfg) = proxy else {
        let addr = format_host_port(target_host, target_port);
        return tcp_connect_bounded(&addr, timeout).await.map_err(|why| {
            LinkError::new(
                ErrorCode::HttpTransport,
                format!("TCP connect failed: {why}"),
            )
        });
    };
    let resolver = make_proxy_resolver(cfg);
    let auths = make_proxy_auths(cfg);
    let target_url = format!("https://{}", format_host_port(target_host, target_port));
    let decision = decide_proxy(&target_url, Some(resolver.as_ref()), &auths)?;
    open_proxy_tunnel(target_host, target_port, &decision, timeout).await
}
