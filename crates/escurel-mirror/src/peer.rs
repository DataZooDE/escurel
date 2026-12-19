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
use std::path::{Path, PathBuf};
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
}

impl Default for PeerOptions {
    fn default() -> Self {
        Self {
            codec: Arc::new(PlainCodec),
            max_remote_bytes: DEFAULT_MAX_REMOTE_BYTES,
            remote_timeout: Duration::from_secs(10),
        }
    }
}

/// Per-page remote state persisted in `<local_state_dir>/peer-state.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerPageState {
    pub remote_id: String,
    pub remote_version: String,
    pub sha256: String,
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

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct PersistedPeerState {
    version: u32,
    device_id: String,
    last_change_token: Option<String>,
    last_sync_at: Option<i64>,
    pages: BTreeMap<String, PeerPageState>,
    conflicts: Vec<PeerConflict>,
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

            let gone_pages: Vec<String> = working
                .pages
                .keys()
                .filter(|p| !seen_pages.contains(*p))
                .cloned()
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
                        working.pages.insert(
                            page_id.to_owned(),
                            PeerPageState {
                                remote_id: meta.file.id,
                                remote_version: meta.version.clone(),
                                sha256: encoded_sha,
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
                        let head_ref = match self.bounded(self.remote.stat(&key)).await? {
                            Some(meta) => meta.file,
                            None => remote_ref,
                        };
                        self.resolve_conflict(
                            wc,
                            page_id,
                            &remote_path,
                            content,
                            &encoded_bytes,
                            &encoded_sha,
                            principal,
                            &head_ref,
                            &mut working,
                        )
                        .await?
                    }
                    Err(StoreError::NotFound(_)) => {
                        if let Some(meta) = self.bounded(self.remote.stat(&key)).await? {
                            self.resolve_conflict(
                                wc,
                                page_id,
                                &remote_path,
                                content,
                                &encoded_bytes,
                                &encoded_sha,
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
        principal: Option<&str>,
        working: &mut PersistedPeerState,
    ) -> Result<PushOutcome, MirrorError> {
        match self
            .bounded(self.remote.create(key, encoded_bytes.clone()))
            .await
        {
            Ok(meta) => {
                apply_working_copy(wc, page_id, content, principal).await?;
                working.pages.insert(
                    page_id.to_owned(),
                    PeerPageState {
                        remote_id: meta.file.id,
                        remote_version: meta.version.clone(),
                        sha256: encoded_sha.to_owned(),
                        remote_path: remote_path.to_owned(),
                    },
                );
                Ok(PushOutcome::Created {
                    page_id: page_id.to_owned(),
                    remote_path: remote_path.to_owned(),
                    version: meta.version,
                })
            }
            Err(StoreError::Changed(_)) => {
                let head_meta = self
                    .bounded(self.remote.stat(key))
                    .await?
                    .ok_or_else(|| MirrorError::Store(StoreError::NotFound(key.clone())))?;
                self.resolve_conflict(
                    wc,
                    page_id,
                    remote_path,
                    content,
                    encoded_bytes,
                    encoded_sha,
                    principal,
                    &head_meta.file,
                    working,
                )
                .await
            }
            Err(e) => Err(MirrorError::Store(e)),
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn resolve_conflict(
        &self,
        wc: &dyn WorkingCopy,
        page_id: &str,
        remote_path: &str,
        content: &str,
        encoded_bytes: &Bytes,
        encoded_sha: &str,
        principal: Option<&str>,
        head_ref: &RemoteRef,
        working: &mut PersistedPeerState,
    ) -> Result<PushOutcome, MirrorError> {
        let head = self.bounded(self.remote.read(head_ref)).await?;
        let head_sha = sha256_hex(&head.body);
        let accepted = wc
            .accepted(page_id)
            .await
            .map_err(|e| MirrorError::WorkingCopy(e.to_string()))?;
        let decoded = self.options.codec.decode(&head.body, accepted.as_deref())?;

        // Converged identically on both peers — no conflict copy needed.
        if head_sha == encoded_sha {
            apply_working_copy(wc, page_id, &decoded.content, head.meta.editor.as_deref()).await?;
            working.pages.insert(
                page_id.to_owned(),
                PeerPageState {
                    remote_id: head.meta.file.id,
                    remote_version: head.meta.version.clone(),
                    sha256: head_sha,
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

        working.pages.insert(
            page_id.to_owned(),
            PeerPageState {
                remote_id: head.meta.file.id,
                remote_version: head.meta.version.clone(),
                sha256: head_sha,
                remote_path: remote_path.to_owned(),
            },
        );
        working.pages.insert(
            conflict_page_id.clone(),
            PeerPageState {
                remote_id: conflict_meta.file.id,
                remote_version: conflict_meta.version,
                sha256: encoded_sha.to_owned(),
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
        match entry.kind {
            EntryKind::Folder => return Ok(None),
            EntryKind::Native(_) => {
                report.skipped_ignored += 1;
                return Ok(None);
            }
            EntryKind::File => {}
        }
        if path.starts_with(&format!("{ORIGINALS_FOLDER}/"))
            || path.starts_with("archive/")
            || !path.ends_with(".md")
        {
            report.skipped_ignored += 1;
            return Ok(None);
        }
        let page_id = format!("markdown/instances/{path}");
        if !self.scope.is_mirrored(&page_id) {
            report.skipped_ignored += 1;
            return Ok(None);
        }

        // If this remote file id was previously tracked at another path, drop the stale entry.
        let old_page: Option<String> = working
            .pages
            .iter()
            .find(|(k, v)| v.remote_id == entry.id && k.as_str() != page_id)
            .map(|(k, _)| k.clone());
        if let Some(stale) = old_page {
            self.remove_tracked_page(wc, &stale, working, report)
                .await?;
        }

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

        apply_working_copy(
            wc,
            &page_id,
            &decoded.content,
            remote_file.meta.editor.as_deref(),
        )
        .await?;

        working.pages.insert(
            page_id.clone(),
            PeerPageState {
                remote_id: remote_file.meta.file.id,
                remote_version: remote_file.meta.version,
                sha256: actual_sha,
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

    async fn remove_tracked_page(
        &self,
        wc: &dyn WorkingCopy,
        page_id: &str,
        working: &mut PersistedPeerState,
        report: &mut PullReport,
    ) -> Result<(), MirrorError> {
        if let Some(removed) = working.pages.remove(page_id) {
            working
                .conflicts
                .retain(|c| c.conflict_remote_path != removed.remote_path);
            if let Some(existing_content) = wc
                .accepted(page_id)
                .await
                .map_err(|e| MirrorError::WorkingCopy(e.to_string()))?
                && let Some(archived_content) = wc
                    .archived(&existing_content)
                    .await
                    .map_err(|e| MirrorError::WorkingCopy(e.to_string()))?
            {
                apply_working_copy(wc, page_id, &archived_content, None).await?;
            }
            report.removed.push(page_id.to_owned());
        }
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

fn sanitize_device_segment(device_id: &str) -> String {
    let mut out = String::with_capacity(device_id.len());
    let mut prev_dash = false;
    for ch in device_id.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() || lower == '_' {
            out.push(lower);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_end_matches('-');
    if trimmed.is_empty() {
        "device".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn make_conflict_remote_path(
    remote_path: &str,
    device_seg: &str,
    ts_ms: i64,
    attempt: usize,
) -> Option<String> {
    let base = remote_path.strip_suffix(".md")?;
    if attempt == 0 {
        Some(format!("{base}.conflict-{device_seg}-{ts_ms}.md"))
    } else {
        Some(format!("{base}.conflict-{device_seg}-{ts_ms}-{attempt}.md"))
    }
}

fn parse_conflict_remote_path(remote_path: &str) -> Option<(String, String)> {
    let without_ext = remote_path.strip_suffix(".md")?;
    let (dir, stem) = match without_ext.rsplit_once('/') {
        Some((d, s)) => (Some(d), s),
        None => (None, without_ext),
    };
    let (base_stem, rest) = stem.split_once(".conflict-")?;
    if base_stem.is_empty() || rest.is_empty() {
        return None;
    }
    let base_remote_path = match dir {
        Some(d) => format!("{d}/{base_stem}.md"),
        None => format!("{base_stem}.md"),
    };
    let device = rest
        .rsplit_once('-')
        .map_or(rest, |(dev, _ts)| dev)
        .to_owned();
    Some((base_remote_path, device))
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
