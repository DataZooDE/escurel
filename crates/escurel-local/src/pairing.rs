//! Single-use, short-lived (120 s) pairing codes backed by SHA-256 hashes in
//! `<data_dir>/pairing-codes.json` (`0600` inside a `0700` directory).
//!
//! Replaces permanent bearer tokens inside `escurel://pair?...` QR payloads.
//! Plaintext pairing codes are never written to disk, logged, or formatted via
//! `Debug`, and every code may be exchanged at most once before expiry.

#![forbid(unsafe_code)]

use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::companion_token::{
    CompanionTokenError, CompanionTokenRecord, CompanionTokenStore,
    SHORT_LIVED_COMPANION_TOKEN_TTL_SECS, validate_workspace_grant,
};
use crate::fs::{acquire_guard_lock, ct_eq, random_hex, sha256_hex, write_secret_0600};
use crate::token::{TokenError, generate_hex_token, verify_token_permissions};

/// Default filename under `<data_dir>` for single-use pairing code hashes.
pub const PAIRING_CODES_FILE: &str = "pairing-codes.json";

/// Default lifetime of a single-use QR pairing code (seconds).
pub const DEFAULT_PAIRING_CODE_TTL_SECS: u64 = 120;

/// Maximum permitted pairing code lifetime (seconds).
pub const MAX_PAIRING_CODE_TTL_SECS: u64 = 600;

/// Retention window after expiry/consumption so recent stale scans return a
/// clear `Expired` / `AlreadyUsed` error instead of generic `InvalidCode`.
const EXPIRED_RETENTION_SECS: u64 = 3600;

/// Hard upper bound on persisted pairing code entries.
const MAX_STORED_PAIRING_CODES: usize = 64;

const PAIRING_STORE_VERSION: u32 = 1;

/// Return `<data_dir>/pairing-codes.json`.
#[must_use]
pub fn default_pairing_codes_path(data_dir: &Path) -> PathBuf {
    data_dir.join(PAIRING_CODES_FILE)
}

/// Resolve the shared `pairing-codes.json` path consistently with
/// [`crate::companion_token_store_path`].
#[must_use]
pub fn pairing_code_store_path(local_token_file: Option<&Path>, data_dir: &Path) -> PathBuf {
    let parent_dir = local_token_file
        .and_then(Path::parent)
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(data_dir);
    default_pairing_codes_path(parent_dir)
}

/// Current Unix timestamp in whole seconds.
#[must_use]
pub fn current_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Errors returned while issuing or exchanging single-use pairing codes.
#[derive(Debug, Error)]
pub enum PairingExchangeError {
    #[error("pairing code is invalid")]
    InvalidCode,
    #[error("pairing code has expired; generate a new QR code on your desktop")]
    Expired,
    #[error("pairing code has already been used; generate a new QR code on your desktop")]
    AlreadyUsed,
    #[error("pairing code is scoped to workspace `{actual}`, not `{expected}`")]
    WrongWorkspace { expected: String, actual: String },
    #[error(transparent)]
    Store(#[from] CompanionTokenError),
    #[error(transparent)]
    Permission(#[from] TokenError),
    #[error("failed to access pairing code store at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to parse pairing code store at {path}: {source}")]
    Parse {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("failed to serialize pairing code store: {source}")]
    Serialize {
        #[source]
        source: serde_json::Error,
    },
    #[error("invalid pairing code parameter: {0}")]
    InvalidInput(&'static str),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PairingCodeFile {
    version: u32,
    codes: Vec<PairingCodeRecord>,
}

/// Fairyfly 6-state pairing lifecycle exposed to the desktop UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PairingState {
    Ready,
    Scanned,
    Confirming,
    Paired,
    Expired,
    Failed,
}

/// Hash-free status snapshot safe to expose to the admin desktop UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingStatusSnapshot {
    pub id: String,
    pub label: String,
    pub workspace: String,
    pub state: PairingState,
    pub created_at_unix: u64,
    pub expires_at_unix: u64,
    pub remaining_secs: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failed_reason: Option<String>,
}

/// Persisted single-use pairing code record. Only the SHA-256 hex digest is stored.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingCodeRecord {
    pub id: String,
    pub label: String,
    pub workspace: String,
    pub code_sha256: String,
    pub created_at_unix: u64,
    pub expires_at_unix: u64,
    #[serde(default)]
    pub scanned_at_unix: Option<u64>,
    #[serde(default)]
    pub confirming_at_unix: Option<u64>,
    #[serde(default)]
    pub consumed_at_unix: Option<u64>,
    #[serde(default)]
    pub failed_reason: Option<String>,
}

