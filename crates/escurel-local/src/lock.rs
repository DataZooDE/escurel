//! Advisory single-instance `server.lock` acquire and probe helpers.
//!
//! OS locking is held on a sibling `<path>.guard` file so `<path>` itself
//! remains freely readable on Windows, where `File::try_lock()` enforces
//! mandatory locking over the entire locked file (`ERROR_LOCK_VIOLATION`).

use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::fs::create_dir_0700;
use crate::fs::write_secret_0600;
use crate::paths::server_lock_path;

/// Metadata written inside `<data_dir>/server.lock`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ServerLockInfo {
    pub pid: u32,
    pub url: String,
    pub workspaces: Vec<String>,
    pub started_at: String,
}

impl ServerLockInfo {
    /// Return the maintenance purpose when this lock represents a maintenance
    /// operation (`url = "maintenance://<purpose>"`), or `None` for normal server locks.
    #[must_use]
    pub fn maintenance_purpose(&self) -> Option<&str> {
        self.url
            .strip_prefix("maintenance://")
            .filter(|s| !s.is_empty())
    }
}

/// Wire status reported when `<data_dir>/server.lock` is held by an offline
/// maintenance operation (such as `maintenance://sync-migrate`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MaintenanceLockStatus {
    pub active: bool,
    pub purpose: String,
    pub pid: u32,
    pub url: String,
    pub workspaces: Vec<String>,
    pub started_at: String,
}

/// Probe `<data_dir>/server.lock` and return active maintenance lock metadata
/// when a live maintenance lock (`maintenance://<purpose>`) is held.
pub fn inspect_maintenance(data_dir: &Path) -> Result<Option<MaintenanceLockStatus>, LockError> {
    match inspect_lock(data_dir)? {
        LockState::Running(info) => {
            let Some(purpose) = info.maintenance_purpose().map(str::to_owned) else {
                return Ok(None);
            };
            Ok(Some(MaintenanceLockStatus {
                active: true,
                purpose,
                pid: info.pid,
                url: info.url,
                workspaces: info.workspaces,
                started_at: info.started_at,
            }))
        }
        LockState::NotRunning | LockState::Stale => Ok(None),
    }
}

/// Result of probing `<data_dir>/server.lock`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LockState {
    NotRunning,
    Stale,
    Running(ServerLockInfo),
}

