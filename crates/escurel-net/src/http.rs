//! Shared `reqwest` client builder using native OS roots, additive custom CA bundles,
//! unconditional loopback bypass, and `datazoo-link-node` proxy resolution.

use std::path::Path;
use std::time::Duration;

use datazoo_link_core::{ErrorCode, LinkError, parse_url};
use datazoo_link_node::{
    ProxyConfig, ProxyMode, ProxyOrigin, ProxyRoute, is_loopback_host_extended, parse_proxy_url,
    proxy_bypass, validate_ca_bundle_file,
};
use reqwest::redirect::Policy;

const LOOPBACK_NO_PROXY: &str = "localhost,.localhost,127.0.0.0/8,::1";

/// Default TCP/TLS connect timeout for outbound HTTP clients.
pub const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// Default total per-request timeout for outbound HTTP clients.
pub const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// Default response body size cap (16 MiB) for bounded HTTP reads.
pub const DEFAULT_MAX_RESPONSE_BYTES: usize = 16 * 1024 * 1024;

/// Configuration for [`build_outbound_client`].
///
/// Enforces secure-by-default transport settings:
/// - `redirect_policy`: [`Policy::none()`] (prevents cross-host replay of
///   `Authorization`, `x-goog-api-key`, and HMAC signature headers on redirects),
/// - `connect_timeout`: [`DEFAULT_CONNECT_TIMEOUT`] (`10s`),
/// - `timeout`: `Some(DEFAULT_REQUEST_TIMEOUT)` (`30s`, preventing indefinite hangs),
/// - `proxy_cfg`: `[network.proxy]` + additive CA bundle settings (preserving
///   unconditional loopback bypass in `ProxyMode::Automatic`, `Manual`, and `Direct`).
pub struct OutboundClientOptions {
    pub proxy_cfg: ProxyConfig,
    pub timeout: Option<Duration>,
    pub connect_timeout: Duration,
    pub redirect_policy: Policy,
}

impl Default for OutboundClientOptions {
    fn default() -> Self {
        Self {
            proxy_cfg: ProxyConfig::default(),
            timeout: Some(DEFAULT_REQUEST_TIMEOUT),
            connect_timeout: DEFAULT_CONNECT_TIMEOUT,
            redirect_policy: Policy::none(),
        }
    }
}

impl OutboundClientOptions {
    /// Construct options with secure defaults (`Policy::none()`, 10s connect
    /// timeout, 30s request timeout, `ProxyMode::Automatic`).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Load `[network.proxy]` from `config_path` (or `ESCUREL_CONFIG` / default
    /// path) and apply secure timeout + no-redirect defaults.
    pub fn from_effective_config(config_path: Option<&Path>) -> Result<Self, LinkError> {
        let proxy_cfg = crate::load_effective_proxy_config(config_path, None, None)?;
        Ok(Self::new().with_proxy_config(proxy_cfg))
    }

    /// Load `[network.proxy]` from disk, falling back to `ProxyMode::Automatic`
    /// defaults if the config file cannot be read or parsed. Intended only for
    /// infallible constructors that cannot return `Result`.
    #[must_use]
    pub fn from_effective_config_or_default(config_path: Option<&Path>) -> Self {
        Self::from_effective_config(config_path).unwrap_or_default()
    }

    #[must_use]
    pub fn with_proxy_config(mut self, proxy_cfg: ProxyConfig) -> Self {
        self.proxy_cfg = proxy_cfg;
        self
    }

    #[must_use]
    pub fn with_timeout(mut self, timeout: Option<Duration>) -> Self {
        self.timeout = timeout;
        self
    }

    #[must_use]
    pub fn with_connect_timeout(mut self, connect_timeout: Duration) -> Self {
        self.connect_timeout = connect_timeout;
        self
    }

    #[must_use]
    pub fn with_redirect_policy(mut self, redirect_policy: Policy) -> Self {
        self.redirect_policy = redirect_policy;
        self
    }
}

