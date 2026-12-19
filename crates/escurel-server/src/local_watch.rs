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
use std::time::{Duration, UNIX_EPOCH};

use escurel_index::{EventInfo, IndexerHandle};
use escurel_md::PageKind;
use notify::RecursiveMode;
use notify_debouncer_mini::{DebounceEventResult, DebouncedEventBatch, new_debouncer};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use tokio::sync::{RwLock, broadcast, mpsc, oneshot};
use tokio::task::JoinHandle;
use walkdir::WalkDir;

use crate::health::{WatchConflict, WatchError, WatchStatus};

/// Default debounce window for local folder events (milliseconds).
pub const DEFAULT_DEBOUNCE_MS: u64 = 500;

/// Default glob patterns ignored in watched folders (Office locks, OS metadata,
/// temp files, and `.git`).
pub const DEFAULT_IGNORE_PATTERNS: &[&str] = &["~$*", ".DS_Store", "Thumbs.db", "*.tmp", ".git"];

const MAX_WATCH_ERRORS: usize = 32;

/// Configuration for one workspace's local folder watcher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalWatchConfig {
    pub workspace: String,
    /// OS-local workspace directory (`<data_dir>/workspaces/<ws>`).
    pub ws_dir: PathBuf,
    /// User-configured OneDrive / Google Drive / Obsidian directory.
    pub sync_path: PathBuf,
    pub debounce_ms: u64,
    pub ignore: Vec<String>,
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

#[derive(Debug, Default, Serialize, Deserialize)]
struct PersistedWatchState {
    version: u32,
    files: BTreeMap<String, TrackedFileState>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WatchedKind {
    Markdown,
    Document(&'static str),
}

fn classify_watched_file(path: &Path) -> Option<WatchedKind> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "md" | "markdown" => Some(WatchedKind::Markdown),
        "pdf" => Some(WatchedKind::Document("application/pdf")),
        "docx" => Some(WatchedKind::Document(
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        )),
        "pptx" => Some(WatchedKind::Document(
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        )),
        "xlsx" => Some(WatchedKind::Document(
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        )),
        "txt" => Some(WatchedKind::Document("text/plain")),
        _ => None,
    }
}

#[derive(Debug, Clone)]
struct IgnoreRules {
    component_patterns: Vec<String>,
    path_patterns: Vec<String>,
}

impl IgnoreRules {
    fn new(custom: &[String]) -> Self {
        let mut all: Vec<String> = DEFAULT_IGNORE_PATTERNS
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        for pat in custom {
            let trimmed = pat.trim();
            if !trimmed.is_empty() && !all.iter().any(|existing| existing == trimmed) {
                all.push(trimmed.to_owned());
            }
        }
        let mut component_patterns = Vec::new();
        let mut path_patterns = Vec::new();
        for pat in all {
            let norm = pat.replace('\\', "/");
            if norm.contains('/') {
                path_patterns.push(norm.trim_start_matches("./").to_owned());
            } else {
                component_patterns.push(norm);
            }
        }
        Self {
            component_patterns,
            path_patterns,
        }
    }

    fn is_ignored_rel(&self, rel_slash: &str) -> bool {
        let rel_trimmed = rel_slash.trim_start_matches("./");
        if rel_trimmed.is_empty() {
            return false;
        }
        for seg in rel_trimmed.split('/') {
            if seg.is_empty() {
                continue;
            }
            if self
                .component_patterns
                .iter()
                .any(|pat| glob_match(pat, seg))
            {
                return true;
            }
        }
        for pat in &self.path_patterns {
            if glob_match(pat, rel_trimmed) {
                return true;
            }
            if let Some(prefix) = pat.strip_suffix("/*")
                && (rel_trimmed == prefix || rel_trimmed.starts_with(&format!("{prefix}/")))
            {
                return true;
            }
        }
        false
    }
}

