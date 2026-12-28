//! Dry-run authoring validation.
//!
//! [`Indexer::validate`] runs the same frontmatter + wikilink
//! checks the live write path ([`Indexer::update_page`]) performs
//! *before* committing — but writes nothing to DuckDB or the
//! LaneStore. It is the engine behind the `validate` agent tool
//! (`docs/contract/agent-interface.md §5`): the authoring-feedback
//! channel that lets an agent see what the indexer would say about
//! a draft without paying for the commit.
//!
//! The v1 check set, kept honest (only checks actually implemented
//! here appear in the output):
//!
//! - **frontmatter parses** as a valid YAML mapping with a
//!   `type:` of `skill` / `instance`. A parse failure is a single
//!   `error`-severity issue with code `frontmatter_parse`.
//! - **required_frontmatter keys present.** When the draft's
//!   `skill:` resolves to a skill page in the index that declares
//!   `required_frontmatter`, every declared key must appear in the
//!   draft's frontmatter; each missing key is an `error` issue with
//!   code `frontmatter_required_key_missing`, located at
//!   `frontmatter.<key>`.
//! - **wikilink syntax parses.** A typed wikilink whose `id`
//!   segment is empty (e.g. `[[customer::]]`) is a `warning` issue
//!   with code `wikilink_parse`.
//! - **referenced skills exist.** Every typed outbound wikilink
//!   `[[<skill>::...]]` whose `<skill>` is not an indexed skill
//!   page is an `error` issue with code `unknown_skill`.
//! - **`params:` is declarable.** On a SKILL page, a `params:` block
//!   that is neither a sequence nor a mapping — or an entry with no
//!   `name:` — is an `error` issue with code
//!   `frontmatter_params_malformed`; a `kind:` outside the renderable
//!   set is a `warning` with code `frontmatter_param_kind_unknown`.

use std::collections::{HashMap, HashSet};

use escurel_md::wikilink::{WikilinkParsed, parse_wikilinks};
use escurel_md::{PageKind, YamlMapping, YamlValue, parse};

use crate::{Indexer, IndexerError};

/// Severity of a validation [`Issue`]. An `error` rejects a live
/// write; a `warning` commits but is surfaced in the response.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

impl Severity {
    /// Wire string per `docs/spec/protocol.md §Issue`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
        }
    }
}

/// One validation finding. Shape mirrors `docs/spec/protocol.md
/// §Issue` (`severity` / `code` / `location` / `message` /
/// optional `suggestion`); the `validate`, `update_page`, and
/// `apply_op` tools all share it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub severity: Severity,
    /// Stable machine code, e.g. `unknown_skill`,
    /// `frontmatter_required_key_missing`.
    pub code: String,
    /// Stable rule family, a second name for the same finding (e.g.
    /// `field_enum_invalid`, `field_date_invalid`). `code` is unchanged and
    /// stays the identifier existing clients match on; `family` is one
    /// vocabulary for the field-check rules so a client can switch on it
    /// without learning each code. `None` for findings outside that
    /// vocabulary. See [`family_for_code`].
    pub family: Option<String>,
    /// Where in the draft, e.g. `frontmatter.name` or `frontmatter`.
    pub location: String,
    pub message: String,
    pub suggestion: Option<String>,
}

impl Issue {
    pub(crate) fn error(
        code: &str,
        location: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            severity: Severity::Error,
            code: code.to_owned(),
            family: family_for_code(code).map(str::to_owned),
            location: location.into(),
            message: message.into(),
            suggestion: None,
        }
    }

    pub(crate) fn warning(
        code: &str,
        location: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            severity: Severity::Warning,
            code: code.to_owned(),
            family: family_for_code(code).map(str::to_owned),
            location: location.into(),
            message: message.into(),
            suggestion: None,
        }
    }

    /// Override the family derived from the code, where one code covers
    /// several families (`frontmatter_field_type` is `field_date_invalid`
    /// for a date).
    #[must_use]
    pub(crate) fn with_family(mut self, family: &str) -> Self {
        self.family = Some(family.to_owned());
        self
    }

    /// Attach the `suggestion` field. Worth doing where the fix is a closed
    /// set the author can be handed verbatim.
    #[must_use]
    pub(crate) fn with_suggestion(mut self, suggestion: impl Into<String>) -> Self {
        self.suggestion = Some(suggestion.into());
        self
    }
}

/// The stable family of a field-check or relation/identity rule code, or
/// `None` when the code is outside that vocabulary. Additive: the code is
/// never rewritten. A code that is already the family name maps to itself.
#[must_use]
pub fn family_for_code(code: &str) -> Option<&'static str> {
    Some(match code {
        "frontmatter_enum_value" => "field_enum_invalid",
        "frontmatter_field_type" => "field_type_invalid",
        "frontmatter_field_range" => "field_range_invalid",
        "frontmatter_required_key_missing" | "frontmatter_required_key_missing_strict" => {
            "field_required_missing"
        }
        "field_required_when" => "field_required_when",
        "field_blank" => "field_blank",
        "field_max_items" => "field_max_items",
        "field_immutable" => "field_immutable",
        "instance_immutable" => "instance_immutable",
        "instance_frozen" => "instance_frozen",
        "instance_protected" => "instance_protected",
        "identity_duplicate" => "identity_duplicate",
        "relation_invalid" => "relation_invalid",
        "relation_unresolved" => "relation_unresolved",
        "relation_cycle" => "relation_cycle",
        _ => return None,
    })
}

/// A skill whose `backend.source.connector` is one the gateway refuses (MySQL / MariaDB: no test, no
/// timeouts, never DNS-pinned). An error, so the page is not stored: a source nobody can attach should not
/// look configured.
fn check_connector(page_kind: PageKind, fields: &YamlMapping) -> Option<Issue> {
    if page_kind != PageKind::Skill {
        return None;
    }
    let connector = fields
        .get("backend")?
        .as_mapping()?
        .get("source")?
        .as_mapping()?
        .get("connector")?
        .as_str()?;
    crate::backend::is_unsupported_connector(connector).then(|| {
        Issue::error(
            "connector_not_supported",
            "frontmatter.backend.source.connector",
            format!(
                "connector `{connector}` is not supported: MySQL / MariaDB is not tested and is refused; \
                 use postgres, sqlite or a REST/MCP endpoint"
            ),
        )
        .with_suggestion("connector: postgres | sqlite | json_dir | parquet_dir | erpl")
    })
}

/// Keys of the `backend:` block that a skill page put beside it instead (#861).
/// The binding reads them only inside `backend:`, so at the top level they were
/// dropped without a word: the lab's sql_view search had no columns for weeks.
const BACKEND_ONLY_KEYS: &[&str] = &["search_text", "project", "projection_limit"];

fn check_misplaced_backend_keys(page_kind: PageKind, fields: &YamlMapping) -> Vec<Issue> {
    if page_kind != PageKind::Skill {
        return Vec::new();
    }
    let is_sql_view = fields
        .get("backend")
        .and_then(YamlValue::as_mapping)
        .and_then(|b| b.get("kind"))
        .and_then(YamlValue::as_str)
        == Some("sql_view");
    if !is_sql_view {
        return Vec::new();
    }
    BACKEND_ONLY_KEYS
        .iter()
        .filter(|k| fields.contains_key(**k))
        .map(|k| {
            Issue::error(
                "misplaced_backend_key",
                format!("frontmatter.{k}"),
                format!(
                    "`{k}` belongs under `backend:`; beside it, the sql_view binding ignores it"
                ),
            )
            .with_suggestion(format!("backend:\n  kind: sql_view\n  source: …\n  {k}: …"))
        })
        .collect()
}

/// The `escurel-` skill-id prefix is reserved for the skills escurel ships
/// (#857, v2026.11.21): consumers hide every id under it as a system skill.
fn check_reserved_skill_id(page_kind: PageKind, fields: &YamlMapping) -> Option<Issue> {
    if page_kind != PageKind::Skill {
        return None;
    }
    let id = fields.get("id")?.as_str()?;
    let reserved = id.starts_with(crate::system_skills::SYSTEM_SKILL_PREFIX)
        && !crate::system_skills::SYSTEM_SKILLS
            .iter()
            .any(|s| s.id == id);
    reserved.then(|| {
        Issue::error(
            "skill_id_reserved",
            "frontmatter.id",
            format!(
                "skill id `{id}` is under the `{}` prefix, which is reserved for escurel's system skills",
                crate::system_skills::SYSTEM_SKILL_PREFIX
            ),
        )
        .with_suggestion("choose an id without the `escurel-` prefix")
    })
}

/// The `autonomy:` check (heron#5 / CR-1), on SKILL pages only.
///
/// Scoped to skill pages because that is where the key is declared: the
/// policy belongs to the skill, and every write derived from it inherits it.
/// On an instance page `autonomy:` remains ordinary free-form frontmatter;
/// narrowing it there would be a behaviour change for pages that predate the
/// key rather than a check.
///
/// Silence on ABSENCE is load-bearing: a skill that declares no policy is not
/// making a mistake, it is declining to declare — and the consumer's own
/// fail-closed default (review) already covers that. The finding fires only
/// when an author reached for the key and missed, which is the one case
/// nothing else in the system can see.
/// The longest `summary:` the workbench renders in a skill list (workbench
/// backend P2-7). Longer belongs in the body.
pub const SUMMARY_MAX_CHARS: usize = 200;

/// The harness adapters a skill may name (`harness:`): the runner's own list,
/// so a name outside it is a lint finding here and a refused run there.
pub use escurel_types::harness::KNOWN_HARNESSES;

/// `summary:` on a skill page (workbench backend P2-7): absent is a
/// warning (the workbench falls back to `description`), over
/// [`SUMMARY_MAX_CHARS`] is an error.
fn check_summary(page_kind: PageKind, fields: &YamlMapping) -> Option<Issue> {
    if page_kind != PageKind::Skill {
        return None;
    }
    let text = fields
        .get("summary")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    match text {
        None => Some(
            Issue::warning(
                "summary_missing",
                "frontmatter.summary",
                "a skill declares a one-line `summary:` for skill lists (the workbench \
                 shows `description` until it does)",
            )
            .with_suggestion("add `summary: <one line, under 200 characters>`"),
        ),
        Some(s) if s.chars().count() > SUMMARY_MAX_CHARS => Some(Issue::error(
            "summary_too_long",
            "frontmatter.summary",
            format!(
                "`summary:` is {} characters; at most {SUMMARY_MAX_CHARS} (the rest belongs in the body)",
                s.chars().count()
            ),
        )),
        Some(_) => None,
    }
}

/// `harness:` on a skill page names an adapter the runner has.
fn check_harness(page_kind: PageKind, fields: &YamlMapping) -> Option<Issue> {
    if page_kind != PageKind::Skill {
        return None;
    }
    let raw = fields.get("harness")?;
    let suggestion = format!("use one of: {}", KNOWN_HARNESSES.join(" | "));
    match raw.as_str().map(str::trim) {
        Some(name) if KNOWN_HARNESSES.contains(&name) => None,
        Some(name) => Some(
            Issue::error(
                "harness_unknown",
                "frontmatter.harness",
                format!("`harness: {name}` names no harness adapter"),
            )
            .with_suggestion(suggestion),
        ),
        None => Some(
            Issue::error(
                "harness_unknown",
                "frontmatter.harness",
                "`harness:` must be a string naming the adapter",
            )
            .with_suggestion(suggestion),
        ),
    }
}

/// `model:` on a skill page is a model id string. The set of models is the
/// runner's (`ESCUREL_RUNNER_MODEL_ALLOW`), so only the shape is checked here.
fn check_model(page_kind: PageKind, fields: &YamlMapping) -> Option<Issue> {
    if page_kind != PageKind::Skill {
        return None;
    }
    let raw = fields.get("model")?;
    match raw.as_str().map(str::trim) {
        Some(name) if !name.is_empty() => None,
        _ => Some(
            Issue::error(
                "model_invalid",
                "frontmatter.model",
                "`model:` must be a non-empty string naming the model id",
            )
            .with_suggestion("e.g. `model: gemini-3.8-flash`, within ESCUREL_RUNNER_MODEL_ALLOW"),
        ),
    }
}

