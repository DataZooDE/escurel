//! Durable on-disk offline capture outbox (Android-safe, `#![forbid(unsafe_code)]`).
//!
//! Stores queued captures in `<data_dir>/outbox/queue.json` (atomic temp-file rename,
//! mode `0600` on Unix) and stages blob copies at `<data_dir>/outbox/blobs/<event_id>.bin`
//! so ephemeral share URIs (such as Android `content://`) never lose captured files.

use std::collections::HashMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::device_keys::{SignedCaptureReceipt, sha256_hex, verify_capture_receipt};

/// Default maximum staged blob size (11 MiB, leaving base64 + JSON headroom under server's 16 MiB cap).
pub const DEFAULT_MAX_BLOB_BYTES: usize = 11 * 1024 * 1024;
/// Default aggregate queue byte quota (512 MiB).
pub const DEFAULT_MAX_QUEUE_BYTES: u64 = 512 * 1024 * 1024;
/// Default aggregate queue item quota.
pub const DEFAULT_MAX_QUEUE_ITEMS: usize = 500;
const MAX_EVENT_ID_LEN: usize = 128;
const STREAM_CHUNK_BYTES: usize = 64 * 1024;
const RENAME_SHARING_MAX_RETRIES: usize = 8;
const RENAME_SHARING_BASE_DELAY: Duration = Duration::from_millis(10);
const RENAME_SHARING_MAX_DELAY: Duration = Duration::from_millis(100);

fn format_size_short_mb(bytes: u64) -> String {
    const MIB: f64 = 1024.0 * 1024.0;
    const KIB: f64 = 1024.0;
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", (bytes as f64) / MIB)
    } else if bytes >= 1024 {
        format!("{:.1} KB", (bytes as f64) / KIB)
    } else {
        format!("{bytes} B")
    }
}

fn format_max_limit_short(max_bytes: u64) -> String {
    const MIB_U64: u64 = 1024 * 1024;
    if max_bytes >= MIB_U64 && max_bytes.is_multiple_of(MIB_U64) {
        format!("{} MB", max_bytes / MIB_U64)
    } else {
        format_size_short_mb(max_bytes)
    }
}

/// Format a plain-English file-size rejection message using MB/KB labels (never raw byte limits).
#[must_use]
pub fn format_file_too_large_error(actual_bytes: Option<u64>, max_bytes: u64) -> String {
    let max_label = format_max_limit_short(max_bytes);
    match actual_bytes {
        Some(actual) if actual > max_bytes => format!(
            "File is too large ({}). Maximum size is {max_label}.",
            format_size_short_mb(actual)
        ),
        _ => format!("File is too large. Maximum size is {max_label}."),
    }
}

fn is_transient_fs_sharing_error(err: &std::io::Error) -> bool {
    err.kind() == std::io::ErrorKind::PermissionDenied
        || matches!(err.raw_os_error(), Some(5 | 32 | 33))
}

fn retry_transient_fs_op<F>(
    max_retries: usize,
    base_delay: Duration,
    mut op: F,
) -> std::io::Result<()>
where
    F: FnMut() -> std::io::Result<()>,
{
    let mut attempt = 0usize;
    let mut delay = base_delay;
    loop {
        match op() {
            Ok(()) => return Ok(()),
            Err(err) if is_transient_fs_sharing_error(&err) && attempt < max_retries => {
                attempt += 1;
                if !delay.is_zero() {
                    std::thread::sleep(delay);
                    delay = delay.saturating_mul(2).min(RENAME_SHARING_MAX_DELAY);
                }
            }
            Err(err) => return Err(err),
        }
    }
}

fn atomic_replace_with_retry(src: &Path, dst: &Path) -> Result<(), String> {
    retry_transient_fs_op(
        RENAME_SHARING_MAX_RETRIES,
        RENAME_SHARING_BASE_DELAY,
        || escurel_local::atomic_replace_file(src, dst),
    )
    .map_err(|e| format!("failed to rename {} into place: {e}", dst.display()))
}

/// Configurable per-blob and aggregate outbox limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutboxConfig {
    pub max_blob_bytes: usize,
    pub max_queue_bytes: u64,
    pub max_queue_items: usize,
}

impl Default for OutboxConfig {
    fn default() -> Self {
        Self {
            max_blob_bytes: DEFAULT_MAX_BLOB_BYTES,
            max_queue_bytes: DEFAULT_MAX_QUEUE_BYTES,
            max_queue_items: DEFAULT_MAX_QUEUE_ITEMS,
        }
    }
}

/// Snapshot of aggregate queue storage consumption.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutboxQuotaStatus {
    pub item_count: usize,
    pub total_bytes: u64,
    pub max_items: usize,
    pub max_bytes: u64,
}

/// Plain-English user-facing capture delivery state (hiding crypto/chunk internals).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryState {
    #[default]
    SavedLocal,
    InTransit,
    DeliveredOwner,
    NeedsAttention,
}

impl DeliveryState {
    #[must_use]
    pub const fn plain_label(self) -> &'static str {
        match self {
            Self::SavedLocal => "Saved on this phone",
            Self::InTransit => "On its way",
            Self::DeliveredOwner => "On your laptop ✓",
            Self::NeedsAttention => "Needs attention",
        }
    }
}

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
    #[serde(default)]
    pub delivery_state: DeliveryState,
    /// Separate search-index lag indicator (never conflated with durable delivery).
    #[serde(default)]
    pub index_state: Option<String>,
    /// Single plain-language remediation action label when `delivery_state == NeedsAttention`.
    #[serde(default)]
    pub action_label: Option<String>,
    /// Cached blob size in bytes so quota checks never stat/read every blob.
    #[serde(default)]
    pub blob_size_bytes: u64,
    /// Streaming SHA-256 hex digest computed at enqueue time.
    #[serde(default)]
    pub content_sha256: Option<String>,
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

/// Delivered item record recorded after signed owner receipt verification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeliveredSummary {
    pub event_id: String,
    pub state: DeliveryState,
    pub revision: Option<u64>,
    pub index_state: Option<String>,
}

/// Summary returned by [`OutboxStore::flush`] / [`OutboxStore::flush_with_receipts`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlushReport {
    pub attempted: usize,
    pub sent: usize,
    pub failed: usize,
    pub remaining: usize,
    pub errors: Vec<FlushItemError>,
    #[serde(default)]
    pub delivered: Vec<DeliveredSummary>,
}

/// Pinned owner identity and expected workspace for verifying a signed capture receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedTarget {
    pub owner_node: String,
    pub signing_pubkey_b64: String,
    pub expected_workspace: String,
}

/// Verification policy for a single outbox item's target.
/// Returning `Err` fails closed so paired profiles can NEVER silently skip receipt pinning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PinPolicy {
    Pinned(PinnedTarget),
    /// Explicitly unpinned local loopback daemon.
    UnpinnedLocal,
    /// Authenticated OAuth Cloud Gateway online capture when the desktop has not yet
    /// advertised a drop-key descriptor (e.g. older Escurel Desktop binary).
    /// Offline drops are NEVER permitted under this policy; if an OwnerReceipt is returned
    /// its event_id, workspace, and content_sha256 bindings are still checked.
    UnpinnedOAuthOnline {
        expected_workspace: String,
    },
}

/// Outcome returned by [`ReceiptCaptureSender`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendOutcome {
    pub receipt: Option<SignedCaptureReceipt>,
    /// Optional gateway JCS-signed `OwnerReceipt` verified against the pinned enrollment key.
    pub gateway_owner_receipt: Option<Value>,
    pub index_state: Option<String>,
}

/// Transport adapter used by [`OutboxStore::flush`] to deliver queued captures.
pub trait CaptureSender {
    fn send_text(&self, item: &OutboxItem) -> Result<Value, String>;
    fn send_blob(&self, item: &OutboxItem, bytes: Vec<u8>) -> Result<Value, String>;
}

/// Streaming receipt-verified transport adapter used by [`OutboxStore::flush_with_receipts`].
pub trait ReceiptCaptureSender {
    fn send_text(&self, item: &OutboxItem) -> Result<SendOutcome, String>;
    fn send_blob(&self, item: &OutboxItem, blob_path: &Path) -> Result<SendOutcome, String>;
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

