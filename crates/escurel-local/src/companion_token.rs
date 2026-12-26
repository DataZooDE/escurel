//! Revocable mobile companion bearer tokens backed by SHA-256 hashes in a
//! `0600` JSON file inside a `0700` parent directory.
//!
//! Zero plaintext companion tokens are ever written to disk, logged, or
//! formatted via `Debug`.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use thiserror::Error;

use crate::fs::{create_dir_0700, random_hex, write_secret_0600};
use crate::lock::utc_rfc3339_now;
use crate::token::{TokenError, generate_hex_token, verify_token_permissions};

/// Default filename under `<data_dir>` for companion token hashes.
pub const COMPANION_TOKENS_FILE: &str = "companion-tokens.json";

/// Schema version stored in `companion-tokens.json`.
const COMPANION_STORE_VERSION: u32 = 1;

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

/// Persisted companion token record. Only the SHA-256 hex digest is stored.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionTokenRecord {
    pub id: String,
    pub label: String,
    pub token_sha256: String,
    pub workspace: String,
    pub created_at_rfc3339: String,
}

impl std::fmt::Debug for CompanionTokenRecord {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CompanionTokenRecord")
            .field("id", &self.id)
            .field("label", &self.label)
            .field("token_sha256", &"[REDACTED]")
            .field("workspace", &self.workspace)
            .field("created_at_rfc3339", &self.created_at_rfc3339)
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
        }
    }

    /// Return `true` when this token may access `workspace`.
    /// Empty or `"*"` workspace means unrestricted access across local workspaces.
    #[must_use]
    pub fn allows_workspace(&self, workspace: &str) -> bool {
        self.workspace.is_empty() || self.workspace == "*" || self.workspace == workspace
    }
}

/// Public, hash-free summary of a paired companion token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionTokenSummary {
    pub id: String,
    pub label: String,
    pub workspace: String,
    pub created_at_rfc3339: String,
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

    /// Issue a new 32-byte cryptographic hex token, persist its SHA-256 digest
    /// atomically (`0600`), and return `(record, plaintext_once)`.
    pub fn issue(
        &self,
        label: &str,
        workspace: &str,
    ) -> Result<(CompanionTokenRecord, String), CompanionTokenError> {
        let label = label.trim();
        if label.is_empty() {
            return Err(CompanionTokenError::InvalidInput("label must not be empty"));
        }
        if label.chars().any(char::is_control) {
            return Err(CompanionTokenError::InvalidInput(
                "label must not contain control characters",
            ));
        }
        let workspace = workspace.trim();
        if workspace.chars().any(char::is_control) {
            return Err(CompanionTokenError::InvalidInput(
                "workspace must not contain control characters",
            ));
        }

        let mut records = self.load_records()?;
        let plaintext = generate_hex_token();
        let record = CompanionTokenRecord {
            id: random_hex(8),
            label: label.to_owned(),
            token_sha256: sha256_hex(&plaintext),
            workspace: workspace.to_owned(),
            created_at_rfc3339: utc_rfc3339_now(),
        };
        records.push(record.clone());
        self.save_records(&records)?;
        Ok((record, plaintext))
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
        let records = self.load_records()?;
        let removed = records.len();
        self.save_records(&[])?;
        Ok(removed)
    }

    /// Verify a candidate bearer token against stored SHA-256 digests in constant time.
    #[must_use]
    pub fn verify(&self, candidate: &str) -> Option<CompanionTokenRecord> {
        let records = self.load_records().ok()?;
        verify_records(&records, candidate)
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
    /// the backing file changed since the previous check.
    #[must_use]
    pub fn verify(&self, candidate: &str) -> Option<CompanionTokenRecord> {
        let candidate = candidate.trim();
        if candidate.is_empty() {
            return None;
        }
        let meta = match std::fs::symlink_metadata(&self.path) {
            Ok(meta) => meta,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                if let Ok(mut guard) = self.cache.lock() {
                    guard.stamp = None;
                    guard.records.clear();
                }
                return None;
            }
            Err(_) => {
                if let Ok(mut guard) = self.cache.lock() {
                    guard.stamp = None;
                    guard.records.clear();
                }
                return None;
            }
        };
        if verify_token_permissions(&self.path).is_err() {
            if let Ok(mut guard) = self.cache.lock() {
                guard.stamp = None;
                guard.records.clear();
            }
            return None;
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
                    return None;
                }
            }
        }
        verify_records(&guard.records, candidate)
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

fn verify_records(
    records: &[CompanionTokenRecord],
    candidate: &str,
) -> Option<CompanionTokenRecord> {
    let candidate = candidate.trim();
    if candidate.is_empty() || records.is_empty() {
        return None;
    }
    let digest = sha256_hex(candidate);
    let mut matched: Option<CompanionTokenRecord> = None;
    // Compare every stored hash in constant time without short-circuiting.
    for rec in records {
        if ct_eq(digest.as_bytes(), rec.token_sha256.as_bytes()) && matched.is_none() {
            matched = Some(rec.clone());
        }
    }
    matched
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    let mut diff = u8::from(a.len() != b.len());
    let max_len = a.len().max(b.len());
    for i in 0..max_len {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        diff |= x ^ y;
    }
    diff == 0
}

fn sha256_hex(input: &str) -> String {
    let digest = Sha256::digest(input.as_bytes());
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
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
        let (rec2, plain2) = store.issue("iPad", "*").unwrap();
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
        assert!(matched2.allows_workspace("personal"));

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
}
