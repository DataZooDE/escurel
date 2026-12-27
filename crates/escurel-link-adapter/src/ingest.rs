use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File, OpenOptions};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use datazoo_link_core::{CoreSigner, ct_equals_str, is_valid_workspace_id, rand_hex, sha256_hex};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use tokio::sync::Semaphore;

use crate::errors::{AdapterError, Result};
use crate::receipt::{OwnerReceipt, sign_owner_receipt};

pub const INGEST_CHUNK_SIZE_BYTES: usize = 2 << 20;
pub const MAX_IN_FLIGHT_CHUNKS: usize = 2;
/// Hard ceiling on in-flight RAM held by `ChunkedIngestService` (<= 2 in-flight 2 MiB chunks).
pub const MAX_UPLOAD_RAM_BYTES: usize = 16 << 20;
/// Maximum logical upload size when backed by streaming `IngestStore` (256 MiB).
pub const MAX_TOTAL_UPLOAD_BYTES: u64 = 256 << 20;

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

/// Streaming ingest persistence backend.
/// Parts are staged directly into the store so `ChunkedIngestService` holds ONLY the `<= 2`
/// in-flight `<= 2 MiB` chunk buffers in RAM (never doubling or holding full 15–50 MiB uploads!).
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
    fn next_revision(&self, workspace: &str) -> Result<u64>;
}

#[derive(Debug, Default)]
struct MemoryIngestState {
    revisions: HashMap<String, u64>,
    committed: HashMap<(String, String), (String, OwnerReceipt)>,
    staged: HashMap<String, BTreeMap<u32, (String, Vec<u8>)>>,
}

#[derive(Debug, Default)]
pub struct InMemoryIngestStore {
    inner: Mutex<MemoryIngestState>,
}

impl InMemoryIngestStore {
    pub fn new() -> Self {
        Self::default()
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
            .map(|(_, r)| r.clone()))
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
        let parts = g.staged.entry(upload_id.to_owned()).or_default();
        if let Some((existing_sha, _)) = parts.get(&part_index) {
            return if ct_equals_str(existing_sha, sha256) {
                Ok(())
            } else {
                Err(AdapterError::PartConflict(format!(
                    "part {part_index} already exists with different SHA-256"
                )))
            };
        }
        parts.insert(part_index, (sha256.to_owned(), bytes.to_vec()));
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
        g.staged.remove(upload_id);
        Ok(())
    }

    fn commit_staged_atomic(
        &self,
        workspace: &str,
        event_id: &str,
        upload_id: &str,
        _filename: &str,
        _mime: &str,
        _label_skill: Option<&str>,
        _total_parts: u32,
        content_sha256: &str,
        receipt: &OwnerReceipt,
    ) -> Result<OwnerReceipt> {
        let mut g = self
            .inner
            .lock()
            .map_err(|_| AdapterError::StorageError("ingest store poisoned".to_owned()))?;
        let key = (workspace.to_owned(), event_id.to_owned());
        g.staged.remove(upload_id);
        if let Some((existing_sha, existing_receipt)) = g.committed.get(&key) {
            return if ct_equals_str(existing_sha, content_sha256) {
                Ok(existing_receipt.clone())
            } else {
                Err(AdapterError::EventIdConflict(
                    "event_id already committed with different content_sha256".to_owned(),
                ))
            };
        }
        g.committed
            .insert(key, (content_sha256.to_owned(), receipt.clone()));
        Ok(receipt.clone())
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

/// Disk-backed streaming `IngestStore` keeping staged chunks out of heap RAM (`0700` dir / `0600` files).
#[derive(Debug)]
pub struct FileIngestStore {
    root_dir: PathBuf,
    inner: Mutex<MemoryIngestState>,
}

impl FileIngestStore {
    pub fn new(root_dir: impl Into<PathBuf>) -> Result<Self> {
        let root_dir = root_dir.into();
        fs::create_dir_all(&root_dir)
            .map_err(|e| AdapterError::StorageError(format!("create staging dir failed: {e}")))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&root_dir, fs::Permissions::from_mode(0o700)).map_err(|e| {
                AdapterError::StorageError(format!("chmod staging dir failed: {e}"))
            })?;
        }
        Ok(Self {
            root_dir,
            inner: Mutex::new(MemoryIngestState::default()),
        })
    }

    fn upload_dir(&self, upload_id: &str) -> Result<PathBuf> {
        if upload_id.is_empty()
            || !upload_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err(AdapterError::InvalidRequest("invalid upload_id".to_owned()));
        }
        Ok(self.root_dir.join(upload_id))
    }

    fn part_path(dir: &Path, part_index: u32) -> PathBuf {
        dir.join(format!("part-{part_index:08}.bin"))
    }
}