    let (mut file, tmp_path) = escurel_local::create_randomized_temp_file(target, true)
        .map_err(|e| format!("failed to create temp file for {}: {e}", target.display()))?;

    let write_res = (|| -> Result<(), String> {
        file.write_all(bytes)
            .map_err(|e| format!("failed to write temp file {}: {e}", tmp_path.display()))?;
        file.sync_all()
            .map_err(|e| format!("failed to sync temp file {}: {e}", tmp_path.display()))?;
        drop(file);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&tmp_path, std::fs::Permissions::from_mode(0o600))
                .map_err(|e| format!("failed to set mode 0600 on {}: {e}", tmp_path.display()))?;
        }
        atomic_replace_with_retry(&tmp_path, target)?;
        Ok(())
    })();

    if write_res.is_err() {
        let _ = std::fs::remove_file(&tmp_path);
    }
    write_res
}

fn write_streaming_0600<R: std::io::Read>(
    target: &Path,
    mut reader: R,
    max_bytes: u64,
) -> Result<(u64, String), String> {
    let parent = target
        .parent()
        .ok_or_else(|| format!("target path has no parent directory: {}", target.display()))?;
    ensure_dir_private(parent)?;

    let (mut file, tmp_path) = escurel_local::create_randomized_temp_file(target, true)
        .map_err(|e| format!("failed to create temp file for {}: {e}", target.display()))?;

    let write_res = (|| -> Result<(u64, String), String> {
        let mut hasher = ring::digest::Context::new(&ring::digest::SHA256);
        let mut buf = vec![0u8; STREAM_CHUNK_BYTES];
        let mut total: u64 = 0;
        loop {
            let n = reader
                .read(&mut buf)
                .map_err(|e| format!("failed to read capture stream: {e}"))?;
            if n == 0 {
                break;
            }
            total = total.saturating_add(n as u64);
            if total > max_bytes {
                return Err(format_file_too_large_error(None, max_bytes));
            }
            hasher.update(&buf[..n]);
            file.write_all(&buf[..n])
                .map_err(|e| format!("failed to write temp file {}: {e}", tmp_path.display()))?;
        }
        file.sync_all()
            .map_err(|e| format!("failed to sync temp file {}: {e}", tmp_path.display()))?;
        drop(file);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&tmp_path, std::fs::Permissions::from_mode(0o600))
                .map_err(|e| format!("failed to set mode 0600 on {}: {e}", tmp_path.display()))?;
        }
        atomic_replace_with_retry(&tmp_path, target)?;
        let digest = hasher
            .finish()
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        Ok((total, digest))
    })();

    if write_res.is_err() {
        let _ = std::fs::remove_file(&tmp_path);
    }
    write_res
}

fn is_in_transit_error(err: &str) -> bool {
    err.to_ascii_lowercase().starts_with("on_its_way:")
}

fn is_needs_attention_error(err: &str) -> Option<&'static str> {
    let lower = err.to_ascii_lowercase();
    if lower.starts_with("on_its_way:")
        || lower.contains("waiting for your computer")
        || lower.contains("missing signed owner receipt")
    {
        return None;
    }
    if lower.contains("offline drop rejected")
        || lower.contains("drop_nacked")
        || lower.contains("could not accept this capture")
    {
        Some("Review capture")
    } else if lower.contains("507") || lower.contains("mailbox_full") {
        Some("Open desktop")
    } else if lower.contains("security key changed")
        || lower.contains("security key is incomplete")
        || lower.contains("verify your computer's security key")
        || lower.contains("enrollment_gen_mismatch")
        || lower.contains("key mismatch")
        || lower.contains("owner receipt es256")
        || lower.contains("owner receipt owner_node mismatch")
        || lower.contains("receipt signature verification failed")
        || lower.contains("invalid desktop hpke")
        || lower.contains("failed to seal")
        || lower.contains("node_not_found")
    {
        Some("Sign in again")
    } else if lower.contains("401")
        || lower.contains("revoked")
        || lower.contains("expired")
        || lower.contains("sign in again")
        || lower.contains("unauthorized")
    {
        Some("Reconnect laptop")
    } else if lower.contains("413")
        || lower.contains("too large")
        || lower.contains("payload too large")
        || lower.contains("quota_exceeded")
    {
        Some("File too large")
    } else if lower.contains("403")
        || lower.contains("acl")
        || lower.contains("forbidden")
        || lower.contains("insufficient_scope")
        || (lower.contains("permission") && !lower.contains("permission denied"))
    {
        Some("Review permissions")
    } else if lower.contains("ambiguous_node") || lower.contains("multiple computers") {
        Some("Reconnect computer")
    } else {
        None
    }
}

/// Convert any raw or legacy outbox error string into concise, jargon-free plain English
/// suitable for user-facing banners on mobile and desktop.
#[must_use]
pub fn humanize_outbox_error(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "Waiting for your computer to reconnect".to_owned();
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("on_its_way:") {
        return "Waiting for your computer to come online".to_owned();
    }
    // Legacy stale errors already saved in queue.json from earlier builds.
    if lower.contains("export-drop-key")
        || lower.contains("hpke key descriptor")
        || lower.contains("pinned desktop key descriptor")
    {
        return "Waiting for your computer to reconnect".to_owned();
    }
    if lower.contains("missing signed owner receipt") {
        return "Waiting for confirmation from your computer".to_owned();
    }
    // Permanent / specific error classes MUST be checked before generic offline/network rules
    // because errors from `seal_and_upload_offline_drop_cached` contain the phrase "offline drop".
    if lower.contains("offline drop rejected")
        || lower.contains("drop_nacked")
        || lower.contains("could not accept this capture")
    {
        return "Your computer could not accept this capture. Try capturing it again.".to_owned();
    }
    if lower.contains("507") || lower.contains("mailbox_full") {
        return "Your computer's pending queue is full. Open Escurel Desktop to clear space."
            .to_owned();
    }
    if lower.contains("413")
        || lower.contains("too large")
        || lower.contains("payload too large")
        || lower.contains("exceeds limit")
        || lower.contains("quota_exceeded")
    {
        return "This file is too large to send.".to_owned();
    }
    if lower.contains("security key changed")
        || lower.contains("enrollment_gen_mismatch")
        || lower.contains("owner receipt")
        || lower.contains("key mismatch")
        || lower.contains("receipt signature verification failed")
    {
        return "Your computer's security key changed. Sign out in Settings and sign in again to reconnect."
            .to_owned();
    }
    if lower.contains("security key is incomplete")
        || lower.contains("verify your computer's security key")
        || lower.contains("hpke")
        || lower.contains("failed to seal")
    {
        return "Could not verify your computer's security key. Sign out in Settings and sign in again to reconnect."
            .to_owned();
    }
    if lower.contains("401")
        || lower.contains("invalid_grant")
        || lower.contains("oauth refresh rejected")
        || lower.contains("oauth token refresh rejected")
        || lower.contains("sign-in expired")
        || lower.contains("unauthorized")
        || lower.contains("revoked")
        || lower.contains("expired")
    {
        return "Your sign-in expired. Please sign in again.".to_owned();
    }
    if lower.contains("403")
        || lower.contains("forbidden")
        || lower.contains("insufficient_scope")
        || lower.contains("acl")
        || (lower.contains("permission") && !lower.contains("permission denied"))
    {
        return "This account doesn't have permission to post to this workspace.".to_owned();
    }
    if lower.contains("ambiguous_node") || lower.contains("multiple computers") {
        return "Multiple computers are connected to this workspace. Reconnect in Settings."
            .to_owned();
    }
    if lower.contains("node_not_found") || lower.contains("paired profile") {
        return "Your computer could not be found. Sign out in Settings and sign in again to reconnect."
            .to_owned();
    }
    if lower.contains("waiting for your computer")
        || lower.contains("node_offline")
        || lower.contains("503")
        || lower.contains("502")
        || lower.contains("504")
        || lower.contains("service unavailable")
        || lower.contains("connection refused")
        || lower.contains("failed to connect")
        || lower.contains("timed out")
        || lower.contains("error sending request")
        || lower.contains("dns error")
        || lower.contains("failed to lookup address")
        || lower.contains("network")
        || lower.contains("broken pipe")
        || lower.contains("connection reset")
        || (lower.contains("offline") && !lower.contains("offline drop"))
    {
        return "Waiting for your computer to reconnect".to_owned();
    }
    // Never leak local filesystem paths or internal crypto/session details into user banners.
    if lower.contains("oauth session")
        || lower.contains("device signing key")
        || lower.contains("staged blob")
        || lower.contains("offline drop")
        || trimmed.contains('/')
        || trimmed.contains('\\')
    {
        return "Could not send this capture right now. Please try again.".to_owned();
    }
    let single_line: String = trimmed
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if single_line.chars().count() <= 140 {
        single_line
    } else {
        let mut out: String = single_line.chars().take(139).collect();
        out.push('…');
        out
    }
}

