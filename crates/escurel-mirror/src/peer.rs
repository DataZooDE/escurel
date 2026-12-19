//! Ownerless multi-peer remote sync engine (`ESCUREL_MIRROR_MODE=peer`).
//!
//! Multiple devices (e.g. MacBook + Windows PC) or 2–15 co-workers sync
//! against the SAME [`RemoteStore`] folder simultaneously:
//! - NEVER writes an exclusive `mirror-instance-id` / `escurel-owner.json`
//!   marker or probe folder into the remote store, and NEVER locks peers
//!   read-only on `other_owner`.
//! - Writes ONLY canonical Markdown pages (`<kind>/<id>.md`) and surfaced
//!   conflict copies (`<kind>/<id>.conflict-<device>-<ts>.md`) to the remote
//!   store — ZERO `.escurel/` cache files and ZERO `.duckdb` files.
//! - Keeps device-local sync state (`last_change_token`, per-page
//!   `{remote_id, remote_version, sha256}`, surfaced conflicts) strictly in
//!   OS-local `<local_state_dir>/peer-state.json`, written atomically.
//! - Concurrent conflicting edits never overwrite silently and never deadlock
//!   behind four-eyes approvals: on `StoreError::Changed`, the remote head is
//!   pulled as canonical and this device's edit is surfaced to
//!   `<kind>/<id>.conflict-<device>-<ts>.md` locally and remotely.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use bytes::Bytes;
use escurel_storage::remote::sha256_hex;
use escurel_storage::sequenced::sequenced;
use escurel_storage::{
    ChangesSince, EntryKind, Key, RemoteEntry, RemoteMeta, RemoteRef, RemoteStore, StoreError,
};
use serde::{Deserialize, Serialize};

use crate::conflict::{
    make_conflict_remote_path, parse_conflict_remote_path, sanitize_device_segment,
};
use crate::db::now_ms;
use crate::owner::own_path;
use crate::{
    Codec, DEFAULT_MAX_REMOTE_BYTES, MirrorError, MirrorScope, ORIGINALS_FOLDER, PlainCodec,
    WorkingCopy,
};

/// Filename of the device-local sync state stored inside `local_state_dir`.
pub const PEER_STATE_FILE: &str = "peer-state.json";

const PEER_STATE_VERSION: u32 = 1;
const MAX_CONFLICT_RETRIES: usize = 16;

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Tuning and codec options for [`PeerMirror`].
#[derive(Debug, Clone)]
pub struct PeerOptions {
    pub codec: Arc<dyn Codec>,
    pub max_remote_bytes: u64,
    pub remote_timeout: Duration,
    /// Optional local synced folder path that `local_state_dir` must never
    /// overlap (enforced by [`PeerMirror::open`] via [`paths_overlap`]).
    pub sync_path: Option<PathBuf>,
}

impl Default for PeerOptions {
    fn default() -> Self {
        Self {
            codec: Arc::new(PlainCodec),
            max_remote_bytes: DEFAULT_MAX_REMOTE_BYTES,
            remote_timeout: Duration::from_secs(10),
            sync_path: None,
        }
    }
}

/// Per-page remote state persisted in `<local_state_dir>/peer-state.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerPageState {
    pub remote_id: String,
    pub remote_version: String,
    pub sha256: String,
    /// SHA-256 of the decoded local working-copy Markdown at last sync.
    #[serde(default)]
    pub local_sha256: String,
    pub remote_path: String,
}

/// Surfaced conflict recorded when concurrent edits hit `StoreError::Changed`
/// or when a peer's conflict file is pulled from the remote store.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerConflict {
    pub page_id: String,
    pub remote_path: String,
    pub conflict_page_id: String,
    pub conflict_remote_path: String,
    pub device_id: String,
    pub detected_at_ms: i64,
}

/// Status summary returned by [`PeerMirror::status`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerStatus {
    pub device_id: String,
    pub synced_pages: usize,
    pub conflicts: Vec<PeerConflict>,
    pub last_sync_at: Option<i64>,
    pub last_change_token: Option<String>,
}

/// Result of [`PeerMirror::pull_changes`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullReport {
    pub full_listing: bool,
    pub checked: usize,
    pub pulled: Vec<String>,
    pub skipped_unchanged: usize,
    pub removed: Vec<String>,
    pub conflicts_discovered: Vec<String>,
    pub skipped_ignored: usize,
    pub problems: Vec<String>,
}

/// Result of [`PeerMirror::push_page`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PushOutcome {
    Created {
        page_id: String,
        remote_path: String,
        version: String,
    },
    Updated {
        page_id: String,
        remote_path: String,
        version: String,
    },
    Unchanged {
        page_id: String,
        remote_path: String,
        version: String,
    },
    Conflict {
        page_id: String,
        remote_path: String,
        conflict_page_id: String,
        conflict_remote_path: String,
        remote_version: String,
    },
}

/// Result of [`PeerMirror::push_delete`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeleteOutcome {
    Deleted {
        page_id: String,
        remote_path: String,
    },
    AlreadyAbsent {
        page_id: String,
    },
    Conflict {
        page_id: String,
        remote_path: String,
        remote_version: String,
    },
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct PersistedPeerState {
    version: u32,
    device_id: String,
    last_change_token: Option<String>,
    last_sync_at: Option<i64>,
    pages: BTreeMap<String, PeerPageState>,
    conflicts: Vec<PeerConflict>,
    #[serde(default)]
    tombstones: BTreeMap<String, i64>,
}

/// Ownerless multi-peer mirror client.
pub struct PeerMirror {
    tenant: String,
    device_id: String,
    state_path: PathBuf,
    scope: MirrorScope,
    remote: Arc<dyn RemoteStore>,
    options: PeerOptions,
    state: std::sync::Mutex<PersistedPeerState>,
    op_lock: tokio::sync::Mutex<()>,
}

