//! Who may WRITE a skill page, and so promote a draft of one (`ESCUREL_SKILL_ADMIN_GROUPS`).
//!
//! A skill page declares a type: its fields, its ACL, its agent, its schedule. The
//! per-instance write ACL ([`crate::Indexer::may_write_page`]) judged instance pages
//! only, so any member who passed the ordinary checks could rewrite a skill with
//! `update_page`, or promote anybody's draft of one. This rule closes that: writing a
//! skill page — directly, or by promoting a draft — needs `escurel:admin` or a group the
//! operator names. Proposing stays open (`create_draft`), so authors can still suggest a
//! change for an administrator to accept.
//!
//! A page is a skill page when its id is under `markdown/skills/`, or when its stored or
//! incoming frontmatter says `kind: skill` (a relabel in either direction is a skill
//! write). The rule is part of the write ACL: `ESCUREL_WRITE_ACL=off` skips it and `log`
//! records a would-be refusal, as for every other write-ACL decision.

use std::collections::BTreeSet;

use escurel_md::PageKind;

use crate::acl::AclCaller;
use crate::{Indexer, IndexerError};

/// The operator's rule for skill-page writes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum SkillWritePolicy {
    /// Only `escurel:admin` (the default: `ESCUREL_SKILL_ADMIN_GROUPS` unset or empty).
    #[default]
    AdminOnly,
    /// `escurel:admin`, or a person in one of these groups (token groups or
    /// `group_members` rows). A machine caller (a run or agent token) is never granted by
    /// a group: a skill change is a person's decision.
    Groups(BTreeSet<String>),
    /// `*`: the earlier behaviour — whoever passes the rest of the write ACL may write.
    Open,
}

impl SkillWritePolicy {
    /// Parse `ESCUREL_SKILL_ADMIN_GROUPS`: empty → [`Self::AdminOnly`], `*` →
    /// [`Self::Open`], else a comma-separated list of group names.
    ///
    /// # Errors
    /// `*` mixed with group names, or a structural group (`public`, `owner`, `admin`) that
    /// would grant nothing, so a typo cannot silently leave the rule admin-only.
    pub fn parse(raw: &str) -> Result<Self, String> {
        let names: Vec<&str> = raw
            .split(',')
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .collect();
        if names.is_empty() {
            return Ok(Self::AdminOnly);
        }
        if names.contains(&"*") {
            return if names.len() == 1 {
                Ok(Self::Open)
            } else {
                Err("`*` (every writer) cannot be combined with group names".to_owned())
            };
        }
        if let Some(reserved) = names
            .iter()
            .find(|n| crate::acl::RESERVED_GROUPS.contains(n))
        {
            return Err(format!(
                "`{reserved}` is a structural group and grants nothing here; name a real group, or \
                 `*` for every writer"
            ));
        }
        Ok(Self::Groups(names.into_iter().map(str::to_owned).collect()))
    }

    /// Who may write, for an error message.
    #[must_use]
    pub fn describe(&self) -> String {
        match self {
            Self::AdminOnly | Self::Open => "`escurel:admin`".to_owned(),
            Self::Groups(groups) => {
                let named = groups
                    .iter()
                    .map(|g| format!("`{g}`"))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("`escurel:admin` or a member of {named}")
            }
        }
    }
}

/// Whether `page_id` is a skill page by its id alone.
#[must_use]
pub fn is_skill_page_id(page_id: &str) -> bool {
    page_id.starts_with("markdown/skills/")
}

macro_rules! skill_level_sql {
    () => {
        "CASE WHEN starts_with(page_id, 'markdown/skills/') THEN 0 \
         WHEN regexp_matches(page_id, '^markdown/base/[^/]+/skills/') THEN 1 ELSE 2 END"
    };
}

/// [`escurel_types::skill_page_level`] of the `page_id` column, for `ORDER BY`. A test holds the
/// two together.
pub(crate) const SKILL_LEVEL_SQL: &str = skill_level_sql!();

