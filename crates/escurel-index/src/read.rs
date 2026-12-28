//! Pure-relational read tools on the indexed `pages` table.
//!
//! Four of the seven agent contract read tools
//! (`docs/contract/agent-interface.md §The tool surface`) ship here:
//!
//! - [`Indexer::list_skills`] — Tier-1 skill catalogue.
//! - [`Indexer::list_instances`] — list a skill's instances, with
//!   optional `at`-based ordering and a row limit.
//! - [`Indexer::resolve`] — parse a `[[skill::id]]` wikilink and
//!   look up its target page.
//! - [`Indexer::expand`] — fetch a page's full body + frontmatter
//!   + outbound wikilinks.
//!
//! None need the embedder. Full filter expressions (`>=`, `in`,
//! `null`), ordering by arbitrary frontmatter fields, and
//! `neighbours` land in later M2 PRs.

use duckdb::params;
use escurel_md::PageKind;
use escurel_md::wikilink::{WikilinkParsed, parse_wikilinks};

use crate::skill_pages::{BASE_SKILL_ROWS, SKILL_FIRST_SQL, SKILL_LEVEL_SQL};
use crate::{Indexer, IndexerError};

/// One skill page, projected for the Tier-1 catalogue.
///
/// `is_event_typed` mirrors the convenience flag the spec defines in
/// `docs/spec/protocol.md §list_skills`: true when `at` is in
/// `required_frontmatter`. Agents use it to pick the
/// event-log code path.
#[derive(Debug, Clone, PartialEq)]
pub struct SkillInfo {
    pub id: String,
    pub description: String,
    pub required_frontmatter: Vec<String>,
    pub optional_frontmatter: Vec<String>,
    pub is_event_typed: bool,
    /// The read policy this skill declares for its instances (the
    /// `visibility:` frontmatter field; default [`Visibility::Public`]).
    pub visibility: Visibility,
    /// The frontmatter field naming the owning principal, when
    /// `visibility` is `Owner` (the `owner_field:` field). Either a direct
    /// value (e.g. `credential` → the platform `sub`) or a
    /// `[[skill::id]]` wikilink resolved to the linked instance's owner.
    pub owner_field: Option<String>,
    /// The per-CRUD group ACL this skill declares (the nested `acl:`
    /// block), or — when no `acl:` block is present but a legacy
    /// `visibility:` field is — the policy that field maps to (§4.3).
    /// `None` when the skill declares neither, so the decision falls
    /// through to the tenant default. A verb left unset inside the block
    /// (`Some(policy)` with that verb `None`) also falls through.
    pub acl: Option<AclPolicy>,
    /// `instance_acl: false`: ACL blocks stored on an instance cannot widen
    /// or narrow this skill's read or write policy; only the skill decides.
    pub instance_acl_disabled: bool,
    /// `chat: {page_bound: true}`: chat groups named `page-chat:v1:<owner>:<page>`
    /// may be bound to a page of this skill. The page's own read ACL then
    /// decides who may use the chat.
    pub chat_page_bound: bool,
    /// The backend that materialises and reads this skill's instances,
    /// parsed from the skill page's `backend:` block. Absent block ⇒
    /// [`BackendKind::Markdown`](crate::BackendKind) (every skill today).
    pub backend: crate::backend::BackendBinding,
    /// The page's `layer:` frontmatter (REQ-LAYER-01/04):
    /// `base@<pack>@<version>` for a skill imported from a subscribed pack
    /// (read-only at this node), `None` for a tenant-authored skill (the
    /// `overlay` default — every pre-layer page).
    pub layer: Option<String>,
    /// When this tenant-authored skill SHADOWS a pack-imported base skill
    /// of the same id (REQ-LAYER-03): the shadowed base's
    /// `base@<pack>@<version>` pin. The catalogue reports one entry per
    /// skill id — the overlay — carrying this pin; the base row is folded
    /// away, never listed twice.
    pub shadows: Option<String>,
    /// The human-in-the-loop policy this skill declares (the `autonomy:`
    /// field). `None` when the key is absent **or** carries an unrecognised
    /// value — see [`Autonomy`] for why those two collapse rather than the
    /// unrecognised one resolving to a policy.
    pub autonomy: Option<Autonomy>,
    /// `summary:` — the one-line purpose the workbench shows in a skill
    /// list (workbench backend P2-7). `None` when absent.
    pub summary: Option<String>,
    /// `harness:` — the adapter this skill asks to run on. Advisory here;
    /// the runner honours it within its allow-list.
    pub harness: Option<String>,
    /// `model:` — the model id this skill asks to run on. Advisory here; the
    /// runner honours it within `ESCUREL_RUNNER_MODEL_ALLOW`.
    pub model: Option<String>,
    /// `thinking:` — canonical thinking level (`low` | `medium` | `high` | `max`).
    /// `None` when undeclared or unrecognised (`validate` reports the latter).
    pub thinking: Option<escurel_types::runtime::ThinkingLevel>,
    /// `schedule:` — the cron expression the runner fires this skill on (#819), as written.
    /// `None` when undeclared. Shape is `check_schedule`'s concern, not this projection's.
    pub schedule: Option<String>,
    /// `schedule:` is declared but cannot be read (not a string, or does not parse); `schedule`
    /// then carries it as written. Projected so a typo is visible, not a silent no-op.
    pub schedule_invalid: bool,
    /// `schedule_budget: {runs_per_day}` — `None` when undeclared or not a positive count.
    pub schedule_budget: Option<escurel_types::ScheduleBudget>,
    /// `schedule_webhook: true` — a signed `POST /hooks/schedule/<skill>` may fire this skill
    /// (#827). Anything but `true` is `false`.
    pub schedule_webhook: bool,
    /// `requires: {harness, labels}` (#818) — what a runner needs to take this skill's work.
    /// A malformed one is kept as `invalid` (satisfied by nobody), never dropped.
    pub requires: Option<escurel_types::runtime::Requires>,
    /// `folder:` — the `/` path placing this skill in a tree. `None` when undeclared.
    pub folder: Option<String>,
    /// `role:` — `record` | `process` | `report` | `helper` as written. `None` when undeclared.
    pub role: Option<String>,
    /// `tags:` — the string entries of the OKF `tags:` list. Empty when undeclared.
    pub tags: Vec<String>,
    /// `title:` — OKF display title.
    pub title: Option<String>,
    /// `resource:` — OKF external resource link.
    pub resource: Option<String>,
    /// `generated:` / `verified:` / `status:` / `stale_after:` — the OKF provenance keys, as written.
    pub generated: Option<String>,
    pub verified: Option<String>,
    pub status: Option<String>,
    pub stale_after: Option<String>,
    /// `sources:` — the entries of the OKF `sources:` list (strings or `{title, url}` objects).
    pub sources: Vec<serde_json::Value>,
    /// `viewer:` — Peacock's `{report, param}` as written.
    pub viewer: Option<escurel_types::SkillViewer>,
    pub overview: Option<escurel_types::SkillOverview>,
    /// `actions:` — the object-form actions this skill declares (see
    /// `escurel_types::SkillAction`). Empty when undeclared: no restriction on cascades.
    pub actions: Vec<escurel_types::SkillAction>,
    /// `cascade:` — where a confirmed write cascades (`target`: a page id or
    /// `produced`) and how deep (`max_depth`). `None` when undeclared.
    pub cascade: Option<CascadePolicy>,
    /// The parameters ONE RUN of this skill takes (the `params:` block,
    /// heron#11 / CR-7), in declaration order. Empty for every skill that
    /// declares none — which is every skill that predates the key.
    ///
    /// Distinct from [`required_frontmatter`](Self::required_frontmatter),
    /// which is the shape of the INSTANCES this skill produces. The two
    /// nearly coincide for an instance-creating skill and have nothing to do
    /// with each other for a report skill parameterised by window and
    /// grouping.
    pub params: Vec<SkillParam>,
    /// What this skill's INSTANCES look like (the `fields:` block, #508) —
    /// the typed counterpart to `required_frontmatter`'s key-name list. Empty
    /// when the skill declares none, which is every skill that predates
    /// typing and behaves exactly as it did.
    pub fields: Vec<SkillField>,
    /// The declared layout of this skill's instance bodies (the `blocks:`
    /// sequence, workbench backend P3-5), in the author's order. Empty when
    /// undeclared. Pass-through only.
    pub blocks: Vec<SkillBlock>,
    /// `freeze_when: {field: value}`: while a stored instance's `field` equals one of the values,
    /// the instance is frozen (`instance_frozen`). `None` when undeclared or malformed.
    pub freeze_when: Option<(String, Vec<String>)>,
    /// `protected: [delete, move]`: the removal actions refused for this skill's instances
    /// (`instance_protected`). Empty when undeclared.
    pub protected: Vec<String>,
    /// `search: {hidden, exact}`: whether this skill's instances stay out of a default search,
    /// and which fields reveal one by exact value ([`crate::search_visibility`]).
    pub search: crate::search_visibility::SearchSetting,
}