impl std::fmt::Debug for PairingCodeRecord {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PairingCodeRecord")
            .field("id", &self.id)
            .field("label", &self.label)
            .field("workspace", &self.workspace)
            .field("code_sha256", &"[REDACTED]")
            .field("created_at_unix", &self.created_at_unix)
            .field("expires_at_unix", &self.expires_at_unix)
            .field("consumed_at_unix", &self.consumed_at_unix)
            .finish()
    }
}

/// On-disk JSON store for single-use, expiring pairing codes.
#[derive(Debug, Clone)]
pub struct PairingCodeStore {
    path: PathBuf,
}

impl PairingCodeStore {
    #[must_use]
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Issue a single-use pairing code valid for [`DEFAULT_PAIRING_CODE_TTL_SECS`] (120 s).
    pub fn issue(
        &self,
        label: &str,
        workspace: &str,
    ) -> Result<(PairingCodeRecord, String), PairingExchangeError> {
        self.issue_with_ttl_at(
            label,
            workspace,
            DEFAULT_PAIRING_CODE_TTL_SECS,
            current_unix_secs(),
        )
    }

    /// Issue a single-use pairing code with explicit TTL and timestamp (deterministic tests).
    pub fn issue_with_ttl_at(
        &self,
        label: &str,
        workspace: &str,
        ttl_secs: u64,
        now_unix: u64,
    ) -> Result<(PairingCodeRecord, String), PairingExchangeError> {
        let label = label.trim();
        if label.is_empty() {
            return Err(PairingExchangeError::InvalidInput(
                "label must not be empty",
            ));
        }
        if label.chars().any(char::is_control) {
            return Err(PairingExchangeError::InvalidInput(
                "label must not contain control characters",
            ));
        }
        let workspace = validate_workspace_grant(workspace)?;
        if ttl_secs == 0 || ttl_secs > MAX_PAIRING_CODE_TTL_SECS {
            return Err(PairingExchangeError::InvalidInput(
                "ttl_secs must be between 1 and 600 seconds",
            ));
        }

        let _guard = self.acquire_guard()?;
        let mut records = self.load_records()?;
        prune_records(&mut records, now_unix);

        let plaintext = generate_hex_token();
        let record = PairingCodeRecord {
            id: random_hex(8),
            label: label.to_owned(),
            workspace: workspace.to_owned(),
            code_sha256: sha256_hex(&plaintext),
            created_at_unix: now_unix,
            expires_at_unix: now_unix.saturating_add(ttl_secs),
            scanned_at_unix: None,
            confirming_at_unix: None,
            consumed_at_unix: None,
            failed_reason: None,
        };
        records.push(record.clone());
        if records.len() > MAX_STORED_PAIRING_CODES {
            let overflow = records.len() - MAX_STORED_PAIRING_CODES;
            records.drain(0..overflow);
        }
        self.save_records(&records)?;
        Ok((record, plaintext))
    }

    /// Atomically consume a single-use pairing code and mint a scoped, expiring
    /// companion device token in `companion_store`.
    pub fn exchange(
        &self,
        code: &str,
        companion_store: &CompanionTokenStore,
        device_label: Option<&str>,
        expected_workspace: Option<&str>,
    ) -> Result<(CompanionTokenRecord, String), PairingExchangeError> {
        self.exchange_at(
            code,
            companion_store,
            device_label,
            expected_workspace,
            current_unix_secs(),
        )
    }

    /// Deterministic variant of [`Self::exchange`] accepting `now_unix`.
    pub fn exchange_at(
        &self,
        code: &str,
        companion_store: &CompanionTokenStore,
        device_label: Option<&str>,
        expected_workspace: Option<&str>,
        now_unix: u64,
    ) -> Result<(CompanionTokenRecord, String), PairingExchangeError> {
        self.exchange_with_proof_at(
            code,
            companion_store,
            device_label,
            expected_workspace,
            None,
            now_unix,
        )
    }

