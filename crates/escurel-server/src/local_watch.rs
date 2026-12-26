//! Cross-platform local folder watcher for `ESCUREL_MODE=local`.
//!
//! Watches OS-synced OneDrive / Google Drive / Obsidian directories without
//! writing ANY hidden `.duckdb`, `.wal`, `.escurel/`, or state files inside
//! the watched directory. All watch state (`{path, mtime_ns, size, sha256}`)
//! lives strictly inside `<data_dir>/workspaces/<ws>/watch-state.json`.
//!
//! User Office files (PDF/DOCX/PPTX/XLSX/TXT) are read-only ingested through
//! the workspace's `document` backend, `.md` files are indexed with existing
//! frontmatter or clean auto-wrapped `note` frontmatter in memory, deletions
//! soft-archive the corresponding escurel instance, and OS sync-client
//! conflict copies are detected and surfaced in `/w/<name>/readyz`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, UNIX_EPOCH};

use escurel_crdt::CrdtBackend;
use escurel_index::{EventInfo, IndexerHandle};
use escurel_md::PageKind;
use escurel_mirror::conflict::classify_conflict;
use notify::RecursiveMode;
use notify_debouncer_mini::{DebounceEventResult, DebouncedEventBatch, Debouncer, new_debouncer};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use tokio::sync::{Mutex, Notify, RwLock, broadcast, mpsc, oneshot};
use tokio::task::JoinHandle;
use walkdir::WalkDir;

use crate::health::{WatchConflict, WatchError, WatchStatus, assemble_sync_health_report};
use crate::local_mode::{SyncEventEmitter, SyncTriggerHandle};

/// Default debounce window for local folder events (milliseconds).
pub const DEFAULT_DEBOUNCE_MS: u64 = 500;

/// Default glob patterns ignored in watched folders (re-exported from [`escurel_types::ignore`]).
pub use escurel_types::ignore::{DEFAULT_IGNORE_PATTERNS, IgnoreRules};

/// Maximum size of a single watched file read into memory (32 MiB).
const MAX_WATCH_FILE_BYTES: u64 = 32 * 1024 * 1024;

const MAX_WATCH_ERRORS: usize = 32;

const MISSING_FOLDER_ERROR_PREFIX: &str = "watched folder does not exist or is not a directory:";

/// Configuration for one workspace's local folder watcher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalWatchConfig {
    pub workspace: String,
    /// OS-local workspace directory (`<data_dir>/workspaces/<ws>`).
    pub ws_dir: PathBuf,
    /// User-configured OneDrive / Google Drive / Obsidian / `~/Escurel/<ws>` directory.
    pub sync_path: PathBuf,
    pub debounce_ms: u64,
    pub ignore: Vec<String>,
    /// Optional starter-pack directory whose `skills/*.md` are copied once
    /// into `<sync_path>/markdown/skills/` on first boot (never overwriting).
    pub seed_dir: Option<PathBuf>,
}

/// Shared live readiness handle queried by `/w/<ws>/readyz` and `/readyz`.
pub type SharedWatchStatus = Arc<RwLock<WatchStatus>>;

/// Lifecycle handle for one running workspace watcher.
pub struct WatcherHandle {
    workspace: String,
    shutdown_tx: Option<oneshot::Sender<()>>,
    join: Option<JoinHandle<()>>,
}

