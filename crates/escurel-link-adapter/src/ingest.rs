use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File, OpenOptions};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use datazoo_link_core::{CoreSigner, ct_equals_str, is_valid_workspace_id, rand_hex, sha256_hex};
use fs2::FileExt as _;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use tokio::sync::Semaphore;

use crate::errors::{AdapterError, Result};
use crate::receipt::{OwnerReceipt, sign_owner_receipt};

pub const INGEST_CHUNK_SIZE_BYTES: usize = 2 << 20;
pub const MAX_IN_FLIGHT_CHUNKS: usize = 2;
/// Hard ceiling on in-flight RAM held by `ChunkedIngestService` (<= 16 MiB across queued+active chunks).
pub const MAX_UPLOAD_RAM_BYTES: usize = 16 << 20;
/// Maximum logical upload size when backed by streaming `IngestStore` (256 MiB).
pub const MAX_TOTAL_UPLOAD_BYTES: u64 = 256 << 20;
pub const MAX_ACTIVE_SESSIONS: usize = 64;
pub const MAX_SESSIONS_PER_WORKSPACE: usize = 16;
pub const MAX_STAGED_TOTAL_BYTES: u64 = 512 << 20;
pub const DEFAULT_IDLE_SESSION_TTL: Duration = Duration::from_secs(3600);
const MAX_ID_LEN: usize = 256;
const MAX_MIME_LEN: usize = 128;
const MAX_SKILL_LEN: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IngestBeginRequest {
    pub workspace: String,
    pub event_id: String,
    pub filename: String,
    pub mime: String,
    pub total_size_bytes: u64,
    pub content_sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_skill: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IngestBeginResponse {
    pub upload_id: String,
    pub chunk_size_bytes: usize,
    pub next_part: u32,
    pub already_committed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receipt: Option<OwnerReceipt>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IngestPartRequest {
    pub upload_id: String,
    pub part_index: u32,
    pub sha256: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IngestPartResponse {
    pub upload_id: String,
    pub part_index: u32,
    pub next_part: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IngestCommitRequest {
    pub workspace: String,
    pub event_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upload_id: Option<String>,
    pub total_parts: u32,
    pub content_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IngestCommitResult {
    pub already_committed: bool,
    pub receipt: OwnerReceipt,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommittedBlobMeta {
    pub workspace: String,
    pub event_id: String,
    pub filename: String,
    pub mime: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_skill: Option<String>,
    pub total_bytes: u64,
    pub content_sha256: String,
    pub receipt: OwnerReceipt,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uploader_subject: Option<String>,
}

fn is_lower_hex_sha256(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Streaming ingest persistence backend.
/// Parts are staged directly into the store and durably committed (blob + metadata + receipt +
/// revision ledger) before staged parts are removed.
pub trait IngestStore: Send + Sync {
    fn get_committed(&self, workspace: &str, event_id: &str) -> Result<Option<OwnerReceipt>>;
    fn stage_part(
        &self,
        upload_id: &str,
        part_index: u32,
        sha256: &str,
        bytes: &[u8],
    ) -> Result<()>;
    fn verify_staged_stream(&self, upload_id: &str, total_parts: u32) -> Result<(u64, String)>;
    fn discard_staged(&self, upload_id: &str) -> Result<()>;
    #[allow(clippy::too_many_arguments)]
    fn commit_staged_atomic(
        &self,
        workspace: &str,
        event_id: &str,
        upload_id: &str,
        filename: &str,
        mime: &str,
        label_skill: Option<&str>,
        total_parts: u32,
        content_sha256: &str,
        receipt: &OwnerReceipt,
    ) -> Result<OwnerReceipt>;
    #[allow(clippy::too_many_arguments)]
    fn commit_staged_atomic_with_uploader(
        &self,
        workspace: &str,
        event_id: &str,
        upload_id: &str,
        filename: &str,
        mime: &str,
        label_skill: Option<&str>,
        total_parts: u32,
        content_sha256: &str,
        receipt: &OwnerReceipt,
        _uploader_subject: Option<&str>,
    ) -> Result<OwnerReceipt> {
        self.commit_staged_atomic(
            workspace,
            event_id,
            upload_id,
            filename,
            mime,
            label_skill,
            total_parts,
            content_sha256,
            receipt,
        )
    }
    fn next_revision(&self, workspace: &str) -> Result<u64>;
    /// Optional hook allowing relay adapters to record the verified caller subject
    /// (`TrustDecision.effective_subject`) for an `upload_id` before commit.
    fn record_upload_subject(&self, _upload_id: &str, _subject: &str) {}
    /// Optional hook verifying the commit caller matches the subject that began `upload_id`.
    fn verify_upload_subject(&self, _upload_id: &str, _subject: &str) -> Result<()> {
        Ok(())
    }
    /// Optional hook verifying a commit replay for `(workspace, event_id)` matches the original uploader.
    fn verify_event_subject(
        &self,
        _workspace: &str,
        _event_id: &str,
        _subject: &str,
    ) -> Result<()> {
        Ok(())
    }
}

#[derive(Debug, Default)]
struct MemoryIngestState {
    revisions: HashMap<String, u64>,
    committed: HashMap<(String, String), (CommittedBlobMeta, Vec<u8>)>,
    staged: HashMap<String, BTreeMap<u32, (String, Vec<u8>)>>,
    staged_bytes: u64,
}

#[derive(Debug)]
pub struct InMemoryIngestStore {
    max_staged_bytes: u64,
    inner: Mutex<MemoryIngestState>,
}

impl Default for InMemoryIngestStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryIngestStore {
    pub fn new() -> Self {
        Self {
            max_staged_bytes: MAX_STAGED_TOTAL_BYTES,
            inner: Mutex::new(MemoryIngestState::default()),
        }
    }

    pub fn load_committed_blob(&self, workspace: &str, event_id: &str) -> Result<Option<Vec<u8>>> {
        let g = self
            .inner
            .lock()
            .map_err(|_| AdapterError::StorageError("ingest store poisoned".to_owned()))?;
        Ok(g.committed
            .get(&(workspace.to_owned(), event_id.to_owned()))
            .map(|(_, b)| b.clone()))
    }
}

impl IngestStore for InMemoryIngestStore {
    fn get_committed(&self, workspace: &str, event_id: &str) -> Result<Option<OwnerReceipt>> {
        let g = self
            .inner
            .lock()
            .map_err(|_| AdapterError::StorageError("ingest store poisoned".to_owned()))?;
        Ok(g.committed
            .get(&(workspace.to_owned(), event_id.to_owned()))
            .map(|(m, _)| m.receipt.clone()))
    }

    fn stage_part(
        &self,
        upload_id: &str,
        part_index: u32,
        sha256: &str,
        bytes: &[u8],
    ) -> Result<()> {
        let mut g = self
            .inner
            .lock()
            .map_err(|_| AdapterError::StorageError("ingest store poisoned".to_owned()))?;
        if let Some(parts) = g.staged.get(upload_id)
            && let Some((existing_sha, _)) = parts.get(&part_index)
        {
            return if ct_equals_str(existing_sha, sha256) {
                Ok(())
            } else {
                Err(AdapterError::PartConflict(format!(
                    "part {part_index} already exists with different SHA-256"
                )))
            };
        }
        let next_total = g
            .staged_bytes
            .checked_add(bytes.len() as u64)
            .ok_or_else(|| AdapterError::ResourceExhausted("staged quota overflow".to_owned()))?;
        if next_total > self.max_staged_bytes {
            return Err(AdapterError::ResourceExhausted(
                "total staged ingest quota exceeded".to_owned(),
            ));
        }
        g.staged_bytes = next_total;
        g.staged
            .entry(upload_id.to_owned())
            .or_default()
            .insert(part_index, (sha256.to_owned(), bytes.to_vec()));
        Ok(())
    }

    fn verify_staged_stream(&self, upload_id: &str, total_parts: u32) -> Result<(u64, String)> {
        let g = self
            .inner
            .lock()
            .map_err(|_| AdapterError::StorageError("ingest store poisoned".to_owned()))?;
        let parts = g
            .staged
            .get(upload_id)
            .ok_or_else(|| AdapterError::NotFound(format!("no staged parts for {upload_id}")))?;
        let mut hasher = Sha256::new();
        let mut total_bytes = 0u64;
        for idx in 0..total_parts {
            let (_sha, data) = parts
                .get(&idx)
                .ok_or_else(|| AdapterError::InvalidRequest(format!("missing part {idx}")))?;
            hasher.update(data);
            total_bytes += data.len() as u64;
        }
        Ok((total_bytes, hex::encode(hasher.finalize())))
    }

    fn discard_staged(&self, upload_id: &str) -> Result<()> {
        let mut g = self
            .inner
            .lock()
            .map_err(|_| AdapterError::StorageError("ingest store poisoned".to_owned()))?;
        if let Some(parts) = g.staged.remove(upload_id) {
            let freed: u64 = parts.values().map(|(_, b)| b.len() as u64).sum();
            g.staged_bytes = g.staged_bytes.saturating_sub(freed);
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn commit_staged_atomic_with_uploader(
        &self,
        workspace: &str,
        event_id: &str,
        upload_id: &str,
        filename: &str,
        mime: &str,
        label_skill: Option<&str>,
        total_parts: u32,
        content_sha256: &str,
        receipt: &OwnerReceipt,
        uploader_subject: Option<&str>,
    ) -> Result<OwnerReceipt> {
        let mut g = self
            .inner
            .lock()
            .map_err(|_| AdapterError::StorageError("ingest store poisoned".to_owned()))?;
        let key = (workspace.to_owned(), event_id.to_owned());
        if let Some((existing_sha, existing_receipt)) = g
            .committed
            .get(&key)
            .map(|(m, _)| (m.content_sha256.clone(), m.receipt.clone()))
        {
            if let Some(parts) = g.staged.remove(upload_id) {
                let freed: u64 = parts.values().map(|(_, b)| b.len() as u64).sum();
                g.staged_bytes = g.staged_bytes.saturating_sub(freed);
            }
            return if ct_equals_str(&existing_sha, content_sha256) {
                Ok(existing_receipt)
            } else {
                Err(AdapterError::EventIdConflict(
                    "event_id already committed with different content_sha256".to_owned(),
                ))
            };
        }
        let parts = g
            .staged
            .remove(upload_id)
            .ok_or_else(|| AdapterError::NotFound(format!("no staged parts for {upload_id}")))?;
        let freed: u64 = parts.values().map(|(_, b)| b.len() as u64).sum();
        g.staged_bytes = g.staged_bytes.saturating_sub(freed);
        let mut blob = Vec::with_capacity(freed as usize);
        for idx in 0..total_parts {
            let (_sha, data) = parts
                .get(&idx)
                .ok_or_else(|| AdapterError::InvalidRequest(format!("missing part {idx}")))?;
            blob.extend_from_slice(data);
        }
        let meta = CommittedBlobMeta {
            workspace: workspace.to_owned(),
            event_id: event_id.to_owned(),
            filename: filename.to_owned(),
            mime: mime.to_owned(),
            label_skill: label_skill.map(str::to_owned),
            total_bytes: blob.len() as u64,
            content_sha256: content_sha256.to_owned(),
            receipt: receipt.clone(),
            uploader_subject: uploader_subject.map(str::to_owned),
        };
        g.committed.insert(key, (meta, blob));
        Ok(receipt.clone())
    }

    fn commit_staged_atomic(
        &self,
        workspace: &str,
        event_id: &str,
        upload_id: &str,
        filename: &str,
        mime: &str,
        label_skill: Option<&str>,
        total_parts: u32,
        content_sha256: &str,
        receipt: &OwnerReceipt,
    ) -> Result<OwnerReceipt> {
        self.commit_staged_atomic_with_uploader(
            workspace,
            event_id,
            upload_id,
            filename,
            mime,
            label_skill,
            total_parts,
            content_sha256,
            receipt,
            None,
        )
    }

    fn next_revision(&self, workspace: &str) -> Result<u64> {
        let mut g = self
            .inner
            .lock()
            .map_err(|_| AdapterError::StorageError("ingest store poisoned".to_owned()))?;
        let rev = g.revisions.entry(workspace.to_owned()).or_insert(0);
        *rev += 1;
        Ok(*rev)
    }
}

#[derive(Debug, Default)]
struct FileStoreIndex {
    revisions: HashMap<String, u64>,
    committed: HashMap<(String, String), CommittedBlobMeta>,
    staged_bytes: u64,
}

fn atomic_write_file_0600(target: &Path, contents: &[u8]) -> Result<()> {
    let parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)
        .map_err(|e| AdapterError::StorageError(format!("mkdir failed: {e}")))?;
    let tmp = parent.join(format!(
        ".{}.tmp.{}",
        target
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file"),
        rand_hex(6)
    ));
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts
        .open(&tmp)
        .map_err(|e| AdapterError::StorageError(format!("create temp file: {e}")))?;
    if let Err(e) = file.write_all(contents).and_then(|()| file.sync_all()) {
        let _ = fs::remove_file(&tmp);
        return Err(AdapterError::StorageError(format!(
            "write/fsync failed: {e}"
        )));
    }
    drop(file);
    if let Err(e) = fs::rename(&tmp, target) {
        let _ = fs::remove_file(&tmp);
        return Err(AdapterError::StorageError(format!("rename failed: {e}")));
    }
    sync_dir(parent)
}

/// Flush parent directory metadata after atomic rename on Unix.
/// On non-Unix platforms (including Windows), directory `fsync` is skipped (best-effort):
/// `File::open(dir)` fails without `FILE_FLAG_BACKUP_SEMANTICS`, and `FlushFileBuffers` on a
/// directory handle requires write access. File contents are already `sync_all()`'d before
/// `fs::rename`, not directory metadata; Unix permission (`0600`/`0700`) enforcement is Unix-only,
/// so Windows callers should store ingest state inside a private user-profile directory.
fn sync_dir(dir: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        let f = File::open(dir)
            .map_err(|e| AdapterError::StorageError(format!("open dir for fsync: {e}")))?;
        f.sync_all()
            .map_err(|e| AdapterError::StorageError(format!("dir fsync failed: {e}")))?;
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
    }
    Ok(())
}

fn set_dir_0700(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)
        .map_err(|e| AdapterError::StorageError(format!("create dir failed: {e}")))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
            .map_err(|e| AdapterError::StorageError(format!("chmod 0700 failed: {e}")))?;
    }
    Ok(())
}

fn hash_file_streaming(path: &Path) -> Result<(u64, String)> {
    let mut f = File::open(path)
        .map_err(|e| AdapterError::StorageError(format!("open file for hash: {e}")))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 << 10];
    let mut total = 0u64;
    loop {
        let n = f
            .read(&mut buf)
            .map_err(|e| AdapterError::StorageError(format!("read file for hash: {e}")))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total += n as u64;
    }
    Ok((total, hex::encode(hasher.finalize())))
}

fn sweep_stale_tmp_files(dir: &Path) -> Result<()> {
    for ent in fs::read_dir(dir).map_err(|e| {
        AdapterError::StorageError(format!("read_dir {} failed: {e}", dir.display()))
    })? {
        let ent = ent.map_err(|e| AdapterError::StorageError(format!("dir entry error: {e}")))?;
        let name = ent.file_name();
        let name_s = name.to_string_lossy();
        if name_s.starts_with('.') && name_s.contains(".tmp.") {
            fs::remove_file(ent.path()).map_err(|e| {
                AdapterError::StorageError(format!(
                    "failed to remove stale temp file {}: {e}",
                    ent.path().display()
                ))
            })?;
        }
    }
    Ok(())
}

/// Durable disk-backed streaming `IngestStore` (`0700` dirs / `0600` files).
/// Holds an exclusive advisory lock (`root_dir/.lock`), fails closed on corrupt metadata or
/// missing blobs, serializes commits per `(workspace, event_id)`, and fsyncs committed blobs
/// + metadata + revision ledger BEFORE deleting staged parts.
type EventLockMap = HashMap<(String, String), Arc<Mutex<()>>>;

#[derive(Debug)]
pub struct FileIngestStore {
    _root_lock: File,
    staging_dir: PathBuf,
    blobs_dir: PathBuf,
    meta_dir: PathBuf,
    revisions_path: PathBuf,
    max_staged_bytes: u64,
    index: Mutex<FileStoreIndex>,
    upload_locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    event_locks: Mutex<EventLockMap>,
}

impl FileIngestStore {
    pub fn new(root_dir: impl Into<PathBuf>) -> Result<Self> {
        let root_dir = root_dir.into();
        let staging_dir = root_dir.join("staging");
        let blobs_dir = root_dir.join("blobs");
        let meta_dir = root_dir.join("meta");
        let revisions_path = root_dir.join("revisions.json");
        let lock_path = root_dir.join(".lock");
        set_dir_0700(&root_dir)?;

        // P1 #2(c): Acquire exclusive non-blocking advisory lock BEFORE sweeping staging/ or reading state!
        let mut lock_opts = OpenOptions::new();
        lock_opts
            .read(true)
            .write(true)
            .create(true)
            .truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            lock_opts
                .mode(0o600)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
        }
        let root_lock = lock_opts
            .open(&lock_path)
            .map_err(|e| AdapterError::StorageError(format!("open store lock: {e}")))?;
        let lock_meta = root_lock
            .metadata()
            .map_err(|e| AdapterError::StorageError(format!("stat store lock: {e}")))?;
        if !lock_meta.file_type().is_file() {
            return Err(AdapterError::StorageError(
                "store lock path is not a regular file".to_owned(),
            ));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = lock_meta.permissions().mode() & 0o777;
            if mode & 0o077 != 0 {
                return Err(AdapterError::StorageError(format!(
                    "store lock permissions {mode:o} are too permissive (require 0600)"
                )));
            }
        }
        root_lock.try_lock_exclusive().map_err(|e| {
            AdapterError::StorageError(format!(
                "FileIngestStore root {} is locked by another instance: {e}",
                root_dir.display()
            ))
        })?;

        // Sweep orphaned staging dirs on startup so restarts never leak disk quota!
        if staging_dir.exists() {
            fs::remove_dir_all(&staging_dir)
                .map_err(|e| AdapterError::StorageError(format!("sweep staging dir: {e}")))?;
        }
        set_dir_0700(&staging_dir)?;
        set_dir_0700(&blobs_dir)?;
        set_dir_0700(&meta_dir)?;
        sweep_stale_tmp_files(&root_dir)?;
        sweep_stale_tmp_files(&blobs_dir)?;
        sweep_stale_tmp_files(&meta_dir)?;

        let mut index = FileStoreIndex::default();
        if revisions_path.exists() {
            let raw = fs::read(&revisions_path)
                .map_err(|e| AdapterError::StorageError(format!("read revisions.json: {e}")))?;
            index.revisions = serde_json::from_slice(&raw)
                .map_err(|e| AdapterError::StorageError(format!("parse revisions.json: {e}")))?;
        }
        // P1 #2(b): Fail closed on unreadable/corrupt meta, missing blob, or stem mismatch; reconcile revisions.
        for ent in fs::read_dir(&meta_dir)
            .map_err(|e| AdapterError::StorageError(format!("read meta dir: {e}")))?
        {
            let ent =
                ent.map_err(|e| AdapterError::StorageError(format!("meta dir entry error: {e}")))?;
            let p = ent.path();
            if p.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            let file_stem = p
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or_else(|| AdapterError::StorageError("invalid meta filename".to_owned()))?;
            let raw = fs::read(&p).map_err(|e| {
                AdapterError::StorageError(format!("read meta {}: {e}", p.display()))
            })?;
            let m = serde_json::from_slice::<CommittedBlobMeta>(&raw).map_err(|e| {
                AdapterError::StorageError(format!("corrupt meta {}: {e}", p.display()))
            })?;
            let expected_stem = Self::record_stem(&m.workspace, &m.event_id);
            if file_stem != expected_stem {
                return Err(AdapterError::StorageError(format!(
                    "meta filename stem mismatch for {}/{}",
                    m.workspace, m.event_id
                )));
            }
            let blob_p = blobs_dir.join(format!("{expected_stem}.bin"));
            if !blob_p.is_file() {
                return Err(AdapterError::StorageError(format!(
                    "missing committed blob for {}/{}",
                    m.workspace, m.event_id
                )));
            }
            let entry = index.revisions.entry(m.workspace.clone()).or_insert(0);
            if m.receipt.revision > *entry {
                *entry = m.receipt.revision;
            }
            index
                .committed
                .insert((m.workspace.clone(), m.event_id.clone()), m);
        }
        // P1 #2: Because `meta/<stem>.json` is the atomic commit point under `.lock`, any
        // `blobs/<stem>.bin` without a matching entry in `index.committed` is provably uncommitted.
        let valid_stems: std::collections::HashSet<String> = index
            .committed
            .keys()
            .map(|(ws, eid)| Self::record_stem(ws, eid))
            .collect();
        for ent in fs::read_dir(&blobs_dir)
            .map_err(|e| AdapterError::StorageError(format!("read blobs dir: {e}")))?
        {
            let ent =
                ent.map_err(|e| AdapterError::StorageError(format!("blob dir entry error: {e}")))?;
            let p = ent.path();
            if p.extension().and_then(|s| s.to_str()) != Some("bin") {
                continue;
            }
            if let Some(stem) = p.file_stem().and_then(|s| s.to_str())
                && !valid_stems.contains(stem)
            {
                fs::remove_file(&p).map_err(|e| {
                    AdapterError::StorageError(format!(
                        "failed to remove orphan blob {}: {e}",
                        p.display()
                    ))
                })?;
            }
        }
        Ok(Self {
            _root_lock: root_lock,
            staging_dir,
            blobs_dir,
            meta_dir,
            revisions_path,
            max_staged_bytes: MAX_STAGED_TOTAL_BYTES,
            index: Mutex::new(index),
            upload_locks: Mutex::new(HashMap::new()),
            event_locks: Mutex::new(HashMap::new()),
        })
    }

    fn event_lock(&self, workspace: &str, event_id: &str) -> Result<Arc<Mutex<()>>> {
        let mut g = self
            .event_locks
            .lock()
            .map_err(|_| AdapterError::StorageError("event locks poisoned".to_owned()))?;
        Ok(g.entry((workspace.to_owned(), event_id.to_owned()))
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone())
    }

    fn record_stem(workspace: &str, event_id: &str) -> String {
        let mut h = Sha256::new();
        h.update(workspace.as_bytes());
        h.update(b"\0");
        h.update(event_id.as_bytes());
        hex::encode(h.finalize())
    }

    fn upload_dir(&self, upload_id: &str) -> Result<PathBuf> {
        if upload_id.is_empty()
            || !upload_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err(AdapterError::InvalidRequest("invalid upload_id".to_owned()));
        }
        Ok(self.staging_dir.join(upload_id))
    }

    fn upload_lock(&self, upload_id: &str) -> Result<Arc<Mutex<()>>> {
        let mut g = self
            .upload_locks
            .lock()
            .map_err(|_| AdapterError::StorageError("upload locks poisoned".to_owned()))?;
        Ok(g.entry(upload_id.to_owned())
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone())
    }

    fn part_path(dir: &Path, part_index: u32) -> PathBuf {
        dir.join(format!("part-{part_index:08}.bin"))
    }

    fn blob_path(&self, workspace: &str, event_id: &str) -> PathBuf {
        self.blobs_dir
            .join(format!("{}.bin", Self::record_stem(workspace, event_id)))
    }

    fn meta_path(&self, workspace: &str, event_id: &str) -> PathBuf {
        self.meta_dir
            .join(format!("{}.json", Self::record_stem(workspace, event_id)))
    }

    pub fn load_committed_meta(
        &self,
        workspace: &str,
        event_id: &str,
    ) -> Result<Option<CommittedBlobMeta>> {
        let g = self
            .index
            .lock()
            .map_err(|_| AdapterError::StorageError("ingest store poisoned".to_owned()))?;
        Ok(g.committed
            .get(&(workspace.to_owned(), event_id.to_owned()))
            .cloned())
    }

    pub fn load_committed_blob(&self, workspace: &str, event_id: &str) -> Result<Option<Vec<u8>>> {
        let p = self.blob_path(workspace, event_id);
        if !p.exists() {
            return Ok(None);
        }
        let bytes = fs::read(&p)
            .map_err(|e| AdapterError::StorageError(format!("read committed blob: {e}")))?;
        Ok(Some(bytes))
    }

    fn remove_staging_dir(&self, upload_id: &str) {
        if let Ok(dir) = self.upload_dir(upload_id)
            && dir.exists()
        {
            let mut freed = 0u64;
            if let Ok(entries) = fs::read_dir(&dir) {
                for ent in entries.flatten() {
                    if let Ok(m) = ent.metadata() {
                        freed = freed.saturating_add(m.len());
                    }
                }
            }
            let _ = fs::remove_dir_all(&dir);
            if let Ok(mut g) = self.index.lock() {
                g.staged_bytes = g.staged_bytes.saturating_sub(freed);
            }
        }
        if let Ok(mut locks) = self.upload_locks.lock()
            && locks
                .get(upload_id)
                .is_some_and(|arc| Arc::strong_count(arc) == 1)
        {
            locks.remove(upload_id);
        }
    }
}

impl IngestStore for FileIngestStore {
    fn get_committed(&self, workspace: &str, event_id: &str) -> Result<Option<OwnerReceipt>> {
        let g = self
            .index
            .lock()
            .map_err(|_| AdapterError::StorageError("ingest store poisoned".to_owned()))?;
        Ok(g.committed
            .get(&(workspace.to_owned(), event_id.to_owned()))
            .map(|m| m.receipt.clone()))
    }

    fn stage_part(
        &self,
        upload_id: &str,
        part_index: u32,
        sha256: &str,
        bytes: &[u8],
    ) -> Result<()> {
        let dir = self.upload_dir(upload_id)?;
        let ulock = self.upload_lock(upload_id)?;
        let _ug = ulock
            .lock()
            .map_err(|_| AdapterError::StorageError("upload lock poisoned".to_owned()))?;
        set_dir_0700(&dir)?;
        let target = Self::part_path(&dir, part_index);
        if target.exists() {
            let (_len, existing_sha) = hash_file_streaming(&target)?;
            return if ct_equals_str(&existing_sha, sha256) {
                Ok(())
            } else {
                Err(AdapterError::PartConflict(format!(
                    "part {part_index} already exists with different SHA-256"
                )))
            };
        }
        {
            let mut g = self
                .index
                .lock()
                .map_err(|_| AdapterError::StorageError("ingest store poisoned".to_owned()))?;
            let next_total = g
                .staged_bytes
                .checked_add(bytes.len() as u64)
                .ok_or_else(|| {
                    AdapterError::ResourceExhausted("staged disk quota overflow".to_owned())
                })?;
            if next_total > self.max_staged_bytes {
                return Err(AdapterError::ResourceExhausted(
                    "total staged ingest disk quota exceeded".to_owned(),
                ));
            }
            g.staged_bytes = next_total;
        }
        if let Err(e) = atomic_write_file_0600(&target, bytes) {
            if let Ok(mut g) = self.index.lock() {
                g.staged_bytes = g.staged_bytes.saturating_sub(bytes.len() as u64);
            }
            return Err(e);
        }
        Ok(())
    }

    fn verify_staged_stream(&self, upload_id: &str, total_parts: u32) -> Result<(u64, String)> {
        let dir = self.upload_dir(upload_id)?;
        let mut hasher = Sha256::new();
        let mut total_bytes = 0u64;
        let mut buf = vec![0u8; 64 << 10];
        for idx in 0..total_parts {
            let path = Self::part_path(&dir, idx);
            let mut file = File::open(&path)
                .map_err(|_| AdapterError::InvalidRequest(format!("missing staged part {idx}")))?;
            loop {
                let n = file
                    .read(&mut buf)
                    .map_err(|e| AdapterError::StorageError(format!("read part {idx}: {e}")))?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
                total_bytes += n as u64;
            }
        }
        Ok((total_bytes, hex::encode(hasher.finalize())))
    }

    fn discard_staged(&self, upload_id: &str) -> Result<()> {
        let ulock = self.upload_lock(upload_id)?;
        let _ug = ulock
            .lock()
            .map_err(|_| AdapterError::StorageError("upload lock poisoned".to_owned()))?;
        self.remove_staging_dir(upload_id);
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn commit_staged_atomic_with_uploader(
        &self,
        workspace: &str,
        event_id: &str,
        upload_id: &str,
        filename: &str,
        mime: &str,
        label_skill: Option<&str>,
        total_parts: u32,
        content_sha256: &str,
        receipt: &OwnerReceipt,
        uploader_subject: Option<&str>,
    ) -> Result<OwnerReceipt> {
        let stage_dir = self.upload_dir(upload_id)?;
        // P1 #2(a): Lock per (workspace, event_id) FIRST so concurrent commits for the same event
        // serialize and never overwrite each other's final blob or metadata!
        let elock = self.event_lock(workspace, event_id)?;
        let _eg = elock
            .lock()
            .map_err(|_| AdapterError::StorageError("event lock poisoned".to_owned()))?;
        let ulock = self.upload_lock(upload_id)?;
        let _ug = ulock
            .lock()
            .map_err(|_| AdapterError::StorageError("upload lock poisoned".to_owned()))?;

        // Fast idempotency / conflict check under index lock.
        {
            let g = self
                .index
                .lock()
                .map_err(|_| AdapterError::StorageError("ingest store poisoned".to_owned()))?;
            let key = (workspace.to_owned(), event_id.to_owned());
            if let Some((existing_sha, existing_receipt)) = g
                .committed
                .get(&key)
                .map(|m| (m.content_sha256.clone(), m.receipt.clone()))
            {
                drop(g);
                self.remove_staging_dir(upload_id);
                return if ct_equals_str(&existing_sha, content_sha256) {
                    Ok(existing_receipt)
                } else {
                    Err(AdapterError::EventIdConflict(
                        "event_id already committed with different content_sha256".to_owned(),
                    ))
                };
            }
        }

        // If `meta_path` already exists on disk (e.g., rename succeeded but `sync_dir` failed
        // transiently in-process before updating `index.committed`), recover idempotently!
        let final_blob = self.blob_path(workspace, event_id);
        let meta_path = self.meta_path(workspace, event_id);
        if matches!(meta_path.try_exists(), Ok(true)) {
            sync_dir(&self.meta_dir)?;
            let raw = fs::read(&meta_path)
                .map_err(|e| AdapterError::StorageError(format!("read meta for recovery: {e}")))?;
            let recovered: CommittedBlobMeta = serde_json::from_slice(&raw).map_err(|e| {
                AdapterError::StorageError(format!("corrupt meta on recovery: {e}"))
            })?;
            let expected_stem = Self::record_stem(workspace, event_id);
            let actual_stem = Self::record_stem(&recovered.workspace, &recovered.event_id);
            if actual_stem != expected_stem || !final_blob.is_file() {
                return Err(AdapterError::StorageError(
                    "recovered metadata does not match expected stem or blob missing".to_owned(),
                ));
            }
            {
                let mut g = self
                    .index
                    .lock()
                    .map_err(|_| AdapterError::StorageError("ingest store poisoned".to_owned()))?;
                g.committed.insert(
                    (workspace.to_owned(), event_id.to_owned()),
                    recovered.clone(),
                );
            }
            self.remove_staging_dir(upload_id);
            return if ct_equals_str(&recovered.content_sha256, content_sha256) {
                Ok(recovered.receipt)
            } else {
                Err(AdapterError::EventIdConflict(
                    "event_id already committed with different content_sha256".to_owned(),
                ))
            };
        }

        // Refuse to overwrite an existing final blob lacking a matching index/meta record!
        if final_blob.exists() {
            return Err(AdapterError::StorageError(format!(
                "refusing to overwrite unindexed blob for {workspace}/{event_id}"
            )));
        }

        // 1. Durably assemble staged parts into a 0600 temp blob in 64 KiB chunks & verify SHA-256!
        let tmp_blob = self.blobs_dir.join(format!(
            ".{}.tmp.{}",
            Self::record_stem(workspace, event_id),
            rand_hex(6)
        ));
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut out = opts
            .open(&tmp_blob)
            .map_err(|e| AdapterError::StorageError(format!("create committed blob: {e}")))?;
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; 64 << 10];
        let mut total_bytes = 0u64;
        for idx in 0..total_parts {
            let p = Self::part_path(&stage_dir, idx);
            let mut pf = File::open(&p).map_err(|e| {
                let _ = fs::remove_file(&tmp_blob);
                AdapterError::StorageError(format!("open staged part {idx}: {e}"))
            })?;
            loop {
                let n = pf.read(&mut buf).map_err(|e| {
                    let _ = fs::remove_file(&tmp_blob);
                    AdapterError::StorageError(format!("read staged part {idx}: {e}"))
                })?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
                out.write_all(&buf[..n]).map_err(|e| {
                    let _ = fs::remove_file(&tmp_blob);
                    AdapterError::StorageError(format!("write committed blob: {e}"))
                })?;
                total_bytes += n as u64;
            }
        }
        let actual_sha = hex::encode(hasher.finalize());
        if !ct_equals_str(&actual_sha, content_sha256) {
            let _ = fs::remove_file(&tmp_blob);
            return Err(AdapterError::InvalidRequest(
                "assembled blob SHA-256 mismatch".to_owned(),
            ));
        }
        if let Err(e) = out.sync_all() {
            let _ = fs::remove_file(&tmp_blob);
            return Err(AdapterError::StorageError(format!(
                "fsync committed blob: {e}"
            )));
        }
        drop(out);
        if let Err(e) = fs::rename(&tmp_blob, &final_blob) {
            let _ = fs::remove_file(&tmp_blob);
            return Err(AdapterError::StorageError(format!(
                "rename committed blob: {e}"
            )));
        }
        if let Err(e) = sync_dir(&self.blobs_dir) {
            if matches!(meta_path.try_exists(), Ok(false)) {
                let _ = fs::remove_file(&final_blob);
            }
            return Err(e);
        }

        // 2. Durably persist metadata + signed receipt (atomic 0600 + fsync).
        let meta = CommittedBlobMeta {
            workspace: workspace.to_owned(),
            event_id: event_id.to_owned(),
            filename: filename.to_owned(),
            mime: mime.to_owned(),
            label_skill: label_skill.map(str::to_owned),
            total_bytes,
            content_sha256: content_sha256.to_owned(),
            receipt: receipt.clone(),
            uploader_subject: uploader_subject.map(str::to_owned),
        };
        let meta_bytes = serde_json::to_vec(&meta)
            .map_err(|e| AdapterError::StorageError(format!("serialize meta: {e}")))?;
        if let Err(e) = atomic_write_file_0600(&meta_path, &meta_bytes) {
            if matches!(meta_path.try_exists(), Ok(false)) {
                let _ = fs::remove_file(&final_blob);
            }
            return Err(e);
        }

        // 3. Update in-memory index and ONLY THEN remove staged parts!
        let key = (workspace.to_owned(), event_id.to_owned());
        {
            let mut g = self
                .index
                .lock()
                .map_err(|_| AdapterError::StorageError("ingest store poisoned".to_owned()))?;
            g.committed.insert(key, meta);
        }
        self.remove_staging_dir(upload_id);
        Ok(receipt.clone())
    }

    fn commit_staged_atomic(
        &self,
        workspace: &str,
        event_id: &str,
        upload_id: &str,
        filename: &str,
        mime: &str,
        label_skill: Option<&str>,
        total_parts: u32,
        content_sha256: &str,
        receipt: &OwnerReceipt,
    ) -> Result<OwnerReceipt> {
        self.commit_staged_atomic_with_uploader(
            workspace,
            event_id,
            upload_id,
            filename,
            mime,
            label_skill,
            total_parts,
            content_sha256,
            receipt,
            None,
        )
    }

    fn next_revision(&self, workspace: &str) -> Result<u64> {
        let mut g = self
            .index
            .lock()
            .map_err(|_| AdapterError::StorageError("ingest store poisoned".to_owned()))?;
        let next_rev = {
            let rev = g.revisions.entry(workspace.to_owned()).or_insert(0);
            *rev += 1;
            *rev
        };
        let raw = serde_json::to_vec(&g.revisions)
            .map_err(|e| AdapterError::StorageError(format!("serialize revisions: {e}")))?;
        atomic_write_file_0600(&self.revisions_path, &raw)?;
        Ok(next_rev)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SessionState {
    Active,
    Committing,
    Aborted,
}

struct UploadSession {
    upload_id: String,
    workspace: String,
    event_id: String,
    filename: String,
    mime: String,
    label_skill: Option<String>,
    total_size_bytes: u64,
    content_sha256: String,
    part_hashes: BTreeMap<u32, String>,
    state: SessionState,
    last_activity: Instant,
    owner_subject: Option<String>,
}

impl UploadSession {
    fn next_contiguous_part(&self) -> u32 {
        let mut next = 0u32;
        while self.part_hashes.contains_key(&next) {
            next += 1;
        }
        next
    }

    fn expected_part_len(&self, part_index: u32) -> Option<usize> {
        let total = self.total_size_bytes;
        let max_parts = (total as usize).div_ceil(INGEST_CHUNK_SIZE_BYTES).max(1) as u32;
        if part_index >= max_parts {
            return None;
        }
        if total == 0 {
            return Some(0);
        }
        let start = (part_index as u64) * (INGEST_CHUNK_SIZE_BYTES as u64);
        let rem = total.saturating_sub(start);
        Some(rem.min(INGEST_CHUNK_SIZE_BYTES as u64) as usize)
    }
}

#[derive(Default)]
struct IngestSessions {
    by_id: HashMap<String, UploadSession>,
    by_event: HashMap<(String, String), String>,
}

struct RamBudgetGuard<'a> {
    active: &'a AtomicUsize,
    bytes: usize,
}

impl Drop for RamBudgetGuard<'_> {
    fn drop(&mut self) {
        if self.bytes > 0 {
            self.active.fetch_sub(self.bytes, Ordering::AcqRel);
        }
    }
}

struct InFlightGuard<'a>(&'a AtomicUsize);

impl Drop for InFlightGuard<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

pub struct ChunkedIngestService {
    owner_node: String,
    signer: Arc<dyn CoreSigner>,
    store: Arc<dyn IngestStore>,
    sessions: Mutex<IngestSessions>,
    in_flight_sem: Semaphore,
    current_in_flight: AtomicUsize,
    max_in_flight_observed: AtomicUsize,
    active_ram: AtomicUsize,
    peak_ram: AtomicUsize,
    idle_session_ttl: Duration,
    max_total_bytes: u64,
}

impl std::fmt::Debug for ChunkedIngestService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChunkedIngestService")
            .field("owner_node", &self.owner_node)
            .finish_non_exhaustive()
    }
}

