//! Mobile ES256 device signing keypair, proof-of-possession helpers, and
//! signed durable owner receipt verification (Android-safe, `#![forbid(unsafe_code)]`).
//!
//! Wire format matches `escurel_local::device_auth` byte-for-byte.

use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use p256::EncodedPoint;
use p256::ecdsa::signature::{Signer as _, Verifier as _};
use p256::ecdsa::{Signature, SigningKey, VerifyingKey};
use p256::elliptic_curve::rand_core::OsRng;
use serde::{Deserialize, Serialize};

use crate::outbox::write_atomic_0600;

/// Signed durable owner receipt returned after committing a capture on the owner node.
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

/// Abstract secure key store for a mobile device ES256 secret (OS keychain or `0600` file).
pub trait DeviceKeyStore: Send + Sync {
    fn load(&self) -> Result<Option<Vec<u8>>, String>;
    fn save(&self, secret_bytes: &[u8]) -> Result<(), String>;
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
    fn load(&self) -> Result<Option<Vec<u8>>, String> {
        let meta = match std::fs::symlink_metadata(&self.path) {
            Ok(m) => m,
            Err(_) => return Ok(None),
        };
        if meta.file_type().is_symlink() {
            return Err("device key file must not be a symlink".to_owned());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            if meta.permissions().mode() & 0o077 != 0 {
                return Err("device key file permissions are too permissive".to_owned());
            }
        }
        let raw = std::fs::read_to_string(&self.path)
            .map_err(|e| format!("failed to read device key: {e}"))?;
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        URL_SAFE_NO_PAD
            .decode(trimmed)
            .map(Some)
            .map_err(|_| "invalid device key encoding".to_owned())
    }

    fn save(&self, secret_bytes: &[u8]) -> Result<(), String> {
        let encoded = URL_SAFE_NO_PAD.encode(secret_bytes);
        write_atomic_0600(&self.path, format!("{encoded}\n").as_bytes())
    }
}

/// Mobile ES256 device signing keypair (secret material redacted from `Debug`).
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

/// Compute lowercase hex SHA-256 digest using `ring`.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = ring::digest::digest(&ring::digest::SHA256, bytes);
    digest
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>()
}

/// Parse an uncompressed 65-byte SEC1 P-256 verifying key (base64url no-pad).
pub fn parse_p256_public_key_b64(pubkey_b64: &str) -> Result<VerifyingKey, String> {
    let raw = URL_SAFE_NO_PAD
        .decode(pubkey_b64.trim())
        .map_err(|_| "invalid public key encoding".to_owned())?;
    if raw.len() != 65 || raw[0] != 0x04 {
        return Err("invalid public key length or prefix".to_owned());
    }
    let point =
        EncodedPoint::from_bytes(&raw).map_err(|_| "invalid P-256 public key point".to_owned())?;
    VerifyingKey::from_encoded_point(&point).map_err(|_| "invalid P-256 verifying key".to_owned())
}

/// Verify a signed durable owner receipt against the pinned owner signing key.
pub fn verify_capture_receipt(
    receipt: &SignedCaptureReceipt,
    signing_public_key_b64: &str,
    expected_event_id: &str,
    expected_workspace: &str,
    expected_owner_node: Option<&str>,
    expected_content_sha256: Option<&str>,
) -> Result<(), String> {
    if receipt.event_id != expected_event_id {
        return Err("receipt event_id mismatch".to_owned());
    }
    if receipt.workspace != expected_workspace {
        return Err("receipt workspace mismatch".to_owned());
    }
    if let Some(node) = expected_owner_node
        && receipt.owner_node != node
    {
        return Err("receipt owner_node mismatch".to_owned());
    }
    if let Some(sha) = expected_content_sha256
        && receipt.content_sha256 != sha
    {
        return Err("receipt content_sha256 mismatch".to_owned());
    }
    let vk = parse_p256_public_key_b64(signing_public_key_b64)?;
    let sig_raw = URL_SAFE_NO_PAD
        .decode(receipt.signature_b64.trim())
        .map_err(|_| "invalid receipt signature encoding".to_owned())?;
    if sig_raw.len() != 64 {
        return Err("invalid receipt signature length".to_owned());
    }
    let sig =
        Signature::from_slice(&sig_raw).map_err(|_| "invalid receipt signature".to_owned())?;
    let msg = receipt_signing_message(
        &receipt.event_id,
        &receipt.workspace,
        &receipt.owner_node,
        receipt.revision,
        &receipt.content_sha256,
        receipt.issued_at_unix,
    );
    vk.verify(&msg, &sig)
        .map_err(|_| "receipt signature verification failed".to_owned())
}

