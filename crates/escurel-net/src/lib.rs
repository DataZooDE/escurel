//! Shared outbound proxy, OS keychain, additive-CA TLS, and WebSocket helpers for Escurel.
//!
//! All proxy resolution, HTTP CONNECT 407 authentication, WPAD credential refusal,
//! Windows SSPI, and additive OS-root CA loading delegate directly to `datazoo-link-node`.

pub mod android;
pub mod backoff;
pub mod http;
pub mod keychain;
pub mod ws;

use std::path::{Path, PathBuf};

use datazoo_link_core::{ErrorCode, LinkError};
use escurel_local::{
    LocalConfig, NetworkProxyMode, NetworkProxySection, default_config_path,
    validate_network_proxy_section, validate_proxy_url_no_userinfo,
};
use serde::Serialize;

pub use android::{
    AndroidSystemProxy, current_android_system_proxy, resolve_android_system_proxy,
    set_android_system_proxy,
};
pub use backoff::{
    BackoffConfig, DEFAULT_JITTER_RATIO, ExponentialBackoff, jittered_backoff_delay,
    jittered_backoff_delay_with_unit, jittered_delay_with_ratio_and_unit,
};
pub use datazoo_link_node::{
    PasswordProvider, ProxyConfig, ProxyMode, ProxyOrigin, ProxyResolution, ProxyResolver,
    ProxyRoute, ProxySource, ProxyWarningCode, build_tls_client_config, decide_proxy_async,
    detect_windows_service_account, is_loopback_host_extended, make_proxy_auths,
    make_proxy_resolver, open_proxy_tunnel, proxy_source_id, proxy_source_label,
    validate_ca_bundle_file,
};
pub use http::{
    BodyReadError, DEFAULT_CONNECT_TIMEOUT, DEFAULT_MAX_RESPONSE_BYTES, DEFAULT_REQUEST_TIMEOUT,
    OutboundClientOptions, build_loopback_client, build_loopback_reqwest_client,
    build_multi_url_reqwest_client, build_outbound_client, build_reqwest_client_for,
    build_reqwest_client_for_opts, read_body_limited, read_text_limited, read_text_limited_lossy,
};
pub use keychain::{
    KEYRING_ACCOUNT, KEYRING_SERVICE, KeychainError, delete_proxy_password, has_proxy_password,
    keychain_password_provider, load_proxy_password, store_proxy_password,
};
pub use ws::{ProxyWsStream, connect_ws_with_proxy};

/// Convert [`NetworkProxyMode`] from `escurel-local` to [`datazoo_link_node::ProxyMode`].
#[must_use]
pub const fn to_link_proxy_mode(mode: NetworkProxyMode) -> ProxyMode {
    match mode {
        NetworkProxyMode::Automatic => ProxyMode::Automatic,
        NetworkProxyMode::Manual => ProxyMode::Manual,
        NetworkProxyMode::Direct => ProxyMode::Direct,
    }
}