/// One invocation parameter a skill page declares via `params:`
/// (heron#11 / CR-7).
///
/// Escurel does not execute skills and never binds these values — it reports
/// what the page declares, so a client can build an input form from
/// `list_skills` alone. The field set is exactly what an A2UI `form` field
/// needs (`name`, `label`, `kind`, `required`) so the surface renders with no
/// mapping layer in between.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillParam {
    /// The parameter name, as the caller passes it.
    pub name: String,
    /// What the parameter holds, normalised to the renderable set.
    pub kind: ParamKind,
    /// Whether a run must supply it. Omitted `required:` ⇒ `false`:
    /// declaring a parameter is not the same as demanding it.
    pub required: bool,
    /// A human caption. `None` ⇒ the client falls back to `name`.
    pub label: Option<String>,
    /// Prose for the author of the run (`"e.g. 30d"`).
    pub description: Option<String>,
}

/// The type of a declared invocation parameter.
///
/// Deliberately the three A2UI `form` kinds and no more: a client renders
/// one of these directly, and a wider vocabulary would need a mapping layer
/// at every consumer. Query pages declare a richer `type:` set (`date`,
/// `number`) because their values are BOUND to SQL; these are only rendered.
///
/// **Unlike [`Autonomy`] this type has a `Default`, and the fallback
/// direction is opposite.** An unreadable `autonomy:` is dropped, because
/// only an explicit `auto` may switch a human gate off. An unreadable
/// `kind:` degrades to [`ParamKind::String`] and the parameter is still
/// reported, because dropping it would delete a possibly-REQUIRED field from
/// a generated form: the run would then be invoked without it and fail with
/// nothing on the page to explain why. An over-permissive text box
/// under-validates; a missing box loses data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ParamKind {
    #[default]
    String,
    Integer,
    Boolean,
}

impl ParamKind {
    /// Wire string, as it appears on `list_skills`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            ParamKind::String => "string",
            ParamKind::Integer => "integer",
            ParamKind::Boolean => "boolean",
        }
    }

    /// The three renderable kinds, in declaration order. Used to build the
    /// validator's suggestion so the message cannot drift from the enum.
    #[must_use]
    pub fn recognised() -> [ParamKind; 3] {
        [ParamKind::String, ParamKind::Integer, ParamKind::Boolean]
    }

    /// Parse a declared kind. Whitespace and case are normalised, and the
    /// short spellings an author arrives with from the query-page `params:`
    /// idiom (`text`, `int`, `bool`) are accepted as synonyms. Anything else
    /// is `None` — see the type's doc comment for what the projection then
    /// does with it, and note that `None` is what lets `validate` tell the
    /// author while the catalogue still degrades gracefully.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "string" | "text" | "str" => Some(ParamKind::String),
            "integer" | "int" => Some(ParamKind::Integer),
            "boolean" | "bool" => Some(ParamKind::Boolean),
            _ => None,
        }
    }
}

/// One INSTANCE field a skill page declares via `fields:` (#508).
///
/// [`SkillParam`] describes what one RUN of a skill takes; this describes what
/// its INSTANCES look like. Same parser shape, same issue-emission style, same
/// `list_skills` surfacing — deliberately, because two schema mechanisms in one
/// system eventually disagree about which one is authoritative.
#[derive(Debug, Clone, PartialEq)]
pub struct SkillField {
    /// The frontmatter key this constrains.
    pub name: String,
    /// What may be in it, normalised to the closed set.
    pub kind: FieldKind,
    /// The allowed values for [`FieldKind::Enum`]. Empty for every other
    /// kind, and an enum with none constrains nothing (which `validate`
    /// reports on the skill page rather than on every instance).
    pub values: Vec<String>,
    /// For [`FieldKind::Link`]: the skills a linked instance may belong to
    /// (`to: a` or `to: [a, b]`; a value resolves if it is an instance of any).
    pub target_skills: Vec<String>,
    /// Whether an instance must carry it. Omitted `required:` ⇒ `false`:
    /// declaring a field is not the same as demanding it.
    pub required: bool,
    /// Inclusive numeric bounds, for `int`/`float`.
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// A human caption and prose, for a generated instance form.
    pub label: Option<String>,
    pub description: Option<String>,
    /// `render:` — how a client shows the value (workbench backend P3-5):
    /// `text | markdown | date | datetime | money | link | badge`. Passed
    /// through verbatim, even unrecognised (`validate` warns
    /// `field_render_unknown`; a client ignores a hint it does not know).
    /// `None` when undeclared. Nothing in the gateway keys off it.
    pub render: Option<String>,
    /// `immutable: true` — once the instance exists, this key may not change
    /// (`validate` reports `field_immutable`).
    pub immutable: bool,
    /// `non_blank: true` — a present value may not be empty or whitespace
    /// (`field_blank`).
    pub non_blank: bool,
    /// For a [`FieldKind::Link`] with a target skill: the chain of this link
    /// through instances of that same skill may not return to its start
    /// (`relation_cycle`).
    pub acyclic: bool,
    /// `format:` — a refinement of a string field. Only `date` is recognised
    /// (`YYYY-MM-DD`); an unrecognised format constrains nothing.
    pub format: Option<String>,
    /// `required_when: {other_field: value}` or `{other_field: [v1, v2]}` — the
    /// field is required while `other_field` equals one of the values
    /// (compared as text). A single value is a one-element list.
    pub required_when: Option<(String, Vec<String>)>,
    /// `frozen_by_parent: true` on a link field: an instance whose link points at a frozen page is
    /// frozen too (`instance_frozen`).
    pub frozen_by_parent: bool,
    /// `max_items: <n>` — the field holds at most `n` values: a list counts its
    /// entries, a scalar counts as one (`field_max_items`). `None` when
    /// undeclared or not a positive whole number (which `validate` reports on
    /// the skill page as `fields_malformed`).
    pub max_items: Option<u64>,
}

/// One block of a skill's declared instance body layout (the `blocks:`
/// sequence, workbench backend P3-5): the anchor a client renders the block
/// under, its caption and its kind. Pass-through only — the gateway neither
/// enforces the layout nor reads the body by it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillBlock {
    pub anchor: String,
    pub title: Option<String>,
    pub kind: Option<String>,
}

/// Project the `blocks:` sequence from a skill page's indexed frontmatter,
/// in the author's order. Entries without an `anchor:` — and a `blocks:`
/// that is not a sequence — yield nothing here and a `blocks_malformed`
/// error from `validate`.
pub fn parse_blocks(fm: &serde_json::Value) -> Vec<SkillBlock> {
    let text = |item: &serde_json::Value, key: &str| {
        item.get(key)
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
    };
    fm.get("blocks")
        .and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    Some(SkillBlock {
                        anchor: text(item, "anchor")?,
                        title: text(item, "title"),
                        kind: text(item, "kind"),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// What an instance field may hold.
///
/// Closed, like [`ParamKind`], and for the same reason — every consumer that
/// renders or projects one of these needs a finite set to switch on. Wider than
/// `ParamKind` because these values are STORED and filtered on, not only
/// rendered: `date` and `float` are what make a typed `list_instances` filter
/// possible, which is the point of declaring a type at all.
///
/// An unrecognised `kind:` degrades to [`FieldKind::String`] with a warning,
/// the same fallback direction `ParamKind` takes: an over-permissive field
/// under-validates, a dropped field loses the declaration entirely.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FieldKind {
    #[default]
    String,
    Integer,
    Float,
    Boolean,
    Date,
    DateTime,
    Enum,
    Link,
}

impl FieldKind {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            FieldKind::String => "string",
            FieldKind::Integer => "int",
            FieldKind::Float => "float",
            FieldKind::Boolean => "bool",
            FieldKind::Date => "date",
            FieldKind::DateTime => "datetime",
            FieldKind::Enum => "enum",
            FieldKind::Link => "link",
        }
    }

    /// The closed set, in declaration order. Used to build the validator's
    /// suggestion so the message cannot drift from the enum.
    #[must_use]
    pub fn recognised() -> [FieldKind; 8] {
        [
            FieldKind::String,
            FieldKind::Integer,
            FieldKind::Float,
            FieldKind::Boolean,
            FieldKind::Date,
            FieldKind::DateTime,
            FieldKind::Enum,
            FieldKind::Link,
        ]
    }

    /// Parse a declared kind, accepting the spellings authors actually write.
    /// `None` is what lets `validate` tell the author while the projection
    /// still degrades to `String`.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "string" | "text" | "str" => Some(FieldKind::String),
            "int" | "integer" => Some(FieldKind::Integer),
            "float" | "number" | "double" | "decimal" => Some(FieldKind::Float),
            "bool" | "boolean" => Some(FieldKind::Boolean),
            "date" => Some(FieldKind::Date),
            "datetime" | "timestamp" => Some(FieldKind::DateTime),
            "enum" => Some(FieldKind::Enum),
            "link" | "wikilink" | "ref" => Some(FieldKind::Link),
            _ => None,
        }
    }
}