/// The rows of `pages` that speak for a skill: its skill pages on the base timeline. A branch's
/// pages are read only where that branch is asked for, and never for an ACL. A page elsewhere that
/// was archived by a write speaks for nothing, as after a rebuild.
pub(crate) const BASE_SKILL_ROWS: &str = concat!(
    "page_type = 'skill' AND scenario IS NULL AND NOT ((",
    skill_level_sql!(),
    ") = 2 AND coalesce(json_extract_string(frontmatter, '$.archived'), '') = 'true')"
);

/// The branch a page belongs to: a `scenario:` that names one. Anything else under that key leaves
/// the page on the base timeline. The index, the place rule and the review gate all read it here.
#[must_use]
pub fn scenario_of(fields: &escurel_md::YamlMapping) -> Option<&str> {
    fields
        .get("scenario")
        .and_then(escurel_md::YamlValue::as_str)
}

/// `ORDER BY` with the page that speaks for its id first.
pub(crate) const SKILL_FIRST_SQL: &str = concat!(skill_level_sql!(), ", page_id");

/// `ORDER BY` with that page last, for a loop in which the later row wins.
pub(crate) const SKILL_LAST_SQL: &str = concat!(skill_level_sql!(), " DESC, page_id DESC");

/// A skill page whose id another page speaks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverriddenSkillPage {
    pub id: String,
    pub page_id: String,
    /// The page that speaks for the id.
    pub by: String,
}

impl Indexer {
    /// Why `content` may not be written at `page_id`. Outside `markdown/skills/` and the packs a
    /// skill page may not add a second declaration of an id; one that is already stored beside
    /// others may be changed while it is the first of them (`skill_page_level`, then page id).
    /// `None` when the write is fine, which includes rewriting a stored page with its own bytes.
    /// `moving_from` names the page a move is taking the content from.
    ///
    /// # Errors
    /// Reading the stored page or the index fails.
    pub async fn skill_place_refusal(
        &self,
        page_id: &str,
        content: &str,
        moving_from: Option<&str>,
    ) -> Result<Option<String>, IndexerError> {
        if escurel_types::defines_skill(page_id) {
            return Ok(None);
        }
        let Some((id, on_branch)) = declared_skill(content) else {
            return Ok(None);
        };
        let stored = self.read_page_markdown(page_id).await?;
        if stored.as_deref() == Some(content) {
            return Ok(None);
        }
        let declared_already = stored.as_deref().is_some_and(|stored| {
            declared_skill(stored).is_some_and(|(stored_id, _)| stored_id == id)
        });
        let other = self.skill_page_ids(&id).await?.into_iter().find(|other| {
            other != page_id
                && Some(other.as_str()) != moving_from
                // A branch's copy of such a page answers only to the pages that define the skill,
                // or it could never be edited beside its own base page.
                && (!on_branch || escurel_types::defines_skill(other))
                && (!declared_already
                    || escurel_types::defines_skill(other)
                    || other.as_str() < page_id)
        });
        Ok(other.map(|other| refusal(page_id, &id, &other)))
    }

    /// Why a batch of writes may not land: two of its members declare one skill id and one of them
    /// lies where a second declaration is refused. Asked before anything lands, so that the batch
    /// lands whole or not at all. Answers the member refused and the reason.
    #[must_use]
    pub fn batch_skill_place_refusal(members: &[(&str, &str)]) -> Option<(String, String)> {
        let declared: Vec<(&str, String)> = members
            .iter()
            .filter_map(|(page_id, content)| Some((*page_id, declared_skill(content)?.0)))
            .collect();
        declared
            .iter()
            .filter(|(page_id, _)| !escurel_types::defines_skill(page_id))
            .find_map(|(page_id, id)| {
                let (other, _) = declared
                    .iter()
                    .find(|(other, other_id)| other != page_id && other_id == id)?;
                Some(((*page_id).to_owned(), refusal(page_id, id, other)))
            })
    }

