//! Enrollment-bound owner keys (ES256 receipt signing + P-256 HPKE public key
//! for Phase 4B `offline.drop`) and mobile ES256 device proof-of-possession.
//!
//! All secret material is stored with `0600` permissions (never logged or printed
//! via `Debug`), using raw fixed-size SEC1/IEEE-P1363 encodings to avoid ASN.1/DER
//! malleability bugs.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use p256::ecdsa::signature::{Signer as _, Verifier as _};
use p256::ecdsa::{Signature, SigningKey, VerifyingKey};
use p256::elliptic_curve::rand_core::OsRng;
use p256::elliptic_curve::sec1::ToEncodedPoint as _;
use p256::{EncodedPoint, SecretKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::fs::{acquire_guard_lock, create_dir_0700, random_hex, write_secret_0600};
use crate::token::{TokenError, verify_token_permissions};

/// Default filename under `<data_dir>` for enrollment-bound owner keys.
pub const OWNER_KEYS_FILE: &str = "owner-keys.json";

/// Maximum permitted clock skew for device proof-of-possession timestamps (seconds).
pub const MAX_POP_CLOCK_SKEW_SECS: u64 = 300;

/// Errors raised during device key, proof-of-possession, or receipt operations.
#[derive(Debug, Error)]
pub enum DeviceAuthError {
    #[error("invalid public key encoding")]
    InvalidPublicKey,
    #[error("invalid secret key encoding")]
    InvalidSecretKey,
    #[error("invalid signature encoding")]
    InvalidSignature,
    #[error("proof-of-possession signature verification failed")]
    BadSignature,
    #[error("proof-of-possession timestamp outside allowed ±5 min clock skew")]
    ClockSkewExceeded,
    #[error("invalid or empty proof-of-possession nonce")]
    InvalidNonce,
    #[error("receipt field mismatch: {0}")]
    ReceiptMismatch(&'static str),
    #[error("failed to access key store at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to parse key store at {path}: {source}")]
    Parse {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error(transparent)]
    Permission(#[from] TokenError),
}

/// Public key bundle returned by the desktop node during pairing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnerPublicBundle {
    pub owner_node: String,
    /// Uncompressed 65-byte SEC1 P-256 verifying key (base64url, no padding).
    pub signing_public_key_b64: String,
    /// Uncompressed 65-byte SEC1 P-256 HPKE encryption key (base64url, no padding).
    pub hpke_public_key_b64: String,
    /// Short base64url thumbprint of `hpke_public_key_b64` (tucked under UI `<details>`).
    pub hpke_thumbprint: String,
}

/// Signed durable owner receipt proving a capture was committed on the owner node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedCaptureReceipt {
    pub event_id: String,
    pub workspace: String,
    pub owner_node: String,
    pub revision: u64,
    pub content_sha256: String,
    pub issued_at_unix: u64,
    /// Fixed 64-byte IEEE-P1363 `(r || s)` ES256 signature (base64url, no padding).
    pub signature_b64: String,
}

impl SignedCaptureReceipt {
    /// Explicit `(workspace, owner_node, op, revision)` identity for RYOW comparisons.
    #[must_use]
    pub fn identity_tuple(&self) -> (&str, &str, &str, u64) {
        (
            &self.workspace,
            &self.owner_node,
            "capture_event",
            self.revision,
        )
    }
}

/// Persisted enrollment-bound owner key file (`0600`).
#[derive(Clone, Serialize, Deserialize)]
struct OwnerKeysFile {
    version: u32,
    owner_node: String,
    signing_secret_b64: String,
    hpke_secret_b64: String,
}

/// Enrollment-bound desktop owner signing + HPKE keypairs.
pub struct OwnerKeypair {
    owner_node: String,
    signing: SigningKey,
    hpke_secret: SecretKey,
}

impl std::fmt::Debug for OwnerKeypair {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OwnerKeypair")
            .field("owner_node", &self.owner_node)
            .field("signing", &"[REDACTED]")
            .field("hpke_secret", &"[REDACTED]")
            .finish()
    }
}

/// Mobile ES256 device signing keypair used for pairing & refresh proof-of-possession.
pub struct DeviceSigningKeypair {
    signing: SigningKey,
}

impl std::fmt::Debug for DeviceSigningKeypair {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceSigningKeypair")
            .field("public_key_b64", &self.public_key_b64())
            .field("signing", &"[REDACTED]")
            .finish()
    }
}

