//! Injectable Android system proxy bridge fed by `ConnectivityManager.getDefaultProxy()`.

use std::sync::{OnceLock, RwLock};

use datazoo_link_node::{
    ProxyEndpoint, ProxyOrigin, ProxyResolution, ProxyRoute, ProxySource, ProxyWarningCode,
    is_loopback_host_extended, proxy_bypass,
};
use serde::{Deserialize, Serialize};

/// Snapshot of Android's active `ProxyInfo` pushed from `MainActivity.kt`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AndroidSystemProxy {
    pub host: String,
    pub port: u16,
    #[serde(default)]
    pub exclusions: Vec<String>,
    /// True when Android reported a PAC URL / auto-detected proxy (fail-closed: never send creds).
    #[serde(default)]
    pub is_pac_or_discovered: bool,
}

fn bridge_slot() -> &'static RwLock<Option<AndroidSystemProxy>> {
    static SLOT: OnceLock<RwLock<Option<AndroidSystemProxy>>> = OnceLock::new();
    SLOT.get_or_init(|| RwLock::new(None))
}

/// Update (or clear with `None`) the active Android system proxy snapshot.
/// Rejects empty hosts, control characters, userinfo (`@`), and port `0` (clears instead).
pub fn set_android_system_proxy(proxy: Option<AndroidSystemProxy>) {
    let cleaned = proxy.and_then(|p| {
        let host = p.host.trim().to_owned();
        if host.is_empty()
            || p.port == 0
            || host.contains('@')
            || host.chars().any(|c| c.is_control() || c.is_whitespace())
        {
            return None;
        }
        let exclusions = p
            .exclusions
            .into_iter()
            .map(|e| e.trim().to_owned())
            .filter(|e| !e.is_empty() && !e.chars().any(char::is_control))
            .collect();
        Some(AndroidSystemProxy {
            host,
            port: p.port,
            exclusions,
            is_pac_or_discovered: p.is_pac_or_discovered,
        })
    });
    if let Ok(mut guard) = bridge_slot().write() {
        *guard = cleaned;
    }
}

/// Read the currently registered Android system proxy snapshot (if any).
#[must_use]
pub fn current_android_system_proxy() -> Option<AndroidSystemProxy> {
    bridge_slot().read().ok().and_then(|g| g.clone())
}

/// Resolve `url` against the injected Android system proxy snapshot.
/// Returns `None` if no Android system proxy is registered.
#[must_use]
pub fn resolve_android_system_proxy(url: &str) -> Option<ProxyResolution> {
    let snap = current_android_system_proxy()?;
    let parsed = datazoo_link_core::parse_url(url).ok()?;
    let port = parsed.port_u16().ok()?;
    if is_loopback_host_extended(&parsed.host) {
        return Some(ProxyResolution {
            routes: vec![ProxyRoute::Direct],
            source: ProxySource::LoopbackBypass,
            source_label: datazoo_link_node::proxy_source_label(ProxySource::LoopbackBypass),
            origin: None,
            bypass_matched: true,
            sspi_allowed: false,
            warning_code: ProxyWarningCode::None,
            warning: None,
        });
    }
    let excl_csv = snap.exclusions.join(",");
    if !excl_csv.is_empty() && proxy_bypass(&parsed.host, port, &excl_csv) {
        return Some(ProxyResolution {
            routes: vec![ProxyRoute::Direct],
            source: ProxySource::OsBypass,
            source_label: datazoo_link_node::proxy_source_label(ProxySource::OsBypass),
            origin: None,
            bypass_matched: true,
            sspi_allowed: false,
            warning_code: ProxyWarningCode::None,
            warning: None,
        });
    }
    let origin = if snap.is_pac_or_discovered {
        ProxyOrigin::Discovered
    } else {
        ProxyOrigin::Configured
    };
    let (warning_code, warning) = if snap.is_pac_or_discovered {
        (
            ProxyWarningCode::WpadCredentialsBlocked,
            Some(
                "Android reported a PAC/auto-detected proxy; credentials will not be sent to it."
                    .to_owned(),
            ),
        )
    } else {
        (ProxyWarningCode::None, None)
    };
    Some(ProxyResolution {
        routes: vec![ProxyRoute::Via(ProxyEndpoint {
            host: snap.host,
            port: snap.port,
            origin,
        })],
        source: ProxySource::OsAndroidSystem,
        source_label: datazoo_link_node::proxy_source_label(ProxySource::OsAndroidSystem),
        origin: Some(origin),
        bypass_matched: false,
        sspi_allowed: false,
        warning_code,
        warning,
    })
}