    /// The skill pages whose id another page speaks for, apart from a pack's page under the
    /// tenant's own, which is what an overlay is for.
    ///
    /// # Errors
    /// The index query fails.
    pub async fn overridden_skill_pages(&self) -> Result<Vec<OverriddenSkillPage>, IndexerError> {
        let rows: Vec<(String, String)> = {
            let conn = self.conn.lock().await;
            let mut stmt = conn.prepare(&format!(
                "SELECT coalesce(json_extract_string(frontmatter, '$.id'), page_id) AS id, page_id \
                 FROM pages WHERE {BASE_SKILL_ROWS} ORDER BY id, {SKILL_FIRST_SQL}"
            ))?;
            let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
            rows.collect::<Result<_, _>>()?
        };
        let mut overridden = Vec::new();
        let mut first: Option<(String, String)> = None;
        for (id, page_id) in rows {
            match &first {
                Some((current, by)) if *current == id => {
                    let level = escurel_types::skill_page_level;
                    if !(level(by) == 0 && level(&page_id) == 1) {
                        overridden.push(OverriddenSkillPage {
                            id,
                            page_id,
                            by: by.clone(),
                        });
                    }
                }
                _ => first = Some((id, page_id)),
            }
        }
        Ok(overridden)
    }

    /// Say at start-up which skill pages lookups pass over, so an operator finds them.
    ///
    /// # Errors
    /// As [`Self::overridden_skill_pages`].
    pub async fn warn_overridden_skill_pages(&self) -> Result<(), IndexerError> {
        for p in self.overridden_skill_pages().await? {
            tracing::warn!(
                tenant = %self.tenant(),
                skill = %p.id,
                page_id = %p.page_id,
                overridden_by = %p.by,
                "another page speaks for this skill id: lookups use it, and an `autonomy:` on any \
                 skill page of its level can still hold writes; move this page's content to \
                 `markdown/skills/<id>.md` or delete it"
            );
        }
        Ok(())
    }

    /// [`Self::skill_place_refusal`] as the error every page write answers.
    pub(crate) async fn check_skill_place(
        &self,
        page_id: &str,
        content: &str,
        moving_from: Option<&str>,
    ) -> Result<(), IndexerError> {
        match self
            .skill_place_refusal(page_id, content, moving_from)
            .await?
        {
            Some(reason) => Err(IndexerError::SkillDefinedElsewhere { reason }),
            None => Ok(()),
        }
    }

    /// Install the operator's skill-page rule. Interior mutability, as for the credential
    /// resolver: the rule belongs to the gateway, and `IndexerHandle::swap` carries it over.
    pub fn set_skill_write_policy(&self, policy: SkillWritePolicy) {
        *self
            .skill_write_policy
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = policy;
    }