impl PeerMirror {
    /// Open (or initialize) a [`PeerMirror`] using strictly device-local state.
    ///
    /// Never writes any ownership marker or database file into the remote
    /// store.
    ///
    /// # Errors
    ///
    /// Returns [`MirrorError::StartRefused`] if `tenant` or `device_id` is
    /// blank, or [`MirrorError::Io`] if the local state directory or state
    /// file cannot be read or created.
    pub fn open(
        local_state_dir: &Path,
        tenant: &str,
        device_id: &str,
        scope: MirrorScope,
        remote: Arc<dyn RemoteStore>,
        options: PeerOptions,
    ) -> Result<Self, MirrorError> {
        let tenant = tenant.trim();
        if tenant.is_empty() {
            return Err(MirrorError::StartRefused(
                "peer mirror tenant must not be empty".to_owned(),
            ));
        }
        let device_id = device_id.trim();
        if device_id.is_empty() {
            return Err(MirrorError::StartRefused(
                "peer mirror device_id must not be empty".to_owned(),
            ));
        }
        if let Some(sync_path) = options.sync_path.as_deref()
            && paths_overlap(local_state_dir, sync_path)
        {
            return Err(MirrorError::StartRefused(format!(
                "peer state directory {} must not overlap synced folder {}",
                local_state_dir.display(),
                sync_path.display()
            )));
        }

        std::fs::create_dir_all(local_state_dir)?;
        let state_path = local_state_dir.join(PEER_STATE_FILE);
        let state = load_state(&state_path, device_id)?;

        Ok(Self {
            tenant: tenant.to_owned(),
            device_id: device_id.to_owned(),
            state_path,
            scope,
            remote,
            options,
            state: std::sync::Mutex::new(state),
            op_lock: tokio::sync::Mutex::new(()),
        })
    }

    /// Snapshot of this device's sync state and surfaced conflicts.
    #[must_use]
    pub fn status(&self) -> PeerStatus {
        let guard = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        PeerStatus {
            device_id: self.device_id.clone(),
            synced_pages: guard.pages.len(),
            conflicts: guard.conflicts.clone(),
            last_sync_at: guard.last_sync_at,
            last_change_token: guard.last_change_token.clone(),
        }
    }

    /// Path to this device's local `peer-state.json`.
    #[must_use]
    pub fn state_path(&self) -> &Path {
        &self.state_path
    }

    /// Device identifier used in conflict copy filenames.
    #[must_use]
    pub fn device_id(&self) -> &str {
        &self.device_id
    }

    /// Mirrored scope for this peer.
    #[must_use]
    pub fn scope(&self) -> &MirrorScope {
        &self.scope
    }

    /// Shared remote store handle.
    #[must_use]
    pub fn remote(&self) -> &Arc<dyn RemoteStore> {
        &self.remote
    }

    /// Poll the remote store's change feed (falling back to `list_folder` when
    /// no token is stored or the token expired), skip unchanged pages via
    /// local SHA-256, and apply new or updated pages to `wc`.
    ///
    /// # Errors
    ///
    /// Returns [`MirrorError`] if the remote store fails, the working copy
    /// refuses an apply, or `peer-state.json` cannot be persisted.
    pub async fn pull_changes(&self, wc: &dyn WorkingCopy) -> Result<PullReport, MirrorError> {
        let _op = self.op_lock.lock().await;
        let mut working = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let mut report = PullReport::default();

        let used_incremental = if let Some(token) = working.last_change_token.clone() {
            match self.bounded(self.remote.changes(&token)).await {
                Ok(ChangesSince::Changes(ch)) => {
                    let entries = dedupe_entries(ch.entries);
                    for entry in entries {
                        self.process_change_entry(wc, &entry, &mut working, &mut report)
                            .await?;
                    }
                    working.last_change_token = Some(ch.token);
                    true
                }
                Ok(ChangesSince::Expired) => false,
                Err(StoreError::Io(e)) if e.kind() == std::io::ErrorKind::Unsupported => false,
                Err(e) => return Err(MirrorError::Store(e)),
            }
        } else {
            false
        };

        if !used_incremental {
            report.full_listing = true;
            let token_before = match self.bounded(self.remote.change_token()).await {
                Ok(tok) => Some(tok),
                Err(StoreError::Io(e)) if e.kind() == std::io::ErrorKind::Unsupported => None,
                Err(e) => return Err(MirrorError::Store(e)),
            };
            let pre_existing_pages: Vec<String> = working.pages.keys().cloned().collect();
            let entries = self.bounded(self.remote.list_folder()).await?;
            let mut seen_pages = HashSet::new();

            for entry in entries {
                if let Some(page_id) = self
                    .process_live_entry(wc, &entry, &mut working, &mut report)
                    .await?
                {
                    seen_pages.insert(page_id);
                }
            }

            let gone_pages: Vec<String> = pre_existing_pages
                .into_iter()
                .filter(|p| !seen_pages.contains(p))
                .collect();
            for page_id in gone_pages {
                self.remove_tracked_page(wc, &page_id, &mut working, &mut report)
                    .await?;
            }
            working.last_change_token = token_before;
        }

        working.last_sync_at = Some(now_ms());
        save_state_atomic(&self.state_path, &working)?;
        *self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = working;
        Ok(report)
    }

