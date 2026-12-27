//! Revocable mobile companion bearer tokens backed by SHA-256 hashes in a
//! `0600` JSON file inside a `0700` parent directory.
//!
//! Zero plaintext companion tokens are ever written to disk, logged, or
//! formatted via `Debug`.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::fs::{
    acquire_guard_lock, create_dir_0700, ct_eq, random_hex, sha256_hex, write_secret_0600,
};
use crate::lock::utc_rfc3339_now;
use crate::pairing::current_unix_secs;
use crate::token::{TokenError, generate_hex_token, verify_token_permissions};

/// Default filename under `<data_dir>` for companion token hashes.
pub const COMPANION_TOKENS_FILE: &str = "companion-tokens.json";

/// Default companion token lifetime (90 days for legacy bearer-only tokens).
pub const DEFAULT_COMPANION_TOKEN_TTL_SECS: u64 = 90 * 24 * 60 * 60;

/// Short-lived token lifetime for ES256 key-bound companion devices (1 hour).
pub const SHORT_LIVED_COMPANION_TOKEN_TTL_SECS: u64 = 3600;

/// Maximum number of recent refresh nonces retained per device record.
const MAX_USED_REFRESH_NONCES: usize = 64;

/// Schema version stored in `companion-tokens.json`.
const COMPANION_STORE_VERSION: u32 = 1;

/// Role granted to a paired companion device. Intentionally non-admin.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompanionRole {
    /// Standard scoped mobile companion device (capture + read within one workspace; never admin).
    #[default]
    Device,
}

impl CompanionRole {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Device => "device",
        }
    }
}

/// Result of checking a candidate companion bearer token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenCheck {
    Valid(CompanionTokenRecord),
    Expired,
    Invalid,
}

/// Validate an explicit single-workspace grant for a companion token or pairing code.
/// Unconditionally rejects empty, wildcard/glob (`*`, `?`, `[`, `]`), path traversal,
/// whitespace, and control characters.
pub fn validate_workspace_grant(workspace: &str) -> Result<&str, CompanionTokenError> {
    let ws = workspace.trim();
    if ws.is_empty() {
        return Err(CompanionTokenError::InvalidInput(
            "workspace must not be empty",
        ));
    }
    if ws.contains('*') || ws.contains('?') || ws.contains('[') || ws.contains(']') {
        return Err(CompanionTokenError::InvalidInput(
            "wildcard workspace grants are forbidden",
        ));
    }
    if ws == "." || ws == ".." || ws.contains('/') || ws.contains('\\') {
        return Err(CompanionTokenError::InvalidInput(
            "workspace must be a single name without path separators",
        ));
    }
    if ws.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(CompanionTokenError::InvalidInput(
            "workspace must not contain whitespace or control characters",
        ));
    }
    Ok(ws)
}

/// Return `<data_dir>/companion-tokens.json`.
#[must_use]
pub fn default_companion_tokens_path(data_dir: &Path) -> PathBuf {
    data_dir.join(COMPANION_TOKENS_FILE)
}

/// Resolve the shared `companion-tokens.json` path consistently across
/// `escurel-server` and `escurel-cli`: uses the parent directory of
/// `local_token_file` when provided with a non-empty parent, else `data_dir`.
#[must_use]
pub fn companion_token_store_path(local_token_file: Option<&Path>, data_dir: &Path) -> PathBuf {
    let parent_dir = local_token_file
        .and_then(Path::parent)
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(data_dir);
    default_companion_tokens_path(parent_dir)
}

/// Errors returned while loading, issuing, listing, or revoking companion tokens.
#[derive(Debug, Error)]
pub enum CompanionTokenError {
    #[error(transparent)]
    Permission(#[from] TokenError),
    #[error("failed to access companion token store at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to parse companion token store at {path}: {source}")]
    Parse {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("failed to serialize companion token store: {source}")]
    Serialize {
        #[source]
        source: serde_json::Error,
    },
    #[error("invalid companion token parameter: {0}")]
    InvalidInput(&'static str),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CompanionTokenFile {
    version: u32,
    tokens: Vec<CompanionTokenRecord>,
}

/// Timestamped refresh PoP nonce retained for the entire ±300s skew window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsedRefreshNonce {
    pub nonce: String,
    pub timestamp_unix: u64,
}

/// Persisted companion token record. Only the SHA-256 hex digest is stored.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionTokenRecord {
    pub id: String,
    pub label: String,
    pub token_sha256: String,
    pub workspace: String,
    pub created_at_rfc3339: String,
    /// Unix expiry timestamp (seconds). Missing / `0` in legacy records fails closed as expired.
    #[serde(default)]
    pub expires_at_unix: u64,
    #[serde(default)]
    pub role: CompanionRole,
    /// Optional base64url uncompressed SEC1 P-256 public key bound to this device.
    #[serde(default)]
    pub device_pubkey_b64: Option<String>,
    /// Unexpired refresh PoP nonces (pruned only after leaving ±300s skew window;
    /// fails closed if full rather than evicting unexpired nonces).
    #[serde(default)]
    pub used_nonces: Vec<UsedRefreshNonce>,
}

