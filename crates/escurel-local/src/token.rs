//! Local shared bearer token management (`0600` file, `0700` parent directory,
//! constant-time verification).

use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::fs::{create_dir_0700, random_hex, write_secret_0600};

/// Errors returned while loading or generating a [`LocalBearerToken`].
#[derive(Debug, Error)]
pub enum TokenError {
    #[error("failed to read local bearer token at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("local bearer token file {path} must not be empty")]
    Empty { path: PathBuf },
    #[error("local bearer token path {path} must not be a symlink")]
    Symlink { path: PathBuf },
    #[error(
        "local bearer token file {path} has insecure permissions {mode:04o}; expected 0600 (no group/other access)"
    )]
    InsecureFilePermissions { path: PathBuf, mode: u32 },
    #[error(
        "local bearer token parent directory {path} is group/world-writable ({mode:04o}); expected 0700"
    )]
    InsecureParentPermissions { path: PathBuf, mode: u32 },
}

/// Local shared bearer token loaded from a `0600` file (auto-generated if
/// using the default path and absent).
#[derive(Clone)]
pub struct LocalBearerToken {
    token: String,
}

impl std::fmt::Debug for LocalBearerToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LocalBearerToken([REDACTED])")
    }
}

/// Generate a 32-byte (64-hex-char) cryptographic bearer token from `OsRng`.
#[must_use]
pub fn generate_hex_token() -> String {
    random_hex(32)
}

impl LocalBearerToken {
    /// Load an explicit token file (must exist, be non-empty, and satisfy `0600`/`0700`
    /// permissions on Unix) or load/create the default `<data_dir>/token` file.
    pub fn load_or_generate(
        explicit_path: Option<&Path>,
        default_path: &Path,
    ) -> Result<Self, TokenError> {
        if let Some(path) = explicit_path {
            return Self::read_existing(path);
        }
        if default_path.exists() {
            return Self::read_existing(default_path);
        }
        if let Some(parent) = default_path.parent().filter(|p| !p.as_os_str().is_empty()) {
            create_dir_0700(parent).map_err(|source| TokenError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
            verify_parent_dir_0700(parent)?;
        }
        let generated = generate_hex_token();
        write_secret_0600(default_path, &format!("{generated}\n")).map_err(|source| {
            TokenError::Io {
                path: default_path.to_path_buf(),
                source,
            }
        })?;
        Ok(Self { token: generated })
    }

    /// Return the raw token string (intended for CLI client callers).
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.token
    }

    fn read_existing(path: &Path) -> Result<Self, TokenError> {
        verify_token_permissions(path)?;
        let raw = std::fs::read_to_string(path).map_err(|source| TokenError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(TokenError::Empty {
                path: path.to_path_buf(),
            });
        }
        Ok(Self {
            token: trimmed.to_owned(),
        })
    }

    /// Constant-time token verification.
    #[must_use]
    pub fn verify(&self, candidate: &str) -> bool {
        ct_eq(candidate.as_bytes(), self.token.as_bytes())
    }
}

fn verify_parent_dir_0700(parent: &Path) -> Result<(), TokenError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let meta = std::fs::symlink_metadata(parent).map_err(|source| TokenError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
        let mode = meta.permissions().mode() & 0o777;
        // Refuse group/world-writable directories (e.g. /tmp or 0775) where another user
        // could swap the 0600 token file.
        if mode & 0o022 != 0 {
            return Err(TokenError::InsecureParentPermissions {
                path: parent.to_path_buf(),
                mode,
            });
        }
    }
    #[cfg(not(unix))]
    let _ = parent;
    Ok(())
}

/// Verify that `path` is not a symlink and has `0600` file / safe parent dir permissions on Unix.
pub fn verify_token_permissions(path: &Path) -> Result<(), TokenError> {
    let meta = std::fs::symlink_metadata(path).map_err(|source| TokenError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    if meta.file_type().is_symlink() {
        return Err(TokenError::Symlink {
            path: path.to_path_buf(),
        });
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            verify_parent_dir_0700(parent)?;
        }
        let mode = meta.permissions().mode() & 0o777;
        if mode & 0o077 != 0 {
            return Err(TokenError::InsecureFilePermissions {
                path: path.to_path_buf(),
                mode,
            });
        }
    }
    Ok(())
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    let mut diff = u8::from(a.len() != b.len());
    let max_len = a.len().max(b.len());
    for i in 0..max_len {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constant_time_token_verify_rejects_prefix_and_mismatch() {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("token");
        let tok = LocalBearerToken::load_or_generate(None, &path).unwrap();
        assert!(path.exists());
        let saved = std::fs::read_to_string(&path).unwrap();
        let trimmed = saved.trim();
        assert_eq!(trimmed.len(), 64);
        assert!(tok.verify(trimmed));
        assert!(!tok.verify(&trimmed[..63]));
        assert!(!tok.verify(&format!("{trimmed}0")));
        assert!(!tok.verify(""));
    }

    #[cfg(unix)]
    #[test]
    fn load_or_generate_rejects_0644_token_and_0755_parent_dir() {
        use std::os::unix::fs::PermissionsExt as _;

        let tmp = tempfile::TempDir::new().unwrap();
        let secure_dir = tmp.path().join("secure");
        create_dir_0700(&secure_dir).unwrap();
        let tok_file = secure_dir.join("token");
        std::fs::write(&tok_file, "secret-token-value\n").unwrap();
        std::fs::set_permissions(&tok_file, std::fs::Permissions::from_mode(0o644)).unwrap();

        let err = LocalBearerToken::load_or_generate(Some(&tok_file), &tok_file).unwrap_err();
        assert!(
            matches!(err, TokenError::InsecureFilePermissions { .. }),
            "expected InsecureFilePermissions, got {err:?}"
        );

        // Fix file mode to 0600, loosen parent dir to 0775 -> rejected.
        std::fs::set_permissions(&tok_file, std::fs::Permissions::from_mode(0o600)).unwrap();
        std::fs::set_permissions(&secure_dir, std::fs::Permissions::from_mode(0o775)).unwrap();
        let err_dir = LocalBearerToken::load_or_generate(None, &tok_file).unwrap_err();
        assert!(
            matches!(err_dir, TokenError::InsecureParentPermissions { .. }),
            "expected InsecureParentPermissions, got {err_dir:?}"
        );
    }
}