    /// Push `content` for `page_id` to the remote store using optimistic CAS.
    ///
    /// Creates the remote file if absent locally, or calls `replace` expecting
    /// the last pulled `remote_version`. On [`StoreError::Changed`], pulls the
    /// remote head as canonical, surfaces this device's conflicting edit to
    /// `<kind>/<id>.conflict-<device>-<ts>.md` locally and remotely, and
    /// records the conflict in [`PeerStatus::conflicts`].
    ///
    /// # Errors
    ///
    /// Returns [`MirrorError::NotMirrored`] if `page_id` is outside `scope`,
    /// [`MirrorError::Codec`] if encoding/decoding fails, or [`MirrorError::Store`]
    /// on remote transport failure.
    pub async fn push_page(
        &self,
        wc: &dyn WorkingCopy,
        page_id: &str,
        content: &str,
        principal: Option<&str>,
    ) -> Result<PushOutcome, MirrorError> {
        let Some(remote_path) = self.scope.remote_path(page_id) else {
            return Err(MirrorError::NotMirrored(page_id.to_owned()));
        };
        let encoded = self.options.codec.encode(content)?;
        let encoded_bytes = Bytes::from(encoded);
        let encoded_sha = sha256_hex(&encoded_bytes);
        let local_sha = sha256_hex(content.as_bytes());
        let key = self.remote_key(&remote_path)?;

        let _op = self.op_lock.lock().await;
        let mut working = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();

        let existing = working.pages.get(page_id).cloned();
        let outcome = match existing {
            Some(prev) if prev.sha256 == encoded_sha => {
                // Ensure local working copy matches what was already synced.
                let current_local = wc
                    .accepted(page_id)
                    .await
                    .map_err(|e| MirrorError::WorkingCopy(e.to_string()))?;
                if current_local.as_deref() != Some(content) {
                    apply_working_copy(wc, page_id, content, principal).await?;
                }
                return Ok(PushOutcome::Unchanged {
                    page_id: page_id.to_owned(),
                    remote_path,
                    version: prev.remote_version,
                });
            }
            Some(prev) => {
                let remote_ref = RemoteRef {
                    key: key.clone(),
                    id: prev.remote_id.clone(),
                };
                match self
                    .bounded(self.remote.replace(
                        &remote_ref,
                        encoded_bytes.clone(),
                        &prev.remote_version,
                    ))
                    .await
                {
                    Ok(meta) => {
                        apply_working_copy(wc, page_id, content, principal).await?;
                        working.tombstones.remove(page_id);
                        working.pages.insert(
                            page_id.to_owned(),
                            PeerPageState {
                                remote_id: meta.file.id,
                                remote_version: meta.version.clone(),
                                sha256: encoded_sha,
                                local_sha256: local_sha,
                                remote_path: remote_path.clone(),
                            },
                        );
                        PushOutcome::Updated {
                            page_id: page_id.to_owned(),
                            remote_path,
                            version: meta.version,
                        }
                    }
                    Err(StoreError::Changed(_)) => {
                        if let Some(meta) = self.bounded(self.remote.stat(&key)).await? {
                            self.resolve_conflict(
                                wc,
                                page_id,
                                &remote_path,
                                &key,
                                content,
                                &encoded_bytes,
                                &encoded_sha,
                                &local_sha,
                                principal,
                                &meta.file,
                                &mut working,
                            )
                            .await?
                        } else {
                            self.recover_missing_stat_on_conflict(
                                wc,
                                page_id,
                                &remote_path,
                                &key,
                                content,
                                &encoded_bytes,
                                &encoded_sha,
                                &local_sha,
                                principal,
                                &remote_ref,
                                &mut working,
                            )
                            .await?
                        }
                    }
                    Err(StoreError::NotFound(_)) => {
                        if let Some(meta) = self.bounded(self.remote.stat(&key)).await? {
                            self.resolve_conflict(
                                wc,
                                page_id,
                                &remote_path,
                                &key,
                                content,
                                &encoded_bytes,
                                &encoded_sha,
                                &local_sha,
                                principal,
                                &meta.file,
                                &mut working,
                            )
                            .await?
                        } else {
                            self.create_or_conflict(
                                wc,
                                page_id,
                                &remote_path,
                                &key,
                                content,
                                &encoded_bytes,
                                &encoded_sha,
                                &local_sha,
                                principal,
                                &mut working,
                            )
                            .await?
                        }
                    }
                    Err(e) => return Err(MirrorError::Store(e)),
                }
            }
            None => {
                self.create_or_conflict(
                    wc,
                    page_id,
                    &remote_path,
                    &key,
                    content,
                    &encoded_bytes,
                    &encoded_sha,
                    &local_sha,
                    principal,
                    &mut working,
                )
                .await?
            }
        };

        working.last_sync_at = Some(now_ms());
        save_state_atomic(&self.state_path, &working)?;
        *self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = working;
        Ok(outcome)
    }

