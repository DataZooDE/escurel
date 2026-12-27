//! Shared sync-conflict filename grammar used across `escurel-mirror` and
//! `escurel-server`'s local folder watcher.
//!
//! Recognizes:
//! - Escurel peer conflicts: `<stem>.conflict-<device>-<ts>[-<attempt>].<ext>`
//! - Syncthing conflicts: `<stem>.sync-conflict-<date>-<time>[-<dev>].<ext>`
//! - Dropbox conflicted copies: `<stem> (... conflicted copy ...).<ext>`
//! - Google Drive duplicates: `<stem> (<digits>).<ext>` (with base sibling)
//! - OneDrive machine-suffix copies: `<stem>-<hostname>.<ext>` (with base sibling)

use std::collections::BTreeSet;

/// Classification of a detected conflict copy filename.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ConflictKind {
    Escurel,
    OneDrive,
    GoogleDrive,
    Dropbox,
    Syncthing,
}

impl ConflictKind {
    /// Canonical wire string emitted in `/readyz` (`WatchConflict::kind`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Escurel => "escurel_conflict",
            Self::OneDrive => "onedrive",
            Self::GoogleDrive => "google_drive",
            Self::Dropbox => "dropbox",
            Self::Syncthing => "syncthing",
        }
    }
}

/// Match result returned by [`classify_conflict`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictMatch {
    pub kind: ConflictKind,
    /// Relative path of the canonical base file when present in `all_paths`
    /// (or always `Some` for patterns that require a base sibling).
    pub base_path: Option<String>,
}

/// Split a slash-normalized relative path into `(dir, stem, ext)`.
#[must_use]
pub fn split_dir_stem_ext(rel_path: &str) -> (&str, &str, &str) {
    let (dir, file) = match rel_path.rsplit_once('/') {
        Some((d, f)) => (d, f),
        None => ("", rel_path),
    };
    let (stem, ext) = match file.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, e),
        _ => (file, ""),
    };
    (dir, stem, ext)
}

/// Join `(dir, stem, ext)` back into a slash-normalized relative path.
#[must_use]
pub fn join_dir_file(dir: &str, stem: &str, ext: &str) -> String {
    let file = if ext.is_empty() {
        stem.to_owned()
    } else {
        format!("{stem}.{ext}")
    };
    if dir.is_empty() {
        file
    } else {
        format!("{dir}/{file}")
    }
}

