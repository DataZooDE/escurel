//! Shared `reqwest` client builder using native OS roots, additive custom CA bundles,
//! unconditional loopback bypass, and `datazoo-link-node` proxy resolution.

use std::path::Path;
use std::time::Duration;

use datazoo_link_core::{ErrorCode, LinkError, parse_url};
use datazoo_link_node::{
    ProxyConfig, ProxyMode, ProxyOrigin, ProxyRoute, is_loopback_host_extended,
    make_proxy_resolver, parse_proxy_url, validate_ca_bundle_file,
};
use reqwest::redirect::Policy;

/// Build a `reqwest::Client` configured for `target_url` with:
/// - OS native root certificates (via `reqwest`'s `rustls-tls-native-roots` feature),
/// - optional additive `proxy_cfg.ca_bundle_path` PEM certificates (never replaces OS roots),
/// - unconditional `.no_proxy()` on loopback hosts and `ProxyMode::Direct`,
/// - resolved proxy route from `datazoo_link_node::make_proxy_resolver(proxy_cfg)`,
/// - Basic credentials ONLY when `proxy_cfg.username` + `password_provider` are set AND
///   the resolved proxy origin is NOT `ProxyOrigin::Discovered` (WPAD hard boundary!).
///
/// Never enables `danger_accept_invalid_certs`.
pub fn build_reqwest_client_for(
    target_url: &str,
    proxy_cfg: &ProxyConfig,
    timeout: Duration,
    redirect_policy: Policy,
) -> Result<reqwest::Client, LinkError> {
    let mut builder = reqwest::Client::builder()
        .redirect(redirect_policy)
        .connect_timeout(Duration::from_secs(10))
        .timeout(timeout);

    if let Some(ca_path) = proxy_cfg.ca_bundle_path.as_deref() {
        builder = append_ca_bundle(builder, ca_path)?;
    }

    let is_loopback = parse_url(target_url)
        .map(|u| is_loopback_host_extended(&u.host))
        .unwrap_or(false);

    if is_loopback {
        builder = builder.no_proxy();
    } else {
        let resolver = make_proxy_resolver(proxy_cfg);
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
                    })?;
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