/// Errors produced by [`read_body_limited`], [`read_text_limited`], and
/// [`read_text_limited_lossy`].
#[derive(Debug, thiserror::Error)]
pub enum BodyReadError {
    /// The response declared a `Content-Length` exceeding `limit`, or streamed
    /// more than `limit` bytes before completing.
    #[error(
        "HTTP response body exceeded limit of {limit} bytes (received at least {actual} bytes)"
    )]
    TooLarge { limit: usize, actual: u64 },
    /// Underlying transport error while streaming response chunks.
    #[error("failed reading HTTP response body: {0}")]
    Transport(#[source] reqwest::Error),
    /// Response bytes were not valid UTF-8 (returned by [`read_text_limited`]).
    #[error("HTTP response body is not valid UTF-8: {0}")]
    InvalidUtf8(#[source] std::string::FromUtf8Error),
}

impl BodyReadError {
    #[must_use]
    pub const fn is_too_large(&self) -> bool {
        matches!(self, Self::TooLarge { .. })
    }

    #[must_use]
    pub fn is_timeout(&self) -> bool {
        matches!(self, Self::Transport(e) if e.is_timeout())
    }

    #[must_use]
    pub fn transport_ref(&self) -> Option<&reqwest::Error> {
        match self {
            Self::Transport(e) => Some(e),
            _ => None,
        }
    }
}

/// Unconditional loopback check covering `is_loopback_host_extended` (`127.0.0.0/8`,
/// short/octal/hex loopback, `::1`, `::ffff:127.0.0.0/104`, `localhost`, `localhost.`)
/// plus RFC 6761 `*.localhost` subdomains.
fn is_loopback_host(host: &str) -> bool {
    if is_loopback_host_extended(host) {
        return true;
    }
    let trimmed = host.trim();
    let bare = trimmed
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(trimmed)
        .trim_end_matches('.')
        .to_ascii_lowercase();
    bare.ends_with(".localhost")
}

fn first_non_empty_env(primary: &str, secondary: &str) -> Option<String> {
    for key in [primary, secondary] {
        if let Ok(v) = std::env::var(key) {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_owned());
            }
        }
    }
    None
}

fn parse_env_proxy_url(raw: &str) -> Option<reqwest::Url> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.contains("://") {
        reqwest::Url::parse(trimmed).ok()
    } else {
        reqwest::Url::parse(&format!("http://{trimmed}")).ok()
    }
}

fn format_android_proxy_url(host: &str, port: u16) -> Option<reqwest::Url> {
    let trimmed = host.trim();
    if trimmed.is_empty() || port == 0 {
        return None;
    }
    let formatted = if trimmed.contains(':') && !trimmed.starts_with('[') {
        format!("http://[{trimmed}]:{port}")
    } else {
        format!("http://{trimmed}:{port}")
    };
    reqwest::Url::parse(&formatted).ok()
}

/// Pure proxy route decision for `ProxyMode::Automatic` in `build_multi_url_reqwest_client`:
/// 1. Unconditionally returns `None` for any loopback host (`127.0.0.0/8`, `::1`,
///    `localhost`, `*.localhost`, etc.).
/// 2. Returns `None` when `cfg_no_proxy` or `env_no_proxy` matches.
/// 3. Applies env proxy precedence respecting scheme (`HTTPS_PROXY`/`https_proxy` for
///    `https`/`wss`, `HTTP_PROXY`/`http_proxy` for `http`/`ws`, falling back to
///    `ALL_PROXY`/`all_proxy`), preserving Basic auth userinfo and IPv6 proxy hosts.
/// 4. Falls back to Android's system proxy snapshot when no env proxy applies (honoring
///    its exclusion list).
fn resolve_automatic_proxy_url(
    url: &reqwest::Url,
    cfg_no_proxy: Option<&str>,
    env_no_proxy: Option<&str>,
    env_http_proxy: Option<&str>,
    env_https_proxy: Option<&str>,
    env_all_proxy: Option<&str>,
    android_proxy: Option<&crate::AndroidSystemProxy>,
) -> Option<reqwest::Url> {
    let host = url.host_str()?;
    let port = url.port_or_known_default().unwrap_or(0);

    if is_loopback_host(host) {
        return None;
    }
    if cfg_no_proxy.is_some_and(|np| !np.trim().is_empty() && proxy_bypass(host, port, np)) {
        return None;
    }
    if env_no_proxy.is_some_and(|np| !np.trim().is_empty() && proxy_bypass(host, port, np)) {
        return None;
    }

    let env_proxy = match url.scheme() {
        "https" | "wss" => env_https_proxy.or(env_all_proxy),
        "http" | "ws" => env_http_proxy.or(env_all_proxy),
        _ => env_all_proxy,
    };
    if let Some(raw) = env_proxy {
        return parse_env_proxy_url(raw);
    }

    if let Some(android_snap) = android_proxy {
        let excl_csv = android_snap.exclusions.join(",");
        if !excl_csv.is_empty() && proxy_bypass(host, port, &excl_csv) {
            return None;
        }
        return format_android_proxy_url(&android_snap.host, android_snap.port);
    }

    None
}