/// Errors returned by [`LocalInstanceLock`] and [`inspect_lock`].
#[derive(Debug, Error)]
pub enum LockError {
    #[error("failed to create lock directory {path}: {source}")]
    CreateDir {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to access lock file {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid server.lock metadata at {path}: {source}")]
    Parse {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("{detail}")]
    Held { path: PathBuf, detail: String },
}

/// Cross-platform single-instance advisory lock on `<data_dir>/server.lock`.
///
/// The OS lock handle lives on `<path>.guard` while `<path>` stores the
/// human- and machine-readable JSON metadata without mandatory-lock blocking
/// on Windows.
#[derive(Debug)]
pub struct LocalInstanceLock {
    guard_file: File,
    path: PathBuf,
    info: ServerLockInfo,
}

impl LocalInstanceLock {
    /// Acquire an exclusive advisory OS lock on `<path>.guard` and write
    /// initial metadata to `path`.
    /// Fails with [`LockError::Held`] if another process already holds the lock.
    pub fn acquire(path: &Path, url: &str, workspaces: &[String]) -> Result<Self, LockError> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            create_dir_0700(parent).map_err(|source| LockError::CreateDir {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let guard_path = lock_guard_path(path);
        // On Unix, if a pre-upgrade process (or legacy test) already holds an
        // advisory flock on `path` without a sibling `.guard` file, honor it
        // before creating `.guard` so we never run concurrently with it.
        #[cfg(unix)]
        let _legacy_guard = check_legacy_unix_lock(path, &guard_path)?;
        // Hold the OS lock on a sibling `.guard` file rather than `path` so
        // readers (`inspect_lock`, contending `acquire`, desktop UI) can read
        // `server.lock` on Windows without hitting `ERROR_LOCK_VIOLATION` (33).
        let guard_file = open_guard_file(&guard_path, true).map_err(|source| LockError::Io {
            path: guard_path.clone(),
            source,
        })?;

        try_lock_exclusive_with_probe_retry(&guard_file, &guard_path, path)?;
        let info = ServerLockInfo {
            pid: std::process::id(),
            url: url.to_owned(),
            workspaces: workspaces.to_vec(),
            started_at: utc_rfc3339_now(),
        };
        if let Err(source) = write_lock_info(path, &info) {
            let _ = guard_file.unlock();
            return Err(LockError::Io {
                path: path.to_path_buf(),
                source,
            });
        }
        Ok(Self {
            guard_file,
            path: path.to_path_buf(),
            info,
        })
    }

    /// Acquire the advisory `<data_dir>/server.lock` for offline maintenance
    /// commands (`restore`, `workspace remove --purge`) so neither `escurel-server`
    /// nor a concurrent maintenance command can race on workspace files.
    pub fn acquire_maintenance(
        data_dir: &Path,
        purpose: &str,
        workspaces: &[String],
    ) -> Result<Self, LockError> {
        let lock_path = server_lock_path(data_dir);
        Self::acquire(&lock_path, &format!("maintenance://{purpose}"), workspaces)
    }

    /// Update the `url` recorded in `server.lock` once the TCP listener binds
    /// (so ephemeral `:0` ports are published accurately).
    pub fn update_url(&mut self, url: &str) -> Result<(), LockError> {
        let mut info = self.info.clone();
        info.url = url.to_owned();
        write_lock_info(&self.path, &info).map_err(|source| LockError::Io {
            path: self.path.clone(),
            source,
        })?;
        self.info = info;
        Ok(())
    }
}

const STOPPED_LOCK_BODY: &str = "{\n  \"state\": \"stopped\"\n}\n";

impl Drop for LocalInstanceLock {
    fn drop(&mut self) {
        // Overwrite `server.lock` with a clean-stopped sentinel while STILL
        // holding the exclusive OS lock on `<path>.guard` so `inspect_lock`
        // reports `NotRunning` (not `Stale`) without unlinking the guard file
        // (which would open an acquire race).
        let _ = write_stopped_sentinel(&self.path);
        let _ = self.guard_file.unlock();
    }
}

/// Probe `<data_dir>/server.lock` without modifying it.
pub fn inspect_lock(data_dir: &Path) -> Result<LockState, LockError> {
    let lock_path = server_lock_path(data_dir);
    let guard_path = lock_guard_path(&lock_path);
    match open_guard_file(&guard_path, false) {
        Ok(guard_file) => match guard_file.try_lock_shared() {
            Ok(()) => {
                let _ = guard_file.unlock();
                inspect_unlocked_metadata(&lock_path)
            }
            Err(TryLockError::WouldBlock) => {
                inspect_held_metadata(&guard_file, &guard_path, &lock_path)
            }
            Err(TryLockError::Error(source)) => Err(LockError::Io {
                path: guard_path,
                source,
            }),
        },
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            if !lock_path.exists() {
                return Ok(LockState::NotRunning);
            }
            inspect_legacy_lock_without_guard(&lock_path)
        }
        Err(source) => Err(LockError::Io {
            path: guard_path,
            source,
        }),
    }
}

const HELD_EOF_RETRY_ATTEMPTS: usize = 25;
const HELD_EOF_RETRY_DELAY: Duration = Duration::from_millis(20);

fn inspect_held_metadata(
    guard_file: &File,
    guard_path: &Path,
    lock_path: &Path,
) -> Result<LockState, LockError> {
    for attempt in 0..=HELD_EOF_RETRY_ATTEMPTS {
        let retry = match read_metadata_file(lock_path) {
            Ok(raw) => {
                if is_stopped_sentinel(&raw) {
                    // Holder has already written the clean-stopped sentinel and is in
                    // the middle of unlocking its exclusive OS lock.
                    return Ok(LockState::NotRunning);
                }
                match serde_json::from_str::<ServerLockInfo>(&raw) {
                    Ok(info) => return Ok(LockState::Running(info)),
                    Err(source)
                        if (raw.trim().is_empty() || source.is_eof())
                            && attempt < HELD_EOF_RETRY_ATTEMPTS =>
                    {
                        true
                    }
                    Err(source) => {
                        return Err(LockError::Parse {
                            path: lock_path.to_path_buf(),
                            source,
                        });
                    }
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                if attempt < HELD_EOF_RETRY_ATTEMPTS {
                    true
                } else {
                    return Ok(LockState::NotRunning);
                }
            }
            Err(source) => {
                return Err(LockError::Io {
                    path: lock_path.to_path_buf(),
                    source,
                });
            }
        };
        if retry {
            // Transient missing/empty/partial read while a holder initializes or
            // overwrites `server.lock` (e.g. between acquiring `.guard` and the
            // atomic rename of `server.lock`, or on Windows/pre-upgrade Unix).
            // Sleep briefly and re-check the guard lock in case the holder
            // finished dropping meanwhile.
            std::thread::sleep(HELD_EOF_RETRY_DELAY);
            match guard_file.try_lock_shared() {
                Ok(()) => {
                    let _ = guard_file.unlock();
                    return inspect_unlocked_metadata(lock_path);
                }
                Err(TryLockError::WouldBlock) => {}
                Err(TryLockError::Error(err)) => {
                    return Err(LockError::Io {
                        path: guard_path.to_path_buf(),
                        source: err,
                    });
                }
            }
        }
    }
    unreachable!("loop always returns on the final attempt")
}

fn inspect_unlocked_metadata(lock_path: &Path) -> Result<LockState, LockError> {
    let raw = match read_metadata_file(lock_path) {
        Ok(raw) => raw,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Ok(LockState::NotRunning);
        }
        Err(source) => {
            return Err(LockError::Io {
                path: lock_path.to_path_buf(),
                source,
            });
        }
    };
    if is_stopped_sentinel(&raw) {
        Ok(LockState::NotRunning)
    } else {
        Ok(LockState::Stale)
    }
}

/// Fallback when `<path>.guard` does not exist yet (either a legacy pre-upgrade
/// `server.lock` or a simulated crash file created directly without `.guard`).
fn inspect_legacy_lock_without_guard(lock_path: &Path) -> Result<LockState, LockError> {
    #[cfg(unix)]
    {
        let file = open_guard_file(lock_path, false).map_err(|source| LockError::Io {
            path: lock_path.to_path_buf(),
            source,
        })?;
        match file.try_lock_shared() {
            Ok(()) => {
                let _ = file.unlock();
                inspect_unlocked_metadata(lock_path)
            }
            Err(TryLockError::WouldBlock) => inspect_held_metadata(&file, lock_path, lock_path),
            Err(TryLockError::Error(source)) => Err(LockError::Io {
                path: lock_path.to_path_buf(),
                source,
            }),
        }
    }
    #[cfg(not(unix))]
    {
        inspect_unlocked_metadata(lock_path)
    }
}

const ACQUIRE_PROBE_RETRY_ATTEMPTS: usize = 5;
const ACQUIRE_PROBE_RETRY_DELAY: Duration = Duration::from_millis(5);

/// Acquire an exclusive OS lock on `lock_file`.
///
/// Because `inspect_lock` takes a brief shared lock on the guard file, a
/// concurrent `acquire` can observe `WouldBlock` even when `server.lock` is
/// missing, empty, or holds the clean-stopped sentinel. Retry briefly in that
/// case; fail fast when `metadata_path` names an active holder.
fn try_lock_exclusive_with_probe_retry(
    lock_file: &File,
    lock_file_path: &Path,
    metadata_path: &Path,
) -> Result<(), LockError> {
    for attempt in 0..=ACQUIRE_PROBE_RETRY_ATTEMPTS {
        match lock_file.try_lock() {
            Ok(()) => return Ok(()),
            Err(TryLockError::WouldBlock) => {
                let is_transient = match read_metadata_file(metadata_path) {
                    Ok(raw) => raw.trim().is_empty() || is_stopped_sentinel(&raw),
                    Err(err) if err.kind() == std::io::ErrorKind::NotFound => true,
                    Err(_) => false,
                };
                if is_transient && attempt < ACQUIRE_PROBE_RETRY_ATTEMPTS {
                    std::thread::sleep(ACQUIRE_PROBE_RETRY_DELAY);
                    continue;
                }
                return Err(held_lock_error(metadata_path));
            }
            Err(TryLockError::Error(source)) => {
                return Err(LockError::Io {
                    path: lock_file_path.to_path_buf(),
                    source,
                });
            }
        }
    }
    Err(held_lock_error(metadata_path))
}

fn held_lock_error(path: &Path) -> LockError {
    let raw = read_metadata_file(path).unwrap_or_default();
    let detail = match serde_json::from_str::<ServerLockInfo>(&raw) {
        Ok(holder) => format!(
            "another escurel process holds {} (pid={}, url={}, workspaces={:?}); wait for it or run `escurel down` / `escurel status`",
            path.display(),
            holder.pid,
            holder.url,
            holder.workspaces
        ),
        Err(_) => format!(
            "another escurel process holds {}; run `escurel down` or `escurel status`",
            path.display()
        ),
    };
    LockError::Held {
        path: path.to_path_buf(),
        detail,
    }
}

/// On Unix, check whether a pre-upgrade process holds an advisory flock
/// directly on `path` when `<path>.guard` does not exist yet. Keeps the probe
/// lock held until `acquire` finishes locking `<path>.guard` and writing
/// metadata so no legacy process can slip in during the transition.
#[cfg(unix)]
fn check_legacy_unix_lock(path: &Path, guard_path: &Path) -> Result<Option<File>, LockError> {
    if guard_path.exists() {
        return Ok(None);
    }
    let file = match open_guard_file(path, false) {
        Ok(file) => file,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(LockError::Io {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    try_lock_exclusive_with_probe_retry(&file, path, path)?;
    Ok(Some(file))
}

fn lock_guard_path(lock_path: &Path) -> PathBuf {
    let mut guard = lock_path.as_os_str().to_os_string();
    guard.push(".guard");
    PathBuf::from(guard)
}

fn open_guard_file(path: &Path, create: bool) -> std::io::Result<File> {
    let mut opts = OpenOptions::new();
    opts.read(true).write(true).create(create);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        opts.mode(0o600);
    }
    opts.open(path)
}

#[cfg(not(unix))]
const SHARING_RETRY_ATTEMPTS: usize = 10;
#[cfg(not(unix))]
const SHARING_RETRY_DELAY: Duration = Duration::from_millis(10);

#[cfg(not(unix))]
fn is_transient_sharing_error(err: &std::io::Error) -> bool {
    err.kind() == std::io::ErrorKind::PermissionDenied
        || matches!(err.raw_os_error(), Some(5 | 32 | 33))
}

fn read_metadata_file(path: &Path) -> std::io::Result<String> {
    #[cfg(unix)]
    {
        std::fs::read_to_string(path)
    }
    #[cfg(not(unix))]
    {
        let mut attempt = 0;
        loop {
            match std::fs::read_to_string(path) {
                Ok(raw) => return Ok(raw),
                Err(err)
                    if is_transient_sharing_error(&err) && attempt < SHARING_RETRY_ATTEMPTS =>
                {
                    attempt += 1;
                    std::thread::sleep(SHARING_RETRY_DELAY);
                }
                Err(err) => return Err(err),
            }
        }
    }
}

fn write_metadata_file(path: &Path, body: &str) -> std::io::Result<()> {
    // Atomic randomized temp + sync_all + 0600 + cross-platform rename
    // eliminates the 0-byte / partial-write window that caused concurrent
    // `inspect_lock` readers (e.g. `escurel uninstall --yes`) to fail with
    // EOF parse errors. On Windows, retry briefly if an open reader causes a
    // transient sharing/permission/lock error (OS errors 5, 32, 33).
    #[cfg(unix)]
    {
        write_secret_0600(path, body)
    }
    #[cfg(not(unix))]
    {
        let mut attempt = 0;
        loop {
            match write_secret_0600(path, body) {
                Ok(()) => return Ok(()),
                Err(err)
                    if is_transient_sharing_error(&err) && attempt < SHARING_RETRY_ATTEMPTS =>
                {
                    attempt += 1;
                    std::thread::sleep(SHARING_RETRY_DELAY);
                }
                Err(err) => return Err(err),
            }
        }
    }
}

fn write_lock_info(path: &Path, info: &ServerLockInfo) -> std::io::Result<()> {
    let mut body = serde_json::to_string_pretty(info).map_err(std::io::Error::other)?;
    body.push('\n');
    write_metadata_file(path, &body)
}

fn write_stopped_sentinel(path: &Path) -> std::io::Result<()> {
    write_metadata_file(path, STOPPED_LOCK_BODY)
}

fn is_stopped_sentinel(raw: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(raw)
        .ok()
        .and_then(|v| {
            v.get("state")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        })
        .as_deref()
        == Some("stopped")
}

/// Format current UTC time as `YYYY-MM-DDTHH:MM:SSZ` without requiring `chrono`.
pub(crate) fn utc_rfc3339_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let days = (secs / 86_400) as i64;
    let sod = secs % 86_400;
    let hour = sod / 3_600;
    let min = (sod % 3_600) / 60;
    let sec = sod % 60;

    // Howard Hinnant's civil_from_days algorithm (days since 1970-01-01).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}Z")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lock_acquire_contention_update_and_release() {
        let dir = tempfile::TempDir::new().unwrap();
        assert_eq!(inspect_lock(dir.path()).unwrap(), LockState::NotRunning);

        let lock_path = server_lock_path(dir.path());
        let guard_path = lock_guard_path(&lock_path);
        let mut lock =
            LocalInstanceLock::acquire(&lock_path, "http://127.0.0.1:0", &["personal".into()])
                .unwrap();
        lock.update_url("http://127.0.0.1:41234").unwrap();

        // Metadata file remains directly readable while the guard file holds the OS lock.
        let raw = std::fs::read_to_string(&lock_path).unwrap();
        let on_disk: ServerLockInfo = serde_json::from_str(&raw).unwrap();
        assert_eq!(on_disk.pid, std::process::id());
        assert_eq!(on_disk.url, "http://127.0.0.1:41234");
        assert_eq!(on_disk.workspaces, vec!["personal"]);

        let guard_probe = open_guard_file(&guard_path, false).unwrap();
        assert!(
            matches!(guard_probe.try_lock(), Err(TryLockError::WouldBlock)),
            "expected {} to be exclusively locked",
            guard_path.display()
        );
        drop(guard_probe);

        match inspect_lock(dir.path()).unwrap() {
            LockState::Running(info) => {
                assert_eq!(info.pid, std::process::id());
                assert_eq!(info.url, "http://127.0.0.1:41234");
                assert_eq!(info.workspaces, vec!["personal"]);
                assert!(info.started_at.ends_with('Z'));
            }
            other => panic!("expected Running, got {other:?}"),
        }

        let err = LocalInstanceLock::acquire_maintenance(dir.path(), "restore", &[]).unwrap_err();
        match err {
            LockError::Held { detail, .. } => {
                assert!(
                    detail.contains(&std::process::id().to_string()),
                    "Held detail should include holder PID: {detail}"
                );
                assert!(
                    detail.contains("http://127.0.0.1:41234"),
                    "Held detail should include holder URL: {detail}"
                );
            }
            other => panic!("expected LockError::Held, got {other:?}"),
        }

        drop(lock);
        assert_eq!(inspect_lock(dir.path()).unwrap(), LockState::NotRunning);

        // Simulated crash (SIGKILL): unlocked lock file still holding a live PID/URL record.
        let crash_info = ServerLockInfo {
            pid: 99_999,
            url: "http://127.0.0.1:41234".into(),
            workspaces: vec!["personal".into()],
            started_at: utc_rfc3339_now(),
        };
        write_lock_info(&lock_path, &crash_info).unwrap();
        assert_eq!(inspect_lock(dir.path()).unwrap(), LockState::Stale);
    }

    #[test]
    fn inspect_lock_without_guard_file() {
        let dir = tempfile::TempDir::new().unwrap();
        let lock_path = server_lock_path(dir.path());
        assert!(!lock_guard_path(&lock_path).exists());

        let crash_info = ServerLockInfo {
            pid: 99_999,
            url: "http://127.0.0.1:41234".into(),
            workspaces: vec!["personal".into()],
            started_at: utc_rfc3339_now(),
        };
        write_lock_info(&lock_path, &crash_info).unwrap();
        assert_eq!(inspect_lock(dir.path()).unwrap(), LockState::Stale);

        write_stopped_sentinel(&lock_path).unwrap();
        assert_eq!(inspect_lock(dir.path()).unwrap(), LockState::NotRunning);
    }

    #[cfg(unix)]
    #[test]
    fn inspect_and_acquire_honor_legacy_unix_lock_without_guard() {
        let dir = tempfile::TempDir::new().unwrap();
        let lock_path = server_lock_path(dir.path());
        let info = ServerLockInfo {
            pid: std::process::id(),
            url: "http://127.0.0.1:45555".into(),
            workspaces: vec!["personal".into()],
            started_at: utc_rfc3339_now(),
        };
        write_lock_info(&lock_path, &info).unwrap();
        let legacy_file = open_guard_file(&lock_path, false).unwrap();
        legacy_file.try_lock().unwrap();

        match inspect_lock(dir.path()).unwrap() {
            LockState::Running(got) => assert_eq!(got, info),
            other => panic!("expected Running for legacy unix lock, got {other:?}"),
        }

        // Acquiring via either `acquire` or `acquire_maintenance` must refuse
        // while the legacy lock is held and must not create `.guard`.
        for err in [
            LocalInstanceLock::acquire(&lock_path, "http://127.0.0.1:0", &[]).unwrap_err(),
            LocalInstanceLock::acquire_maintenance(dir.path(), "purge", &[]).unwrap_err(),
        ] {
            match err {
                LockError::Held { detail, .. } => {
                    assert!(
                        detail.contains("http://127.0.0.1:45555"),
                        "Held detail should include legacy holder URL: {detail}"
                    );
                }
                other => panic!("expected LockError::Held for legacy unix lock, got {other:?}"),
            }
        }
        assert!(!lock_guard_path(&lock_path).exists());

        let _ = legacy_file.unlock();
        assert_eq!(inspect_lock(dir.path()).unwrap(), LockState::Stale);

        // Once released, `acquire` transitions cleanly to `<path>.guard`.
        let lock = LocalInstanceLock::acquire(&lock_path, "http://127.0.0.1:46666", &[]).unwrap();
        assert!(lock_guard_path(&lock_path).exists());
        drop(lock);
        assert_eq!(inspect_lock(dir.path()).unwrap(), LockState::NotRunning);
    }

    #[test]
    fn inspect_lock_retries_transient_empty_metadata_while_held() {
        let dir = tempfile::TempDir::new().unwrap();
        let lock_path = server_lock_path(dir.path());
        let guard_path = lock_guard_path(&lock_path);

        let guard_file = open_guard_file(&guard_path, true).unwrap();
        guard_file.try_lock().unwrap();
        // Simulate the 0-byte window mid-write (before `STOPPED_LOCK_BODY` lands).
        std::fs::write(&lock_path, "").unwrap();

        let writer_path = lock_path.clone();
        let ready = std::sync::Arc::new(std::sync::Barrier::new(2));
        let ready_writer = std::sync::Arc::clone(&ready);
        let writer = std::thread::spawn(move || {
            ready_writer.wait();
            std::thread::sleep(Duration::from_millis(20));
            write_stopped_sentinel(&writer_path).unwrap();
        });

        ready.wait();
        assert_eq!(inspect_lock(dir.path()).unwrap(), LockState::NotRunning);
        writer.join().unwrap();
        let _ = guard_file.unlock();
    }

    #[test]
    fn inspect_lock_waits_for_metadata_while_guard_is_held_before_lock_file_exists() {
        let dir = tempfile::TempDir::new().unwrap();
        let lock_path = server_lock_path(dir.path());
        let guard_path = lock_guard_path(&lock_path);

        let guard_file = open_guard_file(&guard_path, true).unwrap();
        guard_file.try_lock().unwrap();
        assert!(!lock_path.exists());

        let expected = ServerLockInfo {
            pid: std::process::id(),
            url: "http://127.0.0.1:0".into(),
            workspaces: vec!["personal".into()],
            started_at: utc_rfc3339_now(),
        };
        let writer_info = expected.clone();
        let writer_path = lock_path.clone();
        let ready = std::sync::Arc::new(std::sync::Barrier::new(2));
        let ready_writer = std::sync::Arc::clone(&ready);
        let writer = std::thread::spawn(move || {
            ready_writer.wait();
            std::thread::sleep(Duration::from_millis(40));
            write_lock_info(&writer_path, &writer_info).unwrap();
        });

        ready.wait();
        assert_eq!(
            inspect_lock(dir.path()).unwrap(),
            LockState::Running(expected)
        );
        writer.join().unwrap();
        let _ = guard_file.unlock();
    }

    #[cfg(unix)]
    #[test]
    fn atomic_metadata_write_preserves_0600_and_leaves_no_temp_files() {
        use std::os::unix::fs::PermissionsExt as _;

        let dir = tempfile::TempDir::new().unwrap();
        let lock_path = server_lock_path(dir.path());
        let mut lock =
            LocalInstanceLock::acquire(&lock_path, "http://127.0.0.1:0", &["personal".into()])
                .unwrap();
        lock.update_url("http://127.0.0.1:47777").unwrap();
        drop(lock);

        let mode = std::fs::metadata(&lock_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let guard_mode = std::fs::metadata(lock_guard_path(&lock_path))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(guard_mode, 0o600);

        let mut names: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, vec!["server.lock", "server.lock.guard"]);
    }

    #[test]
    fn concurrent_atomic_updates_and_drops_never_expose_eof() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};

        let dir = tempfile::TempDir::new().unwrap();
        let data_dir = dir.path().to_path_buf();
        let lock_path = server_lock_path(&data_dir);
        let done = Arc::new(AtomicBool::new(false));
        let reader_done = Arc::clone(&done);
        let reader_dir = data_dir.clone();

        let reader = std::thread::spawn(move || {
            let mut reads = 0usize;
            while !reader_done.load(Ordering::Relaxed) {
                match inspect_lock(&reader_dir) {
                    Ok(LockState::Running(_) | LockState::NotRunning | LockState::Stale) => {
                        reads += 1;
                    }
                    Err(err) => panic!("concurrent inspect_lock failed: {err}"),
                }
            }
            reads
        });

        for i in 0..40 {
            let mut lock =
                LocalInstanceLock::acquire(&lock_path, "http://127.0.0.1:0", &["personal".into()])
                    .unwrap();
            lock.update_url(&format!("http://127.0.0.1:{}", 40_000 + i))
                .unwrap();
            drop(lock);
        }

        done.store(true, Ordering::Relaxed);
        let reads = reader.join().unwrap();
        assert!(reads > 0, "reader thread should have probed lock");
    }

