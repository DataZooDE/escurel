//! Which lane paths are mirrored, and where they live in the remote store.
//!
//! Only an explicit list of instance kinds is mirrored. Skill pages, system
//! pages, branch overlays (`<id>@<branch>.md`), pack layer pages, operation
//! boards, transcripts and every other file stay local. Original files (the
//! retained blobs of document instances of the kinds listed in
//! [`MirrorScope::with_original_kinds`]) are written under `originals/` by
//! the upload step, not by a lane path.

use std::collections::BTreeSet;

const INSTANCES: &str = "markdown/instances/";

/// Folder of the remote store that holds original files.
pub const ORIGINALS_FOLDER: &str = "originals";

/// See the module documentation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MirrorScope {
    kinds: BTreeSet<String>,
    /// Document kinds whose original files go to `originals/`.
    original_kinds: BTreeSet<String>,
}

impl MirrorScope {
    /// Mirror the instances of these kinds (skill ids).
    pub fn new<I, S>(kinds: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            kinds: kinds
                .into_iter()
                .map(Into::into)
                .filter(|k: &String| !k.trim().is_empty())
                .collect(),
            original_kinds: BTreeSet::new(),
        }
    }

    /// Also write the original files of document instances of these kinds
    /// (skill ids) to the remote store, under `originals/`.
    #[must_use]
    pub fn with_original_kinds<I, S>(mut self, kinds: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.original_kinds = kinds
            .into_iter()
            .map(Into::into)
            .map(|k: String| k.trim().to_owned())
            .filter(|k| !k.is_empty())
            .collect();
        self
    }

    /// The kinds whose original files are written to the remote store, sorted.
    pub fn original_kinds(&self) -> impl Iterator<Item = &str> {
        self.original_kinds.iter().map(String::as_str)
    }

    /// `true` when the original file of the instance page `lane_path`
    /// (`markdown/instances/<kind>/<id>.md`) goes to the remote store.
    #[must_use]
    pub fn has_original(&self, lane_path: &str) -> bool {
        lane_path
            .strip_prefix(INSTANCES)
            .and_then(|rest| rest.split_once('/'))
            .is_some_and(|(kind, file)| {
                self.original_kinds.contains(kind)
                    && !file.contains('/')
                    && !file.contains('@')
                    && file.ends_with(".md")
                    && file.len() > ".md".len()
            })
    }

    /// The mirrored kinds, sorted.
    pub fn kinds(&self) -> impl Iterator<Item = &str> {
        self.kinds.iter().map(String::as_str)
    }

    /// The remote path of a mirrored page (`<kind>/<file>.md`), or `None` when
    /// `lane_path` stays local.
    #[must_use]
    pub fn remote_path(&self, lane_path: &str) -> Option<String> {
        let rest = lane_path.strip_prefix(INSTANCES)?;
        let (kind, file) = rest.split_once('/')?;
        if !self.kinds.contains(kind)
            || file.contains('/')
            || file.contains('@')
            || file.starts_with('.')
            || !file.ends_with(".md")
            || file.len() <= ".md".len()
        {
            return None;
        }
        Some(rest.to_owned())
    }

    /// `true` when `lane_path` is a mirrored page.
    #[must_use]
    pub fn is_mirrored(&self, lane_path: &str) -> bool {
        self.remote_path(lane_path).is_some()
    }

    /// `true` when the working copy's sequencing guard must refuse a write of
    /// `lane_path` outside the write sequence of exactly that path: a
    /// mirrored page, and a page in a sub-folder of a mirrored kind
    /// (`markdown/instances/<kind>/sub/x.md`). The indexer treats the latter
    /// as an instance of `<kind>` too, but it has no remote path, so it would
    /// be a local-only page of a mirrored kind: no sequence ever lets it
    /// through (fail closed).
    #[must_use]
    pub fn guards(&self, lane_path: &str) -> bool {
        if self.is_mirrored(lane_path) {
            return true;
        }
        lane_path
            .strip_prefix(INSTANCES)
            .and_then(|rest| rest.split_once('/'))
            .is_some_and(|(kind, file)| self.kinds.contains(kind) && file.contains('/'))
    }

    /// [`Self::guards`] as the predicate of
    /// [`escurel_storage::SequencedLaneStore`].
    #[must_use]
    pub fn lane_guard(&self) -> escurel_storage::sequenced::MirroredPredicate {
        let scope = self.clone();
        std::sync::Arc::new(move |p: &str| scope.guards(p))
    }

    /// The remote path of an original file named `name`: `originals/<name>`,
    /// with characters that remote stores forbid in names replaced by `_`,
    /// leading dots and surrounding blanks dropped, and the name cut to 120
    /// characters (its extension kept).
    #[must_use]
    pub fn original_path(name: &str) -> String {
        let cleaned: String = name
            .chars()
            .map(|c| match c {
                '"' | '*' | ':' | '<' | '>' | '?' | '/' | '\\' | '|' => '_',
                c if c.is_control() => '_',
                c => c,
            })
            .collect();
        let cleaned = cleaned.trim().trim_start_matches('.').trim_end_matches('.');
        let cleaned = if cleaned.trim().is_empty() {
            "file"
        } else {
            cleaned.trim()
        };
        let cleaned = shorten(cleaned, 120);
        format!("{ORIGINALS_FOLDER}/{cleaned}")
    }

    /// The second name tried for an original when `path` is taken by another
    /// file: `<stem> (<first 8 hex digits of its SHA-256>).<ext>`. The same
    /// bytes always get the same second name.
    #[must_use]
    pub fn original_alternative(path: &str, sha256_hex: &str) -> String {
        let short: String = sha256_hex.chars().take(8).collect();
        let (dir, file) = path.rsplit_once('/').unwrap_or(("", path));
        let (stem, ext) = match file.rsplit_once('.') {
            Some((stem, ext)) if !stem.is_empty() && !ext.contains(' ') => (stem, Some(ext)),
            _ => (file, None),
        };
        let name = match ext {
            Some(ext) => format!("{stem} ({short}).{ext}"),
            None => format!("{stem} ({short})"),
        };
        if dir.is_empty() {
            name
        } else {
            format!("{dir}/{name}")
        }
    }

    /// `name` with the usual extension of `content_type` added when it has
    /// none (a title such as `Contract` uploaded as a PDF becomes
    /// `Contract.pdf`), so a person opening the remote folder gets a file
    /// their programs open. A name with an extension is kept.
    #[must_use]
    pub fn original_name(name: &str, content_type: &str) -> String {
        let name = name.trim();
        let has_ext = name.rsplit_once('.').is_some_and(|(stem, ext)| {
            !stem.is_empty()
                && (1..=5).contains(&ext.len())
                && ext.chars().all(|c| c.is_ascii_alphanumeric())
        });
        if has_ext {
            return name.to_owned();
        }
        match extension_of(content_type) {
            Some(ext) => format!("{name}.{ext}"),
            None => name.to_owned(),
        }
    }
}