impl WatcherHandle {
    /// Signal the watcher task to stop, drop the OS debouncer, and await exit.
    pub async fn shutdown(mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(join) = self.join.take()
            && let Err(e) = join.await
        {
            tracing::warn!(workspace = %self.workspace, error = %e, "local watcher task join failed");
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct TrackedFileState {
    path: String,
    mtime_ns: u128,
    size: u64,
    sha256: String,
    page_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedWatchState {
    version: u32,
    files: BTreeMap<String, TrackedFileState>,
}

impl Default for PersistedWatchState {
    fn default() -> Self {
        Self {
            version: 1,
            files: BTreeMap::new(),
        }
    }
}

struct WalkScanResult {
    files: Vec<(PathBuf, String)>,
    errors: Vec<(String, String)>,
    scan_incomplete: bool,
}

enum ReadFileOutcome {
    NotEligible,
    MtimeSkipped,
    HashUnchanged {
        mtime_ns: u128,
        size: u64,
    },
    Changed {
        mtime_ns: u128,
        size: u64,
        sha256: String,
        bytes: Vec<u8>,
    },
    Error(String),
}

enum EventProbe {
    File(PathBuf, String),
    Dir(PathBuf),
    Removed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WatchedKind {
    Markdown,
    Document(&'static str),
}

fn is_canonical_markdown_path(rel_path: &str) -> bool {
    rel_path.starts_with("markdown/")
}

fn is_canonical_skill_path(rel_path: &str) -> bool {
    rel_path.starts_with("markdown/skills/")
}

fn is_archived_markdown(raw: &str) -> bool {
    escurel_md::parse(raw)
        .ok()
        .and_then(|p| p.frontmatter.fields.get("archived").cloned())
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

/// Canonical `markdown/...` mirror paths owned by a different tracked source file
/// (either an external user file outside `markdown/`, or a canonical conflict copy
/// such as `markdown/instances/note/foo.conflict-mac-123.md` whose conflict-safe
/// `page_id` differs from its source path). Skipping owned mirrors prevents
/// double-tracking and recursive conflict amplification across rescans.
fn owned_mirror_page_ids(files: &BTreeMap<String, TrackedFileState>) -> BTreeSet<String> {
    files
        .iter()
        .filter_map(|(rel, st)| {
            st.page_id
                .as_deref()
                .filter(|pid| *pid != rel.as_str())
                .map(str::to_owned)
        })
        .collect()
}

fn count_indexed_files(files: &BTreeMap<String, TrackedFileState>) -> usize {
    files
        .iter()
        .filter(|(rel, st)| st.page_id.is_some() && !is_canonical_skill_path(rel))
        .count()
}

fn classify_watched_file(path: &Path) -> Option<WatchedKind> {
    match escurel_types::mime::infer_mime_from_path(path)? {
        escurel_types::mime::MIME_MARKDOWN => Some(WatchedKind::Markdown),
        mime @ (escurel_types::mime::MIME_PDF
        | escurel_types::mime::MIME_DOCX
        | escurel_types::mime::MIME_PPTX
        | escurel_types::mime::MIME_XLSX
        | escurel_types::mime::MIME_TEXT) => Some(WatchedKind::Document(mime)),
        _ => None,
    }
}

fn normalize_rel_path(rel: &Path) -> Option<String> {
    let mut parts = Vec::new();
    for comp in rel.components() {
        match comp {
            Component::Normal(s) => parts.push(s.to_string_lossy().into_owned()),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

fn strip_sync_prefix(abs: &Path, sync_path: &Path, canonical_sync: &Path) -> Option<String> {
    let rel = abs
        .strip_prefix(sync_path)
        .or_else(|_| abs.strip_prefix(canonical_sync))
        .ok()?;
    normalize_rel_path(rel)
}

/// Whether `abs`'s directory resolves to somewhere inside the watched folder
/// (a linked parent directory can lead out of it).
fn is_contained(abs: &Path, canonical_sync: &Path) -> bool {
    if abs == canonical_sync {
        return true;
    }
    abs.parent()
        .and_then(|p| std::fs::canonicalize(p).ok())
        .is_some_and(|p| p.starts_with(canonical_sync))
}

async fn is_regular_file(abs: &Path) -> bool {
    tokio::fs::symlink_metadata(abs)
        .await
        .is_ok_and(|m| m.is_file())
}

fn modified_ns(meta: &std::fs::Metadata) -> u128 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos())
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn stable_note_id(rel_path: &str) -> String {
    let stem = Path::new(rel_path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("note");
    let mut sanitized = String::new();
    let mut prev_dash = false;
    for ch in stem.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() {
            sanitized.push(lower);
            prev_dash = false;
        } else if !prev_dash && !sanitized.is_empty() {
            sanitized.push('-');
            prev_dash = true;
        }
        if sanitized.len() >= 36 {
            break;
        }
    }
    let sanitized = sanitized.trim_end_matches('-');
    let hash = sha256_hex(rel_path.as_bytes());
    let short_hash = &hash[..8];
    if sanitized.is_empty() {
        format!("watch-{short_hash}")
    } else {
        format!("{sanitized}-{short_hash}")
    }
}

fn first_markdown_heading(body: &str) -> Option<String> {
    for line in body.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("# ") {
            let heading = rest.trim();
            if !heading.is_empty() {
                return Some(heading.to_owned());
            }
        }
    }
    None
}

/// Convert a watched `.md` file's raw UTF-8 text into `(page_id, indexed_markdown)`
/// in memory without modifying the user's file on disk.
///
/// When `is_conflict` is `true`, assigns a path-derived conflict `page_id` and
/// rewrites any explicit frontmatter `id` in memory so conflict copies NEVER
/// overwrite canonical pages sharing the same frontmatter `id`.
fn prepare_markdown_page(rel_path: &str, raw: &str, is_conflict: bool) -> (String, String) {
    if let Ok(parsed) = escurel_md::parse(raw) {
        let explicit_id = if is_conflict {
            None
        } else {
            parsed
                .frontmatter
                .fields
                .get("id")
                .and_then(escurel_md::YamlValue::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
        };

        match parsed.frontmatter.page_kind {
            PageKind::Skill => {
                let id = explicit_id
                    .map(str::to_owned)
                    .unwrap_or_else(|| stable_note_id(rel_path));
                let page_id = format!("markdown/skills/{id}.md");
                if explicit_id.is_some() {
                    return (page_id, raw.to_owned());
                }
                let rebuilt = escurel_md::set_frontmatter_str(raw, "id", Some(&id))
                    .unwrap_or_else(|_| raw.to_owned());
                return (page_id, rebuilt);
            }
            PageKind::Instance => {
                let skill = parsed
                    .frontmatter
                    .fields
                    .get("skill")
                    .and_then(escurel_md::YamlValue::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("note");
                let id = explicit_id
                    .map(str::to_owned)
                    .unwrap_or_else(|| stable_note_id(rel_path));
                let page_id = format!("markdown/instances/{skill}/{id}.md");
                if explicit_id.is_some() {
                    return (page_id, raw.to_owned());
                }
                let rebuilt = escurel_md::set_frontmatter_str(raw, "id", Some(&id))
                    .unwrap_or_else(|_| raw.to_owned());
                return (page_id, rebuilt);
            }
        }
    }

    // Plain markdown or Obsidian/foreign YAML frontmatter without escurel `kind:`.
    let (foreign_title, body) = match escurel_md::split_frontmatter(raw) {
        Ok((fields, body)) => {
            let t = fields
                .get("title")
                .and_then(escurel_md::YamlValue::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            (t, body)
        }
        Err(_) => (None, raw),
    };

    let id = stable_note_id(rel_path);
    let fallback_title = Path::new(rel_path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Note")
        .to_owned();
    let title = foreign_title
        .or_else(|| first_markdown_heading(body))
        .unwrap_or(fallback_title);

    let title_yaml = serde_json::to_string(&title).unwrap_or_else(|_| "\"Note\"".to_owned());
    let source_yaml = serde_json::to_string(rel_path).unwrap_or_else(|_| "\"\"".to_owned());
    let wrapped = format!(
        "---\nkind: instance\nskill: note\nid: {id}\ntitle: {title_yaml}\nsource: {source_yaml}\n---\n{body}"
    );
    (format!("markdown/instances/note/{id}.md"), wrapped)
}

fn compute_conflicts(
    files: &BTreeMap<String, TrackedFileState>,
    previous: &[WatchConflict],
) -> Vec<WatchConflict> {
    let all_paths: BTreeSet<String> = files.keys().cloned().collect();
    let prev_times: BTreeMap<String, String> = previous
        .iter()
        .map(|c| (c.path.clone(), c.detected_at.clone()))
        .collect();
    let now = chrono::Utc::now().to_rfc3339();
    let mut out = Vec::new();
    for (rel_path, state) in files {
        if let Some(m) = classify_conflict(rel_path, &all_paths) {
            let detected_at = prev_times
                .get(rel_path)
                .cloned()
                .unwrap_or_else(|| now.clone());
            out.push(WatchConflict {
                path: rel_path.clone(),
                base_path: m.base_path,
                kind: m.kind.as_str().to_owned(),
                page_id: state.page_id.clone(),
                detected_at,
            });
        }
    }
    out
}

fn load_watch_state(state_path: &Path) -> PersistedWatchState {
    match std::fs::read_to_string(state_path) {
        Ok(raw) => match serde_json::from_str::<PersistedWatchState>(&raw) {
            Ok(parsed) => parsed,
            Err(e) => {
                tracing::warn!(
                    path = %state_path.display(),
                    error = %e,
                    "corrupt watch-state.json; starting with empty watch cache"
                );
                PersistedWatchState {
                    version: 1,
                    files: BTreeMap::new(),
                }
            }
        },
        Err(_) => PersistedWatchState {
            version: 1,
            files: BTreeMap::new(),
        },
    }
}

fn save_watch_state(state_path: &Path, state: &PersistedWatchState) -> std::io::Result<()> {
    if let Some(parent) = state_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = state_path.with_extension(format!("json.tmp.{}", std::process::id()));
    let body = serde_json::to_vec_pretty(state).map_err(std::io::Error::other)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&tmp)?;
    file.write_all(&body)?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(tmp, state_path)?;
    Ok(())
}

struct WatchWorker {
    workspace: String,
    state_path: PathBuf,
    sync_path: PathBuf,
    canonical_sync: PathBuf,
    ignore: IgnoreRules,
    indexer: IndexerHandle,
    events_tx: broadcast::Sender<Arc<EventInfo>>,
    /// The version space `update_page` checks `base_version` against.
    crdt_backend: Option<Arc<dyn CrdtBackend>>,
    /// The server's page-write gate: held while a page is ingested, so a disk
    /// edit and an MCP write are never judged against the same version.
    update_page_gate: Arc<Mutex<()>>,
    state: PersistedWatchState,
    status: SharedWatchStatus,
    sync_emitter: Arc<Mutex<SyncEventEmitter>>,
    errors: Vec<WatchError>,
}

impl WatchWorker {
    fn record_error(&mut self, rel_path: &str, message: impl Into<String>) {
        let msg = message.into();
        tracing::warn!(
            workspace = %self.workspace,
            path = %rel_path,
            error = %msg,
            "local folder watcher error"
        );
        self.errors.push(WatchError {
            path: rel_path.to_owned(),
            message: msg,
            at: chrono::Utc::now().to_rfc3339(),
        });
        if self.errors.len() > MAX_WATCH_ERRORS {
            let drain = self.errors.len() - MAX_WATCH_ERRORS;
            self.errors.drain(..drain);
        }
    }

    fn record_missing_folder_error(&mut self) {
        self.errors.retain(|e| {
            !(e.path == "watcher" && e.message.starts_with(MISSING_FOLDER_ERROR_PREFIX))
        });
        self.record_error(
            "watcher",
            format!("{MISSING_FOLDER_ERROR_PREFIX} {}", self.sync_path.display()),
        );
    }

    fn clear_missing_folder_error(&mut self) {
        self.errors.retain(|e| {
            !(e.path == "watcher" && e.message.starts_with(MISSING_FOLDER_ERROR_PREFIX))
        });
    }

    async fn emit_sync_health_snapshot(&self, snapshot: &WatchStatus) {
        let health = assemble_sync_health_report(
            &self.workspace,
            Some(snapshot),
            None,
            None,
            false,
            chrono::Utc::now(),
        );
        self.sync_emitter.lock().await.maybe_emit(&health);
    }

    async fn set_syncing(&self, syncing: bool) {
        let snapshot = {
            let mut guard = self.status.write().await;
            if guard.syncing == syncing {
                return;
            }
            guard.syncing = syncing;
            guard.clone()
        };
        self.emit_sync_health_snapshot(&snapshot).await;
    }

    fn clear_error_for(&mut self, rel_path: &str) {
        self.errors.retain(|e| e.path != rel_path);
    }

    fn page_still_referenced(&self, page_id: &str, except_rel: &str) -> bool {
        self.state
            .files
            .iter()
            .any(|(p, st)| p != except_rel && st.page_id.as_deref() == Some(page_id))
    }

    async fn soft_archive_page(&mut self, rel_path: &str, page_id: &str) {
        if self.page_still_referenced(page_id, rel_path) {
            return;
        }
        let indexer = self.indexer.current();
        let gate = Arc::clone(&self.update_page_gate);
        let _gate = gate.lock().await;
        // The deleted file WAS the page: there is nothing left to archive, only
        // index rows to retract. The retraction checks under the write lock that
        // the page is still absent, so a file saved again meanwhile is kept.
        let removed = if page_id == rel_path {
            indexer.retract_missing_page(page_id).await
        } else {
            indexer.delete_page(page_id).await
        };
        if let Err(e) = removed {
            self.record_error(rel_path, format!("soft-archive `{page_id}`: {e}"));
        }
    }

    /// Record a just-ingested disk edit as a page version, so a `base_version`
    /// read before it is stale. The caller holds `update_page_gate`.
    async fn advance_version(&mut self, rel_path: &str, page_id: &str) {
        let Some(backend) = self.crdt_backend.clone() else {
            return;
        };
        let stored = match self.indexer.current().read_page_markdown(page_id).await {
            Ok(Some(stored)) => stored,
            Ok(None) => return,
            Err(e) => {
                self.record_error(rel_path, format!("version `{page_id}`: {e}"));
                return;
            }
        };
        if let Err(e) = crate::mcp::snapshot_if_new(&backend, page_id, &stored).await {
            self.record_error(rel_path, format!("version `{page_id}`: {e}"));
        }
    }

    async fn process_existing_file(
        &mut self,
        abs_path: &Path,
        rel_path: &str,
        allow_mtime_skip: bool,
        is_conflict: bool,
    ) -> bool {
        let Some(kind) = classify_watched_file(abs_path) else {
            return false;
        };
        let prev_snapshot = self
            .state
            .files
            .get(rel_path)
            .map(|p| (p.mtime_ns, p.size, p.sha256.clone(), p.page_id.is_some()));
        let abs_owned = abs_path.to_path_buf();
        let canonical_sync = self.canonical_sync.clone();
        let read_outcome = match tokio::task::spawn_blocking(move || {
            let meta = match std::fs::symlink_metadata(&abs_owned) {
                Ok(m) if m.is_file() && is_contained(&abs_owned, &canonical_sync) => m,
                _ => return ReadFileOutcome::NotEligible,
            };
            let size = meta.len();
            if size > MAX_WATCH_FILE_BYTES {
                return ReadFileOutcome::Error(format!(
                    "file size ({size} bytes) exceeds watcher limit ({MAX_WATCH_FILE_BYTES} bytes)"
                ));
            }
            let mtime_ns = modified_ns(&meta);
            if allow_mtime_skip
                && let Some((prev_mtime, prev_size, _, true)) = prev_snapshot
                && prev_mtime == mtime_ns
                && prev_size == size
            {
                return ReadFileOutcome::MtimeSkipped;
            }
            let bytes = match std::fs::read(&abs_owned) {
                Ok(b) => b,
                Err(e) => return ReadFileOutcome::Error(format!("read file: {e}")),
            };
            let sha256 = sha256_hex(&bytes);
            if let Some((_, _, ref prev_sha, true)) = prev_snapshot
                && prev_sha == &sha256
            {
                return ReadFileOutcome::HashUnchanged { mtime_ns, size };
            }
            ReadFileOutcome::Changed {
                mtime_ns,
                size,
                sha256,
                bytes,
            }
        })
        .await
        {
            Ok(outcome) => outcome,
            Err(e) => {
                self.record_error(rel_path, format!("read task failed: {e}"));
                return false;
            }
        };

        let (mtime_ns, size, sha256, bytes) = match read_outcome {
            ReadFileOutcome::NotEligible | ReadFileOutcome::MtimeSkipped => return false,
            ReadFileOutcome::HashUnchanged { mtime_ns, size } => {
                if let Some(prev) = self.state.files.get_mut(rel_path)
                    && (prev.mtime_ns != mtime_ns || prev.size != size)
                {
                    prev.mtime_ns = mtime_ns;
                    prev.size = size;
                }
                self.clear_error_for(rel_path);
                return false;
            }
            ReadFileOutcome::Error(msg) => {
                self.record_error(rel_path, msg);
                return false;
            }
            ReadFileOutcome::Changed {
                mtime_ns,
                size,
                sha256,
                bytes,
            } => (mtime_ns, size, sha256, bytes),
        };

        let old_page_id = self
            .state
            .files
            .get(rel_path)
            .and_then(|s| s.page_id.clone());
        let indexer = self.indexer.current();

        let new_page_id = match kind {
            WatchedKind::Markdown => {
                let raw = match String::from_utf8(bytes) {
                    Ok(s) => s,
                    Err(_) => {
                        self.record_error(rel_path, "markdown file is not valid UTF-8");
                        return false;
                    }
                };
                if is_canonical_markdown_path(rel_path) && is_archived_markdown(&raw) {
                    // Archived husks written by `delete_page` (or edited directly
                    // to `archived: true`) must never be re-indexed or double-tracked.
                    self.clear_error_for(rel_path);
                    return self.state.files.remove(rel_path).is_some();
                }
                let (page_id, content) = prepare_markdown_page(rel_path, &raw, is_conflict);
                let gate = Arc::clone(&self.update_page_gate);
                let _gate = gate.lock().await;
                let ingested = if page_id == rel_path && content == raw {
                    // The file IS the page. Index what the lane holds now, read
                    // under the write lock, and never write it: `raw` may already
                    // be older than a save made while this one was embedded.
                    indexer.reindex_if_stale(&page_id, None).await
                } else if indexer.page_content_matches_index(&page_id, &content).await {
                    // Self-write from MCP / CLI `page update` (or initial boot seed)
                    // already matches the indexed body_hash: record state without
                    // triggering a redundant rewrite/version bump.
                    Ok(false)
                } else {
                    indexer.update_page(&page_id, &content).await.map(|()| true)
                };
                match ingested {
                    Ok(true) => self.advance_version(rel_path, &page_id).await,
                    Ok(false) => {}
                    Err(e) => {
                        self.record_error(rel_path, format!("index markdown: {e}"));
                        return false;
                    }
                }
                Some(page_id)
            }
            WatchedKind::Document(content_type) => {
                let title = abs_path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(str::to_owned);
                let outcome = crate::mcp::ingest_local_bytes(
                    &indexer,
                    &self.events_tx,
                    bytes,
                    content_type,
                    title,
                )
                .await;
                if let Some(err) = outcome.error {
                    self.record_error(rel_path, err);
                    return false;
                }
                outcome.page_id
            }
        };

        self.clear_error_for(rel_path);
        self.state.files.insert(
            rel_path.to_owned(),
            TrackedFileState {
                path: rel_path.to_owned(),
                mtime_ns,
                size,
                sha256,
                page_id: new_page_id.clone(),
            },
        );

        if let (Some(old), Some(new)) = (old_page_id.as_deref(), new_page_id.as_deref())
            && old != new
        {
            self.soft_archive_page(rel_path, old).await;
        }
        true
    }

    async fn remove_tracked_file(&mut self, rel_path: &str) -> bool {
        let Some(removed) = self.state.files.remove(rel_path) else {
            return false;
        };
        self.clear_error_for(rel_path);
        if let Some(page_id) = removed.page_id {
            self.soft_archive_page(rel_path, &page_id).await;
        }
        true
    }

    async fn commit_batch(&mut self, mutated: bool) {
        if mutated {
            let indexer = self.indexer.current();
            if let Err(e) = indexer.refresh_fts_if_stale().await {
                self.record_error("fts", format!("refresh FTS after watch batch: {e}"));
            }
        }
        let state_path = self.state_path.clone();
        let state_snapshot = PersistedWatchState {
            version: self.state.version,
            files: self.state.files.clone(),
        };
        match tokio::task::spawn_blocking(move || save_watch_state(&state_path, &state_snapshot))
            .await
        {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                self.record_error("watch-state", format!("persist watch-state.json: {e}"))
            }
            Err(e) => self.record_error("watch-state", format!("persist task failed: {e}")),
        }
        let prev_conflicts = {
            let guard = self.status.read().await;
            guard.conflicts.clone()
        };
        let conflicts = compute_conflicts(&self.state.files, &prev_conflicts);
        let indexed_files = count_indexed_files(&self.state.files);
        let has_watcher_error = self.errors.iter().any(|e| e.path == "watcher");
        let snapshot = {
            let mut guard = self.status.write().await;
            guard.indexed_files = indexed_files;
            if !has_watcher_error {
                guard.last_sync_at = Some(chrono::Utc::now().to_rfc3339());
            }
            guard.conflicts = conflicts;
            guard.errors = self.errors.clone();
            guard.syncing = false;
            guard.clone()
        };
        self.emit_sync_health_snapshot(&snapshot).await;
    }

    fn collect_non_ignored_files_blocking(
        root: PathBuf,
        sync_path: PathBuf,
        canonical_sync: PathBuf,
        ignore: IgnoreRules,
    ) -> WalkScanResult {
        let mut files = Vec::new();
        let mut errors = Vec::new();
        let mut scan_incomplete = false;
        for entry in WalkDir::new(&root)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| {
                if e.depth() == 0 && root == sync_path {
                    return true;
                }
                strip_sync_prefix(e.path(), &sync_path, &canonical_sync)
                    .is_none_or(|r| !ignore.is_ignored_rel(&r))
            })
        {
            let entry = match entry {
                Ok(e) => e,
                Err(err) => {
                    scan_incomplete = true;
                    let err_path = err
                        .path()
                        .and_then(|p| strip_sync_prefix(p, &sync_path, &canonical_sync))
                        .unwrap_or_else(|| {
                            err.path()
                                .map_or_else(|| "watcher".to_owned(), |p| p.display().to_string())
                        });
                    errors.push((err_path, format!("walk directory: {err}")));
                    continue;
                }
            };
            if !entry.file_type().is_file() {
                continue;
            }
            if let Some(rel) = strip_sync_prefix(entry.path(), &sync_path, &canonical_sync)
                && !ignore.is_ignored_rel(&rel)
            {
                files.push((entry.into_path(), rel));
            }
        }
        WalkScanResult {
            files,
            errors,
            scan_incomplete,
        }
    }

    async fn scan_tree(&self, root: PathBuf) -> WalkScanResult {
        let sync_path = self.sync_path.clone();
        let canonical_sync = self.canonical_sync.clone();
        let ignore = self.ignore.clone();
        match tokio::task::spawn_blocking(move || {
            Self::collect_non_ignored_files_blocking(root, sync_path, canonical_sync, ignore)
        })
        .await
        {
            Ok(res) => res,
            Err(e) => WalkScanResult {
                files: Vec::new(),
                errors: vec![("watcher".to_owned(), format!("scan task failed: {e}"))],
                scan_incomplete: true,
            },
        }
    }

    async fn run_startup_scan(
        &mut self,
        debouncer: &mut Option<Debouncer<notify::RecommendedWatcher>>,
        watched: &mut bool,
    ) {
        self.set_syncing(true).await;

        let sync_path = self.sync_path.clone();
        let is_dir = tokio::task::spawn_blocking(move || sync_path.is_dir())
            .await
            .unwrap_or(false);
        if !is_dir {
            *watched = false;
            self.record_missing_folder_error();
            self.commit_batch(false).await;
            return;
        }

        self.clear_missing_folder_error();
        self.canonical_sync = resolve_abs_sync_path(&self.sync_path);
        if !*watched && let Some(deb) = debouncer.as_mut() {
            match deb
                .watcher()
                .watch(&self.sync_path, RecursiveMode::Recursive)
            {
                Ok(()) => {
                    *watched = true;
                    self.errors
                        .retain(|e| !(e.path == "watcher" && e.message.starts_with("watch `")));
                }
                Err(e) => {
                    self.record_error(
                        "watcher",
                        format!("watch `{}`: {e}", self.sync_path.display()),
                    );
                }
            }
        }

        self.errors
            .retain(|e| !e.message.starts_with("walk directory: "));

        let scan = self.scan_tree(self.sync_path.clone()).await;
        for (err_path, msg) in scan.errors {
            self.record_error(&err_path, msg);
        }

        // Process external user files BEFORE canonical `markdown/` files so
        // external sources claim ownership of their canonical store mirrors
        // regardless of filesystem traversal order.
        let mut files = scan.files;
        files.sort_by_key(|(_, rel)| (is_canonical_markdown_path(rel), rel.clone()));

        // Classify conflicts BEFORE indexing any file so conflict copies carrying
        // explicit frontmatter `id: foo` receive a path-derived conflict page_id
        // regardless of traversal order.
        let mut owned_page_ids = owned_mirror_page_ids(&self.state.files);
        let mut known_paths: BTreeSet<String> = self.state.files.keys().cloned().collect();
        for (_, rel) in &files {
            if !owned_page_ids.contains(rel) {
                known_paths.insert(rel.clone());
            }
        }

        let mut seen = BTreeSet::new();
        let mut mutated = false;

        for (abs, rel) in files {
            if is_canonical_markdown_path(&rel) && owned_page_ids.contains(&rel) {
                // Canonical output written by `FsStore::new_direct_with_internal`
                // for a tracked external user file or conflict copy — skip so we
                // never double-track it or block soft-archiving when the source is deleted.
                if self.state.files.remove(&rel).is_some() {
                    mutated = true;
                }
                continue;
            }
            seen.insert(rel.clone());
            let is_conflict = classify_conflict(&rel, &known_paths).is_some();
            if self
                .process_existing_file(&abs, &rel, true, is_conflict)
                .await
            {
                mutated = true;
            }
            if let Some(pid) = self
                .state
                .files
                .get(&rel)
                .and_then(|st| st.page_id.as_deref())
                && pid != rel.as_str()
            {
                owned_page_ids.insert(pid.to_owned());
            }
        }

        if !scan.scan_incomplete {
            let stale_paths: Vec<String> = self
                .state
                .files
                .keys()
                .filter(|k| !seen.contains(*k))
                .cloned()
                .collect();
            for rel in stale_paths {
                if self.remove_tracked_file(&rel).await {
                    mutated = true;
                }
            }
        }

        self.commit_batch(mutated).await;
    }

    async fn handle_debounced_events(
        &mut self,
        res: DebounceEventResult,
        debouncer: &mut Option<Debouncer<notify::RecommendedWatcher>>,
        watched: &mut bool,
    ) {
        let events = match res {
            Ok(DebouncedEventBatch::Events(events)) => events,
            Ok(DebouncedEventBatch::Rescan) => {
                self.run_startup_scan(debouncer, watched).await;
                return;
            }
            Ok(_) => return,
            Err(err) => {
                self.record_error("watcher", format!("filesystem watch error: {err}"));
                self.commit_batch(false).await;
                return;
            }
        };

        let sync_path_check = self.sync_path.clone();
        let is_dir = tokio::task::spawn_blocking(move || sync_path_check.is_dir())
            .await
            .unwrap_or(false);
        if !is_dir {
            *watched = false;
            self.record_missing_folder_error();
            self.commit_batch(false).await;
            return;
        }

        self.set_syncing(true).await;

        let mut unique_paths = BTreeSet::new();
        for ev in events {
            unique_paths.insert(ev.path);
        }

        let sync_path = self.sync_path.clone();
        let canonical_sync = self.canonical_sync.clone();
        let ignore = self.ignore.clone();
        let probes = tokio::task::spawn_blocking(move || {
            let mut out = Vec::new();
            for abs in unique_paths {
                let Some(rel) = strip_sync_prefix(&abs, &sync_path, &canonical_sync) else {
                    continue;
                };
                if ignore.is_ignored_rel(&rel) {
                    continue;
                }
                // Never through a link: the startup scan does not follow them
                // either, and one could name any file outside the folder.
                match std::fs::symlink_metadata(&abs) {
                    Ok(_) if !is_contained(&abs, &canonical_sync) => {
                        tracing::warn!(path = %rel, "watched path leads outside the folder; ignored");
                    }
                    Ok(m) if m.is_symlink() && abs != sync_path => {
                        tracing::warn!(path = %rel, "watched path is a symlink; ignored");
                    }
                    Ok(m) if m.is_file() => out.push(EventProbe::File(abs, rel)),
                    Ok(m) if m.is_dir() => out.push(EventProbe::Dir(abs)),
                    Ok(_) => {}
                    Err(_) => out.push(EventProbe::Removed(rel)),
                }
            }
            out
        })
        .await
        .unwrap_or_default();

        let mut to_index: Vec<(PathBuf, String)> = Vec::new();
        let mut to_remove: Vec<String> = Vec::new();
        for probe in probes {
            match probe {
                EventProbe::File(abs, rel) => to_index.push((abs, rel)),
                EventProbe::Dir(abs) => {
                    let scan = self.scan_tree(abs).await;
                    for (err_path, msg) in scan.errors {
                        self.record_error(&err_path, msg);
                    }
                    to_index.extend(scan.files);
                }
                EventProbe::Removed(rel) => to_remove.push(rel),
            }
        }

        // Process external user files BEFORE canonical `markdown/` files so
        // store self-writes in the same debounce batch are recognized as owned
        // mirrors and never double-tracked.
        to_index.sort_by_key(|(_, rel)| (is_canonical_markdown_path(rel), rel.clone()));
        let mut owned_page_ids = owned_mirror_page_ids(&self.state.files);
        let mut known_paths: BTreeSet<String> = self.state.files.keys().cloned().collect();
        for (_, rel) in &to_index {
            if !owned_page_ids.contains(rel) {
                known_paths.insert(rel.clone());
            }
        }

        let mut mutated = false;
        for (abs, rel) in to_index {
            if is_canonical_markdown_path(&rel) && owned_page_ids.contains(&rel) {
                if self.state.files.remove(&rel).is_some() {
                    mutated = true;
                }
                continue;
            }
            let is_conflict = classify_conflict(&rel, &known_paths).is_some();
            if self
                .process_existing_file(&abs, &rel, false, is_conflict)
                .await
            {
                mutated = true;
            }
            if let Some(pid) = self
                .state
                .files
                .get(&rel)
                .and_then(|st| st.page_id.as_deref())
                && pid != rel.as_str()
            {
                owned_page_ids.insert(pid.to_owned());
            }
        }

        for rel in to_remove {
            // The deletion was seen before this batch was indexed. A file that
            // is back by now is a save, not a deletion.
            let abs = self.sync_path.join(&rel);
            if is_regular_file(&abs).await {
                let is_conflict = classify_conflict(&rel, &known_paths).is_some();
                if self
                    .process_existing_file(&abs, &rel, false, is_conflict)
                    .await
                {
                    mutated = true;
                }
                continue;
            }
            if self.remove_tracked_file(&rel).await {
                mutated = true;
            } else if is_canonical_markdown_path(&rel) && !owned_page_ids.contains(&rel) {
                // Deleted before the watcher ever tracked it (written by MCP
                // moments ago): the index may still hold it.
                self.soft_archive_page(&rel, &rel).await;
                mutated = true;
            }
            let prefix = format!("{rel}/");
            let children: Vec<String> = self
                .state
                .files
                .keys()
                .filter(|k| k.starts_with(&prefix))
                .cloned()
                .collect();
            let sync_root = self.sync_path.clone();
            let missing_children = tokio::task::spawn_blocking(move || {
                children
                    .into_iter()
                    .filter(|c| !sync_root.join(c).exists())
                    .collect::<Vec<_>>()
            })
            .await
            .unwrap_or_default();
            for child in missing_children {
                if self.remove_tracked_file(&child).await {
                    mutated = true;
                }
            }
        }

        self.commit_batch(mutated).await;
    }
}

fn resolve_abs_sync_path(sync_path: &Path) -> PathBuf {
    std::fs::canonicalize(sync_path).unwrap_or_else(|_| {
        if sync_path.is_absolute() {
            sync_path.to_path_buf()
        } else {
            std::env::current_dir()
                .map(|cwd| cwd.join(sync_path))
                .unwrap_or_else(|_| sync_path.to_path_buf())
        }
    })
}

/// Copy starter-pack `skills/*.md` into `<sync_path>/markdown/skills/` once on
/// first boot (before `watch-state.json` exists). Never overwrites existing
/// files and never writes internal/hidden metadata into `sync_path`.
fn seed_sync_dir_skills_once(sync_path: &Path, ws_dir: &Path, seed_dir: Option<&Path>) {
    let Some(seed_dir) = seed_dir else {
        return;
    };
    if ws_dir.join("watch-state.json").exists() {
        return;
    }
    let src_skills = seed_dir.join("skills");
    if !src_skills.is_dir() {
        return;
    }
    let dst_skills = sync_path.join("markdown").join("skills");
    let dst_blobs = sync_path.join("blobs");
    if let Err(e) = std::fs::create_dir_all(&dst_skills) {
        tracing::warn!(path = %dst_skills.display(), error = %e, "failed to create sync skills dir");
        return;
    }
    if let Err(e) = std::fs::create_dir_all(&dst_blobs) {
        tracing::warn!(path = %dst_blobs.display(), error = %e, "failed to create sync blobs dir");
    }
    let Ok(entries) = std::fs::read_dir(&src_skills) else {
        return;
    };
    for entry in entries.flatten() {
        let src = entry.path();
        if !src.is_file() {
            continue;
        }
        let is_md = src
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("md"));
        if !is_md {
            continue;
        }
        let Some(name) = src.file_name() else {
            continue;
        };
        let dst = dst_skills.join(name);
        if dst.exists() {
            continue;
        }
        if let Ok(bytes) = std::fs::read(&src) {
            match OpenOptions::new().write(true).create_new(true).open(&dst) {
                Ok(mut f) => {
                    if let Err(e) = f.write_all(&bytes) {
                        tracing::warn!(path = %dst.display(), error = %e, "failed to write seeded skill");
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => {
                    tracing::warn!(path = %dst.display(), error = %e, "failed to create seeded skill");
                }
            }
        }
    }
}

/// Spawn the debounced local folder watcher for a workspace in `ESCUREL_MODE=local`.
///
/// Never writes any database or state files inside `cfg.sync_path`. Returns the
/// live [`SharedWatchStatus`] for `/w/<ws>/readyz`, a [`SyncTriggerHandle`] for
/// immediate manual rescans (`POST /w/<ws>/sync/trigger`), and a [`WatcherHandle`]
/// that stops the watcher cleanly on server shutdown.
pub(crate) fn spawn_workspace_watcher(
    cfg: LocalWatchConfig,
    indexer: IndexerHandle,
    events_tx: broadcast::Sender<Arc<EventInfo>>,
    crdt_backend: Option<Arc<dyn CrdtBackend>>,
    update_page_gate: Arc<Mutex<()>>,
    sync_emitter: Arc<Mutex<SyncEventEmitter>>,
) -> (SharedWatchStatus, SyncTriggerHandle, WatcherHandle) {
    // Seed starter-pack skills synchronously BEFORE arming the OS watcher so
    // files are present immediately when `escurel up` reports ready and no
    // spurious startup FS events fire.
    seed_sync_dir_skills_once(&cfg.sync_path, &cfg.ws_dir, cfg.seed_dir.as_deref());

    let state_path = cfg.ws_dir.join("watch-state.json");
    let persisted = load_watch_state(&state_path);
    let (shutdown_tx, mut shutdown_rx) = oneshot::channel();
    let (fs_tx, mut fs_rx) = mpsc::unbounded_channel::<DebounceEventResult>();
    let rescan_notify = Arc::new(Notify::new());
    let (trigger_handle, trigger_request_seq, completed_seq_tx) =
        SyncTriggerHandle::new(Arc::clone(&rescan_notify));

    let mut init_errors = Vec::new();
    let debounce_dur = Duration::from_millis(cfg.debounce_ms.max(10));
    let mut debouncer = match new_debouncer(debounce_dur, move |res: DebounceEventResult| {
        let _ = fs_tx.send(res);
    }) {
        Ok(d) => Some(d),
        Err(e) => {
            tracing::error!(
                workspace = %cfg.workspace,
                path = %cfg.sync_path.display(),
                error = %e,
                "failed to create local folder debouncer"
            );
            init_errors.push(WatchError {
                path: "watcher".to_owned(),
                message: format!(
                    "create filesystem watcher for `{}`: {e}",
                    cfg.sync_path.display()
                ),
                at: chrono::Utc::now().to_rfc3339(),
            });
            None
        }
    };

    let mut watched = false;
    if cfg.sync_path.is_dir()
        && let Some(deb) = debouncer.as_mut()
    {
        match deb
            .watcher()
            .watch(&cfg.sync_path, RecursiveMode::Recursive)
        {
            Ok(()) => {
                watched = true;
            }
            Err(e) => {
                init_errors.push(WatchError {
                    path: "watcher".to_owned(),
                    message: format!("watch `{}`: {e}", cfg.sync_path.display()),
                    at: chrono::Utc::now().to_rfc3339(),
                });
            }
        }
    }

    let abs_sync_path = resolve_abs_sync_path(&cfg.sync_path);

    let initial_status = WatchStatus {
        path: abs_sync_path.display().to_string(),
        indexed_files: count_indexed_files(&persisted.files),
        last_sync_at: None,
        conflicts: compute_conflicts(&persisted.files, &[]),
        errors: init_errors.clone(),
        syncing: false,
        auth_state: None,
    };
    let status = Arc::new(RwLock::new(initial_status));

    let canonical_sync = abs_sync_path;
    let mut watcher_ignore = cfg.ignore.clone();
    if !watcher_ignore.iter().any(|p| p == "blobs/*") {
        watcher_ignore.push("blobs/*".to_owned());
    }
    let mut worker = WatchWorker {
        workspace: cfg.workspace.clone(),
        state_path,
        sync_path: cfg.sync_path,
        canonical_sync,
        ignore: IgnoreRules::new(&watcher_ignore),
        indexer,
        events_tx,
        crdt_backend,
        update_page_gate,
        state: persisted,
        status: Arc::clone(&status),
        sync_emitter,
        errors: init_errors,
    };

    let join = tokio::spawn(async move {
        // Keep `debouncer` owned by this task so dropping it on shutdown
        // stops the OS filesystem watcher thread cleanly.
        let mut debouncer = debouncer;
        let mut watched = watched;

        let seq_at_start = trigger_request_seq.load(Ordering::SeqCst);
        worker.run_startup_scan(&mut debouncer, &mut watched).await;
        completed_seq_tx.send_modify(|cur| {
            if seq_at_start > *cur {
                *cur = seq_at_start;
            }
        });

        loop {
            tokio::select! {
                biased;
                _ = &mut shutdown_rx => break,
                _ = rescan_notify.notified() => {
                    let seq_at_start = trigger_request_seq.load(Ordering::SeqCst);
                    worker.run_startup_scan(&mut debouncer, &mut watched).await;
                    completed_seq_tx.send_modify(|cur| {
                        if seq_at_start > *cur {
                            *cur = seq_at_start;
                        }
                    });
                }
                maybe_res = fs_rx.recv() => {
                    let Some(res) = maybe_res else {
                        break;
                    };
                    worker.handle_debounced_events(res, &mut debouncer, &mut watched).await;
                }
            }
        }
    });

    let handle = WatcherHandle {
        workspace: cfg.workspace,
        shutdown_tx: Some(shutdown_tx),
        join: Some(join),
    };
    (status, trigger_handle, handle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_and_custom_ignore_rules_match_components_and_paths() {
        let rules = IgnoreRules::new(&["*.secret".to_owned(), "private/*".to_owned()]);
        assert!(rules.is_ignored_rel("~$locked.docx"));
        assert!(rules.is_ignored_rel("sub/~$budget.xlsx"));
        assert!(rules.is_ignored_rel(".DS_Store"));
        assert!(rules.is_ignored_rel("nested/Thumbs.db"));
        assert!(rules.is_ignored_rel("draft.tmp"));
        assert!(rules.is_ignored_rel(".git/HEAD"));
        assert!(rules.is_ignored_rel("keys.secret"));
        assert!(rules.is_ignored_rel("private/roadmap.md"));
        assert!(rules.is_ignored_rel(".stversions/roadmap~20261219.md"));
        assert!(rules.is_ignored_rel(".stfolder/marker"));
        assert!(!rules.is_ignored_rel("projektplan.md"));
        assert!(!rules.is_ignored_rel("docs/vertrag_entwurf.docx"));
    }

    #[test]
    fn conflict_detection_catches_sync_copies_without_false_positives() {
        let mut files = BTreeMap::new();
        for p in [
            "projektplan.md",
            "projektplan-MacBook-Pro.md",
            "kaesespaetzle-rezept.md",
            "roadmap.md",
            "roadmap-draft.md",
            "notizen.txt",
            "notizen (1).txt",
            "architektur-notiz.conflict-workstation-20261219.md",
            "budget (Bob's conflicted copy 2026-12-19).xlsx",
            "notes.md",
            "notes.sync-conflict-20261219-120000-ABCDEFG.md",
            "spec.md",
            "spec-v2.md",
        ] {
            files.insert(
                p.to_owned(),
                TrackedFileState {
                    path: p.to_owned(),
                    mtime_ns: 1,
                    size: 10,
                    sha256: "abc".to_owned(),
                    page_id: Some("p".to_owned()),
                },
            );
        }

        let conflicts = compute_conflicts(&files, &[]);
        let by_path: BTreeMap<&str, (&str, Option<&str>)> = conflicts
            .iter()
            .map(|c| (c.path.as_str(), (c.kind.as_str(), c.base_path.as_deref())))
            .collect();

        assert_eq!(
            by_path.get("projektplan-MacBook-Pro.md"),
            Some(&("onedrive", Some("projektplan.md")))
        );
        assert_eq!(
            by_path.get("notizen (1).txt"),
            Some(&("google_drive", Some("notizen.txt")))
        );
        assert_eq!(
            by_path.get("architektur-notiz.conflict-workstation-20261219.md"),
            Some(&("escurel_conflict", None))
        );
        assert_eq!(
            by_path.get("budget (Bob's conflicted copy 2026-12-19).xlsx"),
            Some(&("dropbox", None))
        );
        assert_eq!(
            by_path.get("notes.sync-conflict-20261219-120000-ABCDEFG.md"),
            Some(&("syncthing", Some("notes.md")))
        );
        assert!(!by_path.contains_key("kaesespaetzle-rezept.md"));
        assert!(!by_path.contains_key("roadmap-draft.md"));
        assert!(!by_path.contains_key("spec-v2.md"));
    }

    #[test]
    fn plain_and_obsidian_markdown_wrap_cleanly_while_escurel_frontmatter_preserved() {
        let (pid1, md1) = prepare_markdown_page(
            "notes/Projekt Plan.md",
            "# Überschrift\n\nHallo Welt\n",
            false,
        );
        assert!(pid1.starts_with("markdown/instances/note/projekt-plan-"));
        let parsed1 = escurel_md::parse(&md1).expect("wrapped plain md parses");
        assert_eq!(parsed1.frontmatter.page_kind, PageKind::Instance);
        assert_eq!(
            parsed1
                .frontmatter
                .fields
                .get("title")
                .and_then(|v| v.as_str()),
            Some("Überschrift")
        );

        let obsidian = "---\ntags: [work, meeting]\ntitle: Daily Standup\n---\nBody text\n";
        let (pid2, md2) = prepare_markdown_page("daily.md", obsidian, false);
        assert!(pid2.starts_with("markdown/instances/note/daily-"));
        let parsed2 = escurel_md::parse(&md2).expect("wrapped obsidian md parses");
        assert_eq!(
            parsed2
                .frontmatter
                .fields
                .get("title")
                .and_then(|v| v.as_str()),
            Some("Daily Standup")
        );
        assert_eq!(parsed2.body, "Body text\n");

        let escurel = "---\nkind: instance\nskill: note\nid: custom-id\ntitle: Custom\n---\nHi\n";
        let (pid3, md3) = prepare_markdown_page("anything.md", escurel, false);
        assert_eq!(pid3, "markdown/instances/note/custom-id.md");
        assert_eq!(md3, escurel);

        // Conflict copy with explicit `id: custom-id` gets a path-derived page_id and rewritten id.
        let (pid_conflict, md_conflict) =
            prepare_markdown_page("anything.conflict-dev-1.md", escurel, true);
        assert_ne!(pid_conflict, "markdown/instances/note/custom-id.md");
        assert!(pid_conflict.starts_with("markdown/instances/note/anything-conflict-dev-1-"));
        let parsed_conflict = escurel_md::parse(&md_conflict).expect("conflict md parses");
        assert_ne!(
            parsed_conflict
                .frontmatter
                .fields
                .get("id")
                .and_then(|v| v.as_str()),
            Some("custom-id")
        );
    }

    #[test]
    fn resolve_abs_sync_path_turns_relative_path_into_absolute() {
        let rel = Path::new("relative-sync-folder");
        let abs = resolve_abs_sync_path(rel);
        assert!(abs.is_absolute(), "expected absolute path, got {abs:?}");
    }

    #[test]
    fn seed_sync_dir_skills_once_copies_without_overwriting_or_resurrecting() {
        let dir = tempfile::TempDir::new().unwrap();
        let seed_dir = dir.path().join("seed");
        let seed_skills = seed_dir.join("skills");
        let sync_dir = dir.path().join("sync");
        let ws_dir = dir.path().join("ws");
        std::fs::create_dir_all(&seed_skills).unwrap();
        std::fs::create_dir_all(&ws_dir).unwrap();
        std::fs::write(seed_skills.join("decision.md"), "seed-decision").unwrap();
        std::fs::write(seed_skills.join("note.md"), "seed-note").unwrap();
        std::fs::write(seed_skills.join("ignore.txt"), "not-md").unwrap();

        // Pre-existing user file must NOT be overwritten.
        std::fs::create_dir_all(sync_dir.join("markdown/skills")).unwrap();
        std::fs::write(sync_dir.join("markdown/skills/note.md"), "user-edited").unwrap();

        seed_sync_dir_skills_once(&sync_dir, &ws_dir, Some(&seed_dir));

        assert_eq!(
            std::fs::read_to_string(sync_dir.join("markdown/skills/decision.md")).unwrap(),
            "seed-decision"
        );
        assert_eq!(
            std::fs::read_to_string(sync_dir.join("markdown/skills/note.md")).unwrap(),
            "user-edited"
        );
        assert!(!sync_dir.join("markdown/skills/ignore.txt").exists());
        assert!(sync_dir.join("blobs").is_dir());

        // Once watch-state.json exists, a deleted skill must NOT be resurrected.
        std::fs::remove_file(sync_dir.join("markdown/skills/decision.md")).unwrap();
        std::fs::write(ws_dir.join("watch-state.json"), "{}").unwrap();
        seed_sync_dir_skills_once(&sync_dir, &ws_dir, Some(&seed_dir));
        assert!(!sync_dir.join("markdown/skills/decision.md").exists());
    }
}
