use std::io::BufReader;
use std::path::Path;
use std::sync::Arc;

use datazoo_link_core::{ErrorCode, LinkError, Result};
use rustls::pki_types::CertificateDer;
use rustls::{ClientConfig, RootCertStore};

fn load_pem_certs_from_file(path: &Path) -> Result<Vec<CertificateDer<'static>>> {
    let data = std::fs::read(path).map_err(|e| {
        LinkError::new(
            ErrorCode::IoError,
            format!("failed to read CA bundle '{}': {e}", path.display()),
        )
    })?;
    let mut reader = BufReader::new(data.as_slice());
    let raw_certs = rustls_pemfile::certs(&mut reader).map_err(|e| {
        LinkError::new(
            ErrorCode::CryptoFailure,
            format!("failed to parse CA bundle PEM: {e}"),
        )
    })?;
    let certs: Vec<CertificateDer<'static>> =
        raw_certs.into_iter().map(CertificateDer::from).collect();
    if certs.is_empty() {
        return Err(LinkError::new(
            ErrorCode::CryptoFailure,
            "CA bundle contained zero certificates",
        ));
    }
    Ok(certs)
}

/// Validates that `ca_bundle_path` is readable and contains at least one valid X.509 PEM certificate.
/// Returns the number of parsable certificates loaded.
pub fn validate_ca_bundle_file(path: &Path) -> Result<usize> {
    let certs = load_pem_certs_from_file(path)?;
    let mut tmp = RootCertStore::empty();
    let (added, _) = tmp.add_parsable_certificates(certs);
    if added == 0 {
        return Err(LinkError::new(
            ErrorCode::CryptoFailure,
            "CA bundle contained zero valid certificates",
        ));
    }
    Ok(added)
}

/// Builds a strict TLS 1.2/1.3 `rustls::ClientConfig` using the `ring` crypto provider
/// with hostname verification enabled.
///
/// ALWAYS loads the native OS root certificate store first (`rustls-native-certs`).
/// When `ca_bundle_path` is provided, its PEM certificates are **appended** on top of the
/// OS system roots (never replacing system roots). Fails closed if `ca_bundle_path` is
/// unreadable, empty, or contains zero valid certificates.
#[allow(deprecated)]
pub fn build_tls_client_config(ca_bundle_path: Option<&Path>) -> Result<Arc<ClientConfig>> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut roots = RootCertStore::empty();

    let native = rustls_native_certs::load_native_certs();
    roots.add_parsable_certificates(native.certs);

    if let Some(path) = ca_bundle_path {
        let certs = load_pem_certs_from_file(path)?;
        let (added, _) = roots.add_parsable_certificates(certs);
        if added == 0 {
            return Err(LinkError::new(
                ErrorCode::CryptoFailure,
                "CA bundle contained zero valid certificates",
            ));
        }
    } else if roots.is_empty() {
        return Err(LinkError::new(
            ErrorCode::CryptoFailure,
            "no system root certificates found",
        ));
    }

    let cfg = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| {
            LinkError::new(
                ErrorCode::CryptoFailure,
                format!("TLS protocol config: {e}"),
            )
        })?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(cfg))
}

/// Converts a hostname or IP literal into a `rustls::pki_types::ServerName` for strict TLS verification.
pub fn server_name_for_host(host: &str) -> Result<rustls::pki_types::ServerName<'static>> {
    let clean = host
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(host);
    rustls::pki_types::ServerName::try_from(clean.to_owned()).map_err(|_| {
        LinkError::new(
            ErrorCode::InvalidArgument,
            "invalid TLS hostname / server name",
        )
    })
}
