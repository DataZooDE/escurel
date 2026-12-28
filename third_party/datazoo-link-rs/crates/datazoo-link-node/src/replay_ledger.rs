use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use datazoo_link_core::{parse_strict_json, Clock, ErrorCode, LinkError, Result, SystemClock};
use fs2::FileExt;
use serde::{Deserialize, Serialize};

use crate::enrollment::{atomic_write_0600, open_lock_file_0600, open_private_file_nofollow};

pub const DEFAULT_MAX_REPLAY_ENTRIES: usize = 100_000;
pub const MAX_REPLAY_FILE_BYTES: usize = 16 << 20;

/// Unambiguous length-prefixed scope key for `(tenant_id, outpost_id)`.
pub fn make_enrollment_scope(tenant_id: &str, outpost_id: &str) -> String {
    format!("{}:{tenant_id}:{}:{outpost_id}", tenant_id.len(), outpost_id.len())
}

pub trait ReplayLedger: Send + Sync {
    fn reserve(
        &self,
        issuer: &str,
        enrollment_gen: u64,
        jti: &str,
        expires_at_ms: i64,
    ) -> bool;

    fn reserve_for_scope(
        &self,
        scope: &str,
        issuer: &str,
        enrollment_gen: u64,
        jti: &str,
        expires_at_ms: i64,
    ) -> bool;

    fn retire_generation(&self, enrollment_gen: u64) -> Result<()>;
    fn retire_scope(&self, scope: &str, enrollment_gen: u64) -> Result<()>;
    fn is_generation_retired(&self, enrollment_gen: u64) -> bool;
    fn is_scope_retired(&self, scope: &str, enrollment_gen: u64) -> bool;
    fn prune_expired(&self, cutoff_ms: i64) -> usize;
    fn clear_scope(&self, scope: &str) -> Result<()>;
    fn clear(&self);
    fn len(&self) -> usize;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct LedgerState {
    #[serde(default)]
    retired_through_gen: u64,
    #[serde(default)]
    retired_by_scope: BTreeMap<String, u64>,
    /// Keyed by length-prefixed `issuer || gen || jti`.
    #[serde(default)]
    entries: BTreeMap<String, i64>,
    /// Maps entry key -> enrollment scope so `unpair()` clears only the unpaired scope.
    #[serde(default)]
    entry_scopes: BTreeMap<String, String>,
}

impl LedgerState {
    fn entry_key(issuer: &str, enrollment_gen: u64, jti: &str) -> String {
        format!("{}:{issuer}|{enrollment_gen}|{}:{jti}", issuer.len(), jti.len())
    }

    fn is_scope_retired(&self, scope: &str, enrollment_gen: u64) -> bool {
        if enrollment_gen == 0 || enrollment_gen <= self.retired_through_gen {
            return true;
        }
        if !scope.is_empty() {
            if let Some(&gen) = self.retired_by_scope.get(scope) {
                if enrollment_gen <= gen {
                    return true;
                }
            }
        }
        false
    }

    fn prune_expired(&mut self, cutoff_ms: i64) -> usize {
        let before = self.entries.len();
        let entry_scopes = &mut self.entry_scopes;
        self.entries.retain(|k, exp| {
            let keep = *exp > cutoff_ms;
            if !keep {
                entry_scopes.remove(k);
            }
            keep
        });
        before - self.entries.len()
    }

    fn clear_scope(&mut self, scope: &str) -> bool {
        if scope.is_empty() {
            return false;
        }
        let before = self.entries.len();
        let entry_scopes = &mut self.entry_scopes;
        self.entries.retain(|k, _| {
            let drop_it = entry_scopes.get(k).map(String::as_str) == Some(scope);
            if drop_it {
                entry_scopes.remove(k);
            }
            !drop_it
        });
        self.entries.len() != before
    }

    /// Returns `(accepted, mutated)`. When `accepted == false` and no entries were pruned,
    /// `mutated == false` so `FileReplayLedger` skips unnecessary disk writes/fsyncs (replay-flood DoS guard).
    #[allow(clippy::too_many_arguments)]
    fn reserve_inner(
        &mut self,
        scope: &str,
        issuer: &str,
        enrollment_gen: u64,
        jti: &str,
        expires_at_ms: i64,
        now_ms: i64,
        max_entries: usize,
    ) -> (bool, bool) {
        if issuer.is_empty() || jti.is_empty() || enrollment_gen == 0 {
            return (false, false);
        }
        if self.is_scope_retired(scope, enrollment_gen) {
            return (false, false);
        }
        let key = Self::entry_key(issuer, enrollment_gen, jti);
        if self.entries.contains_key(&key) {
            return (false, false);
        }
        // Opportunistically prune expired entries so the file stays well below 16 MiB.
        let mut pruned = false;
        if self.entries.len() >= max_entries || self.entries.len() >= 1024 {
            pruned = self.prune_expired(now_ms) > 0;
        }
        if self.entries.len() >= max_entries {
            return (false, pruned);
        }
        self.entries.insert(key.clone(), expires_at_ms);
        if !scope.is_empty() {
            self.entry_scopes.insert(key, scope.to_owned());
        }
        (true, true)
    }
}

pub struct InMemoryReplayLedger {
    max_entries: usize,
    clock: Arc<dyn Clock>,
    state: Mutex<LedgerState>,
}

impl std::fmt::Debug for InMemoryReplayLedger {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InMemoryReplayLedger")
            .field("max_entries", &self.max_entries)
            .finish_non_exhaustive()
    }
}