fn update_max(target: &AtomicUsize, value: usize) {
    let mut cur = target.load(Ordering::Acquire);
    while value > cur {
        match target.compare_exchange_weak(cur, value, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => break,
            Err(actual) => cur = actual,
        }
    }
}

impl ChunkedIngestService {
    pub fn new(
        owner_node: impl Into<String>,
        signer: Arc<dyn CoreSigner>,
        store: Arc<dyn IngestStore>,
    ) -> Self {
        Self {
            owner_node: owner_node.into(),
            signer,
            store,
            sessions: Mutex::new(IngestSessions::default()),
            in_flight_sem: Semaphore::new(MAX_IN_FLIGHT_CHUNKS),
            current_in_flight: AtomicUsize::new(0),
            max_in_flight_observed: AtomicUsize::new(0),
            active_ram: AtomicUsize::new(0),
            peak_ram: AtomicUsize::new(0),
            idle_session_ttl: DEFAULT_IDLE_SESSION_TTL,
            max_total_bytes: MAX_TOTAL_UPLOAD_BYTES,
        }
    }

    pub fn with_max_total_bytes(mut self, max_bytes: u64) -> Self {
        self.max_total_bytes = max_bytes.min(MAX_TOTAL_UPLOAD_BYTES);
        self
    }

