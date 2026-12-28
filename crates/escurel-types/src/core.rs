//! Core value objects shared across the wire contract.

use serde::{Deserialize, Serialize};

use crate::null::null_as_default;

/// A skill id is a safe, bounded slug — letters, digits, `_`, `-`, `.`. It is
/// interpolated into page ids (`markdown/skills/<id>.md`) and frontmatter, so
/// the gateway (a workflow's `wf_skill`) and the CLI (`skill import`'s SKILL.md
/// `name`) refuse anything else before it gets there.
#[must_use]
pub fn is_safe_skill_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

/// Which pages declaring one skill id define the skill: the lowest level wins, and within a level
/// the lowest page id. `0` is the tenant's own `markdown/skills/`, `1` a subscribed pack's
/// `markdown/base/<pack>/skills/`, `2` any other path, which counts only for an id no page of the
/// first two declares.
#[must_use]
pub fn skill_page_level(page_id: &str) -> u8 {
    if page_id.starts_with("markdown/skills/") {
        return 0;
    }
    let pack_skill = page_id
        .strip_prefix("markdown/base/")
        .and_then(|rest| rest.split_once('/'))
        .is_some_and(|(pack, path)| !pack.is_empty() && path.starts_with("skills/"));
    if pack_skill { 1 } else { 2 }
}

/// Whether `page_id` is in one of the two places that define a skill ([`skill_page_level`] 0 or 1).
/// A plan is taken only from one of them.
#[must_use]
pub fn defines_skill(page_id: &str) -> bool {
    skill_page_level(page_id) < 2
}

/// A reference to a page. Mirrors the proto `PageRef` /
/// escurel-index `PageRef`. `page_kind` is `"skill"` | `"instance"`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PageRef {
    pub page_id: String,
    pub slug: String,
    pub skill: String,
    pub page_kind: String,
    /// The verified principal behind the page's most recent write (#357),
    /// where the server emits it (`expand`); `None` where it does not, or
    /// for a page last written before the gateway recorded one. Omitted
    /// from the wire when absent, so every other `PageRef` is unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_written_by: Option<String>,
}

/// The parsed components of a wikilink. Each empty-string segment
/// stands in for "absent" (proto3 has no nullable string). The MCP
/// wire may emit an explicit `null` for an absent `anchor` / `version`
/// / `alias`, so those tolerate `null` as the empty default.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct WikilinkParsed {
    #[serde(deserialize_with = "null_as_default")]
    pub skill: String,
    // A bare-skill wikilink (`[[customer]]`) resolves with no `id`
    // segment; the MCP wire emits an explicit `null` there, so tolerate
    // it as the empty default rather than failing the decode.
    #[serde(deserialize_with = "null_as_default")]
    pub id: String,
    #[serde(deserialize_with = "null_as_default")]
    pub anchor: String,
    #[serde(deserialize_with = "null_as_default")]
    pub version: String,
    #[serde(deserialize_with = "null_as_default")]
    pub alias: String,
}