    /// Propagate a local deletion of `page_id` conditionally to the remote
    /// store.
    ///
    /// Uses optimistic CAS on the tracked `remote_version`. If a peer modified
    /// the file concurrently (`StoreError::Changed`), refuses to delete and
    /// instead pulls the remote head back into `wc` returning
    /// [`DeleteOutcome::Conflict`].
    ///
    /// # Errors
    ///
    /// Returns [`MirrorError::NotMirrored`] if `page_id` is outside `scope`,
    /// [`MirrorError::Codec`] if decoding a concurrent remote head fails, or
    /// [`MirrorError::Store`] on remote transport failure.
    pub async fn push_delete(
        &self,
        wc: &dyn WorkingCopy,
        page_id: &str,
    ) -> Result<DeleteOutcome, MirrorError> {
        let Some(remote_path) = self.scope.remote_path(page_id) else {
            return Err(MirrorError::NotMirrored(page_id.to_owned()));
        };
        let key = self.remote_key(&remote_path)?;

        let _op = self.op_lock.lock().await;
        let mut working = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();

        let outcome = match working.pages.get(page_id).cloned() {
            None => {
                if let Some(meta) = self.bounded(self.remote.stat(&key)).await? {
                    let version = self
                        .adopt_remote_head_on_delete_conflict(
                            wc,
                            page_id,
                            &remote_path,
                            &meta.file,
                            &mut working,
                        )
                        .await?;
                    DeleteOutcome::Conflict {
                        page_id: page_id.to_owned(),
                        remote_path,
                        remote_version: version,
                    }
                } else {
                    working.tombstones.insert(page_id.to_owned(), now_ms());
                    DeleteOutcome::AlreadyAbsent {
                        page_id: page_id.to_owned(),
                    }
                }
            }
            Some(prev) => {
                let remote_ref = RemoteRef {
                    key: key.clone(),
                    id: prev.remote_id.clone(),
                };
                match self
                    .bounded(self.remote.delete(&remote_ref, &prev.remote_version))
                    .await
                {
                    Ok(()) => {
                        working.pages.remove(page_id);
                        working.conflicts.retain(|c| {
                            c.conflict_remote_path != prev.remote_path
                                && c.remote_path != prev.remote_path
                        });
                        working.tombstones.insert(page_id.to_owned(), now_ms());
                        DeleteOutcome::Deleted {
                            page_id: page_id.to_owned(),
                            remote_path,
                        }
                    }
                    Err(StoreError::NotFound(_)) => {
                        if let Some(meta) = self.bounded(self.remote.stat(&key)).await? {
                            let version = self
                                .adopt_remote_head_on_delete_conflict(
                                    wc,
                                    page_id,
                                    &remote_path,
                                    &meta.file,
                                    &mut working,
                                )
                                .await?;
                            DeleteOutcome::Conflict {
                                page_id: page_id.to_owned(),
                                remote_path,
                                remote_version: version,
                            }
                        } else {
                            working.pages.remove(page_id);
                            working.conflicts.retain(|c| {
                                c.conflict_remote_path != prev.remote_path
                                    && c.remote_path != prev.remote_path
                            });
                            working.tombstones.insert(page_id.to_owned(), now_ms());
                            DeleteOutcome::Deleted {
                                page_id: page_id.to_owned(),
                                remote_path,
                            }
                        }
                    }
                    Err(StoreError::Changed(_)) => {
                        let head_meta = self.bounded(self.remote.stat(&key)).await?;
                        if let Some(meta) = head_meta {
                            let version = self
                                .adopt_remote_head_on_delete_conflict(
                                    wc,
                                    page_id,
                                    &remote_path,
                                    &meta.file,
                                    &mut working,
                                )
                                .await?;
                            DeleteOutcome::Conflict {
                                page_id: page_id.to_owned(),
                                remote_path,
                                remote_version: version,
                            }
                        } else {
                            match self
                                .adopt_remote_head_on_delete_conflict(
                                    wc,
                                    page_id,
                                    &remote_path,
                                    &remote_ref,
                                    &mut working,
                                )
                                .await
                            {
                                Ok(version) => DeleteOutcome::Conflict {
                                    page_id: page_id.to_owned(),
                                    remote_path,
                                    remote_version: version,
                                },
                                Err(MirrorError::Store(StoreError::NotFound(_))) => {
                                    working.pages.remove(page_id);
                                    working.conflicts.retain(|c| {
                                        c.conflict_remote_path != prev.remote_path
                                            && c.remote_path != prev.remote_path
                                    });
                                    working.tombstones.insert(page_id.to_owned(), now_ms());
                                    DeleteOutcome::Deleted {
                                        page_id: page_id.to_owned(),
                                        remote_path,
                                    }
                                }
                                Err(e) => return Err(e),
                            }
                        }
                    }
                    Err(e) => return Err(MirrorError::Store(e)),
                }
            }
        };

        working.last_sync_at = Some(now_ms());
        save_state_atomic(&self.state_path, &working)?;
        *self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = working;
        Ok(outcome)
    }

    async fn adopt_remote_head_on_delete_conflict(
        &self,
        wc: &dyn WorkingCopy,
        page_id: &str,
        remote_path: &str,
        head_ref: &RemoteRef,
        working: &mut PersistedPeerState,
    ) -> Result<String, MirrorError> {
        let head = self.bounded(self.remote.read(head_ref)).await?;
        let head_sha = sha256_hex(&head.body);
        let accepted = wc
            .accepted(page_id)
            .await
            .map_err(|e| MirrorError::WorkingCopy(e.to_string()))?;
        let decoded = self.options.codec.decode(&head.body, accepted.as_deref())?;
        let local_sha = sha256_hex(decoded.content.as_bytes());
        apply_working_copy(wc, page_id, &decoded.content, head.meta.editor.as_deref()).await?;
        working.tombstones.remove(page_id);
        working.pages.insert(
            page_id.to_owned(),
            PeerPageState {
                remote_id: head.meta.file.id,
                remote_version: head.meta.version.clone(),
                sha256: head_sha,
                local_sha256: local_sha,
                remote_path: remote_path.to_owned(),
            },
        );
        Ok(head.meta.version)
    }

