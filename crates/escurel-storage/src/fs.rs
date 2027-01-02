//! Filesystem-backed [`LaneStore`] implementation.
//!
//! Dev-only per the spec; production uses the S3 backend.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use bytes::Bytes;
use tokio::fs as tfs;
use tokio::io::AsyncWriteExt;
use url::Url;
use walkdir::WalkDir;

use crate::{Key, LaneStore, Result, StoreError, Version};

/// Filesystem-backed lane store rooted at an absolute directory.
///
/// Default layout: `{root}/tenants/{key.tenant}/{key.path}`.
/// Direct layout (`FsStore::new_direct`): `{root}/{key.path}`.
/// Direct layout with internal root (`FsStore::new_direct_with_internal`):
/// built-in meta-skills (`markdown/skills/escurel.md`,
/// `markdown/skills/escurel-*.md`) live under `{internal_root}/{key.path}`,
/// while all user skills, instances, and blobs live under `{root}/{key.path}`.
#[derive(Debug, Clone)]
pub struct FsStore {
    root: PathBuf,
    direct: bool,
    internal_root: Option<PathBuf>,
}

/// Return `true` for Escurel's built-in meta-skills under `markdown/skills/`.
/// User-authored skills cannot use the reserved `escurel-` prefix, so routing
/// these to `internal_root` keeps the visible workspace `markdown/skills/`
/// folder free of internal files.
fn is_internal_key_path(path: &str) -> bool {
    path == "markdown/skills/escurel.md"
        || (path.starts_with("markdown/skills/escurel-") && path.ends_with(".md"))
}

impl FsStore {
    /// Build an `FsStore` rooted at `root`. `root` should be an
    /// existing absolute directory; the store creates per-key
    /// parent directories lazily on `write`.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            direct: false,
            internal_root: None,
        }
    }

    /// Build an `FsStore` whose content root IS `root` directly (no
    /// `tenants/{tenant}/` segment). Used for local-folder workspaces so
    /// canonical `markdown/` and `blobs/` live directly inside the user's
    /// visible workspace directory (e.g. `~/Escurel/<workspace>/`).
    pub fn new_direct(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            direct: true,
            internal_root: None,
        }
    }

    /// Build a direct `FsStore` whose built-in `escurel*.md` meta-skills are
    /// isolated inside `internal_root` (OS app data) while user skills,
    /// `markdown/instances/`, and `blobs/` stay in `visible_root`.
    pub fn new_direct_with_internal(
        visible_root: impl Into<PathBuf>,
        internal_root: impl Into<PathBuf>,
    ) -> Self {
        Self {
            root: visible_root.into(),
            direct: true,
            internal_root: Some(internal_root.into()),
        }
    }

    /// Delete the `*.md.tmp` files a killed write left behind in this tenant's lane, and say how many.
    /// Call it at boot, when no writer is running (a live write's temp file would otherwise vanish
    /// under it). Only regular files named `*.md.tmp` under `markdown/` are touched: DuckDB's own
    /// `<db>.tmp` spill directory and every other file are left alone.
    ///
    /// # Errors
    /// An I/O error while walking the tree.
    pub fn sweep_orphan_temp_files(&self, tenant: &str) -> std::io::Result<usize> {
        let mut swept = sweep_orphan_temp_files_under(&self.tenant_root(tenant).join("markdown"))?;
        if let Some(internal) = &self.internal_root {
            swept += sweep_orphan_temp_files_under(&internal.join("markdown"))?;
        }
        Ok(swept)
    }

    fn resolve(&self, key: &Key) -> PathBuf {
        if let Some(internal) = &self.internal_root
            && is_internal_key_path(key.path())
        {
            return internal.join(key.path());
        }
        self.tenant_root(key.tenant()).join(key.path())
    }

    fn tenant_root(&self, tenant: &str) -> PathBuf {
        if self.direct {
            self.root.clone()
        } else {
            self.root.join("tenants").join(tenant)
        }
    }
}

fn sweep_orphan_temp_files_under(lane: &Path) -> std::io::Result<usize> {
    let mut swept = 0;
    for entry in WalkDir::new(lane)
        .into_iter()
        .filter_map(std::result::Result::ok)
    {
        if entry.file_type().is_file() && entry.file_name().to_string_lossy().ends_with(".md.tmp") {
            std::fs::remove_file(entry.path())?;
            swept += 1;
        }
    }
    Ok(swept)
}