/// Build a [`ProxyConfig`] from `[network.proxy]`, optional CLI overrides (`--proxy`,
/// `--ca-bundle`), and an explicit [`PasswordProvider`].
///
/// Precedence:
/// - `cli_proxy` = `Some("direct" | "none")` -> `ProxyMode::Direct`
/// - `cli_proxy` = `Some("automatic" | "auto")` -> `ProxyMode::Automatic`
/// - `cli_proxy` = `Some(url)` -> `ProxyMode::Manual` with `manual_url = Some(url)`
/// - `cli_proxy` = `None` -> configured `[network.proxy]` (defaults to `Automatic` — env -> OS -> direct!)
pub fn build_proxy_config_with_provider(
    section: &NetworkProxySection,
    cli_proxy: Option<&str>,
    cli_ca_bundle: Option<&Path>,
    password_provider: Option<PasswordProvider>,
) -> Result<ProxyConfig, LinkError> {
    let mut cfg = ProxyConfig {
        mode: to_link_proxy_mode(section.mode),
        manual_url: section.url.clone(),
        no_proxy: section.no_proxy.clone(),
        username: section.username.clone(),
        password_provider,
        ca_bundle_path: cli_ca_bundle
            .map(Path::to_path_buf)
            .or_else(|| section.ca_bundle_path.as_deref().map(PathBuf::from)),
    };

    if let Some(raw_cli) = cli_proxy.map(str::trim).filter(|s| !s.is_empty()) {
        let lower = raw_cli.to_ascii_lowercase();
        match lower.as_str() {
            "direct" | "none" => {
                cfg.mode = ProxyMode::Direct;
                cfg.manual_url = None;
                cfg.username = None;
                cfg.password_provider = None;
            }
            "automatic" | "auto" => {
                cfg.mode = ProxyMode::Automatic;
                cfg.manual_url = None;
                cfg.username = None;
                cfg.password_provider = None;
            }
            _ => {
                // Only keep saved credentials when the override resolves to the exact same
                // configured host:port as `[network.proxy].url`. Never forward a saved proxy
                // password to a different proxy host (e.g. stale `gateway/config.json` or `--proxy`).
                let matches_saved_endpoint = match (
                    section
                        .url
                        .as_deref()
                        .and_then(|s| datazoo_link_node::parse_proxy_url(s).ok()),
                    datazoo_link_node::parse_proxy_url(raw_cli).ok(),
                ) {
                    (Some(saved), Some(ovr)) => {
                        saved.endpoint.host.eq_ignore_ascii_case(&ovr.endpoint.host)
                            && saved.endpoint.port == ovr.endpoint.port
                    }
                    _ => false,
                };
                if !matches_saved_endpoint {
                    cfg.username = None;
                    cfg.password_provider = None;
                }
                cfg.mode = ProxyMode::Manual;
                cfg.manual_url = Some(raw_cli.to_owned());
            }
        }
    } else {
        // Validate persisted section strictly (rejects plaintext password keys & userinfo).
        validate_network_proxy_section(section)
            .map_err(|msg| LinkError::new(ErrorCode::ProxyInvalid, msg))?;
    }

    if let Some(ref ca) = cfg.ca_bundle_path
        && ca.as_os_str().is_empty()
    {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "ca_bundle_path must not be empty",
        ));
    }

    Ok(cfg)
}

/// Build a [`ProxyConfig`] backed by the OS keychain (`io.escurel.proxy` / `manual-proxy`).
pub fn build_proxy_config(
    section: &NetworkProxySection,
    cli_proxy: Option<&str>,
    cli_ca_bundle: Option<&Path>,
) -> Result<ProxyConfig, LinkError> {
    let provider = section
        .username
        .as_deref()
        .is_some_and(|u| !u.trim().is_empty())
        .then(keychain_password_provider);
    build_proxy_config_with_provider(section, cli_proxy, cli_ca_bundle, provider)
}

/// Validate a proxy URL string intended for persistence (rejects userinfo, SOCKS, etc.).
pub fn validate_persistable_proxy_url(raw: &str) -> Result<String, LinkError> {
    validate_proxy_url_no_userinfo(raw).map_err(|msg| LinkError::new(ErrorCode::ProxyInvalid, msg))
}

/// Construct a [`ProxyResolver`] wrapping `datazoo-link-node` and consulting the
/// Android [`AndroidSystemProxy`] bridge whenever `Automatic` mode falls through to
/// `DirectFallback`.
pub fn make_effective_proxy_resolver(cfg: &ProxyConfig) -> std::sync::Arc<dyn ProxyResolver> {
    struct EffectiveResolver {
        inner: std::sync::Arc<dyn ProxyResolver>,
        mode: ProxyMode,
    }
    impl ProxyResolver for EffectiveResolver {
        fn resolve_detailed(&self, url: &str) -> datazoo_link_core::Result<ProxyResolution> {
            let res = self.inner.resolve_detailed(url)?;
            if self.mode == ProxyMode::Automatic
                && res.source == ProxySource::DirectFallback
                && let Some(android_res) = resolve_android_system_proxy(url)
            {
                return Ok(android_res);
            }
            Ok(res)
        }
        fn source_name(&self) -> &'static str {
            self.inner.source_name()
        }
    }
    std::sync::Arc::new(EffectiveResolver {
        inner: make_proxy_resolver(cfg),
        mode: cfg.mode,
    })
}

