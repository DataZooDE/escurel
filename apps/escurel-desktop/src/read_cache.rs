//! Encrypted local read cache for recent inbox events and pinned/recent KB pages
//! (Android-safe, `#![forbid(unsafe_code)]`).
//!
//! Uses `ring::aead::AES_256_GCM` with a random 96-bit nonce per write and AAD
//! binding `(workspace, target_id, key, acl_epoch)` so ciphertext can never be
//! transplanted across workspaces or stale ACL epochs. Secret titles/bodies are
//! never written to disk in plaintext.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use ring::rand::{SecureRandom as _, SystemRandom};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::outbox::{acquire_advisory_file_lock, path_lock, write_atomic_0600};

const CACHE_FILE: &str = "read-cache.enc.json";
const CACHE_KEY_FILE: &str = "read-cache.key";
const MAX_CACHE_ENTRIES: usize = 512;

/// Envelope stored on disk: only encrypted records plus non-sensitive metadata
/// needed to invalidate entries on ACL epoch change or device revocation.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct EncryptedCacheFile {
    version: u32,
    entries: BTreeMap<String, EncryptedRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct EncryptedRecord {
    workspace: String,
    target_id: String,
    acl_epoch: u64,
    #[serde(default)]
    cached_at_ms: u64,
    nonce_b64: String,
    ciphertext_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PlainCacheEntry {
    value: Value,
    revision: u64,
    cached_at_ms: u64,
    #[serde(default)]
    cursor: Option<String>,
}

/// Decrypted cache hit with freshness / offline-stale metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct CachedEntry {
    pub workspace: String,
    pub target_id: String,
    pub key: String,
    pub value: Value,
    pub revision: u64,
    pub cached_at_ms: u64,
    pub acl_epoch: u64,
    pub cursor: Option<String>,
    /// True when the caller is currently disconnected/offline and serving cached data.
    pub is_offline_stale: bool,
}

/// Cross-process/cross-instance guard for encrypted read cache files.
struct CacheLockGuard<'a> {
    _mem: std::sync::MutexGuard<'a, ()>,
    _file: Option<std::fs::File>,
}

/// AES-256-GCM encrypted local read cache rooted at `<data_dir>/cache/`.
pub struct EncryptedReadCache {
    data_dir: PathBuf,
    key: LessSafeKey,
    rng: SystemRandom,
    lock: Arc<Mutex<()>>,
}

impl std::fmt::Debug for EncryptedReadCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EncryptedReadCache")
            .field("data_dir", &self.data_dir)
            .field("key", &"[REDACTED]")
            .finish()
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn push_lp(buf: &mut Vec<u8>, bytes: &[u8]) {
    let len = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
    buf.extend_from_slice(&len.to_be_bytes());
    buf.extend_from_slice(bytes);
}

fn entry_id(workspace: &str, target_id: &str, key: &str) -> String {
    let mut raw = Vec::with_capacity(workspace.len() + target_id.len() + key.len() + 12);
    push_lp(&mut raw, workspace.as_bytes());
    push_lp(&mut raw, target_id.as_bytes());
    push_lp(&mut raw, key.as_bytes());
    URL_SAFE_NO_PAD.encode(ring::digest::digest(&ring::digest::SHA256, &raw).as_ref())
}

fn entry_aad(workspace: &str, target_id: &str, key: &str, acl_epoch: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(workspace.len() + target_id.len() + key.len() + 40);
    out.extend_from_slice(b"escurel-cache-v2\0");
    push_lp(&mut out, workspace.as_bytes());
    push_lp(&mut out, target_id.as_bytes());
    push_lp(&mut out, key.as_bytes());
    out.extend_from_slice(&acl_epoch.to_be_bytes());
    out
}