/// Project one `fields:` entry, given its name and its attribute object.
fn field_from(name: &str, attrs: &serde_json::Value) -> SkillField {
    let text = |key: &str| {
        attrs
            .get(key)
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
    };
    let number = |key: &str| attrs.get(key).and_then(serde_json::Value::as_f64);
    let flag = |key: &str| {
        attrs
            .get(key)
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false)
    };
    SkillField {
        name: name.to_owned(),
        // `type:` is accepted as a synonym for `kind:`, as on `params:`.
        kind: text("kind")
            .or_else(|| text("type"))
            .and_then(|k| FieldKind::parse(&k))
            .unwrap_or_default(),
        values: attrs
            .get("values")
            .and_then(serde_json::Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_owned))
                    .collect()
            })
            .unwrap_or_default(),
        target_skills: ["to", "target_skill", "skill"]
            .iter()
            .map(|k| target_list(attrs.get(*k)))
            .find(|l| !l.is_empty())
            .unwrap_or_default(),
        required: attrs
            .get("required")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        min: number("min"),
        max: number("max"),
        label: text("label"),
        description: text("description"),
        render: text("render"),
        immutable: flag("immutable"),
        non_blank: flag("non_blank"),
        acyclic: flag("acyclic"),
        format: text("format"),
        required_when: attrs.get("required_when").and_then(parse_required_when),
        frozen_by_parent: flag("frozen_by_parent"),
        max_items: attrs
            .get("max_items")
            .and_then(serde_json::Value::as_u64)
            .filter(|n| *n > 0),
    }
}

/// Project the `fields:` block from a skill page's indexed frontmatter.
///
/// Reads the same two shapes [`parse_params`] does — a sequence of
/// `{name: …, kind: …}` entries (which preserves the author's order, and so
/// the layout of a generated form) or a mapping of `name: {kind: …}`.
/// Anything else, and any entry without a `name`, yields nothing here and an
/// error-severity finding from `validate`: there is no field to degrade to
/// when the declaration has no key to constrain.
#[must_use]
pub fn parse_fields(fm: &serde_json::Value) -> Vec<SkillField> {
    let Some(raw) = fm.get("fields") else {
        return Vec::new();
    };
    if let Some(arr) = raw.as_array() {
        return arr
            .iter()
            .filter_map(|item| {
                let name = item.get("name").and_then(serde_json::Value::as_str)?;
                Some(field_from(name, item))
            })
            .collect();
    }
    if let Some(obj) = raw.as_object() {
        return obj
            .iter()
            .map(|(name, attrs)| field_from(name, attrs))
            .collect();
    }
    Vec::new()
}

/// Project one `params:` entry, given its name and its attribute object.
fn param_from(name: &str, attrs: &serde_json::Value) -> SkillParam {
    let text = |key: &str| {
        attrs
            .get(key)
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
    };
    SkillParam {
        name: name.to_owned(),
        // `type:` is accepted as a synonym for `kind:` because that is the
        // spelling the query-page `params:` idiom uses; `kind:` wins when
        // both are present, being the key this block actually documents.
        kind: text("kind")
            .or_else(|| text("type"))
            .and_then(|k| ParamKind::parse(&k))
            .unwrap_or_default(),
        required: attrs
            .get("required")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        label: text("label"),
        description: text("description"),
    }
}

/// Project the `params:` block from a skill page's indexed frontmatter.
///
/// Two shapes are read, because two are in the wild:
///
/// - a **sequence** of `{name: …, kind: …}` entries — the idiom escurel
///   already uses for `params:` on query pages, and the only shape that
///   preserves the author's field order for a generated form;
/// - a **mapping** of `name: {kind: …}` — the shape CR-7 proposed. Its order
///   is the indexed frontmatter's key order, which is deterministic but not
///   the author's; an author who cares about form layout wants the sequence.
///
/// Anything else — and any sequence entry without a `name` — yields nothing
/// here and an error-severity finding from `validate`: there is no field to
/// degrade to when the parameter has no name to pass it under.
fn parse_params(fm: &serde_json::Value) -> Vec<SkillParam> {
    let Some(raw) = fm.get("params") else {
        return Vec::new();
    };
    if let Some(arr) = raw.as_array() {
        return arr
            .iter()
            .filter_map(|item| {
                let name = item.get("name").and_then(serde_json::Value::as_str)?;
                Some(param_from(name, item))
            })
            .collect();
    }
    if let Some(obj) = raw.as_object() {
        return obj
            .iter()
            .map(|(name, attrs)| param_from(name, attrs))
            .collect();
    }
    Vec::new()
}

/// A skill's per-CRUD group grants. Each verb is a list of group names
/// (`public`/`owner`/`admin` are reserved; anything else is a custom
/// group). A verb left `None` is *omitted* — it falls through to the
/// tenant default — which is distinct from an explicit empty list
/// (`Some(vec![])`, "no group may", admin-only).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AclPolicy {
    pub read: Option<Vec<String>>,
    pub create: Option<Vec<String>>,
    pub update: Option<Vec<String>>,
    pub delete: Option<Vec<String>>,
    /// Groups that may `create_draft` an instance of this skill without a write grant (the draft is
    /// still validated, and promotion still checks `create`/`update`). Skill-level only: no tenant
    /// default, no instance override.
    pub propose: Option<Vec<String>>,
    /// Groups that may read EVERY event whose `label_skill` is this skill, objectless or filed, and
    /// file such an unassigned event into an instance they can read. Skill-level only.
    pub read_events: Option<Vec<String>>,
    /// Groups that may read an instance of this skill when an event they read through
    /// [`Self::read_events`] references it by `[[skill::id]]` in its body and the event's capturer
    /// may read it. Skill-level only; only ever widens.
    pub read_referenced: Option<Vec<String>>,
    /// Groups that, when role-restricted, may capture a reply under this skill's label into a
    /// root event of ANOTHER label they can read. Skill-level only.
    pub reply_into: Option<Vec<String>>,
}

impl AclPolicy {
    /// Legacy `visibility: public` → open read, admin-only writes
    /// (preserves today's "public is admin-write-only").
    fn legacy_public() -> Self {
        Self {
            read: Some(vec!["public".to_owned()]),
            create: Some(vec!["admin".to_owned()]),
            update: Some(vec!["admin".to_owned()]),
            delete: Some(vec!["admin".to_owned()]),
            ..Self::default()
        }
    }

    /// Legacy `visibility: owner` → owner-only for every verb.
    fn legacy_owner() -> Self {
        let owner = || Some(vec!["owner".to_owned()]);
        Self {
            read: owner(),
            create: owner(),
            update: owner(),
            delete: owner(),
            ..Self::default()
        }
    }
}

/// Parse a named per-CRUD ACL object (`acl` on a skill, `acl_defaults`
/// on the meta-skill) from frontmatter. Each verb present is projected;
/// a verb omitted stays `None`. Returns `None` when `key` is absent or
/// not an object.
pub(crate) fn parse_named_acl(fm: &serde_json::Value, key: &str) -> Option<AclPolicy> {
    let block = fm.get(key).and_then(serde_json::Value::as_object)?;
    let verb = |name: &str| -> Option<Vec<String>> {
        block
            .get(name)
            .and_then(serde_json::Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
    };
    Some(AclPolicy {
        read: verb("read"),
        create: verb("create"),
        update: verb("update"),
        delete: verb("delete"),
        propose: verb("propose"),
        read_events: verb("read_events"),
        read_referenced: verb("read_referenced"),
        reply_into: verb("reply_into"),
    })
}

/// Parse the nested `acl:` block from a skill's frontmatter, or derive
/// it from the legacy `visibility:` field. Returns `None` when the skill
/// declares neither (→ tenant default). An explicit `acl:` block always
/// wins over `visibility:`; a verb omitted *within* the block stays
/// `None` (falls through per-verb).
fn parse_skill_acl(fm: &serde_json::Value) -> Option<AclPolicy> {
    if let Some(block) = parse_named_acl(fm, "acl") {
        return Some(block);
    }
    // No acl block: derive from a *present* legacy visibility field only.
    match fm.get("visibility").and_then(serde_json::Value::as_str) {
        Some("owner") => Some(AclPolicy::legacy_owner()),
        Some(_) => Some(AclPolicy::legacy_public()),
        None => None,
    }
}

/// If `raw` is a `[[skill::id]]` wikilink, return it verbatim for
/// resolution (the owner-field indirection); `None` for a plain value.
pub(crate) fn first_wikilink_target(raw: &str) -> Option<String> {
    parse_wikilinks(raw)
        .into_iter()
        .find_map(|wl| match (wl.skill.as_deref(), wl.id.as_deref()) {
            (Some(_), Some(id)) if !id.is_empty() => Some(raw.to_owned()),
            _ => None,
        })
}

/// The read policy a skill page declares via `visibility:`. Instances of
/// an `Owner`-visibility skill are readable only by their owning principal
/// (and the admin role); `Public` is the default and means any
/// authenticated caller in the tenant may read. Enforced deterministically
/// on the read path — never by an LLM or agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Visibility {
    #[default]
    Public,
    Owner,
}

/// The human-in-the-loop policy a skill page declares via `autonomy:`
/// (heron#5 / CR-1): whether a change DERIVED from this skill may commit
/// directly, or must be held for a person.
///
/// Escurel does not act on the policy — the gateway stays automation-free.
/// It recognises the key so an author's typo is caught at authoring time
/// rather than silently reinterpreted by whichever consumer reads the page.
///
/// **There is deliberately no `Default`, and [`parse`](Autonomy::parse)
/// returns `Option`.** An unrecognised value must never resolve to
/// [`Autonomy::Auto`]: `autonomy: atuo` reading as "commit without a gate"
/// is a data-governance incident, not a bug. `None` — absent *or*
/// unrecognised — is the fail-closed answer, and consumers treat it as
/// "needs review" (cf. `heron_core::Autonomy::parse`, which folds exactly
/// these cases onto `Review`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Autonomy {
    /// A write derived from this skill commits directly.
    Auto,
    /// The write is held for human approval before it lands.
    Review,
    /// As `Review`, plus an out-of-band notification.
    Confirm,
}