/// Load `[network.proxy]` from `config.toml` at `config_path`, `ESCUREL_CONFIG` env var,
/// or the OS default path, returning `NetworkProxySection::default()` (`mode = Automatic`)
/// when the config file does not exist.
pub fn load_proxy_section_from_path(
    config_path: Option<&Path>,
) -> Result<NetworkProxySection, LinkError> {
    let path = match config_path {
        Some(p) => p.to_path_buf(),
        None => {
            if let Some(env_cfg) =
                escurel_local::non_empty_env(&escurel_local::ProcessEnv, "ESCUREL_CONFIG")
            {
                PathBuf::from(env_cfg)
            } else {
                match default_config_path(&escurel_local::ProcessEnv) {
                    Some(p) => p,
                    None => return Ok(NetworkProxySection::default()),
                }
            }
        }
    };
    if !path.exists() {
        return Ok(NetworkProxySection::default());
    }
    let raw = std::fs::read_to_string(&path).map_err(|e| {
        LinkError::new(
            ErrorCode::IoError,
            format!("read config '{}': {e}", path.display()),
        )
    })?;
    let cfg = LocalConfig::from_toml_str(&raw).map_err(|e| {
        LinkError::new(
            ErrorCode::InvalidArgument,
            format!("parse config '{}': {e}", path.display()),
        )
    })?;
    Ok(cfg.network.proxy.unwrap_or_default())
}

/// Convenience helper: load `[network.proxy]` from `config.toml` (defaulting to `Automatic`
/// if absent) and construct a [`ProxyConfig`] with OS keychain support.
pub fn load_effective_proxy_config(
    config_path: Option<&Path>,
    cli_proxy: Option<&str>,
    cli_ca_bundle: Option<&Path>,
) -> Result<ProxyConfig, LinkError> {
    let section = load_proxy_section_from_path(config_path)?;
    build_proxy_config(&section, cli_proxy, cli_ca_bundle)
}

/// Credential-free diagnostic snapshot for `escurel doctor`, `escurel proxy status`, and UI.
#[derive(Debug, Clone, Serialize)]
pub struct ProxyDiagnostic {
    pub mode: &'static str,
    pub source: &'static str,
    pub source_label: &'static str,
    pub endpoint: Option<String>,
    pub origin: Option<&'static str>,
    pub sspi_allowed: bool,
    pub has_saved_password: bool,
    pub ca_bundle_path: Option<String>,
    pub ca_bundle_cert_count: usize,
    pub windows_service_account: Option<String>,
    pub warning: Option<String>,
}

/// Inspect proxy resolution and CA bundle status for `target_url` without leaking credentials.
pub fn diagnose_proxy(
    cfg: &ProxyConfig,
    target_url: &str,
    has_saved_password: bool,
) -> Result<(ProxyDiagnostic, String), LinkError> {
    let mode_str = match cfg.mode {
        ProxyMode::Automatic => "automatic",
        ProxyMode::Manual => "manual",
        ProxyMode::Direct => "direct",
    };
    let mode_title = match cfg.mode {
        ProxyMode::Automatic => "Automatic",
        ProxyMode::Manual => "Manual",
        ProxyMode::Direct => "Direct",
    };

    let (ca_bundle_path, ca_bundle_cert_count) = match cfg.ca_bundle_path.as_deref() {
        Some(p) => {
            let count = validate_ca_bundle_file(p)?;
            (Some(p.display().to_string()), count)
        }
        None => (None, 0),
    };

    let resolver = make_effective_proxy_resolver(cfg);
    let res = resolver.resolve_detailed(target_url)?;
    let endpoint = res.routes.iter().find_map(|r| match r {
        ProxyRoute::Via(ep) => Some(ep.display_addr()),
        ProxyRoute::Direct => None,
    });
    let origin = res.origin.map(|o| match o {
        ProxyOrigin::Configured => "configured",
        ProxyOrigin::Pac => "pac",
        ProxyOrigin::Discovered => "discovered",
    });
    let ca_desc = match &ca_bundle_path {
        Some(p) => format!("{p} ({ca_bundle_cert_count} cert(s))"),
        None => "none".to_owned(),
    };
    let detail = match &endpoint {
        Some(ep) => format!(
            "{mode_title} -> {} ({ep}); custom CA: {ca_desc}",
            res.source_label
        ),
        None => format!("{mode_title} -> {}; custom CA: {ca_desc}", res.source_label),
    };
    let diag = ProxyDiagnostic {
        mode: mode_str,
        source: proxy_source_id(res.source),
        source_label: res.source_label,
        endpoint,
        origin,
        sspi_allowed: res.sspi_allowed,
        has_saved_password,
        ca_bundle_path,
        ca_bundle_cert_count,
        windows_service_account: detect_windows_service_account(),
        warning: res.warning,
    };
    Ok((diag, detail))
}
