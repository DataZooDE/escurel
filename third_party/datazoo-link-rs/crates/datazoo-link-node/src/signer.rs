use std::sync::Arc;

use datazoo_link_core::{
    ec_generate, ec_private_from_pem, ec_private_pem, es256_sign, jwk_from_ec, thumbprint, Jwk,
    LinkError, Result,
};
use p256::ecdsa::{SigningKey, VerifyingKey};
use zeroize::Zeroize;

/// Errors returned by OS keychain / hardware-backed `DeviceSigner` implementations.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum KeychainError {
    #[error("device keychain is locked; unlock your OS keychain and try again")]
    Locked,
    #[error("device keychain is unavailable on this platform or session")]
    Unavailable,
    #[error("access to device signing key was denied by the OS keychain")]
    AccessDenied,
    #[error("device signing key was not found")]
    NotFound,
    #[error("keychain cryptographic operation failed: {0}")]
    Crypto(String),
}

/// Pluggable ES256 device signing key trait (OS keychain / Secure Enclave / Android Keystore / software).
pub trait DeviceSigner: Send + Sync {
    /// Signs `msg` with the device's P-256 private key and returns raw 64-byte `r || s`.
    fn sign_es256(&self, msg: &[u8]) -> std::result::Result<[u8; 64], KeychainError>;
    /// Returns the validated P-256 public verifying key.
    fn verifying_key(&self) -> std::result::Result<VerifyingKey, KeychainError>;
    /// Returns the RFC 7638 JWK thumbprint (`kid`).
    fn kid(&self) -> std::result::Result<String, KeychainError> {
        let vk = self.verifying_key()?;
        thumbprint(&vk).map_err(|e| KeychainError::Crypto(e.message))
    }
    /// Returns the canonical public JWK.
    fn public_jwk(&self) -> std::result::Result<Jwk, KeychainError> {
        let vk = self.verifying_key()?;
        jwk_from_ec(&vk).map_err(|e| KeychainError::Crypto(e.message))
    }
}

/// In-memory software P-256 `DeviceSigner` (for tests, headless servers, and ephemeral pairings).
pub struct SoftwareDeviceSigner {
    key: SigningKey,
    kid: String,
    jwk: Jwk,
}

impl std::fmt::Debug for SoftwareDeviceSigner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SoftwareDeviceSigner")
            .field("kid", &self.kid)
            .finish_non_exhaustive()
    }
}

impl SoftwareDeviceSigner {
    pub fn generate() -> Result<Self> {
        Self::from_signing_key(ec_generate())
    }

    pub fn from_signing_key(key: SigningKey) -> Result<Self> {
        let vk = *key.verifying_key();
        let jwk = jwk_from_ec(&vk)?;
        let kid = jwk.kid.clone();
        Ok(Self { key, kid, jwk })
    }

    pub fn from_pem(pem: &str) -> Result<Self> {
        Self::from_signing_key(ec_private_from_pem(pem)?)
    }

    pub fn to_private_pem(&self) -> Result<String> {
        ec_private_pem(&self.key)
    }

    pub fn into_arc(self) -> Arc<dyn DeviceSigner> {
        Arc::new(self)
    }
}

impl DeviceSigner for SoftwareDeviceSigner {
    fn sign_es256(&self, msg: &[u8]) -> std::result::Result<[u8; 64], KeychainError> {
        Ok(es256_sign(&self.key, msg))
    }

    fn verifying_key(&self) -> std::result::Result<VerifyingKey, KeychainError> {
        Ok(*self.key.verifying_key())
    }

    fn kid(&self) -> std::result::Result<String, KeychainError> {
        Ok(self.kid.clone())
    }

    fn public_jwk(&self) -> std::result::Result<Jwk, KeychainError> {
        Ok(self.jwk.clone())
    }
}

/// Zeroizing wrapper for secret PEM buffers.
#[derive(Clone, Zeroize)]
#[zeroize(drop)]
pub struct ZeroizingPem(pub String);

impl std::fmt::Debug for ZeroizingPem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ZeroizingPem(<redacted>)")
    }
}

pub fn map_keychain_error(err: KeychainError) -> LinkError {
    LinkError::new(
        datazoo_link_core::ErrorCode::CryptoFailure,
        err.to_string(),
    )
}