    pub fn record_upload_subject(&self, upload_id: &str, subject: &str) {
        let trimmed = subject.trim();
        if !trimmed.is_empty()
            && let Ok(mut g) = self.sessions.lock()
            && let Some(sess) = g.by_id.get_mut(upload_id)
            && sess.owner_subject.is_none()
        {
            sess.owner_subject = Some(trimmed.to_owned());
        }
        self.store.record_upload_subject(upload_id, subject);
    }

    pub fn verify_upload_subject(&self, upload_id: &str, subject: &str) -> Result<()> {
        let trimmed = subject.trim();
        if let Ok(g) = self.sessions.lock()
            && let Some(sess) = g.by_id.get(upload_id)
            && let Some(ref owner) = sess.owner_subject
            && !ct_equals_str(owner, trimmed)
        {
            return Err(AdapterError::Forbidden(
                "ingest caller does not match upload initiator".to_owned(),
            ));
        }
        self.store.verify_upload_subject(upload_id, subject)
    }

    pub fn verify_event_subject(
        &self,
        workspace: &str,
        event_id: &str,
        subject: &str,
    ) -> Result<()> {
        self.store
            .verify_event_subject(workspace, event_id, subject)
    }

    pub fn resolve_upload_id(
        &self,
        workspace: &str,
        event_id: &str,
        upload_id: Option<&str>,
    ) -> Option<String> {
        if let Some(uid) = upload_id.filter(|s| !s.is_empty()) {
            return Some(uid.to_owned());
        }
        self.sessions.lock().ok().and_then(|g| {
            g.by_event
                .get(&(workspace.to_owned(), event_id.to_owned()))
                .cloned()
        })
    }