fn load_or_create_key(path: &Path, rng: &SystemRandom) -> Result<LessSafeKey, String> {
    let raw_key = if let Ok(meta) = std::fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return Err("read cache key must not be a symlink".to_owned());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            if meta.permissions().mode() & 0o077 != 0 {
                return Err("read cache key permissions are too permissive".to_owned());
            }
        }
        let s =
            std::fs::read_to_string(path).map_err(|e| format!("failed to read cache key: {e}"))?;
        let bytes = URL_SAFE_NO_PAD
            .decode(s.trim())
            .map_err(|_| "invalid cache key encoding".to_owned())?;
        if bytes.len() != 32 {
            return Err("invalid cache key length".to_owned());
        }
        bytes
    } else {
        let mut bytes = vec![0u8; 32];
        rng.fill(&mut bytes)
            .map_err(|_| "failed to generate cache key".to_owned())?;
        let encoded = URL_SAFE_NO_PAD.encode(&bytes);
        write_atomic_0600(path, format!("{encoded}\n").as_bytes())?;
        bytes
    };
    let unbound = UnboundKey::new(&AES_256_GCM, &raw_key)
        .map_err(|_| "failed to initialize AES-256-GCM key".to_owned())?;
    Ok(LessSafeKey::new(unbound))
}

fn cache_gen_map() -> &'static Mutex<HashMap<PathBuf, u64>> {
    static GENS: OnceLock<Mutex<HashMap<PathBuf, u64>>> = OnceLock::new();
    GENS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn clear_all_gen_map() -> &'static Mutex<HashMap<PathBuf, u64>> {
    static CGENS: OnceLock<Mutex<HashMap<PathBuf, u64>>> = OnceLock::new();
    CGENS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn target_gen_map() -> &'static Mutex<HashMap<(PathBuf, String), u64>> {
    static TGENS: OnceLock<Mutex<HashMap<(PathBuf, String), u64>>> = OnceLock::new();
    TGENS.get_or_init(|| Mutex::new(HashMap::new()))
}

type TargetEpochKey = (PathBuf, String, String);

fn target_epoch_map() -> &'static Mutex<HashMap<TargetEpochKey, u64>> {
    static TEPOCHS: OnceLock<Mutex<HashMap<TargetEpochKey, u64>>> = OnceLock::new();
    TEPOCHS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn pairing_cache_scope(target_id: &str, url: &str, token_id: Option<&str>) -> String {
    let material = format!("{target_id}|{url}|{}", token_id.unwrap_or(""));
    let fp = crate::device_keys::sha256_hex(material.as_bytes());
    format!("{target_id}#{}", &fp[..12])
}

fn base_target_scope(target_id: &str) -> &str {
    target_id.split('#').next().unwrap_or(target_id)
}

fn cache_gen_key(cache_dir: &Path) -> PathBuf {
    std::fs::canonicalize(cache_dir).unwrap_or_else(|_| cache_dir.to_path_buf())
}

fn target_matches_scope(rec_target: &str, target_id: &str) -> bool {
    rec_target == target_id
        || rec_target
            .strip_prefix(target_id)
            .is_some_and(|rest| rest.starts_with('#'))
}

impl EncryptedReadCache {
    /// Current monotonic invalidation generation for this cache directory.
    /// Bumped on every revocation / clear / reset so in-flight writes cannot resurrect wiped data.
    #[must_use]
    pub fn invalidation_gen(&self) -> u64 {
        let key = cache_gen_key(&self.data_dir.join("cache"));
        let guard = cache_gen_map()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.get(&key).copied().unwrap_or(0)
    }

    fn bump_invalidation_gen(&self) {
        let key = cache_gen_key(&self.data_dir.join("cache"));
        let mut guard = cache_gen_map()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let entry = guard.entry(key).or_insert(0);
        *entry = entry.wrapping_add(1);
    }

    fn bump_clear_all_gen(&self) {
        let key = cache_gen_key(&self.data_dir.join("cache"));
        let mut guard = clear_all_gen_map()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let entry = guard.entry(key).or_insert(0);
        *entry = entry.wrapping_add(1);
    }