impl IngestStore for FileIngestStore {
    fn get_committed(&self, workspace: &str, event_id: &str) -> Result<Option<OwnerReceipt>> {
        let g = self
            .inner
            .lock()
            .map_err(|_| AdapterError::StorageError("ingest store poisoned".to_owned()))?;
        Ok(g.committed
            .get(&(workspace.to_owned(), event_id.to_owned()))
            .map(|(_, r)| r.clone()))
    }

    fn stage_part(
        &self,
        upload_id: &str,
        part_index: u32,
        sha256: &str,
        bytes: &[u8],
    ) -> Result<()> {
        let dir = self.upload_dir(upload_id)?;
        fs::create_dir_all(&dir)
            .map_err(|e| AdapterError::StorageError(format!("create upload dir: {e}")))?;
        let target = Self::part_path(&dir, part_index);
        if target.exists() {
            let mut f = File::open(&target)
                .map_err(|e| AdapterError::StorageError(format!("open staged part: {e}")))?;
            let mut buf = Vec::new();
            f.read_to_end(&mut buf)
                .map_err(|e| AdapterError::StorageError(format!("read staged part: {e}")))?;
            let existing_sha = sha256_hex(&buf);
            return if ct_equals_str(&existing_sha, sha256) {
                Ok(())
            } else {
                Err(AdapterError::PartConflict(format!(
                    "part {part_index} already exists with different SHA-256"
                )))
            };
        }
        let tmp = dir.join(format!(".part-{part_index:08}.tmp.{}", rand_hex(6)));
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts
            .open(&tmp)
            .map_err(|e| AdapterError::StorageError(format!("create temp part: {e}")))?;
        if let Err(e) = file.write_all(bytes).and_then(|()| file.sync_all()) {
            let _ = fs::remove_file(&tmp);
            return Err(AdapterError::StorageError(format!(
                "write part failed: {e}"
            )));
        }
        drop(file);
        if let Err(e) = fs::rename(&tmp, &target) {
            let _ = fs::remove_file(&tmp);
            return Err(AdapterError::StorageError(format!(
                "rename part failed: {e}"
            )));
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
        let dir = self.upload_dir(upload_id)?;
        if dir.exists() {
            let _ = fs::remove_dir_all(&dir);
        }
        Ok(())
    }

    fn commit_staged_atomic(
        &self,
        workspace: &str,
        event_id: &str,
        upload_id: &str,
        _filename: &str,
        _mime: &str,
        _label_skill: Option<&str>,
        _total_parts: u32,
        content_sha256: &str,
        receipt: &OwnerReceipt,
    ) -> Result<OwnerReceipt> {
        let dir = self.upload_dir(upload_id)?;
        let mut g = self
            .inner
            .lock()
            .map_err(|_| AdapterError::StorageError("ingest store poisoned".to_owned()))?;
        let key = (workspace.to_owned(), event_id.to_owned());
        if let Some((existing_sha, existing_receipt)) = g.committed.get(&key) {
            if dir.exists() {
                let _ = fs::remove_dir_all(&dir);
            }
            return if ct_equals_str(existing_sha, content_sha256) {
                Ok(existing_receipt.clone())
            } else {
                Err(AdapterError::EventIdConflict(
                    "event_id already committed with different content_sha256".to_owned(),
                ))
            };
        }
        if dir.exists() {
            let _ = fs::remove_dir_all(&dir);
        }
        g.committed
            .insert(key, (content_sha256.to_owned(), receipt.clone()));
        Ok(receipt.clone())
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
}

impl UploadSession {
    fn next_contiguous_part(&self) -> u32 {
        let mut next = 0u32;
        while self.part_hashes.contains_key(&next) {
            next += 1;
        }
        next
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
        }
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

    /// Discards an abandoned staging session and frees its backing store data cleanly.
    pub fn abort_session(&self, upload_id: &str) -> Result<bool> {
        let removed = {
            let mut g = self
                .sessions
                .lock()
                .map_err(|_| AdapterError::StorageError("ingest sessions poisoned".to_owned()))?;
            if let Some(sess) = g.by_id.remove(upload_id) {
                g.by_event.remove(&(sess.workspace, sess.event_id));
                true
            } else {
                false
            }
        };
        if removed {
            self.store.discard_staged(upload_id)?;
        }
        Ok(removed)
    }

    pub fn begin(&self, req: IngestBeginRequest) -> Result<IngestBeginResponse> {
        if !is_valid_workspace_id(&req.workspace)
            || req.event_id.is_empty()
            || req.filename.is_empty()
            || req.mime.is_empty()
            || req.content_sha256.len() != 64
        {
            return Err(AdapterError::InvalidRequest(
                "invalid ingest.begin request".to_owned(),
            ));
        }
        if req.total_size_bytes > MAX_TOTAL_UPLOAD_BYTES {
            return Err(AdapterError::PayloadTooLarge(
                "total upload size exceeds maximum allowed size".to_owned(),
            ));
        }

        if let Some(existing) = self.store.get_committed(&req.workspace, &req.event_id)? {
            return if ct_equals_str(&existing.content_sha256, &req.content_sha256) {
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
        }

        let mut g = self
            .sessions
            .lock()
            .map_err(|_| AdapterError::StorageError("ingest sessions poisoned".to_owned()))?;
        let key = (req.workspace.clone(), req.event_id.clone());
        if let Some(existing_id) = g.by_event.get(&key)
            && let Some(sess) = g.by_id.get(existing_id)
        {
            if !ct_equals_str(&sess.content_sha256, &req.content_sha256)
                || sess.total_size_bytes != req.total_size_bytes
            {
                return Err(AdapterError::EventIdConflict(
                    "in-progress event_id has conflicting metadata or SHA-256".to_owned(),
                ));
            }
            return Ok(IngestBeginResponse {
                upload_id: sess.upload_id.clone(),
                chunk_size_bytes: INGEST_CHUNK_SIZE_BYTES,
                next_part: sess.next_contiguous_part(),
                already_committed: false,
                receipt: None,
            });
        }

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
    }

    pub async fn put_part(&self, req: IngestPartRequest) -> Result<IngestPartResponse> {
        if req.bytes.len() > INGEST_CHUNK_SIZE_BYTES {
            return Err(AdapterError::PayloadTooLarge(
                "ingest part exceeds 2 MiB maximum".to_owned(),
            ));
        }
        if req.sha256.len() != 64 {
            return Err(AdapterError::InvalidRequest(
                "invalid part sha256".to_owned(),
            ));
        }
        let _permit = self
            .in_flight_sem
            .acquire()
            .await
            .map_err(|_| AdapterError::UpstreamError("ingest semaphore closed".to_owned()))?;
        let inflight = self.current_in_flight.fetch_add(1, Ordering::AcqRel) + 1;
        update_max(&self.max_in_flight_observed, inflight);
        let _inflight_guard = InFlightGuard(&self.current_in_flight);
        // RAII RAM guard tracks strictly the in-flight chunk buffer (ZERO `mem::forget`!).
        let _ram_guard = self.reserve_ram(req.bytes.len())?;

        let actual_sha = sha256_hex(&req.bytes);
        if !ct_equals_str(&actual_sha, &req.sha256) {
            return Err(AdapterError::InvalidRequest(
                "part SHA-256 mismatch".to_owned(),
            ));
        }

        // Validate session existence, part bounds, and duplicate/conflict before staging.
        {
            let g = self
                .sessions
                .lock()
                .map_err(|_| AdapterError::StorageError("ingest sessions poisoned".to_owned()))?;
            let sess = g.by_id.get(&req.upload_id).ok_or_else(|| {
                AdapterError::NotFound(format!("unknown upload_id {}", req.upload_id))
            })?;
            let max_parts = (sess.total_size_bytes as usize)
                .div_ceil(INGEST_CHUNK_SIZE_BYTES)
                .max(1) as u32;
            if req.part_index >= max_parts {
                return Err(AdapterError::InvalidRequest(format!(
                    "part_index {} out of bounds (expected < {max_parts})",
                    req.part_index
                )));
            }
            if let Some(existing_sha) = sess.part_hashes.get(&req.part_index) {
                return if ct_equals_str(existing_sha, &actual_sha) {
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
        let sess = g.by_id.get_mut(&req.upload_id).ok_or_else(|| {
            AdapterError::NotFound(format!("unknown upload_id {}", req.upload_id))
        })?;
        sess.part_hashes.insert(req.part_index, actual_sha);
        Ok(IngestPartResponse {
            upload_id: sess.upload_id.clone(),
            part_index: req.part_index,
            next_part: sess.next_contiguous_part(),
        })
    }

    pub fn commit(&self, req: IngestCommitRequest, now_unix: i64) -> Result<IngestCommitResult> {
        if !is_valid_workspace_id(&req.workspace)
            || req.event_id.is_empty()
            || req.content_sha256.len() != 64
        {
            return Err(AdapterError::InvalidRequest(
                "invalid ingest.commit request".to_owned(),
            ));
        }

        if let Some(existing) = self.store.get_committed(&req.workspace, &req.event_id)? {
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

        let sess = {
            let mut g = self
                .sessions
                .lock()
                .map_err(|_| AdapterError::StorageError("ingest sessions poisoned".to_owned()))?;
            let key = (req.workspace.clone(), req.event_id.clone());
            let upload_id = req
                .upload_id
                .clone()
                .or_else(|| g.by_event.get(&key).cloned())
                .ok_or_else(|| {
                    AdapterError::NotFound("no staged upload for event_id".to_owned())
                })?;
            let Some(s) = g.by_id.get(&upload_id) else {
                return Err(AdapterError::NotFound(format!(
                    "unknown upload_id {upload_id}"
                )));
            };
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
            if s.part_hashes.len() != req.total_parts as usize
                || s.next_contiguous_part() != req.total_parts
            {
                return Err(AdapterError::InvalidRequest(format!(
                    "missing parts: expected {}, have contiguous {}",
                    req.total_parts,
                    s.next_contiguous_part()
                )));
            }
            g.by_event.remove(&key);
            g.by_id.remove(&upload_id).expect("verified present")
        };

        let (total_bytes, actual_sha) = match self
            .store
            .verify_staged_stream(&sess.upload_id, req.total_parts)
        {
            Ok(res) => res,
            Err(e) => {
                let _ = self.store.discard_staged(&sess.upload_id);
                return Err(e);
            }
        };
        if total_bytes != sess.total_size_bytes || !ct_equals_str(&actual_sha, &req.content_sha256)
        {
            let _ = self.store.discard_staged(&sess.upload_id);
            return Err(AdapterError::InvalidRequest(
                "assembled upload size or SHA-256 mismatch".to_owned(),
            ));
        }

        let revision = self.store.next_revision(&req.workspace)?;
        let receipt = sign_owner_receipt(
            self.signer.as_ref(),
            &req.event_id,
            &req.workspace,
            &self.owner_node,
            revision,
            &actual_sha,
            now_unix,
        )?;
        let saved = self.store.commit_staged_atomic(
            &req.workspace,
            &req.event_id,
            &sess.upload_id,
            &sess.filename,
            &sess.mime,
            sess.label_skill.as_deref(),
            req.total_parts,
            &actual_sha,
            &receipt,
        )?;
        Ok(IngestCommitResult {
            already_committed: saved != receipt,
            receipt: saved,
        })
    }
}