impl Autonomy {
    /// Wire string, as it appears in frontmatter and on `list_skills`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Autonomy::Auto => "auto",
            Autonomy::Review => "review",
            Autonomy::Confirm => "confirm",
        }
    }

    /// The three recognised values, in declaration order. Used to build the
    /// validator's suggestion so the message cannot drift from the enum.
    #[must_use]
    pub fn recognised() -> [Autonomy; 3] {
        [Autonomy::Auto, Autonomy::Review, Autonomy::Confirm]
    }

    /// Parse a declared value. Whitespace and case are normalised — an
    /// author who wrote `Auto` meant `auto`. Anything else is `None`; see
    /// the type's doc comment for why that is not `Auto`.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Autonomy::Auto),
            "review" => Some(Autonomy::Review),
            "confirm" => Some(Autonomy::Confirm),
            _ => None,
        }
    }
}

/// A skill's `cascade:` block (workbench backend P2-7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CascadePolicy {
    /// A page id, or the sentinel `produced` (the page the run wrote).
    pub target: Option<String>,
    /// The deepest hop this skill's cascades may reach; the runner caps it
    /// further by its own `ESCUREL_RUNNER_MAX_DEPTH`.
    pub max_depth: Option<u32>,
}

fn parse_cascade(fm: &serde_json::Value) -> Option<CascadePolicy> {
    let c = fm.get("cascade")?;
    let obj = c.as_object()?;
    Some(CascadePolicy {
        target: obj
            .get("target")
            .and_then(serde_json::Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        max_depth: obj
            .get("max_depth")
            .and_then(serde_json::Value::as_u64)
            .map(|d| d.min(u64::from(u32::MAX)) as u32),
    })
}

/// Project `schedule:` as written, and whether it is unreadable: a value that is not a string is
/// carried as its JSON text, so the author sees what the runner refused.
fn parse_schedule(fm: &serde_json::Value) -> (Option<String>, bool) {
    match fm.get("schedule") {
        None | Some(serde_json::Value::Null) => (None, false),
        Some(serde_json::Value::String(_)) => match trimmed_str(fm, "schedule") {
            Some(expr) => {
                let invalid = escurel_types::schedule::CronSchedule::parse(&expr).is_err();
                (Some(expr), invalid)
            }
            None => (None, false),
        },
        Some(other) => (Some(other.to_string()), true),
    }
}

/// Project `schedule_budget: {runs_per_day: N}`. A budget that is declared but not a positive `u32`
/// is carried as `invalid` (and a cap of `0`), never dropped: dropping it would read a malformed cap
/// as no cap. `check_schedule` is what tells the author.
fn parse_schedule_budget(fm: &serde_json::Value) -> Option<escurel_types::ScheduleBudget> {
    let declared = fm.get("schedule_budget").filter(|v| !v.is_null())?;
    let runs_per_day = declared
        .get("runs_per_day")
        .and_then(serde_json::Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| *n > 0);
    Some(match runs_per_day {
        Some(runs_per_day) => escurel_types::ScheduleBudget {
            runs_per_day,
            invalid: false,
        },
        None => escurel_types::ScheduleBudget {
            runs_per_day: 0,
            invalid: true,
        },
    })
}

/// Project `autonomy:` from a skill page's indexed frontmatter.
///
/// An ABSENT key is `Auto`: the default the gateway's write gate
/// (`autonomy_requires_review`), the runner and every client share (BRD
/// chat-agent Q2, owner decision 2026-10-25), reported as such so a client
/// never has to guess it. `None` is left for a key that is present but not
/// understood — not a string (`autonomy: [auto]`) or not one of the three —
/// which fails closed: a client reads an omitted field as "hold for review",
/// so a typo never reads as `auto`.
fn parse_autonomy(fm: &serde_json::Value) -> Option<Autonomy> {
    match fm.get("autonomy") {
        None | Some(serde_json::Value::Null) => Some(Autonomy::Auto),
        Some(v) => Autonomy::parse(v.as_str()?),
    }
}

/// One instance page, projected for [`Indexer::list_instances`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceInfo {
    pub page_id: String,
    pub skill: String,
    /// Full frontmatter as a JSON object (for the agent to project
    /// skill-specific fields).
    pub frontmatter: serde_json::Value,
    /// Mirrored `frontmatter.at` if the instance is event-typed,
    /// else `None`. RFC 3339 string form.
    pub at: Option<String>,
}

/// Sort direction for [`Indexer::list_instances`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderDir {
    Asc,
    Desc,
}

impl Indexer {
    /// Return every skill page in the tenant's index.
    ///
    /// The spec lists this under the "kind" axis as the Tier-1
    /// catalogue (`docs/contract/agent-interface.md §The tool
    /// surface`). One row per `page_type = 'skill'`.
    pub async fn list_skills(&self) -> Result<Vec<SkillInfo>, IndexerError> {
        self.skills_where("", &[]).await
    }

    /// The skill `id` (its overlay when one shadows a base-layer skill), or
    /// `None` when no skill page has that id. One indexed lookup rather than
    /// the whole catalogue, for a caller that names one skill per request.
    pub async fn skill(&self, id: &str) -> Result<Option<SkillInfo>, IndexerError> {
        Ok(self
            .skills_where(
                " AND coalesce(json_extract_string(frontmatter, '$.id'), page_id) = ?",
                &[id],
            )
            .await?
            .into_iter()
            .next())
    }