impl DeviceSigningKeypair {
    #[must_use]
    pub fn generate() -> Self {
        Self {
            signing: SigningKey::random(&mut OsRng),
        }
    }

    pub fn load_or_create(store: &dyn DeviceKeyStore) -> Result<Self, String> {
        if let Some(bytes) = store.load()? {
            let signing = SigningKey::from_slice(&bytes)
                .map_err(|_| "invalid persisted device secret key".to_owned())?;
            return Ok(Self { signing });
        }
        let kp = Self::generate();
        store.save(&kp.signing.to_bytes())?;
        Ok(kp)
    }

    #[must_use]
    pub fn public_key_b64(&self) -> String {
        URL_SAFE_NO_PAD.encode(
            self.signing
                .verifying_key()
                .to_encoded_point(false)
                .as_bytes(),
        )
    }

    #[must_use]
    pub fn sign_exchange_proof(
        &self,
        code: &str,
        workspace: &str,
        timestamp_unix: u64,
        nonce: &str,
    ) -> String {
        let code_sha256 = sha256_hex(code.trim().as_bytes());
        let msg = exchange_pop_message(&code_sha256, workspace, timestamp_unix, nonce);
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

    /// Sign a test receipt (used in unit tests to act as an owner signing key).
    #[cfg(test)]
    pub(crate) fn sign_test_receipt(
        &self,
        event_id: &str,
        workspace: &str,
        owner_node: &str,
        revision: u64,
        content_sha256: &str,
        issued_at_unix: u64,
    ) -> SignedCaptureReceipt {
        let msg = receipt_signing_message(
            event_id,
            workspace,
            owner_node,
            revision,
            content_sha256,
            issued_at_unix,
        );
        let sig: Signature = self.signing.sign(&msg);
        SignedCaptureReceipt {
            event_id: event_id.to_owned(),
            workspace: workspace.to_owned(),
            owner_node: owner_node.to_owned(),
            revision,
            content_sha256: content_sha256.to_owned(),
            issued_at_unix,
            signature_b64: URL_SAFE_NO_PAD.encode(sig.to_bytes()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn device_key_store_persists_0600_and_verifies_signed_receipts() {
        let dir = tempdir().unwrap();
        let store = FileDeviceKeyStore::new(dir.path().join("device.key"));
        let k1 = DeviceSigningKeypair::load_or_create(&store).unwrap();
        let k2 = DeviceSigningKeypair::load_or_create(&store).unwrap();
        assert_eq!(k1.public_key_b64(), k2.public_key_b64());
        assert!(!format!("{k1:?}").contains("signing_secret"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(store.path())
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }

        let owner = DeviceSigningKeypair::generate();
        let r = owner.sign_test_receipt(
            "evt-1",
            "personal",
            "node-abc",
            3,
            "deadbeef",
            1_700_000_000,
        );
        verify_capture_receipt(
            &r,
            &owner.public_key_b64(),
            "evt-1",
            "personal",
            Some("node-abc"),
            Some("deadbeef"),
        )
        .unwrap();
        assert!(
            verify_capture_receipt(
                &r,
                &owner.public_key_b64(),
                "evt-1",
                "work",
                Some("node-abc"),
                Some("deadbeef"),
            )
            .is_err()
        );
        assert!(
            verify_capture_receipt(
                &r,
                &k1.public_key_b64(),
                "evt-1",
                "personal",
                Some("node-abc"),
                Some("deadbeef"),
            )
            .is_err()
        );
    }
}
