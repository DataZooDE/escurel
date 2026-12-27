//! Cross-platform restricted-permission directory creation, randomized temp files,
//! and atomic file replacement.

use std::fs::{File, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};

use rand::RngCore as _;
use sha2::{Digest as _, Sha256};

/// Acquire an exclusive advisory OS lock on the sibling `<path>.guard` file.
///
/// Creates `<path>`'s parent directory (`0700` on Unix) if missing. The returned
/// [`File`] releases the lock on drop; keep it bound for the entire read-modify-write
/// critical section.
pub(crate) fn acquire_guard_lock(path: &Path) -> std::io::Result<(File, PathBuf)> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        create_dir_0700(parent)?;
    }
    let mut guard_os = path.as_os_str().to_owned();
    guard_os.push(".guard");
    let guard_path = PathBuf::from(guard_os);
    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(&guard_path)?;
    file.lock()?;
    Ok((file, guard_path))
}

/// Constant-time byte-slice equality comparison (no early exit on mismatch).
pub(crate) fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    let mut diff = u8::from(a.len() != b.len());
    let max_len = a.len().max(b.len());
    for i in 0..max_len {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        diff |= x ^ y;
    }
    diff == 0
}

/// Lowercase hex-encoded SHA-256 digest of `input`.
pub(crate) fn sha256_hex(input: &str) -> String {
    let digest = Sha256::digest(input.as_bytes());
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Generate `byte_len * 2` lowercase hex characters from `OsRng`.
#[must_use]
pub fn random_hex(byte_len: usize) -> String {
    let mut bytes = vec![0u8; byte_len];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    let mut out = String::with_capacity(byte_len * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Create `path` (recursively if missing) with mode `0o700` on Unix.
pub fn create_dir_0700(path: &Path) -> std::io::Result<()> {
    let mut b = std::fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        b.mode(0o700);
    }
    b.create(path)
}

/// Open a fresh, uniquely named sibling temp file using `create_new(true)`.
///
/// Retries on `AlreadyExists` so concurrent processes never collide and a
/// pre-planted symlink at a predictable `.tmp.<pid>` name cannot hijack writes.
pub fn create_randomized_temp_file(
    dest: &Path,
    mode_0600: bool,
) -> std::io::Result<(File, PathBuf)> {
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let stem = dest
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("escurel");
    let pid = std::process::id();

    for _ in 0..16 {
        let cand = parent.join(format!(".{stem}.{pid}.{}.tmp", random_hex(8)));
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        if mode_0600 {
            use std::os::unix::fs::OpenOptionsExt as _;
            opts.mode(0o600);
        }
        #[cfg(not(unix))]
        let _ = mode_0600;
        match opts.open(&cand) {
            Ok(file) => return Ok((file, cand)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }

    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        format!(
            "failed to allocate unique temp file alongside {}",
            dest.display()
        ),
    ))
}

/// Replace `dst` with `src` atomically on Unix, and via backup-and-rollback on
/// non-Unix targets where `rename` cannot overwrite an existing destination.
pub fn atomic_replace_file(src: &Path, dst: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        std::fs::rename(src, dst)
    }
    #[cfg(not(unix))]
    {
        replace_file_with_backup_fallback(src, dst)
    }
}

#[cfg(not(unix))]
const SHARING_RETRY_ATTEMPTS: usize = 10;
#[cfg(not(unix))]
const SHARING_RETRY_DELAY: std::time::Duration = std::time::Duration::from_millis(10);

#[cfg(not(unix))]
fn is_transient_sharing_error(err: &std::io::Error) -> bool {
    err.kind() == std::io::ErrorKind::PermissionDenied
        || matches!(err.raw_os_error(), Some(5 | 32 | 33))
}

#[cfg(not(unix))]
fn rename_with_sharing_retry(src: &Path, dst: &Path) -> std::io::Result<()> {
    let mut attempt = 0;
    loop {
        match std::fs::rename(src, dst) {
            Ok(()) => return Ok(()),
            Err(err) if is_transient_sharing_error(&err) && attempt < SHARING_RETRY_ATTEMPTS => {
                attempt += 1;
                std::thread::sleep(SHARING_RETRY_DELAY);
            }
            Err(err) => return Err(err),
        }
    }
}

/// Safe overwrite helper for platforms (like Windows) where `std::fs::rename`
/// refuses to overwrite an existing destination file.
pub fn replace_file_with_backup_fallback(src: &Path, dst: &Path) -> std::io::Result<()> {
    #[cfg(not(unix))]
    let first_rename = rename_with_sharing_retry(src, dst);
    #[cfg(unix)]
    let first_rename = std::fs::rename(src, dst);

    match first_rename {
        Ok(()) => Ok(()),
        Err(first_err) if dst.exists() => {
            let parent = dst
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."));
            let stem = dst
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("escurel");
            let backup = parent.join(format!(
                ".{stem}.bak.{}.{}",
                std::process::id(),
                random_hex(6)
            ));
            #[cfg(not(unix))]
            let move_aside = rename_with_sharing_retry(dst, &backup);
            #[cfg(unix)]
            let move_aside = std::fs::rename(dst, &backup);
            move_aside.map_err(|_| first_err)?;

            #[cfg(not(unix))]
            let swap_in = rename_with_sharing_retry(src, dst);
            #[cfg(unix)]
            let swap_in = std::fs::rename(src, dst);
            match swap_in {
                Ok(()) => {
                    let _ = std::fs::remove_file(&backup);
                    Ok(())
                }
                Err(swap_err) => {
                    #[cfg(not(unix))]
                    let _ = rename_with_sharing_retry(&backup, dst);
                    #[cfg(unix)]
                    let _ = std::fs::rename(&backup, dst);
                    Err(swap_err)
                }
            }
        }
        Err(e) => Err(e),
    }
}

/// Write `content` to `path` with `0700` parent directory and `0600` Unix
/// permissions ONLY if `path` does not already exist (atomic create-if-absent
/// via randomized temp file + `hard_link`). Returns `Ok(true)` if created,
/// `Ok(false)` if another process created `path` first.
pub fn write_secret_0600_if_absent(path: &Path, content: &str) -> std::io::Result<bool> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        create_dir_0700(parent)?;
    }
    let (mut file, tmp_path) = create_randomized_temp_file(path, true)?;
    let link_res = (|| -> std::io::Result<bool> {
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
        drop(file);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&tmp_path, std::fs::Permissions::from_mode(0o600))?;
        }
        match std::fs::hard_link(&tmp_path, path) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
            Err(e) => Err(e),
        }
    })();
    let _ = std::fs::remove_file(&tmp_path);
    link_res
}