impl std::fmt::Debug for CompanionTokenRecord {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CompanionTokenRecord")
            .field("id", &self.id)
            .field("label", &self.label)
            .field("token_sha256", &"[REDACTED]")
            .field("workspace", &self.workspace)
            .field("created_at_rfc3339", &self.created_at_rfc3339)
            .field("expires_at_unix", &self.expires_at_unix)
            .field("role", &self.role)
            .field("key_bound", &self.device_pubkey_b64.is_some())
            .finish()
    }
}

impl CompanionTokenRecord {
    /// Return a hash-free summary safe for display and JSON status output.
    #[must_use]
    pub fn summary(&self) -> CompanionTokenSummary {
        CompanionTokenSummary {
            id: self.id.clone(),
            label: self.label.clone(),
            workspace: self.workspace.clone(),
            created_at_rfc3339: self.created_at_rfc3339.clone(),
            expires_at_unix: self.expires_at_unix,
            role: self.role,
        }
    }

    /// Return `true` when this token is explicitly scoped to `workspace`.
    /// Empty or wildcard (`"*"`) grants are unconditionally rejected.
    #[must_use]
    pub fn allows_workspace(&self, workspace: &str) -> bool {
        let Ok(granted) = validate_workspace_grant(&self.workspace) else {
            return false;
        };
        let target = workspace.trim();
        !target.is_empty() && granted == target
    }

    /// Return `true` when this token is expired at `now_unix` (seconds).
    /// A missing or zero `expires_at_unix` is always treated as expired.
    #[must_use]
    pub fn is_expired_at(&self, now_unix: u64) -> bool {
        self.expires_at_unix == 0 || now_unix >= self.expires_at_unix
    }

    /// Return `true` when this token has expired relative to system time.
    #[must_use]
    pub fn is_expired(&self) -> bool {
        self.is_expired_at(current_unix_secs())
    }
}

/// Public, hash-free summary of a paired companion token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionTokenSummary {
    pub id: String,
    pub label: String,
    pub workspace: String,
    pub created_at_rfc3339: String,
    #[serde(default)]
    pub expires_at_unix: u64,
    #[serde(default)]
    pub role: CompanionRole,
}

/// On-disk JSON store for revocable companion tokens.
#[derive(Debug, Clone)]
pub struct CompanionTokenStore {
    path: PathBuf,
}

impl CompanionTokenStore {
    #[must_use]
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Issue a new 32-byte cryptographic hex token with default expiry (90 days),
    /// persist its SHA-256 digest atomically (`0600`), and return `(record, plaintext_once)`.
    pub fn issue(
        &self,
        label: &str,
        workspace: &str,
    ) -> Result<(CompanionTokenRecord, String), CompanionTokenError> {
        self.issue_with_ttl_at(
            label,
            workspace,
            DEFAULT_COMPANION_TOKEN_TTL_SECS,
            current_unix_secs(),
        )
    }

    /// Issue a companion token with an explicit TTL in seconds.
    pub fn issue_with_ttl(
        &self,
        label: &str,
        workspace: &str,
        ttl_secs: u64,
    ) -> Result<(CompanionTokenRecord, String), CompanionTokenError> {
        self.issue_with_ttl_at(label, workspace, ttl_secs, current_unix_secs())
    }

    /// Issue a companion token with explicit TTL and timestamp (deterministic tests).
    pub fn issue_with_ttl_at(
        &self,
        label: &str,
        workspace: &str,
        ttl_secs: u64,
        now_unix: u64,
    ) -> Result<(CompanionTokenRecord, String), CompanionTokenError> {
        self.issue_with_id_ttl_at(&random_hex(8), label, workspace, ttl_secs, now_unix)
    }

    /// Issue a companion token using an explicit device ID (e.g. reused from a
    /// pairing code so `escurel mobile unpair <id>` works before and after scan).
    pub(crate) fn issue_with_id(
        &self,
        id: &str,
        label: &str,
        workspace: &str,
    ) -> Result<(CompanionTokenRecord, String), CompanionTokenError> {
        self.issue_with_id_ttl_at(
            id,
            label,
            workspace,
            DEFAULT_COMPANION_TOKEN_TTL_SECS,
            current_unix_secs(),
        )
    }

    /// Issue a companion token with explicit ID, TTL, and timestamp.
    pub fn issue_with_id_ttl_at(
        &self,
        id: &str,
        label: &str,
        workspace: &str,
        ttl_secs: u64,
        now_unix: u64,
    ) -> Result<(CompanionTokenRecord, String), CompanionTokenError> {
        self.issue_internal(id, label, workspace, None, ttl_secs, now_unix)
    }

    /// Issue a short-lived ES256 key-bound companion token.
    pub fn issue_key_bound_with_id_ttl_at(
        &self,
        id: &str,
        label: &str,
        workspace: &str,
        device_pubkey_b64: &str,
        ttl_secs: u64,
        now_unix: u64,
    ) -> Result<(CompanionTokenRecord, String), CompanionTokenError> {
        crate::device_auth::parse_p256_public_key_b64(device_pubkey_b64)
            .map_err(|_| CompanionTokenError::InvalidInput("invalid device public key"))?;
        self.issue_internal(
            id,
            label,
            workspace,
            Some(device_pubkey_b64.trim().to_owned()),
            ttl_secs,
            now_unix,
        )
    }

