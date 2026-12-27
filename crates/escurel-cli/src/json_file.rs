//! Safe atomic JSON/JSONC read-merge-write helpers for `escurel connect`.
//!
//! Preserves symlinks (dotfiles managers like chezmoi/stow), preserves Unix
//! permissions (such as `0600` on `~/.claude.json`), skips rewriting on no-op
//! merges, and preserves the original `.bak` file across repeated runs.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::{Map, Value};
use tempfile::NamedTempFile;

/// Outcome of a conditional atomic JSON write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonWriteOutcome {
    /// Path to a newly created `.bak` file, or `None` when the target was new,
    /// unchanged, or already had a `.bak` file.
    pub backup_path: Option<PathBuf>,
    /// `true` if the target file was written; `false` if skipped as a no-op.
    pub written: bool,
}

/// Strip JSONC `//` line comments, `/* */` block comments, and trailing commas
/// so real VS Code `settings.json` files with comments can be merged cleanly.
pub fn strip_jsonc(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut no_comments = String::with_capacity(input.len());
    let mut i = 0;
    let mut in_string = false;
    let mut escaped = false;

    while i < chars.len() {
        let ch = chars[i];
        if in_string {
            no_comments.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if ch == '"' {
            in_string = true;
            no_comments.push(ch);
            i += 1;
            continue;
        }
        if ch == '/' && i + 1 < chars.len() {
            if chars[i + 1] == '/' {
                i += 2;
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
                continue;
            }
            if chars[i + 1] == '*' {
                i += 2;
                while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                    i += 1;
                }
                i = (i + 2).min(chars.len());
                continue;
            }
        }
        no_comments.push(ch);
        i += 1;
    }

    // Remove trailing commas before `}` or `]`.
    let nc: Vec<char> = no_comments.chars().collect();
    let mut out = String::with_capacity(nc.len());
    in_string = false;
    escaped = false;
    let mut j = 0;
    while j < nc.len() {
        let ch = nc[j];
        if in_string {
            out.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            j += 1;
            continue;
        }
        if ch == '"' {
            in_string = true;
            out.push(ch);
            j += 1;
            continue;
        }
        if ch == ',' {
            let mut k = j + 1;
            while k < nc.len() && nc[k].is_whitespace() {
                k += 1;
            }
            if k < nc.len() && (nc[k] == '}' || nc[k] == ']') {
                j += 1;
                continue;
            }
        }
        out.push(ch);
        j += 1;
    }
    out
}

/// Read an existing top-level JSON (or optionally JSONC) object from `path`.
///
/// Returns `(Map::new(), false)` when `path` does not exist.
pub fn read_json_object(path: &Path, allow_jsonc: bool) -> Result<(Map<String, Value>, bool)> {
    if !path.exists() {
        return Ok((Map::new(), false));
    }
    let raw = std::fs::read_to_string(path)
        .with_context(|| format!("read existing JSON file {}", path.display()))?;
    if raw.trim().is_empty() {
        return Ok((Map::new(), true));
    }
    let parsed: Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(first_err) => {
            if allow_jsonc {
                serde_json::from_str(&strip_jsonc(&raw))
                    .with_context(|| format!("parse existing JSON/JSONC file {}", path.display()))?
            } else {
                return Err(first_err)
                    .with_context(|| format!("parse existing JSON file {}", path.display()));
            }
        }
    };
    let obj = parsed
        .as_object()
        .cloned()
        .with_context(|| format!("{} must contain a top-level JSON object", path.display()))?;
    Ok((obj, true))
}

/// Follow symlink targets when `path` is a symlink so chezmoi/stow symlinks
/// stay intact across atomic replacement.
pub(crate) fn resolve_write_target(path: &Path) -> Result<PathBuf> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => {
            if path.exists() {
                std::fs::canonicalize(path)
                    .with_context(|| format!("canonicalize symlink target {}", path.display()))
            } else {
                let link = std::fs::read_link(path)
                    .with_context(|| format!("read symlink {}", path.display()))?;
                if link.is_absolute() {
                    Ok(link)
                } else {
                    Ok(path.parent().unwrap_or_else(|| Path::new(".")).join(link))
                }
            }
        }
        Ok(_) => Ok(path.to_path_buf()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(path.to_path_buf()),
        Err(e) => Err(e).with_context(|| format!("inspect {}", path.display())),
    }
}