    /// The page ids of the skill pages declaring `id`, the ones that define it
    /// first (`skill_page_level`, then page id), for a decision that has to read
    /// the page itself. A branch's overlay pages are not listed.
    pub async fn skill_page_ids(&self, id: &str) -> Result<Vec<String>, IndexerError> {
        let conn = self.conn.lock().await;
        let mut stmt = conn.prepare(&format!(
            "SELECT page_id FROM pages \
             WHERE {BASE_SKILL_ROWS} \
               AND coalesce(json_extract_string(frontmatter, '$.id'), page_id) = ? \
             ORDER BY {SKILL_FIRST_SQL}",
        ))?;
        let rows = stmt.query_map(duckdb::params![id], |row| row.get::<_, String>(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The skills matching `filter` (an SQL fragment ANDed onto
    /// [`BASE_SKILL_ROWS`], bound to `binds`), one entry per id.
    async fn skills_where(
        &self,
        filter: &str,
        binds: &[&str],
    ) -> Result<Vec<SkillInfo>, IndexerError> {
        let conn = self.conn.lock().await;
        let mut stmt = conn.prepare(&format!(
            "SELECT page_id, frontmatter::VARCHAR \
             FROM pages \
             WHERE {BASE_SKILL_ROWS}{filter} \
             ORDER BY page_id"
        ))?;
        let rows = stmt.query_map(duckdb::params_from_iter(binds.iter()), |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;

        let mut out = Vec::new();
        // Each row's level, in step with `out`.
        let mut levels = Vec::new();
        for row in rows {
            let (page_id, fm_json) = row?;
            let fm: serde_json::Value = serde_json::from_str(&fm_json)?;
            let schedule = parse_schedule(&fm);
            levels.push(escurel_types::skill_page_level(&page_id));
            out.push(SkillInfo {
                id: skill_id(&fm).unwrap_or(page_id),
                description: fm
                    .get("description")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                required_frontmatter: string_array_field(&fm, "required_frontmatter"),
                optional_frontmatter: string_array_field(&fm, "optional_frontmatter"),
                is_event_typed: string_array_field(&fm, "required_frontmatter")
                    .iter()
                    .any(|k| k == "at"),
                visibility: match fm.get("visibility").and_then(serde_json::Value::as_str) {
                    Some("owner") => Visibility::Owner,
                    _ => Visibility::Public,
                },
                owner_field: fm
                    .get("owner_field")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned),
                acl: parse_skill_acl(&fm),
                instance_acl_disabled: fm
                    .get("instance_acl")
                    .is_some_and(|v| v.as_bool() == Some(false) || v.as_str() == Some("false")),
                chat_page_bound: fm
                    .get("chat")
                    .and_then(|c| c.get("page_bound"))
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false),
                fields: parse_fields(&fm),
                backend: crate::backend::BackendBinding::parse(&fm),
                layer: fm
                    .get("layer")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned),
                shadows: None,
                autonomy: parse_autonomy(&fm),
                summary: fm
                    .get("summary")
                    .and_then(serde_json::Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned),
                harness: fm
                    .get("harness")
                    .and_then(serde_json::Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned),
                model: fm
                    .get("model")
                    .and_then(serde_json::Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned),
                thinking: fm
                    .get("thinking")
                    .and_then(serde_json::Value::as_str)
                    .and_then(escurel_types::runtime::ThinkingLevel::parse),
                schedule: schedule.0,
                schedule_invalid: schedule.1,
                schedule_budget: parse_schedule_budget(&fm),
                schedule_webhook: fm.get("schedule_webhook")
                    == Some(&serde_json::Value::Bool(true)),
                requires: escurel_types::runtime::Requires::declared(fm.get("requires")),
                folder: trimmed_str(&fm, "folder"),
                role: trimmed_str(&fm, "role"),
                tags: string_array_field(&fm, "tags"),
                title: trimmed_str(&fm, "title"),
                resource: trimmed_str(&fm, "resource"),
                generated: scalar_text(&fm, "generated"),
                verified: scalar_text(&fm, "verified"),
                status: trimmed_str(&fm, "status"),
                stale_after: scalar_text(&fm, "stale_after"),
                sources: sources_field(&fm),
                viewer: parse_viewer(&fm),
                overview: fm
                    .get("overview")
                    .and_then(|v| serde_json::from_value(v.clone()).ok()),
                actions: parse_actions(&fm),
                cascade: parse_cascade(&fm),
                params: parse_params(&fm),
                blocks: parse_blocks(&fm),
                freeze_when: crate::freeze::parse_freeze_when(&fm),
                protected: crate::freeze::parse_protected(&fm),
                search: crate::search_visibility::parse_search(&fm),
            });
        }

        // One page speaks for an id: the first by `skill_page_level`, then page id (the rows
        // come in page-id order).
        let mut winner: std::collections::HashMap<&str, (u8, usize)> =
            std::collections::HashMap::new();
        for (row, (s, level)) in out.iter().zip(&levels).enumerate() {
            let entry = winner.entry(&s.id).or_insert((*level, row));
            if *level < entry.0 {
                *entry = (*level, row);
            }
        }
        let winners: std::collections::HashSet<usize> =
            winner.into_values().map(|(_, row)| row).collect();
        // Fold shadows (REQ-LAYER-03): the tenant's page over a pack's carries the shadowed
        // base's pin, so agents never see the same skill id twice.
        let base_pins: std::collections::HashMap<String, String> = out
            .iter()
            .filter_map(|s| {
                s.layer
                    .as_deref()
                    .filter(|l| l.starts_with("base@"))
                    .map(|l| (s.id.clone(), l.to_owned()))
            })
            .collect();
        let mut row = 0;
        out.retain(|_| {
            row += 1;
            winners.contains(&(row - 1))
        });
        for s in &mut out {
            if !s.layer.as_deref().is_some_and(|l| l.starts_with("base@"))
                && let Some(pin) = base_pins.get(&s.id)
            {
                s.shadows = Some(pin.clone());
            }
        }
        Ok(out)
    }

    /// Return instances of `skill`, optionally ordered by `at_ts`,
    /// filtered by a single frontmatter `(key, value)`, and capped
    /// at `limit` rows.
    ///
    /// Ordering uses the denormalised `at_ts` column on `pages`
    /// (mirrored from `frontmatter.at` at write time), so the
    /// event-log scan `list_instances('meeting', Some(Desc), …)`
    /// is index-served by the `pages_skill_at` composite index.
    ///
    /// `filter` matches a top-level frontmatter field by its string
    /// value, e.g. `Some(("source", "gmail"))` for the source-inbox
    /// view. It compares `json_extract_string(frontmatter, '$.<key>')`
    /// directly against the canonical stored frontmatter — there is no
    /// separate `frontmatter_index` to keep in sync.
    ///
    /// `as_of` is the time-travel cut: when `Some`, only instances born
    /// at or before that RFC 3339 instant are returned
    /// (`at_ts <= as_of`). Untimed instances (`at_ts IS NULL`) are
    /// always present — they are not events on the timeline.
    ///
    /// `scenario` selects a what-if overlay. `None` returns only the
    /// shared base (`scenario IS NULL`). `Some("B")` returns base ∪ the
    /// `B` overlay, and where both carry the same `slug` the overlay
    /// wins (`QUALIFY ROW_NUMBER() … ORDER BY scenario NULLS LAST = 1`),
    /// so a B-overlay overrides its base twin and B-only instances appear.
    pub async fn list_instances(
        &self,
        skill: &str,
        order_by_at: Option<OrderDir>,
        limit: Option<usize>,
        filter: Option<(&str, &str)>,
        as_of: Option<&str>,
        scenario: Option<&str>,
    ) -> Result<Vec<InstanceInfo>, IndexerError> {
        let order_sql = match order_by_at {
            Some(OrderDir::Asc) => " ORDER BY at_ts ASC NULLS LAST, page_id ASC",
            Some(OrderDir::Desc) => " ORDER BY at_ts DESC NULLS LAST, page_id ASC",
            None => " ORDER BY page_id",
        };
        // `limit` is a usize from our own code, not user input, so
        // splicing it as `format!` is safe; we still cap it at a
        // reasonable max so a caller mistake doesn't OOM us.
        let limit_sql = limit
            .map(|n| format!(" LIMIT {}", n.min(10_000)))
            .unwrap_or_default();
        let filter_sql = if filter.is_some() {
            " AND json_extract_string(frontmatter, ?) = ?"
        } else {
            ""
        };
        let as_of_sql = if as_of.is_some() {
            " AND (at_ts <= ? OR at_ts IS NULL)"
        } else {
            ""
        };
        // Scenario overlay: base-only when None; base ∪ overlay with a
        // per-slug override (overlay wins) when Some.
        let (scenario_sql, qualify_sql) = if scenario.is_some() {
            (
                " AND (scenario = ? OR scenario IS NULL)",
                // The tombstone rule (#512 §3), and it MUST sit in the
                // QUALIFY rather than the WHERE: filtering a deleted overlay
                // out before the window would let its base twin win the
                // partition and show through the delete — the trap named in
                // docs/notes/discovered/2026-05-29-scenario-overlay-qualify.md.
                " QUALIFY ROW_NUMBER() OVER (PARTITION BY slug ORDER BY scenario NULLS LAST, page_id) = 1 \
                  AND NOT COALESCE(deleted, false)",
            )
        } else {
            // No scenario: the base timeline only. A tombstone lives on an
            // overlay, so `deleted` is never true here — excluded anyway, so
            // that a future path which sets it cannot leak a deleted page
            // into a base read.
            (" AND scenario IS NULL AND NOT COALESCE(deleted, false)", "")
        };
        let sql = format!(
            "SELECT page_id, skill, frontmatter::VARCHAR \
             FROM pages \
             WHERE page_type = 'instance' AND skill = ?{filter_sql}{as_of_sql}{scenario_sql}{qualify_sql}{order_sql}{limit_sql}",
        );

        // Bind order matches the `?` order in `sql`: skill, filter path +
        // value, as_of cut, then the scenario overlay.
        let mut binds: Vec<String> = vec![skill.to_owned()];
        if let Some((key, value)) = filter {
            binds.push(format!("$.{key}"));
            binds.push(value.to_owned());
        }
        if let Some(ts) = as_of {
            binds.push(crate::events::utc_param(ts));
        }
        if let Some(sc) = scenario {
            binds.push(sc.to_owned());
        }

        let conn = self.conn.lock().await;
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(duckdb::params_from_iter(binds.iter()), |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;

        let mut out = Vec::new();
        for row in rows {
            let (page_id, skill, fm_json) = row?;
            let fm: serde_json::Value = serde_json::from_str(&fm_json)?;
            // Project `at` from the frontmatter JSON — the at_ts
            // column on `pages` is a TIMESTAMP and reformatting it
            // back to RFC 3339 would risk drifting from what the
            // agent originally wrote. The JSON copy is canonical.
            let at = fm
                .get("at")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned);
            out.push(InstanceInfo {
                page_id,
                skill,
                frontmatter: fm,
                at,
            });
        }
        Ok(out)
    }
}

impl Indexer {
    /// [`Self::list_instances`] with a resume cursor — the last list
    /// surface whose `next_cursor` was a hardcoded null (API review
    /// R1). Returns `(page, next_cursor)`; `next_cursor` is `Some` iff
    /// rows lie past the page.
    ///
    /// The cursor predicate and ordering are applied in an OUTER query
    /// around the existing scenario-aware SELECT: the per-slug QUALIFY
    /// dedup must pick its winner over the WHOLE candidate set before
    /// the cursor cuts, or the winning twin could flip between pages.
    #[allow(clippy::too_many_arguments)]
    pub async fn list_instances_page(
        &self,
        skill: &str,
        order_by_at: Option<OrderDir>,
        limit: usize,
        filter: Option<(&str, &str)>,
        as_of: Option<&str>,
        scenario: Option<&str>,
        cursor: Option<&str>,
    ) -> Result<(Vec<InstanceInfo>, Option<String>), IndexerError> {
        let limit = limit.clamp(1, 10_000);
        let cursor_scope = format!("instances:{}:{skill}", self.tenant());
        let cursor = match cursor {
            Some(raw) => Some(crate::cursor::decode(&cursor_scope, raw)?),
            None => None,
        };

        let filter_sql = if filter.is_some() {
            " AND json_extract_string(frontmatter, ?) = ?"
        } else {
            ""
        };
        let as_of_sql = if as_of.is_some() {
            " AND (at_ts <= ? OR at_ts IS NULL)"
        } else {
            ""
        };
        let (scenario_sql, qualify_sql) = if scenario.is_some() {
            (
                " AND (scenario = ? OR scenario IS NULL)",
                // The tombstone rule (#512 §3), and it MUST sit in the
                // QUALIFY rather than the WHERE: filtering a deleted overlay
                // out before the window would let its base twin win the
                // partition and show through the delete — the trap named in
                // docs/notes/discovered/2026-05-29-scenario-overlay-qualify.md.
                " QUALIFY ROW_NUMBER() OVER (PARTITION BY slug ORDER BY scenario NULLS LAST, page_id) = 1 \
                  AND NOT COALESCE(deleted, false)",
            )
        } else {
            // No scenario: the base timeline only. A tombstone lives on an
            // overlay, so `deleted` is never true here — excluded anyway, so
            // that a future path which sets it cannot leak a deleted page
            // into a base read.
            (" AND scenario IS NULL AND NOT COALESCE(deleted, false)", "")
        };

        // Cursor predicate + ordering over the deduped inner rows. The
        // page_id tiebreak is ASC in every ordering (matching
        // `list_instances`), so `page_id > ?` always advances.
        let mut outer_where = String::new();
        let mut cursor_binds: Vec<String> = Vec::new();
        if let Some((at, page_id)) = &cursor {
            match (order_by_at, at) {
                (None, _) => {
                    outer_where = " WHERE page_id > ?".to_owned();
                    cursor_binds.push(page_id.clone());
                }
                (Some(OrderDir::Asc), Some(at)) => {
                    outer_where =
                        " WHERE ((at_ts IS NOT NULL AND at_ts > TRY_CAST(? AS TIMESTAMP)) \
                         OR (at_ts = TRY_CAST(? AS TIMESTAMP) AND page_id > ?) \
                         OR at_ts IS NULL)"
                            .to_owned();
                    cursor_binds.extend([at.clone(), at.clone(), page_id.clone()]);
                }
                (Some(OrderDir::Desc), Some(at)) => {
                    outer_where =
                        " WHERE ((at_ts IS NOT NULL AND at_ts < TRY_CAST(? AS TIMESTAMP)) \
                         OR (at_ts = TRY_CAST(? AS TIMESTAMP) AND page_id > ?) \
                         OR at_ts IS NULL)"
                            .to_owned();
                    cursor_binds.extend([at.clone(), at.clone(), page_id.clone()]);
                }
                (Some(_), None) => {
                    outer_where = " WHERE (at_ts IS NULL AND page_id > ?)".to_owned();
                    cursor_binds.push(page_id.clone());
                }
            }
        }
        let order_sql = match order_by_at {
            Some(OrderDir::Asc) => " ORDER BY at_ts ASC NULLS LAST, page_id ASC",
            Some(OrderDir::Desc) => " ORDER BY at_ts DESC NULLS LAST, page_id ASC",
            None => " ORDER BY page_id",
        };

        let sql = format!(
            "SELECT page_id, skill, frontmatter, at_full FROM ( \
                 SELECT page_id, skill, frontmatter::VARCHAR AS frontmatter, at_ts, \
                        strftime(at_ts, '%Y-%m-%d %H:%M:%S.%f') AS at_full \
                 FROM pages \
                 WHERE page_type = 'instance' AND skill = ?{filter_sql}{as_of_sql}{scenario_sql}{qualify_sql} \
             ){outer_where}{order_sql} LIMIT {}",
            limit + 1,
        );

        let mut binds: Vec<String> = vec![skill.to_owned()];
        if let Some((key, value)) = filter {
            binds.push(format!("$.{key}"));
            binds.push(value.to_owned());
        }
        if let Some(ts) = as_of {
            binds.push(crate::events::utc_param(ts));
        }
        if let Some(sc) = scenario {
            binds.push(sc.to_owned());
        }
        binds.extend(cursor_binds);

        let conn = self.conn.lock().await;
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(duckdb::params_from_iter(binds.iter()), |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
            ))
        })?;