/// Distinguishes this process's concurrent publication temporaries.
static WRITE_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[async_trait]
impl LaneStore for FsStore {
    async fn read(&self, key: &Key) -> Result<Bytes> {
        let path = self.resolve(key);
        match tfs::read(&path).await {
            Ok(bytes) => Ok(Bytes::from(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Err(StoreError::NotFound(key.clone()))
            }
            Err(e) => Err(StoreError::Io(e)),
        }
    }

    async fn write(&self, key: &Key, body: Bytes) -> Result<Version> {
        let path = self.resolve(key);
        if let Some(parent) = path.parent() {
            tfs::create_dir_all(parent).await?;
        }

        let tmp = write_temp(&path, &body).await?;
        let published = async {
            // Capture OUR version before publication: another writer may replace
            // the destination, or an ingest may promote and delete its inbox copy.
            let version = format_version(tfs::metadata(&tmp).await?.modified()?);
            rename_with_retry(&tmp, &path).await?;
            Ok(version)
        }
        .await;
        if published.is_err() {
            let _ = tfs::remove_file(&tmp).await;
        }
        published
    }

    /// Atomic: the body goes to a temporary file unique to this call, which is
    /// then hard-linked to the key. `link` fails when the key exists, so of two
    /// racing creators exactly one wins and nobody overwrites anybody.
    async fn create_if_absent(&self, key: &Key, body: Bytes) -> Result<bool> {
        let path = self.resolve(key);
        if let Some(parent) = path.parent() {
            tfs::create_dir_all(parent).await?;
        }
        let tmp = write_temp(&path, &body).await?;
        let linked = tfs::hard_link(&tmp, &path).await;
        let _ = tfs::remove_file(&tmp).await;
        match linked {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
            Err(e) => Err(StoreError::Io(e)),
        }
    }

    async fn list(&self, prefix: &Key) -> Result<Vec<Key>> {
        let tenant = prefix.tenant().to_owned();
        let store_root = self.root.clone();
        let tenant_root = self.tenant_root(&tenant);
        let internal_root = self.internal_root.clone();
        let prefix_path = prefix.path().to_owned();

        // walkdir is sync; offload to a blocking task so we don't
        // stall the runtime on large trees.
        let keys = tokio::task::spawn_blocking(move || {
            let mut out = list_under(
                &store_root,
                &tenant_root,
                &tenant,
                &prefix_path,
                internal_root.is_some(),
            )?;
            if let Some(internal) = internal_root
                && internal.exists()
            {
                let mut internal_keys = list_internal_under(&internal, &tenant, &prefix_path)?;
                out.append(&mut internal_keys);
                out.sort_by(|a, b| (a.tenant(), a.path()).cmp(&(b.tenant(), b.path())));
                out.dedup();
            }
            Ok::<_, StoreError>(out)
        })
        .await
        .map_err(|e| StoreError::Io(std::io::Error::other(e)))??;

        Ok(keys)
    }

    async fn delete(&self, key: &Key) -> Result<()> {
        let path = self.resolve(key);
        match tfs::remove_file(&path).await {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Err(StoreError::NotFound(key.clone()))
            }
            Err(e) => Err(StoreError::Io(e)),
        }
    }

    fn url(&self, key: &Key) -> Result<Url> {
        let path = self.resolve(key);
        Url::from_file_path(&path).map_err(|()| StoreError::InvalidFileUrl(key.clone()))
    }

    fn backend(&self) -> &'static str {
        "fs"
    }

    async fn size(&self, key: &Key) -> Result<u64> {
        let path = self.resolve(key);
        match tfs::metadata(&path).await {
            Ok(m) => Ok(m.len()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Err(StoreError::NotFound(key.clone()))
            }
            Err(e) => Err(StoreError::Io(e)),
        }
    }
}

