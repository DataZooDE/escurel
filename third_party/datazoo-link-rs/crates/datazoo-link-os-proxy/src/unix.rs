use datazoo_link_core::Result;

use crate::{ProxyResolution, ProxySource, ProxyWarningCode};

/// Linux desktop sessions export `HTTPS_PROXY`/`NO_PROXY` (handled prior to OS lookup).
/// The core library intentionally spawns zero external subprocesses (`gsettings`, etc.).
pub(crate) fn resolve_unix_system_proxy(_url: &str) -> Result<ProxyResolution> {
    Ok(ProxyResolution::direct(
        ProxySource::DirectFallback,
        false,
        ProxyWarningCode::None,
        None,
    ))
}