    fn issue_internal(
        &self,
        id: &str,
        label: &str,
        workspace: &str,
        device_pubkey_b64: Option<String>,
        ttl_secs: u64,
        now_unix: u64,
    ) -> Result<(CompanionTokenRecord, String), CompanionTokenError> {
        let id = id.trim();
        if id.is_empty() || id.chars().any(|c| c.is_control() || c.is_whitespace()) {
            return Err(CompanionTokenError::InvalidInput("id must not be empty"));
        }
        let label = label.trim();
        if label.is_empty() {
            return Err(CompanionTokenError::InvalidInput("label must not be empty"));
        }
        if label.chars().any(char::is_control) {
            return Err(CompanionTokenError::InvalidInput(
                "label must not contain control characters",
            ));
        }
        let workspace = validate_workspace_grant(workspace)?;
        if ttl_secs == 0 {
            return Err(CompanionTokenError::InvalidInput(
                "ttl_secs must be greater than zero",
            ));
        }

        let _guard = acquire_guard_lock(&self.path).map_err(|source| CompanionTokenError::Io {
            path: self.path.clone(),
            source,
        })?;
        let mut records = self.load_records()?;
        if records.iter().any(|r| r.id == id) {
            return Err(CompanionTokenError::InvalidInput(
                "companion device id already exists",
            ));
        }
        let plaintext = generate_hex_token();
        let record = CompanionTokenRecord {
            id: id.to_owned(),
            label: label.to_owned(),
            token_sha256: sha256_hex(&plaintext),
            workspace: workspace.to_owned(),
            created_at_rfc3339: utc_rfc3339_now(),
            expires_at_unix: now_unix.saturating_add(ttl_secs),
            role: CompanionRole::Device,
            device_pubkey_b64,
            used_nonces: Vec::new(),
        };
        records.push(record.clone());
        self.save_records(&records)?;
        Ok((record, plaintext))
    }

    /// Refresh a key-bound companion device's short-lived token using an ES256
    /// proof-of-possession signature. Revoking Phone A never affects Phone B.
    #[allow(clippy::too_many_arguments)]
    pub fn refresh_with_proof_at(
        &self,
        device_id: &str,
        workspace: &str,
        timestamp_unix: u64,
        nonce: &str,
        signature_b64: &str,
        ttl_secs: u64,
        now_unix: u64,
    ) -> Result<(CompanionTokenRecord, String), CompanionTokenError> {
        let device_id = device_id.trim();
        let workspace = validate_workspace_grant(workspace)?;
        if device_id.is_empty() || ttl_secs == 0 {
            return Err(CompanionTokenError::InvalidInput(
                "invalid refresh parameters",
            ));
        }
        if !path_exists_or_symlink(&self.path) {
            return Err(CompanionTokenError::InvalidInput(
                "device is revoked or unknown",
            ));
        }
        let _guard = acquire_guard_lock(&self.path).map_err(|source| CompanionTokenError::Io {
            path: self.path.clone(),
            source,
        })?;
        let mut records = self.load_records()?;
        let Some(rec) = records.iter_mut().find(|r| r.id == device_id) else {
            return Err(CompanionTokenError::InvalidInput(
                "device is revoked or unknown",
            ));
        };
        if !rec.allows_workspace(workspace) {
            return Err(CompanionTokenError::InvalidInput("workspace mismatch"));
        }
        let Some(pubkey) = rec.device_pubkey_b64.as_deref() else {
            return Err(CompanionTokenError::InvalidInput(
                "device is not key-bound for token refresh",
            ));
        };
        let nonce_trimmed = nonce.trim();
        rec.used_nonces.retain(|n| {
            n.timestamp_unix
                .saturating_add(crate::device_auth::MAX_POP_CLOCK_SKEW_SECS)
                >= now_unix
        });
        if rec.used_nonces.iter().any(|n| n.nonce == nonce_trimmed) {
            return Err(CompanionTokenError::InvalidInput("refresh nonce replayed"));
        }
        if rec.used_nonces.len() >= MAX_USED_REFRESH_NONCES {
            return Err(CompanionTokenError::InvalidInput(
                "too many unexpired refresh nonces; retry shortly",
            ));
        }
        crate::device_auth::verify_refresh_proof(
            pubkey,
            device_id,
            workspace,
            timestamp_unix,
            nonce_trimmed,
            signature_b64,
            now_unix,
        )
        .map_err(|_| CompanionTokenError::InvalidInput("invalid proof-of-possession"))?;

        let plaintext = generate_hex_token();
        rec.token_sha256 = sha256_hex(&plaintext);
        rec.expires_at_unix = now_unix.saturating_add(ttl_secs);
        rec.used_nonces.push(UsedRefreshNonce {
            nonce: nonce_trimmed.to_owned(),
            timestamp_unix,
        });
        let updated = rec.clone();
        self.save_records(&records)?;
        Ok((updated, plaintext))
    }