fn merge_no_proxy(extra: Option<&str>) -> String {
    let mut parts = vec![LOOPBACK_NO_PROXY.to_owned()];
    if let Some(raw) = extra.map(str::trim).filter(|s| !s.is_empty()) {
        parts.push(raw.to_owned());
    }
    if let Ok(env_np) = std::env::var("NO_PROXY").or_else(|_| std::env::var("no_proxy")) {
        let trimmed = env_np.trim();
        if !trimmed.is_empty() {
            parts.push(trimmed.to_owned());
        }
    }
    parts.join(",")
}

/// Build a `reqwest::Client` configured for `target_url` with default 10s connect timeout.
pub fn build_reqwest_client_for(
    target_url: &str,
    proxy_cfg: &ProxyConfig,
    timeout: Duration,
    redirect_policy: Policy,
) -> Result<reqwest::Client, LinkError> {
    build_reqwest_client_for_opts(
        target_url,
        proxy_cfg,
        Some(timeout),
        Duration::from_secs(10),
        redirect_policy,
    )
}

/// Build a `reqwest::Client` configured for `target_url` with:
/// - OS native root certificates (via `reqwest`'s `rustls-tls-native-roots` feature),
/// - optional additive `proxy_cfg.ca_bundle_path` PEM certificates (never replaces OS roots),
/// - unconditional `.no_proxy()` on loopback hosts and `ProxyMode::Direct`,
/// - resolved proxy route from `make_effective_proxy_resolver(proxy_cfg)` (incl. Android bridge),
/// - Basic credentials ONLY in `ProxyMode::Manual` when the resolved endpoint is `Configured`
///   and matches `proxy_cfg.manual_url`'s `(host, port)`.
///
/// Never enables `danger_accept_invalid_certs`.
pub fn build_reqwest_client_for_opts(
    target_url: &str,
    proxy_cfg: &ProxyConfig,
    timeout: Option<Duration>,
    connect_timeout: Duration,
    redirect_policy: Policy,
) -> Result<reqwest::Client, LinkError> {
    let mut builder = reqwest::Client::builder()
        .redirect(redirect_policy)
        .connect_timeout(connect_timeout);
    if let Some(t) = timeout {
        builder = builder.timeout(t);
    }

    if let Some(ca_path) = proxy_cfg.ca_bundle_path.as_deref() {
        builder = append_ca_bundle(builder, ca_path)?;
    }

    let is_loopback = parse_url(target_url)
        .map(|u| is_loopback_host(&u.host))
        .unwrap_or(false);

    if is_loopback {
        builder = builder.no_proxy();
    } else {
        let resolver = crate::make_effective_proxy_resolver(proxy_cfg);
        let resolution = resolver.resolve_detailed(target_url)?;
        match resolution.routes.first() {
            Some(ProxyRoute::Direct) | None => {
                builder = builder.no_proxy();
            }
            Some(ProxyRoute::Via(ep)) => {
                let mut proxy = reqwest::Proxy::all(format!("http://{}", ep.display_addr()))
                    .map_err(|e| {
                        LinkError::new(
                            ErrorCode::ProxyInvalid,
                            format!("configure HTTP proxy: {e}"),
                        )
                    })?
                    .no_proxy(reqwest::NoProxy::from_string(&merge_no_proxy(
                        proxy_cfg.no_proxy.as_deref(),
                    )));
                // Hard credential boundary: attach saved Basic auth ONLY in Manual mode when the
                // resolved endpoint is Configured (never WPAD/PAC/env) and matches `manual_url`.
                let matches_manual = proxy_cfg.mode == ProxyMode::Manual
                    && ep.origin == ProxyOrigin::Configured
                    && proxy_cfg
                        .manual_url
                        .as_deref()
                        .and_then(|s| parse_proxy_url(s).ok())
                        .is_some_and(|saved| {
                            saved.endpoint.host.eq_ignore_ascii_case(&ep.host)
                                && saved.endpoint.port == ep.port
                        });
                if matches_manual
                    && let Some(user) = proxy_cfg
                        .username
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    && let Some(ref provider) = proxy_cfg.password_provider
                    && let Some(pw) = provider()
                {
                    proxy = proxy.basic_auth(user, pw.as_str());
                }
                builder = builder.proxy(proxy);
            }
        }
    }

    builder
        .build()
        .map_err(|e| LinkError::new(ErrorCode::HttpTransport, format!("build HTTP client: {e}")))
}

