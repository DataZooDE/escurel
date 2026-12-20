//! Advisory single-instance `server.lock` acquire and probe helpers.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::fs::create_dir_0700;
use crate::paths::server_lock_path;

/// Metadata written inside `<data_dir>/server.lock`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ServerLockInfo {
    pub pid: u32,
    pub url: String,
    pub workspaces: Vec<String>,
    pub started_at: String,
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
#[derive(Debug)]
pub struct LocalInstanceLock {
    file: File,
    path: PathBuf,
    info: ServerLockInfo,
}

impl LocalInstanceLock {
    /// Acquire an exclusive advisory OS lock on `path` and write initial metadata.
    /// Fails with [`LockError::Held`] if another process already holds the lock.
    pub fn acquire(path: &Path, url: &str, workspaces: &[String]) -> Result<Self, LockError> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            create_dir_0700(parent).map_err(|source| LockError::CreateDir {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        // Open WITHOUT `.truncate(true)` so a losing contender never wipes the
        // active owner's lock metadata before `try_lock()` fails.
        let mut opts = OpenOptions::new();
        opts.read(true).write(true).create(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            opts.mode(0o600);
        }
        let mut file = opts.open(path).map_err(|source| LockError::Io {
            path: path.to_path_buf(),
            source,
        })?;

        match file.try_lock() {
            Ok(()) => {
                let info = ServerLockInfo {
                    pid: std::process::id(),
                    url: url.to_owned(),
                    workspaces: workspaces.to_vec(),
                    started_at: utc_rfc3339_now(),
                };
                write_lock_info(&mut file, &info).map_err(|source| LockError::Io {
                    path: path.to_path_buf(),
                    source,
                })?;
                Ok(Self {
                    file,
                    path: path.to_path_buf(),
                    info,
                })
            }
            Err(TryLockError::WouldBlock) => {
                let mut raw = String::new();
                let _ = file.read_to_string(&mut raw);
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
                Err(LockError::Held {
                    path: path.to_path_buf(),
                    detail,
                })
            }
            Err(TryLockError::Error(source)) => Err(LockError::Io {
                path: path.to_path_buf(),
                source,
            }),
        }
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
        self.info.url = url.to_owned();
        write_lock_info(&mut self.file, &self.info).map_err(|source| LockError::Io {
            path: self.path.clone(),
            source,
        })
    }
}

const STOPPED_LOCK_BODY: &str = "{\n  \"state\": \"stopped\"\n}\n";

impl Drop for LocalInstanceLock {
    fn drop(&mut self) {
        // Overwrite with a clean-stopped sentinel while STILL holding the
        // exclusive flock so `inspect_lock` reports `NotRunning` (not `Stale`)
        // without unlinking the inode (which would open an acquire race).
        let _ = write_stopped_sentinel(&mut self.file);
        let _ = self.file.unlock();
    }
}

/// Probe `<data_dir>/server.lock` without modifying it.
pub fn inspect_lock(data_dir: &Path) -> Result<LockState, LockError> {
    let lock_path = server_lock_path(data_dir);
    if !lock_path.exists() {
        return Ok(LockState::NotRunning);
    }
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&lock_path)
        .map_err(|source| LockError::Io {
            path: lock_path.clone(),
            source,
        })?;
    match file.try_lock() {
        Ok(()) => {
            let mut raw = String::new();
            let _ = file.read_to_string(&mut raw);
            let _ = file.unlock();
            if is_stopped_sentinel(&raw) {
                Ok(LockState::NotRunning)
            } else {
                Ok(LockState::Stale)
            }
        }
        Err(TryLockError::WouldBlock) => {
            let raw = std::fs::read_to_string(&lock_path).map_err(|source| LockError::Io {
                path: lock_path.clone(),
                source,
            })?;
            if is_stopped_sentinel(&raw) {
                // Holder has already written the clean-stopped sentinel and is
                // in the middle of unlocking its advisory flock.
                return Ok(LockState::NotRunning);
            }
            let info: ServerLockInfo =
                serde_json::from_str(&raw).map_err(|source| LockError::Parse {
                    path: lock_path,
                    source,
                })?;
            Ok(LockState::Running(info))
        }
        Err(TryLockError::Error(source)) => Err(LockError::Io {
            path: lock_path,
            source,
        }),
    }
}

fn write_lock_info(file: &mut File, info: &ServerLockInfo) -> std::io::Result<()> {
    let body = serde_json::to_string_pretty(info).map_err(std::io::Error::other)?;
    file.set_len(0)?;
    file.seek(SeekFrom::Start(0))?;
    file.write_all(body.as_bytes())?;
    file.write_all(b"\n")?;
    file.sync_all()
}

fn write_stopped_sentinel(file: &mut File) -> std::io::Result<()> {
    file.set_len(0)?;
    file.seek(SeekFrom::Start(0))?;
    file.write_all(STOPPED_LOCK_BODY.as_bytes())?;
    file.sync_all()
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
fn utc_rfc3339_now() -> String {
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
        let mut lock =
            LocalInstanceLock::acquire(&lock_path, "http://127.0.0.1:0", &["personal".into()])
                .unwrap();
        lock.update_url("http://127.0.0.1:41234").unwrap();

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
        assert!(matches!(err, LockError::Held { .. }));

        drop(lock);
        assert_eq!(inspect_lock(dir.path()).unwrap(), LockState::NotRunning);

        // Simulated crash (SIGKILL): unlocked lock file still holding a live PID/URL record.
        let crash_info = ServerLockInfo {
            pid: 99_999,
            url: "http://127.0.0.1:41234".into(),
            workspaces: vec!["personal".into()],
            started_at: utc_rfc3339_now(),
        };
        let mut crash_file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&lock_path)
            .unwrap();
        write_lock_info(&mut crash_file, &crash_info).unwrap();
        drop(crash_file);
        assert_eq!(inspect_lock(dir.path()).unwrap(), LockState::Stale);
    }
}