    /// List all stored companion token records without hashes.
    pub fn list(&self) -> Result<Vec<CompanionTokenSummary>, CompanionTokenError> {
        Ok(self
            .load_records()?
            .iter()
            .map(CompanionTokenRecord::summary)
            .collect())
    }

    /// Revoke the companion token matching `id`. Returns `true` if a record was removed.
    pub fn revoke(&self, id: &str) -> Result<bool, CompanionTokenError> {
        let target = id.trim();
        if target.is_empty() {
            return Err(CompanionTokenError::InvalidInput("id must not be empty"));
        }
        if !path_exists_or_symlink(&self.path) {
            return Ok(false);
        }
        let _guard = acquire_guard_lock(&self.path).map_err(|source| CompanionTokenError::Io {
            path: self.path.clone(),
            source,
        })?;
        let mut records = self.load_records()?;
        let before = records.len();
        records.retain(|r| r.id != target);
        if records.len() == before {
            return Ok(false);
        }
        self.save_records(&records)?;
        Ok(true)
    }

    /// Revoke all companion tokens. Returns the number of records removed.
    pub fn revoke_all(&self) -> Result<usize, CompanionTokenError> {
        if !path_exists_or_symlink(&self.path) {
            return Ok(0);
        }
        let _guard = acquire_guard_lock(&self.path).map_err(|source| CompanionTokenError::Io {
            path: self.path.clone(),
            source,
        })?;
        let records = self.load_records()?;
        let removed = records.len();
        self.save_records(&[])?;
        Ok(removed)
    }

    /// Verify a candidate bearer token against stored SHA-256 digests in constant time,
    /// rejecting expired tokens.
    #[must_use]
    pub fn verify(&self, candidate: &str) -> Option<CompanionTokenRecord> {
        match self.verify_status(candidate) {
            TokenCheck::Valid(rec) => Some(rec),
            TokenCheck::Expired | TokenCheck::Invalid => None,
        }
    }

    /// Verify a candidate bearer token and distinguish `Expired` from `Invalid`.
    #[must_use]
    pub fn verify_status(&self, candidate: &str) -> TokenCheck {
        let Ok(records) = self.load_records() else {
            return TokenCheck::Invalid;
        };
        verify_records_at(&records, candidate, current_unix_secs())
    }

    fn load_records(&self) -> Result<Vec<CompanionTokenRecord>, CompanionTokenError> {
        load_records_checked(&self.path)
    }