/// `thinking:` on a skill page names a canonical thinking level
/// (`low` | `medium` | `high` | `max`).
fn check_thinking(page_kind: PageKind, fields: &YamlMapping) -> Option<Issue> {
    if page_kind != PageKind::Skill {
        return None;
    }
    let raw = fields.get("thinking")?;
    let suggestion = "use one of: low | medium | high | max";
    match raw.as_str().map(str::trim) {
        Some(level) if escurel_types::runtime::ThinkingLevel::parse(level).is_some() => None,
        Some(level) => Some(
            Issue::error(
                "thinking_invalid",
                "frontmatter.thinking",
                format!("`thinking: {level}` is not a recognised thinking level"),
            )
            .with_suggestion(suggestion),
        ),
        None => Some(
            Issue::error(
                "thinking_invalid",
                "frontmatter.thinking",
                "`thinking:` must be a string naming the thinking level",
            )
            .with_suggestion(suggestion),
        ),
    }
}

/// `schedule:` and `schedule_budget:` on a skill page (#819). Both are ERRORS when malformed: the
/// runner fires what the page says, so a schedule it cannot read must not be written. The grammar is
/// [`escurel_types::schedule::CronSchedule`]'s, the one the runner parses with.
fn check_schedule(page_kind: PageKind, fields: &YamlMapping) -> Vec<Issue> {
    let mut issues = Vec::new();
    if page_kind != PageKind::Skill {
        return issues;
    }
    if let Some(raw) = fields.get("schedule") {
        let suggestion = "a 5- or 6-field cron expression, optionally zoned: \
                          `schedule: \"CRON_TZ=Europe/Berlin 15 7 * * 1-5\"` (UTC when unzoned)";
        let err = match raw.as_str() {
            Some(expr) => escurel_types::schedule::CronSchedule::parse(expr)
                .err()
                .map(|e| format!("`schedule: {expr}`: {e}")),
            None => Some("`schedule:` must be a string".to_owned()),
        };
        if let Some(msg) = err {
            issues.push(
                Issue::error("schedule_invalid", "frontmatter.schedule", msg)
                    .with_suggestion(suggestion),
            );
        }
    }
    if let Some(raw) = fields.get("schedule_budget") {
        let invalid = || {
            Issue::error(
                "schedule_budget_invalid",
                "frontmatter.schedule_budget",
                "`schedule_budget:` is a map with a positive integer `runs_per_day`",
            )
            .with_suggestion("write `schedule_budget: {runs_per_day: 5}`")
        };
        match raw.as_mapping() {
            None => issues.push(invalid()),
            Some(map) => {
                let count = map
                    .get("runs_per_day")
                    .and_then(YamlValue::as_u64)
                    .and_then(|n| u32::try_from(n).ok());
                if count.is_none_or(|n| n == 0) {
                    issues.push(invalid());
                }
                for key in map.keys() {
                    if key.as_str() != Some("runs_per_day") {
                        issues.push(Issue::warning(
                            "schedule_budget_invalid",
                            "frontmatter.schedule_budget",
                            format!(
                                "`schedule_budget` has no key `{}`; it is ignored",
                                yaml_key(key)
                            ),
                        ));
                    }
                }
            }
        }
        if fields.get("schedule").is_none() && fields.get("schedule_webhook").is_none() {
            issues.push(Issue::warning(
                "schedule_budget_invalid",
                "frontmatter.schedule_budget",
                "`schedule_budget:` without a `schedule:` caps nothing",
            ));
        }
    }
    // #827: the opt-in a signed `POST /hooks/schedule/<skill>` needs. Anything but a boolean is an
    // error, so `"yes"` is not read as a silent "no".
    if let Some(raw) = fields.get("schedule_webhook")
        && raw.as_bool().is_none()
    {
        issues.push(
            Issue::error(
                "schedule_webhook_invalid",
                "frontmatter.schedule_webhook",
                "`schedule_webhook:` is `true` or `false`",
            )
            .with_suggestion(
                "write `schedule_webhook: true` to let a signed webhook fire this skill",
            ),
        );
    }
    issues
}

fn yaml_key(key: &YamlValue) -> String {
    key.as_str()
        .map_or_else(|| format!("{key:?}"), str::to_owned)
}

/// The roles a skill may declare (`role:`), as a knowledge tree sorts and icons them.
pub const SKILL_ROLES: [&str; 4] = ["record", "process", "report", "helper"];

/// `folder:` on a skill page: a `/`-separated path of slugs (`sales/orders`). A malformed one is an
/// error: a tree cannot place the skill.
fn check_folder(page_kind: PageKind, fields: &YamlMapping) -> Option<Issue> {
    if page_kind != PageKind::Skill {
        return None;
    }
    let raw = fields.get("folder")?;
    let suggestion = "a `/`-separated path of lowercase slugs, e.g. `folder: sales/orders`";
    let Some(path) = raw.as_str().map(str::trim) else {
        return Some(
            Issue::error(
                "folder_invalid",
                "frontmatter.folder",
                "`folder:` must be a string path",
            )
            .with_suggestion(suggestion),
        );
    };
    if path.is_empty() || !path.split('/').all(is_action_slug) {
        return Some(
            Issue::error(
                "folder_invalid",
                "frontmatter.folder",
                format!("`folder: {path}` is not a `/`-separated path of lowercase slugs (letters, digits, `-`, `_`)"),
            )
            .with_suggestion(suggestion),
        );
    }
    None
}

/// `role:` on a skill page: one of [`SKILL_ROLES`].
fn check_role(page_kind: PageKind, fields: &YamlMapping) -> Option<Issue> {
    if page_kind != PageKind::Skill {
        return None;
    }
    let raw = fields.get("role")?;
    match raw.as_str().map(str::trim) {
        Some(role) if SKILL_ROLES.contains(&role) => None,
        other => Some(
            Issue::error(
                "role_unknown",
                "frontmatter.role",
                format!(
                    "`role: {}` is not a skill role",
                    other.unwrap_or("<not a string>")
                ),
            )
            .with_suggestion(format!("use one of: {}", SKILL_ROLES.join(" | "))),
        ),
    }
}

/// Overview is a presentation hint: malformed declarations warn, but never refuse a skill write.
fn check_overview(page_kind: PageKind, fields: &YamlMapping) -> Vec<Issue> {
    if page_kind != PageKind::Skill {
        return Vec::new();
    }
    let Some(raw) = fields.get("overview") else {
        return Vec::new();
    };
    let Some(map) = raw.as_mapping() else {
        return vec![Issue::warning(
            "overview_invalid",
            "frontmatter.overview",
            "`overview:` must be a mapping",
        )];
    };
    let mut issues = Vec::new();
    match map.get("tile").and_then(YamlValue::as_str) {
        Some(title) if !title.trim().is_empty() && title.chars().count() <= 60 => {}
        _ => issues.push(Issue::warning(
            "overview_tile_invalid",
            "frontmatter.overview.tile",
            "`tile:` must be a non-empty title of at most 60 characters",
        )),
    }
    let declared = |name: &str| {
        fields.get("fields").is_some_and(|f| {
            f.as_mapping().is_some_and(|m| m.contains_key(name))
                || f.as_sequence().is_some_and(|s| {
                    s.iter().any(|v| {
                        v.as_mapping()
                            .and_then(|m| m.get("name"))
                            .and_then(YamlValue::as_str)
                            == Some(name)
                    })
                })
        }) || fields
            .get("backend")
            .and_then(YamlValue::as_mapping)
            .and_then(|b| b.get("filterable"))
            .is_some_and(|raw| {
                raw.as_str() == Some(name)
                    || raw.as_sequence().is_some_and(|s| {
                        s.iter().any(|v| {
                            v.as_str() == Some(name)
                                || v.as_mapping()
                                    .and_then(|m| m.get("field"))
                                    .and_then(YamlValue::as_str)
                                    == Some(name)
                        })
                    })
            })
    };
    match map.get("status_field").and_then(YamlValue::as_str) {
        Some(name) if declared(name) => {}
        _ => issues.push(Issue::warning(
            "overview_status_field_unknown",
            "frontmatter.overview.status_field",
            "`status_field:` must name a declared field or filterable backend column",
        )),
    }
    if !map
        .get("delayed_when")
        .and_then(YamlValue::as_sequence)
        .is_some_and(|s| {
            !s.is_empty()
                && s.iter()
                    .all(|v| v.is_string() || v.is_number() || v.is_bool())
        })
    {
        issues.push(Issue::warning(
            "overview_delayed_when_invalid",
            "frontmatter.overview.delayed_when",
            "`delayed_when:` must be a non-empty list of scalars",
        ));
    }
    issues
}

/// Whether `s` is an ISO-8601 duration such as `P90D`, `P1Y2M`, `PT36H` or `P1W`.
fn is_iso_duration(s: &str) -> bool {
    let Some(rest) = s.strip_prefix('P') else {
        return false;
    };
    if rest.is_empty() {
        return false;
    }
    let (date_part, time_part) = match rest.split_once('T') {
        Some((d, t)) => (d, Some(t)),
        None => (rest, None),
    };
    let units = |part: &str, allowed: &str| -> bool {
        let mut digits = 0;
        let mut seen = 0;
        for c in part.chars() {
            if c.is_ascii_digit() {
                digits += 1;
            } else if allowed.contains(c) && digits > 0 {
                digits = 0;
                seen += 1;
            } else {
                return false;
            }
        }
        digits == 0 && (seen > 0 || part.is_empty())
    };
    if !units(date_part, "YMWD") {
        return false;
    }
    match time_part {
        Some(t) => !t.is_empty() && units(t, "HMS"),
        None => !date_part.is_empty(),
    }
}

/// The OKF keys on a SKILL page (`tags`, `generated`, `verified`, `stale_after`, `sources`): all
/// optional, and a malformed one is a WARNING, never an error. Unknown keys are never looked at.
/// (`title`, `resource` and `status` are free text; `status` keeps whatever meaning the skill gives it.)
fn check_okf_keys(page_kind: PageKind, fields: &YamlMapping) -> Vec<Issue> {
    let mut issues = Vec::new();
    if page_kind != PageKind::Skill {
        return issues;
    }
    let warn = |code: &str, key: &str, msg: String, suggestion: &str| {
        Issue::warning(code, format!("frontmatter.{key}"), msg).with_suggestion(suggestion)
    };
    if let Some(v) = fields.get("tags") {
        let ok = v
            .as_sequence()
            .is_some_and(|seq| seq.iter().all(|t| t.as_str().is_some()));
        if !ok {
            issues.push(warn(
                "tags_invalid",
                "tags",
                "`tags:` is a list of strings".to_owned(),
                "write `tags: [sales, sap]`",
            ));
        }
    }
    if let Some(v) = fields.get("sources") {
        let ok = v.as_sequence().is_some_and(|seq| {
            seq.iter()
                .all(|t| t.as_str().is_some() || t.as_mapping().is_some())
        });
        if !ok {
            issues.push(warn(
                "sources_invalid",
                "sources",
                "`sources:` is a list (of links or `{title, url}` entries)".to_owned(),
                "write `sources: [https://example.com/doc]`",
            ));
        }
    }
    for key in ["generated", "verified"] {
        if let Some(v) = fields.get(key) {
            let ok = v
                .as_str()
                .map(str::trim)
                .is_some_and(|t| is_date(t) || is_datetime(t));
            if !ok {
                issues.push(warn(
                    &format!("{key}_invalid"),
                    key,
                    format!("`{key}:` is a date (`YYYY-MM-DD`) or an RFC 3339 timestamp"),
                    "e.g. `2026-10-01T10:00:00Z`",
                ));
            }
        }
    }
    if let Some(v) = fields.get("stale_after") {
        let ok = v
            .as_str()
            .map(str::trim)
            .is_some_and(|t| is_date(t) || is_datetime(t) || is_iso_duration(t));
        if !ok {
            issues.push(warn(
                "stale_after_invalid",
                "stale_after",
                "`stale_after:` is an RFC 3339 instant or an ISO-8601 duration".to_owned(),
                "e.g. `2027-01-01T00:00:00Z` or `P90D`",
            ));
        }
    }
    issues
}

