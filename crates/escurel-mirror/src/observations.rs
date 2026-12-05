//! Saved versions of remote files that nobody accepted yet.
//!
//! Observations live in the mirror's own directory
//! (`<tenant>/mirror/observations/`), **outside `markdown/**`**, so they are
//! never listed, indexed, searched or read by a rebuild. One directory per
//! page (named by a hash of the page id, with the page id in a file beside the
//! versions), one file per remote version.

use std::path::{Path, PathBuf};

use escurel_storage::StoreError;

/// See the module documentation.
pub struct Observations {
    root: PathBuf,
}

/// One saved version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observation {
    pub page_id: String,
    pub version: String,
    pub path: PathBuf,
}

fn page_dir_name(page_id: &str) -> String {
    escurel_storage::remote::sha256_hex(page_id.as_bytes())[..32].to_owned()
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

    /// Save `body` as the observed `version` of `page_id`. Idempotent.
    ///
    /// # Errors
    ///
    /// The file cannot be written.
    pub fn save(
        &self,
        page_id: &str,
        version: &str,
        body: &[u8],
    ) -> Result<Observation, StoreError> {
        let dir = self.root.join(page_dir_name(page_id));
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("page_id"), page_id)?;
        let path = dir.join(version_file_name(version));
        if !path.exists() {
            let tmp = path.with_extension("tmp");
            std::fs::write(&tmp, body)?;
            std::fs::rename(&tmp, &path)?;
        }
        Ok(Observation {
            page_id: page_id.to_owned(),
            version: version.to_owned(),
            path,
        })
    }

    /// The saved bytes of `version` of `page_id`, if any.
    ///
    /// # Errors
    ///
    /// The file exists but cannot be read.
    pub fn load(&self, page_id: &str, version: &str) -> Result<Option<Vec<u8>>, StoreError> {
        let path = self
            .root
            .join(page_dir_name(page_id))
            .join(version_file_name(version));
        match std::fs::read(path) {
            Ok(b) => Ok(Some(b)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// How many versions of `page_id` are saved.
    #[must_use]
    pub fn count(&self, page_id: &str) -> usize {
        std::fs::read_dir(self.root.join(page_dir_name(page_id))).map_or(0, |d| {
            d.flatten().filter(|e| e.file_name() != "page_id").count()
        })
    }
}