    #[test]
    fn maintenance_purpose_and_inspect_maintenance_detect_active_lock() {
        let dir = tempfile::TempDir::new().unwrap();
        assert_eq!(inspect_maintenance(dir.path()).unwrap(), None);

        let server_info = ServerLockInfo {
            pid: 1,
            url: "http://127.0.0.1:8080".to_owned(),
            workspaces: vec!["personal".to_owned()],
            started_at: utc_rfc3339_now(),
        };
        assert_eq!(server_info.maintenance_purpose(), None);

        let empty_maint = ServerLockInfo {
            url: "maintenance://".to_owned(),
            ..server_info.clone()
        };
        assert_eq!(empty_maint.maintenance_purpose(), None);

        let maint_info = ServerLockInfo {
            url: "maintenance://sync-migrate".to_owned(),
            ..server_info
        };
        assert_eq!(maint_info.maintenance_purpose(), Some("sync-migrate"));

        // Normal server lock does not report maintenance.
        let lock_path = server_lock_path(dir.path());
        let server_lock =
            LocalInstanceLock::acquire(&lock_path, "http://127.0.0.1:18420", &["personal".into()])
                .unwrap();
        assert_eq!(inspect_maintenance(dir.path()).unwrap(), None);
        drop(server_lock);

        // Maintenance lock reports active MaintenanceLockStatus with exact wire JSON.
        let maint_lock = LocalInstanceLock::acquire_maintenance(
            dir.path(),
            "sync-migrate",
            &["personal".to_owned()],
        )
        .unwrap();
        let status = inspect_maintenance(dir.path())
            .unwrap()
            .expect("expected active maintenance lock");
        assert!(status.active);
        assert_eq!(status.purpose, "sync-migrate");
        assert_eq!(status.pid, std::process::id());
        assert_eq!(status.url, "maintenance://sync-migrate");
        assert_eq!(status.workspaces, vec!["personal"]);
        let raw = serde_json::to_value(&status).unwrap();
        assert_eq!(raw["active"], serde_json::json!(true));
        assert_eq!(raw["purpose"], serde_json::json!("sync-migrate"));
        assert_eq!(raw["url"], serde_json::json!("maintenance://sync-migrate"));
        drop(maint_lock);

        assert_eq!(inspect_maintenance(dir.path()).unwrap(), None);
    }
}