        let mut raw: Vec<(String, String, String, Option<String>)> = Vec::new();
        for row in rows {
            raw.push(row?);
        }
        drop(stmt);
        drop(conn);

        let next_cursor = if raw.len() > limit {
            raw.truncate(limit);
            raw.last().map(|(page_id, _, _, at_full)| {
                crate::cursor::encode(&cursor_scope, at_full.as_deref(), page_id)
            })
        } else {
            None
        };

        let mut out = Vec::with_capacity(raw.len());
        for (page_id, skill, fm_json, _) in raw {
            let fm: serde_json::Value = serde_json::from_str(&fm_json)?;
            let at = fm
                .get("at")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned);
            out.push(InstanceInfo {
                page_id,
                skill,
                frontmatter: fm,
                at,
            });
        }
        Ok((out, next_cursor))
    }
}

/// Reference to a single page in the index. The shape that
/// `resolve` / `expand` / `neighbours` return when a page is
/// known to exist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageRef {
    pub page_id: String,
    /// Mutable human-friendly id from `frontmatter.id`. `None` for
    /// pages whose frontmatter doesn't declare one.
    pub slug: Option<String>,
    pub skill: String,
    pub page_kind: PageKind,
}

/// Result of [`Indexer::resolve`].
///
/// `parsed` is the wikilink decomposed via `escurel-md::wikilink`.
/// `page` is the resolved target if it exists in the index; `None`
/// when no page matches the `(skill, id)` pair.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedWikilink {
    pub parsed: WikilinkParsed,
    pub page: Option<PageRef>,
}

impl ResolvedWikilink {
    #[must_use]
    pub fn exists(&self) -> bool {
        self.page.is_some()
    }
}

/// Result of [`Indexer::expand`]: the full page body, its
/// frontmatter, the page's blocks, and the parsed outbound
/// wikilinks from the body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpandedPage {
    pub page: PageRef,
    pub frontmatter: serde_json::Value,
    pub body: String,
    pub blocks: Vec<BlockInfo>,
    pub wikilinks_out: Vec<WikilinkParsed>,
    /// The verified principal behind the page's most recent write
    /// (escurel#357 / CR-6), or `None` for a page last written before the
    /// gateway recorded one. Server-owned: it is the token subject the
    /// gateway verified, never anything the writer put in `content`.
    ///
    /// Always `None` on a historical (`as_of`) read — that projection is
    /// materialised from a CRDT snapshot, which stores document bytes and
    /// no principal. Reporting the CURRENT writer against a past state
    /// would be a plausible-looking lie, so it reports nothing.
    pub last_written_by: Option<String>,
}

/// One block inside a page (anchor + content).
///
/// Today's indexer writes a single block per page (anchor =
/// `blk-0`, content = full body). Block-anchor splitting lands
/// in a later PR; the API shape already supports the multi-block
/// future.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockInfo {
    pub anchor: String,
    pub content: String,
}

impl Indexer {
    /// Parse a `[[skill::id]]` wikilink and look up its target.
    ///
    /// Returns the parsed wikilink alongside the resolved [`PageRef`]
    /// if the page exists. A bare `[[id]]` resolves against `slug`
    /// only (no skill constraint), so it succeeds for any page in
    /// any skill whose `frontmatter.id` matches.
    ///
    /// The `skill::` namespace is reserved: `[[skill::<id>]]` resolves
    /// the skill *definition* page (`page_type = 'skill'`), so the typed
    /// form mirrors instances — `[[<skill>::<id>]]` for an instance,
    /// `[[skill::<skill>]]` for the skill itself (issue #212).
    ///
    /// `scenario` mirrors [`Self::list_instances`]: `None` resolves
    /// against the base only; `Some("B")` prefers the `B` overlay over
    /// its base twin (`ORDER BY scenario NULLS LAST`), so a typed link
    /// re-centres on the overlay page when one exists.
    pub async fn resolve(
        &self,
        wikilink: &str,
        scenario: Option<&str>,
    ) -> Result<ResolvedWikilink, IndexerError> {
        let mut parsed = parse_wikilinks(wikilink);
        let parsed = parsed
            .pop()
            .ok_or_else(|| IndexerError::Md(escurel_md::ParseError::MissingFrontmatter))?;
        // (We reuse ParseError::MissingFrontmatter as the closest
        // "input didn't parse" variant; a dedicated WikilinkParseError
        // can land if/when other callers need to distinguish.)

        let id = match parsed.id.as_deref() {
            Some(id) if !id.is_empty() => id.to_owned(),
            _ => {
                // No id segment — resolution is meaningless.
                return Ok(ResolvedWikilink { parsed, page: None });
            }
        };

        let mut sql =
            String::from("SELECT page_id, slug, skill, page_type FROM pages WHERE slug = ?");
        let mut binds: Vec<String> = vec![id];
        if let Some(skill) = parsed.skill.as_deref() {
            if skill == "skill" {
                // `skill::` is a reserved namespace meaning "the skill
                // *definition* page itself". A skill page's `skill`
                // column holds its own id (not the literal "skill"), so
                // `[[skill::<id>]]` must constrain `page_type = 'skill'`
                // rather than `skill = 'skill'` (which never matches).
                // This makes the typed form uniform with instances:
                // `[[<skill>::<id>]]` for an instance, `[[skill::<skill>]]`
                // for the definition. See issue #212.
                sql.push_str(" AND page_type = 'skill'");
            } else {
                sql.push_str(" AND skill = ?");
                binds.push(skill.to_owned());
            }
        }
        // Scenario overlay wins over base for the same slug; without a
        // scenario, resolve only the shared base. Orthogonally, a tenant
        // OVERLAY page wins over a pack-imported base-layer page with the
        // same slug (REQ-LAYER-03 shadowing): base pages live under the
        // reserved `markdown/base/` namespace, so the prefix is the
        // deterministic discriminant. Among skill pages `skill_page_level`
        // comes before both, and the page id breaks ties.
        let skill_link = parsed.skill.as_deref() == Some("skill");
        let mut order = Vec::new();
        if skill_link {
            order.push(SKILL_LEVEL_SQL.to_owned());
        } else {
            // A skill page that does not define its id comes after everything else.
            order.push(format!("(page_type = 'skill' AND {SKILL_LEVEL_SQL} = 2)"));
        }
        if let Some(sc) = scenario {
            sql.push_str(" AND (scenario = ? OR scenario IS NULL)");
            order.push("scenario NULLS LAST".to_owned());
            binds.push(sc.to_owned());
        } else {
            sql.push_str(" AND scenario IS NULL");
        }
        order.push("(page_id LIKE 'markdown/base/%')".to_owned());
        order.push("CASE WHEN page_type = 'skill' THEN page_id END".to_owned());
        sql.push_str(" ORDER BY ");
        sql.push_str(&order.join(", "));
        sql.push_str(" LIMIT 1");

        let conn = self.conn.lock().await;
        let row = conn
            .query_row(
                &sql,
                duckdb::params_from_iter(binds.iter()),
                page_ref_from_row,
            )
            .ok();

        Ok(ResolvedWikilink { parsed, page: row })
    }

