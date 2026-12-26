//! Durable on-disk offline capture outbox (Android-safe, `#![forbid(unsafe_code)]`).
//!
//! Stores queued captures in `<data_dir>/outbox/queue.json` (atomic temp-file rename,
//! mode `0600` on Unix) and stages blob copies at `<data_dir>/outbox/blobs/<event_id>.bin`
//! so ephemeral share URIs (such as Android `content://`) never lose captured files.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Default maximum staged blob size (50 MiB).
pub const DEFAULT_MAX_BLOB_BYTES: usize = 50 * 1024 * 1024;
const MAX_EVENT_ID_LEN: usize = 128;

/// Kind of queued capture item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutboxKind {
    Text,
    Blob,
}

/// Persisted capture record stored in `<data_dir>/outbox/queue.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutboxItem {
    pub event_id: String,
    #[serde(default)]
    pub workspace: Option<String>,
    #[serde(default)]
    pub target_id: Option<String>,
    pub kind: OutboxKind,
    #[serde(default)]
    pub mime: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub filename: Option<String>,
    #[serde(default)]
    pub blob_path: Option<String>,
    #[serde(default)]
    pub label_skill: Option<String>,
    #[serde(default)]
    pub conversation: Option<String>,
    pub created_at_ms: u64,
    #[serde(default)]
    pub attempts: u32,
    #[serde(default)]
    pub last_error: Option<String>,
}

/// Input parameters for enqueueing a text capture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextCapture {
    pub event_id: Option<String>,
    pub workspace: Option<String>,
    pub target_id: Option<String>,
    pub title: Option<String>,
    pub body: String,
    pub mime: Option<String>,
    pub label_skill: Option<String>,
    pub conversation: Option<String>,
}

/// Input parameters for enqueueing a binary blob capture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlobCapture {
    pub event_id: Option<String>,
    pub workspace: Option<String>,
    pub target_id: Option<String>,
    pub filename: String,
    pub mime: String,
    pub bytes: Vec<u8>,
    pub title: Option<String>,
    pub label_skill: Option<String>,
    pub conversation: Option<String>,
}

/// Failure details for a single item during [`OutboxStore::flush`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlushItemError {
    pub event_id: String,
    pub error: String,
}

/// Summary returned by [`OutboxStore::flush`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlushReport {
    pub attempted: usize,
    pub sent: usize,
    pub failed: usize,
    pub remaining: usize,
    pub errors: Vec<FlushItemError>,
}

/// Transport adapter used by [`OutboxStore::flush`] to deliver queued captures.
pub trait CaptureSender {
    fn send_text(&self, item: &OutboxItem) -> Result<Value, String>;
    fn send_blob(&self, item: &OutboxItem, bytes: Vec<u8>) -> Result<Value, String>;
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn generate_event_id() -> String {
    let hex = uuid::Uuid::new_v4().simple().to_string();
    format!("evt-{}-{}", now_ms(), &hex[..16])
}

/// Validate a capture `event_id` so it is safe for filesystem blob naming.
pub fn validate_event_id(event_id: &str) -> Result<(), String> {
    if event_id.is_empty() {
        return Err("event_id must not be empty".to_owned());
    }
    if event_id.len() > MAX_EVENT_ID_LEN {
        return Err(format!("event_id exceeds {MAX_EVENT_ID_LEN} characters"));
    }
    if event_id.starts_with('.') || event_id.contains("..") {
        return Err(format!("invalid event_id: {event_id:?}"));
    }
    if !event_id
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
    {
        return Err(format!("invalid event_id: {event_id:?}"));
    }
    Ok(())
}

fn resolve_event_id(raw: Option<String>) -> Result<String, String> {
    match raw.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()) {
        Some(id) => {
            validate_event_id(&id)?;
            Ok(id)
        }
        None => Ok(generate_event_id()),
    }
}