/// Abstract secure key store for a mobile device ES256 secret (OS keychain or `0600` file).
pub trait DeviceKeyStore: Send + Sync {
    fn load(&self) -> Result<Option<Vec<u8>>, DeviceAuthError>;
    fn save(&self, secret_bytes: &[u8]) -> Result<(), DeviceAuthError>;
}

/// Default `0600` file-backed implementation of [`DeviceKeyStore`].
#[derive(Debug, Clone)]
pub struct FileDeviceKeyStore {
    path: PathBuf,
}

impl FileDeviceKeyStore {
    #[must_use]
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl DeviceKeyStore for FileDeviceKeyStore {
    fn load(&self) -> Result<Option<Vec<u8>>, DeviceAuthError> {
        if std::fs::symlink_metadata(&self.path).is_err() {
            return Ok(None);
        }
        verify_token_permissions(&self.path)?;
        let raw = std::fs::read_to_string(&self.path).map_err(|source| DeviceAuthError::Io {
            path: self.path.clone(),
            source,
        })?;
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        URL_SAFE_NO_PAD
            .decode(trimmed)
            .map(Some)
            .map_err(|_| DeviceAuthError::InvalidSecretKey)
    }

    fn save(&self, secret_bytes: &[u8]) -> Result<(), DeviceAuthError> {
        if let Some(parent) = self.path.parent().filter(|p| !p.as_os_str().is_empty()) {
            create_dir_0700(parent).map_err(|source| DeviceAuthError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let encoded = URL_SAFE_NO_PAD.encode(secret_bytes);
        write_secret_0600(&self.path, &format!("{encoded}\n")).map_err(|source| {
            DeviceAuthError::Io {
                path: self.path.clone(),
                source,
            }
        })
    }
}

/// Return `<data_dir>/owner-keys.json`.
#[must_use]
pub fn default_owner_keys_path(data_dir: &Path) -> PathBuf {
    data_dir.join(OWNER_KEYS_FILE)
}

/// Compute a short base64url SHA-256 thumbprint for an encoded public key.
#[must_use]
pub fn compute_hpke_thumbprint(hpke_pubkey_bytes: &[u8]) -> String {
    let digest = Sha256::digest(hpke_pubkey_bytes);
    URL_SAFE_NO_PAD.encode(&digest[..16])
}

fn push_lp(buf: &mut Vec<u8>, bytes: &[u8]) {
    let len = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
    buf.extend_from_slice(&len.to_be_bytes());
    buf.extend_from_slice(bytes);
}

fn receipt_signing_message(
    event_id: &str,
    workspace: &str,
    owner_node: &str,
    revision: u64,
    content_sha256: &str,
    issued_at_unix: u64,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(128);
    out.extend_from_slice(b"escurel-receipt-v1\0");
    push_lp(&mut out, event_id.as_bytes());
    push_lp(&mut out, workspace.as_bytes());
    push_lp(&mut out, owner_node.as_bytes());
    out.extend_from_slice(&revision.to_be_bytes());
    push_lp(&mut out, content_sha256.as_bytes());
    out.extend_from_slice(&issued_at_unix.to_be_bytes());
    out
}

fn exchange_pop_message(
    code_sha256: &str,
    workspace: &str,
    timestamp_unix: u64,
    nonce: &str,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(128);
    out.extend_from_slice(b"escurel-pair-pop-v1\0");
    push_lp(&mut out, code_sha256.as_bytes());
    push_lp(&mut out, workspace.as_bytes());
    out.extend_from_slice(&timestamp_unix.to_be_bytes());
    push_lp(&mut out, nonce.as_bytes());
    out
}

fn refresh_pop_message(
    device_id: &str,
    workspace: &str,
    timestamp_unix: u64,
    nonce: &str,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(128);
    out.extend_from_slice(b"escurel-refresh-pop-v1\0");
    push_lp(&mut out, device_id.as_bytes());
    push_lp(&mut out, workspace.as_bytes());
    out.extend_from_slice(&timestamp_unix.to_be_bytes());
    push_lp(&mut out, nonce.as_bytes());
    out
}

/// Validate a base64url-encoded uncompressed SEC1 P-256 public key.
pub fn parse_p256_public_key_b64(pubkey_b64: &str) -> Result<VerifyingKey, DeviceAuthError> {
    let raw = URL_SAFE_NO_PAD
        .decode(pubkey_b64.trim())
        .map_err(|_| DeviceAuthError::InvalidPublicKey)?;
    if raw.len() != 65 || raw[0] != 0x04 {
        return Err(DeviceAuthError::InvalidPublicKey);
    }
    let point = EncodedPoint::from_bytes(&raw).map_err(|_| DeviceAuthError::InvalidPublicKey)?;
    VerifyingKey::from_encoded_point(&point).map_err(|_| DeviceAuthError::InvalidPublicKey)
}

fn parse_p256_signature_b64(sig_b64: &str) -> Result<Signature, DeviceAuthError> {
    let raw = URL_SAFE_NO_PAD
        .decode(sig_b64.trim())
        .map_err(|_| DeviceAuthError::InvalidSignature)?;
    if raw.len() != 64 {
        return Err(DeviceAuthError::InvalidSignature);
    }
    Signature::from_slice(&raw).map_err(|_| DeviceAuthError::InvalidSignature)
}

fn check_pop_inputs(
    timestamp_unix: u64,
    nonce: &str,
    now_unix: u64,
) -> Result<(), DeviceAuthError> {
    if nonce.trim().is_empty() || nonce.len() > 128 || nonce.chars().any(char::is_control) {
        return Err(DeviceAuthError::InvalidNonce);
    }
    if timestamp_unix.abs_diff(now_unix) > MAX_POP_CLOCK_SKEW_SECS {
        return Err(DeviceAuthError::ClockSkewExceeded);
    }
    Ok(())
}

impl OwnerKeypair {
    #[must_use]
    pub fn generate_with_node(owner_node: impl Into<String>) -> Self {
        Self {
            owner_node: owner_node.into(),
            signing: SigningKey::random(&mut OsRng),
            hpke_secret: SecretKey::random(&mut OsRng),
        }
    }

    pub fn load_or_create(path: &Path) -> Result<Self, DeviceAuthError> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            create_dir_0700(parent).map_err(|source| DeviceAuthError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let (_guard, _guard_path) =
            acquire_guard_lock(path).map_err(|source| DeviceAuthError::Io {
                path: path.to_path_buf(),
                source,
            })?;
        if std::fs::symlink_metadata(path).is_ok() {
            verify_token_permissions(path)?;
            let raw = std::fs::read_to_string(path).map_err(|source| DeviceAuthError::Io {
                path: path.to_path_buf(),
                source,
            })?;
            let file: OwnerKeysFile =
                serde_json::from_str(&raw).map_err(|source| DeviceAuthError::Parse {
                    path: path.to_path_buf(),
                    source,
                })?;
            let sig_bytes = URL_SAFE_NO_PAD
                .decode(file.signing_secret_b64.trim())
                .map_err(|_| DeviceAuthError::InvalidSecretKey)?;
            let hpke_bytes = URL_SAFE_NO_PAD
                .decode(file.hpke_secret_b64.trim())
                .map_err(|_| DeviceAuthError::InvalidSecretKey)?;
            let signing = SigningKey::from_slice(&sig_bytes)
                .map_err(|_| DeviceAuthError::InvalidSecretKey)?;
            let hpke_secret = SecretKey::from_slice(&hpke_bytes)
                .map_err(|_| DeviceAuthError::InvalidSecretKey)?;
            return Ok(Self {
                owner_node: file.owner_node,
                signing,
                hpke_secret,
            });
        }
        let kp = Self::generate_with_node(format!("node-{}", random_hex(8)));
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            create_dir_0700(parent).map_err(|source| DeviceAuthError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let file = OwnerKeysFile {
            version: 1,
            owner_node: kp.owner_node.clone(),
            signing_secret_b64: URL_SAFE_NO_PAD.encode(kp.signing.to_bytes()),
            hpke_secret_b64: URL_SAFE_NO_PAD.encode(kp.hpke_secret.to_bytes()),
        };
        let encoded = serde_json::to_string_pretty(&file).expect("OwnerKeysFile serializes");
        write_secret_0600(path, &format!("{encoded}\n")).map_err(|source| DeviceAuthError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Ok(kp)
    }

    #[must_use]
    pub fn owner_node(&self) -> &str {
        &self.owner_node
    }

    #[must_use]
    pub fn public_bundle(&self) -> OwnerPublicBundle {
        let sig_pt = self.signing.verifying_key().to_encoded_point(false);
        let hpke_pt = self.hpke_secret.public_key().to_encoded_point(false);
        OwnerPublicBundle {
            owner_node: self.owner_node.clone(),
            signing_public_key_b64: URL_SAFE_NO_PAD.encode(sig_pt.as_bytes()),
            hpke_public_key_b64: URL_SAFE_NO_PAD.encode(hpke_pt.as_bytes()),
            hpke_thumbprint: compute_hpke_thumbprint(hpke_pt.as_bytes()),
        }
    }

    #[must_use]
    pub fn sign_capture_receipt(
        &self,
        event_id: &str,
        workspace: &str,
        revision: u64,
        content_sha256: &str,
        issued_at_unix: u64,
    ) -> SignedCaptureReceipt {
        let msg = receipt_signing_message(
            event_id,
            workspace,
            &self.owner_node,
            revision,
            content_sha256,
            issued_at_unix,
        );
        let sig: Signature = self.signing.sign(&msg);
        SignedCaptureReceipt {
            event_id: event_id.to_owned(),
            workspace: workspace.to_owned(),
            owner_node: self.owner_node.clone(),
            revision,
            content_sha256: content_sha256.to_owned(),
            issued_at_unix,
            signature_b64: URL_SAFE_NO_PAD.encode(sig.to_bytes()),
        }
    }
}

/// Verify a signed durable owner receipt against the pinned owner signing key.
pub fn verify_capture_receipt(
    receipt: &SignedCaptureReceipt,
    signing_public_key_b64: &str,
    expected_event_id: &str,
    expected_workspace: &str,
    expected_content_sha256: &str,
) -> Result<(), DeviceAuthError> {
    if receipt.event_id != expected_event_id {
        return Err(DeviceAuthError::ReceiptMismatch("event_id"));
    }
    if receipt.workspace != expected_workspace {
        return Err(DeviceAuthError::ReceiptMismatch("workspace"));
    }
    if receipt.content_sha256 != expected_content_sha256 {
        return Err(DeviceAuthError::ReceiptMismatch("content_sha256"));
    }
    let vk = parse_p256_public_key_b64(signing_public_key_b64)?;
    let sig = parse_p256_signature_b64(&receipt.signature_b64)?;
    let msg = receipt_signing_message(
        &receipt.event_id,
        &receipt.workspace,
        &receipt.owner_node,
        receipt.revision,
        &receipt.content_sha256,
        receipt.issued_at_unix,
    );
    vk.verify(&msg, &sig)
        .map_err(|_| DeviceAuthError::BadSignature)
}

impl DeviceSigningKeypair {
    #[must_use]
    pub fn generate() -> Self {
        Self {
            signing: SigningKey::random(&mut OsRng),
        }
    }

    pub fn load_or_create(store: &dyn DeviceKeyStore) -> Result<Self, DeviceAuthError> {
        if let Some(bytes) = store.load()? {
            let signing =
                SigningKey::from_slice(&bytes).map_err(|_| DeviceAuthError::InvalidSecretKey)?;
            return Ok(Self { signing });
        }
        let kp = Self::generate();
        store.save(&kp.signing.to_bytes())?;
        Ok(kp)
    }

    #[must_use]
    pub fn public_key_b64(&self) -> String {
        let pt = self.signing.verifying_key().to_encoded_point(false);
        URL_SAFE_NO_PAD.encode(pt.as_bytes())
    }

    #[must_use]
    pub fn sign_exchange_proof(
        &self,
        code_sha256: &str,
        workspace: &str,
        timestamp_unix: u64,
        nonce: &str,
    ) -> String {
        let msg = exchange_pop_message(code_sha256, workspace, timestamp_unix, nonce);
        let sig: Signature = self.signing.sign(&msg);
        URL_SAFE_NO_PAD.encode(sig.to_bytes())
    }

    #[must_use]
    pub fn sign_refresh_proof(
        &self,
        device_id: &str,
        workspace: &str,
        timestamp_unix: u64,
        nonce: &str,
    ) -> String {
        let msg = refresh_pop_message(device_id, workspace, timestamp_unix, nonce);
        let sig: Signature = self.signing.sign(&msg);
        URL_SAFE_NO_PAD.encode(sig.to_bytes())
    }
}

/// Verify an ES256 proof-of-possession signature bound to a pairing code exchange.
pub fn verify_exchange_proof(
    pubkey_b64: &str,
    code_sha256: &str,
    workspace: &str,
    timestamp_unix: u64,
    nonce: &str,
    sig_b64: &str,
    now_unix: u64,
) -> Result<(), DeviceAuthError> {
    check_pop_inputs(timestamp_unix, nonce, now_unix)?;
    let vk = parse_p256_public_key_b64(pubkey_b64)?;
    let sig = parse_p256_signature_b64(sig_b64)?;
    let msg = exchange_pop_message(code_sha256, workspace, timestamp_unix, nonce);
    vk.verify(&msg, &sig)
        .map_err(|_| DeviceAuthError::BadSignature)
}

/// Verify an ES256 proof-of-possession signature bound to a device token refresh.
pub fn verify_refresh_proof(
    pubkey_b64: &str,
    device_id: &str,
    workspace: &str,
    timestamp_unix: u64,
    nonce: &str,
    sig_b64: &str,
    now_unix: u64,
) -> Result<(), DeviceAuthError> {
    check_pop_inputs(timestamp_unix, nonce, now_unix)?;
    let vk = parse_p256_public_key_b64(pubkey_b64)?;
    let sig = parse_p256_signature_b64(sig_b64)?;
    let msg = refresh_pop_message(device_id, workspace, timestamp_unix, nonce);
    vk.verify(&msg, &sig)
        .map_err(|_| DeviceAuthError::BadSignature)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owner_keypair_persists_0600_and_signs_verifiable_receipts() {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = default_owner_keys_path(tmp.path());
        let kp1 = OwnerKeypair::load_or_create(&path).unwrap();
        let kp2 = OwnerKeypair::load_or_create(&path).unwrap();
        assert_eq!(kp1.public_bundle(), kp2.public_bundle());
        assert!(!format!("{kp1:?}").contains("secret_b64"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        let bundle = kp1.public_bundle();
        let receipt = kp1.sign_capture_receipt("evt-1", "personal", 7, "abc123", 1_700_000_000);
        verify_capture_receipt(
            &receipt,
            &bundle.signing_public_key_b64,
            "evt-1",
            "personal",
            "abc123",
        )
        .unwrap();

        // Wrong workspace / content / event_id / tampered signature all rejected.
        assert!(
            verify_capture_receipt(
                &receipt,
                &bundle.signing_public_key_b64,
                "evt-1",
                "work",
                "abc123"
            )
            .is_err()
        );
        assert!(
            verify_capture_receipt(
                &receipt,
                &bundle.signing_public_key_b64,
                "evt-1",
                "personal",
                "tampered"
            )
            .is_err()
        );
        let mut bad = receipt;
        bad.revision = 8;
        assert!(
            verify_capture_receipt(
                &bad,
                &bundle.signing_public_key_b64,
                "evt-1",
                "personal",
                "abc123"
            )
            .is_err()
        );
    }

    #[test]
    fn device_pop_verifies_and_rejects_skew_and_tampering() {
        let tmp = tempfile::TempDir::new().unwrap();
        let store = FileDeviceKeyStore::new(tmp.path().join("device.key"));
        let dev1 = DeviceSigningKeypair::load_or_create(&store).unwrap();
        let dev2 = DeviceSigningKeypair::load_or_create(&store).unwrap();
        assert_eq!(dev1.public_key_b64(), dev2.public_key_b64());

        let t0 = 1_700_000_000u64;
        let ex_sig = dev1.sign_exchange_proof("codehash", "personal", t0, "nonce-1");
        verify_exchange_proof(
            &dev1.public_key_b64(),
            "codehash",
            "personal",
            t0,
            "nonce-1",
            &ex_sig,
            t0 + 10,
        )
        .unwrap();
        assert!(matches!(
            verify_exchange_proof(
                &dev1.public_key_b64(),
                "codehash",
                "personal",
                t0,
                "nonce-1",
                &ex_sig,
                t0 + 301,
            ),
            Err(DeviceAuthError::ClockSkewExceeded)
        ));
        assert!(
            verify_exchange_proof(
                &dev1.public_key_b64(),
                "otherhash",
                "personal",
                t0,
                "nonce-1",
                &ex_sig,
                t0,
            )
            .is_err()
        );

        let rf_sig = dev1.sign_refresh_proof("dev-a", "personal", t0, "n2");
        verify_refresh_proof(
            &dev1.public_key_b64(),
            "dev-a",
            "personal",
            t0,
            "n2",
            &rf_sig,
            t0,
        )
        .unwrap();
        // Wrong device ID fails.
        assert!(
            verify_refresh_proof(
                &dev1.public_key_b64(),
                "dev-b",
                "personal",
                t0,
                "n2",
                &rf_sig,
                t0,
            )
            .is_err()
        );
    }
}