    fn save_records(&self, records: &[CompanionTokenRecord]) -> Result<(), CompanionTokenError> {
        if let Some(parent) = self.path.parent().filter(|p| !p.as_os_str().is_empty()) {
            create_dir_0700(parent).map_err(|source| CompanionTokenError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let payload = CompanionTokenFile {
            version: COMPANION_STORE_VERSION,
            tokens: records.to_vec(),
        };
        let encoded = serde_json::to_string_pretty(&payload)
            .map_err(|source| CompanionTokenError::Serialize { source })?;
        write_secret_0600(&self.path, &format!("{encoded}\n")).map_err(|source| {
            CompanionTokenError::Io {
                path: self.path.clone(),
                source,
            }
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct FileStamp {
    modified: Option<SystemTime>,
    len: u64,
    inode: u64,
}

#[derive(Default)]
struct CachedStore {
    stamp: Option<FileStamp>,
    records: Vec<CompanionTokenRecord>,
}

/// Hot-reloading companion token verifier keyed by file `(mtime, len, inode)`.
pub struct CompanionTokenVerifier {
    path: PathBuf,
    cache: Mutex<CachedStore>,
}

impl std::fmt::Debug for CompanionTokenVerifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CompanionTokenVerifier")
            .field("path", &self.path)
            .finish()
    }
}

impl CompanionTokenVerifier {
    #[must_use]
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            cache: Mutex::new(CachedStore::default()),
        }
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Verify a candidate bearer token, automatically reloading from disk if
    /// the backing file changed since the previous check. Rejects expired tokens.
    #[must_use]
    pub fn verify(&self, candidate: &str) -> Option<CompanionTokenRecord> {
        match self.verify_status(candidate) {
            TokenCheck::Valid(rec) => Some(rec),
            TokenCheck::Expired | TokenCheck::Invalid => None,
        }
    }

    /// Verify a candidate bearer token and distinguish `Expired` from `Invalid`.
    #[must_use]
    pub fn verify_status(&self, candidate: &str) -> TokenCheck {
        self.verify_status_at(candidate, current_unix_secs())
    }

    /// Return `true` when `device_id` is still present, unexpired, and scoped to a
    /// valid non-wildcard workspace in the backing store (hot-reloading cache).
    #[must_use]
    pub fn is_device_active(&self, device_id: &str, now_unix: u64) -> bool {
        let device_id = device_id.trim();
        if device_id.is_empty() {
            return false;
        }
        let Ok(meta) = std::fs::symlink_metadata(&self.path) else {
            if let Ok(mut guard) = self.cache.lock() {
                guard.stamp = None;
                guard.records.clear();
            }
            return false;
        };
        if verify_token_permissions(&self.path).is_err() {
            if let Ok(mut guard) = self.cache.lock() {
                guard.stamp = None;
                guard.records.clear();
            }
            return false;
        }
        let current_stamp = file_stamp(&meta);
        let mut guard = self
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.stamp != Some(current_stamp) {
            match load_records_checked(&self.path) {
                Ok(records) => {
                    guard.stamp = Some(current_stamp);
                    guard.records = records;
                }
                Err(_) => {
                    guard.stamp = None;
                    guard.records.clear();
                    return false;
                }
            }
        }
        guard.records.iter().any(|r| {
            r.id == device_id
                && !r.is_expired_at(now_unix)
                && validate_workspace_grant(&r.workspace).is_ok()
        })
    }

    /// Deterministic variant of [`Self::verify_status`] accepting `now_unix`.
    #[must_use]
    pub fn verify_status_at(&self, candidate: &str, now_unix: u64) -> TokenCheck {
        let candidate = candidate.trim();
        if candidate.is_empty() {
            return TokenCheck::Invalid;
        }
        let meta = match std::fs::symlink_metadata(&self.path) {
            Ok(meta) => meta,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                if let Ok(mut guard) = self.cache.lock() {
                    guard.stamp = None;
                    guard.records.clear();
                }
                return TokenCheck::Invalid;
            }
            Err(_) => {
                if let Ok(mut guard) = self.cache.lock() {
                    guard.stamp = None;
                    guard.records.clear();
                }
                return TokenCheck::Invalid;
            }
        };
        if verify_token_permissions(&self.path).is_err() {
            if let Ok(mut guard) = self.cache.lock() {
                guard.stamp = None;
                guard.records.clear();
            }
            return TokenCheck::Invalid;
        }
        let current_stamp = file_stamp(&meta);
        let mut guard = self
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.stamp != Some(current_stamp) {
            match load_records_checked(&self.path) {
                Ok(records) => {
                    guard.stamp = Some(current_stamp);
                    guard.records = records;
                }
                Err(_) => {
                    guard.stamp = None;
                    guard.records.clear();
                    return TokenCheck::Invalid;
                }
            }
        }
        verify_records_at(&guard.records, candidate, now_unix)
    }
}

fn path_exists_or_symlink(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

fn file_stamp(meta: &std::fs::Metadata) -> FileStamp {
    #[cfg(unix)]
    let inode = {
        use std::os::unix::fs::MetadataExt as _;
        meta.ino()
    };
    #[cfg(not(unix))]
    let inode = 0;
    FileStamp {
        modified: meta.modified().ok(),
        len: meta.len(),
        inode,
    }
}

fn load_records_checked(path: &Path) -> Result<Vec<CompanionTokenRecord>, CompanionTokenError> {
    if !path_exists_or_symlink(path) {
        return Ok(Vec::new());
    }
    verify_token_permissions(path)?;
    let raw = std::fs::read_to_string(path).map_err(|source| CompanionTokenError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    if raw.trim().is_empty() {
        return Ok(Vec::new());
    }
    let parsed: CompanionTokenFile =
        serde_json::from_str(&raw).map_err(|source| CompanionTokenError::Parse {
            path: path.to_path_buf(),
            source,
        })?;
    Ok(parsed.tokens)
}

fn verify_records_at(
    records: &[CompanionTokenRecord],
    candidate: &str,
    now_unix: u64,
) -> TokenCheck {
    let candidate = candidate.trim();
    if candidate.is_empty() || records.is_empty() {
        return TokenCheck::Invalid;
    }
    let digest = sha256_hex(candidate);
    let mut matched: Option<CompanionTokenRecord> = None;
    // Compare every stored hash in constant time without short-circuiting.
    for rec in records {
        if ct_eq(digest.as_bytes(), rec.token_sha256.as_bytes()) && matched.is_none() {
            matched = Some(rec.clone());
        }
    }
    match matched {
        Some(rec) if rec.is_expired_at(now_unix) => TokenCheck::Expired,
        Some(rec) => TokenCheck::Valid(rec),
        None => TokenCheck::Invalid,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fs::create_dir_0700;

    #[test]
    fn issue_verify_list_revoke_and_never_persist_plaintext() {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path().join("data");
        create_dir_0700(&dir).unwrap();
        let path = default_companion_tokens_path(&dir);
        let store = CompanionTokenStore::new(&path);

        // Missing file behaves cleanly as empty store.
        assert!(store.list().unwrap().is_empty());
        assert!(store.verify("anything").is_none());
        assert!(!store.revoke("missing").unwrap());

        let (rec1, plain1) = store.issue("iPhone 15", "personal").unwrap();
        let (rec2, plain2) = store.issue("iPad", "work").unwrap();
        assert_eq!(plain1.len(), 64);
        assert_eq!(plain2.len(), 64);
        assert_ne!(plain1, plain2);
        assert_ne!(rec1.id, rec2.id);

        // On-disk file must NEVER contain plaintext tokens and must be 0600 on Unix.
        let disk = std::fs::read_to_string(&path).unwrap();
        assert!(!disk.contains(&plain1), "plaintext token 1 leaked to disk");
        assert!(!disk.contains(&plain2), "plaintext token 2 leaked to disk");
        assert!(disk.contains(&rec1.token_sha256));
        assert!(disk.contains(&rec2.token_sha256));
        assert!(!format!("{rec1:?}").contains(&rec1.token_sha256));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        // list() returns hash-free summaries.
        let listed = store.list().unwrap();
        assert_eq!(listed.len(), 2);
        let json_list = serde_json::to_string(&listed).unwrap();
        assert!(!json_list.contains("token_sha256"));
        assert!(!json_list.contains(&rec1.token_sha256));

        // Constant-time verify + workspace scoping.
        let matched = store.verify(&plain1).expect("token 1 verifies");
        assert_eq!(matched.id, rec1.id);
        assert!(matched.allows_workspace("personal"));
        assert!(!matched.allows_workspace("work"));
        assert!(store.verify(&plain1[..63]).is_none());
        assert!(store.verify(&format!("{plain1}0")).is_none());
        assert!(store.verify("").is_none());

        let matched2 = store.verify(&plain2).expect("token 2 verifies");
        assert!(matched2.allows_workspace("work"));
        assert!(!matched2.allows_workspace("personal"));

        // Revoke single token.
        assert!(store.revoke(&rec1.id).unwrap());
        assert!(!store.revoke(&rec1.id).unwrap());
        assert!(store.verify(&plain1).is_none());
        assert!(store.verify(&plain2).is_some());

        // Revoke all.
        assert_eq!(store.revoke_all().unwrap(), 1);
        assert!(store.list().unwrap().is_empty());
        assert!(store.verify(&plain2).is_none());
    }

    #[test]
    fn rejects_empty_and_wildcard_workspace_grants_unconditionally() {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path().join("data");
        create_dir_0700(&dir).unwrap();
        let path = default_companion_tokens_path(&dir);
        let store = CompanionTokenStore::new(&path);

        // Issuing with empty, whitespace, wildcard, or glob workspace must fail.
        for bad_ws in ["", "   ", "*", "personal*", "team/sub", "a b"] {
            assert!(
                store.issue("Phone", bad_ws).is_err(),
                "expected issue to reject workspace {bad_ws:?}"
            );
        }

        // Even a hand-crafted / tampered record on disk with "" or "*" must be denied.
        let empty_rec = CompanionTokenRecord {
            id: "id1".to_owned(),
            label: "Old".to_owned(),
            token_sha256: sha256_hex("tok1"),
            workspace: String::new(),
            created_at_rfc3339: "2026-01-01T00:00:00Z".to_owned(),
            expires_at_unix: 4_102_444_800,
            role: CompanionRole::Device,
            device_pubkey_b64: None,
            used_nonces: Vec::new(),
        };
        let wild_rec = CompanionTokenRecord {
            id: "id2".to_owned(),
            label: "Wild".to_owned(),
            token_sha256: sha256_hex("tok2"),
            workspace: "*".to_owned(),
            created_at_rfc3339: "2026-01-01T00:00:00Z".to_owned(),
            expires_at_unix: 4_102_444_800,
            role: CompanionRole::Device,
            device_pubkey_b64: None,
            used_nonces: Vec::new(),
        };
        assert!(!empty_rec.allows_workspace("personal"));
        assert!(!empty_rec.allows_workspace(""));
        assert!(!wild_rec.allows_workspace("personal"));
        assert!(!wild_rec.allows_workspace("*"));
    }

    #[test]
    fn rejects_expired_companion_token_and_missing_expiry_in_legacy_file() {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path().join("data");
        create_dir_0700(&dir).unwrap();
        let path = default_companion_tokens_path(&dir);
        let store = CompanionTokenStore::new(&path);

        // Legacy JSON written without expires_at_unix must fail closed as expired.
        let legacy_plain = "a".repeat(64);
        let legacy_json = serde_json::json!({
            "version": 1,
            "tokens": [{
                "id": "legacy1",
                "label": "Legacy Phone",
                "token_sha256": sha256_hex(&legacy_plain),
                "workspace": "personal",
                "created_at_rfc3339": "2026-01-01T00:00:00Z"
            }]
        });
        write_secret_0600(&path, &serde_json::to_string_pretty(&legacy_json).unwrap()).unwrap();
        assert!(
            store.verify(&legacy_plain).is_none(),
            "legacy token without expires_at_unix must be rejected as expired"
        );
        assert_eq!(store.verify_status(&legacy_plain), TokenCheck::Expired);

        // Explicit TTL expiry enforced deterministically.
        let (exp_rec, exp_plain) = store
            .issue_with_ttl_at("Temp Phone", "personal", 60, 1_700_000_000)
            .unwrap();
        let verifier = CompanionTokenVerifier::new(&path);
        assert!(matches!(
            verifier.verify_status_at(&exp_plain, 1_700_000_059),
            TokenCheck::Valid(r) if r.id == exp_rec.id
        ));
        assert_eq!(
            verifier.verify_status_at(&exp_plain, 1_700_000_060),
            TokenCheck::Expired
        );
    }

    #[test]
    fn concurrent_issue_and_revoke_never_lose_updates() {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path().join("data");
        create_dir_0700(&dir).unwrap();
        let path = default_companion_tokens_path(&dir);
        let store = CompanionTokenStore::new(&path);

        // Pre-issue 8 tokens that will be revoked concurrently while 8 new ones are issued.
        let mut to_revoke = Vec::new();
        for i in 0..8 {
            let (rec, _tok) = store.issue(&format!("old-{i}"), "personal").unwrap();
            to_revoke.push(rec.id);
        }

        let issued_ids = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut handles = Vec::new();
        for (i, rev_id) in to_revoke.into_iter().enumerate() {
            let s = store.clone();
            let ids = std::sync::Arc::clone(&issued_ids);
            handles.push(std::thread::spawn(move || {
                let (rec, _tok) = s.issue(&format!("new-{i}"), "personal").unwrap();
                ids.lock().unwrap().push(rec.id);
                assert!(s.revoke(&rev_id).unwrap());
            }));
        }
        for h in handles {
            h.join().unwrap();
        }

        let remaining: std::collections::BTreeSet<String> =
            store.list().unwrap().into_iter().map(|r| r.id).collect();
        let expected: std::collections::BTreeSet<String> =
            issued_ids.lock().unwrap().iter().cloned().collect();
        assert_eq!(remaining.len(), 8);
        assert_eq!(remaining, expected);
    }

    #[test]
    fn verifier_hot_reloads_on_issue_and_revoke_and_handles_missing_file() {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path().join("data");
        create_dir_0700(&dir).unwrap();
        let path = default_companion_tokens_path(&dir);
        let verifier = CompanionTokenVerifier::new(&path);
        let store = CompanionTokenStore::new(&path);

        // Missing file -> None.
        assert!(verifier.verify("deadbeef").is_none());

        // Issue -> verifier immediately picks up new file.
        let (rec1, plain1) = store.issue("Phone", "personal").unwrap();
        assert_eq!(verifier.verify(&plain1).unwrap().id, rec1.id);

        // Revoke + issue immediately (same-size replacement) -> inode/mtime change invalidates cache.
        assert!(store.revoke(&rec1.id).unwrap());
        let (rec2, plain2) = store.issue("Phone", "personal").unwrap();
        assert!(verifier.verify(&plain1).is_none());
        assert_eq!(verifier.verify(&plain2).unwrap().id, rec2.id);

        // Deleting file -> verifier clears cache and returns None.
        std::fs::remove_file(&path).unwrap();
        assert!(verifier.verify(&plain2).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlink_and_insecure_permissions() {
        use std::os::unix::fs::PermissionsExt as _;

        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path().join("data");
        create_dir_0700(&dir).unwrap();
        let path = default_companion_tokens_path(&dir);
        let store = CompanionTokenStore::new(&path);
        let (_rec, plain) = store.issue("Phone", "personal").unwrap();

        // Loosen file permissions to 0644 -> store and verifier reject.
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        let err = store.list().unwrap_err();
        assert!(matches!(
            err,
            CompanionTokenError::Permission(TokenError::InsecureFilePermissions { .. })
        ));
        let verifier = CompanionTokenVerifier::new(&path);
        assert!(verifier.verify(&plain).is_none());

        // Symlink -> rejected.
        let real = dir.join("real.json");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        std::fs::rename(&path, &real).unwrap();
        std::os::unix::fs::symlink(&real, &path).unwrap();
        let err = store.list().unwrap_err();
        assert!(matches!(
            err,
            CompanionTokenError::Permission(TokenError::Symlink { .. })
        ));
        assert!(verifier.verify(&plain).is_none());
    }

    #[test]
    fn companion_token_store_path_prefers_local_token_file_parent() {
        let data_dir = Path::new("/tmp/escurel-data");
        let custom_tok = Path::new("/etc/escurel/custom/token");
        assert_eq!(
            companion_token_store_path(Some(custom_tok), data_dir),
            PathBuf::from("/etc/escurel/custom/companion-tokens.json")
        );
        assert_eq!(
            companion_token_store_path(None, data_dir),
            PathBuf::from("/tmp/escurel-data/companion-tokens.json")
        );
        // Bare filename with no parent falls back to data_dir.
        assert_eq!(
            companion_token_store_path(Some(Path::new("token")), data_dir),
            PathBuf::from("/tmp/escurel-data/companion-tokens.json")
        );
    }

    #[test]
    fn key_bound_refresh_isolates_phone_a_revocation_from_phone_b_and_rejects_glob_chars() {
        use crate::device_auth::DeviceSigningKeypair;

        // Unified glob validator rejects ?, [, ] in addition to *.
        assert!(validate_workspace_grant("work?").is_err());
        assert!(validate_workspace_grant("work[1]").is_err());
        assert!(validate_workspace_grant("work*").is_err());
        assert!(validate_workspace_grant("personal").is_ok());

        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path().join("data");
        create_dir_0700(&dir).unwrap();
        let store = CompanionTokenStore::new(default_companion_tokens_path(&dir));
        let phone_a = DeviceSigningKeypair::generate();
        let phone_b = DeviceSigningKeypair::generate();
        let t0 = 1_700_000_000u64;

        let (rec_a, tok_a1) = store
            .issue_key_bound_with_id_ttl_at(
                "phone-a",
                "Phone A",
                "personal",
                &phone_a.public_key_b64(),
                SHORT_LIVED_COMPANION_TOKEN_TTL_SECS,
                t0,
            )
            .unwrap();
        let (rec_b, _tok_b1) = store
            .issue_key_bound_with_id_ttl_at(
                "phone-b",
                "Phone B",
                "personal",
                &phone_b.public_key_b64(),
                SHORT_LIVED_COMPANION_TOKEN_TTL_SECS,
                t0,
            )
            .unwrap();
        assert_eq!(rec_a.expires_at_unix, t0 + 3600);
        assert_eq!(rec_b.expires_at_unix, t0 + 3600);

        // Phone A refreshes with valid PoP -> gets new token, old token invalidated.
        let sig_a = phone_a.sign_refresh_proof("phone-a", "personal", t0 + 60, "nonce-a1");
        let (_rec_a2, tok_a2) = store
            .refresh_with_proof_at(
                "phone-a",
                "personal",
                t0 + 60,
                "nonce-a1",
                &sig_a,
                SHORT_LIVED_COMPANION_TOKEN_TTL_SECS,
                t0 + 65,
            )
            .unwrap();
        assert_ne!(tok_a1, tok_a2);

        // Replay of nonce-a1 rejected.
        assert!(
            store
                .refresh_with_proof_at(
                    "phone-a",
                    "personal",
                    t0 + 60,
                    "nonce-a1",
                    &sig_a,
                    SHORT_LIVED_COMPANION_TOKEN_TTL_SECS,
                    t0 + 70,
                )
                .is_err()
        );

        // Revoke Phone A -> Phone A refresh fails, Phone B refresh still succeeds!
        assert!(store.revoke("phone-a").unwrap());
        let sig_a2 = phone_a.sign_refresh_proof("phone-a", "personal", t0 + 80, "nonce-a2");
        assert!(
            store
                .refresh_with_proof_at(
                    "phone-a",
                    "personal",
                    t0 + 80,
                    "nonce-a2",
                    &sig_a2,
                    SHORT_LIVED_COMPANION_TOKEN_TTL_SECS,
                    t0 + 80,
                )
                .is_err()
        );

        let sig_b = phone_b.sign_refresh_proof("phone-b", "personal", t0 + 80, "nonce-b1");
        let (rec_b2, _tok_b2) = store
            .refresh_with_proof_at(
                "phone-b",
                "personal",
                t0 + 80,
                "nonce-b1",
                &sig_b,
                SHORT_LIVED_COMPANION_TOKEN_TTL_SECS,
                t0 + 80,
            )
            .unwrap();
        assert_eq!(rec_b2.id, "phone-b");
        assert_eq!(rec_b2.expires_at_unix, t0 + 80 + 3600);

        // Saturate 64 unexpired refresh nonces on Phone B within ±300s -> 65th fails closed
        // and earlier unexpired nonces can NEVER be replayed!
        for i in 1..64 {
            let nonce = format!("flood-{i}");
            let sig = phone_b.sign_refresh_proof("phone-b", "personal", t0 + 90, &nonce);
            store
                .refresh_with_proof_at(
                    "phone-b",
                    "personal",
                    t0 + 90,
                    &nonce,
                    &sig,
                    SHORT_LIVED_COMPANION_TOKEN_TTL_SECS,
                    t0 + 90,
                )
                .unwrap();
        }
        let overflow_sig = phone_b.sign_refresh_proof("phone-b", "personal", t0 + 95, "flood-65");
        let overflow_err = store
            .refresh_with_proof_at(
                "phone-b",
                "personal",
                t0 + 95,
                "flood-65",
                &overflow_sig,
                SHORT_LIVED_COMPANION_TOKEN_TTL_SECS,
                t0 + 95,
            )
            .unwrap_err();
        assert!(overflow_err.to_string().contains("too many unexpired"));
        // Earlier nonce still rejected!
        assert!(
            store
                .refresh_with_proof_at(
                    "phone-b",
                    "personal",
                    t0 + 80,
                    "nonce-b1",
                    &sig_b,
                    SHORT_LIVED_COMPANION_TOKEN_TTL_SECS,
                    t0 + 95,
                )
                .is_err()
        );
        // Once past ±300s window, old nonces prune cleanly and refresh succeeds again.
        let after_sig = phone_b.sign_refresh_proof("phone-b", "personal", t0 + 400, "after-window");
        assert!(
            store
                .refresh_with_proof_at(
                    "phone-b",
                    "personal",
                    t0 + 400,
                    "after-window",
                    &after_sig,
                    SHORT_LIVED_COMPANION_TOKEN_TTL_SECS,
                    t0 + 400,
                )
                .is_ok()
        );
    }
}