/// Prepare a complete, private sibling for atomic rename or hard-link publication.
/// Keep `.md.tmp` so the existing boot-time Markdown sweep finds crash leftovers.
async fn write_temp(path: &Path, body: &[u8]) -> Result<PathBuf> {
    loop {
        let mut name = path.as_os_str().to_owned();
        name.push(format!(
            ".{}-{}.md.tmp",
            std::process::id(),
            WRITE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let tmp = PathBuf::from(name);
        let mut file = match tfs::File::create_new(&tmp).await {
            Ok(file) => file,
            // A previous process may have left this name behind before PID reuse.
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        };
        let written = async {
            file.write_all(body).await?;
            file.flush().await?;
            file.sync_all().await
        }
        .await;
        drop(file);
        if let Err(e) = written {
            let _ = tfs::remove_file(&tmp).await;
            return Err(e.into());
        }
        return Ok(tmp);
    }
}

/// Bounded retry settings for transient Windows sharing/access violations
/// during atomic `rename` (e.g. antivirus or indexer briefly holding a handle).
const RENAME_RETRY_MAX_ATTEMPTS: usize = 6;
const RENAME_RETRY_INITIAL_DELAY: Duration = Duration::from_millis(10);
const RENAME_RETRY_MAX_DELAY: Duration = Duration::from_millis(200);

/// Returns `true` when `raw_os_error` matches a transient Windows file-sharing
/// or access violation (`ERROR_ACCESS_DENIED = 5`, `ERROR_SHARING_VIOLATION = 32`,
/// `ERROR_LOCK_VIOLATION = 33`).
#[must_use]
fn is_transient_rename_os_error(raw_os_error: Option<i32>) -> bool {
    matches!(raw_os_error, Some(5 | 32 | 33))
}

fn should_retry_rename_error(err: &std::io::Error) -> bool {
    cfg!(windows)
        && (err.kind() == std::io::ErrorKind::PermissionDenied
            || is_transient_rename_os_error(err.raw_os_error()))
}

async fn retry_rename_with_backoff<F, Fut, P>(
    max_attempts: usize,
    initial_delay: Duration,
    max_delay: Duration,
    is_retryable: P,
    mut op: F,
) -> std::io::Result<()>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = std::io::Result<()>>,
    P: Fn(&std::io::Error) -> bool,
{
    let attempts = max_attempts.max(1);
    let mut delay = initial_delay;
    let mut attempt = 0usize;
    loop {
        match op().await {
            Ok(()) => return Ok(()),
            Err(err) if is_retryable(&err) && attempt + 1 < attempts => {
                attempt += 1;
                if !delay.is_zero() {
                    tokio::time::sleep(delay).await;
                }
                delay = delay.saturating_mul(2).min(max_delay);
            }
            Err(err) => return Err(err),
        }
    }
}

async fn rename_with_retry(src: &Path, dst: &Path) -> std::io::Result<()> {
    retry_rename_with_backoff(
        RENAME_RETRY_MAX_ATTEMPTS,
        RENAME_RETRY_INITIAL_DELAY,
        RENAME_RETRY_MAX_DELAY,
        should_retry_rename_error,
        || tfs::rename(src, dst),
    )
    .await
}

fn format_version(mtime: SystemTime) -> Version {
    mtime
        .duration_since(UNIX_EPOCH)
        .unwrap_or_else(|err| Duration::from_nanos(err.duration().as_nanos() as u64))
        .as_nanos()
        .to_string()
}

/// Narrow a recursive listing to the deepest directory guaranteed to contain
/// every key matching `prefix_path`. Avoids walking unrelated sibling trees
/// (for example, user folders outside `markdown/` in a direct local-folder
/// workspace) while preserving full error propagation inside the prefix tree.
///
/// Inspects every added prefix segment with `symlink_metadata` so a symlinked
/// directory (e.g. `markdown -> /etc`) is never traversed, returning `Ok(None)`
/// when the prefix cannot match any non-symlink directory entry.
fn resolve_prefix_walk_root(root: &Path, prefix_path: &str) -> Result<Option<PathBuf>> {
    let dir_rel = if prefix_path.ends_with('/') {
        prefix_path.trim_end_matches('/')
    } else if let Some((dir, _)) = prefix_path.rsplit_once('/') {
        dir
    } else {
        ""
    };
    let mut walk_root = root.to_path_buf();
    for seg in dir_rel.split('/').filter(|s| !s.is_empty()) {
        walk_root.push(seg);
        match std::fs::symlink_metadata(&walk_root) {
            Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => return Ok(None),
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => {
                return Err(StoreError::Io(std::io::Error::new(
                    e.kind(),
                    format!("listing {} was incomplete: {e}", root.display()),
                )));
            }
        }
    }
    Ok(Some(walk_root))
}

/// Walk `tenant_root` recursively and return keys whose relative path under
/// the tenant root starts with `prefix_path`.
///
/// `Ok(empty)` means one thing only: **the store was reachable and this
/// tenant has nothing**. Every condition under which the listing might be
/// incomplete is an error, because destructive callers treat an empty
/// listing as authoritative — `Indexer::rebuild` truncates the index against
/// it, and the orphan-blob reclaim then deletes canonical bytes the empty
/// index no longer references. "There is nothing here" and "I could not
/// tell" cannot be the same answer.
///
/// `store_root` is what separates them, and it needs no marker object: the
/// root is created at provisioning, so its absence means the volume is not
/// mounted or the path is wrong. A missing *tenant* directory under a root
/// that does exist is a genuinely new tenant, and is empty.
fn list_under(
    store_root: &Path,
    tenant_root: &Path,
    tenant: &str,
    prefix_path: &str,
    skip_internal_paths: bool,
) -> Result<Vec<Key>> {
    if !store_root.exists() {
        return Err(StoreError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!(
                "lane store root {} does not exist — the store is unreachable, \
                 not empty (an unmounted volume or a misconfigured path)",
                store_root.display()
            ),
        )));
    }
    if !tenant_root.exists() {
        // Provisioned store, no writes for this tenant yet.
        return Ok(Vec::new());
    }

    let Some(walk_root) = resolve_prefix_walk_root(tenant_root, prefix_path)? else {
        return Ok(Vec::new());
    };
    let follow_root = walk_root == tenant_root;

    let mut out = Vec::new();
    for entry in WalkDir::new(&walk_root)
        .follow_links(false)
        .follow_root_links(follow_root)
    {
        // Propagate rather than `filter_map(Result::ok)`: a subtree this
        // process cannot read (EACCES) or an I/O failure mid-walk silently
        // shortened the listing, which is the same lie as an empty one.
        let entry = entry.map_err(|e| {
            StoreError::Io(std::io::Error::other(format!(
                "listing {} was incomplete: {e}",
                tenant_root.display()
            )))
        })?;
        if !entry.file_type().is_file() {
            continue;
        }
        let rel = entry
            .path()
            .strip_prefix(tenant_root)
            .expect("walkdir yields paths under its root");
        let rel_str = rel
            .to_string_lossy()
            .replace(std::path::MAIN_SEPARATOR, "/");
        if skip_internal_paths && is_internal_key_path(&rel_str) {
            continue;
        }
        if rel_str.starts_with(prefix_path) {
            // Defensive: a file on disk with a pathological name
            // (somebody else's process, a symlink target, …) can
            // fail `Key::new`'s validation. Skip rather than poison
            // the whole list — the audit path will surface drift
            // on the markdown side.
            if let Ok(key) = Key::new(tenant.to_owned(), rel_str) {
                out.push(key);
            }
        }
    }
    Ok(out)
}