    /// The rule in force.
    #[must_use]
    pub fn skill_write_policy(&self) -> SkillWritePolicy {
        self.skill_write_policy
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Whether writing `content` at `page_id` is a skill-page write: the id is under
    /// `markdown/skills/`, or the incoming or the stored page says `kind: skill`.
    ///
    /// # Errors
    /// Reading the stored page fails.
    pub async fn is_skill_page_write(
        &self,
        page_id: &str,
        content: &str,
    ) -> Result<bool, IndexerError> {
        if is_skill_page_id(page_id) || declares_skill(content) {
            return Ok(true);
        }
        Ok(self
            .read_page_markdown(page_id)
            .await?
            .is_some_and(|stored| declares_skill(&stored)))
    }

    /// Whether the skill-page rule refuses `caller` writing `content` at `page_id`.
    /// `false` for every page that is not a skill page, for an admin and under
    /// [`SkillWritePolicy::Open`]. Not the whole write decision: the caller still needs the
    /// rest of [`Indexer::may_write_page`].
    ///
    /// # Errors
    /// Reading the stored page or the caller's groups fails.
    pub async fn skill_page_write_denied(
        &self,
        caller: &AclCaller<'_>,
        page_id: &str,
        content: &str,
    ) -> Result<bool, IndexerError> {
        if caller.is_admin {
            return Ok(false);
        }
        let policy = self.skill_write_policy();
        if policy == SkillWritePolicy::Open || !self.is_skill_page_write(page_id, content).await? {
            return Ok(false);
        }
        let SkillWritePolicy::Groups(allowed) = policy else {
            return Ok(true);
        };
        if caller.is_machine() {
            return Ok(true);
        }
        let groups = self.caller_groups(caller).await?;
        Ok(!allowed.iter().any(|g| groups.contains(g)))
    }
}

/// The refusal of a second declaration of `id` at `page_id`, with the ways out that exist for the
/// page `other` which holds it.
fn refusal(page_id: &str, id: &str, other: &str) -> String {
    let way_out = match escurel_types::skill_page_level(other) {
        0 => format!("Edit `{other}` instead, or give this page another `id:`"),
        1 => "A pack's page is read-only: a curator may override it with a page under \
              `markdown/skills/`, which replaces it whole, so copy `acl`, `fields` and every other \
              key it needs; or give this page another `id:`"
            .to_owned(),
        _ => format!(
            "Edit `{other}` instead, give this page another `id:`, delete or move one of the two, \
             or write the skill at `markdown/skills/{id}.md`"
        ),
    };
    format!(
        "`{page_id}` cannot declare the skill `{id}`: `{other}` declares it, and outside \
         `markdown/skills/` and the packs an id is declared by one page only (the first by page id, \
         where several are stored). {way_out}"
    )
}

/// The `id:` a skill page declares, and whether it is a branch's page. An archived page declares
/// nothing.
fn declared_skill(content: &str) -> Option<(String, bool)> {
    if crate::drafts::content_is_archived(content) {
        return None;
    }
    let page = escurel_md::parse(content).ok()?;
    if page.frontmatter.page_kind != PageKind::Skill {
        return None;
    }
    let fields = &page.frontmatter.fields;
    let id = fields.get("id").and_then(escurel_md::YamlValue::as_str)?;
    Some((id.to_owned(), scenario_of(fields).is_some()))
}

fn declares_skill(content: &str) -> bool {
    escurel_md::parse(content).is_ok_and(|page| page.frontmatter.page_kind == PageKind::Skill)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sql_level_and_the_rust_level_agree() {
        let conn = duckdb::Connection::open_in_memory().unwrap();
        for page_id in [
            "markdown/skills/a.md",
            "markdown/skills/sub/a.md",
            "markdown/base/p/skills/a.md",
            "markdown/base//skills/a.md",
            "markdown/base/p/x/skills/a.md",
            "markdown/base/p/instances/a/b.md",
            "markdown/notes/a.md",
            "skill::a",
        ] {
            let sql = format!("SELECT {SKILL_LEVEL_SQL} FROM (SELECT ? AS page_id)");
            let level: u8 = conn.query_row(&sql, [page_id], |r| r.get(0)).unwrap();
            assert_eq!(level, escurel_types::skill_page_level(page_id), "{page_id}");
        }
    }

    #[test]
    fn parses_the_three_forms_and_refuses_what_would_grant_nothing() {
        assert_eq!(SkillWritePolicy::parse(""), Ok(SkillWritePolicy::AdminOnly));
        assert_eq!(
            SkillWritePolicy::parse(" , "),
            Ok(SkillWritePolicy::AdminOnly)
        );
        assert_eq!(SkillWritePolicy::parse(" * "), Ok(SkillWritePolicy::Open));
        assert_eq!(
            SkillWritePolicy::parse("portfolio:tenant-admin, ops"),
            Ok(SkillWritePolicy::Groups(
                ["ops", "portfolio:tenant-admin"]
                    .into_iter()
                    .map(str::to_owned)
                    .collect()
            ))
        );
        assert!(SkillWritePolicy::parse("*,ops").is_err());
        assert!(SkillWritePolicy::parse("public").is_err());
        assert!(SkillWritePolicy::parse("ops,owner").is_err());
    }

    #[test]
    fn a_skill_page_by_id() {
        assert!(is_skill_page_id("markdown/skills/playbook.md"));
        assert!(!is_skill_page_id("markdown/instances/playbook/a.md"));
    }
}