fn ensure_dir_private(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("failed to create directory {}: {e}", dir.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

pub(crate) fn write_atomic_0600(target: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = target
        .parent()
        .ok_or_else(|| format!("target path has no parent directory: {}", target.display()))?;
    ensure_dir_private(parent)?;

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let tmp_name = format!(
        ".{}.{}.{nanos}.tmp",
        target
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file"),
        std::process::id()
    );
    let tmp_path = parent.join(tmp_name);

    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        opts.mode(0o600);
    }

    let write_res = (|| -> Result<(), String> {
        let mut file = opts
            .open(&tmp_path)
            .map_err(|e| format!("failed to create temp file {}: {e}", tmp_path.display()))?;
        file.write_all(bytes)
            .map_err(|e| format!("failed to write temp file {}: {e}", tmp_path.display()))?;
        file.sync_all()
            .map_err(|e| format!("failed to sync temp file {}: {e}", tmp_path.display()))?;
        drop(file);
        std::fs::rename(&tmp_path, target)
            .map_err(|e| format!("failed to rename {} into place: {e}", target.display()))?;
        Ok(())
    })();

    if write_res.is_err() {
        let _ = std::fs::remove_file(&tmp_path);
    }
    write_res
}

/// Durable disk-backed capture queue rooted at `<data_dir>/outbox/`.
#[derive(Debug)]
pub struct OutboxStore {
    data_dir: PathBuf,
    max_blob_bytes: usize,
    lock: Mutex<()>,
}

impl OutboxStore {
    pub fn new(data_dir: PathBuf) -> Result<Self, String> {
        Self::with_max_blob_bytes(data_dir, DEFAULT_MAX_BLOB_BYTES)
    }

    pub fn with_max_blob_bytes(data_dir: PathBuf, max_blob_bytes: usize) -> Result<Self, String> {
        if max_blob_bytes == 0 {
            return Err("max_blob_bytes must be greater than zero".to_owned());
        }
        Ok(Self {
            data_dir,
            max_blob_bytes,
            lock: Mutex::new(()),
        })
    }

    #[must_use]
    pub fn outbox_dir(&self) -> PathBuf {
        self.data_dir.join("outbox")
    }

    #[must_use]
    pub fn queue_path(&self) -> PathBuf {
        self.outbox_dir().join("queue.json")
    }

    #[must_use]
    pub fn blobs_dir(&self) -> PathBuf {
        self.outbox_dir().join("blobs")
    }

    fn blob_path_for(&self, event_id: &str) -> Result<PathBuf, String> {
        validate_event_id(event_id)?;
        Ok(self.blobs_dir().join(format!("{event_id}.bin")))
    }

    fn load_unlocked(&self) -> Result<Vec<OutboxItem>, String> {
        let path = self.queue_path();
        if !path.exists() {
            return Ok(Vec::new());
        }
        let raw = std::fs::read_to_string(&path)
            .map_err(|e| format!("failed to read outbox queue: {e}"))?;
        if raw.trim().is_empty() {
            return Ok(Vec::new());
        }
        match serde_json::from_str::<Vec<OutboxItem>>(&raw) {
            Ok(items) => Ok(items),
            Err(_) => {
                let backup = self
                    .outbox_dir()
                    .join(format!("queue.json.corrupt.{}", now_ms()));
                let _ = std::fs::rename(&path, backup);
                Ok(Vec::new())
            }
        }
    }

    fn save_unlocked(&self, items: &[OutboxItem]) -> Result<(), String> {
        let json = serde_json::to_vec_pretty(items)
            .map_err(|e| format!("failed to serialize outbox queue: {e}"))?;
        write_atomic_0600(&self.queue_path(), &json)
    }

    fn remove_blob_best_effort(&self, event_id: &str) {
        if let Ok(path) = self.blob_path_for(event_id) {
            let _ = std::fs::remove_file(path);
        }
    }

    fn read_staged_blob(&self, item: &OutboxItem) -> Result<Vec<u8>, String> {
        let expected = self.blob_path_for(&item.event_id)?;
        let candidate = item
            .blob_path
            .as_deref()
            .map(PathBuf::from)
            .unwrap_or_else(|| expected.clone());
        let canon_dir = std::fs::canonicalize(self.blobs_dir())
            .map_err(|e| format!("outbox blobs directory unavailable: {e}"))?;
        let canon_file = std::fs::canonicalize(&candidate)
            .map_err(|e| format!("staged blob missing for {}: {e}", item.event_id))?;
        if !canon_file.starts_with(&canon_dir) {
            return Err(format!(
                "staged blob path escapes outbox directory for {}",
                item.event_id
            ));
        }
        std::fs::read(&canon_file)
            .map_err(|e| format!("failed to read staged blob for {}: {e}", item.event_id))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, ()> {
        self.lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn enqueue_text(&self, input: TextCapture) -> Result<OutboxItem, String> {
        let event_id = resolve_event_id(input.event_id)?;
        let _guard = self.lock();
        let mut items = self.load_unlocked()?;
        if let Some(existing) = items.iter().find(|item| item.event_id == event_id) {
            return Ok(existing.clone());
        }

        let item = OutboxItem {
            event_id,
            workspace: input.workspace,
            target_id: input.target_id,
            kind: OutboxKind::Text,
            mime: input.mime,
            title: input.title,
            body: Some(input.body),
            filename: None,
            blob_path: None,
            label_skill: input.label_skill,
            conversation: input.conversation,
            created_at_ms: now_ms(),
            attempts: 0,
            last_error: None,
        };
        items.push(item.clone());
        self.save_unlocked(&items)?;
        Ok(item)
    }

    pub fn enqueue_blob_bytes(&self, input: BlobCapture) -> Result<OutboxItem, String> {
        let event_id = resolve_event_id(input.event_id)?;
        if input.bytes.len() > self.max_blob_bytes {
            return Err(format!(
                "blob size ({} bytes) exceeds limit ({} bytes)",
                input.bytes.len(),
                self.max_blob_bytes
            ));
        }

        let _guard = self.lock();
        let mut items = self.load_unlocked()?;
        if let Some(existing) = items.iter().find(|item| item.event_id == event_id) {
            return Ok(existing.clone());
        }

        let blob_path = self.blob_path_for(&event_id)?;
        write_atomic_0600(&blob_path, &input.bytes)?;

        let item = OutboxItem {
            event_id: event_id.clone(),
            workspace: input.workspace,
            target_id: input.target_id,
            kind: OutboxKind::Blob,
            mime: Some(input.mime),
            title: input.title,
            body: None,
            filename: Some(input.filename),
            blob_path: Some(blob_path.to_string_lossy().into_owned()),
            label_skill: input.label_skill,
            conversation: input.conversation,
            created_at_ms: now_ms(),
            attempts: 0,
            last_error: None,
        };
        items.push(item.clone());
        if let Err(e) = self.save_unlocked(&items) {
            self.remove_blob_best_effort(&event_id);
            return Err(e);
        }
        Ok(item)
    }

    pub fn list(&self) -> Result<Vec<OutboxItem>, String> {
        let _guard = self.lock();
        self.load_unlocked()
    }

    pub fn remove(&self, event_id: &str) -> Result<bool, String> {
        validate_event_id(event_id)?;
        let _guard = self.lock();
        let mut items = self.load_unlocked()?;
        let before = items.len();
        items.retain(|item| item.event_id != event_id);
        let removed = items.len() < before;
        if removed {
            self.save_unlocked(&items)?;
            self.remove_blob_best_effort(event_id);
        }
        Ok(removed)
    }

    pub fn flush<S: CaptureSender>(&self, sender: &S) -> FlushReport {
        let mut report = FlushReport::default();
        let snapshot = {
            let _guard = self.lock();
            self.load_unlocked().unwrap_or_default()
        };

        for item in snapshot {
            report.attempted += 1;
            let result = match item.kind {
                OutboxKind::Text => sender.send_text(&item),
                OutboxKind::Blob => self
                    .read_staged_blob(&item)
                    .and_then(|bytes| sender.send_blob(&item, bytes)),
            };

            let _guard = self.lock();
            let mut items = match self.load_unlocked() {
                Ok(list) => list,
                Err(e) => {
                    report.failed += 1;
                    report.errors.push(FlushItemError {
                        event_id: item.event_id,
                        error: e,
                    });
                    continue;
                }
            };

            match result {
                Ok(_) => {
                    items.retain(|existing| existing.event_id != item.event_id);
                    if self.save_unlocked(&items).is_ok() {
                        self.remove_blob_best_effort(&item.event_id);
                        report.sent += 1;
                    } else {
                        report.failed += 1;
                        report.errors.push(FlushItemError {
                            event_id: item.event_id,
                            error: "failed to persist updated outbox queue".to_owned(),
                        });
                    }
                }
                Err(err) => {
                    if let Some(existing) = items
                        .iter_mut()
                        .find(|existing| existing.event_id == item.event_id)
                    {
                        existing.attempts = existing.attempts.saturating_add(1);
                        existing.last_error = Some(err.clone());
                        let _ = self.save_unlocked(&items);
                    }
                    report.failed += 1;
                    report.errors.push(FlushItemError {
                        event_id: item.event_id,
                        error: err,
                    });
                }
            }
        }

        report.remaining = {
            let _guard = self.lock();
            self.load_unlocked().map_or(0, |items| items.len())
        };
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::RefCell;
    use std::collections::HashSet;
    use tempfile::tempdir;

    struct FakeSender {
        fail_ids: HashSet<String>,
        sent_texts: RefCell<Vec<String>>,
        sent_blobs: RefCell<Vec<(String, Vec<u8>)>>,
    }

    impl FakeSender {
        fn new(fail_ids: &[&str]) -> Self {
            Self {
                fail_ids: fail_ids.iter().map(|s| (*s).to_owned()).collect(),
                sent_texts: RefCell::new(Vec::new()),
                sent_blobs: RefCell::new(Vec::new()),
            }
        }
    }

    impl CaptureSender for FakeSender {
        fn send_text(&self, item: &OutboxItem) -> Result<Value, String> {
            if self.fail_ids.contains(&item.event_id) {
                return Err(format!("offline for {}", item.event_id));
            }
            self.sent_texts.borrow_mut().push(item.event_id.clone());
            Ok(json!({ "ok": true }))
        }

        fn send_blob(&self, item: &OutboxItem, bytes: Vec<u8>) -> Result<Value, String> {
            if self.fail_ids.contains(&item.event_id) {
                return Err(format!("upload failed for {}", item.event_id));
            }
            self.sent_blobs
                .borrow_mut()
                .push((item.event_id.clone(), bytes));
            Ok(json!({ "ok": true }))
        }
    }

    #[test]
    fn persistence_across_reload_and_deduplication() {
        let dir = tempdir().unwrap();
        let store = OutboxStore::new(dir.path().to_path_buf()).unwrap();

        let first = store
            .enqueue_text(TextCapture {
                event_id: Some("evt-fixed-1".to_owned()),
                workspace: Some("personal".to_owned()),
                target_id: None,
                title: Some("Note".to_owned()),
                body: "hello offline".to_owned(),
                mime: Some("text/plain".to_owned()),
                label_skill: None,
                conversation: None,
            })
            .unwrap();
        let dup = store
            .enqueue_text(TextCapture {
                event_id: Some("evt-fixed-1".to_owned()),
                workspace: Some("other".to_owned()),
                target_id: None,
                title: Some("Ignored".to_owned()),
                body: "should not overwrite".to_owned(),
                mime: None,
                label_skill: None,
                conversation: None,
            })
            .unwrap();
        assert_eq!(first, dup);

        let generated = store
            .enqueue_blob_bytes(BlobCapture {
                event_id: None,
                workspace: None,
                target_id: None,
                filename: "scan.pdf".to_owned(),
                mime: "application/pdf".to_owned(),
                bytes: b"%PDF-1.7-test".to_vec(),
                title: Some("Scan".to_owned()),
                label_skill: Some("docs".to_owned()),
                conversation: None,
            })
            .unwrap();
        assert!(!generated.event_id.is_empty());

        let reloaded = OutboxStore::new(dir.path().to_path_buf()).unwrap();
        let items = reloaded.list().unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].body.as_deref(), Some("hello offline"));
        let blob_path = PathBuf::from(items[1].blob_path.as_ref().unwrap());
        assert!(blob_path.exists());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(reloaded.queue_path())
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }
    }

    #[test]
    fn flush_removes_succeeded_blobs_retains_failed_and_continues() {
        let dir = tempdir().unwrap();
        let store = OutboxStore::new(dir.path().to_path_buf()).unwrap();

        let ok_blob = store
            .enqueue_blob_bytes(BlobCapture {
                event_id: Some("evt-ok-blob".to_owned()),
                workspace: None,
                target_id: None,
                filename: "a.bin".to_owned(),
                mime: "application/octet-stream".to_owned(),
                bytes: vec![1, 2, 3, 4],
                title: None,
                label_skill: None,
                conversation: None,
            })
            .unwrap();
        let fail_blob = store
            .enqueue_blob_bytes(BlobCapture {
                event_id: Some("evt-fail-blob".to_owned()),
                workspace: None,
                target_id: None,
                filename: "b.bin".to_owned(),
                mime: "application/octet-stream".to_owned(),
                bytes: vec![5, 6, 7, 8],
                title: None,
                label_skill: None,
                conversation: None,
            })
            .unwrap();
        store
            .enqueue_text(TextCapture {
                event_id: Some("evt-ok-text".to_owned()),
                workspace: None,
                target_id: None,
                title: None,
                body: "after failure".to_owned(),
                mime: None,
                label_skill: None,
                conversation: None,
            })
            .unwrap();

        let sender = FakeSender::new(&["evt-fail-blob"]);
        let report = store.flush(&sender);

        assert_eq!(report.attempted, 3);
        assert_eq!(report.sent, 2);
        assert_eq!(report.failed, 1);
        assert_eq!(report.remaining, 1);
        assert_eq!(report.errors[0].event_id, "evt-fail-blob");

        assert!(!Path::new(ok_blob.blob_path.as_ref().unwrap()).exists());
        assert!(Path::new(fail_blob.blob_path.as_ref().unwrap()).exists());
        assert_eq!(
            sender.sent_blobs.borrow().as_slice(),
            &[("evt-ok-blob".to_owned(), vec![1, 2, 3, 4])]
        );
        assert_eq!(
            sender.sent_texts.borrow().as_slice(),
            &["evt-ok-text".to_owned()]
        );

        let remaining = store.list().unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].event_id, "evt-fail-blob");
        assert_eq!(remaining[0].attempts, 1);
        assert_eq!(
            remaining[0].last_error.as_deref(),
            Some("upload failed for evt-fail-blob")
        );

        assert!(store.remove("evt-fail-blob").unwrap());
        assert!(!Path::new(fail_blob.blob_path.as_ref().unwrap()).exists());
        assert!(store.list().unwrap().is_empty());
    }

    #[test]
    fn empty_and_corrupt_queue_recovery() {
        let dir = tempdir().unwrap();
        let store = OutboxStore::new(dir.path().to_path_buf()).unwrap();
        assert!(store.list().unwrap().is_empty());

        std::fs::create_dir_all(store.outbox_dir()).unwrap();
        std::fs::write(store.queue_path(), "   \n").unwrap();
        assert!(store.list().unwrap().is_empty());

        std::fs::write(store.queue_path(), "{not-valid-json").unwrap();
        assert!(store.list().unwrap().is_empty());

        store
            .enqueue_text(TextCapture {
                event_id: Some("evt-after-corrupt".to_owned()),
                workspace: None,
                target_id: None,
                title: None,
                body: "recovered".to_owned(),
                mime: None,
                label_skill: None,
                conversation: None,
            })
            .unwrap();
        assert_eq!(store.list().unwrap().len(), 1);
    }

    #[test]
    fn rejects_traversal_event_ids_and_oversized_blobs() {
        let dir = tempdir().unwrap();
        let store = OutboxStore::with_max_blob_bytes(dir.path().to_path_buf(), 4).unwrap();

        for bad in ["", "../escape", "a/b", "a\\b", "..", ".hidden", "bad\nid"] {
            assert!(
                validate_event_id(bad).is_err(),
                "expected rejection for {bad:?}"
            );
            assert!(store.remove(bad).is_err());
        }

        let err = store
            .enqueue_blob_bytes(BlobCapture {
                event_id: Some("evt-big".to_owned()),
                workspace: None,
                target_id: None,
                filename: "big.bin".to_owned(),
                mime: "application/octet-stream".to_owned(),
                bytes: vec![0u8; 5],
                title: None,
                label_skill: None,
                conversation: None,
            })
            .expect_err("oversized blob must fail");
        assert!(err.contains("limit") || err.contains("size"));
    }
}