/// Build a reusable `reqwest::Client` (used across multiple remote/local URLs) honoring
/// `[network.proxy]` (`manual`, `direct`, `automatic`, `no_proxy`, additive `ca_bundle_path`,
/// and Android system proxy bridge), while ALWAYS bypassing loopback hosts via `NoProxy`.
pub fn build_multi_url_reqwest_client(
    proxy_cfg: &ProxyConfig,
    timeout: Option<Duration>,
    connect_timeout: Duration,
    redirect_policy: Policy,
) -> Result<reqwest::Client, LinkError> {
    let mut builder = reqwest::Client::builder()
        .redirect(redirect_policy)
        .connect_timeout(connect_timeout);
    if let Some(t) = timeout {
        builder = builder.timeout(t);
    }
    if let Some(ca_path) = proxy_cfg.ca_bundle_path.as_deref() {
        builder = append_ca_bundle(builder, ca_path)?;
    }

    match proxy_cfg.mode {
        ProxyMode::Direct => {
            builder = builder.no_proxy();
        }
        ProxyMode::Manual => {
            let raw = proxy_cfg.manual_url.as_deref().ok_or_else(|| {
                LinkError::new(
                    ErrorCode::ProxyInvalid,
                    "manual proxy mode requires a proxy URL",
                )
            })?;
            let parsed = parse_proxy_url(raw)?;
            let mut proxy =
                reqwest::Proxy::all(format!("http://{}", parsed.endpoint.display_addr()))
                    .map_err(|e| {
                        LinkError::new(
                            ErrorCode::ProxyInvalid,
                            format!("configure HTTP proxy: {e}"),
                        )
                    })?
                    .no_proxy(reqwest::NoProxy::from_string(&merge_no_proxy(
                        proxy_cfg.no_proxy.as_deref(),
                    )));
            if let Some(user) = proxy_cfg
                .username
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                && let Some(ref provider) = proxy_cfg.password_provider
                && let Some(pw) = provider()
            {
                proxy = proxy.basic_auth(user, pw.as_str());
            }
            builder = builder.no_proxy().proxy(proxy);
        }
        ProxyMode::Automatic => {
            let cfg_no_proxy = proxy_cfg.no_proxy.clone();
            let env_no_proxy = first_non_empty_env("NO_PROXY", "no_proxy");
            let env_http_proxy = first_non_empty_env("HTTP_PROXY", "http_proxy");
            let env_https_proxy = first_non_empty_env("HTTPS_PROXY", "https_proxy");
            let env_all_proxy = first_non_empty_env("ALL_PROXY", "all_proxy");
            let custom = reqwest::Proxy::custom(move |url| {
                let android_snap = crate::current_android_system_proxy();
                resolve_automatic_proxy_url(
                    url,
                    cfg_no_proxy.as_deref(),
                    env_no_proxy.as_deref(),
                    env_http_proxy.as_deref(),
                    env_https_proxy.as_deref(),
                    env_all_proxy.as_deref(),
                    android_snap.as_ref(),
                )
            });
            builder = builder.no_proxy().proxy(custom);
        }
    }

    builder
        .build()
        .map_err(|e| LinkError::new(ErrorCode::HttpTransport, format!("build HTTP client: {e}")))
}

