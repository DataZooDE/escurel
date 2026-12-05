//! Saved versions of remote files that nobody accepted yet.
//!
//! Observations live in the mirror's own directory
//! (`<tenant>/mirror/observations/`), **outside `markdown/**`**, so they are
//! never listed, indexed, searched or read by a rebuild. One directory per
//! page and remote file (named by a hash of the page id and the remote file
//! id, with the page id in a file beside the versions), one file per remote
//! version. Keyed by the remote file id because version ids restart for a
//! file that was deleted and created again: version `1` of the new file is
//! not version `1` of the old one.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Makes the temporary names of one process unique.
static SAVE_SEQ: AtomicU64 = AtomicU64::new(0);

/// See the module documentation.
pub struct Observations {
    root: PathBuf,
}

/// One saved version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observation {
    pub page_id: String,
    pub remote_id: String,
    pub version: String,
    pub path: PathBuf,
}

fn file_dir_name(page_id: &str, remote_id: &str) -> String {
    let key = format!("{page_id}\0{remote_id}");
    escurel_storage::remote::sha256_hex(key.as_bytes())[..32].to_owned()
}

/// A remote version id as a file name: anything but `[A-Za-z0-9._-]` becomes
/// `_`, and the hash of the original keeps two ids apart that clean to the
/// same text.
fn version_file_name(version: &str) -> String {
    let clean: String = version
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .take(64)
        .collect();
    let tag = &escurel_storage::remote::sha256_hex(version.as_bytes())[..12];
    format!("{clean}-{tag}")
}

impl Observations {
    pub(crate) fn new(root: PathBuf) -> Self {
        Self { root }
    }

    /// The directory that holds every observation.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Save `body` as the observed `version` of the remote file `remote_id`
    /// of `page_id`. Idempotent. The bytes go to a temporary of a unique name
    /// first (created with `create_new`), then are renamed into place, so two
    /// saves never write one temporary.
    ///
    /// # Errors
    ///
    /// The file cannot be written.
    pub fn save(
        &self,
        page_id: &str,
        remote_id: &str,
        version: &str,
        body: &[u8],
    ) -> std::io::Result<Observation> {
        let dir = self.root.join(file_dir_name(page_id, remote_id));
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("page_id"), page_id)?;
        let path = dir.join(version_file_name(version));
        if !path.exists() {
            let tmp = write_temp(&dir, body)?;
            if let Err(e) = std::fs::rename(&tmp, &path) {
                let _ = std::fs::remove_file(&tmp);
                return Err(e);
            }
        }
        Ok(Observation {
            page_id: page_id.to_owned(),
            remote_id: remote_id.to_owned(),
            version: version.to_owned(),
            path,
        })
    }

    /// The saved bytes of `version` of `page_id`, if any.
    ///
    /// # Errors
    ///
    /// The file exists but cannot be read.
    pub fn load(
        &self,
        page_id: &str,
        remote_id: &str,
        version: &str,
    ) -> std::io::Result<Option<Vec<u8>>> {
        let path = self
            .root
            .join(file_dir_name(page_id, remote_id))
            .join(version_file_name(version));
        match std::fs::read(path) {
            Ok(b) => Ok(Some(b)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// How many versions of the remote file `remote_id` of `page_id` are
    /// saved.
    #[must_use]
    pub fn count(&self, page_id: &str, remote_id: &str) -> usize {
        std::fs::read_dir(self.root.join(file_dir_name(page_id, remote_id))).map_or(0, |d| {
            d.flatten()
                .filter(|e| e.file_name() != "page_id" && !is_temp(&e.file_name()))
                .count()
        })
    }
}

const TEMP_SUFFIX: &str = ".obs.tmp";

fn is_temp(name: &std::ffi::OsStr) -> bool {
    name.to_string_lossy().ends_with(TEMP_SUFFIX)
}

/// A complete private temporary in `dir`, named uniquely (process id and a
/// counter) and created with `create_new`, like the lane store's own
/// temporaries.
fn write_temp(dir: &Path, body: &[u8]) -> std::io::Result<PathBuf> {
    loop {
        let tmp = dir.join(format!(
            ".{}-{}{TEMP_SUFFIX}",
            std::process::id(),
            SAVE_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let mut file = match std::fs::File::create_new(&tmp) {
            Ok(f) => f,
            // Left behind by an earlier process with the same id.
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        if let Err(e) = file.write_all(body).and_then(|()| file.flush()) {
            drop(file);
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        return Ok(tmp);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recreated_remote_file_does_not_reuse_the_old_file_s_versions() {
        let dir = tempfile::tempdir().unwrap();
        let o = Observations::new(dir.path().to_path_buf());
        o.save("p.md", "file-a", "1", b"old file").unwrap();
        o.save("p.md", "file-b", "1", b"new file").unwrap();
        assert_eq!(
            o.load("p.md", "file-b", "1").unwrap().as_deref(),
            Some(&b"new file"[..])
        );
        assert_eq!(
            o.load("p.md", "file-a", "1").unwrap().as_deref(),
            Some(&b"old file"[..])
        );
        assert_eq!(o.count("p.md", "file-b"), 1);
    }

    #[test]
    fn versions_that_share_a_prefix_up_to_a_dot_keep_their_own_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let o = Arc::new(Observations::new(dir.path().to_path_buf()));
        let threads: Vec<_> = (0..8)
            .map(|i| {
                let o = Arc::clone(&o);
                std::thread::spawn(move || {
                    let version = format!("1.{i}");
                    o.save("p.md", "f", &version, version.as_bytes()).unwrap();
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        for i in 0..8 {
            let version = format!("1.{i}");
            assert_eq!(
                o.load("p.md", "f", &version).unwrap().as_deref(),
                Some(version.as_bytes())
            );
        }
        assert_eq!(o.count("p.md", "f"), 8, "no temporary is left behind");
    }

    use std::sync::Arc;
}