    /// Monotonic invalidation token `(clear_all_gen, target_gen)` for one target scope.
    /// Revoking another owner bumps only that owner's `target_gen`, never fencing out
    /// unrelated owners' concurrent writes (while `clear_all` bumps `clear_all_gen`).
    #[must_use]
    pub fn target_invalidation_gen(&self, target_id: &str) -> (u64, u64) {
        let dir = cache_gen_key(&self.data_dir.join("cache"));
        let global = clear_all_gen_map()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&dir)
            .copied()
            .unwrap_or(0);
        let base = base_target_scope(target_id).to_owned();
        let target = target_gen_map()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&(dir, base))
            .copied()
            .unwrap_or(0);
        (global, target)
    }

    fn bump_target_invalidation_gen(&self, target_id: &str) {
        let dir = cache_gen_key(&self.data_dir.join("cache"));
        let base = base_target_scope(target_id).to_owned();
        let mut guard = target_gen_map()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let entry = guard.entry((dir, base)).or_insert(0);
        *entry = entry.wrapping_add(1);
    }

    /// Encrypt and insert a cached value only if `(global_gen, target_gen)` for `target_id`
    /// is unchanged (so another owner's revocation never blocks this owner's concurrent write).
    #[allow(clippy::too_many_arguments)]
    pub fn put_if_target_gen(
        &self,
        expected_gen: (u64, u64),
        workspace: &str,
        target_id: &str,
        key: &str,
        value: Value,
        revision: u64,
        acl_epoch: u64,
        cursor: Option<String>,
    ) -> Result<bool, String> {
        let cached_at_ms = now_ms();
        let plain = PlainCacheEntry {
            value,
            revision,
            cached_at_ms,
            cursor,
        };
        let mut buf = serde_json::to_vec(&plain)
            .map_err(|e| format!("failed to serialize cache entry: {e}"))?;
        let mut nonce_bytes = [0u8; 12];
        self.rng
            .fill(&mut nonce_bytes)
            .map_err(|_| "failed to generate cache nonce".to_owned())?;
        let nonce = Nonce::assume_unique_for_key(nonce_bytes);
        let aad = entry_aad(workspace, target_id, key, acl_epoch);
        self.key
            .seal_in_place_append_tag(nonce, Aad::from(&aad), &mut buf)
            .map_err(|_| "failed to encrypt cache entry".to_owned())?;

        let _guard = self.lock();
        if self.target_invalidation_gen(target_id) != expected_gen {
            return Ok(false);
        }
        let mut file = self.load_unlocked();
        file.entries.insert(
            entry_id(workspace, target_id, key),
            EncryptedRecord {
                workspace: workspace.to_owned(),
                target_id: target_id.to_owned(),
                acl_epoch,
                cached_at_ms,
                nonce_b64: URL_SAFE_NO_PAD.encode(nonce_bytes),
                ciphertext_b64: URL_SAFE_NO_PAD.encode(&buf),
            },
        );
        while file.entries.len() > MAX_CACHE_ENTRIES {
            let oldest = file
                .entries
                .iter()
                .min_by_key(|(_, rec)| rec.cached_at_ms)
                .map(|(k, _)| k.clone());
            if let Some(k) = oldest {
                file.entries.remove(&k);
            } else {
                break;
            }
        }
        self.save_unlocked(&file)?;
        Ok(true)
    }

    /// Remove every entry in this cache and bump the invalidation generation.
    pub fn clear_all(&self) -> Result<usize, String> {
        let _guard = self.lock();
        self.bump_invalidation_gen();
        self.bump_clear_all_gen();
        let mut file = self.load_unlocked();
        let removed = file.entries.len();
        if removed > 0 {
            file.entries.clear();
            self.save_unlocked(&file)?;
        }
        Ok(removed)
    }

    /// Encrypt and insert a cached value only if `invalidation_gen()` still equals `expected_gen`.
    /// Returns `Ok(true)` if written, `Ok(false)` if fenced out by a concurrent revocation/clear.
    #[allow(clippy::too_many_arguments)]
    pub fn put_if_gen(
        &self,
        expected_gen: u64,
        workspace: &str,
        target_id: &str,
        key: &str,
        value: Value,
        revision: u64,
        acl_epoch: u64,
        cursor: Option<String>,
    ) -> Result<bool, String> {
        let cached_at_ms = now_ms();
        let plain = PlainCacheEntry {
            value,
            revision,
            cached_at_ms,
            cursor,
        };
        let mut buf = serde_json::to_vec(&plain)
            .map_err(|e| format!("failed to serialize cache entry: {e}"))?;
        let mut nonce_bytes = [0u8; 12];
        self.rng
            .fill(&mut nonce_bytes)
            .map_err(|_| "failed to generate cache nonce".to_owned())?;
        let nonce = Nonce::assume_unique_for_key(nonce_bytes);
        let aad = entry_aad(workspace, target_id, key, acl_epoch);
        self.key
            .seal_in_place_append_tag(nonce, Aad::from(&aad), &mut buf)
            .map_err(|_| "failed to encrypt cache entry".to_owned())?;

        let _guard = self.lock();
        if self.invalidation_gen() != expected_gen {
            return Ok(false);
        }
        let mut file = self.load_unlocked();
        file.entries.insert(
            entry_id(workspace, target_id, key),
            EncryptedRecord {
                workspace: workspace.to_owned(),
                target_id: target_id.to_owned(),
                acl_epoch,
                cached_at_ms,
                nonce_b64: URL_SAFE_NO_PAD.encode(nonce_bytes),
                ciphertext_b64: URL_SAFE_NO_PAD.encode(&buf),
            },
        );
        while file.entries.len() > MAX_CACHE_ENTRIES {
            let oldest = file
                .entries
                .iter()
                .min_by_key(|(_, rec)| rec.cached_at_ms)
                .map(|(k, _)| k.clone());
            if let Some(k) = oldest {
                file.entries.remove(&k);
            } else {
                break;
            }
        }
        self.save_unlocked(&file)?;
        Ok(true)
    }
    pub fn open(data_dir: PathBuf) -> Result<Self, String> {
        let rng = SystemRandom::new();
        let cache_dir = data_dir.join("cache");
        let lock = path_lock(&cache_dir);
        let key = {
            let _mem = lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let _file = acquire_advisory_file_lock(&cache_dir, ".cache.guard")?;
            load_or_create_key(&cache_dir.join(CACHE_KEY_FILE), &rng)?
        };
        Ok(Self {
            data_dir,
            key,
            rng,
            lock,
        })
    }

    #[must_use]
    pub fn cache_path(&self) -> PathBuf {
        self.data_dir.join("cache").join(CACHE_FILE)
    }

    #[must_use]
    pub fn key_path(&self) -> PathBuf {
        self.data_dir.join("cache").join(CACHE_KEY_FILE)
    }

    fn lock(&self) -> CacheLockGuard<'_> {
        let mem = self
            .lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let file = acquire_advisory_file_lock(&self.data_dir.join("cache"), ".cache.guard")
            .ok()
            .flatten();
        CacheLockGuard {
            _mem: mem,
            _file: file,
        }
    }

    fn load_unlocked(&self) -> EncryptedCacheFile {
        let path = self.cache_path();
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return EncryptedCacheFile {
                version: 1,
                entries: BTreeMap::new(),
            };
        };
        serde_json::from_str(&raw).unwrap_or(EncryptedCacheFile {
            version: 1,
            entries: BTreeMap::new(),
        })
    }

    fn save_unlocked(&self, file: &EncryptedCacheFile) -> Result<(), String> {
        let encoded = serde_json::to_vec(file)
            .map_err(|e| format!("failed to serialize encrypted cache: {e}"))?;
        write_atomic_0600(&self.cache_path(), &encoded)
    }

    /// Encrypt and persist a cached inbox/page value.
    #[allow(clippy::too_many_arguments)]
    pub fn put(
        &self,
        workspace: &str,
        target_id: &str,
        key: &str,
        value: Value,
        revision: u64,
        acl_epoch: u64,
        cursor: Option<String>,
    ) -> Result<(), String> {
        let cached_at_ms = now_ms();
        let plain = PlainCacheEntry {
            value,
            revision,
            cached_at_ms,
            cursor,
        };
        let mut buf = serde_json::to_vec(&plain)
            .map_err(|e| format!("failed to serialize cache entry: {e}"))?;
        let mut nonce_bytes = [0u8; 12];
        self.rng
            .fill(&mut nonce_bytes)
            .map_err(|_| "failed to generate cache nonce".to_owned())?;
        let nonce = Nonce::assume_unique_for_key(nonce_bytes);
        let aad = entry_aad(workspace, target_id, key, acl_epoch);
        self.key
            .seal_in_place_append_tag(nonce, Aad::from(&aad), &mut buf)
            .map_err(|_| "failed to encrypt cache entry".to_owned())?;

        let _guard = self.lock();
        let mut file = self.load_unlocked();
        file.entries.insert(
            entry_id(workspace, target_id, key),
            EncryptedRecord {
                workspace: workspace.to_owned(),
                target_id: target_id.to_owned(),
                acl_epoch,
                cached_at_ms,
                nonce_b64: URL_SAFE_NO_PAD.encode(nonce_bytes),
                ciphertext_b64: URL_SAFE_NO_PAD.encode(&buf),
            },
        );
        while file.entries.len() > MAX_CACHE_ENTRIES {
            let oldest = file
                .entries
                .iter()
                .min_by_key(|(_, rec)| rec.cached_at_ms)
                .map(|(k, _)| k.clone());
            if let Some(k) = oldest {
                file.entries.remove(&k);
            } else {
                break;
            }
        }
        self.save_unlocked(&file)
    }

    /// Read and decrypt a cached entry, returning `None` if missing, tampered, or
    /// invalidated by an ACL epoch change.
    pub fn get_with_freshness(
        &self,
        workspace: &str,
        target_id: &str,
        key: &str,
        expected_acl_epoch: u64,
        is_online: bool,
    ) -> Option<CachedEntry> {
        let _guard = self.lock();
        let file = self.load_unlocked();
        let rec = file.entries.get(&entry_id(workspace, target_id, key))?;
        if rec.acl_epoch != expected_acl_epoch {
            return None;
        }
        let nonce_raw = URL_SAFE_NO_PAD.decode(&rec.nonce_b64).ok()?;
        let nonce_arr: [u8; 12] = nonce_raw.try_into().ok()?;
        let mut buf = URL_SAFE_NO_PAD.decode(&rec.ciphertext_b64).ok()?;
        let aad = entry_aad(workspace, target_id, key, rec.acl_epoch);
        let plain_bytes = self
            .key
            .open_in_place(
                Nonce::assume_unique_for_key(nonce_arr),
                Aad::from(&aad),
                &mut buf,
            )
            .ok()?;
        let plain: PlainCacheEntry = serde_json::from_slice(plain_bytes).ok()?;
        Some(CachedEntry {
            workspace: workspace.to_owned(),
            target_id: target_id.to_owned(),
            key: key.to_owned(),
            value: plain.value,
            revision: plain.revision,
            cached_at_ms: plain.cached_at_ms,
            acl_epoch: rec.acl_epoch,
            cursor: plain.cursor,
            is_offline_stale: !is_online,
        })
    }

    /// Read the most recently cached entry while offline (no live `acl_epoch` available),
    /// always flagging `is_offline_stale = true` and verifying the AAD tag against its stored epoch.
    pub fn get_latest_offline(
        &self,
        workspace: &str,
        target_id: &str,
        key: &str,
    ) -> Option<CachedEntry> {
        let epoch = {
            let _guard = self.lock();
            self.load_unlocked()
                .entries
                .get(&entry_id(workspace, target_id, key))
                .map(|r| r.acl_epoch)?
        };
        self.get_with_freshness(workspace, target_id, key, epoch, false)
    }

    /// Invalidate all cached entries for `(workspace, target_id)` whose `acl_epoch != new_acl_epoch`.
    pub fn invalidate_on_acl_change(
        &self,
        workspace: &str,
        target_id: &str,
        new_acl_epoch: u64,
    ) -> Result<usize, String> {
        let _guard = self.lock();
        let mut file = self.load_unlocked();
        let before = file.entries.len();
        file.entries.retain(|_, rec| {
            !(rec.workspace == workspace
                && rec.target_id == target_id
                && rec.acl_epoch != new_acl_epoch)
        });
        let removed = before - file.entries.len();
        let dir = cache_gen_key(&self.data_dir.join("cache"));
        let base = base_target_scope(target_id).to_owned();
        let prev_epoch = target_epoch_map()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert((dir, workspace.to_owned(), base), new_acl_epoch);
        let epoch_changed = prev_epoch != Some(new_acl_epoch);
        if removed > 0 || epoch_changed {
            // Bump only target generation so concurrent federation tasks holding the old
            // epoch snapshot are fenced out (even if capacity eviction removed entries first)
            // while sync_delta_catchup's own put_if_gen continues succeeding.
            self.bump_target_invalidation_gen(target_id);
        }
        if removed > 0 {
            self.save_unlocked(&file)?;
        }
        Ok(removed)
    }

    /// Invalidate all cached entries belonging to a revoked target device/profile
    /// (including pairing-fingerprint-scoped entries `<target_id>#<fp>`).
    pub fn invalidate_on_revocation(&self, target_id: &str) -> Result<usize, String> {
        let _guard = self.lock();
        self.bump_invalidation_gen();
        self.bump_target_invalidation_gen(target_id);
        let mut file = self.load_unlocked();
        let before = file.entries.len();
        file.entries
            .retain(|_, rec| !target_matches_scope(&rec.target_id, target_id));
        let removed = before - file.entries.len();
        if removed > 0 {
            self.save_unlocked(&file)?;
        }
        Ok(removed)
    }

    /// Remove all cached entries for a workspace.
    pub fn clear_workspace(&self, workspace: &str) -> Result<usize, String> {
        let _guard = self.lock();
        let mut file = self.load_unlocked();
        let before = file.entries.len();
        file.entries.retain(|_, rec| rec.workspace != workspace);
        let removed = before - file.entries.len();
        if removed > 0 {
            self.save_unlocked(&file)?;
        }
        Ok(removed)
    }

    /// Remove cached entries for a single `(workspace, target_id)` pair only if
    /// `invalidation_gen()` still equals `expected_gen`. Returns `Ok(None)` when
    /// fenced out by a concurrent revocation/profile switch; otherwise bumps the
    /// generation, clears matching entries, and returns `Ok(Some(new_gen))`.
    pub fn clear_workspace_target_if_gen(
        &self,
        expected_gen: u64,
        workspace: &str,
        target_id: &str,
    ) -> Result<Option<u64>, String> {
        let _guard = self.lock();
        if self.invalidation_gen() != expected_gen {
            return Ok(None);
        }
        self.bump_invalidation_gen();
        self.bump_target_invalidation_gen(target_id);
        let new_gen = self.invalidation_gen();
        let mut file = self.load_unlocked();
        let before = file.entries.len();
        file.entries.retain(|_, rec| {
            !(rec.workspace == workspace && target_matches_scope(&rec.target_id, target_id))
        });
        if file.entries.len() != before {
            self.save_unlocked(&file)?;
        }
        Ok(Some(new_gen))
    }

    /// Remove cached entries for a single `(workspace, target_id)` pair (never wipes other laptops).
    pub fn clear_workspace_target(
        &self,
        workspace: &str,
        target_id: &str,
    ) -> Result<usize, String> {
        let _guard = self.lock();
        self.bump_invalidation_gen();
        self.bump_target_invalidation_gen(target_id);
        let mut file = self.load_unlocked();
        let before = file.entries.len();
        file.entries.retain(|_, rec| {
            !(rec.workspace == workspace && target_matches_scope(&rec.target_id, target_id))
        });
        let removed = before - file.entries.len();
        if removed > 0 {
            self.save_unlocked(&file)?;
        }
        Ok(removed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tempfile::tempdir;

    #[test]
    fn encrypted_cache_hides_plaintext_and_invalidates_on_acl_or_revocation() {
        let dir = tempdir().unwrap();
        let cache = EncryptedReadCache::open(dir.path().to_path_buf()).unwrap();

        cache
            .put(
                "personal",
                "laptop-a",
                "inbox",
                json!({ "title": "TopSecretQuarterlyNumbers" }),
                42,
                1,
                Some("v1:1:evt-42".to_owned()),
            )
            .unwrap();

        // Zero plaintext on disk; 0600 permissions.
        let disk = std::fs::read_to_string(cache.cache_path()).unwrap();
        assert!(!disk.contains("TopSecretQuarterlyNumbers"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let key_mode = std::fs::metadata(cache.key_path())
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(key_mode, 0o600);
        }

        // Offline hit flags is_offline_stale = true.
        let hit = cache
            .get_with_freshness("personal", "laptop-a", "inbox", 1, false)
            .unwrap();
        assert!(hit.is_offline_stale);
        assert_eq!(hit.revision, 42);
        assert_eq!(hit.cursor.as_deref(), Some("v1:1:evt-42"));
        assert!(
            cache
                .get_latest_offline("personal", "laptop-a", "inbox")
                .is_some_and(|e| e.is_offline_stale && e.revision == 42)
        );

        // Mismatched workspace or ACL epoch returns None.
        assert!(
            cache
                .get_with_freshness("work", "laptop-a", "inbox", 1, true)
                .is_none()
        );
        assert!(
            cache
                .get_with_freshness("personal", "laptop-a", "inbox", 2, true)
                .is_none()
        );

        // ACL change invalidates stale entries persistently.
        assert_eq!(
            cache
                .invalidate_on_acl_change("personal", "laptop-a", 2)
                .unwrap(),
            1
        );
        assert!(
            cache
                .get_with_freshness("personal", "laptop-a", "inbox", 1, true)
                .is_none()
        );

        // Revocation wipes all entries for that target while keeping other targets intact.
        cache
            .put(
                "personal",
                "laptop-a",
                "page:1",
                json!({"v": 1}),
                1,
                2,
                None,
            )
            .unwrap();
        cache
            .put(
                "personal",
                "laptop-b",
                "page:2",
                json!({"v": 2}),
                1,
                2,
                None,
            )
            .unwrap();
        assert_eq!(cache.invalidate_on_revocation("laptop-a").unwrap(), 1);
        assert!(
            cache
                .get_with_freshness("personal", "laptop-a", "page:1", 2, true)
                .is_none()
        );
        assert!(
            cache
                .get_with_freshness("personal", "laptop-b", "page:2", 2, true)
                .is_some()
        );
    }

    #[test]
    fn put_if_gen_rejects_resurrection_after_revocation_and_matches_scoped_target() {
        let dir = tempdir().unwrap();
        let cache = EncryptedReadCache::open(dir.path().to_path_buf()).unwrap();
        let gen0 = cache.invalidation_gen();
        assert!(
            cache
                .put_if_gen(
                    gen0,
                    "personal",
                    "remote:mac#abcdef123456",
                    "delta:inbox",
                    json!([{ "event_id": "evt-1" }]),
                    1,
                    1,
                    Some("v1:1:1".to_owned()),
                )
                .unwrap()
        );
        assert_eq!(cache.invalidate_on_revocation("remote:mac").unwrap(), 1);
        assert_ne!(cache.invalidation_gen(), gen0);
        // Stale writer holding gen0 must be fenced out and NOT resurrect wiped cache.
        assert!(
            !cache
                .put_if_gen(
                    gen0,
                    "personal",
                    "remote:mac#abcdef123456",
                    "delta:inbox",
                    json!([{ "event_id": "evt-resurrected" }]),
                    1,
                    1,
                    Some("v1:1:2".to_owned()),
                )
                .unwrap()
        );
        assert!(
            cache
                .get_latest_offline("personal", "remote:mac#abcdef123456", "delta:inbox")
                .is_none()
        );
    }

    #[test]
    fn clear_workspace_target_if_gen_fences_superseded_and_advances_matching() {
        let dir = tempdir().unwrap();
        let cache = EncryptedReadCache::open(dir.path().to_path_buf()).unwrap();
        let gen0 = cache.invalidation_gen();
        cache
            .put(
                "personal",
                "remote:mac#aaa",
                "delta:inbox",
                json!([{ "event_id": "evt-1" }]),
                1,
                1,
                Some("v1:1:1".to_owned()),
            )
            .unwrap();
        // Matching gen clears target and returns incremented gen.
        let gen1 = cache
            .clear_workspace_target_if_gen(gen0, "personal", "remote:mac#aaa")
            .unwrap()
            .expect("matching generation must succeed");
        assert_ne!(gen1, gen0);
        assert!(
            cache
                .get_latest_offline("personal", "remote:mac#aaa", "delta:inbox")
                .is_none()
        );

        // Seed again at gen1, then bump via external revocation -> gen0/gen1 must be fenced out!
        cache
            .put(
                "personal",
                "remote:mac#aaa",
                "delta:inbox",
                json!([{ "event_id": "evt-2" }]),
                1,
                1,
                Some("v1:1:2".to_owned()),
            )
            .unwrap();
        assert_eq!(cache.invalidate_on_revocation("remote:mac").unwrap(), 1);
        assert_eq!(
            cache
                .clear_workspace_target_if_gen(gen1, "personal", "remote:mac#aaa")
                .unwrap(),
            None
        );
    }

    #[test]
    fn invalidate_on_acl_change_bumps_target_gen_without_bumping_global_gen() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cache = EncryptedReadCache::open(tmp.path().to_path_buf()).unwrap();
        cache
            .put(
                "personal",
                "remote:mac#aaa",
                "fed:search:10:q",
                json!([]),
                1,
                10,
                None,
            )
            .unwrap();
        let global_before = cache.invalidation_gen();
        let target_before = cache.target_invalidation_gen("remote:mac");
        assert_eq!(
            cache
                .invalidate_on_acl_change("personal", "remote:mac#aaa", 11)
                .unwrap(),
            1
        );
        assert_eq!(
            cache.invalidation_gen(),
            global_before,
            "global invalidation_gen must stay unchanged so sync_delta put_if_gen succeeds"
        );
        assert_ne!(
            cache.target_invalidation_gen("remote:mac"),
            target_before,
            "target_invalidation_gen must advance to fence stale federation writes"
        );
        assert!(
            !cache
                .put_if_target_gen(
                    target_before,
                    "personal",
                    "remote:mac#aaa",
                    "fed:search:10:q",
                    json!([]),
                    10,
                    10,
                    None,
                )
                .unwrap()
        );
        // Even with 0 matching entries left (e.g. after capacity eviction), advancing
        // acl_epoch from 11 -> 12 must STILL bump target_invalidation_gen without touching global_gen.
        let target_at_11 = cache.target_invalidation_gen("remote:mac");
        assert_eq!(
            cache
                .invalidate_on_acl_change("personal", "remote:mac#aaa", 12)
                .unwrap(),
            0
        );
        assert_eq!(cache.invalidation_gen(), global_before);
        assert_ne!(cache.target_invalidation_gen("remote:mac"), target_at_11);
        // Repeated call at the same epoch (12 -> 12) must NOT bump target_invalidation_gen.
        let target_at_12 = cache.target_invalidation_gen("remote:mac");
        assert_eq!(
            cache
                .invalidate_on_acl_change("personal", "remote:mac#aaa", 12)
                .unwrap(),
            0
        );
        assert_eq!(cache.target_invalidation_gen("remote:mac"), target_at_12);
        // Cold-start target with 0 entries (prev_epoch == None -> Some(77)) must bump once.
        let cold_before = cache.target_invalidation_gen("remote:cold");
        assert_eq!(
            cache
                .invalidate_on_acl_change("personal", "remote:cold#bbb", 77)
                .unwrap(),
            0
        );
        assert_eq!(cache.invalidation_gen(), global_before);
        assert_ne!(cache.target_invalidation_gen("remote:cold"), cold_before);
    }
}