    /// Whether the winning row for this slug, under `scenario`, is a
    /// tombstone (#512 §3).
    ///
    /// Asked AFTER a row has been found, deliberately: the override picks the
    /// overlay first, so "is the winner deleted?" is a different question
    /// from "is there a deleted row", and only the first one may hide a page.
    ///
    /// # Errors
    /// When the query fails.
    pub async fn slug_is_tombstoned(
        &self,
        skill: &str,
        slug: &str,
        scenario: &str,
    ) -> Result<bool, IndexerError> {
        let conn = self.conn.lock().await;
        Ok(conn
            .query_row(
                "SELECT COALESCE(deleted, false) FROM pages \
                 WHERE skill = ? AND slug = ? AND (scenario = ? OR scenario IS NULL) \
                 ORDER BY scenario NULLS LAST, page_id LIMIT 1",
                duckdb::params![skill, slug, scenario],
                |row| row.get::<_, bool>(0),
            )
            .unwrap_or(false))
    }

    /// Fetch the full body of `page_id` plus its frontmatter and
    /// outbound wikilinks. Returns `Ok(None)` when no page with that
    /// `page_id` is in the index.
    ///
    /// The body comes from the `blocks` table (which mirrors the
    /// parsed markdown body), not from a fresh LaneStore read — this
    /// keeps `expand` index-served and avoids a second I/O round-trip.
    pub async fn expand(
        &self,
        page_id: &str,
        as_of: Option<&str>,
        scenario: Option<&str>,
    ) -> Result<Option<ExpandedPage>, IndexerError> {
        let conn = self.conn.lock().await;

        // Historical replay: when an `as_of` cut is given and the page
        // has a CRDT snapshot at-or-before that instant, materialize it
        // — the instance's frontmatter+body *as it was* at T (the
        // projection of its events up to T). Pages with no such snapshot
        // fall through to the current-state path below.
        if let Some(ts) = as_of
            && let Some(snap) = crate::crdt_history::load_snapshot_at(
                &conn,
                &self.crdt_snapshots_table(),
                self.crdt_tenant_scope(),
                page_id,
                ts,
            )?
        {
            return Ok(Some(crate::crdt_history::materialize_snapshot(
                page_id, &snap,
            )?));
        }

        // Tombstone gate (#512 §3). `expand` is addressed by page_id, and a
        // branch's tombstone is a statement about the SLUG — so a base page
        // whose slug the branch deleted must read as absent on that branch,
        // not as its base self. Checked before the row is read rather than
        // after, so no part of a deleted page is assembled.
        if let Some(sc) = scenario {
            let identity: Option<(String, String)> = conn
                .query_row(
                    "SELECT skill, slug FROM pages WHERE page_id = ?",
                    duckdb::params![page_id],
                    |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
                )
                .ok();
            if let Some((skill, slug)) = identity {
                let deleted: bool = conn
                    .query_row(
                        "SELECT COALESCE(deleted, false) FROM pages \
                         WHERE skill = ? AND slug = ? AND (scenario = ? OR scenario IS NULL) \
                         ORDER BY scenario NULLS LAST, page_id LIMIT 1",
                        duckdb::params![skill, slug, sc],
                        |row| row.get(0),
                    )
                    .unwrap_or(false);
                if deleted {
                    return Ok(None);
                }
            }
        }

        // Page row. With an `as_of` cut, a page whose `at_ts` is after
        // the cut is "not born yet" and resolves to None; untimed pages
        // (skills, non-event instances) stay visible.
        let as_of_sql = if as_of.is_some() {
            " AND (at_ts <= ? OR at_ts IS NULL)"
        } else {
            ""
        };
        // Scenario gate, consistent with list_instances/resolve: base
        // only when None; base ∪ overlay when Some.
        let scenario_sql = if scenario.is_some() {
            " AND (scenario = ? OR scenario IS NULL)"
        } else {
            " AND scenario IS NULL"
        };
        let page_sql = format!(
            "SELECT page_id, slug, skill, page_type, frontmatter::VARCHAR, last_written_by \
             FROM pages WHERE page_id = ?{as_of_sql}{scenario_sql}"
        );
        let mut page_binds: Vec<String> = vec![page_id.to_owned()];
        if let Some(ts) = as_of {
            page_binds.push(crate::events::utc_param(ts));
        }
        if let Some(sc) = scenario {
            page_binds.push(sc.to_owned());
        }
        let page_with_fm = conn
            .query_row(
                &page_sql,
                duckdb::params_from_iter(page_binds.iter()),
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, Option<String>>(5)?,
                    ))
                },
            )
            .ok();
        let Some((page_id, slug, skill, page_kind_str, fm_json, last_written_by)) = page_with_fm
        else {
            return Ok(None);
        };
        let page_kind = match page_kind_str.as_str() {
            "skill" => PageKind::Skill,
            _ => PageKind::Instance,
        };
        let frontmatter: serde_json::Value = serde_json::from_str(&fm_json)?;

        // Blocks for the page (single-block-per-page today, but the
        // shape supports multi-block).
        let mut stmt =
            conn.prepare("SELECT anchor, body FROM blocks WHERE page_id = ? ORDER BY ordinal")?;
        let block_rows = stmt.query_map(params![&page_id], |row| {
            Ok((
                row.get::<_, Option<String>>(0)?.unwrap_or_default(),
                row.get::<_, String>(1)?,
            ))
        })?;
        let mut blocks = Vec::new();
        let mut body = String::new();
        for r in block_rows {
            let (anchor, content) = r?;
            if !body.is_empty() {
                body.push('\n');
            }
            body.push_str(&content);
            blocks.push(BlockInfo { anchor, content });
        }

        let wikilinks_out = parse_wikilinks(&body);

        Ok(Some(ExpandedPage {
            page: PageRef {
                page_id,
                slug,
                skill,
                page_kind,
            },
            frontmatter,
            body,
            blocks,
            wikilinks_out,
            last_written_by,
        }))
    }
}

/// Direction filter for [`Indexer::neighbours`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Only inbound edges (links whose `dst` is the queried page).
    In,
    /// Only outbound edges (links whose `src` is the queried page).
    Out,
    /// Both directions; output is the union, no de-duplication.
    Both,
}

/// One link in the typed graph. The shape matches
/// `docs/spec/protocol.md §neighbours` minus the `target_frontmatter_excerpt`
/// (added in a later PR once the read path needs it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edge {
    /// `pages.page_id` of the link's source.
    pub src_page: String,
    /// The wikilink's `id` segment — i.e. the target's `slug`. To
    /// hop to the resolved target page, call
    /// [`Indexer::resolve`] with `[[link_skill::dst_page]]`.
    pub dst_page: String,
    /// `''` for bare wikilinks, `<skill>` for typed.
    pub link_skill: String,
    /// `@version` segment of the wikilink, when present.
    pub link_version: Option<String>,
    /// `#anchor` segment of the wikilink, when present. Empty
    /// string in storage maps back to `None` here.
    pub dst_anchor: Option<String>,
}