    /// Exchange a single-use pairing code with optional ES256 device proof-of-possession
    /// `(device_pubkey_b64, pop_timestamp_unix, pop_nonce, pop_signature_b64)`.
    /// Key-bound exchanges issue a short-lived (1 hour) refreshable device token.
    pub fn exchange_with_proof_at(
        &self,
        code: &str,
        companion_store: &CompanionTokenStore,
        device_label: Option<&str>,
        expected_workspace: Option<&str>,
        device_pop: Option<(&str, u64, &str, &str)>,
        now_unix: u64,
    ) -> Result<(CompanionTokenRecord, String), PairingExchangeError> {
        let candidate = code.trim();
        if candidate.is_empty() || candidate.len() > 256 {
            return Err(PairingExchangeError::InvalidCode);
        }
        if candidate
            .chars()
            .any(|c| c.is_whitespace() || c.is_control())
        {
            return Err(PairingExchangeError::InvalidCode);
        }

        let _guard = self.acquire_guard()?;
        let mut records = self.load_records()?;
        let digest = sha256_hex(candidate);

        // Constant-time scan over every record without short-circuiting.
        let mut matched_idx: Option<usize> = None;
        for (idx, rec) in records.iter().enumerate() {
            if ct_eq(digest.as_bytes(), rec.code_sha256.as_bytes()) && matched_idx.is_none() {
                matched_idx = Some(idx);
            }
        }
        let Some(idx) = matched_idx else {
            return Err(PairingExchangeError::InvalidCode);
        };

        let rec = &records[idx];
        if rec.consumed_at_unix.is_some() {
            return Err(PairingExchangeError::AlreadyUsed);
        }
        if now_unix >= rec.expires_at_unix {
            return Err(PairingExchangeError::Expired);
        }
        if let Some(expected) = expected_workspace {
            let expected = expected.trim();
            if rec.workspace != expected {
                return Err(PairingExchangeError::WrongWorkspace {
                    expected: expected.to_owned(),
                    actual: rec.workspace.clone(),
                });
            }
        }

        if let Some((pubkey_b64, pop_ts, pop_nonce, pop_sig)) = device_pop {
            records[idx].confirming_at_unix = Some(now_unix);
            if let Err(err) = crate::device_auth::verify_exchange_proof(
                pubkey_b64,
                &digest,
                &records[idx].workspace,
                pop_ts,
                pop_nonce,
                pop_sig,
                now_unix,
            ) {
                records[idx].failed_reason = Some(err.to_string());
                self.save_records(&records)?;
                return Err(PairingExchangeError::InvalidInput(
                    "invalid device proof-of-possession",
                ));
            }
        }

        let pairing_id = records[idx].id.clone();
        let workspace = records[idx].workspace.clone();
        let label = device_label
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
            .unwrap_or(&records[idx].label)
            .to_owned();

        // Mark consumed and persist BEFORE minting the companion token so a
        // crash or concurrent request can never redeem the same code twice.
        records[idx].consumed_at_unix = Some(now_unix);
        records[idx].failed_reason = None;
        prune_records(&mut records, now_unix);
        self.save_records(&records)?;

        let issued = if let Some((pubkey_b64, _, _, _)) = device_pop {
            companion_store.issue_key_bound_with_id_ttl_at(
                &pairing_id,
                &label,
                &workspace,
                pubkey_b64,
                SHORT_LIVED_COMPANION_TOKEN_TTL_SECS,
                now_unix,
            )?
        } else {
            companion_store.issue_with_id(&pairing_id, &label, &workspace)?
        };
        Ok(issued)
    }