/// Sanitize an arbitrary `device_id` into a lowercase filename-safe segment.
#[must_use]
pub fn sanitize_device_segment(device_id: &str) -> String {
    let mut out = String::with_capacity(device_id.len());
    let mut prev_dash = false;
    for ch in device_id.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() || lower == '_' {
            out.push(lower);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_end_matches('-');
    if trimmed.is_empty() {
        "device".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Construct `<base>.conflict-<device>-<ts>.md` (or `-<attempt>.md` for retries).
#[must_use]
pub fn make_conflict_remote_path(
    remote_path: &str,
    device_seg: &str,
    ts_ms: i64,
    attempt: usize,
) -> Option<String> {
    let base = remote_path.strip_suffix(".md")?;
    if attempt == 0 {
        Some(format!("{base}.conflict-{device_seg}-{ts_ms}.md"))
    } else {
        Some(format!("{base}.conflict-{device_seg}-{ts_ms}-{attempt}.md"))
    }
}

fn is_ascii_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn extract_conflict_device(rest: &str) -> &str {
    let Some((before_last, last)) = rest.rsplit_once('-') else {
        return rest;
    };
    if before_last.is_empty() || !is_ascii_digits(last) {
        return rest;
    }
    if let Some((prefix, ts)) = before_last.rsplit_once('-')
        && !prefix.is_empty()
        && is_ascii_digits(ts)
        && (ts.len() >= 5 || (last.len() <= 3 && ts.len() >= 2))
    {
        return prefix;
    }
    before_last
}

/// Parse an Escurel `.conflict-<device>-<ts>[-<attempt>].md` remote path into
/// `(base_remote_path, device)`.
#[must_use]
pub fn parse_conflict_remote_path(remote_path: &str) -> Option<(String, String)> {
    let without_ext = remote_path.strip_suffix(".md")?;
    let (dir, stem) = match without_ext.rsplit_once('/') {
        Some((d, s)) => (Some(d), s),
        None => (None, without_ext),
    };
    let (base_stem, rest) = stem.split_once(".conflict-")?;
    if base_stem.is_empty() || rest.is_empty() {
        return None;
    }
    let base_remote_path = match dir {
        Some(d) => format!("{d}/{base_stem}.md"),
        None => format!("{base_stem}.md"),
    };
    let device = extract_conflict_device(rest);
    Some((base_remote_path, device.to_owned()))
}

fn is_editorial_or_version_tag(tag: &str) -> bool {
    let lower = tag.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "draft"
            | "final"
            | "wip"
            | "old"
            | "new"
            | "copy"
            | "backup"
            | "bak"
            | "archive"
            | "archived"
            | "template"
            | "summary"
            | "outline"
            | "overview"
            | "notes"
            | "note"
            | "readme"
            | "index"
            | "todo"
            | "changelog"
            | "appendix"
            | "edit"
            | "edited"
            | "review"
            | "reviewed"
            | "en"
            | "de"
            | "fr"
            | "es"
            | "it"
            | "pt"
            | "nl"
            | "ja"
            | "zh"
            | "ko"
            | "ru"
    ) {
        return true;
    }
    for prefix in ["v", "rev", "part", "ch"] {
        if let Some(rest) = lower.strip_prefix(prefix)
            && is_ascii_digits(rest)
        {
            return true;
        }
    }
    false
}

fn is_known_device_keyword(lower: &str) -> bool {
    matches!(
        lower,
        "pc" | "mac"
            | "imac"
            | "mbp"
            | "macbook"
            | "laptop"
            | "desktop"
            | "workstation"
            | "notebook"
            | "surface"
            | "thinkpad"
            | "server"
            | "client"
            | "ipad"
            | "iphone"
    )
}

fn is_onedrive_hostname_suffix(suffix: &str) -> bool {
    if suffix.is_empty() || !suffix.chars().any(|c| c.is_ascii_alphabetic()) {
        return false;
    }
    let parts: Vec<&str> = suffix.split('-').filter(|p| !p.is_empty()).collect();
    if parts.is_empty()
        || parts
            .iter()
            .all(|p| is_editorial_or_version_tag(p) || is_ascii_digits(p))
    {
        return false;
    }
    let has_upper = suffix.chars().any(|c| c.is_ascii_uppercase());
    let has_digit = suffix.chars().any(|c| c.is_ascii_digit());
    let has_device_kw = parts
        .iter()
        .any(|p| is_known_device_keyword(&p.to_ascii_lowercase()));
    has_upper || has_digit || has_device_kw
}

/// Classify a relative file path against known sibling paths in the same folder.
#[must_use]
pub fn classify_conflict(rel_path: &str, all_paths: &BTreeSet<String>) -> Option<ConflictMatch> {
    let (dir, stem, ext) = split_dir_stem_ext(rel_path);

    // 1. Escurel peer/local conflict pattern: `<stem>.conflict-<device>-<ts>[-<attempt>].<ext>`
    if let Some((base_stem, rest)) = stem.split_once(".conflict-")
        && !base_stem.is_empty()
        && !rest.is_empty()
    {
        let candidate = join_dir_file(dir, base_stem, ext);
        let base_path = all_paths.contains(&candidate).then_some(candidate);
        return Some(ConflictMatch {
            kind: ConflictKind::Escurel,
            base_path,
        });
    }

    // 2. Syncthing conflict pattern: `<stem>.sync-conflict-<date>-<time>-<dev>.<ext>`
    if let Some((base_stem, rest)) = stem.split_once(".sync-conflict-")
        && !base_stem.is_empty()
        && !rest.is_empty()
    {
        let candidate = join_dir_file(dir, base_stem, ext);
        let base_path = all_paths.contains(&candidate).then_some(candidate);
        return Some(ConflictMatch {
            kind: ConflictKind::Syncthing,
            base_path,
        });
    }

    // 3. Dropbox conflicted copy & Google Drive duplicate: `<stem> (...).<ext>`
    if stem.ends_with(')')
        && let Some(open_idx) = stem.rfind(" (")
    {
        let inner = &stem[open_idx + 2..stem.len() - 1];
        if inner.to_ascii_lowercase().contains("conflicted copy") {
            let base_stem = stem[..open_idx].trim_end();
            if !base_stem.is_empty() {
                let candidate = join_dir_file(dir, base_stem, ext);
                let base_path = all_paths.contains(&candidate).then_some(candidate);
                return Some(ConflictMatch {
                    kind: ConflictKind::Dropbox,
                    base_path,
                });
            }
        }
        if is_ascii_digits(inner) {
            let base_stem = &stem[..open_idx];
            if !base_stem.is_empty() {
                let candidate = join_dir_file(dir, base_stem, ext);
                if all_paths.contains(&candidate) {
                    return Some(ConflictMatch {
                        kind: ConflictKind::GoogleDrive,
                        base_path: Some(candidate),
                    });
                }
            }
        }
    }

    // 4. OneDrive conflict pattern: `<stem>-<hostname>.<ext>` alongside `<stem>.<ext>`
    for (idx, _) in stem.rmatch_indices('-') {
        let prefix = &stem[..idx];
        let suffix = &stem[idx + 1..];
        if prefix.is_empty() || !is_onedrive_hostname_suffix(suffix) {
            continue;
        }
        let candidate = join_dir_file(dir, prefix, ext);
        if all_paths.contains(&candidate) {
            return Some(ConflictMatch {
                kind: ConflictKind::OneDrive,
                base_path: Some(candidate),
            });
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_conflict_remote_path_handles_retries_non_numeric_and_hyphenated_devices() {
        let dev = sanitize_device_segment("Alice's MacBook Pro");
        assert_eq!(dev, "alice-s-macbook-pro");

        let attempt0 =
            make_conflict_remote_path("projects/q4-roadmap.md", &dev, 1_700_000_000_000, 0)
                .unwrap();
        assert_eq!(
            parse_conflict_remote_path(&attempt0),
            Some((
                "projects/q4-roadmap.md".to_owned(),
                "alice-s-macbook-pro".to_owned()
            ))
        );

        let attempt2 =
            make_conflict_remote_path("projects/q4-roadmap.md", &dev, 1_700_000_000_000, 2)
                .unwrap();
        assert_eq!(
            attempt2,
            "projects/q4-roadmap.conflict-alice-s-macbook-pro-1700000000000-2.md"
        );
        assert_eq!(
            parse_conflict_remote_path(&attempt2),
            Some((
                "projects/q4-roadmap.md".to_owned(),
                "alice-s-macbook-pro".to_owned()
            ))
        );

        // Device id ending with `-1`.
        let mac1 =
            make_conflict_remote_path("notes/doc.md", "mac-1", 1_700_000_000_000, 0).unwrap();
        assert_eq!(
            parse_conflict_remote_path(&mac1),
            Some(("notes/doc.md".to_owned(), "mac-1".to_owned()))
        );
        let mac1_retry =
            make_conflict_remote_path("notes/doc.md", "mac-1", 1_700_000_000_000, 4).unwrap();
        assert_eq!(
            parse_conflict_remote_path(&mac1_retry),
            Some(("notes/doc.md".to_owned(), "mac-1".to_owned()))
        );

        // Non-numeric tail must not be stripped.
        assert_eq!(
            parse_conflict_remote_path("notes/doc.conflict-dev-abc.md"),
            Some(("notes/doc.md".to_owned(), "dev-abc".to_owned()))
        );
    }

    #[test]
    fn classify_conflict_supports_syncthing_and_avoids_onedrive_false_positives() {
        let paths: BTreeSet<String> = [
            "roadmap.md",
            "roadmap-draft.md",
            "roadmap-Draft.md",
            "roadmap-v2.md",
            "roadmap-en.md",
            "roadmap-MacBook.md",
            "orphan-MacBook.md",
            "notes.sync-conflict-20261219-143022-ABCDEFG.md",
            "notes.md",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();

        assert_eq!(classify_conflict("roadmap-draft.md", &paths), None);
        assert_eq!(classify_conflict("roadmap-Draft.md", &paths), None);
        assert_eq!(classify_conflict("roadmap-v2.md", &paths), None);
        assert_eq!(classify_conflict("roadmap-en.md", &paths), None);
        // Missing base sibling `orphan.md` -> not classified as OneDrive conflict.
        assert_eq!(classify_conflict("orphan-MacBook.md", &paths), None);

        assert_eq!(
            classify_conflict("roadmap-MacBook.md", &paths),
            Some(ConflictMatch {
                kind: ConflictKind::OneDrive,
                base_path: Some("roadmap.md".to_owned()),
            })
        );
        assert_eq!(
            classify_conflict("notes.sync-conflict-20261219-143022-ABCDEFG.md", &paths),
            Some(ConflictMatch {
                kind: ConflictKind::Syncthing,
                base_path: Some("notes.md".to_owned()),
            })
        );
    }
}