/// `chat:` on a SKILL page (governed chat agent, FR-M4): a map whose only key
/// is `page_bound`, a boolean. Malformed is an ERROR — the chat ACL reads a
/// real `true` and nothing else, so `page_bound: "true"` would silently leave
/// page chat off. An unknown sub-key is a warning (a future key, or a typo).
fn check_chat_keys(page_kind: PageKind, fields: &YamlMapping) -> Vec<Issue> {
    let mut issues = Vec::new();
    let Some(chat) = fields.get("chat").filter(|_| page_kind == PageKind::Skill) else {
        return issues;
    };
    let invalid = || {
        Issue::error(
            "chat_invalid",
            "frontmatter.chat",
            "`chat:` is a map with a boolean `page_bound`",
        )
        .with_suggestion("write `chat: {page_bound: true}`")
    };
    let Some(map) = chat.as_mapping() else {
        issues.push(invalid());
        return issues;
    };
    for (key, value) in map {
        match key.as_str() {
            Some("page_bound") if value.as_bool().is_some() => {}
            Some("page_bound") => issues.push(invalid()),
            other => issues.push(
                Issue::warning(
                    "chat_unknown_key",
                    format!("frontmatter.chat.{}", other.unwrap_or("?")),
                    "`chat:` knows only `page_bound`",
                )
                .with_suggestion("remove the key, or check its spelling"),
            ),
        }
    }
    issues
}

/// `requires: {harness, labels}` on a SKILL page (#818). An ERROR: a
/// malformed requirement is satisfied by no runner, so the skill's work would
/// sit in the inbox unclaimed with nobody told why.
///
/// `requires.harness` only ROUTES: it picks a runner that offers the harness,
/// while the run itself uses the skill's `harness:` (or the runner's default).
/// A skill naming two different ones would route to a runner with one and run
/// on the other, so that is a warning.
fn check_requires(page_kind: PageKind, fields: &YamlMapping) -> Vec<Issue> {
    let Some(raw) = fields
        .get("requires")
        .filter(|_| page_kind == PageKind::Skill)
    else {
        return Vec::new();
    };
    let json = serde_json::to_value(raw).unwrap_or_default();
    match escurel_types::runtime::Requires::parse(&json) {
        Ok(r) => {
            let runs_on = fields.get("harness").and_then(|h| h.as_str());
            match (r.harness.as_deref(), runs_on) {
                (Some(routed), Some(runs)) if routed != runs => vec![
                    Issue::warning(
                        "requires_harness_mismatch",
                        "frontmatter.requires.harness",
                        format!(
                            "`requires.harness: {routed}` routes to a runner offering {routed}, \
                             but the run uses `harness: {runs}`; `requires.harness` never selects \
                             the harness"
                        ),
                    )
                    .with_suggestion("name the same harness in both, or drop one of them"),
                ],
                _ => Vec::new(),
            }
        }
        Err(msg) => vec![
            Issue::error("requires_invalid", "frontmatter.requires", msg).with_suggestion(
                "write `requires: {harness: codex, labels: [\"site:muc\"]}`; every key is optional",
            ),
        ],
    }
}

/// A `chat-channel` mapping page (#830): one error naming why it maps
/// nothing, because a mapping is authority — a page that silently mapped
/// nothing would leave its chat declined with nobody told why.
fn check_chat_channel_keys(page_kind: PageKind, fields: &YamlMapping) -> Vec<Issue> {
    use escurel_types::chat_channel::{CHAT_CHANNEL_SKILL, ChatChannelMapping};
    if page_kind != PageKind::Instance
        || fields.get("skill").and_then(YamlValue::as_str) != Some(CHAT_CHANNEL_SKILL)
    {
        return Vec::new();
    }
    let fm = serde_json::to_value(fields).unwrap_or_default();
    match ChatChannelMapping::from_frontmatter(&fm) {
        Ok(_) => Vec::new(),
        Err(why) => vec![
            Issue::error("chat_channel_invalid", "frontmatter", why).with_suggestion(
                "write `channel: msteams`, `group: <escurel group>` and either \
                 `conversation_id:` or `team_id:` + `channel_id:`",
            ),
        ],
    }
}

/// The keys of an `agent` profile page (#823). Errors, because each one is
/// authority: a malformed `scopes:` would otherwise be enforced as "nothing
/// allowed" with nobody told why, and an unknown harness is a refused run.
/// Applied to instances of the `agent` system skill only.
fn check_agent_keys(page_kind: PageKind, fields: &YamlMapping) -> Vec<Issue> {
    use escurel_types::agent_profile::{AGENT_SKILL, link_ids};
    let mut issues = Vec::new();
    if page_kind != PageKind::Instance
        || fields.get("skill").and_then(YamlValue::as_str) != Some(AGENT_SKILL)
    {
        return issues;
    }
    let error =
        |code: &str, at: &str, msg: &str| Issue::error(code, format!("frontmatter.{at}"), msg);
    if let Some(h) = fields.get("harness") {
        match h.as_str().map(str::trim) {
            Some(name) if KNOWN_HARNESSES.contains(&name) => {}
            _ => issues.push(
                error(
                    "agent_harness_unknown",
                    "harness",
                    "`harness:` names no harness adapter",
                )
                .with_suggestion(format!("use one of: {}", KNOWN_HARNESSES.join(" | "))),
            ),
        }
    }
    if fields
        .get("model")
        .is_some_and(|m| m.as_str().is_none_or(|s| s.trim().is_empty()))
    {
        issues.push(error(
            "agent_model_invalid",
            "model",
            "`model:` must be a non-empty model id",
        ));
    }
    if let Some(thinking) = fields.get("thinking")
        && thinking
            .as_str()
            .is_none_or(|s| escurel_types::runtime::ThinkingLevel::parse(s).is_none())
    {
        issues.push(
            error(
                "agent_thinking_invalid",
                "thinking",
                "`thinking:` must be one of `low`, `medium`, `high`, or `max`",
            )
            .with_suggestion("use one of: low | medium | high | max"),
        );
    }
    if let Some(skills) = fields.get("skills") {
        let entries = skills.as_sequence().map_or(0, Vec::len);
        let json = serde_json::to_value(skills).unwrap_or_default();
        if skills.as_sequence().is_none() || link_ids(Some(&json), "skill").len() != entries {
            issues.push(
                error(
                    "agent_skills_invalid",
                    "skills",
                    "`skills:` must be a list of skill links",
                )
                .with_suggestion("write `skills: [\"[[skill::triage]]\", \"[[skill::note]]\"]`"),
            );
        }
    }
    if let Some(scopes) = fields.get("scopes") {
        match scopes.as_mapping() {
            None => issues.push(error(
                "agent_scopes_invalid",
                "scopes",
                "`scopes:` is a map with `tools:` and/or `write:` lists",
            )),
            Some(map) => {
                for (key, value) in map {
                    let key = key.as_str().unwrap_or("?");
                    let strings = value.as_sequence().is_some_and(|s| {
                        s.iter()
                            .all(|v| v.as_str().is_some_and(|t| !t.trim().is_empty()))
                    });
                    match key {
                        "tools" if strings => {
                            for unknown in value
                                .as_sequence()
                                .into_iter()
                                .flatten()
                                .filter_map(|v| v.as_str())
                                .filter(|t| !escurel_types::tools::is_known_tool(t.trim()))
                            {
                                issues.push(error(
                                    "agent_scopes_invalid",
                                    "scopes.tools",
                                    &format!(
                                        "`{unknown}` is not a tool this gateway declares; the \
                                         agent could never call it"
                                    ),
                                ));
                            }
                        }
                        "write" if strings => {
                            for deep in value
                                .as_sequence()
                                .into_iter()
                                .flatten()
                                .filter_map(|v| v.as_str())
                                .filter(|g| !escurel_types::agent_profile::glob_is_bounded(g))
                            {
                                issues.push(error(
                                    "agent_scopes_invalid",
                                    "scopes.write",
                                    &format!(
                                        "`{deep}` has more than {} `**`; such a glob matches \
                                         nothing",
                                        escurel_types::agent_profile::MAX_DOUBLE_STARS
                                    ),
                                ));
                            }
                        }
                        "tools" | "write" => issues.push(error(
                            "agent_scopes_invalid",
                            &format!("scopes.{key}"),
                            "a scope is a list of non-empty strings; a malformed one grants nothing",
                        )),
                        _ => issues.push(error(
                            "agent_scopes_invalid",
                            &format!("scopes.{key}"),
                            "`scopes:` knows only `tools` and `write`",
                        )),
                    }
                }
            }
        }
    }
    if fields
        .get("max_concurrent")
        .is_some_and(|v| v.as_u64().is_none_or(|n| n == 0))
    {
        issues.push(error(
            "agent_max_concurrent_invalid",
            "max_concurrent",
            "`max_concurrent:` must be a positive whole number",
        ));
    }
    // Revocation (#829): a value that is not Unix seconds would revoke nothing the reader
    // expects, so it is an error rather than a silently ignored key.
    if fields
        .get("token_epoch")
        .is_some_and(|v| v.as_u64().is_none())
    {
        issues.push(
            error(
                "agent_token_epoch_invalid",
                "token_epoch",
                "`token_epoch:` is Unix seconds: tokens for this agent issued before it are refused",
            )
            .with_suggestion("`escurel agent token revoke <id>` sets it"),
        );
    }
    issues
}