impl Indexer {
    /// Return links touching `page_id` in the chosen `direction`,
    /// optionally filtered to a single `link_skill`.
    ///
    /// `direction = Out` queries `WHERE src_page = page_id` —
    /// fast because that is the most selective index.
    /// `direction = In` first resolves `page_id` to its
    /// `(skill, slug)` pair on the `pages` table (since the
    /// `links` table records `dst_page` as the wikilink id /
    /// slug, not the canonical `page_id`), then queries
    /// `WHERE dst_page = slug AND link_skill = skill`.
    /// `direction = Both` is the union of the two.
    ///
    /// Bare-link disambiguation (a `[[acme-corp]]` link could
    /// point at any `acme-corp`-slugged page) is out of scope here;
    /// inbound queries today only see links whose `link_skill`
    /// equals the resolved page's skill.
    ///
    /// `as_of` time-travels the graph: an edge is only visible when its
    /// **source** page was born at or before the cut
    /// (`src.at_ts <= as_of`, or the source is untimed). Inbound edges
    /// from pages not yet born are thus hidden, so the link graph
    /// reflects what existed at that instant.
    ///
    /// `scenario` filters edges by their **source** page's scenario,
    /// mirroring the other read tools: `None` keeps only base-sourced
    /// edges (`src.scenario IS NULL`); `Some("B")` also keeps edges
    /// whose source is on the B overlay.
    pub async fn neighbours(
        &self,
        page_id: &str,
        direction: Direction,
        link_skill_filter: Option<&str>,
        as_of: Option<&str>,
        scenario: Option<&str>,
    ) -> Result<Vec<Edge>, IndexerError> {
        // A ROW of an `instances: rows` skill has no `pages` row until someone writes notes for it,
        // yet other pages can link to it by key. Work out its (slug, skill) from the page id BEFORE the
        // connection is locked (`rows_source` takes the lock itself).
        let virtual_row = if matches!(direction, Direction::In | Direction::Both) {
            match crate::backend::rows::split_instance_page_id(page_id) {
                Some((skill, id)) if matches!(self.rows_source(skill).await, Ok(Some(_))) => {
                    Some((Some(id.to_owned()), skill.to_owned()))
                }
                _ => None,
            }
        } else {
            None
        };
        let conn = self.conn.lock().await;

        let target = if matches!(direction, Direction::In | Direction::Both) {
            conn.query_row(
                "SELECT slug, skill FROM pages WHERE page_id = ?",
                params![page_id],
                |row| Ok((row.get::<_, Option<String>>(0)?, row.get::<_, String>(1)?)),
            )
            .ok()
            .or(virtual_row)
        } else {
            None
        };

        let mut edges = Vec::new();
        let want_out = matches!(direction, Direction::Out | Direction::Both);
        let want_in = matches!(direction, Direction::In | Direction::Both);

        // The as_of cut keeps only links whose source page existed at
        // the instant — `src.at_ts <= as_of` or untimed. Expressed as an
        // EXISTS so the SELECT column order (read by `edge_from_row`)
        // never shifts.
        let as_of_exists = " AND EXISTS (SELECT 1 FROM pages p \
             WHERE p.page_id = l.src_page AND (p.at_ts <= ? OR p.at_ts IS NULL))";
        // Scenario gate on the source page (base-only when None). Always
        // applied so base reads can't see overlay-sourced edges.
        let scenario_exists = match scenario {
            Some(_) => {
                " AND EXISTS (SELECT 1 FROM pages p \
                  WHERE p.page_id = l.src_page AND (p.scenario = ? OR p.scenario IS NULL))"
            }
            None => {
                " AND EXISTS (SELECT 1 FROM pages p \
                  WHERE p.page_id = l.src_page AND p.scenario IS NULL)"
            }
        };

        if want_out {
            let mut sql = String::from(
                "SELECT l.src_page, l.dst_page, l.dst_anchor, l.link_skill, l.link_version \
                 FROM links l WHERE l.src_page = ?",
            );
            let mut binds: Vec<String> = vec![page_id.to_owned()];
            if let Some(ls) = link_skill_filter {
                sql.push_str(" AND l.link_skill = ?");
                binds.push(ls.to_owned());
            }
            if let Some(ts) = as_of {
                sql.push_str(as_of_exists);
                binds.push(crate::events::utc_param(ts));
            }
            sql.push_str(scenario_exists);
            if let Some(sc) = scenario {
                binds.push(sc.to_owned());
            }
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(duckdb::params_from_iter(binds.iter()), edge_from_row)?;
            for r in rows {
                edges.push(r?);
            }
        }

        if want_in && let Some((Some(slug), skill)) = target {
            let mut sql = String::from(
                "SELECT l.src_page, l.dst_page, l.dst_anchor, l.link_skill, l.link_version \
                 FROM links l WHERE l.dst_page = ? AND l.link_skill = ?",
            );
            let mut binds: Vec<String> = vec![slug, skill];
            if let Some(ls) = link_skill_filter {
                // Filter further if a more specific link_skill was
                // requested. `link_skill` here is the dst's own
                // skill; the filter only narrows it further.
                sql.push_str(" AND l.link_skill = ?");
                binds.push(ls.to_owned());
            }
            if let Some(ts) = as_of {
                sql.push_str(as_of_exists);
                binds.push(crate::events::utc_param(ts));
            }
            sql.push_str(scenario_exists);
            if let Some(sc) = scenario {
                binds.push(sc.to_owned());
            }
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(duckdb::params_from_iter(binds.iter()), edge_from_row)?;
            for r in rows {
                edges.push(r?);
            }
        }

        Ok(edges)
    }
}

fn edge_from_row(row: &duckdb::Row<'_>) -> duckdb::Result<Edge> {
    let dst_anchor: String = row.get(2)?;
    let dst_anchor = if dst_anchor.is_empty() {
        None
    } else {
        Some(dst_anchor)
    };
    Ok(Edge {
        src_page: row.get(0)?,
        dst_page: row.get(1)?,
        dst_anchor,
        link_skill: row.get(3)?,
        link_version: row.get(4)?,
    })
}

fn page_ref_from_row(row: &duckdb::Row<'_>) -> duckdb::Result<PageRef> {
    let page_id: String = row.get(0)?;
    let slug: Option<String> = row.get(1)?;
    let skill: String = row.get(2)?;
    let page_kind_str: String = row.get(3)?;
    let page_kind = match page_kind_str.as_str() {
        "skill" => PageKind::Skill,
        _ => PageKind::Instance,
    };
    Ok(PageRef {
        page_id,
        slug,
        skill,
        page_kind,
    })
}

fn skill_id(fm: &serde_json::Value) -> Option<String> {
    fm.get("id")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
}

/// A non-empty, trimmed string frontmatter value; `None` for absent, empty or a non-string.
fn trimmed_str(fm: &serde_json::Value, key: &str) -> Option<String> {
    fm.get(key)
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// The well-formed object entries of `actions:`. Malformed entries are skipped here;
/// `validate` is what tells their author (a catalogue read must not fail on one bad page).
fn parse_actions(fm: &serde_json::Value) -> Vec<escurel_types::SkillAction> {
    use escurel_types::{SkillAction, SkillActionKind};
    let text = |v: Option<&serde_json::Value>| {
        v.and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    fm.get("actions")
        .and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|e| {
                    let kind = match e.get("kind").and_then(serde_json::Value::as_str)? {
                        "event" => SkillActionKind::Event,
                        "prompt" => SkillActionKind::Prompt,
                        _ => return None,
                    };
                    Some(SkillAction {
                        name: text(e.get("name"))?,
                        kind,
                        label: text(e.get("label"))?,
                        event: text(e.get("event")),
                        prompt: text(e.get("prompt")),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// A scalar frontmatter value as text. YAML reads an unquoted `2026-09-30` as a date, which the
/// frontmatter value may carry as a string or a number: render either as the text the author wrote.
fn scalar_text(fm: &serde_json::Value, key: &str) -> Option<String> {
    match fm.get(key)? {
        serde_json::Value::String(s) => Some(s.trim().to_owned()).filter(|s| !s.is_empty()),
        serde_json::Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// The entries of `sources:` that are links or `{title, url}` objects; anything else is skipped
/// (`validate` is what warns the author).
fn sources_field(fm: &serde_json::Value) -> Vec<serde_json::Value> {
    fm.get("sources")
        .and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter(|v| v.is_string() || v.is_object())
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// Peacock's `viewer: {report, param}`; absent when `report` is missing or empty.
fn parse_viewer(fm: &serde_json::Value) -> Option<escurel_types::SkillViewer> {
    let v = fm.get("viewer")?.as_object()?;
    let report = v.get("report")?.as_str()?.trim();
    if report.is_empty() {
        return None;
    }
    Some(escurel_types::SkillViewer {
        report: report.to_owned(),
        param: v
            .get("param")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
    })
}

fn string_array_field(fm: &serde_json::Value, key: &str) -> Vec<String> {
    fm.get(key)
        .and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// `required_when:` is a one-entry mapping `{other_field: value}` where the value
/// is a scalar or a non-empty list of scalars. `None` when ill-formed.
pub(crate) fn parse_required_when(v: &serde_json::Value) -> Option<(String, Vec<String>)> {
    fn scalar(v: &serde_json::Value) -> Option<String> {
        match v {
            serde_json::Value::Array(_) | serde_json::Value::Object(_) => None,
            serde_json::Value::String(s) => Some(s.clone()),
            other => Some(other.to_string()),
        }
    }
    let map = v.as_object().filter(|m| m.len() == 1)?;
    let (key, value) = map.iter().next()?;
    let values = match value {
        serde_json::Value::Array(items) => items.iter().map(scalar).collect::<Option<Vec<_>>>()?,
        other => vec![scalar(other)?],
    };
    (!values.is_empty()).then(|| (key.clone(), values))
}

/// One skill name or a list of them, in order, without blanks or repeats.
fn target_list(value: Option<&serde_json::Value>) -> Vec<String> {
    let items: Vec<&serde_json::Value> = match value {
        Some(serde_json::Value::Array(a)) => a.iter().collect(),
        Some(v) => vec![v],
        None => Vec::new(),
    };
    let mut out: Vec<String> = Vec::new();
    for s in items.into_iter().filter_map(serde_json::Value::as_str) {
        let s = s.trim();
        if !s.is_empty() && !out.iter().any(|o| o == s) {
            out.push(s.to_owned());
        }
    }
    out
}