fn list_internal_under(internal_root: &Path, tenant: &str, prefix_path: &str) -> Result<Vec<Key>> {
    let Some(walk_root) = resolve_prefix_walk_root(internal_root, prefix_path)? else {
        return Ok(Vec::new());
    };
    let follow_root = walk_root == internal_root;
    let mut out = Vec::new();
    for entry in WalkDir::new(&walk_root)
        .follow_links(false)
        .follow_root_links(follow_root)
    {
        let entry = entry.map_err(|e| {
            StoreError::Io(std::io::Error::other(format!(
                "listing {} was incomplete: {e}",
                internal_root.display()
            )))
        })?;
        if !entry.file_type().is_file() {
            continue;
        }
        let rel = entry
            .path()
            .strip_prefix(internal_root)
            .expect("walkdir yields paths under its root");
        let rel_str = rel
            .to_string_lossy()
            .replace(std::path::MAIN_SEPARATOR, "/");
        if is_internal_key_path(&rel_str)
            && rel_str.starts_with(prefix_path)
            && let Ok(key) = Key::new(tenant.to_owned(), rel_str)
        {
            out.push(key);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn direct_store_uses_root_without_tenants_segment_and_sweeps_tmp() {
        let dir = tempfile::TempDir::new().unwrap();
        let store = FsStore::new_direct(dir.path());

        let md_key = Key::new("personal", "markdown/instances/decision/d1.md").unwrap();
        let blob_key = Key::new("personal", "blobs/ab/doc.bin").unwrap();

        store
            .write(&md_key, Bytes::from_static(b"hello"))
            .await
            .unwrap();
        store
            .write(&blob_key, Bytes::from_static(b"bytes"))
            .await
            .unwrap();

        assert!(
            dir.path()
                .join("markdown/instances/decision/d1.md")
                .is_file()
        );
        assert!(dir.path().join("blobs/ab/doc.bin").is_file());
        assert!(!dir.path().join("tenants").exists());

        assert_eq!(
            store.read(&md_key).await.unwrap(),
            Bytes::from_static(b"hello")
        );
        let listed = store
            .list(&Key::new("personal", "markdown/").unwrap())
            .await
            .unwrap();
        assert_eq!(listed, vec![md_key]);

        let orphan = dir
            .path()
            .join("markdown/instances/decision/d1.md.123-0.md.tmp");
        std::fs::write(&orphan, b"partial").unwrap();
        let swept = store.sweep_orphan_temp_files("personal").unwrap();
        assert_eq!(swept, 1);
        assert!(!orphan.exists());
    }

    #[tokio::test]
    async fn direct_store_with_internal_isolates_system_meta_skills_and_merges_list() {
        let visible = tempfile::TempDir::new().unwrap();
        let internal = tempfile::TempDir::new().unwrap();
        let store = FsStore::new_direct_with_internal(visible.path(), internal.path());

        let user_skill = Key::new("personal", "markdown/skills/note.md").unwrap();
        let user_instance = Key::new("personal", "markdown/instances/note/n1.md").unwrap();
        let blob_key = Key::new("personal", "blobs/ab/doc.bin").unwrap();
        let meta_skill = Key::new("personal", "markdown/skills/escurel.md").unwrap();
        let agent_skill = Key::new("personal", "markdown/skills/escurel-agent.md").unwrap();
        let runtime_skill = Key::new("personal", "markdown/skills/escurel-runtime.md").unwrap();
        let chat_skill = Key::new("personal", "markdown/skills/escurel-chat-channel.md").unwrap();
        let improve_skill =
            Key::new("personal", "markdown/skills/escurel-skill-improvement.md").unwrap();
        let eval_skill =
            Key::new("personal", "markdown/skills/escurel-evaluation-suite.md").unwrap();

        for (k, body) in [
            (&user_skill, &b"user skill"[..]),
            (&user_instance, &b"user instance"[..]),
            (&blob_key, &b"blob bytes"[..]),
            (&meta_skill, &b"meta"[..]),
            (&agent_skill, &b"agent"[..]),
            (&runtime_skill, &b"runtime"[..]),
            (&chat_skill, &b"chat"[..]),
            (&improve_skill, &b"improve"[..]),
            (&eval_skill, &b"eval"[..]),
        ] {
            store.write(k, Bytes::copy_from_slice(body)).await.unwrap();
        }

        // Visible skills folder holds strictly user skills.
        let mut visible_skills: Vec<String> =
            std::fs::read_dir(visible.path().join("markdown/skills"))
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
        visible_skills.sort();
        assert_eq!(visible_skills, vec!["note.md"]);
        assert!(
            visible
                .path()
                .join("markdown/instances/note/n1.md")
                .is_file()
        );
        assert!(visible.path().join("blobs/ab/doc.bin").is_file());

        // Internal folder holds all 6 built-in escurel*.md meta-skills.
        let mut internal_skills: Vec<String> =
            std::fs::read_dir(internal.path().join("markdown/skills"))
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
        internal_skills.sort();
        assert_eq!(
            internal_skills,
            vec![
                "escurel-agent.md",
                "escurel-chat-channel.md",
                "escurel-evaluation-suite.md",
                "escurel-runtime.md",
                "escurel-skill-improvement.md",
                "escurel.md",
            ]
        );

        // Read/size/url work seamlessly for both roots.
        assert_eq!(
            store.read(&meta_skill).await.unwrap(),
            Bytes::from_static(b"meta")
        );
        assert_eq!(
            store.read(&user_skill).await.unwrap(),
            Bytes::from_static(b"user skill")
        );
        assert_eq!(store.size(&agent_skill).await.unwrap(), 5);
        assert!(
            store
                .url(&meta_skill)
                .unwrap()
                .to_file_path()
                .unwrap()
                .starts_with(internal.path())
        );

        // List merges both roots seamlessly without duplicates.
        let mut listed: Vec<String> = store
            .list(&Key::new("personal", "markdown/skills/").unwrap())
            .await
            .unwrap()
            .into_iter()
            .map(|k| k.path().to_owned())
            .collect();
        listed.sort();
        assert_eq!(
            listed,
            vec![
                "markdown/skills/escurel-agent.md",
                "markdown/skills/escurel-chat-channel.md",
                "markdown/skills/escurel-evaluation-suite.md",
                "markdown/skills/escurel-runtime.md",
                "markdown/skills/escurel-skill-improvement.md",
                "markdown/skills/escurel.md",
                "markdown/skills/note.md",
            ]
        );

        // Orphan tmp sweep covers both visible and internal roots.
        let vis_orphan = visible.path().join("markdown/skills/note.md.1-0.md.tmp");
        let int_orphan = internal
            .path()
            .join("markdown/skills/escurel.md.1-1.md.tmp");
        std::fs::write(&vis_orphan, b"tmp").unwrap();
        std::fs::write(&int_orphan, b"tmp").unwrap();
        assert_eq!(store.sweep_orphan_temp_files("personal").unwrap(), 2);
        assert!(!vis_orphan.exists());
        assert!(!int_orphan.exists());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn list_narrows_walk_to_prefix_dir_and_propagates_errors_inside_prefix() {
        use std::os::unix::fs::PermissionsExt as _;

        let visible = tempfile::TempDir::new().unwrap();
        let internal = tempfile::TempDir::new().unwrap();
        let store = FsStore::new_direct_with_internal(visible.path(), internal.path());

        let inst = Key::new("personal", "markdown/instances/note/ok.md").unwrap();
        store.write(&inst, Bytes::from_static(b"ok")).await.unwrap();

        let outside = visible.path().join("restricted");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret.md"), b"secret").unwrap();
        std::fs::set_permissions(&outside, std::fs::Permissions::from_mode(0o000)).unwrap();

        // Listing `markdown/` must NOT touch unrelated sibling `restricted/`.
        let listed = store
            .list(&Key::new("personal", "markdown/").unwrap())
            .await
            .expect("list markdown/ ignores unreadable sibling outside prefix");
        assert_eq!(listed, vec![inst]);

        // Restore outside sibling and verify an unreadable dir *inside* `markdown/`
        // still fails loudly rather than silently truncating the listing.
        let _ = std::fs::set_permissions(&outside, std::fs::Permissions::from_mode(0o755));
        let inside = visible.path().join("markdown/instances/locked");
        std::fs::create_dir_all(&inside).unwrap();
        std::fs::set_permissions(&inside, std::fs::Permissions::from_mode(0o000)).unwrap();
        let err = store
            .list(&Key::new("personal", "markdown/").unwrap())
            .await
            .expect_err("unreadable dir inside prefix must fail list");
        let _ = std::fs::set_permissions(&inside, std::fs::Permissions::from_mode(0o755));
        assert!(
            matches!(err, StoreError::Io(_)),
            "expected StoreError::Io, got {err:?}"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn list_does_not_follow_symlinked_prefix_dir() {
        let visible = tempfile::TempDir::new().unwrap();
        let internal = tempfile::TempDir::new().unwrap();
        let outside_target = tempfile::TempDir::new().unwrap();
        std::fs::create_dir_all(outside_target.path().join("instances/note")).unwrap();
        std::fs::write(
            outside_target.path().join("instances/note/leaked.md"),
            b"must not be listed",
        )
        .unwrap();

        std::os::unix::fs::symlink(outside_target.path(), visible.path().join("markdown"))
            .expect("create symlinked markdown dir");
        std::os::unix::fs::symlink(outside_target.path(), internal.path().join("markdown"))
            .expect("create symlinked internal markdown dir");

        let store = FsStore::new_direct_with_internal(visible.path(), internal.path());
        let listed = store
            .list(&Key::new("personal", "markdown/").unwrap())
            .await
            .expect("symlinked prefix dir returns empty instead of traversing");
        assert!(
            listed.is_empty(),
            "symlinked markdown/ must not be followed: {listed:?}"
        );
        let nested = store
            .list(&Key::new("personal", "markdown/instances/").unwrap())
            .await
            .expect("nested prefix under symlinked dir returns empty");
        assert!(
            nested.is_empty(),
            "intermediate symlinked markdown/ must not be followed: {nested:?}"
        );
    }

    #[test]
    fn transient_rename_os_error_matches_windows_sharing_and_access_codes() {
        assert!(is_transient_rename_os_error(Some(5))); // ERROR_ACCESS_DENIED
        assert!(is_transient_rename_os_error(Some(32))); // ERROR_SHARING_VIOLATION
        assert!(is_transient_rename_os_error(Some(33))); // ERROR_LOCK_VIOLATION
        assert!(!is_transient_rename_os_error(Some(2))); // ERROR_FILE_NOT_FOUND
        assert!(!is_transient_rename_os_error(Some(13))); // EACCES / ERROR_INVALID_DATA
        assert!(!is_transient_rename_os_error(None));
    }

    #[tokio::test]
    async fn retry_rename_with_backoff_recovers_from_transient_sharing_violations() {
        let attempts = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let attempts_op = std::sync::Arc::clone(&attempts);
        retry_rename_with_backoff(
            5,
            Duration::from_millis(1),
            Duration::from_millis(4),
            |e| is_transient_rename_os_error(e.raw_os_error()),
            move || {
                let n = attempts_op.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                async move {
                    if n < 2 {
                        Err(std::io::Error::from_raw_os_error(32))
                    } else if n == 2 {
                        Err(std::io::Error::from_raw_os_error(5))
                    } else {
                        Ok(())
                    }
                }
            },
        )
        .await
        .expect("should succeed on attempt 4 after transient sharing/access errors");
        assert_eq!(attempts.load(std::sync::atomic::Ordering::SeqCst), 4);
    }

    #[tokio::test]
    async fn retry_rename_with_backoff_fails_fast_on_non_transient_and_caps_attempts() {
        let non_transient_calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let calls_op = std::sync::Arc::clone(&non_transient_calls);
        let err = retry_rename_with_backoff(
            5,
            Duration::from_millis(1),
            Duration::from_millis(4),
            |e| is_transient_rename_os_error(e.raw_os_error()),
            move || {
                calls_op.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                async { Err(std::io::Error::new(std::io::ErrorKind::NotFound, "missing")) }
            },
        )
        .await
        .expect_err("non-transient error must fail immediately");
        assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
        assert_eq!(
            non_transient_calls.load(std::sync::atomic::Ordering::SeqCst),
            1
        );

        let exhausted_calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let exhausted_op = std::sync::Arc::clone(&exhausted_calls);
        let err = retry_rename_with_backoff(
            3,
            Duration::from_millis(1),
            Duration::from_millis(4),
            |e| is_transient_rename_os_error(e.raw_os_error()),
            move || {
                exhausted_op.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                async { Err(std::io::Error::from_raw_os_error(32)) }
            },
        )
        .await
        .expect_err("exhausted retries must return the last error");
        assert_eq!(err.raw_os_error(), Some(32));
        assert_eq!(exhausted_calls.load(std::sync::atomic::Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn fs_store_durable_write_and_overwrite_leaves_no_temp_files() {
        let dir = tempfile::TempDir::new().unwrap();
        let store = FsStore::new_direct(dir.path());
        let key = Key::new("personal", "markdown/instances/note/durable.md").unwrap();

        let v1 = store
            .write(&key, Bytes::from_static(b"v1-body"))
            .await
            .unwrap();
        assert!(!v1.is_empty());
        assert_eq!(
            store.read(&key).await.unwrap(),
            Bytes::from_static(b"v1-body")
        );

        store
            .write(&key, Bytes::from_static(b"v2-body-longer"))
            .await
            .unwrap();
        assert_eq!(
            store.read(&key).await.unwrap(),
            Bytes::from_static(b"v2-body-longer")
        );

        let entries: Vec<String> = std::fs::read_dir(dir.path().join("markdown/instances/note"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, vec!["durable.md".to_owned()]);
    }
}