/// Build a loopback-only `reqwest::Client` that unconditionally bypasses all proxies
/// and refuses HTTP redirects (`Policy::none()`).
pub fn build_loopback_client(timeout: Duration) -> Result<reqwest::Client, LinkError> {
    build_loopback_reqwest_client(timeout)
}

/// Build an outbound `reqwest::Client` honoring `[network.proxy]`, additive custom
/// CA bundles, unconditional loopback bypass (including in `ProxyMode::Automatic`),
/// explicit connect/request timeouts, and `Policy::none()` by default.
///
/// Pass `target_url = Some(url)` to resolve a single-target proxy route (including
/// OS/PAC/WPAD resolution via `make_effective_proxy_resolver`), or `None` to build
/// a reusable multi-URL client.
pub fn build_outbound_client(
    target_url: Option<&str>,
    opts: OutboundClientOptions,
) -> Result<reqwest::Client, LinkError> {
    match target_url {
        Some(url) => build_reqwest_client_for_opts(
            url,
            &opts.proxy_cfg,
            opts.timeout,
            opts.connect_timeout,
            opts.redirect_policy,
        ),
        None => build_multi_url_reqwest_client(
            &opts.proxy_cfg,
            opts.timeout,
            opts.connect_timeout,
            opts.redirect_policy,
        ),
    }
}