impl InMemoryReplayLedger {
    pub fn new(max_entries: usize, clock: Option<Arc<dyn Clock>>) -> Self {
        Self {
            max_entries,
            clock: clock.unwrap_or_else(|| Arc::new(SystemClock)),
            state: Mutex::new(LedgerState::default()),
        }
    }
}

impl ReplayLedger for InMemoryReplayLedger {
    fn reserve(
        &self,
        issuer: &str,
        enrollment_gen: u64,
        jti: &str,
        expires_at_ms: i64,
    ) -> bool {
        self.reserve_for_scope("", issuer, enrollment_gen, jti, expires_at_ms)
    }

    fn reserve_for_scope(
        &self,
        scope: &str,
        issuer: &str,
        enrollment_gen: u64,
        jti: &str,
        expires_at_ms: i64,
    ) -> bool {
        let Ok(mut st) = self.state.lock() else {
            return false;
        };
        st.reserve_inner(
            scope,
            issuer,
            enrollment_gen,
            jti,
            expires_at_ms,
            self.clock.now_ms(),
            self.max_entries,
        )
        .0
    }

    fn retire_generation(&self, enrollment_gen: u64) -> Result<()> {
        let mut st = self
            .state
            .lock()
            .map_err(|_| LinkError::new(ErrorCode::InternalError, "replay ledger poisoned"))?;
        if enrollment_gen > st.retired_through_gen {
            st.retired_through_gen = enrollment_gen;
        }
        Ok(())
    }

    fn retire_scope(&self, scope: &str, enrollment_gen: u64) -> Result<()> {
        if scope.is_empty() || enrollment_gen == 0 {
            return Ok(());
        }
        let mut st = self
            .state
            .lock()
            .map_err(|_| LinkError::new(ErrorCode::InternalError, "replay ledger poisoned"))?;
        let entry = st.retired_by_scope.entry(scope.to_owned()).or_insert(0);
        if enrollment_gen > *entry {
            *entry = enrollment_gen;
        }
        Ok(())
    }

    fn is_generation_retired(&self, enrollment_gen: u64) -> bool {
        self.state
            .lock()
            .map(|st| enrollment_gen == 0 || enrollment_gen <= st.retired_through_gen)
            .unwrap_or(true)
    }

    fn is_scope_retired(&self, scope: &str, enrollment_gen: u64) -> bool {
        self.state
            .lock()
            .map(|st| st.is_scope_retired(scope, enrollment_gen))
            .unwrap_or(true)
    }

    fn prune_expired(&self, cutoff_ms: i64) -> usize {
        self.state
            .lock()
            .map(|mut st| st.prune_expired(cutoff_ms))
            .unwrap_or(0)
    }

    fn clear_scope(&self, scope: &str) -> Result<()> {
        let mut st = self
            .state
            .lock()
            .map_err(|_| LinkError::new(ErrorCode::InternalError, "replay ledger poisoned"))?;
        st.clear_scope(scope);
        Ok(())
    }

    fn clear(&self) {
        if let Ok(mut st) = self.state.lock() {
            st.entries.clear();
            st.entry_scopes.clear();
        }
    }

    fn len(&self) -> usize {
        self.state.lock().map(|st| st.entries.len()).unwrap_or(0)
    }
}

/// Thread-safe AND inter-process-safe file-backed durable `ReplayLedger` using `fs2` file locks,
/// reload-under-lock, and atomic temp-file write + `file.sync_all()` + `fs::rename` (with `0600`
/// mode and parent-dir `sync_all()` on Unix; best-effort without directory fsync on non-Unix, so
/// Windows callers must store this file inside a private user-profile directory).
pub struct FileReplayLedger {
    path: PathBuf,
    lock_path: PathBuf,
    max_entries: usize,
    clock: Arc<dyn Clock>,
    mu: Mutex<()>,
}

impl std::fmt::Debug for FileReplayLedger {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileReplayLedger")
            .field("path", &self.path)
            .field("max_entries", &self.max_entries)
            .finish_non_exhaustive()
    }
}