fn verify_unpinned_oauth_online_receipt(
    receipt: &Value,
    expected_event_id: &str,
    expected_workspace: &str,
    expected_content_sha256: Option<&str>,
) -> Result<u64, String> {
    let req_str = |k: &str| -> Result<&str, String> {
        receipt
            .get(k)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("owner receipt missing `{k}`"))
    };
    let event_id = req_str("event_id")?;
    let workspace = req_str("workspace")?;
    let _owner_node = req_str("owner_node")?;
    let content_sha256 = req_str("content_sha256")?;
    let _sig = req_str("sig")?;
    let revision = receipt
        .get("revision")
        .and_then(Value::as_u64)
        .ok_or_else(|| "owner receipt missing `revision`".to_owned())?;
    let _issued = receipt
        .get("issued_at_unix")
        .and_then(Value::as_i64)
        .filter(|&ts| ts > 0)
        .ok_or_else(|| "owner receipt missing valid `issued_at_unix`".to_owned())?;
    if event_id != expected_event_id {
        return Err("owner receipt event_id mismatch".to_owned());
    }
    if workspace != expected_workspace {
        return Err("owner receipt workspace mismatch".to_owned());
    }
    if content_sha256.len() != 64 {
        return Err("owner receipt invalid content_sha256 length".to_owned());
    }
    if let Some(exp_sha) = expected_content_sha256
        .map(str::trim)
        .filter(|s| !s.is_empty())
        && !content_sha256.eq_ignore_ascii_case(exp_sha)
    {
        return Err("owner receipt content_sha256 mismatch".to_owned());
    }
    Ok(revision)
}

/// Process-wide mutex keyed by canonical directory path so concurrent in-process
/// handles serialize safely on every OS (including Android where `File::lock()` is unsupported).
pub(crate) fn path_lock(dir: &Path) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = OnceLock::new();
    let key = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let map = LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    Arc::clone(guard.entry(key).or_insert_with(|| Arc::new(Mutex::new(()))))
}

/// Cross-process exclusive advisory OS lock where supported (`File::lock()` returns
/// `Unsupported` on Android in Rust 1.91.1, so Android relies on [`path_lock`]).
pub(crate) fn acquire_advisory_file_lock(
    dir: &Path,
    filename: &str,
) -> Result<Option<std::fs::File>, String> {
    ensure_dir_private(dir)?;
    #[cfg(target_os = "android")]
    {
        let _ = filename;
        Ok(None)
    }
    #[cfg(not(target_os = "android"))]
    {
        let guard_path = dir.join(filename);
        let mut opts = std::fs::OpenOptions::new();
        opts.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            opts.mode(0o600);
        }
        let file = opts
            .open(&guard_path)
            .map_err(|e| format!("failed to open lock {}: {e}", guard_path.display()))?;
        file.lock()
            .map_err(|e| format!("failed to acquire lock {}: {e}", guard_path.display()))?;
        Ok(Some(file))
    }
}

/// Cross-process/cross-instance exclusive guard protecting mutable store files.
struct OutboxFileGuard {
    _file: Option<std::fs::File>,
}

/// Durable disk-backed capture queue rooted at `<data_dir>/outbox/`.
#[derive(Debug)]
pub struct OutboxStore {
    data_dir: PathBuf,
    config: OutboxConfig,
    lock: Arc<Mutex<()>>,
}

impl OutboxStore {
    pub fn new(data_dir: PathBuf) -> Result<Self, String> {
        Self::with_config(data_dir, OutboxConfig::default())
    }

    pub fn with_max_blob_bytes(data_dir: PathBuf, max_blob_bytes: usize) -> Result<Self, String> {
        Self::with_config(
            data_dir,
            OutboxConfig {
                max_blob_bytes,
                ..OutboxConfig::default()
            },
        )
    }

    pub fn with_config(data_dir: PathBuf, config: OutboxConfig) -> Result<Self, String> {
        if config.max_blob_bytes == 0 {
            return Err("max_blob_bytes must be greater than zero".to_owned());
        }
        if config.max_queue_items == 0 || config.max_queue_bytes == 0 {
            return Err("outbox aggregate quota must be greater than zero".to_owned());
        }
        let lock = path_lock(&data_dir.join("outbox"));
        Ok(Self {
            data_dir,
            config,
            lock,
        })
    }