/// Write `content` to `path` with `0700` parent directory, randomized `create_new`
/// temp file, `0600` Unix permissions, `sync_all`, and atomic replacement.
pub fn write_secret_0600(path: &Path, content: &str) -> std::io::Result<()> {
    write_file_atomic_inner(path, content.as_bytes(), true)
}

/// Write `content` to `path` via a randomized `create_new` temp file, `sync_all`,
/// and cross-platform atomic replacement.
pub fn write_file_atomic(path: &Path, content: &[u8]) -> std::io::Result<()> {
    write_file_atomic_inner(path, content, false)
}

fn write_file_atomic_inner(path: &Path, content: &[u8], secret_0600: bool) -> std::io::Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        create_dir_0700(parent)?;
    }
    let (mut file, tmp_path) = create_randomized_temp_file(path, secret_0600)?;
    let write_res = (|| -> std::io::Result<()> {
        file.write_all(content)?;
        file.sync_all()?;
        drop(file);
        #[cfg(unix)]
        if secret_0600 {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&tmp_path, std::fs::Permissions::from_mode(0o600))?;
        }
        atomic_replace_file(&tmp_path, path)
    })();
    if write_res.is_err() {
        let _ = std::fs::remove_file(&tmp_path);
    }
    write_res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_secret_0600_uses_randomized_temp_and_replaces_existing_file() {
        let dir = tempfile::TempDir::new().unwrap();
        let target = dir.path().join("nested").join("token");
        write_secret_0600(&target, "first-secret\n").unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "first-secret\n");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let dir_mode = std::fs::metadata(target.parent().unwrap())
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            let file_mode = std::fs::metadata(&target).unwrap().permissions().mode() & 0o777;
            assert_eq!(dir_mode, 0o700);
            assert_eq!(file_mode, 0o600);
        }

        // Overwrite existing file via fallback path too.
        let (mut f, tmp) = create_randomized_temp_file(&target, true).unwrap();
        f.write_all(b"second-secret\n").unwrap();
        drop(f);
        replace_file_with_backup_fallback(&tmp, &target).unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "second-secret\n");
    }

    #[test]
    fn backup_fallback_rolls_back_when_src_missing() {
        let dir = tempfile::TempDir::new().unwrap();
        let dst = dir.path().join("config.toml");
        std::fs::write(&dst, "keep = true\n").unwrap();
        let missing_src = dir.path().join("does-not-exist.tmp");
        let err = replace_file_with_backup_fallback(&missing_src, &dst).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
        assert_eq!(std::fs::read_to_string(&dst).unwrap(), "keep = true\n");
    }

    #[test]
    fn atomic_replace_and_write_overwrite_cleanly_without_leftover_bak_files() {
        let dir = tempfile::TempDir::new().unwrap();
        let dst = dir.path().join("config.toml");
        for i in 0..5 {
            let src = dir.path().join(format!("src-{i}.tmp"));
            std::fs::write(&src, format!("version = {i}\n")).unwrap();
            atomic_replace_file(&src, &dst).unwrap();
            assert_eq!(
                std::fs::read_to_string(&dst).unwrap(),
                format!("version = {i}\n")
            );
            write_file_atomic(&dst, format!("atomic = {i}\n").as_bytes()).unwrap();
            assert_eq!(
                std::fs::read_to_string(&dst).unwrap(),
                format!("atomic = {i}\n")
            );
        }
        let entries: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, vec!["config.toml".to_owned()]);
    }
}