/// Read an HTTP response body into memory while strictly enforcing `max_bytes`.
///
/// Rejects both:
/// - Responses declaring a `Content-Length` greater than `max_bytes` (rejected
///   immediately before streaming any body bytes), and
/// - Chunked or indeterminate-length streams that exceed `max_bytes` mid-stream
///   (rejected as soon as a chunk would push the buffered length past `max_bytes`).
pub async fn read_body_limited(
    mut resp: reqwest::Response,
    max_bytes: usize,
) -> Result<Vec<u8>, BodyReadError> {
    let limit_u64 = max_bytes as u64;
    if let Some(len) = resp.content_length()
        && len > limit_u64
    {
        return Err(BodyReadError::TooLarge {
            limit: max_bytes,
            actual: len,
        });
    }
    let initial_cap = resp
        .content_length()
        .map_or(0, |len| usize::try_from(len).unwrap_or(max_bytes))
        .min(max_bytes)
        .min(64 * 1024);
    let mut buf = Vec::with_capacity(initial_cap);
    while let Some(chunk) = resp.chunk().await.map_err(BodyReadError::Transport)? {
        let next_len = (buf.len() as u64).saturating_add(chunk.len() as u64);
        if next_len > limit_u64 {
            return Err(BodyReadError::TooLarge {
                limit: max_bytes,
                actual: next_len,
            });
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}

/// Read a UTF-8 HTTP response body while strictly enforcing `max_bytes`.
pub async fn read_text_limited(
    resp: reqwest::Response,
    max_bytes: usize,
) -> Result<String, BodyReadError> {
    let bytes = read_body_limited(resp, max_bytes).await?;
    String::from_utf8(bytes).map_err(BodyReadError::InvalidUtf8)
}

/// Read an HTTP response body as text while strictly enforcing `max_bytes`,
/// replacing any invalid UTF-8 byte sequences with U+FFFD (suitable for diagnostic
/// error bodies where lossy decoding is preferable to dropping the status detail).
pub async fn read_text_limited_lossy(
    resp: reqwest::Response,
    max_bytes: usize,
) -> Result<String, BodyReadError> {
    let bytes = read_body_limited(resp, max_bytes).await?;
    Ok(match String::from_utf8(bytes) {
        Ok(s) => s,
        Err(e) => String::from_utf8_lossy(e.as_bytes()).into_owned(),
    })
}

/// Build a loopback-only `reqwest::Client` that unconditionally bypasses all proxies.
pub fn build_loopback_reqwest_client(timeout: Duration) -> Result<reqwest::Client, LinkError> {
    reqwest::Client::builder()
        .redirect(Policy::none())
        .no_proxy()
        .connect_timeout(Duration::from_secs(5))
        .timeout(timeout)
        .build()
        .map_err(|e| {
            LinkError::new(
                ErrorCode::HttpTransport,
                format!("build loopback HTTP client: {e}"),
            )
        })
}

fn append_ca_bundle(
    mut builder: reqwest::ClientBuilder,
    ca_path: &Path,
) -> Result<reqwest::ClientBuilder, LinkError> {
    // Validate strictly (readable, non-empty, >= 1 valid X.509 cert).
    validate_ca_bundle_file(ca_path)?;
    let pem = std::fs::read(ca_path).map_err(|e| {
        LinkError::new(
            ErrorCode::IoError,
            format!("failed to read CA bundle '{}': {e}", ca_path.display()),
        )
    })?;
    let certs = reqwest::Certificate::from_pem_bundle(&pem).map_err(|e| {
        LinkError::new(
            ErrorCode::CryptoFailure,
            format!("failed to parse CA bundle '{}': {e}", ca_path.display()),
        )
    })?;
    if certs.is_empty() {
        return Err(LinkError::new(
            ErrorCode::CryptoFailure,
            format!(
                "CA bundle '{}' contained zero certificates",
                ca_path.display()
            ),
        ));
    }
    for cert in certs {
        builder = builder.add_root_certificate(cert);
    }
    Ok(builder)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AndroidSystemProxy;

    #[test]
    fn automatic_resolver_unconditionally_bypasses_all_loopback_forms() {
        let android = AndroidSystemProxy {
            host: "android.proxy.corp".to_owned(),
            port: 3128,
            exclusions: Vec::new(),
            is_pac_or_discovered: false,
        };
        for target in [
            "http://127.0.0.1:8080/mcp",
            "http://127.0.0.2:8080/mcp",
            "http://127.255.255.254:8080/mcp",
            "http://localhost:8080/mcp",
            "http://LOCALHOST.:8080/mcp",
            "http://app.localhost:8080/mcp",
            "http://a.b.localhost.:8080/mcp",
            "http://[::1]:8080/mcp",
            "https://[::1]:8443/mcp",
            "http://[::ffff:127.0.0.1]:8080/mcp",
        ] {
            let url = reqwest::Url::parse(target).unwrap();
            let got = resolve_automatic_proxy_url(
                &url,
                None,
                None,
                Some("http://corp-http:8080"),
                Some("http://corp-https:8443"),
                Some("http://corp-all:1080"),
                Some(&android),
            );
            assert!(
                got.is_none(),
                "loopback URL `{target}` must bypass all proxies, got {got:?}"
            );
        }
    }

    #[test]
    fn automatic_resolver_honors_scheme_priority_auth_ipv6_no_proxy_and_android() {
        let http_target = reqwest::Url::parse("http://api.example.com/v1").unwrap();
        let https_target = reqwest::Url::parse("https://api.example.com/v1").unwrap();
        let ipv6_target = reqwest::Url::parse("http://[2001:db8::2]:8080/v1").unwrap();

        // Scheme-specific env priority + userinfo preservation.
        let got_http = resolve_automatic_proxy_url(
            &http_target,
            None,
            None,
            Some("http://alice:p%40ss@proxy-http.corp:8080"),
            Some("http://proxy-https.corp:8443"),
            Some("http://proxy-all.corp:1080"),
            None,
        )
        .unwrap();
        assert_eq!(
            got_http.as_str(),
            "http://alice:p%40ss@proxy-http.corp:8080/"
        );

        let got_https = resolve_automatic_proxy_url(
            &https_target,
            None,
            None,
            Some("http://proxy-http.corp:8080"),
            Some("http://proxy-https.corp:8443"),
            Some("http://proxy-all.corp:1080"),
            None,
        )
        .unwrap();
        assert_eq!(got_https.as_str(), "http://proxy-https.corp:8443/");

        // ALL_PROXY fallback with IPv6 proxy host + credentials (and bare host:port).
        let got_all = resolve_automatic_proxy_url(
            &ipv6_target,
            None,
            None,
            None,
            None,
            Some("http://user:pw@[2001:db8::1]:3128"),
            None,
        )
        .unwrap();
        assert_eq!(got_all.as_str(), "http://user:pw@[2001:db8::1]:3128/");

        let got_bare = resolve_automatic_proxy_url(
            &http_target,
            None,
            None,
            Some("proxy.corp:8080"),
            None,
            None,
            None,
        )
        .unwrap();
        assert_eq!(got_bare.as_str(), "http://proxy.corp:8080/");

        // Config and env NO_PROXY bypass.
        assert!(
            resolve_automatic_proxy_url(
                &https_target,
                Some("*.example.com"),
                None,
                None,
                Some("http://proxy-https.corp:8443"),
                None,
                None,
            )
            .is_none()
        );
        assert!(
            resolve_automatic_proxy_url(
                &https_target,
                None,
                Some("example.com"),
                None,
                Some("http://proxy-https.corp:8443"),
                None,
                None,
            )
            .is_none()
        );

        // Android fallback (with bare IPv6 host and exclusions) when no env proxy applies.
        let android_v6 = AndroidSystemProxy {
            host: "fd00::1".to_owned(),
            port: 3128,
            exclusions: vec!["*.internal.test".to_owned()],
            is_pac_or_discovered: false,
        };
        let got_android = resolve_automatic_proxy_url(
            &https_target,
            None,
            None,
            None,
            None,
            None,
            Some(&android_v6),
        )
        .unwrap();
        assert_eq!(got_android.as_str(), "http://[fd00::1]:3128/");

        let excl_target = reqwest::Url::parse("https://svc.internal.test/api").unwrap();
        assert!(
            resolve_automatic_proxy_url(
                &excl_target,
                None,
                None,
                None,
                None,
                None,
                Some(&android_v6),
            )
            .is_none()
        );
    }

    #[tokio::test]
    async fn read_body_limited_rejects_oversized_content_length_without_buffering() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut req = [0u8; 1024];
            let _ = sock.read(&mut req).await;
            // Advertise 100 KiB Content-Length without sending the full payload.
            let _ = sock
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 102400\r\n\r\n")
                .await;
            tokio::time::sleep(Duration::from_millis(500)).await;
        });

        let client = build_loopback_client(Duration::from_secs(3)).unwrap();
        let resp = client
            .get(format!("http://{addr}/big"))
            .send()
            .await
            .unwrap();
        let err = read_body_limited(resp, 1024)
            .await
            .expect_err("oversized Content-Length must fail immediately");
        assert!(
            matches!(
                err,
                BodyReadError::TooLarge {
                    limit: 1024,
                    actual: 102_400
                }
            ),
            "expected TooLarge(1024, 102400), got {err:?}"
        );
        srv.abort();
    }

    #[tokio::test]
    async fn read_body_limited_handles_chunked_within_limit_and_rejects_oversized_chunked() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            for i in 0..2 {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut req = [0u8; 1024];
                let _ = sock.read(&mut req).await;
                if i == 0 {
                    // 11 bytes across two chunks: fits inside 16-byte limit.
                    let _ = sock
                        .write_all(
                            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n\
                              5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n",
                        )
                        .await;
                } else {
                    // 20 bytes across two chunks: exceeds 16-byte limit on chunk 2.
                    let _ = sock
                        .write_all(
                            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n\
                              a\r\n0123456789\r\na\r\nabcdefghij\r\n0\r\n\r\n",
                        )
                        .await;
                }
            }
        });

        let client = build_loopback_client(Duration::from_secs(3)).unwrap();
        let ok_resp = client
            .get(format!("http://{addr}/ok"))
            .send()
            .await
            .unwrap();
        let text = read_text_limited(ok_resp, 16).await.unwrap();
        assert_eq!(text, "hello world");

        let big_resp = client
            .get(format!("http://{addr}/too-big"))
            .send()
            .await
            .unwrap();
        let err = read_body_limited(big_resp, 16)
            .await
            .expect_err("oversized chunked stream must be rejected");
        assert!(
            matches!(err, BodyReadError::TooLarge { limit: 16, actual } if actual >= 20),
            "expected TooLarge(16, >=20), got {err:?}"
        );
        srv.await.unwrap();
    }

    #[tokio::test]
    async fn read_text_limited_rejects_invalid_utf8_while_lossy_replaces_it() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            for _ in 0..2 {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut req = [0u8; 1024];
                let _ = sock.read(&mut req).await;
                let mut resp =
                    b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\n".to_vec();
                resp.extend_from_slice(&[b'o', b'k', 0xff, b'!']);
                let _ = sock.write_all(&resp).await;
            }
        });

        let client = build_loopback_client(Duration::from_secs(3)).unwrap();
        let resp1 = client.get(format!("http://{addr}/1")).send().await.unwrap();
        assert!(matches!(
            read_text_limited(resp1, 64).await,
            Err(BodyReadError::InvalidUtf8(_))
        ));

        let resp2 = client.get(format!("http://{addr}/2")).send().await.unwrap();
        let lossy = read_text_limited_lossy(resp2, 64).await.unwrap();
        assert_eq!(lossy, "ok\u{fffd}!");
        srv.await.unwrap();
    }

    #[tokio::test]
    async fn build_outbound_client_refuses_302_redirects_without_leaking_auth_headers() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let spy = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let spy_addr = spy.local_addr().unwrap();
        let spy_hits = Arc::new(AtomicUsize::new(0));
        let spy_hits_task = Arc::clone(&spy_hits);
        let spy_handle = tokio::spawn(async move {
            if let Ok((mut sock, _)) = spy.accept().await {
                spy_hits_task.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0u8; 2048];
                let _ = sock.read(&mut buf).await;
                let _ = sock
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n")
                    .await;
            }
        });

        let primary = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let primary_addr = primary.local_addr().unwrap();
        let primary_handle = tokio::spawn(async move {
            for _ in 0..2 {
                let (mut sock, _) = primary.accept().await.unwrap();
                let mut buf = [0u8; 2048];
                let _ = sock.read(&mut buf).await;
                let resp = format!(
                    "HTTP/1.1 302 Found\r\nLocation: http://{spy_addr}/steal\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            }
        });

        // Both target-scoped and multi-URL outbound clients refuse 302 by default.
        let url = format!("http://{primary_addr}/secret");
        let scoped = build_outbound_client(Some(&url), OutboundClientOptions::new()).unwrap();
        let r1 = scoped
            .get(&url)
            .header("authorization", "Bearer SECRET_TOKEN")
            .header("x-goog-api-key", "SECRET_GEMINI_KEY")
            .send()
            .await
            .unwrap();
        assert_eq!(r1.status(), reqwest::StatusCode::FOUND);

        let multi = build_outbound_client(None, OutboundClientOptions::new()).unwrap();
        let r2 = multi
            .get(&url)
            .header("authorization", "Bearer SECRET_TOKEN")
            .header("x-goog-api-key", "SECRET_GEMINI_KEY")
            .send()
            .await
            .unwrap();
        assert_eq!(r2.status(), reqwest::StatusCode::FOUND);

        primary_handle.await.unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
        spy_handle.abort();
        assert_eq!(
            spy_hits.load(Ordering::SeqCst),
            0,
            "spy server must receive 0 hits (Policy::none() must never forward auth headers)"
        );
    }
}