    pub fn quota_status(&self) -> Result<OutboxQuotaStatus, String> {
        let _guard = self.lock()?;
        let items = self.load_unlocked()?;
        let total_bytes = items.iter().map(|i| i.blob_size_bytes).sum();
        Ok(OutboxQuotaStatus {
            item_count: items.len(),
            total_bytes,
            max_items: self.config.max_queue_items,
            max_bytes: self.config.max_queue_bytes,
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

    #[cfg(test)]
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

    fn lock(&self) -> Result<(std::sync::MutexGuard<'_, ()>, OutboxFileGuard), String> {
        let mem = self
            .lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let file = acquire_advisory_file_lock(&self.outbox_dir(), ".queue.guard")?;
        Ok((mem, OutboxFileGuard { _file: file }))
    }

    pub fn enqueue_text(&self, input: TextCapture) -> Result<OutboxItem, String> {
        let event_id = resolve_event_id(input.event_id)?;
        let _guard = self.lock()?;
        let mut items = self.load_unlocked()?;
        let body_bytes = input.body.len() as u64;
        let body_sha = sha256_hex(input.body.as_bytes());
        if let Some(existing) = items.iter().find(|item| item.event_id == event_id) {
            if existing.content_sha256.as_deref() == Some(body_sha.as_str()) {
                return Ok(existing.clone());
            }
            return Err(format!(
                "duplicate event_id `{event_id}` with conflicting content"
            ));
        }
        if items.len() >= self.config.max_queue_items {
            return Err("outbox item quota reached; existing captures retained safely".to_owned());
        }
        let used_bytes: u64 = items.iter().map(|i| i.blob_size_bytes).sum();
        if used_bytes.saturating_add(body_bytes) > self.config.max_queue_bytes {
            return Err("outbox byte quota reached; existing captures retained safely".to_owned());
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
            delivery_state: DeliveryState::SavedLocal,
            index_state: None,
            action_label: None,
            blob_size_bytes: body_bytes,
            content_sha256: Some(body_sha),
        };
        items.push(item.clone());
        self.save_unlocked(&items)?;
        Ok(item)
    }

    pub fn enqueue_blob_bytes(&self, input: BlobCapture) -> Result<OutboxItem, String> {
        let len = input.bytes.len();
        if len > self.config.max_blob_bytes {
            return Err(format_file_too_large_error(
                Some(len as u64),
                self.config.max_blob_bytes as u64,
            ));
        }
        self.enqueue_blob_reader(
            input.event_id,
            input.workspace,
            input.target_id,
            input.filename,
            input.mime,
            std::io::Cursor::new(input.bytes),
            input.title,
            input.label_skill,
            input.conversation,
        )
    }

    /// Stream a blob directly to disk (`0600`) in constant 64 KiB payload RAM while
    /// computing SHA-256 and enforcing aggregate byte & item quotas (never evicting).
    #[allow(clippy::too_many_arguments)]
    pub fn enqueue_blob_reader<R: std::io::Read>(
        &self,
        event_id: Option<String>,
        workspace: Option<String>,
        target_id: Option<String>,
        filename: String,
        mime: String,
        reader: R,
        title: Option<String>,
        label_skill: Option<String>,
        conversation: Option<String>,
    ) -> Result<OutboxItem, String> {
        let event_id = resolve_event_id(event_id)?;
        // Stream to a randomized temp file BEFORE acquiring the queue lock so
        // concurrent enqueues/flushes are never blocked during large file I/O.
        let stage_path = self.blobs_dir().join(format!(
            ".stage-{}-{}.tmp",
            event_id,
            uuid::Uuid::new_v4().simple()
        ));
        let (written, content_sha) =
            write_streaming_0600(&stage_path, reader, self.config.max_blob_bytes as u64)?;
        let blob_path = self.blob_path_for(&event_id)?;

        let _guard = match self.lock() {
            Ok(g) => g,
            Err(e) => {
                let _ = std::fs::remove_file(&stage_path);
                return Err(e);
            }
        };
        let mut items = match self.load_unlocked() {
            Ok(list) => list,
            Err(e) => {
                let _ = std::fs::remove_file(&stage_path);
                return Err(e);
            }
        };
        if let Some(existing) = items.iter().find(|item| item.event_id == event_id) {
            let _ = std::fs::remove_file(&stage_path);
            if existing.content_sha256.as_deref() == Some(content_sha.as_str()) {
                return Ok(existing.clone());
            }
            return Err(format!(
                "duplicate event_id `{event_id}` with conflicting content"
            ));
        }
        if items.len() >= self.config.max_queue_items {
            let _ = std::fs::remove_file(&stage_path);
            return Err("outbox item quota reached; existing captures retained safely".to_owned());
        }
        let used_bytes: u64 = items.iter().map(|i| i.blob_size_bytes).sum();
        if used_bytes.saturating_add(written) > self.config.max_queue_bytes {
            let _ = std::fs::remove_file(&stage_path);
            return Err("outbox byte quota reached; existing captures retained safely".to_owned());
        }
        if let Err(e) = atomic_replace_with_retry(&stage_path, &blob_path) {
            let _ = std::fs::remove_file(&stage_path);
            return Err(format!("failed to finalize staged blob: {e}"));
        }

        let item = OutboxItem {
            event_id: event_id.clone(),
            workspace,
            target_id,
            kind: OutboxKind::Blob,
            mime: Some(mime),
            title,
            body: None,
            filename: Some(filename),
            blob_path: Some(blob_path.to_string_lossy().into_owned()),
            label_skill,
            conversation,
            created_at_ms: now_ms(),
            attempts: 0,
            last_error: None,
            delivery_state: DeliveryState::SavedLocal,
            index_state: None,
            action_label: None,
            blob_size_bytes: written,
            content_sha256: Some(content_sha),
        };
        items.push(item.clone());
        if let Err(e) = self.save_unlocked(&items) {
            self.remove_blob_best_effort(&event_id);
            return Err(e);
        }
        Ok(item)
    }

    pub fn list(&self) -> Result<Vec<OutboxItem>, String> {
        let _guard = self.lock()?;
        self.load_unlocked()
    }

    pub fn remove(&self, event_id: &str) -> Result<bool, String> {
        validate_event_id(event_id)?;
        let _guard = self.lock()?;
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

    #[cfg(test)]
    pub fn flush<S: CaptureSender>(&self, sender: &S) -> FlushReport {
        let mut report = FlushReport::default();
        let snapshot = {
            let Ok(_guard) = self.lock() else {
                return report;
            };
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

            let Ok(_guard) = self.lock() else {
                report.failed += 1;
                continue;
            };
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

        report.remaining = self
            .lock()
            .ok()
            .and_then(|_| self.load_unlocked().ok())
            .map_or(0, |items| items.len());
        report
    }

    /// Deliver queued captures keeping each item's destination `(target_id, workspace)`
    /// immutable, marking `InTransit` while sending, and failing closed when pin policy
    /// returns `Err` or a pinned receipt is missing/invalid.
    pub fn flush_with_receipts<S, F>(&self, sender: &S, pin_policy_for_target: F) -> FlushReport
    where
        S: ReceiptCaptureSender,
        F: Fn(&OutboxItem) -> Result<PinPolicy, String>,
    {
        self.flush_with_receipts_opts(sender, false, pin_policy_for_target)
    }

    pub fn flush_with_receipts_opts<S, F>(
        &self,
        sender: &S,
        include_needs_attention: bool,
        pin_policy_for_target: F,
    ) -> FlushReport
    where
        S: ReceiptCaptureSender,
        F: Fn(&OutboxItem) -> Result<PinPolicy, String>,
    {
        let mut report = FlushReport::default();
        let snapshot = {
            let Ok(_guard) = self.lock() else {
                return report;
            };
            self.load_unlocked().unwrap_or_default()
        };

        for item in snapshot {
            if !include_needs_attention && item.delivery_state == DeliveryState::NeedsAttention {
                continue;
            }
            report.attempted += 1;
            if let Ok(_guard) = self.lock()
                && let Ok(mut items) = self.load_unlocked()
                && let Some(existing) = items
                    .iter_mut()
                    .find(|existing| existing.event_id == item.event_id)
            {
                existing.delivery_state = DeliveryState::InTransit;
                let _ = self.save_unlocked(&items);
            }

            let policy = match pin_policy_for_target(&item) {
                Ok(p) => p,
                Err(err) => {
                    let _ = self.record_failure(&item.event_id, &err);
                    report.failed += 1;
                    report.errors.push(FlushItemError {
                        event_id: item.event_id,
                        error: err,
                    });
                    continue;
                }
            };

            let result = match item.kind {
                OutboxKind::Text => sender.send_text(&item),
                OutboxKind::Blob => {
                    let expected = self.blob_path_for(&item.event_id);
                    let candidate = item
                        .blob_path
                        .as_deref()
                        .map(PathBuf::from)
                        .or_else(|| expected.ok());
                    match (candidate, std::fs::canonicalize(self.blobs_dir())) {
                        (Some(path), Ok(canon_dir)) => match std::fs::canonicalize(&path) {
                            Ok(canon_file) if canon_file.starts_with(&canon_dir) => {
                                sender.send_blob(&item, &canon_file)
                            }
                            Ok(_) => Err(format!(
                                "staged blob path escapes outbox directory for {}",
                                item.event_id
                            )),
                            Err(e) => {
                                Err(format!("staged blob missing for {}: {e}", item.event_id))
                            }
                        },
                        _ => Err(format!(
                            "outbox blobs directory unavailable for {}",
                            item.event_id
                        )),
                    }
                }
            };

            let verified = result.and_then(|outcome| {
                let mut revision = None;
                match policy {
                    PinPolicy::Pinned(pinned) => {
                        if let Some(ref gw_rcpt) = outcome.gateway_owner_receipt {
                            let rev = crate::device_keys::verify_gateway_owner_receipt_value(
                                gw_rcpt,
                                &pinned.signing_pubkey_b64,
                                &item.event_id,
                                &pinned.expected_workspace,
                                &pinned.owner_node,
                                item.content_sha256.as_deref(),
                            )?;
                            revision = Some(rev);
                        } else if let Some(ref rcpt) = outcome.receipt {
                            verify_capture_receipt(
                                rcpt,
                                &pinned.signing_pubkey_b64,
                                &item.event_id,
                                &pinned.expected_workspace,
                                Some(&pinned.owner_node),
                                item.content_sha256.as_deref(),
                            )?;
                            revision = Some(rcpt.revision);
                        } else {
                            return Err(
                                "missing signed owner receipt; retaining for retry".to_owned()
                            );
                        }
                    }
                    PinPolicy::UnpinnedOAuthOnline { expected_workspace } => {
                        let requires_ingest_receipt =
                            matches!(item.kind, OutboxKind::Blob) || item.blob_size_bytes > 0;
                        if let Some(ref gw_rcpt) = outcome.gateway_owner_receipt {
                            let rev = verify_unpinned_oauth_online_receipt(
                                gw_rcpt,
                                &item.event_id,
                                &expected_workspace,
                                item.content_sha256.as_deref(),
                            )?;
                            revision = Some(rev);
                        } else if let Some(ref rcpt) = outcome.receipt {
                            if rcpt.event_id != item.event_id {
                                return Err("owner receipt event_id mismatch".to_owned());
                            }
                            if rcpt.workspace != expected_workspace {
                                return Err("owner receipt workspace mismatch".to_owned());
                            }
                            if let Some(exp_sha) = item
                                .content_sha256
                                .as_deref()
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                && !rcpt.content_sha256.eq_ignore_ascii_case(exp_sha)
                            {
                                return Err("owner receipt content_sha256 mismatch".to_owned());
                            }
                            revision = Some(rcpt.revision);
                        } else if requires_ingest_receipt {
                            return Err(
                                "missing signed owner receipt; retaining for retry".to_owned()
                            );
                        }
                    }
                    PinPolicy::UnpinnedLocal => {}
                }
                Ok((revision, outcome.index_state))
            });

            let Ok(_guard) = self.lock() else {
                report.failed += 1;
                continue;
            };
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

            match verified {
                Ok((revision, index_state)) => {
                    items.retain(|existing| existing.event_id != item.event_id);
                    if self.save_unlocked(&items).is_ok() {
                        self.remove_blob_best_effort(&item.event_id);
                        report.sent += 1;
                        report.delivered.push(DeliveredSummary {
                            event_id: item.event_id,
                            state: DeliveryState::DeliveredOwner,
                            revision,
                            index_state,
                        });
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
                        if is_in_transit_error(&err) {
                            existing.delivery_state = DeliveryState::InTransit;
                            existing.action_label = None;
                        } else if let Some(action) = is_needs_attention_error(&err) {
                            existing.delivery_state = DeliveryState::NeedsAttention;
                            existing.action_label = Some(action.to_owned());
                        } else {
                            existing.delivery_state = DeliveryState::SavedLocal;
                            existing.action_label = None;
                        }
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

        report.remaining = self
            .lock()
            .ok()
            .and_then(|_| self.load_unlocked().ok())
            .map_or(0, |items| items.len());
        report
    }

    fn record_failure(&self, event_id: &str, err: &str) -> Result<(), String> {
        let _guard = self.lock()?;
        let mut items = self.load_unlocked()?;
        if let Some(existing) = items
            .iter_mut()
            .find(|existing| existing.event_id == event_id)
        {
            existing.attempts = existing.attempts.saturating_add(1);
            existing.last_error = Some(err.to_owned());
            if is_in_transit_error(err) {
                existing.delivery_state = DeliveryState::InTransit;
                existing.action_label = None;
            } else if let Some(action) = is_needs_attention_error(err) {
                existing.delivery_state = DeliveryState::NeedsAttention;
                existing.action_label = Some(action.to_owned());
            } else {
                existing.delivery_state = DeliveryState::SavedLocal;
                existing.action_label = None;
            }
            self.save_unlocked(&items)?;
        }
        Ok(())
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
                workspace: Some("personal".to_owned()),
                target_id: None,
                title: Some("Note".to_owned()),
                body: "hello offline".to_owned(),
                mime: Some("text/plain".to_owned()),
                label_skill: None,
                conversation: None,
            })
            .unwrap();
        assert_eq!(first, dup);

        // Conflicting content for the same event_id MUST fail loudly (Plan Rule #7).
        assert!(
            store
                .enqueue_text(TextCapture {
                    event_id: Some("evt-fixed-1".to_owned()),
                    workspace: Some("other".to_owned()),
                    target_id: None,
                    title: Some("Conflict".to_owned()),
                    body: "should not overwrite".to_owned(),
                    mime: None,
                    label_skill: None,
                    conversation: None,
                })
                .is_err()
        );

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

    #[test]
    fn aggregate_quota_retains_existing_items_and_never_evicts() {
        let dir = tempdir().unwrap();
        let store = OutboxStore::with_config(
            dir.path().to_path_buf(),
            OutboxConfig {
                max_blob_bytes: 1024,
                max_queue_bytes: 20,
                max_queue_items: 2,
            },
        )
        .unwrap();

        store
            .enqueue_blob_bytes(BlobCapture {
                event_id: Some("evt-q1".to_owned()),
                workspace: Some("personal".to_owned()),
                target_id: Some("laptop-a".to_owned()),
                filename: "a.bin".to_owned(),
                mime: "application/octet-stream".to_owned(),
                bytes: vec![1u8; 12],
                title: None,
                label_skill: None,
                conversation: None,
            })
            .unwrap();
        // Exceeds aggregate byte quota (12 + 12 = 24 > 20) -> rejected, evt-q1 retained!
        let err = store
            .enqueue_blob_bytes(BlobCapture {
                event_id: Some("evt-q2".to_owned()),
                workspace: Some("personal".to_owned()),
                target_id: Some("laptop-a".to_owned()),
                filename: "b.bin".to_owned(),
                mime: "application/octet-stream".to_owned(),
                bytes: vec![2u8; 12],
                title: None,
                label_skill: None,
                conversation: None,
            })
            .unwrap_err();
        assert!(err.to_lowercase().contains("quota"));
        assert_eq!(store.list().unwrap().len(), 1);
        assert_eq!(store.list().unwrap()[0].event_id, "evt-q1");
        assert_eq!(store.quota_status().unwrap().total_bytes, 12);

        // Item-count quota (2) refuses 3rd item without deleting existing 2 items.
        store
            .enqueue_text(TextCapture {
                event_id: Some("evt-q3".to_owned()),
                workspace: Some("personal".to_owned()),
                target_id: Some("laptop-a".to_owned()),
                title: None,
                body: "tiny".to_owned(),
                mime: None,
                label_skill: None,
                conversation: None,
            })
            .unwrap();
        // Text bytes count toward aggregate byte quota too (12 + 4 + 10 = 26 > 20 -> rejected!).
        assert!(
            store
                .enqueue_text(TextCapture {
                    event_id: Some("evt-q4-big-text".to_owned()),
                    workspace: Some("personal".to_owned()),
                    target_id: Some("laptop-a".to_owned()),
                    title: None,
                    body: "0123456789".to_owned(),
                    mime: None,
                    label_skill: None,
                    conversation: None,
                })
                .is_err()
        );
        assert!(
            store
                .enqueue_text(TextCapture {
                    event_id: Some("evt-q4".to_owned()),
                    workspace: Some("personal".to_owned()),
                    target_id: Some("laptop-a".to_owned()),
                    title: None,
                    body: "x".to_owned(),
                    mime: None,
                    label_skill: None,
                    conversation: None,
                })
                .is_err()
        );
        assert_eq!(store.list().unwrap().len(), 2);
    }

    #[test]
    fn receipt_before_delete_immutable_destination_and_plain_english_states() {
        use crate::device_keys::{DeviceSigningKeypair, sha256_hex};

        assert_eq!(
            DeliveryState::SavedLocal.plain_label(),
            "Saved on this phone"
        );
        assert_eq!(DeliveryState::InTransit.plain_label(), "On its way");
        assert_eq!(
            DeliveryState::DeliveredOwner.plain_label(),
            "On your laptop ✓"
        );
        assert_eq!(
            DeliveryState::NeedsAttention.plain_label(),
            "Needs attention"
        );

        let dir = tempdir().unwrap();
        let store = OutboxStore::new(dir.path().to_path_buf()).unwrap();
        let owner = DeviceSigningKeypair::generate();
        let owner_pub = owner.public_key_b64();

        let item = store
            .enqueue_text(TextCapture {
                event_id: Some("evt-rcpt-1".to_owned()),
                workspace: Some("personal".to_owned()),
                target_id: Some("laptop-a".to_owned()),
                title: Some("Note".to_owned()),
                body: "receipt-protected body".to_owned(),
                mime: Some("text/plain".to_owned()),
                label_skill: None,
                conversation: None,
            })
            .unwrap();
        assert_eq!(item.delivery_state, DeliveryState::SavedLocal);

        // 1. Missing receipt (simulates lost HTTP response) -> item MUST stay in outbox!
        struct MissingReceiptSender;
        impl ReceiptCaptureSender for MissingReceiptSender {
            fn send_text(&self, _item: &OutboxItem) -> Result<SendOutcome, String> {
                Ok(SendOutcome {
                    receipt: None,
                    gateway_owner_receipt: None,
                    index_state: Some("updating".to_owned()),
                })
            }
            fn send_blob(
                &self,
                _item: &OutboxItem,
                _blob_path: &Path,
            ) -> Result<SendOutcome, String> {
                Ok(SendOutcome {
                    receipt: None,
                    gateway_owner_receipt: None,
                    index_state: None,
                })
            }
        }
        let r1 = store.flush_with_receipts(&MissingReceiptSender, |it| {
            assert_eq!(it.target_id.as_deref(), Some("laptop-a"));
            assert_eq!(it.workspace.as_deref(), Some("personal"));
            Ok(PinPolicy::Pinned(PinnedTarget {
                owner_node: "node-a".to_owned(),
                signing_pubkey_b64: owner_pub.clone(),
                expected_workspace: "personal".to_owned(),
            }))
        });
        assert_eq!(r1.sent, 0);
        assert_eq!(r1.remaining, 1);

        // 2. Permanent 403 error flips to NeedsAttention with one clear action button.
        struct DeniedSender;
        impl ReceiptCaptureSender for DeniedSender {
            fn send_text(&self, _item: &OutboxItem) -> Result<SendOutcome, String> {
                Err("403 revoked companion token".to_owned())
            }
            fn send_blob(
                &self,
                _item: &OutboxItem,
                _blob_path: &Path,
            ) -> Result<SendOutcome, String> {
                Err("403 revoked companion token".to_owned())
            }
        }
        let _ = store.flush_with_receipts(&DeniedSender, |_| {
            Ok(PinPolicy::Pinned(PinnedTarget {
                owner_node: "node-a".to_owned(),
                signing_pubkey_b64: owner_pub.clone(),
                expected_workspace: "personal".to_owned(),
            }))
        });
        let after_deny = store.list().unwrap();
        assert_eq!(after_deny[0].delivery_state, DeliveryState::NeedsAttention);
        assert!(after_deny[0].action_label.is_some());

        // 3. Valid signed receipt deletes item and records DeliveredOwner in report!
        struct ValidReceiptSender<'a>(&'a DeviceSigningKeypair);
        impl ReceiptCaptureSender for ValidReceiptSender<'_> {
            fn send_text(&self, item: &OutboxItem) -> Result<SendOutcome, String> {
                assert_eq!(item.target_id.as_deref(), Some("laptop-a"));
                let sha = sha256_hex(item.body.as_deref().unwrap_or("").as_bytes());
                Ok(SendOutcome {
                    receipt: Some(self.0.sign_test_receipt(
                        &item.event_id,
                        item.workspace.as_deref().unwrap_or("personal"),
                        "node-a",
                        9,
                        &sha,
                        1_700_000_000,
                    )),
                    gateway_owner_receipt: None,
                    index_state: Some("updating".to_owned()),
                })
            }
            fn send_blob(
                &self,
                _item: &OutboxItem,
                _blob_path: &Path,
            ) -> Result<SendOutcome, String> {
                unreachable!()
            }
        }
        // Explicit user Retry includes NeedsAttention items; automatic flush skips them.
        let r3_auto = store.flush_with_receipts(&ValidReceiptSender(&owner), |_| {
            Ok(PinPolicy::Pinned(PinnedTarget {
                owner_node: "node-a".to_owned(),
                signing_pubkey_b64: owner_pub.clone(),
                expected_workspace: "personal".to_owned(),
            }))
        });
        assert_eq!(r3_auto.attempted, 0);
        assert_eq!(r3_auto.remaining, 1);

        let r3 = store.flush_with_receipts_opts(&ValidReceiptSender(&owner), true, |_| {
            Ok(PinPolicy::Pinned(PinnedTarget {
                owner_node: "node-a".to_owned(),
                signing_pubkey_b64: owner_pub.clone(),
                expected_workspace: "personal".to_owned(),
            }))
        });
        assert_eq!(r3.sent, 1);
        assert_eq!(r3.remaining, 0);
        assert_eq!(r3.delivered.len(), 1);
        assert_eq!(r3.delivered[0].state, DeliveryState::DeliveredOwner);
        assert_eq!(r3.delivered[0].index_state.as_deref(), Some("updating"));

        // Verify `on_its_way:` with hex digits 401/403/413 is NEVER NeedsAttention,
        // and NACKed drops with "expired" map to "Review capture" (not "Reconnect laptop").
        assert_eq!(
            is_needs_attention_error(
                "on_its_way: queued encrypted offline drop 401deadbeef403413 (awaiting desktop receipt)"
            ),
            None
        );
        assert_eq!(
            is_needs_attention_error("HTTP 409: offline drop rejected by desktop (expired); retry"),
            Some("Review capture")
        );
    }

    #[test]
    fn streaming_enqueue_50mib_into_100_item_queue_uses_constant_payload_ram() {
        use std::io::Read as _;
        let dir = tempdir().unwrap();
        let store = OutboxStore::with_config(
            dir.path().to_path_buf(),
            OutboxConfig {
                max_blob_bytes: 50 * 1024 * 1024,
                ..OutboxConfig::default()
            },
        )
        .unwrap();
        let mut seed_bytes: u64 = 0;
        for i in 0..100 {
            let body = format!("seed item {i}");
            seed_bytes += body.len() as u64;
            store
                .enqueue_text(TextCapture {
                    event_id: Some(format!("evt-seed-{i:03}")),
                    workspace: Some("personal".to_owned()),
                    target_id: Some("laptop-a".to_owned()),
                    title: Some("seed".to_owned()),
                    body,
                    mime: None,
                    label_skill: None,
                    conversation: None,
                })
                .unwrap();
        }
        // Stream 50 MiB zero-copy via reader (never allocates a 50 MiB Vec!).
        let src_size: u64 = 50 * 1024 * 1024;
        let reader = std::io::repeat(0xAB).take(src_size);
        let item = store
            .enqueue_blob_reader(
                Some("evt-50mib".to_owned()),
                Some("personal".to_owned()),
                Some("laptop-a".to_owned()),
                "video.bin".to_owned(),
                "application/octet-stream".to_owned(),
                reader,
                None,
                None,
                None,
            )
            .unwrap();
        assert_eq!(item.blob_size_bytes, src_size);
        assert!(item.content_sha256.is_some());
        assert_eq!(store.quota_status().unwrap().item_count, 101);
        assert_eq!(
            store.quota_status().unwrap().total_bytes,
            src_size + seed_bytes
        );
    }

    #[test]
    fn hundred_item_burst_restart_and_lost_response_idempotent_retry() {
        use crate::device_keys::{DeviceSigningKeypair, sha256_hex};
        use std::cell::Cell;
        use std::collections::HashSet;
        use std::sync::Mutex;

        let dir = tempdir().unwrap();
        let owner = DeviceSigningKeypair::generate();
        let owner_pub = owner.public_key_b64();
        {
            let store = OutboxStore::new(dir.path().to_path_buf()).unwrap();
            for i in 0..100 {
                store
                    .enqueue_text(TextCapture {
                        event_id: Some(format!("evt-burst-{i:03}")),
                        workspace: None, // Relies on pinned profile workspace ("work").
                        target_id: Some("laptop-w".to_owned()),
                        title: Some(format!("Burst {i}")),
                        body: format!("burst payload {i}"),
                        mime: None,
                        label_skill: None,
                        conversation: None,
                    })
                    .unwrap();
            }
        }
        // Reopen store to simulate abrupt app restart.
        let reopened = OutboxStore::new(dir.path().to_path_buf()).unwrap();
        assert_eq!(reopened.list().unwrap().len(), 100);

        struct FlakyReceiptServer<'a> {
            owner: &'a DeviceSigningKeypair,
            stored: Mutex<HashSet<String>>,
            dropped_once: Cell<bool>,
        }
        impl ReceiptCaptureSender for FlakyReceiptServer<'_> {
            fn send_text(&self, item: &OutboxItem) -> Result<SendOutcome, String> {
                self.stored.lock().unwrap().insert(item.event_id.clone());
                if item.event_id == "evt-burst-042" && !self.dropped_once.get() {
                    self.dropped_once.set(true);
                    return Ok(SendOutcome {
                        receipt: None, // Simulated lost HTTP response after server commit!
                        gateway_owner_receipt: None,
                        index_state: None,
                    });
                }
                let sha = sha256_hex(item.body.as_deref().unwrap_or("").as_bytes());
                Ok(SendOutcome {
                    receipt: Some(self.owner.sign_test_receipt(
                        &item.event_id,
                        "work",
                        "node-w",
                        1,
                        &sha,
                        1_700_000_000,
                    )),
                    gateway_owner_receipt: None,
                    index_state: Some("indexed".to_owned()),
                })
            }
            fn send_blob(
                &self,
                _item: &OutboxItem,
                _blob_path: &Path,
            ) -> Result<SendOutcome, String> {
                unreachable!()
            }
        }
        let srv = FlakyReceiptServer {
            owner: &owner,
            stored: Mutex::new(HashSet::new()),
            dropped_once: Cell::new(false),
        };
        let r1 = reopened.flush_with_receipts(&srv, |_| {
            Ok(PinPolicy::Pinned(PinnedTarget {
                owner_node: "node-w".to_owned(),
                signing_pubkey_b64: owner_pub.clone(),
                expected_workspace: "work".to_owned(),
            }))
        });
        assert_eq!(r1.sent, 99);
        assert_eq!(r1.remaining, 1);
        assert_eq!(reopened.list().unwrap()[0].event_id, "evt-burst-042");

        // Retry delivers the remaining item idempotently; server holds exactly 100 unique events!
        let r2 = reopened.flush_with_receipts(&srv, |_| {
            Ok(PinPolicy::Pinned(PinnedTarget {
                owner_node: "node-w".to_owned(),
                signing_pubkey_b64: owner_pub.clone(),
                expected_workspace: "work".to_owned(),
            }))
        });
        assert_eq!(r2.sent, 1);
        assert_eq!(r2.remaining, 0);
        assert_eq!(srv.stored.lock().unwrap().len(), 100);
    }

    #[test]
    fn flush_with_receipts_fails_closed_on_pin_err_and_maps_413_to_needs_attention() {
        let dir = tempfile::TempDir::new().unwrap();
        let store = OutboxStore::new(dir.path().to_path_buf()).unwrap();
        store
            .enqueue_text(TextCapture {
                event_id: Some("evt-pin-err".to_owned()),
                body: "keep me".to_owned(),
                title: Some("Pin err".to_owned()),
                mime: None,
                label_skill: None,
                conversation: None,
                workspace: Some("personal".to_owned()),
                target_id: Some("remote:mac".to_owned()),
            })
            .unwrap();
        store
            .enqueue_text(TextCapture {
                event_id: Some("evt-too-big".to_owned()),
                body: "too big".to_owned(),
                title: Some("Big".to_owned()),
                mime: None,
                label_skill: None,
                conversation: None,
                workspace: Some("personal".to_owned()),
                target_id: Some("remote:mac".to_owned()),
            })
            .unwrap();

        struct Err413Sender;
        impl ReceiptCaptureSender for Err413Sender {
            fn send_text(&self, _item: &OutboxItem) -> Result<SendOutcome, String> {
                Err("upload HTTP 413: payload too large".to_owned())
            }
            fn send_blob(
                &self,
                _item: &OutboxItem,
                _blob_path: &Path,
            ) -> Result<SendOutcome, String> {
                Err("upload HTTP 413: payload too large".to_owned())
            }
        }

        let report = store.flush_with_receipts(&Err413Sender, |it| {
            if it.event_id == "evt-pin-err" {
                Err("pin load failed".to_owned())
            } else {
                Ok(PinPolicy::UnpinnedLocal)
            }
        });
        assert_eq!(report.sent, 0);
        assert_eq!(report.remaining, 2);
        let items = store.list().unwrap();
        let pin_item = items.iter().find(|i| i.event_id == "evt-pin-err").unwrap();
        assert_eq!(pin_item.attempts, 1);
        assert!(
            pin_item
                .last_error
                .as_deref()
                .unwrap_or("")
                .contains("pin load failed")
        );
        let big_item = items.iter().find(|i| i.event_id == "evt-too-big").unwrap();
        assert_eq!(big_item.delivery_state, DeliveryState::NeedsAttention);
        assert_eq!(big_item.action_label.as_deref(), Some("File too large"));
    }

    #[test]
    fn concurrent_enqueue_across_separate_store_instances_keeps_all_items() {
        let dir = tempfile::TempDir::new().unwrap();
        let root = dir.path().to_path_buf();
        let r1 = root.clone();
        let r2 = root.clone();
        let t1 = std::thread::spawn(move || {
            let store = OutboxStore::new(r1).unwrap();
            for i in 0..20 {
                store
                    .enqueue_text(TextCapture {
                        event_id: Some(format!("evt-t1-{i:02}")),
                        body: format!("body t1 {i}"),
                        title: None,
                        mime: None,
                        label_skill: None,
                        conversation: None,
                        workspace: Some("personal".to_owned()),
                        target_id: None,
                    })
                    .unwrap();
            }
        });
        let t2 = std::thread::spawn(move || {
            let store = OutboxStore::new(r2).unwrap();
            for i in 0..20 {
                store
                    .enqueue_text(TextCapture {
                        event_id: Some(format!("evt-t2-{i:02}")),
                        body: format!("body t2 {i}"),
                        title: None,
                        mime: None,
                        label_skill: None,
                        conversation: None,
                        workspace: Some("personal".to_owned()),
                        target_id: None,
                    })
                    .unwrap();
            }
        });
        t1.join().unwrap();
        t2.join().unwrap();
        let final_items = OutboxStore::new(root).unwrap().list().unwrap();
        assert_eq!(final_items.len(), 40);
    }

    #[test]
    fn unpinned_oauth_online_requires_receipt_for_non_empty_and_verifies_v1_bindings() {
        use crate::device_keys::DeviceSigningKeypair;

        let dir = tempdir().unwrap();
        let store = OutboxStore::new(dir.path().to_path_buf()).unwrap();
        store
            .enqueue_blob_bytes(BlobCapture {
                event_id: Some("evt-blob-no-rcpt".to_owned()),
                workspace: Some("personal".to_owned()),
                target_id: Some("remote:gw".to_owned()),
                filename: "shot.png".to_owned(),
                mime: "image/png".to_owned(),
                bytes: b"\x89PNG-data".to_vec(),
                title: Some("shot.png".to_owned()),
                label_skill: None,
                conversation: None,
            })
            .unwrap();
        store
            .enqueue_text(TextCapture {
                event_id: Some("evt-text-no-rcpt".to_owned()),
                workspace: Some("personal".to_owned()),
                target_id: Some("remote:gw".to_owned()),
                title: Some("Note".to_owned()),
                body: "non-empty".to_owned(),
                mime: Some("text/markdown".to_owned()),
                label_skill: None,
                conversation: None,
            })
            .unwrap();
        store
            .enqueue_text(TextCapture {
                event_id: Some("evt-empty-ok".to_owned()),
                workspace: Some("personal".to_owned()),
                target_id: Some("remote:gw".to_owned()),
                title: Some("Empty".to_owned()),
                body: String::new(),
                mime: Some("text/plain".to_owned()),
                label_skill: None,
                conversation: None,
            })
            .unwrap();

        struct ReceiptlessSender;
        impl ReceiptCaptureSender for ReceiptlessSender {
            fn send_text(&self, _item: &OutboxItem) -> Result<SendOutcome, String> {
                Ok(SendOutcome {
                    receipt: None,
                    gateway_owner_receipt: None,
                    index_state: None,
                })
            }
            fn send_blob(
                &self,
                _item: &OutboxItem,
                _blob_path: &Path,
            ) -> Result<SendOutcome, String> {
                Ok(SendOutcome {
                    receipt: None,
                    gateway_owner_receipt: None,
                    index_state: None,
                })
            }
        }

        let rep = store.flush_with_receipts(&ReceiptlessSender, |_| {
            Ok(PinPolicy::UnpinnedOAuthOnline {
                expected_workspace: "personal".to_owned(),
            })
        });
        assert_eq!(rep.sent, 1, "only empty text may complete without receipt");
        assert_eq!(rep.remaining, 2);
        let remaining = store.list().unwrap();
        assert!(remaining.iter().any(|i| i.event_id == "evt-blob-no-rcpt"));
        assert!(remaining.iter().any(|i| i.event_id == "evt-text-no-rcpt"));
        assert_eq!(remaining[0].delivery_state, DeliveryState::SavedLocal);

        // V1 receipt with mismatched event_id/workspace MUST be rejected under UnpinnedOAuthOnline.
        let kp = DeviceSigningKeypair::generate();
        struct WrongV1ReceiptSender(DeviceSigningKeypair);
        impl ReceiptCaptureSender for WrongV1ReceiptSender {
            fn send_text(&self, item: &OutboxItem) -> Result<SendOutcome, String> {
                Ok(SendOutcome {
                    receipt: Some(self.0.sign_test_receipt(
                        "evt-wrong-id",
                        "personal",
                        "node-1",
                        1,
                        item.content_sha256.as_deref().unwrap_or(""),
                        1_760_000_000,
                    )),
                    gateway_owner_receipt: None,
                    index_state: None,
                })
            }
            fn send_blob(
                &self,
                item: &OutboxItem,
                _blob_path: &Path,
            ) -> Result<SendOutcome, String> {
                Ok(SendOutcome {
                    receipt: Some(self.0.sign_test_receipt(
                        &item.event_id,
                        "wrong-workspace",
                        "node-1",
                        1,
                        item.content_sha256.as_deref().unwrap_or(""),
                        1_760_000_000,
                    )),
                    gateway_owner_receipt: None,
                    index_state: None,
                })
            }
        }
        let rep2 = store.flush_with_receipts(&WrongV1ReceiptSender(kp), |_| {
            Ok(PinPolicy::UnpinnedOAuthOnline {
                expected_workspace: "personal".to_owned(),
            })
        });
        assert_eq!(rep2.sent, 0);
        assert_eq!(rep2.remaining, 2);
    }

    #[test]
    fn humanize_outbox_error_prioritizes_permanent_offline_drop_errors_and_redacts_internals() {
        let nacked = "HTTP 409: offline drop rejected by desktop (key_mismatch); please retry with a fresh capture";
        assert_eq!(is_needs_attention_error(nacked), Some("Review capture"));
        assert_eq!(
            humanize_outbox_error(nacked),
            "Your computer could not accept this capture. Try capturing it again."
        );

        let gen_mismatch = "offline drop begin rejected (HTTP 409 ENROLLMENT_GEN_MISMATCH): Desktop key generation changed";
        assert_eq!(
            is_needs_attention_error(gen_mismatch),
            Some("Sign in again")
        );
        assert_eq!(
            humanize_outbox_error(gen_mismatch),
            "Your computer's security key changed. Sign out in Settings and sign in again to reconnect."
        );

        let drop_401 = "offline drop begin rejected (HTTP 401 UNAUTHORIZED): token expired";
        assert_eq!(is_needs_attention_error(drop_401), Some("Reconnect laptop"));
        assert_eq!(
            humanize_outbox_error(drop_401),
            "Your sign-in expired. Please sign in again."
        );

        let drop_403 = "offline drop begin rejected (HTTP 403 INSUFFICIENT_SCOPE): lacks drop";
        assert_eq!(
            is_needs_attention_error(drop_403),
            Some("Review permissions")
        );
        assert_eq!(
            humanize_outbox_error(drop_403),
            "This account doesn't have permission to post to this workspace."
        );

        let drop_413 = "offline drop part 0 rejected (HTTP 413): QUOTA_EXCEEDED";
        assert_eq!(is_needs_attention_error(drop_413), Some("File too large"));
        assert_eq!(
            humanize_outbox_error(drop_413),
            "This file is too large to send."
        );

        let drop_507 = "offline drop begin rejected (HTTP 507 MAILBOX_FULL): mailbox full";
        assert_eq!(is_needs_attention_error(drop_507), Some("Open desktop"));
        assert_eq!(
            humanize_outbox_error(drop_507),
            "Your computer's pending queue is full. Open Escurel Desktop to clear space."
        );

        let hpke_err = "failed to seal RFC 9180 HPKE offline drop: invalid desktop HPKE key";
        assert_eq!(is_needs_attention_error(hpke_err), Some("Sign in again"));
        let hpke_human = humanize_outbox_error(hpke_err);
        assert!(!hpke_human.to_ascii_lowercase().contains("hpke"));
        assert!(!hpke_human.contains("RFC 9180"));
        assert!(hpke_human.contains("Sign out in Settings"));

        let dns_err = "gateway ingest begin failed: error sending request for url (https://gateway.escurel.io): dns error: failed to lookup address";
        assert_eq!(is_needs_attention_error(dns_err), None);
        assert_eq!(
            humanize_outbox_error(dns_err),
            "Waiting for your computer to reconnect"
        );

        let fs_err =
            "read OAuth session /data/user/0/io.escurel/files/oauth-gw-123.json: Permission denied";
        let fs_human = humanize_outbox_error(fs_err);
        assert!(!fs_human.contains("/data/user"));
        assert!(!fs_human.contains("oauth-gw-123"));
        assert_eq!(
            fs_human,
            "Could not send this capture right now. Please try again."
        );
    }

    #[test]
    fn oversized_blob_enqueue_returns_plain_english_mb_without_raw_bytes() {
        let tmp = tempfile::tempdir().unwrap();
        let store = OutboxStore::new(tmp.path().to_path_buf()).unwrap();
        let oversized_len = (14.2 * 1024.0 * 1024.0) as usize;
        let err = store
            .enqueue_blob_bytes(BlobCapture {
                event_id: Some("evt-big-1".to_owned()),
                workspace: Some("personal".to_owned()),
                target_id: Some("local".to_owned()),
                filename: "video.mp4".to_owned(),
                mime: "video/mp4".to_owned(),
                bytes: vec![0u8; oversized_len],
                title: None,
                label_skill: None,
                conversation: None,
            })
            .expect_err("oversized blob must be rejected");
        assert_eq!(err, "File is too large (14.2 MB). Maximum size is 11 MB.");
        assert!(
            !err.contains("11534336"),
            "must never expose raw byte limit: {err}"
        );
    }

    #[test]
    fn retry_transient_fs_op_retries_sharing_violations_and_fails_fast_on_other_errors() {
        // 1) Transient PermissionDenied / Windows ERROR_SHARING_VIOLATION (32) / ERROR_ACCESS_DENIED (5)
        //    retries until success within budget.
        let mut attempts = 0usize;
        retry_transient_fs_op(4, Duration::ZERO, || {
            attempts += 1;
            match attempts {
                1 => Err(std::io::Error::from_raw_os_error(32)),
                2 => Err(std::io::Error::from_raw_os_error(5)),
                3 => Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "locked by indexer",
                )),
                _ => Ok(()),
            }
        })
        .expect("should succeed once transient sharing lock clears");
        assert_eq!(attempts, 4);

        // 2) Non-transient NotFound fails immediately on attempt 1 without retrying.
        let mut nf_attempts = 0usize;
        let nf_err = retry_transient_fs_op(5, Duration::ZERO, || {
            nf_attempts += 1;
            Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "missing source",
            ))
        })
        .expect_err("NotFound must not be retried");
        assert_eq!(nf_attempts, 1);
        assert_eq!(nf_err.kind(), std::io::ErrorKind::NotFound);

        // 3) Exhausting retry budget returns the final sharing error cleanly.
        let mut exhausted = 0usize;
        let ex_err = retry_transient_fs_op(3, Duration::ZERO, || {
            exhausted += 1;
            Err(std::io::Error::from_raw_os_error(32))
        })
        .expect_err("exhausted retries must error");
        assert_eq!(exhausted, 4); // 1 initial + 3 retries
        assert_eq!(ex_err.raw_os_error(), Some(32));
    }

    #[test]
    fn write_atomic_0600_uses_randomized_temps_enforces_0600_and_survives_concurrent_writes() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("state").join("queue.json");
        let handles: Vec<_> = (0..8)
            .map(|i| {
                let t = target.clone();
                std::thread::spawn(move || {
                    for iter in 0..8 {
                        let payload = format!(r#"{{"worker":{i},"iter":{iter}}}"#);
                        write_atomic_0600(&t, payload.as_bytes()).unwrap();
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        let final_body = std::fs::read_to_string(&target).unwrap();
        let parsed: Value =
            serde_json::from_str(&final_body).expect("final file must be valid JSON");
        assert!(parsed.get("worker").is_some());

        // Zero leftover temp files in directory!
        let entries: Vec<String> = std::fs::read_dir(target.parent().unwrap())
            .unwrap()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        assert_eq!(entries, vec!["queue.json".to_owned()]);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&target).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
    }
}