/// A slug as an action `name` takes: lowercase letters, digits, `-` and `_`.
fn is_action_slug(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// Lints a skill's `actions:` (Peacock's object form). Returns the findings and the
/// `(index, skill)` of every `kind: event` entry, whose skill the caller checks against the corpus.
fn check_actions(raw: &YamlValue) -> (Vec<Issue>, Vec<(usize, String)>) {
    let mut issues = Vec::new();
    let mut events = Vec::new();
    let Some(seq) = raw.as_sequence() else {
        issues.push(Issue::error(
            "action_invalid",
            "frontmatter.actions",
            "`actions:` must be a list of action objects: `{name, kind: event|prompt, label, event|prompt}`",
        ));
        return (issues, events);
    };
    let mut seen: HashSet<String> = HashSet::new();
    let text = |m: &YamlMapping, k: &str| -> Option<String> {
        m.get(k)
            .and_then(YamlValue::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
    };
    for (i, entry) in seq.iter().enumerate() {
        let at = |field: &str| format!("frontmatter.actions[{i}].{field}");
        let Some(m) = entry.as_mapping() else {
            issues.push(Issue::error(
                "action_invalid",
                format!("frontmatter.actions[{i}]"),
                "an `actions` entry is an object `{name, kind: event|prompt, label, event|prompt}`, not a bare skill id",
            ));
            continue;
        };
        match text(m, "name") {
            Some(name) if is_action_slug(&name) => {
                if !seen.insert(name.clone()) {
                    issues.push(Issue::error(
                        "action_name_duplicate",
                        at("name"),
                        format!("two actions are named `{name}`; a name is the action's id"),
                    ));
                }
            }
            _ => issues.push(Issue::error(
                "action_name_invalid",
                at("name"),
                "`name` is a slug: lowercase letters, digits, `-` and `_`",
            )),
        }
        if text(m, "label").is_none() {
            issues.push(Issue::error(
                "action_label_missing",
                at("label"),
                "`label` is the text of the button",
            ));
        }
        match text(m, "kind").as_deref() {
            Some("event") => match text(m, "event") {
                Some(skill) => events.push((i, skill)),
                None => issues.push(Issue::error(
                    "action_event_missing",
                    at("event"),
                    "a `kind: event` action names the skill its event is filed under",
                )),
            },
            Some("prompt") => {
                if text(m, "prompt").is_none() {
                    issues.push(Issue::error(
                        "action_prompt_missing",
                        at("prompt"),
                        "a `kind: prompt` action carries the `prompt` text",
                    ));
                }
            }
            _ => issues.push(Issue::error(
                "action_kind_unknown",
                at("kind"),
                "`kind` is `event` or `prompt`",
            )),
        }
    }
    (issues, events)
}

fn check_autonomy(page_kind: PageKind, fields: &YamlMapping) -> Option<Issue> {
    if page_kind != PageKind::Skill {
        return None;
    }
    let raw = fields.get("autonomy")?;
    let recognised: Vec<&str> = crate::Autonomy::recognised()
        .iter()
        .map(|a| a.as_str())
        .collect();
    let suggestion = format!("use one of: {}", recognised.join(" | "));

    // A non-string value (`autonomy: [auto]`, `autonomy: true`, or a bare
    // `autonomy:` with nothing after it) is as much a mis-declaration as a
    // misspelt one, and lands on the same finding rather than being ignored.
    let Some(value) = raw.as_str() else {
        return Some(
            Issue::error(
                "frontmatter_autonomy_unknown",
                "frontmatter.autonomy",
                "`autonomy:` must be a string naming the human-in-the-loop policy",
            )
            .with_suggestion(suggestion),
        );
    };
    if crate::Autonomy::parse(value).is_some() {
        return None;
    }
    Some(
        Issue::error(
            "frontmatter_autonomy_unknown",
            "frontmatter.autonomy",
            format!(
                "`autonomy: {value}` is not a recognised human-in-the-loop policy; \
                 a consumer treats it as undeclared and holds writes for review"
            ),
        )
        .with_suggestion(suggestion),
    )
}

/// The `params:` checks (heron#11 / CR-7), on SKILL pages only.
///
/// The scoping is not cosmetic: `params:` is ALREADY taken on instance
/// pages. A `[[query::*]]` page declares `params:` with a `type:` drawn from
/// a different, richer vocabulary (`date`, `number`) and binds the values as
/// SQL parameters. Running these checks there would start emitting findings
/// against a surface that has shipped for releases.
///
/// Two findings, at deliberately different severities:
///
/// - `frontmatter_params_malformed` (**error**) — the block is neither a
///   sequence nor a mapping, or a sequence entry has no `name`. Nothing can
///   be rendered from it: a parameter with no name has nothing to be passed
///   under, so there is no degraded form to fall back to.
/// - `frontmatter_param_kind_unknown` (**warning**) — a `kind:` outside the
///   renderable set. The catalogue reports the parameter as `string` and the
///   form still works, so failing the write would be a behaviour change for
///   a key that has never been validated. Compare `autonomy:`, which is
///   error-severity because there the failure mode is an ungated write.
fn check_params(page_kind: PageKind, fields: &YamlMapping) -> Vec<Issue> {
    if page_kind != PageKind::Skill {
        return Vec::new();
    }
    let Some(raw) = fields.get("params") else {
        return Vec::new();
    };
    let recognised: Vec<&str> = crate::ParamKind::recognised()
        .iter()
        .map(|k| k.as_str())
        .collect();
    let suggestion = format!("use one of: {}", recognised.join(" | "));
    let malformed = |message: &str| {
        vec![
            Issue::error(
                "frontmatter_params_malformed",
                "frontmatter.params",
                message,
            )
            .with_suggestion("e.g. `- {name: window, kind: string, required: true}`"),
        ]
    };

    // (declared name, declared kind) per entry.
    let entries: Vec<(String, Option<&YamlValue>)> = if let Some(seq) = raw.as_sequence() {
        let mut out = Vec::new();
        for item in seq {
            let m = item.as_mapping();
            let Some(name) = m.and_then(|m| m.get("name")).and_then(YamlValue::as_str) else {
                return malformed(
                    "every `params:` entry must be a mapping with a `name:` — \
                     a parameter with no name cannot be passed to a run",
                );
            };
            out.push((
                name.to_owned(),
                m.and_then(|m| m.get("kind").or_else(|| m.get("type"))),
            ));
        }
        out
    } else if let Some(map) = raw.as_mapping() {
        map.iter()
            .filter_map(|(k, v)| {
                let name = k.as_str()?;
                let attrs = v.as_mapping();
                Some((
                    name.to_owned(),
                    attrs.and_then(|m| m.get("kind").or_else(|| m.get("type"))),
                ))
            })
            .collect()
    } else {
        return malformed(
            "`params:` must be a sequence of `{name, kind, required}` entries \
             or a mapping of name to those attributes",
        );
    };

    entries
        .into_iter()
        .filter_map(|(name, kind)| {
            // No `kind:` at all is not a finding: an undeclared kind is a
            // text field, which is what an author who omitted it meant.
            let declared = kind?;
            if declared
                .as_str()
                .is_some_and(|s| crate::ParamKind::parse(s).is_some())
            {
                return None;
            }
            let shown = declared
                .as_str()
                .map_or_else(|| format!("{declared:?}"), str::to_owned);
            Some(
                Issue::warning(
                    "frontmatter_param_kind_unknown",
                    format!("frontmatter.params.{name}.kind"),
                    format!(
                        "`kind: {shown}` on param `{name}` is not a renderable kind; \
                         it is reported as `string`, so a client renders a text field"
                    ),
                )
                .with_suggestion(suggestion.clone()),
            )
        })
        .collect()
}

/// The skill author's own `fields:` block (#508) — checked on the SKILL page,
/// so a malformed schema is reported once to the person who wrote it rather
/// than on every instance of it.
///
/// Mirrors [`check_params`] exactly, including the fallback direction: an
/// unknown `kind:` is a WARNING and the field degrades to `string`, because an
/// over-permissive field under-validates while a dropped one silently deletes
/// a constraint the author believes is in force.
fn check_fields(page_kind: PageKind, fields: &YamlMapping) -> Vec<Issue> {
    if page_kind != PageKind::Skill {
        return Vec::new();
    }
    let Some(raw) = fields.get("fields") else {
        return Vec::new();
    };
    let recognised: Vec<&str> = crate::FieldKind::recognised()
        .iter()
        .map(|k| k.as_str())
        .collect();
    let suggestion = format!("use one of: {}", recognised.join(" | "));
    let malformed = |message: &str| {
        vec![
            Issue::error("fields_malformed", "frontmatter.fields", message)
                .with_suggestion("e.g. `- {name: hotness, kind: enum, values: [hot, warm, cold]}`"),
        ]
    };

    // (name, declared kind, declared values, declared render) per entry.
    type Entry<'a> = (
        String,
        Option<&'a YamlValue>,
        Option<&'a YamlValue>,
        Option<&'a YamlValue>,
    );
    let entries: Vec<Entry<'_>> = if let Some(seq) = raw.as_sequence() {
        let mut out = Vec::new();
        for item in seq {
            let m = item.as_mapping();
            let Some(name) = m.and_then(|m| m.get("name")).and_then(YamlValue::as_str) else {
                return malformed(
                    "every `fields:` entry must be a mapping with a `name:` — a \
                     field with no name constrains no frontmatter key",
                );
            };
            out.push((
                name.to_owned(),
                m.and_then(|m| m.get("kind").or_else(|| m.get("type"))),
                m.and_then(|m| m.get("values")),
                m.and_then(|m| m.get("render")),
            ));
        }
        out
    } else if let Some(map) = raw.as_mapping() {
        map.iter()
            .filter_map(|(k, v)| {
                let name = k.as_str()?;
                let attrs = v.as_mapping();
                Some((
                    name.to_owned(),
                    attrs.and_then(|m| m.get("kind").or_else(|| m.get("type"))),
                    attrs.and_then(|m| m.get("values")),
                    attrs.and_then(|m| m.get("render")),
                ))
            })
            .collect()
    } else {
        return malformed(
            "`fields:` must be a sequence of `{name, kind, …}` entries or a \
             mapping of name to those attributes",
        );
    };

    let mut issues = Vec::new();
    for (name, kind, values, render) in entries {
        // `render:` is a hint a client switches on; an unknown one is passed
        // through and ignored there, so this is a warning, not a refusal
        // (workbench backend P3-5).
        if let Some(r) = render
            && !r
                .as_str()
                .is_some_and(|r| KNOWN_RENDERS.contains(&r.trim()))
        {
            let shown = r.as_str().map_or_else(|| format!("{r:?}"), str::to_owned);
            issues.push(
                Issue::warning(
                    "field_render_unknown",
                    format!("frontmatter.fields.{name}.render"),
                    format!(
                        "`render: {shown}` on field `{name}` is not a render hint a client \
                         knows; it is passed through and ignored"
                    ),
                )
                .with_suggestion(format!("use one of: {}", KNOWN_RENDERS.join(" | "))),
            );
        }
        let parsed = kind
            .and_then(YamlValue::as_str)
            .and_then(crate::FieldKind::parse);
        match (kind, parsed) {
            // No `kind:` at all is not a finding: an undeclared kind is a text
            // field, which is what an author who omitted it meant.
            (None, _) | (Some(_), Some(_)) => {}
            (Some(declared), None) => {
                let shown = declared
                    .as_str()
                    .map_or_else(|| format!("{declared:?}"), str::to_owned);
                issues.push(
                    Issue::warning(
                        "field_kind_unknown",
                        format!("frontmatter.fields.{name}.kind"),
                        format!(
                            "`kind: {shown}` on field `{name}` is not a recognised kind; \
                             it is enforced as `string`, which constrains nothing"
                        ),
                    )
                    .with_suggestion(suggestion.clone()),
                );
            }
        }
        // An enum with no values constrains nothing, which is never what the
        // author meant by writing `kind: enum` — and it fails OPEN, so it is
        // exactly the kind of mistake nobody notices from the outside.
        if parsed == Some(crate::FieldKind::Enum)
            && values
                .and_then(YamlValue::as_sequence)
                .is_none_or(|v| v.is_empty())
        {
            issues.push(
                Issue::error(
                    "fields_malformed",
                    format!("frontmatter.fields.{name}.values"),
                    format!(
                        "field `{name}` is `kind: enum` with no `values:` — an enum \
                         with no members accepts everything, so nothing is enforced"
                    ),
                )
                .with_suggestion("values: [hot, warm, cold]"),
            );
        }
    }
    issues
}

/// The render hints the workbench knows (workbench backend P3-5).
const KNOWN_RENDERS: &[&str] = &[
    "text", "markdown", "date", "datetime", "money", "link", "badge",
];

/// `blocks:` on a skill page is a sequence of `{anchor, title?, kind?}`
/// mappings (workbench backend P3-5). A block without an anchor has nowhere
/// to render, so that — and a `blocks:` that is not a sequence — is an error
/// at the offending location.
fn check_blocks(page_kind: PageKind, fields: &YamlMapping) -> Vec<Issue> {
    if page_kind != PageKind::Skill {
        return Vec::new();
    }
    let Some(raw) = fields.get("blocks") else {
        return Vec::new();
    };
    let suggestion = "e.g. `- {anchor: summary, title: Summary, kind: markdown}`";
    let Some(seq) = raw.as_sequence() else {
        return vec![
            Issue::error(
                "blocks_malformed",
                "frontmatter.blocks",
                "`blocks:` must be a sequence of `{anchor, title?, kind?}` entries",
            )
            .with_suggestion(suggestion),
        ];
    };
    seq.iter()
        .enumerate()
        .filter(|(_, item)| {
            item.as_mapping()
                .and_then(|m| m.get("anchor"))
                .and_then(YamlValue::as_str)
                .is_none_or(|a| a.trim().is_empty())
        })
        .map(|(i, _)| {
            Issue::error(
                "blocks_malformed",
                format!("frontmatter.blocks[{i}]"),
                "every `blocks:` entry must be a mapping with a non-empty `anchor:` — a \
                 block with no anchor has nowhere to render",
            )
            .with_suggestion(suggestion)
        })
        .collect()
}