/// At most `max` characters of `name`, the extension kept.
fn shorten(name: &str, max: usize) -> String {
    if name.chars().count() <= max {
        return name.to_owned();
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) if ext.len() <= 8 && !stem.is_empty() => (stem, Some(ext)),
        _ => (name, None),
    };
    let keep = max.saturating_sub(ext.map_or(0, |e| e.chars().count() + 1));
    let stem: String = stem.chars().take(keep).collect();
    let stem = stem.trim_end();
    match ext {
        Some(ext) => format!("{stem}.{ext}"),
        None => stem.to_owned(),
    }
}

/// The usual file extension of a media type, for the common document,
/// picture and recording types.
fn extension_of(content_type: &str) -> Option<&'static str> {
    let media = content_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    Some(match media.as_str() {
        "application/pdf" => "pdf",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => "docx",
        "application/msword" => "doc",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => "xlsx",
        "application/vnd.ms-excel" => "xls",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" => "pptx",
        "application/vnd.ms-powerpoint" => "ppt",
        "application/vnd.oasis.opendocument.text" => "odt",
        "application/vnd.oasis.opendocument.spreadsheet" => "ods",
        "application/rtf" | "text/rtf" => "rtf",
        "application/json" => "json",
        "application/xml" | "text/xml" => "xml",
        "application/zip" => "zip",
        "text/plain" => "txt",
        "text/markdown" => "md",
        "text/csv" => "csv",
        "text/html" => "html",
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/tiff" => "tiff",
        "image/svg+xml" => "svg",
        "audio/mpeg" => "mp3",
        "audio/wav" | "audio/x-wav" => "wav",
        "audio/mp4" | "audio/x-m4a" => "m4a",
        "audio/ogg" => "ogg",
        "video/mp4" => "mp4",
        "message/rfc822" => "eml",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_listed_instance_kinds_are_mirrored() {
        let s = MirrorScope::new(["customer", "meeting"]);
        assert_eq!(
            s.remote_path("markdown/instances/customer/acme.md")
                .as_deref(),
            Some("customer/acme.md")
        );
        for local in [
            "markdown/skills/customer.md",
            "markdown/instances/note/n1.md",
            "markdown/instances/customer/acme@wip.md",
            "markdown/instances/customer/sub/acme.md",
            "markdown/instances/customer/.md",
            "markdown/instances/customer/acme.md.tmp",
            "markdown/operations/run.md",
            "blobs/abc",
        ] {
            assert!(!s.is_mirrored(local), "{local} must stay local");
        }
        assert!(
            !MirrorScope::new(Vec::<String>::new())
                .is_mirrored("markdown/instances/customer/acme.md")
        );
    }

    #[test]
    fn the_guard_covers_mirrored_pages_and_sub_folders_of_mirrored_kinds() {
        let s = MirrorScope::new(["customer"]);
        for guarded in [
            "markdown/instances/customer/acme.md",
            "markdown/instances/customer/sub/acme.md",
            "markdown/instances/customer/a/b/acme.md",
        ] {
            assert!(s.guards(guarded), "{guarded} must be guarded");
        }
        for free in [
            "markdown/instances/customer/acme@wip.md",
            "markdown/instances/note/sub/n1.md",
            "markdown/skills/customer.md",
            "markdown/instances/customer",
        ] {
            assert!(!s.guards(free), "{free} must not be guarded");
        }
    }

    #[test]
    fn original_names_are_made_safe() {
        assert_eq!(MirrorScope::original_path("a:b?.pdf"), "originals/a_b_.pdf");
        assert_eq!(MirrorScope::original_path("../x.pdf"), "originals/_x.pdf");
        assert_eq!(MirrorScope::original_path(""), "originals/file");
        assert_eq!(MirrorScope::original_path(" . "), "originals/file");
        let long = format!("{}.pdf", "x".repeat(300));
        let p = MirrorScope::original_path(&long);
        assert_eq!(p.len(), "originals/".len() + 120, "{p}");
        assert!(p.ends_with("x.pdf"), "{p}");
    }

    #[test]
    fn the_second_name_of_an_original_carries_its_hash() {
        assert_eq!(
            MirrorScope::original_alternative("originals/Offer.pdf", "abcdef0123456789"),
            "originals/Offer (abcdef01).pdf"
        );
        assert_eq!(
            MirrorScope::original_alternative("originals/Offer", "abcdef0123456789"),
            "originals/Offer (abcdef01)"
        );
    }

    #[test]
    fn a_name_without_an_extension_gets_the_one_of_its_type() {
        assert_eq!(
            MirrorScope::original_name("Contract", "application/pdf"),
            "Contract.pdf"
        );
        assert_eq!(
            MirrorScope::original_name("Contract.PDF", "application/pdf"),
            "Contract.PDF"
        );
        assert_eq!(
            MirrorScope::original_name("Minutes v1.2 final", "text/plain; charset=utf-8"),
            "Minutes v1.2 final.txt"
        );
        assert_eq!(MirrorScope::original_name("blob", "x-unknown/x"), "blob");
    }

    #[test]
    fn originals_are_written_only_for_listed_document_kinds() {
        let s = MirrorScope::new(["customer"]).with_original_kinds(["contract", " "]);
        assert_eq!(s.original_kinds().collect::<Vec<_>>(), ["contract"]);
        assert!(s.has_original("markdown/instances/contract/doc-abc.md"));
        for no in [
            "markdown/instances/customer/doc-abc.md",
            "markdown/instances/contract/sub/doc-abc.md",
            "markdown/instances/contract/doc-abc@b.md",
            "markdown/instances/contract/.md",
        ] {
            assert!(!s.has_original(no), "{no}");
        }
        assert!(!MirrorScope::new(["customer"]).has_original("markdown/instances/contract/d.md"));
    }
}