/// Simple iterative glob matcher supporting `*` and `?`.
fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star_p, mut star_t) = (None, 0usize);

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_p = Some(pi);
            star_t = ti;
            pi += 1;
        } else if let Some(sp) = star_p {
            pi = sp + 1;
            star_t += 1;
            ti = star_t;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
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
fn prepare_markdown_page(rel_path: &str, raw: &str) -> (String, String) {
    if let Ok(parsed) = escurel_md::parse(raw) {
        let explicit_id = parsed
            .frontmatter
            .fields
            .get("id")
            .and_then(escurel_md::YamlValue::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());

        match parsed.frontmatter.page_kind {
            PageKind::Skill => {
                let id = explicit_id
                    .map(str::to_owned)
                    .unwrap_or_else(|| stable_note_id(rel_path));
                return (format!("markdown/skills/{id}.md"), raw.to_owned());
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

fn split_dir_stem_ext(rel_path: &str) -> (&str, &str, &str) {
    let (dir, file) = match rel_path.rsplit_once('/') {
        Some((d, f)) => (d, f),
        None => ("", rel_path),
    };
    let (stem, ext) = match file.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, e),
        _ => (file, ""),
    };
    (dir, stem, ext)
}

fn join_dir_file(dir: &str, stem: &str, ext: &str) -> String {
    let file = if ext.is_empty() {
        stem.to_owned()
    } else {
        format!("{stem}.{ext}")
    };
    if dir.is_empty() {
        file
    } else {
        format!("{dir}/{file}")
    }
}

fn is_onedrive_hostname_suffix(suffix: &str) -> bool {
    if suffix.is_empty() {
        return false;
    }
    let has_alpha = suffix.chars().any(|c| c.is_ascii_alphabetic());
    if !has_alpha {
        return false;
    }
    // Skip pure short version tags like `v1`..`v99` when paired with `doc.md` + `doc-v2.md`.
    let lower = suffix.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix('v')
        && !rest.is_empty()
        && rest.chars().all(|c| c.is_ascii_digit())
    {
        return false;
    }
    true
}

fn classify_conflict(
    rel_path: &str,
    all_paths: &BTreeSet<String>,
) -> Option<(String, Option<String>)> {
    let (dir, stem, ext) = split_dir_stem_ext(rel_path);

    // 1. Escurel peer/local conflict pattern: `<stem>.conflict-<device>-<ts>.<ext>`
    if let Some((base_stem, rest)) = stem.split_once(".conflict-")
        && !base_stem.is_empty()
        && !rest.is_empty()
    {
        let candidate = join_dir_file(dir, base_stem, ext);
        let base_path = all_paths.contains(&candidate).then_some(candidate);
        return Some(("escurel_conflict".to_owned(), base_path));
    }

    // 2. Dropbox conflicted copy: `<stem> (... conflicted copy ...).<ext>`
    if stem.ends_with(')')
        && let Some(open_idx) = stem.rfind(" (")
    {
        let inner = &stem[open_idx + 2..stem.len() - 1];
        if inner.to_ascii_lowercase().contains("conflicted copy") {
            let base_stem = stem[..open_idx].trim_end();
            let candidate = join_dir_file(dir, base_stem, ext);
            let base_path = all_paths.contains(&candidate).then_some(candidate);
            return Some(("dropbox".to_owned(), base_path));
        }
        // 3. Google Drive / OS duplicate pattern: `<stem> (<digits>).<ext>` alongside `<stem>.<ext>`
        if !inner.is_empty() && inner.chars().all(|c| c.is_ascii_digit()) {
            let base_stem = &stem[..open_idx];
            let candidate = join_dir_file(dir, base_stem, ext);
            if all_paths.contains(&candidate) {
                return Some(("google_drive".to_owned(), Some(candidate)));
            }
        }
    }

    // 4. OneDrive conflict pattern: `<stem>-<hostname>.<ext>` alongside `<stem>.<ext>`
    for (idx, ch) in stem.rmatch_indices('-') {
        let _ = ch;
        let prefix = &stem[..idx];
        let suffix = &stem[idx + 1..];
        if prefix.is_empty() || !is_onedrive_hostname_suffix(suffix) {
            continue;
        }
        let candidate = join_dir_file(dir, prefix, ext);
        if all_paths.contains(&candidate) {
            return Some(("onedrive".to_owned(), Some(candidate)));
        }
    }

    None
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
        if let Some((kind, base_path)) = classify_conflict(rel_path, &all_paths) {
            let detected_at = prev_times
                .get(rel_path)
                .cloned()
                .unwrap_or_else(|| now.clone());
            out.push(WatchConflict {
                path: rel_path.clone(),
                base_path,
                kind,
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
    state: PersistedWatchState,
    status: SharedWatchStatus,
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
        if let Err(e) = indexer.delete_page(page_id).await {
            self.record_error(rel_path, format!("soft-archive `{page_id}`: {e}"));
        }
    }

    async fn process_existing_file(
        &mut self,
        abs_path: &Path,
        rel_path: &str,
        allow_mtime_skip: bool,
    ) -> bool {
        let Some(kind) = classify_watched_file(abs_path) else {
            return false;
        };
        let meta = match std::fs::metadata(abs_path) {
            Ok(m) if m.is_file() => m,
            _ => return false,
        };
        let size = meta.len();
        let mtime_ns = modified_ns(&meta);

        if allow_mtime_skip
            && let Some(prev) = self.state.files.get(rel_path)
            && prev.mtime_ns == mtime_ns
            && prev.size == size
            && prev.page_id.is_some()
        {
            return false;
        }

        let bytes = match std::fs::read(abs_path) {
            Ok(b) => b,
            Err(e) => {
                self.record_error(rel_path, format!("read file: {e}"));
                return false;
            }
        };
        let sha256 = sha256_hex(&bytes);

        if let Some(prev) = self.state.files.get(rel_path)
            && prev.sha256 == sha256
            && prev.page_id.is_some()
        {
            if prev.mtime_ns != mtime_ns || prev.size != size {
                let mut updated = prev.clone();
                updated.mtime_ns = mtime_ns;
                updated.size = size;
                self.state.files.insert(rel_path.to_owned(), updated);
            }
            self.clear_error_for(rel_path);
            return false;
        }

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
                let (page_id, content) = prepare_markdown_page(rel_path, &raw);
                match indexer.update_page(&page_id, &content).await {
                    Ok(()) => Some(page_id),
                    Err(e) => {
                        self.record_error(rel_path, format!("index markdown: {e}"));
                        return false;
                    }
                }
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
        if let Err(e) = save_watch_state(&self.state_path, &self.state) {
            self.record_error("watch-state", format!("persist watch-state.json: {e}"));
        }
        let prev_conflicts = {
            let guard = self.status.read().await;
            guard.conflicts.clone()
        };
        let conflicts = compute_conflicts(&self.state.files, &prev_conflicts);
        let indexed_files = self
            .state
            .files
            .values()
            .filter(|f| f.page_id.is_some())
            .count();
        let mut guard = self.status.write().await;
        guard.indexed_files = indexed_files;
        guard.last_sync_at = Some(chrono::Utc::now().to_rfc3339());
        guard.conflicts = conflicts;
        guard.errors = self.errors.clone();
    }

    fn collect_non_ignored_files(&self, root: &Path) -> Vec<(PathBuf, String)> {
        let mut files = Vec::new();
        for entry in WalkDir::new(root)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| {
                if e.depth() == 0 && root == self.sync_path {
                    return true;
                }
                strip_sync_prefix(e.path(), &self.sync_path, &self.canonical_sync)
                    .is_none_or(|r| !self.ignore.is_ignored_rel(&r))
            })
        {
            let Ok(entry) = entry else { continue };
            if !entry.file_type().is_file() {
                continue;
            }
            if let Some(rel) =
                strip_sync_prefix(entry.path(), &self.sync_path, &self.canonical_sync)
                && !self.ignore.is_ignored_rel(&rel)
            {
                files.push((entry.into_path(), rel));
            }
        }
        files
    }

    async fn run_startup_scan(&mut self) {
        if !self.sync_path.is_dir() {
            self.record_error(
                "watcher",
                format!(
                    "watched folder does not exist or is not a directory: {}",
                    self.sync_path.display()
                ),
            );
            self.commit_batch(false).await;
            return;
        }

        let mut seen = BTreeSet::new();
        let mut mutated = false;

        let candidate_files = self.collect_non_ignored_files(&self.sync_path);

        for (abs, rel) in candidate_files {
            seen.insert(rel.clone());
            if self.process_existing_file(&abs, &rel, true).await {
                mutated = true;
            }
        }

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

        self.commit_batch(mutated).await;
    }

    async fn handle_debounced_events(&mut self, res: DebounceEventResult) {
        let events = match res {
            Ok(DebouncedEventBatch::Events(events)) => events,
            Ok(DebouncedEventBatch::Rescan) => {
                self.run_startup_scan().await;
                return;
            }
            Ok(_) => return,
            Err(err) => {
                self.record_error("watcher", format!("filesystem watch error: {err}"));
                self.commit_batch(false).await;
                return;
            }
        };

        let mut unique_paths = BTreeSet::new();
        for ev in events {
            unique_paths.insert(ev.path);
        }

        let mut mutated = false;
        for abs in unique_paths {
            let Some(rel) = strip_sync_prefix(&abs, &self.sync_path, &self.canonical_sync) else {
                continue;
            };
            if self.ignore.is_ignored_rel(&rel) {
                continue;
            }

            if abs.is_file() {
                if self.process_existing_file(&abs, &rel, false).await {
                    mutated = true;
                }
            } else if abs.is_dir() {
                for (sub_abs, sub_rel) in self.collect_non_ignored_files(&abs) {
                    if self.process_existing_file(&sub_abs, &sub_rel, false).await {
                        mutated = true;
                    }
                }
            } else {
                // File or directory was removed or moved out.
                if self.remove_tracked_file(&rel).await {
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
                for child in children {
                    let child_abs = self.sync_path.join(&child);
                    if !child_abs.exists() && self.remove_tracked_file(&child).await {
                        mutated = true;
                    }
                }
            }
        }

        self.commit_batch(mutated).await;
    }
}

/// Spawn the debounced local folder watcher for a workspace in `ESCUREL_MODE=local`.
///
/// Never writes any database or state files inside `cfg.sync_path`. Returns the
/// live [`SharedWatchStatus`] for `/w/<ws>/readyz` and a [`WatcherHandle`] that
/// stops the watcher cleanly on server shutdown.
pub(crate) fn spawn_workspace_watcher(
    cfg: LocalWatchConfig,
    indexer: IndexerHandle,
    events_tx: broadcast::Sender<Arc<EventInfo>>,
) -> (SharedWatchStatus, WatcherHandle) {
    let state_path = cfg.ws_dir.join("watch-state.json");
    let persisted = load_watch_state(&state_path);
    let initial_status = WatchStatus {
        path: cfg.sync_path.display().to_string(),
        indexed_files: persisted
            .files
            .values()
            .filter(|f| f.page_id.is_some())
            .count(),
        last_sync_at: None,
        conflicts: compute_conflicts(&persisted.files, &[]),
        errors: Vec::new(),
    };
    let status = Arc::new(RwLock::new(initial_status));
    let (shutdown_tx, mut shutdown_rx) = oneshot::channel();
    let (fs_tx, mut fs_rx) = mpsc::unbounded_channel::<DebounceEventResult>();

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
            None
        }
    };

    let mut init_errors = Vec::new();
    if cfg.sync_path.is_dir()
        && let Some(deb) = debouncer.as_mut()
        && let Err(e) = deb
            .watcher()
            .watch(&cfg.sync_path, RecursiveMode::Recursive)
    {
        init_errors.push(WatchError {
            path: "watcher".to_owned(),
            message: format!("watch `{}`: {e}", cfg.sync_path.display()),
            at: chrono::Utc::now().to_rfc3339(),
        });
    }

    let canonical_sync =
        std::fs::canonicalize(&cfg.sync_path).unwrap_or_else(|_| cfg.sync_path.clone());
    let mut worker = WatchWorker {
        workspace: cfg.workspace.clone(),
        state_path,
        sync_path: cfg.sync_path,
        canonical_sync,
        ignore: IgnoreRules::new(&cfg.ignore),
        indexer,
        events_tx,
        state: persisted,
        status: Arc::clone(&status),
        errors: init_errors,
    };

    let join = tokio::spawn(async move {
        // Keep `debouncer` owned by this task so dropping it on shutdown
        // stops the OS filesystem watcher thread cleanly.
        let _debouncer = debouncer;
        worker.run_startup_scan().await;

        loop {
            tokio::select! {
                biased;
                _ = &mut shutdown_rx => break,
                maybe_res = fs_rx.recv() => {
                    let Some(res) = maybe_res else {
                        break;
                    };
                    worker.handle_debounced_events(res).await;
                }
            }
        }
    });

    let handle = WatcherHandle {
        workspace: cfg.workspace,
        shutdown_tx: Some(shutdown_tx),
        join: Some(join),
    };
    (status, handle)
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
            "notizen.txt",
            "notizen (1).txt",
            "architektur-notiz.conflict-workstation-20261219.md",
            "budget (Bob's conflicted copy 2026-12-19).xlsx",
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
        assert!(!by_path.contains_key("kaesespaetzle-rezept.md"));
        assert!(!by_path.contains_key("spec-v2.md"));
    }

    #[test]
    fn plain_and_obsidian_markdown_wrap_cleanly_while_escurel_frontmatter_preserved() {
        let (pid1, md1) =
            prepare_markdown_page("notes/Projekt Plan.md", "# Überschrift\n\nHallo Welt\n");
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
        let (pid2, md2) = prepare_markdown_page("daily.md", obsidian);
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
        let (pid3, md3) = prepare_markdown_page("anything.md", escurel);
        assert_eq!(pid3, "markdown/instances/note/custom-id.md");
        assert_eq!(md3, escurel);
    }
}
