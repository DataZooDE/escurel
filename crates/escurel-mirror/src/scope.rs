//! Which lane paths are mirrored, and where they live in the remote store.
//!
//! Only an explicit list of instance kinds is mirrored. Skill pages, system
//! pages, branch overlays (`<id>@<branch>.md`), pack layer pages, operation
//! boards, transcripts and every other file stay local. Original files are
//! mirrored under `originals/` by the upload step, not by a lane path.

use std::collections::BTreeSet;

const INSTANCES: &str = "markdown/instances/";

/// Folder of the remote store that holds original files.
pub const ORIGINALS_FOLDER: &str = "originals";

/// See the module documentation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MirrorScope {
    kinds: BTreeSet<String>,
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
        }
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

    /// The remote path of an original file named `name`: `originals/<name>`,
    /// with characters that remote stores forbid in names replaced by `_`.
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
        let cleaned = cleaned.trim().trim_start_matches('.');
        let cleaned = if cleaned.is_empty() { "file" } else { cleaned };
        format!("{ORIGINALS_FOLDER}/{cleaned}")
    }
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
    fn original_names_are_made_safe() {
        assert_eq!(MirrorScope::original_path("a:b?.pdf"), "originals/a_b_.pdf");
        assert_eq!(MirrorScope::original_path("../x.pdf"), "originals/_x.pdf");
        assert_eq!(MirrorScope::original_path(""), "originals/file");
    }
}