    /// Transition a pending pairing code from `Ready` -> `Scanned` without consuming it.
    pub fn claim(
        &self,
        code: &str,
        expected_workspace: Option<&str>,
        now_unix: u64,
    ) -> Result<PairingStatusSnapshot, PairingExchangeError> {
        let candidate = code.trim();
        if candidate.is_empty() || candidate.len() > 256 {
            return Err(PairingExchangeError::InvalidCode);
        }
        let _guard = self.acquire_guard()?;
        let mut records = self.load_records()?;
        let digest = sha256_hex(candidate);
        let mut matched_idx: Option<usize> = None;
        for (idx, rec) in records.iter().enumerate() {
            if ct_eq(digest.as_bytes(), rec.code_sha256.as_bytes()) && matched_idx.is_none() {
                matched_idx = Some(idx);
            }
        }
        let Some(idx) = matched_idx else {
            return Err(PairingExchangeError::InvalidCode);
        };
        if records[idx].consumed_at_unix.is_some() {
            return Err(PairingExchangeError::AlreadyUsed);
        }
        if now_unix >= records[idx].expires_at_unix {
            return Err(PairingExchangeError::Expired);
        }
        if let Some(expected) = expected_workspace {
            let expected = expected.trim();
            if records[idx].workspace != expected {
                return Err(PairingExchangeError::WrongWorkspace {
                    expected: expected.to_owned(),
                    actual: records[idx].workspace.clone(),
                });
            }
        }
        if records[idx].scanned_at_unix.is_none() {
            records[idx].scanned_at_unix = Some(now_unix);
            self.save_records(&records)?;
        }
        Ok(snapshot_for(&records[idx], now_unix))
    }

    /// Return the current 6-state pairing status snapshot for `id` (never exposes secrets).
    pub fn status(&self, id: &str, now_unix: u64) -> Option<PairingStatusSnapshot> {
        let records = self.load_records().ok()?;
        records
            .iter()
            .find(|r| r.id == id.trim())
            .map(|r| snapshot_for(r, now_unix))
    }

    /// Cancel a pending (unconsumed) pairing code matching `id`.
    pub fn cancel(&self, id: &str) -> Result<bool, PairingExchangeError> {
        let target = id.trim();
        if target.is_empty() {
            return Err(PairingExchangeError::InvalidInput("id must not be empty"));
        }
        if std::fs::symlink_metadata(&self.path).is_err() {
            return Ok(false);
        }
        let _guard = self.acquire_guard()?;
        let mut records = self.load_records()?;
        let before = records.len();
        records.retain(|r| r.id != target);
        if records.len() == before {
            return Ok(false);
        }
        self.save_records(&records)?;
        Ok(true)
    }

    /// Cancel all pending pairing codes.
    pub fn cancel_all(&self) -> Result<usize, PairingExchangeError> {
        if std::fs::symlink_metadata(&self.path).is_err() {
            return Ok(0);
        }
        let _guard = self.acquire_guard()?;
        let records = self.load_records()?;
        let removed = records.len();
        self.save_records(&[])?;
        Ok(removed)
    }

    fn acquire_guard(&self) -> Result<File, PairingExchangeError> {
        let (file, _guard_path) =
            acquire_guard_lock(&self.path).map_err(|source| PairingExchangeError::Io {
                path: self.path.clone(),
                source,
            })?;
        Ok(file)
    }

    fn load_records(&self) -> Result<Vec<PairingCodeRecord>, PairingExchangeError> {
        if std::fs::symlink_metadata(&self.path).is_err() {
            return Ok(Vec::new());
        }
        verify_token_permissions(&self.path)?;
        let raw =
            std::fs::read_to_string(&self.path).map_err(|source| PairingExchangeError::Io {
                path: self.path.clone(),
                source,
            })?;
        if raw.trim().is_empty() {
            return Ok(Vec::new());
        }
        let parsed: PairingCodeFile =
            serde_json::from_str(&raw).map_err(|source| PairingExchangeError::Parse {
                path: self.path.clone(),
                source,
            })?;
        Ok(parsed.codes)
    }

    fn save_records(&self, records: &[PairingCodeRecord]) -> Result<(), PairingExchangeError> {
        let payload = PairingCodeFile {
            version: PAIRING_STORE_VERSION,
            codes: records.to_vec(),
        };
        let encoded = serde_json::to_string_pretty(&payload)
            .map_err(|source| PairingExchangeError::Serialize { source })?;
        write_secret_0600(&self.path, &format!("{encoded}\n")).map_err(|source| {
            PairingExchangeError::Io {
                path: self.path.clone(),
                source,
            }
        })
    }
}