    #[allow(clippy::too_many_arguments)]
    async fn recover_missing_stat_on_conflict(
        &self,
        wc: &dyn WorkingCopy,
        page_id: &str,
        remote_path: &str,
        key: &Key,
        content: &str,
        encoded_bytes: &Bytes,
        encoded_sha: &str,
        local_sha: &str,
        principal: Option<&str>,
        stale_ref: &RemoteRef,
        working: &mut PersistedPeerState,
    ) -> Result<PushOutcome, MirrorError> {
        match self.bounded(self.remote.lookup(&stale_ref.id)).await {
            Ok(Some(entry)) if entry.path.as_deref() == Some(remote_path) => {
                let live_ref = RemoteRef {
                    key: key.clone(),
                    id: entry.id,
                };
                self.resolve_conflict(
                    wc,
                    page_id,
                    remote_path,
                    key,
                    content,
                    encoded_bytes,
                    encoded_sha,
                    local_sha,
                    principal,
                    &live_ref,
                    working,
                )
                .await
            }
            Ok(Some(_)) | Ok(None) => {
                // Remote file was deleted or moved to a different path; `key` is vacant.
                self.create_or_conflict(
                    wc,
                    page_id,
                    remote_path,
                    key,
                    content,
                    encoded_bytes,
                    encoded_sha,
                    local_sha,
                    principal,
                    working,
                )
                .await
            }
            Err(StoreError::Io(e)) if e.kind() == std::io::ErrorKind::Unsupported => {
                self.resolve_conflict(
                    wc,
                    page_id,
                    remote_path,
                    key,
                    content,
                    encoded_bytes,
                    encoded_sha,
                    local_sha,
                    principal,
                    stale_ref,
                    working,
                )
                .await
            }
            Err(e) => Err(MirrorError::Store(e)),
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn create_remote_page(
        &self,
        wc: &dyn WorkingCopy,
        page_id: &str,
        remote_path: &str,
        key: &Key,
        content: &str,
        encoded_bytes: &Bytes,
        encoded_sha: &str,
        local_sha: &str,
        principal: Option<&str>,
        working: &mut PersistedPeerState,
    ) -> Result<PushOutcome, MirrorError> {
        let meta = self
            .bounded(self.remote.create(key, encoded_bytes.clone()))
            .await?;
        apply_working_copy(wc, page_id, content, principal).await?;
        working.tombstones.remove(page_id);
        working.pages.insert(
            page_id.to_owned(),
            PeerPageState {
                remote_id: meta.file.id,
                remote_version: meta.version.clone(),
                sha256: encoded_sha.to_owned(),
                local_sha256: local_sha.to_owned(),
                remote_path: remote_path.to_owned(),
            },
        );
        Ok(PushOutcome::Created {
            page_id: page_id.to_owned(),
            remote_path: remote_path.to_owned(),
            version: meta.version,
        })
    }

    #[allow(clippy::too_many_arguments)]
    async fn create_or_conflict(
        &self,
        wc: &dyn WorkingCopy,
        page_id: &str,
        remote_path: &str,
        key: &Key,
        content: &str,
        encoded_bytes: &Bytes,
        encoded_sha: &str,
        local_sha: &str,
        principal: Option<&str>,
        working: &mut PersistedPeerState,
    ) -> Result<PushOutcome, MirrorError> {
        match self
            .create_remote_page(
                wc,
                page_id,
                remote_path,
                key,
                content,
                encoded_bytes,
                encoded_sha,
                local_sha,
                principal,
                working,
            )
            .await
        {
            Ok(outcome) => Ok(outcome),
            Err(MirrorError::Store(StoreError::Changed(_))) => {
                if let Some(head_meta) = self.bounded(self.remote.stat(key)).await? {
                    self.resolve_conflict(
                        wc,
                        page_id,
                        remote_path,
                        key,
                        content,
                        encoded_bytes,
                        encoded_sha,
                        local_sha,
                        principal,
                        &head_meta.file,
                        working,
                    )
                    .await
                } else {
                    self.create_remote_page(
                        wc,
                        page_id,
                        remote_path,
                        key,
                        content,
                        encoded_bytes,
                        encoded_sha,
                        local_sha,
                        principal,
                        working,
                    )
                    .await
                }
            }
            Err(e) => Err(e),
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn resolve_conflict(
        &self,
        wc: &dyn WorkingCopy,
        page_id: &str,
        remote_path: &str,
        key: &Key,
        content: &str,
        encoded_bytes: &Bytes,
        encoded_sha: &str,
        local_sha: &str,
        principal: Option<&str>,
        head_ref: &RemoteRef,
        working: &mut PersistedPeerState,
    ) -> Result<PushOutcome, MirrorError> {
        let head = match self.bounded(self.remote.read(head_ref)).await {
            Ok(h) if h.meta.file.key == *key => h,
            Ok(_) | Err(StoreError::NotFound(_)) => {
                // Stale ref either disappeared or now lives at a different path.
                return self
                    .create_remote_page(
                        wc,
                        page_id,
                        remote_path,
                        key,
                        content,
                        encoded_bytes,
                        encoded_sha,
                        local_sha,
                        principal,
                        working,
                    )
                    .await;
            }
            Err(e) => return Err(MirrorError::Store(e)),
        };
        let head_sha = sha256_hex(&head.body);
        let accepted = wc
            .accepted(page_id)
            .await
            .map_err(|e| MirrorError::WorkingCopy(e.to_string()))?;
        let decoded = self.options.codec.decode(&head.body, accepted.as_deref())?;
        let decoded_local_sha = sha256_hex(decoded.content.as_bytes());

        // Converged identically on both peers — no conflict copy needed.
        if head_sha == encoded_sha {
            apply_working_copy(wc, page_id, &decoded.content, head.meta.editor.as_deref()).await?;
            working.tombstones.remove(page_id);
            working.pages.insert(
                page_id.to_owned(),
                PeerPageState {
                    remote_id: head.meta.file.id,
                    remote_version: head.meta.version.clone(),
                    sha256: head_sha,
                    local_sha256: decoded_local_sha,
                    remote_path: remote_path.to_owned(),
                },
            );
            return Ok(PushOutcome::Updated {
                page_id: page_id.to_owned(),
                remote_path: remote_path.to_owned(),
                version: head.meta.version,
            });
        }

        let ts_ms = now_ms();
        let device_seg = sanitize_device_segment(&self.device_id);
        let (conflict_remote_path, conflict_meta) = self
            .create_conflict_remote(remote_path, &device_seg, ts_ms, encoded_bytes)
            .await?;
        let conflict_page_id = format!("markdown/instances/{conflict_remote_path}");

        // 1. Canonical page becomes remote head.
        apply_working_copy(wc, page_id, &decoded.content, head.meta.editor.as_deref()).await?;
        // 2. Conflicting local edit is preserved in the surfaced conflict copy.
        apply_working_copy(wc, &conflict_page_id, content, principal).await?;

        working.tombstones.remove(page_id);
        working.pages.insert(
            page_id.to_owned(),
            PeerPageState {
                remote_id: head.meta.file.id,
                remote_version: head.meta.version.clone(),
                sha256: head_sha,
                local_sha256: decoded_local_sha,
                remote_path: remote_path.to_owned(),
            },
        );
        working.pages.insert(
            conflict_page_id.clone(),
            PeerPageState {
                remote_id: conflict_meta.file.id,
                remote_version: conflict_meta.version,
                sha256: encoded_sha.to_owned(),
                local_sha256: local_sha.to_owned(),
                remote_path: conflict_remote_path.clone(),
            },
        );
        record_conflict(
            &mut working.conflicts,
            PeerConflict {
                page_id: page_id.to_owned(),
                remote_path: remote_path.to_owned(),
                conflict_page_id: conflict_page_id.clone(),
                conflict_remote_path: conflict_remote_path.clone(),
                device_id: self.device_id.clone(),
                detected_at_ms: ts_ms,
            },
        );

        Ok(PushOutcome::Conflict {
            page_id: page_id.to_owned(),
            remote_path: remote_path.to_owned(),
            conflict_page_id,
            conflict_remote_path,
            remote_version: head.meta.version,
        })
    }

    async fn create_conflict_remote(
        &self,
        remote_path: &str,
        device_seg: &str,
        ts_ms: i64,
        encoded_bytes: &Bytes,
    ) -> Result<(String, RemoteMeta), MirrorError> {
        for attempt in 0..MAX_CONFLICT_RETRIES {
            let candidate = make_conflict_remote_path(remote_path, device_seg, ts_ms, attempt)
                .ok_or_else(|| {
                    MirrorError::StartRefused(format!(
                        "cannot construct conflict path for {remote_path:?}"
                    ))
                })?;
            let key = self.remote_key(&candidate)?;
            match self
                .bounded(self.remote.create(&key, encoded_bytes.clone()))
                .await
            {
                Ok(meta) => return Ok((candidate, meta)),
                Err(StoreError::Changed(_)) => continue,
                Err(e) => return Err(MirrorError::Store(e)),
            }
        }
        Err(MirrorError::Store(StoreError::Changed(
            self.remote_key(remote_path)?,
        )))
    }

    async fn process_change_entry(
        &self,
        wc: &dyn WorkingCopy,
        entry: &RemoteEntry,
        working: &mut PersistedPeerState,
        report: &mut PullReport,
    ) -> Result<(), MirrorError> {
        if entry.path.is_none() {
            let old_page: Option<String> = working
                .pages
                .iter()
                .find(|(_, p)| p.remote_id == entry.id)
                .map(|(k, _)| k.clone());
            if let Some(page_id) = old_page {
                self.remove_tracked_page(wc, &page_id, working, report)
                    .await?;
            }
            return Ok(());
        }
        let _ = self.process_live_entry(wc, entry, working, report).await?;
        Ok(())
    }

    async fn process_live_entry(
        &self,
        wc: &dyn WorkingCopy,
        entry: &RemoteEntry,
        working: &mut PersistedPeerState,
        report: &mut PullReport,
    ) -> Result<Option<String>, MirrorError> {
        let Some(path) = entry.path.as_deref() else {
            return Ok(None);
        };
        if own_path(path) {
            return Ok(None);
        }

        let candidate_page_id = match entry.kind {
            EntryKind::Folder => return Ok(None),
            EntryKind::Native(_) => None,
            EntryKind::File => {
                if path.starts_with(&format!("{ORIGINALS_FOLDER}/"))
                    || path.starts_with("archive/")
                    || !path.ends_with(".md")
                {
                    None
                } else {
                    let page_id = format!("markdown/instances/{path}");
                    self.scope.is_mirrored(&page_id).then_some(page_id)
                }
            }
        };

        // Check stale `remote_id` BEFORE filtering out-of-scope / non-`.md` paths
        // so remote renames out of scope are tracked and removed cleanly.
        let old_page: Option<String> = working
            .pages
            .iter()
            .find(|(k, v)| {
                v.remote_id == entry.id && candidate_page_id.as_deref() != Some(k.as_str())
            })
            .map(|(k, _)| k.clone());
        if let Some(stale) = old_page {
            self.remove_tracked_page(wc, &stale, working, report)
                .await?;
        }

        let Some(page_id) = candidate_page_id else {
            report.skipped_ignored += 1;
            return Ok(None);
        };

        report.checked += 1;
        let key = self.remote_key(path)?;
        let Some(meta) = self.bounded(self.remote.stat(&key)).await? else {
            if working.pages.contains_key(&page_id) {
                self.remove_tracked_page(wc, &page_id, working, report)
                    .await?;
            }
            return Ok(None);
        };

        if let Some(existing) = working.pages.get_mut(&page_id)
            && existing.remote_id == meta.file.id
            && !meta.sha256.is_empty()
            && existing.sha256 == meta.sha256
        {
            existing.remote_version = meta.version;
            report.skipped_unchanged += 1;
            return Ok(Some(page_id));
        }

        if meta
            .size
            .is_none_or(|sz| sz > self.options.max_remote_bytes)
        {
            report.problems.push(format!(
                "{path}: remote file size ({:?}) exceeds limit ({})",
                meta.size, self.options.max_remote_bytes
            ));
            return Ok(Some(page_id));
        }

        let remote_file = self.bounded(self.remote.read(&meta.file)).await?;
        let actual_sha = sha256_hex(&remote_file.body);

        if let Some(existing) = working.pages.get_mut(&page_id)
            && existing.remote_id == remote_file.meta.file.id
            && existing.sha256 == actual_sha
        {
            existing.remote_version = remote_file.meta.version;
            report.skipped_unchanged += 1;
            return Ok(Some(page_id));
        }

        let accepted = wc
            .accepted(&page_id)
            .await
            .map_err(|e| MirrorError::WorkingCopy(e.to_string()))?;
        let decoded = match self
            .options
            .codec
            .decode(&remote_file.body, accepted.as_deref())
        {
            Ok(d) => d,
            Err(e) => {
                report.problems.push(format!("{path}: {e}"));
                return Ok(Some(page_id));
            }
        };
        let remote_local_sha = sha256_hex(decoded.content.as_bytes());

        // Preserve dirty local edits as a conflict copy before applying remote edit.
        if let Some(local_content) = accepted.as_deref() {
            let cur_local_sha = sha256_hex(local_content.as_bytes());
            let dirty = match working.pages.get(&page_id) {
                Some(prev) => {
                    let baseline = if prev.local_sha256.is_empty() {
                        &prev.sha256
                    } else {
                        &prev.local_sha256
                    };
                    cur_local_sha != *baseline && cur_local_sha != remote_local_sha
                }
                None => cur_local_sha != remote_local_sha && !is_archived_markdown(local_content),
            };
            if dirty {
                let _ = self
                    .preserve_dirty_local_as_conflict(
                        wc,
                        &page_id,
                        path,
                        local_content,
                        working,
                        report,
                    )
                    .await?;
            }
        }

        apply_working_copy(
            wc,
            &page_id,
            &decoded.content,
            remote_file.meta.editor.as_deref(),
        )
        .await?;

        working.tombstones.remove(&page_id);
        working.pages.insert(
            page_id.clone(),
            PeerPageState {
                remote_id: remote_file.meta.file.id,
                remote_version: remote_file.meta.version,
                sha256: actual_sha,
                local_sha256: remote_local_sha,
                remote_path: path.to_owned(),
            },
        );
        report.pulled.push(page_id.clone());

        if let Some((base_remote_path, peer_device)) = parse_conflict_remote_path(path) {
            let base_page_id = format!("markdown/instances/{base_remote_path}");
            let inserted = record_conflict(
                &mut working.conflicts,
                PeerConflict {
                    page_id: base_page_id,
                    remote_path: base_remote_path,
                    conflict_page_id: page_id.clone(),
                    conflict_remote_path: path.to_owned(),
                    device_id: peer_device,
                    detected_at_ms: now_ms(),
                },
            );
            if inserted {
                report.conflicts_discovered.push(page_id.clone());
            }
        }

        Ok(Some(page_id))
    }

    async fn preserve_dirty_local_as_conflict(
        &self,
        wc: &dyn WorkingCopy,
        base_page_id: &str,
        base_remote_path: &str,
        local_content: &str,
        working: &mut PersistedPeerState,
        report: &mut PullReport,
    ) -> Result<String, MirrorError> {
        let encoded = self.options.codec.encode(local_content)?;
        let encoded_bytes = Bytes::from(encoded);
        let encoded_sha = sha256_hex(&encoded_bytes);
        let local_sha = sha256_hex(local_content.as_bytes());
        let ts_ms = now_ms();
        let device_seg = sanitize_device_segment(&self.device_id);

        let (conflict_remote_path, conflict_meta) = self
            .create_conflict_remote(base_remote_path, &device_seg, ts_ms, &encoded_bytes)
            .await?;
        let conflict_page_id = format!("markdown/instances/{conflict_remote_path}");
        apply_working_copy(wc, &conflict_page_id, local_content, None).await?;

        working.pages.insert(
            conflict_page_id.clone(),
            PeerPageState {
                remote_id: conflict_meta.file.id,
                remote_version: conflict_meta.version,
                sha256: encoded_sha,
                local_sha256: local_sha,
                remote_path: conflict_remote_path.clone(),
            },
        );
        let inserted = record_conflict(
            &mut working.conflicts,
            PeerConflict {
                page_id: base_page_id.to_owned(),
                remote_path: base_remote_path.to_owned(),
                conflict_page_id: conflict_page_id.clone(),
                conflict_remote_path: conflict_remote_path.clone(),
                device_id: self.device_id.clone(),
                detected_at_ms: ts_ms,
            },
        );
        if inserted {
            report.conflicts_discovered.push(conflict_page_id);
        }
        Ok(conflict_remote_path)
    }

    async fn remove_tracked_page(
        &self,
        wc: &dyn WorkingCopy,
        page_id: &str,
        working: &mut PersistedPeerState,
        report: &mut PullReport,
    ) -> Result<(), MirrorError> {
        let Some(existing) = working.pages.get(page_id).cloned() else {
            return Ok(());
        };
        let mut newly_created_conflict: Option<String> = None;
        if let Some(existing_content) = wc
            .accepted(page_id)
            .await
            .map_err(|e| MirrorError::WorkingCopy(e.to_string()))?
        {
            let cur_local_sha = sha256_hex(existing_content.as_bytes());
            let baseline = if existing.local_sha256.is_empty() {
                &existing.sha256
            } else {
                &existing.local_sha256
            };
            if cur_local_sha != *baseline && !is_archived_markdown(&existing_content) {
                newly_created_conflict = Some(
                    self.preserve_dirty_local_as_conflict(
                        wc,
                        page_id,
                        &existing.remote_path,
                        &existing_content,
                        working,
                        report,
                    )
                    .await?,
                );
            }
            if let Some(archived_content) = wc
                .archived(&existing_content)
                .await
                .map_err(|e| MirrorError::WorkingCopy(e.to_string()))?
            {
                apply_working_copy(wc, page_id, &archived_content, None).await?;
            }
        }
        working.pages.remove(page_id);
        working.conflicts.retain(|c| {
            let keep_new = newly_created_conflict
                .as_deref()
                .is_some_and(|p| c.conflict_remote_path == p);
            keep_new
                || (c.conflict_remote_path != existing.remote_path
                    && c.remote_path != existing.remote_path)
        });
        report.removed.push(page_id.to_owned());
        Ok(())
    }

    fn remote_key(&self, remote_path: &str) -> Result<Key, MirrorError> {
        Key::new(self.tenant.clone(), remote_path)
            .map_err(|e| MirrorError::StartRefused(e.to_string()))
    }

    async fn bounded<T>(
        &self,
        call: impl std::future::Future<Output = Result<T, StoreError>>,
    ) -> Result<T, StoreError> {
        tokio::time::timeout(self.options.remote_timeout, call)
            .await
            .map_err(|_| {
                StoreError::Unavailable(format!(
                    "peer remote store call timed out after {:?}",
                    self.options.remote_timeout
                ))
            })?
    }
}

async fn apply_working_copy(
    wc: &dyn WorkingCopy,
    page_id: &str,
    content: &str,
    principal: Option<&str>,
) -> Result<(), MirrorError> {
    sequenced(page_id, wc.apply(page_id, content, principal))
        .await
        .map_err(|e| MirrorError::WorkingCopy(e.to_string()))
}

fn dedupe_entries(entries: Vec<RemoteEntry>) -> Vec<RemoteEntry> {
    let mut order = Vec::new();
    let mut last = HashMap::new();
    for e in entries {
        if !last.contains_key(&e.id) {
            order.push(e.id.clone());
        }
        last.insert(e.id.clone(), e);
    }
    order
        .into_iter()
        .filter_map(|id| last.remove(&id))
        .collect()
}

fn normalize_for_overlap(path: &Path) -> PathBuf {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    let mut probe = abs.as_path();
    let mut tail: Vec<Component<'_>> = Vec::new();
    while !probe.exists() {
        let Some(name) = probe.components().next_back() else {
            break;
        };
        let Some(parent) = probe.parent() else {
            break;
        };
        tail.push(name);
        probe = parent;
    }
    let mut base = std::fs::canonicalize(probe).unwrap_or_else(|_| probe.to_path_buf());
    for comp in tail.into_iter().rev() {
        match comp {
            Component::ParentDir => {
                base.pop();
            }
            Component::CurDir => {}
            Component::Normal(seg) => base.push(seg),
            Component::RootDir | Component::Prefix(_) => {}
        }
    }
    base
}

/// Return `true` if `a` and `b` are identical or one is an ancestor of the other.
#[must_use]
pub fn paths_overlap(a: &Path, b: &Path) -> bool {
    let na = normalize_for_overlap(a);
    let nb = normalize_for_overlap(b);
    na.starts_with(&nb) || nb.starts_with(&na)
}

fn is_archived_markdown(raw: &str) -> bool {
    escurel_md::parse(raw).is_ok_and(|p| {
        p.frontmatter
            .fields
            .get("archived")
            .and_then(escurel_md::YamlValue::as_bool)
            == Some(true)
    })
}

fn record_conflict(conflicts: &mut Vec<PeerConflict>, conflict: PeerConflict) -> bool {
    if conflicts
        .iter()
        .any(|c| c.conflict_remote_path == conflict.conflict_remote_path)
    {
        return false;
    }
    conflicts.push(conflict);
    true
}

fn load_state(path: &Path, device_id: &str) -> Result<PersistedPeerState, MirrorError> {
    match std::fs::read(path) {
        Ok(raw) => {
            let mut state: PersistedPeerState = serde_json::from_slice(&raw).map_err(|e| {
                MirrorError::Io(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("invalid {}: {e}", path.display()),
                ))
            })?;
            if state.device_id.is_empty() {
                state.device_id = device_id.to_owned();
            }
            Ok(state)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(PersistedPeerState {
            version: PEER_STATE_VERSION,
            device_id: device_id.to_owned(),
            ..PersistedPeerState::default()
        }),
        Err(e) => Err(MirrorError::Io(e)),
    }
}

fn save_state_atomic(path: &Path, state: &PersistedPeerState) -> Result<(), MirrorError> {
    let encoded =
        serde_json::to_vec_pretty(state).map_err(|e| MirrorError::Io(std::io::Error::other(e)))?;
    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_extension(format!("json.tmp.{}.{seq}", std::process::id()));
    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&tmp)?;
    file.write_all(&encoded)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conflict_path_roundtrip_and_device_sanitization() {
        let dev = sanitize_device_segment("Alice's MacBook Pro");
        assert_eq!(dev, "alice-s-macbook-pro");
        let conflict = make_conflict_remote_path("projects/q4-roadmap.md", &dev, 123456, 0)
            .expect("conflict path");
        assert_eq!(
            conflict,
            "projects/q4-roadmap.conflict-alice-s-macbook-pro-123456.md"
        );
        let (base, parsed_dev) =
            parse_conflict_remote_path(&conflict).expect("parse conflict path");
        assert_eq!(base, "projects/q4-roadmap.md");
        assert_eq!(parsed_dev, "alice-s-macbook-pro");
    }
}