impl FileReplayLedger {
    pub fn new(
        path: impl Into<PathBuf>,
        max_entries: usize,
        clock: Option<Arc<dyn Clock>>,
    ) -> Result<Self> {
        let path = path.into();
        let lock_path = PathBuf::from(format!("{}.lock", path.display()));
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent).map_err(|e| {
                LinkError::new(ErrorCode::IoError, format!("replay ledger mkdir failed: {e}"))
            })?;
        }
        Ok(Self {
            path,
            lock_path,
            max_entries,
            clock: clock.unwrap_or_else(|| Arc::new(SystemClock)),
            mu: Mutex::new(()),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn with_locked_state<T>(
        &self,
        f: impl FnOnce(&mut LedgerState) -> (T, bool),
    ) -> Result<T> {
        let _mg = self
            .mu
            .lock()
            .map_err(|_| LinkError::new(ErrorCode::InternalError, "replay ledger poisoned"))?;
        let lock_file = open_lock_file_0600(&self.lock_path)?;
        lock_file
            .lock_exclusive()
            .map_err(|e| LinkError::new(ErrorCode::IoError, format!("replay lock acquire: {e}")))?;

        let mut st = if let Some(mut file) = open_private_file_nofollow(&self.path)? {
            let mut bytes = Vec::new();
            std::io::Read::read_to_end(&mut file, &mut bytes).map_err(|e| {
                LinkError::new(ErrorCode::IoError, format!("replay ledger read: {e}"))
            })?;
            if bytes.len() > MAX_REPLAY_FILE_BYTES {
                return Err(LinkError::new(
                    ErrorCode::PayloadTooLarge,
                    "replay ledger file exceeds 16 MiB cap",
                ));
            }
            let _ = parse_strict_json(&bytes)?;
            serde_json::from_slice::<LedgerState>(&bytes).map_err(|_| {
                LinkError::new(ErrorCode::MalformedInput, "corrupt replay ledger JSON")
            })?
        } else {
            LedgerState::default()
        };

        let (out, mutated) = f(&mut st);
        if mutated {
            let mut encoded = serde_json::to_vec(&st).map_err(|_| {
                LinkError::new(ErrorCode::InternalError, "replay ledger serialize failed")
            })?;
            if encoded.len() > MAX_REPLAY_FILE_BYTES {
                // Prune expired entries once before failing closed to avoid permanent 16 MiB lockout.
                let now_ms = self.clock.now_ms();
                if st.prune_expired(now_ms) > 0 {
                    encoded = serde_json::to_vec(&st).map_err(|_| {
                        LinkError::new(ErrorCode::InternalError, "replay ledger serialize failed")
                    })?;
                }
                if encoded.len() > MAX_REPLAY_FILE_BYTES {
                    let _ = lock_file.unlock();
                    return Err(LinkError::new(
                        ErrorCode::PayloadTooLarge,
                        "replay ledger exceeds 16 MiB hard cap even after pruning",
                    ));
                }
            }
            atomic_write_0600(&self.path, &encoded)?;
        }
        let _ = lock_file.unlock();
        Ok(out)
    }
}

impl ReplayLedger for FileReplayLedger {
    fn reserve(
        &self,
        issuer: &str,
        enrollment_gen: u64,
        jti: &str,
        expires_at_ms: i64,
    ) -> bool {
        self.reserve_for_scope("", issuer, enrollment_gen, jti, expires_at_ms)
    }

    fn reserve_for_scope(
        &self,
        scope: &str,
        issuer: &str,
        enrollment_gen: u64,
        jti: &str,
        expires_at_ms: i64,
    ) -> bool {
        self.with_locked_state(|st| {
            st.reserve_inner(
                scope,
                issuer,
                enrollment_gen,
                jti,
                expires_at_ms,
                self.clock.now_ms(),
                self.max_entries,
            )
        })
        .unwrap_or(false)
    }

    fn retire_generation(&self, enrollment_gen: u64) -> Result<()> {
        self.with_locked_state(|st| {
            let changed = enrollment_gen > st.retired_through_gen;
            if changed {
                st.retired_through_gen = enrollment_gen;
            }
            ((), changed)
        })
    }

    fn retire_scope(&self, scope: &str, enrollment_gen: u64) -> Result<()> {
        if scope.is_empty() || enrollment_gen == 0 {
            return Ok(());
        }
        self.with_locked_state(|st| {
            let entry = st.retired_by_scope.entry(scope.to_owned()).or_insert(0);
            let changed = enrollment_gen > *entry;
            if changed {
                *entry = enrollment_gen;
            }
            ((), changed)
        })
    }

    fn is_generation_retired(&self, enrollment_gen: u64) -> bool {
        self.with_locked_state(|st| {
            (
                enrollment_gen == 0 || enrollment_gen <= st.retired_through_gen,
                false,
            )
        })
        .unwrap_or(true)
    }

    fn is_scope_retired(&self, scope: &str, enrollment_gen: u64) -> bool {
        self.with_locked_state(|st| (st.is_scope_retired(scope, enrollment_gen), false))
            .unwrap_or(true)
    }

    fn prune_expired(&self, cutoff_ms: i64) -> usize {
        self.with_locked_state(|st| {
            let n = st.prune_expired(cutoff_ms);
            (n, n > 0)
        })
        .unwrap_or(0)
    }

    fn clear_scope(&self, scope: &str) -> Result<()> {
        self.with_locked_state(|st| {
            let changed = st.clear_scope(scope);
            ((), changed)
        })
    }

    fn clear(&self) {
        let _ = self.with_locked_state(|st| {
            let changed = !st.entries.is_empty();
            st.entries.clear();
            st.entry_scopes.clear();
            ((), changed)
        });
    }

    fn len(&self) -> usize {
        self.with_locked_state(|st| (st.entries.len(), false))
            .unwrap_or(0)
    }
}