/// Atomically write `obj` to `path` (following symlinks, preserving permissions,
/// creating a one-time `.bak` if absent, and skipping no-op rewrites).
pub fn backup_and_write_json(
    path: &Path,
    obj: &Map<String, Value>,
    original: Option<&Map<String, Value>>,
) -> Result<JsonWriteOutcome> {
    if let Some(orig) = original
        && orig == obj
    {
        return Ok(JsonWriteOutcome {
            backup_path: None,
            written: false,
        });
    }

    let write_target = resolve_write_target(path)?;
    let parent = write_target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)
        .with_context(|| format!("create directory {}", parent.display()))?;

    let backup_path = if original.is_some() && write_target.exists() {
        let bak = PathBuf::from(format!("{}.bak", path.display()));
        if std::fs::symlink_metadata(&bak).is_err() {
            std::fs::copy(&write_target, &bak)
                .with_context(|| format!("backup {} to {}", path.display(), bak.display()))?;
            Some(bak)
        } else {
            None
        }
    } else {
        None
    };

    let orig_perms = std::fs::metadata(&write_target)
        .ok()
        .map(|m| m.permissions());

    let mut body = serde_json::to_string_pretty(&Value::Object(obj.clone()))
        .context("serialize merged JSON")?;
    body.push('\n');

    let mut tmp = NamedTempFile::new_in(parent)
        .with_context(|| format!("create temp JSON file in {}", parent.display()))?;
    tmp.write_all(body.as_bytes())
        .with_context(|| format!("write temp JSON file in {}", parent.display()))?;
    tmp.flush()
        .with_context(|| format!("flush temp JSON file in {}", parent.display()))?;
    if let Some(perms) = orig_perms {
        tmp.as_file()
            .set_permissions(perms)
            .with_context(|| format!("preserve permissions for {}", write_target.display()))?;
    }
    tmp.as_file()
        .sync_all()
        .with_context(|| format!("sync temp JSON file for {}", write_target.display()))?;
    tmp.persist(&write_target)
        .map_err(|e| e.error)
        .with_context(|| format!("persist {}", write_target.display()))?;

    Ok(JsonWriteOutcome {
        backup_path,
        written: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tempfile::TempDir;

    #[test]
    fn jsonc_stripping_handles_comments_and_trailing_commas() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(
            &path,
            r#"{
                // user comment with https://url
                "editor.fontSize": 14,
                /* block comment */
                "workbench.colorTheme": "Calm",
            }"#,
        )
        .unwrap();

        let (obj, existed) = read_json_object(&path, true).unwrap();
        assert!(existed);
        assert_eq!(obj["editor.fontSize"], 14);
        assert_eq!(obj["workbench.colorTheme"], "Calm");
    }

    #[test]
    fn noop_merge_skips_rewrite_and_second_write_preserves_bak() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("cfg.json");
        let orig = json!({"a": 1}).as_object().unwrap().clone();
        std::fs::write(&path, serde_json::to_string_pretty(&orig).unwrap()).unwrap();

        let noop = backup_and_write_json(&path, &orig, Some(&orig)).unwrap();
        assert!(!noop.written);
        assert!(noop.backup_path.is_none());
        assert!(!dir.path().join("cfg.json.bak").exists());

        let mut first = orig.clone();
        first.insert("b".to_owned(), json!(2));
        let res1 = backup_and_write_json(&path, &first, Some(&orig)).unwrap();
        assert!(res1.written);
        assert_eq!(res1.backup_path, Some(dir.path().join("cfg.json.bak")));

        let mut second = first.clone();
        second.insert("c".to_owned(), json!(3));
        let res2 = backup_and_write_json(&path, &second, Some(&first)).unwrap();
        assert!(res2.written);
        assert!(res2.backup_path.is_none());

        let bak: Value = serde_json::from_str(
            &std::fs::read_to_string(dir.path().join("cfg.json.bak")).unwrap(),
        )
        .unwrap();
        assert_eq!(bak, json!({"a": 1}));
    }
}