/// Check one instance frontmatter value against the field its skill declared
/// (#508). Returns the issues for that key — none when it fits.
///
/// Values arrive as YAML, so the check is on the PARSED shape rather than on
/// text: `seats: 12` is already an integer, `opened: 2026-01-05` is already a
/// date to serde_yaml, and `active: yes` is already a bool. A value that YAML
/// gave us as a string is re-parsed from its text, which is how a quoted
/// `"12"` still satisfies `kind: int` — the author's quoting habit is not a
/// type error.
fn check_field_value(field: &crate::SkillField, value: &YamlValue) -> Vec<Issue> {
    use crate::FieldKind;
    let location = format!("frontmatter.{}", field.name);
    let name = &field.name;
    // The value as the author would recognise it: a YAML string as itself, a
    // scalar through its JSON spelling (`12`, `true`) rather than Rust's Debug.
    let shown = || match value.as_str() {
        Some(s) => s.to_owned(),
        None => serde_json::to_value(value)
            .ok()
            .map(|v| match v {
                serde_json::Value::String(s) => s,
                other => other.to_string(),
            })
            .unwrap_or_else(|| format!("{value:?}")),
    };
    let type_error_in = |expected: &str, family: &str| {
        vec![
            Issue::error(
                "frontmatter_field_type",
                location.clone(),
                format!(
                    "`{name}: {}` does not parse as {expected}, which is what skill \
                     declares for this field",
                    shown()
                ),
            )
            .with_family(family),
        ]
    };
    let type_error = |expected: &str| type_error_in(expected, "field_type_invalid");
    let date_error = |expected: &str| type_error_in(expected, "field_date_invalid");

    // A number, however the author wrote it.
    let as_number = || -> Option<f64> {
        value
            .as_f64()
            .or_else(|| value.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
    };
    let as_integer = || -> Option<i64> {
        value
            .as_i64()
            .or_else(|| value.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
    };

    let mut issues = match field.kind {
        // A string constrains nothing by itself — that is what `string` means.
        FieldKind::String | FieldKind::Link => Vec::new(),
        FieldKind::Integer => match as_integer() {
            Some(_) => Vec::new(),
            None => type_error("a whole number"),
        },
        FieldKind::Float => match as_number() {
            Some(_) => Vec::new(),
            None => type_error("a number"),
        },
        FieldKind::Boolean => {
            let ok = value.as_bool().is_some()
                || value.as_str().is_some_and(|s| {
                    matches!(s.trim().to_ascii_lowercase().as_str(), "true" | "false")
                });
            if ok {
                Vec::new()
            } else {
                type_error("a boolean (`true` / `false`)")
            }
        }
        FieldKind::Date => {
            if is_date(&shown()) {
                Vec::new()
            } else {
                date_error("a date (`YYYY-MM-DD`)")
            }
        }
        FieldKind::DateTime => {
            let text = shown();
            if is_date(&text) || is_datetime(&text) {
                Vec::new()
            } else {
                date_error("a timestamp (`YYYY-MM-DDTHH:MM:SSZ`)")
            }
        }
        FieldKind::Enum => {
            let text = shown();
            if field.values.iter().any(|v| v == &text) {
                Vec::new()
            } else {
                vec![
                    Issue::error(
                        "frontmatter_enum_value",
                        location.clone(),
                        format!(
                            "`{name}: {text}` is not one of the declared values: {}",
                            field.values.join(", ")
                        ),
                    )
                    // Naming the allowed set in the suggestion too, because an
                    // agent reading only `suggestion` still gets the answer.
                    .with_suggestion(format!("{name}: {}", field.values.join(" | "))),
                ]
            }
        }
    };

    // `non_blank: true`: a present value is not empty or whitespace.
    if field.non_blank && crate::field_rules::is_blank(value) {
        issues.push(Issue::error(
            "field_blank",
            location.clone(),
            format!("`{name}` must not be blank"),
        ));
    }
    // `max_items: n`: a list holds at most `n` entries; a scalar counts as one.
    if let Some(max) = field.max_items {
        let count = crate::field_rules::item_count(value);
        if count as u64 > max {
            issues.push(Issue::error(
                "field_max_items",
                location.clone(),
                format!("`{name}` holds {count} values; the skill allows at most {max}"),
            ));
        }
    }
    // `format: date` refines a string field to `YYYY-MM-DD`. The other kinds
    // already carry their own shape.
    if field.format.as_deref() == Some("date")
        && field.kind == FieldKind::String
        && !crate::field_rules::is_blank(value)
        && !is_date(&shown())
    {
        issues.extend(date_error("a date (`YYYY-MM-DD`)"));
    }

    // Bounds apply to whatever parsed as a number, whichever numeric kind was
    // declared. A bound on a non-numeric field is the author's mistake and is
    // simply inert — reporting it on every instance would be noise aimed at
    // the wrong person.
    if issues.is_empty()
        && let Some(n) = as_number()
    {
        if let Some(min) = field.min
            && n < min
        {
            issues.push(Issue::error(
                "frontmatter_field_range",
                location.clone(),
                format!("`{name}: {n}` is below the declared minimum {min}"),
            ));
        }
        if let Some(max) = field.max
            && n > max
        {
            issues.push(Issue::error(
                "frontmatter_field_range",
                location,
                format!("`{name}: {n}` is above the declared maximum {max}"),
            ));
        }
    }
    issues
}

/// `YYYY-MM-DD`, the shape `at:` is already indexed from.
fn is_date(text: &str) -> bool {
    let t = text.trim();
    let b = t.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

/// A date followed by a time — `T`-separated or space-separated, with or
/// without a zone. Deliberately shape-only: escurel stores what the author
/// wrote and DuckDB does the real parsing at index time.
fn is_datetime(text: &str) -> bool {
    let t = text.trim();
    let Some((date, time)) = t.split_once(['T', ' ']) else {
        return false;
    };
    is_date(date)
        && time.len() >= 5
        && time.as_bytes()[2] == b':'
        && time[..2].bytes().all(|c| c.is_ascii_digit())
}

/// What a skill demands of its instances: which keys must be present, and —
/// when the skill declares `fields:` (#508) — what shape their values take.
#[derive(Debug, Clone, Default)]
pub(crate) struct SkillContract {
    pub(crate) required: Vec<String>,
    pub(crate) fields: Vec<crate::SkillField>,
    /// `strict_required_frontmatter: true`: required keys must also be non-blank.
    pub(crate) strict_required: bool,
    /// `immutable: true`: an instance cannot change once it exists.
    pub(crate) immutable: bool,
    /// `freeze_when:` (field, values): while the stored instance matches, it is frozen.
    pub(crate) freeze_when: Option<(String, Vec<String>)>,
    /// `protected:` removal actions (`delete`, `move`).
    pub(crate) protected: Vec<String>,
    /// `unique:` key tuples (composite identity).
    pub(crate) unique: Vec<Vec<String>>,
    /// `unique` scope `accepted`: only `status: accepted` instances count.
    pub(crate) unique_accepted_only: bool,
}

impl Indexer {
    /// A skill page's `agent: "[[escurel-agent::x]]"` default (#823): malformed is an
    /// error (the runner would refuse every run of the skill); an agent that
    /// does not exist, or does not list this skill, is a warning — the agent
    /// may be created after the skill, but until then its runs are refused.
    async fn check_skill_agent(
        &self,
        page_kind: PageKind,
        fields: &YamlMapping,
    ) -> Result<Vec<Issue>, IndexerError> {
        let Some(raw) = fields.get("agent").filter(|_| page_kind == PageKind::Skill) else {
            return Ok(Vec::new());
        };
        let json = serde_json::to_value(raw).unwrap_or_default();
        let Some(agent) = escurel_types::agent_profile::agent_link_id(Some(&json)) else {
            return Ok(vec![
                Issue::error(
                    "agent_invalid",
                    "frontmatter.agent",
                    "`agent:` names the default agent as one `[[escurel-agent::<id>]]` link",
                )
                .with_suggestion("write `agent: \"[[escurel-agent::researcher]]\"`"),
            ]);
        };
        let skill = fields.get("id").and_then(YamlValue::as_str).unwrap_or("");
        Ok(match self.agent_profile(&agent).await? {
            None => vec![Issue::warning(
                "agent_unresolved",
                "frontmatter.agent",
                format!(
                    "agent `{agent}` has no page yet; this skill's runs are refused until it does"
                ),
            )],
            Some(p) if !p.lists_skill(skill) => vec![
                Issue::warning(
                    "agent_skill_not_listed",
                    "frontmatter.agent",
                    format!(
                        "agent `{agent}` does not list skill `{skill}`; this skill's runs are \
                         refused until it does"
                    ),
                )
                .with_suggestion(format!("add `[[skill::{skill}]]` to the agent's `skills:`")),
            ],
            Some(_) => Vec::new(),
        })
    }

    /// Dry-run the indexer's authoring checks on `content` and
    /// return the resulting [`Issue`] list. Writes nothing.
    ///
    /// `page_id` is the optional `as_page_id` from the agent tool. Most checks
    /// are driven by the draft's own `skill:` frontmatter; the page id is what
    /// lets immutability compare against the stored page and lets identity
    /// checks exclude the page itself.
    ///
    /// # Errors
    ///
    /// Returns [`IndexerError`] only for an underlying DuckDB
    /// failure while looking up skill pages. A malformed draft is
    /// *not* an error — it is reported as an `Issue` so the agent
    /// gets structured feedback rather than an opaque failure.
    pub async fn validate(
        &self,
        page_id: Option<&str>,
        content: &str,
    ) -> Result<Vec<Issue>, IndexerError> {
        self.validate_with_pending(page_id, content, &HashMap::new())
            .await
    }

    /// [`Self::validate`] for one member of a batch that is staged but not
    /// saved (a draft session or review changeset). `pending` maps the page
    /// id of every OTHER staged page to its content: a link may resolve to one
    /// of them, and an identity may collide with one. The caller validates each
    /// staged member in turn and orders promotion so dependencies land first.
    ///
    /// # Errors
    ///
    /// As [`Self::validate`].
    pub async fn validate_with_pending(
        &self,
        page_id: Option<&str>,
        content: &str,
        pending: &HashMap<String, String>,
    ) -> Result<Vec<Issue>, IndexerError> {
        let parsed = match parse(content) {
            Ok(p) => p,
            Err(escurel_md::ParseError::LegacyTypeKey) => {
                // Not a YAML error: the page is fine and uses the REMOVED page-kind key. Say which
                // key, and how a tenant's stored pages are rewritten.
                let mut issue = Issue::error(
                    "frontmatter_type_removed",
                    "frontmatter.type",
                    "the `type: skill|instance` page-kind key was removed; the page kind is `kind:` now",
                );
                issue.suggestion = Some(
                    "rename `type:` to `kind:` in this page; rewrite a tenant's stored pages with \
                     `escurel admin migrate-kind`"
                        .to_owned(),
                );
                return Ok(vec![issue]);
            }
            Err(e) => {
                // A parse failure short-circuits: there is no
                // frontmatter / body to run the remaining checks
                // against. One structured error rather than a panic.
                return Ok(vec![
                    Issue::error("frontmatter_parse", "frontmatter", e.to_string()).with_suggestion(
                        "start the page with a frontmatter block, e.g. \"---\\nkind: instance\\nid: \
                         <slug>\\nskill: <skill>\\n---\\n<body>\" (a skill page: `kind: skill`, \
                         `id`, `description`); the page-kind key is `kind:` — the old `type:` is no \
                         longer accepted",
                    ),
                ]);
            }
        };

        let mut issues = Vec::new();
        let fields = &parsed.frontmatter.fields;

        // The human-in-the-loop policy a skill declares (heron#5 / CR-1).
        // Cheap, local, and independent of every skill lookup below.
        issues.extend(check_autonomy(parsed.frontmatter.page_kind, fields));
        // The workbench's skill-contract keys (P2-7): the one-liner and the
        // adapter, both local; the fan-out list needs the corpus (below).
        issues.extend(check_summary(parsed.frontmatter.page_kind, fields));
        issues.extend(check_harness(parsed.frontmatter.page_kind, fields));
        issues.extend(check_model(parsed.frontmatter.page_kind, fields));
        issues.extend(check_thinking(parsed.frontmatter.page_kind, fields));
        // Where a skill sits and what it is (OKF-aligned tree vocabulary), then the optional OKF keys.
        issues.extend(check_folder(parsed.frontmatter.page_kind, fields));
        issues.extend(check_role(parsed.frontmatter.page_kind, fields));
        issues.extend(check_overview(parsed.frontmatter.page_kind, fields));
        issues.extend(check_okf_keys(parsed.frontmatter.page_kind, fields));
        issues.extend(check_chat_keys(parsed.frontmatter.page_kind, fields));
        issues.extend(check_schedule(parsed.frontmatter.page_kind, fields));
        issues.extend(check_agent_keys(parsed.frontmatter.page_kind, fields));
        issues.extend(check_chat_channel_keys(
            parsed.frontmatter.page_kind,
            fields,
        ));
        issues.extend(check_requires(parsed.frontmatter.page_kind, fields));
        issues.extend(
            self.check_skill_agent(parsed.frontmatter.page_kind, fields)
                .await?,
        );
        if parsed.frontmatter.page_kind == PageKind::Skill
            && let Some(raw) = fields.get("actions")
        {
            let (action_issues, events) = check_actions(raw);
            issues.extend(action_issues);
            let wanted: HashSet<&str> = events.iter().map(|(_, n)| n.as_str()).collect();
            let known = self.resolve_skills(&wanted).await?;
            for (i, name) in events {
                if !known.contains_key(&name) {
                    issues.push(Issue::error(
                        "action_skill_unknown",
                        format!("frontmatter.actions[{i}].event"),
                        format!("`event` names skill `{name}`, which this corpus does not have"),
                    ));
                }
            }
        }
        // A connector the gateway refuses (MySQL / MariaDB): said at validate time, BLOCKING at write time.
        issues.extend(check_connector(parsed.frontmatter.page_kind, fields));
        issues.extend(check_misplaced_backend_keys(
            parsed.frontmatter.page_kind,
            fields,
        ));
        issues.extend(check_reserved_skill_id(
            parsed.frontmatter.page_kind,
            fields,
        ));
        // The invocation-parameter block a skill declares (heron#11 / CR-7).
        issues.extend(check_params(parsed.frontmatter.page_kind, fields));
        // The instance-shape block a skill declares (#508). Checked on the
        // SKILL page, so a malformed schema reaches its author once rather
        // than every instance's author repeatedly.
        issues.extend(check_fields(parsed.frontmatter.page_kind, fields));
        // The instance-body layout a skill declares (workbench P3-5).
        issues.extend(check_blocks(parsed.frontmatter.page_kind, fields));
        // The `search:` block (hidden instances, exact-lookup fields).
        issues.extend(crate::search_visibility::check_search(
            parsed.frontmatter.page_kind,
            fields,
        ));
        // The generic rule declarations (immutable, unique, pack, per-field
        // rule attributes), linted where they are declared.
        issues.extend(crate::field_rules::check_skill_rules(
            parsed.frontmatter.page_kind,
            fields,
        ));
        issues.extend(crate::field_rules::check_field_rules(
            parsed.frontmatter.page_kind,
            fields,
        ));
        // A stored corpus traversal (#511). Checked HERE rather than at query
        // time: a bound that is only enforced when someone runs the query is a
        // bound that ships broken, and the author finds out from a stranger.
        issues.extend(self.check_traversal(&parsed.frontmatter).await?);

        // Skill pages declare themselves via `id:`; instance pages
        // via `skill:`.
        let declared_skill = match parsed.frontmatter.page_kind {
            PageKind::Instance => fields.get("skill").and_then(YamlValue::as_str),
            PageKind::Skill => fields.get("id").and_then(YamlValue::as_str),
        };

        // Collect every skill slug we need to resolve up front — the
        // draft's declared skill plus each typed wikilink target — so
        // existence + required_frontmatter resolve in ONE locked pass
        // instead of 2N queries / 2N lock acquisitions across the
        // loops below.
        // Body links AND frontmatter links. Only the body was parsed
        // before, so `about: "[[nosuchskill::x]]"` sailed through while the
        // identical link one line lower was rejected — and `about:`,
        // `customer:` and `continues:` are where the load-bearing links
        // actually live.
        let body_links = parse_wikilinks(parsed.body);
        let fm_links = Self::frontmatter_wikilinks(fields);

        let mut wanted: HashSet<&str> = HashSet::new();
        if let Some(skill) = declared_skill {
            wanted.insert(skill);
        }
        // The skill the page PATH names, and the skill the stored page was
        // written under: an instance cannot shed an `immutable` declaration by
        // changing its own `skill:` key.
        let path_skill = page_id
            .and_then(|p| p.strip_prefix("markdown/instances/"))
            .and_then(|tail| tail.split_once('/'))
            .map(|(skill, _)| skill);
        let stored_skill: Option<String> =
            if let (PageKind::Instance, Some(id)) = (parsed.frontmatter.page_kind, page_id) {
                self.read_page_markdown(id).await?.and_then(|stored| {
                    parse(&stored).ok().and_then(|p| {
                        p.frontmatter
                            .fields
                            .get("skill")
                            .and_then(YamlValue::as_str)
                            .map(str::to_owned)
                    })
                })
            } else {
                None
            };
        if parsed.frontmatter.page_kind == PageKind::Instance {
            if let Some(s) = path_skill {
                wanted.insert(s);
            }
            if let Some(s) = stored_skill.as_deref() {
                wanted.insert(s);
            }
        }
        for wl in body_links.iter().chain(fm_links.iter().map(|(_, wl)| wl)) {
            if let (Some(skill), Some(id)) = (&wl.skill, &wl.id) {
                // The reserved `skill::` namespace names a skill DEFINITION
                // page, so the skill to look up is the link's ID segment.
                // Fetching `skill` instead asks for a skill nobody has, which
                // is what made `[[skill::<id>]]` unwritable (#424).
                wanted.insert(if skill == "skill" {
                    id.as_str()
                } else {
                    skill.as_str()
                });
            }
        }
        // A legacy `[[agent::x]]` may name an agent profile (see the wikilink check below).
        if wanted.contains(escurel_types::agent_profile::LEGACY_AGENT_SKILL) {
            wanted.insert(escurel_types::agent_profile::AGENT_SKILL);
        }
        // `skills[slug]` present  => skill exists, value is its
        // required_frontmatter list; absent => not an indexed skill.
        let skills = self.resolve_skills(&wanted).await?;

        // Every instance needs an `id:`. Without one the page indexes and
        // lists, but `expand` fails with `invalid type: null, expected a
        // string` and `resolve` cannot find it — a page that exists and is
        // unreachable. Observed on a real tenant.
        if parsed.frontmatter.page_kind == PageKind::Instance
            && fields
                .get("id")
                .and_then(YamlValue::as_str)
                .is_none_or(str::is_empty)
        {
            issues.push(Issue::error(
                "frontmatter_required_key_missing",
                "frontmatter.id",
                "an instance page requires a non-empty `id`",
            ));
        }

        // An instance with no `skill:` is a typed page with no type.
        //
        // It indexes, it expands, its wikilinks resolve — and
        // `list_instances` cannot find it, because that is the query that
        // reads this field. So the page is real, linked, and invisible to
        // every catalogue view a reader actually browses.
        //
        // Found end to end: an agent drafted a `note` under
        // `markdown/instances/note/…`, a human approved it, the `about:`
        // edge into the customer was there — and the note was not in
        // `list_instances --skill note`, so it could never appear in the
        // client's Browse. The page id LOOKS like it declares the skill and
        // does not.
        //
        // Symmetric with the `id` rule above, and for the same reason: both
        // are identity failures rather than completeness ones.
        if parsed.frontmatter.page_kind == PageKind::Instance
            && fields
                .get("skill")
                .and_then(YamlValue::as_str)
                .is_none_or(str::is_empty)
        {
            issues.push(Issue::error(
                "frontmatter_required_key_missing",
                "frontmatter.skill",
                "an instance page requires a non-empty `skill` — without it the \
                 page indexes but `list_instances` cannot find it, so no \
                 catalogue view will ever show it",
            ));
        }

        for (key, text) in Self::unquoted_frontmatter_wikilinks(fields) {
            issues.push(
                Issue::warning(
                    "frontmatter_wikilink_unquoted",
                    format!("frontmatter.{key}"),
                    format!(
                        "`{key}: [[{text}]]` parses as a nested YAML list, not a string \
                         — the link edge still resolves, but any consumer reading this \
                         field as a value sees a list"
                    ),
                )
                .with_suggestion(format!("{key}: \"[[{text}]]\"")),
            );
        }

        // required_frontmatter — only when the draft's declared
        // skill resolves to a skill page that declares required keys.
        //
        // INSTANCES only. `required_frontmatter` describes what a skill's
        // instances must carry, not what the skill page itself does, and
        // `declared_skill` resolves to a skill page's OWN id — so applying it
        // here made every skill fail its own rule. Measured while seeding the
        // deployed corpus: `markdown/skills/calendar.md` was reported as
        // missing `at`, `source` and `channel`, which are the fields a
        // calendar ENTRY has. The write path accepts the page (it blocks only
        // a missing `id`/`skill`), so `page validate` said REJECTED about
        // content `page update` then wrote — a dry run that disagrees with
        // the real thing is worse than no dry run, because it teaches people
        // to ignore it.
        if let Some(skill) = declared_skill
            && parsed.frontmatter.page_kind == PageKind::Instance
        {
            match skills.get(skill) {
                // A `skill:` on an instance that names a non-existent
                // skill is itself an unknown-skill error.
                None if parsed.frontmatter.page_kind == PageKind::Instance => {
                    issues.push(Issue::error(
                        "unknown_skill",
                        "frontmatter.skill",
                        format!("declared skill `{skill}` is not an indexed skill page"),
                    ));
                }
                Some(contract) => {
                    // A ROW of an `instances: rows` skill gets its projected columns from the source, so its
                    // linked markdown need not (and may not) carry them: they are never "missing".
                    let source_supplied: Vec<String> = match self.rows_source(skill).await {
                        Ok(Some(src)) => src.project.values().cloned().collect(),
                        _ => Vec::new(),
                    };
                    let blank = crate::field_rules::is_blank;
                    // `strict_required_frontmatter: true` makes a required key
                    // mean "present and non-blank", under its own codes.
                    let missing_code = if contract.strict_required {
                        "frontmatter_required_key_missing_strict"
                    } else {
                        "frontmatter_required_key_missing"
                    };
                    for key in &contract.required {
                        match fields.get(key.as_str()) {
                            None if !source_supplied.contains(key) => issues.push(Issue::error(
                                missing_code,
                                format!("frontmatter.{key}"),
                                format!("skill `{skill}` requires frontmatter key `{key}`"),
                            )),
                            Some(value) if contract.strict_required && blank(value) => {
                                issues.push(Issue::error(
                                    "frontmatter_required_key_blank_strict",
                                    format!("frontmatter.{key}"),
                                    format!("skill `{skill}` requires a non-blank `{key}`"),
                                ));
                            }
                            _ => {}
                        }
                    }

                    // Typed fields (#508). `required_frontmatter` says a key
                    // must be THERE; `fields:` says what may be IN it — the
                    // difference between a corpus you can filter and one that
                    // has quietly fractured into synonym classes.
                    //
                    // A field's `required:` is reported with the SAME code as
                    // a missing `required_frontmatter` key: a reviewer should
                    // not have to learn two vocabularies for one missing key.
                    for field in &contract.fields {
                        match fields.get(field.name.as_str()) {
                            Some(value) => {
                                if contract.strict_required
                                    && field.required
                                    && !contract.required.iter().any(|key| key == &field.name)
                                    && blank(value)
                                {
                                    issues.push(Issue::error(
                                        "frontmatter_required_key_blank_strict",
                                        format!("frontmatter.{}", field.name),
                                        format!(
                                            "skill `{skill}` requires a non-blank `{}`",
                                            field.name
                                        ),
                                    ));
                                } else if contract.strict_required
                                    && matches!(field.kind, crate::FieldKind::String)
                                    && value.as_str().is_none()
                                {
                                    issues.push(Issue::error(
                                        "frontmatter_field_type",
                                        format!("frontmatter.{}", field.name),
                                        format!(
                                            "skill `{skill}` requires a string `{}`",
                                            field.name
                                        ),
                                    ));
                                } else {
                                    issues.extend(check_field_value(field, value));
                                }
                            }
                            None if field.required
                                && !source_supplied.contains(&field.name)
                                && !contract.required.iter().any(|k| k == &field.name) =>
                            {
                                issues.push(Issue::error(
                                    missing_code,
                                    format!("frontmatter.{}", field.name),
                                    format!(
                                        "skill `{skill}` declares `{}` as a required field",
                                        field.name
                                    ),
                                ));
                            }
                            None => {}
                        }
                    }

                    // Conditional requirements, relation integrity and
                    // composite identity: the rules that need the corpus or
                    // the pending batch.
                    issues.extend(
                        self.declared_rule_issues(page_id, skill, contract, fields, pending)
                            .await?,
                    );
                }
                None => {}
            }
        }

        // Immutability and release binding apply to instances only.
        if parsed.frontmatter.page_kind == PageKind::Instance {
            let contracts: Vec<&SkillContract> =
                [declared_skill, path_skill, stored_skill.as_deref()]
                    .into_iter()
                    .flatten()
                    .filter_map(|s| skills.get(s))
                    .collect();
            // A freeze answers first and alone: the other refusals would only restate it.
            let frozen = self
                .frozen_write_issues(page_id, declared_skill, fields, pending)
                .await?;
            if frozen.is_empty() {
                issues.extend(
                    self.immutability_issues(page_id, content, &contracts, fields)
                        .await?,
                );
                issues.extend(
                    self.protected_archive_issues(page_id, fields, &contracts)
                        .await?,
                );
            } else {
                issues.extend(frozen);
            }
            issues.extend(self.pack_binding_issues(fields, pending).await?);
        }

        // Wikilink syntax + referenced-skill existence, over body and
        // frontmatter alike.
        for wl in body_links.iter().chain(fm_links.iter().map(|(_, wl)| wl)) {
            match (&wl.skill, &wl.id) {
                (Some(skill), Some(id)) => {
                    // The reserved `skill::` namespace (#212): `[[skill::<id>]]`
                    // names a skill DEFINITION page, so the thing that must
                    // exist is the skill `<id>` — not a skill called `skill`,
                    // which never exists and made every use of the documented
                    // form unwritable (#424). `resolve` has always constrained
                    // this on `page_type = 'skill'`; the validator did not
                    // know, so a page that resolved could not be saved.
                    //
                    // Heron found it: its workshop formats reference a shared
                    // procedure exactly this way (BR-WS-2), and its Rust
                    // fixtures write straight to the store, so validation
                    // never ran on them until an app test authored a format
                    // through the real write path.
                    let (missing, named) = if skill == "skill" {
                        (!skills.contains_key(id.as_str()), id)
                    } else if skill == escurel_types::agent_profile::LEGACY_AGENT_SKILL
                        && !skills.contains_key(skill.as_str())
                    {
                        // `[[agent::x]]` from before the ids were namespaced: on a tenant
                        // without a skill of its own called `agent` it names an agent profile.
                        (
                            !skills.contains_key(escurel_types::agent_profile::AGENT_SKILL),
                            skill,
                        )
                    } else {
                        (!skills.contains_key(skill.as_str()), skill)
                    };
                    if missing {
                        issues.push(Issue::error(
                            "unknown_skill",
                            format!("wikilink `[[{skill}::...]]`"),
                            format!("wikilink references unknown skill `{named}`"),
                        ));
                    }
                }
                (Some(skill), None) => {
                    issues.push(Issue::warning(
                        "wikilink_parse",
                        format!("wikilink `[[{skill}::]]`"),
                        format!("typed wikilink `[[{skill}::]]` has an empty id segment"),
                    ));
                }
                // Bare `[[id]]` (no skill) — resolution is deferred
                // to lookup time; nothing to assert here for v1.
                (None, _) => {}
            }
        }

        // Dangling targets, graded by where the link sits.
        //
        // A link in a REQUIRED frontmatter field is part of the contract:
        // an `offer` whose `customer:` names nothing is the hallucinated-
        // customer case, and the one nobody re-checks. That is an error.
        //
        // Everywhere else it is a warning. Forward references are
        // legitimate in a second brain and the tenant depends on them — a
        // meeting's `continues:` is written pointing at the earlier session
        // before that page exists, and seed scripts cite targets they are
        // about to create. Blocking those would break real workflows to
        // catch a mistake the required-field rule already catches.
        let required_keys: &[String] = declared_skill
            .and_then(|s| skills.get(s))
            .map(|c| c.required.as_slice())
            .unwrap_or(&[]);

        let mut targets: HashSet<(&str, &str)> = HashSet::new();
        for wl in body_links.iter().chain(fm_links.iter().map(|(_, wl)| wl)) {
            if let (Some(skill), Some(id)) = (&wl.skill, &wl.id)
                && skills.contains_key(skill.as_str())
            {
                targets.insert((skill.as_str(), id.as_str()));
            }
        }
        let live = self.resolve_instance_targets(&targets).await?;

        for (key, wl) in &fm_links {
            let (Some(skill), Some(id)) = (&wl.skill, &wl.id) else {
                continue;
            };
            if !skills.contains_key(skill.as_str()) || live.contains(&(skill.clone(), id.clone())) {
                continue;
            }
            let msg = format!("wikilink `[[{skill}::{id}]]` resolves to no page");
            let loc = format!("frontmatter.{key}");
            if required_keys.iter().any(|k| k == key) {
                issues.push(Issue::error("dangling_wikilink", loc, msg));
            } else {
                issues.push(Issue::warning("dangling_wikilink", loc, msg));
            }
        }
        for wl in &body_links {
            let (Some(skill), Some(id)) = (&wl.skill, &wl.id) else {
                continue;
            };
            if !skills.contains_key(skill.as_str()) || live.contains(&(skill.clone(), id.clone())) {
                continue;
            }
            issues.push(Issue::warning(
                "dangling_wikilink",
                format!("wikilink `[[{skill}::{id}]]`"),
                format!("wikilink `[[{skill}::{id}]]` resolves to no page"),
            ));
        }

        Ok(issues)
    }

    /// Which of `targets` exist as indexed instance pages, in one locked
    /// pass. Keyed `(skill, id)`; absent means dangling.
    async fn resolve_instance_targets(
        &self,
        targets: &HashSet<(&str, &str)>,
    ) -> Result<HashSet<(String, String)>, IndexerError> {
        let mut out = HashSet::new();
        if targets.is_empty() {
            return Ok(out);
        }
        let placeholders = std::iter::repeat_n("?", targets.len())
            .collect::<Vec<_>>()
            .join(", ");
        // Match on slug and carry the skill back so two skills sharing a
        // slug cannot vouch for one another.
        let sql = format!(
            "SELECT skill, slug FROM pages \
             WHERE page_type = 'instance' AND slug IN ({placeholders})"
        );
        let bindings: Vec<String> = targets.iter().map(|(_, id)| (*id).to_owned()).collect();

        let conn = self.conn.lock().await;
        let mut stmt = conn.prepare(&sql)?;
        let param_refs: Vec<&dyn duckdb::ToSql> =
            bindings.iter().map(|b| b as &dyn duckdb::ToSql).collect();
        let mut rows = stmt.query(param_refs.as_slice())?;
        while let Some(row) = rows.next()? {
            let skill: Option<String> = row.get(0)?;
            let slug: String = row.get(1)?;
            if let Some(skill) = skill {
                out.insert((skill, slug));
            }
        }
        Ok(out)
    }

    /// Typed wikilinks appearing in frontmatter *values*, paired with the
    /// key they sit under so a required-field link can be graded.
    /// Frontmatter fields holding an UNQUOTED wikilink.
    ///
    /// `about: [[customer::acme]]` is not a string in YAML. It is a sequence
    /// containing a sequence containing `customer::acme`.
    ///
    /// **The edge still resolves.** That was measured, not assumed, and it
    /// is the opposite of what this check was first written to claim: two
    /// otherwise identical pages, one quoted and one not, both produce the
    /// in-edge on `neighbours`. Edge extraction reads the raw frontmatter
    /// text, so the YAML shape does not reach it.
    ///
    /// What the shape DOES change is every consumer that reads the field as
    /// a value rather than as text — the parsed frontmatter a client
    /// receives holds `[["customer::acme"]]`, not a string. Heron reads
    /// `engagement:` that way, and a field that silently becomes a nested
    /// list is a defect waiting for the first consumer who reads it.
    ///
    /// So: a WARNING, not an error. Nothing is lost today; the value is not
    /// what its author wrote.
    ///
    /// Detected structurally rather than by re-parsing text: a one-element
    /// sequence whose one element is a one-element sequence of a string
    /// shaped `<skill>::<id>` is a YAML flow list nobody writes on purpose.
    fn unquoted_frontmatter_wikilinks(fields: &YamlMapping) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for (key, value) in fields.iter() {
            let Some(key) = key.as_str() else { continue };
            let YamlValue::Sequence(outer) = value else {
                continue;
            };
            for item in outer {
                let YamlValue::Sequence(inner) = item else {
                    continue;
                };
                for leaf in inner {
                    if let YamlValue::String(text) = leaf
                        && let Some((skill, id)) = text.split_once("::")
                        && !skill.is_empty()
                        && !id.is_empty()
                        && skill
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                    {
                        out.push((key.to_owned(), text.clone()));
                    }
                }
            }
        }
        out
    }

    fn frontmatter_wikilinks(fields: &YamlMapping) -> Vec<(String, WikilinkParsed)> {
        let mut out = Vec::new();
        for (key, value) in fields.iter() {
            let Some(key) = key.as_str() else { continue };
            let mut texts: Vec<&str> = Vec::new();
            match value {
                YamlValue::String(s) => texts.push(s),
                YamlValue::Sequence(items) => {
                    for item in items {
                        if let YamlValue::String(s) = item {
                            texts.push(s);
                        }
                    }
                }
                _ => {}
            }
            for text in texts {
                for wl in parse_wikilinks(text) {
                    out.push((key.to_owned(), wl));
                }
            }
        }
        out
    }

    /// Check a `target: corpus` query page's `traversal:` block (#511).
    ///
    /// Every structural defect is an error — a traversal that cannot be
    /// compiled cannot be run, so reporting it as a warning would only move
    /// the failure to whoever calls it next. An unknown RELATION is a warning:
    /// it is the one defect that might be a forward reference (the pages that
    /// will carry that key are not written yet), and a corpus is routinely
    /// seeded in an order that makes that true.
    async fn check_traversal(
        &self,
        frontmatter: &escurel_md::Frontmatter,
    ) -> Result<Vec<Issue>, IndexerError> {
        if frontmatter.page_kind != PageKind::Instance
            || frontmatter.fields.get("skill").and_then(YamlValue::as_str) != Some("query")
        {
            return Ok(Vec::new());
        }
        let fm =
            serde_json::to_value(&frontmatter.fields).unwrap_or_else(|_| serde_json::json!({}));
        let is_corpus = fm
            .get("target")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|t| t.trim() == crate::CORPUS_TARGET);
        if !is_corpus {
            // A `sql_view` query page that happens to carry a `traversal:`
            // key is not a traversal, and saying so would be noise about a
            // key this path does not read.
            return Ok(Vec::new());
        }

        let traversal = match crate::parse_traversal(&fm) {
            Ok(Some(t)) => t,
            Ok(None) => {
                return Ok(vec![Issue::error(
                    "traversal_malformed",
                    "frontmatter.traversal",
                    "`target: corpus` but the page declares no `traversal:` block — there \
                     is nothing to run",
                )]);
            }
            Err(e) => {
                return Ok(vec![
                    Issue::error(e.code(), "frontmatter.traversal", e.message().to_owned())
                        .with_suggestion(
                            "see docs/contract/agent-interface.md § stored corpus traversals",
                        ),
                ]);
            }
        };

        // `relation:` is a frontmatter KEY that links were written under. A
        // typo returns an empty result set rather than an error, which is the
        // worst shape of failure — it looks like an answer.
        let mut issues = Vec::new();
        for step in &traversal.steps {
            if !self.relation_is_known(&step.relation).await? {
                issues.push(
                    Issue::warning(
                        "traversal_unknown_relation",
                        format!("frontmatter.traversal.{}", step.relation),
                        format!(
                            "no skill declares `{}` as a `kind: link` field and no link in \
                             this corpus was written under it — a traversal over a relation \
                             nothing uses returns nothing, which reads like an answer",
                            step.relation
                        ),
                    )
                    .with_suggestion(
                        "declare it on the source skill: `fields: [{name: <relation>, \
                         kind: link, target_skill: <skill>}]`",
                    ),
                );
            }
        }
        Ok(issues)
    }

    /// Whether `relation` is a link field anybody declares or any link uses.
    ///
    /// Declared beats observed deliberately: a skill that declares
    /// `kind: link` (#508) has promised the relation exists, and a corpus
    /// seeded skill-pages-first would otherwise warn about every traversal
    /// written before its first instance.
    async fn relation_is_known(&self, relation: &str) -> Result<bool, IndexerError> {
        let conn = self.conn.lock().await;
        let used: i64 = conn.query_row(
            "SELECT count(*) FROM links WHERE src_field = ? LIMIT 1",
            duckdb::params![relation],
            |row| row.get(0),
        )?;
        if used > 0 {
            return Ok(true);
        }
        // Declared as a `kind: link` field on any skill page.
        let declared: i64 = conn.query_row(
            &format!(
                "SELECT count(*) FROM pages WHERE {} AND frontmatter::VARCHAR LIKE ?",
                crate::skill_pages::BASE_SKILL_ROWS
            ),
            duckdb::params![format!("%\"name\":\"{relation}\"%")],
            |row| row.get(0),
        )?;
        Ok(declared > 0)
    }

    /// Why `value` could not be written to `field` of `skill`, in words an agent can act on; `None`
    /// when it fits the skill's declared `fields:` (or the skill declares nothing about it). Used to
    /// refuse a `write_back` proposal at draft time, where a bad value would otherwise surface only
    /// when the upstream rejects it at promotion and leave a dead draft behind.
    ///
    /// # Errors
    /// [`IndexerError`] when the skill catalogue cannot be read.
    pub async fn field_value_problem(
        &self,
        skill: &str,
        field: &str,
        value: &serde_json::Value,
    ) -> Result<Option<String>, IndexerError> {
        let skills = self.list_skills().await?;
        let Some(f) = skills
            .iter()
            .find(|s| s.id == skill)
            .and_then(|s| s.fields.iter().find(|f| f.name == field))
        else {
            return Ok(None);
        };
        let Ok(yaml) = serde_json::from_value::<YamlValue>(value.clone()) else {
            return Ok(None);
        };
        let issues = check_field_value(f, &yaml);
        if issues.is_empty() {
            return Ok(None);
        }
        let got = value.to_string();
        Ok(Some(if f.kind == crate::FieldKind::Enum {
            format!("{field} must be one of {}; got {got}", f.values.join("|"))
        } else {
            issues[0].message.clone()
        }))
    }

    /// Resolve a set of skill slugs in a single locked DuckDB pass.
    ///
    /// Returns a map keyed by the slugs that exist as indexed skill
    /// pages (`page_type = 'skill'`); each value is that skill's
    /// [`SkillContract`] — what its instances must CARRY
    /// (`required_frontmatter`) and what shape those values must have
    /// (`fields:`, #508). A slug absent from the map is not an indexed skill —
    /// callers treat that as an `unknown_skill` issue.
    ///
    /// Both halves come from the ONE row already being read, deliberately: the
    /// typed checks must not cost a second pass over the same pages (#508 asks
    /// for exactly this — "fold it into the existing single locked pass").
    pub(crate) async fn resolve_skills(
        &self,
        slugs: &HashSet<&str>,
    ) -> Result<HashMap<String, SkillContract>, IndexerError> {
        let mut out = HashMap::new();
        if slugs.is_empty() {
            return Ok(out);
        }

        // Dynamic `IN (?, ?, …)` with bound params — never string
        // interpolation of the slugs (injection-safe).
        let placeholders = std::iter::repeat_n("?", slugs.len())
            .collect::<Vec<_>>()
            .join(", ");
        // Overlay-shadows-base determinism (REQ-LAYER-03): with a shadow
        // pair both rows match; base rows sort FIRST so the overlay's
        // frontmatter overwrites it in the map below (last write wins).
        let sql = format!(
            "SELECT slug, frontmatter::VARCHAR FROM pages \
             WHERE {rows} AND slug IN ({placeholders}) \
             ORDER BY {order}",
            rows = crate::skill_pages::BASE_SKILL_ROWS,
            order = crate::skill_pages::SKILL_LAST_SQL
        );
        let bindings: Vec<String> = slugs.iter().map(|s| (*s).to_owned()).collect();

        let conn = self.conn.lock().await;
        let mut stmt = conn.prepare(&sql)?;
        let param_refs: Vec<&dyn duckdb::ToSql> =
            bindings.iter().map(|b| b as &dyn duckdb::ToSql).collect();
        let mut rows = stmt.query(param_refs.as_slice())?;
        while let Some(row) = rows.next()? {
            let slug: String = row.get(0)?;
            let fm_json: Option<String> = row.get(1)?;
            let fm_json: Option<String> = fm_json;
            let contract = match fm_json {
                Some(s) => {
                    let fm: serde_json::Value = serde_json::from_str(&s)?;
                    SkillContract {
                        required: fm
                            .get("required_frontmatter")
                            .and_then(serde_json::Value::as_array)
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(|v| v.as_str().map(str::to_owned))
                                    .collect::<Vec<_>>()
                            })
                            .unwrap_or_default(),
                        fields: crate::parse_fields(&fm),
                        strict_required: fm
                            .get("strict_required_frontmatter")
                            .and_then(serde_json::Value::as_bool)
                            == Some(true),
                        immutable: fm.get("immutable").and_then(serde_json::Value::as_bool)
                            == Some(true),
                        freeze_when: crate::freeze::parse_freeze_when(&fm),
                        protected: crate::freeze::parse_protected(&fm),
                        unique: crate::field_rules::parse_unique(&fm)
                            .map(|(k, _)| k)
                            .unwrap_or_default(),
                        unique_accepted_only: crate::field_rules::parse_unique(&fm)
                            .is_some_and(|(_, accepted)| accepted),
                    }
                }
                None => SkillContract::default(),
            };
            out.insert(slug, contract);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod duration_tests {
    use super::is_iso_duration;

    #[test]
    fn accepts_iso_8601_durations_and_nothing_else() {
        for ok in [
            "P90D",
            "P1Y",
            "P1Y2M3D",
            "P2W",
            "PT36H",
            "P1DT12H",
            "PT1H30M5S",
        ] {
            assert!(is_iso_duration(ok), "{ok}");
        }
        for bad in [
            "", "P", "90D", "P90", "PD", "PT", "P1H", "P1DT", "p90d", "P-1D", "P1.5D", "someday",
        ] {
            assert!(!is_iso_duration(bad), "{bad}");
        }
    }
}

#[cfg(test)]
mod schedule_tests {
    use super::{PageKind, check_requires, check_schedule};

    fn codes(page_kind: PageKind, yaml: &str) -> Vec<(String, bool)> {
        let source = format!("---\nkind: skill\nid: x\n{yaml}\n---\n");
        let page = escurel_md::parse(&source).unwrap();
        check_schedule(page_kind, &page.frontmatter.fields)
            .into_iter()
            .map(|i| (i.code.clone(), i.severity == super::Severity::Error))
            .collect()
    }

    #[test]
    fn a_requires_block_is_checked_on_skill_pages_only() {
        let run = |kind: PageKind, yaml: &str| -> Vec<String> {
            let source = format!("---\nkind: skill\nid: x\n{yaml}\n---\n");
            let page = escurel_md::parse(&source).unwrap();
            check_requires(kind, &page.frontmatter.fields)
                .into_iter()
                .map(|i| i.code)
                .collect()
        };
        assert!(
            run(
                PageKind::Skill,
                "requires: {harness: codex, labels: [\"site:muc\"]}"
            )
            .is_empty()
        );
        assert!(run(PageKind::Skill, "requires: {labels: [has:sap-gui]}").is_empty());
        for bad in [
            "requires: codex",
            "requires: {labels: site:muc}",
            "requires: {zone: x}",
        ] {
            assert_eq!(run(PageKind::Skill, bad), vec!["requires_invalid"], "{bad}");
        }
        assert!(run(PageKind::Instance, "requires: codex").is_empty());
        assert_eq!(
            run(
                PageKind::Skill,
                "harness: claude\nrequires: {harness: codex}"
            ),
            vec!["requires_harness_mismatch"]
        );
        assert!(
            run(
                PageKind::Skill,
                "harness: codex\nrequires: {harness: codex}"
            )
            .is_empty()
        );
    }

    #[test]
    fn a_well_formed_schedule_and_budget_pass() {
        for yaml in [
            "schedule: \"15 7 * * 1-5\"",
            "schedule: \"*/2 * * * * *\"",
            "schedule: \"CRON_TZ=Europe/Berlin 15 7 * * 1-5\"\nschedule_budget: {runs_per_day: 5}",
        ] {
            assert!(codes(PageKind::Skill, yaml).is_empty(), "{yaml}");
        }
    }

    #[test]
    fn schedule_webhook_is_a_boolean() {
        assert!(codes(PageKind::Skill, "schedule_webhook: true").is_empty());
        assert!(
            codes(
                PageKind::Skill,
                "schedule_webhook: true\nschedule_budget: {runs_per_day: 2}"
            )
            .is_empty(),
            "a budget caps the webhook's runs too"
        );
        for bad in ["schedule_webhook: \"yes\"", "schedule_webhook: 1"] {
            assert_eq!(
                codes(PageKind::Skill, bad),
                vec![("schedule_webhook_invalid".to_owned(), true)],
                "{bad}"
            );
        }
    }

    #[test]
    fn a_bad_cron_or_zone_is_an_error() {
        for yaml in [
            "schedule: \"every monday\"",
            "schedule: \"61 * * * *\"",
            "schedule: \"CRON_TZ=Mars/Olympus 0 * * * *\"",
            "schedule: [\"0 * * * *\"]",
            "schedule: \"\"",
        ] {
            assert_eq!(
                codes(PageKind::Skill, yaml),
                vec![("schedule_invalid".to_owned(), true)],
                "{yaml}"
            );
        }
    }

    #[test]
    fn a_bad_budget_is_an_error_and_odd_ones_warn() {
        for yaml in [
            "schedule: \"0 * * * *\"\nschedule_budget: 5",
            "schedule: \"0 * * * *\"\nschedule_budget: {runs_per_day: 0}",
            "schedule: \"0 * * * *\"\nschedule_budget: {runs_per_day: -1}",
            "schedule: \"0 * * * *\"\nschedule_budget: {runs_per_day: many}",
            "schedule: \"0 * * * *\"\nschedule_budget: {}",
        ] {
            assert_eq!(
                codes(PageKind::Skill, yaml),
                vec![("schedule_budget_invalid".to_owned(), true)],
                "{yaml}"
            );
        }
        assert_eq!(
            codes(
                PageKind::Skill,
                "schedule: \"0 * * * *\"\nschedule_budget: {runs_per_day: 2, per_week: 9}"
            ),
            vec![("schedule_budget_invalid".to_owned(), false)]
        );
        assert_eq!(
            codes(PageKind::Skill, "schedule_budget: {runs_per_day: 2}"),
            vec![("schedule_budget_invalid".to_owned(), false)]
        );
    }

    #[test]
    fn only_skill_pages_are_checked() {
        assert!(codes(PageKind::Instance, "schedule: \"nonsense\"").is_empty());
    }

    #[test]
    fn thinking_is_validated_on_skills_and_agents() {
        use super::{Severity, check_agent_keys, check_thinking, parse};
        for valid in ["low", "medium", "high", "max", " HIGH "] {
            let doc = format!("---\nkind: skill\nid: s\nthinking: \"{valid}\"\n---\n");
            let parsed = parse(&doc).unwrap();
            assert!(
                check_thinking(PageKind::Skill, &parsed.frontmatter.fields).is_none(),
                "{valid}"
            );
        }
        for bad in [
            "thinking: off",
            "thinking: xhigh",
            "thinking: \"\"",
            "thinking: 3",
        ] {
            let doc = format!("---\nkind: skill\nid: s\n{bad}\n---\n");
            let parsed = parse(&doc).unwrap();
            let issue = check_thinking(PageKind::Skill, &parsed.frontmatter.fields)
                .expect("invalid thinking must emit an issue");
            assert_eq!(issue.severity, Severity::Error);
            assert_eq!(issue.code, "thinking_invalid");
            assert_eq!(issue.location, "frontmatter.thinking");
        }
        let ok_agent =
            parse("---\nkind: instance\nskill: escurel-agent\nid: a\nthinking: high\n---\n")
                .unwrap();
        assert!(check_agent_keys(PageKind::Instance, &ok_agent.frontmatter.fields).is_empty());
        let bad_agent =
            parse("---\nkind: instance\nskill: escurel-agent\nid: a\nthinking: turbo\n---\n")
                .unwrap();
        let issues = check_agent_keys(PageKind::Instance, &bad_agent.frontmatter.fields);
        assert!(
            issues.iter().any(|i| i.code == "agent_thinking_invalid"),
            "{issues:?}"
        );
    }
}