    pub fn with_idle_session_ttl(mut self, ttl: Duration) -> Self {
        self.idle_session_ttl = ttl;
        self
    }

    pub fn active_ram_bytes(&self) -> usize {
        self.active_ram.load(Ordering::Acquire)
    }

    pub fn peak_ram_bytes(&self) -> usize {
        self.peak_ram.load(Ordering::Acquire)
    }

    pub fn max_concurrent_chunks_observed(&self) -> usize {
        self.max_in_flight_observed.load(Ordering::Acquire)
    }

    fn reserve_ram(&self, bytes: usize) -> Result<RamBudgetGuard<'_>> {
        let mut cur = self.active_ram.load(Ordering::Acquire);
        loop {
            let next = cur
                .checked_add(bytes)
                .ok_or_else(|| AdapterError::ResourceExhausted("RAM budget overflow".to_owned()))?;
            if next > MAX_UPLOAD_RAM_BYTES {
                return Err(AdapterError::ResourceExhausted(format!(
                    "upload RAM budget ({MAX_UPLOAD_RAM_BYTES} bytes) exceeded"
                )));
            }
            match self.active_ram.compare_exchange_weak(
                cur,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => {
                    update_max(&self.peak_ram, next);
                    return Ok(RamBudgetGuard {
                        active: &self.active_ram,
                        bytes,
                    });
                }
                Err(actual) => cur = actual,
            }
        }
    }

    pub fn upload_belongs_to_workspace(&self, upload_id: &str, workspace: &str) -> bool {
        self.sessions
            .lock()
            .ok()
            .and_then(|g| g.by_id.get(upload_id).map(|s| s.workspace == workspace))
            .unwrap_or(false)
    }

    /// Discards an active staging session (refusing while `Committing`) and cleans up staged bytes.
    pub fn abort_session(&self, upload_id: &str) -> Result<bool> {
        let should_discard = {
            let mut g = self
                .sessions
                .lock()
                .map_err(|_| AdapterError::StorageError("ingest sessions poisoned".to_owned()))?;
            let Some(sess) = g.by_id.get_mut(upload_id) else {
                return Ok(false);
            };
            if sess.state == SessionState::Committing {
                return Err(AdapterError::EventIdConflict(
                    "cannot abort upload while commit is in progress".to_owned(),
                ));
            }
            sess.state = SessionState::Aborted;
            let key = (sess.workspace.clone(), sess.event_id.clone());
            g.by_event.remove(&key);
            g.by_id.remove(upload_id);
            true
        };
        if should_discard {
            self.store.discard_staged(upload_id)?;
        }
        Ok(should_discard)
    }

    pub fn begin(&self, req: IngestBeginRequest) -> Result<IngestBeginResponse> {
        if !is_valid_workspace_id(&req.workspace)
            || req.event_id.is_empty()
            || req.event_id.len() > MAX_ID_LEN
            || req.filename.is_empty()
            || req.filename.len() > MAX_ID_LEN
            || req.mime.is_empty()
            || req.mime.len() > MAX_MIME_LEN
            || req
                .label_skill
                .as_deref()
                .is_some_and(|s| s.len() > MAX_SKILL_LEN)
            || !is_lower_hex_sha256(&req.content_sha256)
        {
            return Err(AdapterError::InvalidRequest(
                "invalid ingest.begin request or metadata bounds".to_owned(),
            ));
        }
        if req.total_size_bytes > self.max_total_bytes {
            return Err(AdapterError::PayloadTooLarge(
                "total upload size exceeds maximum allowed size".to_owned(),
            ));
        }

        let (reaped, res) = {
            let mut g = self
                .sessions
                .lock()
                .map_err(|_| AdapterError::StorageError("ingest sessions poisoned".to_owned()))?;

            // P1 #3: Reap idle Active sessions (never Committing) before enforcing session caps!
            let now = Instant::now();
            let idle_ids: Vec<String> = g
                .by_id
                .iter()
                .filter(|(_, s)| {
                    s.state == SessionState::Active
                        && now.saturating_duration_since(s.last_activity) >= self.idle_session_ttl
                })
                .map(|(id, _)| id.clone())
                .collect();
            for id in &idle_ids {
                if let Some(s) = g.by_id.remove(id) {
                    g.by_event.remove(&(s.workspace, s.event_id));
                }
            }

            // Re-check get_committed() under the sessions lock to avoid racing orphan sessions!
            match self.store.get_committed(&req.workspace, &req.event_id) {
                Ok(Some(existing)) => {
                    let r = if ct_equals_str(&existing.content_sha256, &req.content_sha256) {
                        Ok(IngestBeginResponse {
                            upload_id: String::new(),
                            chunk_size_bytes: INGEST_CHUNK_SIZE_BYTES,
                            next_part: 0,
                            already_committed: true,
                            receipt: Some(existing),
                        })
                    } else {
                        Err(AdapterError::EventIdConflict(
                            "event_id already committed with different content_sha256".to_owned(),
                        ))
                    };
                    (idle_ids, r)
                }
                Err(e) => (idle_ids, Err(e)),
                Ok(None) => {
                    let key = (req.workspace.clone(), req.event_id.clone());
                    let r = if let Some(existing_id) = g.by_event.get(&key).cloned()
                        && let Some(sess) = g.by_id.get_mut(&existing_id)
                    {
                        if !ct_equals_str(&sess.content_sha256, &req.content_sha256)
                            || sess.total_size_bytes != req.total_size_bytes
                        {
                            Err(AdapterError::EventIdConflict(
                                "in-progress event_id has conflicting metadata or SHA-256"
                                    .to_owned(),
                            ))
                        } else {
                            sess.last_activity = now;
                            Ok(IngestBeginResponse {
                                upload_id: sess.upload_id.clone(),
                                chunk_size_bytes: INGEST_CHUNK_SIZE_BYTES,
                                next_part: sess.next_contiguous_part(),
                                already_committed: false,
                                receipt: None,
                            })
                        }
                    } else if g.by_id.len() >= MAX_ACTIVE_SESSIONS {
                        Err(AdapterError::ResourceExhausted(
                            "global active ingest session cap reached".to_owned(),
                        ))
                    } else if g
                        .by_id
                        .values()
                        .filter(|s| s.workspace == req.workspace)
                        .count()
                        >= MAX_SESSIONS_PER_WORKSPACE
                    {
                        Err(AdapterError::ResourceExhausted(
                            "per-workspace active ingest session cap reached".to_owned(),
                        ))
                    } else {
                        let upload_id = format!("upl-{}", rand_hex(12));
                        let sess = UploadSession {
                            upload_id: upload_id.clone(),
                            workspace: req.workspace,
                            event_id: req.event_id,
                            filename: req.filename,
                            mime: req.mime,
                            label_skill: req.label_skill,
                            total_size_bytes: req.total_size_bytes,
                            content_sha256: req.content_sha256,
                            part_hashes: BTreeMap::new(),
                            state: SessionState::Active,
                            last_activity: now,
                            owner_subject: None,
                        };
                        g.by_event.insert(key, upload_id.clone());
                        g.by_id.insert(upload_id.clone(), sess);
                        Ok(IngestBeginResponse {
                            upload_id,
                            chunk_size_bytes: INGEST_CHUNK_SIZE_BYTES,
                            next_part: 0,
                            already_committed: false,
                            receipt: None,
                        })
                    };
                    (idle_ids, r)
                }
            }
        };
        for id in reaped {
            let _ = self.store.discard_staged(&id);
        }
        res
    }

    pub async fn put_part(&self, req: IngestPartRequest) -> Result<IngestPartResponse> {
        if req.bytes.len() > INGEST_CHUNK_SIZE_BYTES {
            return Err(AdapterError::PayloadTooLarge(
                "ingest part exceeds 2 MiB maximum".to_owned(),
            ));
        }
        if !is_lower_hex_sha256(&req.sha256) {
            return Err(AdapterError::InvalidRequest(
                "invalid part sha256 (require lowercase hex)".to_owned(),
            ));
        }
        // Reserve RAM BEFORE awaiting semaphore so queued buffers count against <= 16 MiB!
        let _ram_guard = self.reserve_ram(req.bytes.len())?;
        let _permit = self
            .in_flight_sem
            .acquire()
            .await
            .map_err(|_| AdapterError::UpstreamError("ingest semaphore closed".to_owned()))?;
        let inflight = self.current_in_flight.fetch_add(1, Ordering::AcqRel) + 1;
        update_max(&self.max_in_flight_observed, inflight);
        let _inflight_guard = InFlightGuard(&self.current_in_flight);

        let actual_sha = sha256_hex(&req.bytes);
        if !ct_equals_str(&actual_sha, &req.sha256) {
            return Err(AdapterError::InvalidRequest(
                "part SHA-256 mismatch".to_owned(),
            ));
        }

        // Validate session existence, Active state, exact expected chunk length, and conflicts.
        {
            let mut g = self
                .sessions
                .lock()
                .map_err(|_| AdapterError::StorageError("ingest sessions poisoned".to_owned()))?;
            let sess = g.by_id.get_mut(&req.upload_id).ok_or_else(|| {
                AdapterError::NotFound(format!("unknown upload_id {}", req.upload_id))
            })?;
            if sess.state != SessionState::Active {
                return Err(AdapterError::EventIdConflict(
                    "upload session is no longer accepting parts".to_owned(),
                ));
            }
            let expected_len = sess.expected_part_len(req.part_index).ok_or_else(|| {
                AdapterError::InvalidRequest(format!("part_index {} out of bounds", req.part_index))
            })?;
            if req.bytes.len() != expected_len {
                return Err(AdapterError::InvalidRequest(format!(
                    "part {} length {} does not match expected {}",
                    req.part_index,
                    req.bytes.len(),
                    expected_len
                )));
            }
            if let Some(existing_sha) = sess.part_hashes.get(&req.part_index) {
                return if ct_equals_str(existing_sha, &actual_sha) {
                    sess.last_activity = Instant::now();
                    Ok(IngestPartResponse {
                        upload_id: sess.upload_id.clone(),
                        part_index: req.part_index,
                        next_part: sess.next_contiguous_part(),
                    })
                } else {
                    Err(AdapterError::PartConflict(format!(
                        "part {} already exists with different SHA-256",
                        req.part_index
                    )))
                };
            }
        }

        self.store
            .stage_part(&req.upload_id, req.part_index, &actual_sha, &req.bytes)?;

        let mut g = self
            .sessions
            .lock()
            .map_err(|_| AdapterError::StorageError("ingest sessions poisoned".to_owned()))?;
        let Some(sess) = g.by_id.get_mut(&req.upload_id) else {
            // Session was aborted concurrently while staging — clean up staged part!
            drop(g);
            let _ = self.store.discard_staged(&req.upload_id);
            return Err(AdapterError::NotFound(format!(
                "upload {} was aborted",
                req.upload_id
            )));
        };
        if sess.state != SessionState::Active {
            return Err(AdapterError::EventIdConflict(
                "upload session transitioned out of Active during stage_part".to_owned(),
            ));
        }
        sess.part_hashes.insert(req.part_index, actual_sha);
        sess.last_activity = Instant::now();
        Ok(IngestPartResponse {
            upload_id: sess.upload_id.clone(),
            part_index: req.part_index,
            next_part: sess.next_contiguous_part(),
        })
    }

    pub fn commit(&self, req: IngestCommitRequest, now_unix: i64) -> Result<IngestCommitResult> {
        if !is_valid_workspace_id(&req.workspace)
            || req.event_id.is_empty()
            || !is_lower_hex_sha256(&req.content_sha256)
        {
            return Err(AdapterError::InvalidRequest(
                "invalid ingest.commit request".to_owned(),
            ));
        }

        if let Some(existing) = self.store.get_committed(&req.workspace, &req.event_id)? {
            // Clean up any redundant session left by a racing begin().
            let orphan = self.sessions.lock().ok().and_then(|mut g| {
                g.by_event
                    .remove(&(req.workspace.clone(), req.event_id.clone()))
                    .inspect(|uid| {
                        g.by_id.remove(uid);
                    })
            });
            if let Some(uid) = orphan {
                let _ = self.store.discard_staged(&uid);
            }
            return if ct_equals_str(&existing.content_sha256, &req.content_sha256) {
                Ok(IngestCommitResult {
                    already_committed: true,
                    receipt: existing,
                })
            } else {
                Err(AdapterError::EventIdConflict(
                    "event_id already committed with different content_sha256".to_owned(),
                ))
            };
        }

        // Transition Active -> Committing WITHOUT removing session yet (allows safe retry on transient failure).
        let (upload_id, filename, mime, label_skill, total_size_bytes) = {
            let mut g = self
                .sessions
                .lock()
                .map_err(|_| AdapterError::StorageError("ingest sessions poisoned".to_owned()))?;
            let key = (req.workspace.clone(), req.event_id.clone());
            let uid = req
                .upload_id
                .clone()
                .or_else(|| g.by_event.get(&key).cloned())
                .ok_or_else(|| {
                    AdapterError::NotFound("no staged upload for event_id".to_owned())
                })?;
            let s = g
                .by_id
                .get_mut(&uid)
                .ok_or_else(|| AdapterError::NotFound(format!("unknown upload_id {uid}")))?;
            if s.workspace != req.workspace || s.event_id != req.event_id {
                return Err(AdapterError::InvalidRequest(
                    "upload_id does not match workspace/event_id".to_owned(),
                ));
            }
            if !ct_equals_str(&s.content_sha256, &req.content_sha256) {
                return Err(AdapterError::EventIdConflict(
                    "commit content_sha256 conflicts with ingest.begin".to_owned(),
                ));
            }
            if s.state == SessionState::Committing {
                return Err(AdapterError::EventIdConflict(
                    "upload commit already in progress".to_owned(),
                ));
            }
            if s.part_hashes.len() != req.total_parts as usize
                || s.next_contiguous_part() != req.total_parts
            {
                return Err(AdapterError::InvalidRequest(format!(
                    "missing parts: expected {}, have contiguous {}",
                    req.total_parts,
                    s.next_contiguous_part()
                )));
            }
            s.state = SessionState::Committing;
            (
                s.upload_id.clone(),
                s.filename.clone(),
                s.mime.clone(),
                s.label_skill.clone(),
                s.total_size_bytes,
            )
        };

        let revert_active = |this: &Self, uid: &str| {
            if let Ok(mut g) = this.sessions.lock()
                && let Some(s) = g.by_id.get_mut(uid)
            {
                s.state = SessionState::Active;
                s.last_activity = Instant::now();
            }
        };

        let (total_bytes, actual_sha) =
            match self.store.verify_staged_stream(&upload_id, req.total_parts) {
                Ok(res) => res,
                Err(e) => {
                    revert_active(self, &upload_id);
                    return Err(e);
                }
            };
        if total_bytes != total_size_bytes || !ct_equals_str(&actual_sha, &req.content_sha256) {
            self.abort_session_force(&upload_id, &req.workspace, &req.event_id);
            return Err(AdapterError::InvalidRequest(
                "assembled upload size or SHA-256 mismatch".to_owned(),
            ));
        }

        let revision = match self.store.next_revision(&req.workspace) {
            Ok(r) => r,
            Err(e) => {
                revert_active(self, &upload_id);
                return Err(e);
            }
        };
        let receipt = match sign_owner_receipt(
            self.signer.as_ref(),
            &req.event_id,
            &req.workspace,
            &self.owner_node,
            revision,
            &actual_sha,
            now_unix,
        ) {
            Ok(r) => r,
            Err(e) => {
                revert_active(self, &upload_id);
                return Err(e);
            }
        };
        let saved = match self.store.commit_staged_atomic(
            &req.workspace,
            &req.event_id,
            &upload_id,
            &filename,
            &mime,
            label_skill.as_deref(),
            req.total_parts,
            &actual_sha,
            &receipt,
        ) {
            Ok(r) => r,
            Err(e) => {
                revert_active(self, &upload_id);
                return Err(e);
            }
        };

        // Durable commit succeeded — NOW remove the session!
        if let Ok(mut g) = self.sessions.lock() {
            g.by_event.remove(&(req.workspace, req.event_id));
            g.by_id.remove(&upload_id);
        }
        Ok(IngestCommitResult {
            already_committed: saved != receipt,
            receipt: saved,
        })
    }

    fn abort_session_force(&self, upload_id: &str, workspace: &str, event_id: &str) {
        if let Ok(mut g) = self.sessions.lock() {
            g.by_event
                .remove(&(workspace.to_owned(), event_id.to_owned()));
            g.by_id.remove(upload_id);
        }
        let _ = self.store.discard_staged(upload_id);
    }
}