fn snapshot_for(rec: &PairingCodeRecord, now_unix: u64) -> PairingStatusSnapshot {
    let remaining_secs = rec.expires_at_unix.saturating_sub(now_unix);
    let state = if rec.consumed_at_unix.is_some() {
        PairingState::Paired
    } else if now_unix >= rec.expires_at_unix {
        PairingState::Expired
    } else if rec.failed_reason.is_some() {
        PairingState::Failed
    } else if rec.confirming_at_unix.is_some() {
        PairingState::Confirming
    } else if rec.scanned_at_unix.is_some() {
        PairingState::Scanned
    } else {
        PairingState::Ready
    };
    PairingStatusSnapshot {
        id: rec.id.clone(),
        label: rec.label.clone(),
        workspace: rec.workspace.clone(),
        state,
        created_at_unix: rec.created_at_unix,
        expires_at_unix: rec.expires_at_unix,
        remaining_secs,
        failed_reason: rec.failed_reason.clone(),
    }
}

fn prune_records(records: &mut Vec<PairingCodeRecord>, now_unix: u64) {
    records.retain(|r| {
        let retention_end = r
            .consumed_at_unix
            .unwrap_or(r.expires_at_unix)
            .max(r.expires_at_unix)
            .saturating_add(EXPIRED_RETENTION_SECS);
        now_unix < retention_end
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::companion_token::default_companion_tokens_path;
    use crate::fs::create_dir_0700;

    #[test]
    fn single_use_code_exchanges_once_then_rejects_reuse_expiry_and_wrong_workspace() {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path().join("data");
        create_dir_0700(&dir).unwrap();
        let pairing = PairingCodeStore::new(default_pairing_codes_path(&dir));
        let companions = CompanionTokenStore::new(default_companion_tokens_path(&dir));

        // Invalid workspaces rejected at issue time.
        assert!(pairing.issue("Phone", "").is_err());
        assert!(pairing.issue("Phone", "*").is_err());

        let t0 = 1_700_000_000u64;
        let (rec, code) = pairing
            .issue_with_ttl_at("iPhone", "personal", DEFAULT_PAIRING_CODE_TTL_SECS, t0)
            .unwrap();
        assert_eq!(rec.expires_at_unix, t0 + 120);
        assert!(!format!("{rec:?}").contains(&rec.code_sha256));

        // Plaintext code never written to disk.
        let disk = std::fs::read_to_string(pairing.path()).unwrap();
        assert!(!disk.contains(&code));
        assert!(disk.contains(&rec.code_sha256));

        // Wrong workspace refused without burning the code.
        let err = pairing
            .exchange_at(&code, &companions, None, Some("work"), t0 + 10)
            .unwrap_err();
        assert!(matches!(err, PairingExchangeError::WrongWorkspace { .. }));

        // Invalid code refused.
        let err = pairing
            .exchange_at("deadbeef", &companions, None, Some("personal"), t0 + 10)
            .unwrap_err();
        assert!(matches!(err, PairingExchangeError::InvalidCode));

        // First valid exchange succeeds and returns a scoped, expiring companion token.
        let (tok_rec, plain_tok) = pairing
            .exchange_at(
                &code,
                &companions,
                Some("My iPhone 16"),
                Some("personal"),
                t0 + 11,
            )
            .unwrap();
        assert_eq!(tok_rec.id, rec.id, "exchanged token must reuse pairing id");
        assert_eq!(tok_rec.label, "My iPhone 16");
        assert_eq!(tok_rec.workspace, "personal");
        assert!(companions.verify(&plain_tok).is_some());

        // Photographed / reused QR code fails cleanly.
        let err = pairing
            .exchange_at(&code, &companions, None, Some("personal"), t0 + 12)
            .unwrap_err();
        assert!(matches!(err, PairingExchangeError::AlreadyUsed));

        // Expired QR code fails cleanly.
        let (_exp_rec, exp_code) = pairing
            .issue_with_ttl_at("iPad", "personal", DEFAULT_PAIRING_CODE_TTL_SECS, t0)
            .unwrap();
        let err = pairing
            .exchange_at(&exp_code, &companions, None, Some("personal"), t0 + 120)
            .unwrap_err();
        assert!(matches!(err, PairingExchangeError::Expired));

        // Cancelling a pending code prevents subsequent exchange; cancel_all clears remaining.
        let (pending_rec, pending_code) = pairing
            .issue_with_ttl_at("Pending", "personal", DEFAULT_PAIRING_CODE_TTL_SECS, t0)
            .unwrap();
        assert!(pairing.cancel(&pending_rec.id).unwrap());
        assert!(!pairing.cancel(&pending_rec.id).unwrap());
        assert!(matches!(
            pairing.exchange_at(&pending_code, &companions, None, Some("personal"), t0 + 5),
            Err(PairingExchangeError::InvalidCode)
        ));
        let (_p2, p2_code) = pairing
            .issue_with_ttl_at("Pending2", "personal", DEFAULT_PAIRING_CODE_TTL_SECS, t0)
            .unwrap();
        assert!(pairing.cancel_all().unwrap() >= 1);
        assert!(matches!(
            pairing.exchange_at(&p2_code, &companions, None, Some("personal"), t0 + 5),
            Err(PairingExchangeError::InvalidCode)
        ));
    }

    #[test]
    fn six_state_pairing_lifecycle_and_pop_exchange() {
        use crate::device_auth::DeviceSigningKeypair;
        use crate::fs::sha256_hex;

        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path().join("data");
        create_dir_0700(&dir).unwrap();
        let pairing = PairingCodeStore::new(default_pairing_codes_path(&dir));
        let companions = CompanionTokenStore::new(default_companion_tokens_path(&dir));
        let dev = DeviceSigningKeypair::generate();
        let t0 = 1_700_000_000u64;

        let (rec, code) = pairing
            .issue_with_ttl_at("Pixel 9", "personal", 120, t0)
            .unwrap();
        let st = pairing.status(&rec.id, t0 + 5).unwrap();
        assert_eq!(st.state, PairingState::Ready);
        assert_eq!(st.remaining_secs, 115);

        // Claim on wrong workspace fails with WrongWorkspace without advancing state.
        assert!(matches!(
            pairing.claim(&code, Some("work"), t0 + 9),
            Err(PairingExchangeError::WrongWorkspace { .. })
        ));
        assert_eq!(
            pairing.status(&rec.id, t0 + 9).unwrap().state,
            PairingState::Ready
        );

        // Claim moves Ready -> Scanned without burning the code.
        let claimed = pairing.claim(&code, Some("personal"), t0 + 10).unwrap();
        assert_eq!(claimed.id, rec.id);
        assert_eq!(
            pairing.status(&rec.id, t0 + 10).unwrap().state,
            PairingState::Scanned
        );

        // Bad PoP fails without permanently burning the code unless wrong sig recorded.
        let bad_sig = dev.sign_exchange_proof("wrong-hash", "personal", t0 + 12, "n1");
        assert!(
            pairing
                .exchange_with_proof_at(
                    &code,
                    &companions,
                    Some("Pixel 9"),
                    Some("personal"),
                    Some((&dev.public_key_b64(), t0 + 12, "n1", &bad_sig)),
                    t0 + 12,
                )
                .is_err()
        );

        // Valid PoP transitions to Paired and issues a short-lived (1h) key-bound token.
        let good_sig = dev.sign_exchange_proof(&sha256_hex(&code), "personal", t0 + 15, "n2");
        let (tok_rec, _plain) = pairing
            .exchange_with_proof_at(
                &code,
                &companions,
                Some("Pixel 9"),
                Some("personal"),
                Some((&dev.public_key_b64(), t0 + 15, "n2", &good_sig)),
                t0 + 15,
            )
            .unwrap();
        assert_eq!(
            tok_rec.device_pubkey_b64.as_deref(),
            Some(dev.public_key_b64().as_str())
        );
        assert_eq!(tok_rec.expires_at_unix, t0 + 15 + 3600);
        assert_eq!(
            pairing.status(&rec.id, t0 + 16).unwrap().state,
            PairingState::Paired
        );

        // Unscanned code past TTL reports Expired.
        let (exp_rec, _exp_code) = pairing
            .issue_with_ttl_at("Old", "personal", 120, t0)
            .unwrap();
        let st_exp = pairing.status(&exp_rec.id, t0 + 120).unwrap();
        assert_eq!(st_exp.state, PairingState::Expired);
        assert_eq!(st_exp.remaining_secs, 0);
    }
}
