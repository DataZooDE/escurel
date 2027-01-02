//! Agent-facing write tools: page updates, moves, deletes, chat messages and event capture.
//!
//! Split out of `mcp.rs` (R1 of
//! `docs/notes/complexity-reduction-plan.md`). Everything here takes the per-tenant write lock or emits an event, which
//! is the property that separates it from the read group.

use super::*;

#[derive(Deserialize)]
pub(super) struct UpdatePageArgs {
    page_id: String,
    content: String,
    /// Optimistic-concurrency guard (#246): the version the client last read.
    /// When the head has advanced past it, the write conflicts.
    ///
    /// The value to send is a page's **`version`**, as published by `expand`
    /// (and, immediately after a write, by this tool's own `new_version` —
    /// they are the same monotonic `v<hlc>` from the single CRDT authority).
    /// `open_session`'s `head_version` is NOT it: that is a live session's head
    /// at open time, and a session does not observe whole-page writes.
    #[serde(default)]
    base_version: Option<String>,
    /// Ask for a **strict** compare-and-swap: on a stale `base_version`,
    /// conflict outright instead of attempting the three-way auto-merge.
    ///
    /// Default `false` — the auto-merge is the right default for a
    /// read-modify-write agent, which wants its edit to land alongside a
    /// concurrent one.
    ///
    /// It is exactly wrong for a **human-in-the-loop approval**, and that is
    /// what this flag is for. A reviewer approved one specific diff against
    /// one specific base; a merge persists a *third* document that neither the
    /// reviewer nor the concurrent author ever saw. `auto_merged: true` tells
    /// the caller after the fact, but the merge has already been written — so
    /// a caller who treats it as a refusal is wrong about the store's state.
    /// With this set, nothing is merged and nothing is persisted: the caller
    /// gets `code: conflict` plus `head_content` and re-drafts.
    #[serde(default)]
    require_exact_base: bool,
    /// Content-hash compare-and-swap — the approval guard that works on
    /// EVERY gateway (`base_version` needs a CRDT backend; without one
    /// it answers `versioning_unavailable`). The hex sha256 of the
    /// stored markdown the held write was drafted against; `""` means
    /// "I expect no page yet" (approve-create). A mismatch refuses
    /// `{code: conflict}` carrying `head_sha256` + `head_content` so
    /// the approver re-diffs — never a silent overwrite. (#354)
    #[serde(default)]
    base_sha256: Option<String>,
    /// Optional provenance passthrough (#246): a runner-orchestrated write
    /// carries its `provenance.workflow`/`runner` block. Its presence suppresses
    /// the opt-in `page-edited` event (the cascade already handles those writes),
    /// so only genuine out-of-band edits trigger the eager improvement pass.
    #[serde(default)]
    provenance: Option<Value>,
    /// Write on a BRANCH rather than on the base timeline (#512 §2).
    ///
    /// The branch is a property of the WRITE, not of the page: the server
    /// derives the overlay page id and stamps `scenario`, so an agent working
    /// on a branch cannot forget to stamp a page and write to production
    /// instead. That failure mode — one missed stamp — is the single most
    /// dangerous property of author-supplied `scenario:` frontmatter, which
    /// this deprecates but does not break.
    ///
    /// A name that is not an OPEN registered branch is refused
    /// (`unknown_branch` / `already_decided`), never created.
    #[serde(default)]
    branch: Option<String>,
}

/// What the compare-and-swap decided, named.
///
/// The staleness check used to be sixty lines of nested `if let` inline in
/// `tool_update_page`, which is why it took three readings to answer "what
/// does the gate actually decide". There are exactly three answers.
pub(super) enum Cas {
    /// The caller's base matched head, or sent none: persist the draft.
    Clean,
    /// The base was stale but the edits merged cleanly; persist the merge.
    Merged(String),
    /// Stale and unmergeable. Carries the ready-to-return issue, including
    /// `head_content` so the caller can re-draft against it.
    Conflict(Value),
}

/// The typed refusal for "you asked for a concurrency guard this deployment
/// cannot provide".
///
/// A `base_version` on a gateway with no CRDT backend used to be **silently
/// ignored** — the write went through, unguarded, reporting `ok: true`. That
/// is the worst possible answer to a request for a safety check: the caller
/// believes it is protected and is not, so a stale approval clobbers a
/// concurrent edit and nothing anywhere says so. (Observed downstream in
/// Heron, which shipped `base_version` on every approval and had it discarded
/// by the server for months.)
///
/// Refusing is the fail-closed reading, and it costs no correct caller
/// anything: a caller that does not want the guard simply omits the field, and
/// that path is untouched.
fn versioning_unavailable(location: &str) -> Value {
    json!({
        "ok": false,
        "issues": [{
            "severity": "error",
            "code": "versioning_unavailable",
            "location": location,
            "message": "this gateway has no CRDT backend, so page versions are not \
                        tracked and an optimistic-concurrency guard cannot be honoured; \
                        the write was NOT applied — omit the guard to write unguarded, \
                        or point the caller at a gateway with live versioning",
        }],
    })
}

/// Record an edit made to the page's file outside this server as a page version.
///
/// The version is the CRDT head, and only server writes advance it. A page whose
/// lane bytes the index has not seen was edited on disk (or by a sync client),
/// so the current version no longer names what is stored: a caller holding it
/// would pass the CAS and overwrite the edit. Snapshotting the lane bytes moves
/// the head past every version a caller can hold, and keeps the edit in history.
///
/// The trigger is index drift, never "no CRDT history": a seeded page sits at
/// `v0` with its bytes indexed, and `v0` stays a valid base for it. `incoming`
/// is what the caller is about to write: a retry that finds its own bytes in the
/// lane (the index step failed) is not a foreign edit.
///
/// MUST be called with `update_page_gate` held.
pub(crate) async fn absorb_external_edit(
    indexer: &Indexer,
    backend: &std::sync::Arc<dyn CrdtBackend>,
    page_id: &str,
    incoming: Option<&str>,
) -> Result<(), String> {
    let Some(lane) = indexer
        .read_page_markdown(page_id)
        .await
        .map_err(|e| e.to_string())?
    else {
        return Ok(());
    };
    if incoming == Some(lane.as_str())
        || indexer.page_content_matches_index(page_id, &lane).await
        // An archived page has no index row by design.
        || escurel_index::drafts::content_is_archived(&lane)
    {
        return Ok(());
    }
    snapshot_if_new(backend, page_id, &lane).await
}

/// Advance `page_id`'s version to `content`, unless the head already is it.
///
/// MUST be called with `update_page_gate` held.
pub(crate) async fn snapshot_if_new(
    backend: &std::sync::Arc<dyn CrdtBackend>,
    page_id: &str,
    content: &str,
) -> Result<(), String> {
    let head = hydrate_content(backend, page_id)
        .await
        .map_err(|e| e.to_string())?;
    if head.as_deref() == Some(content) {
        return Ok(());
    }
    let bytes = snapshot_bytes_from_markdown(content).map_err(|e| e.to_string())?;
    backend
        .snapshot_next(page_id, &Snapshot::new(bytes))
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// [`absorb_external_edit`] for a tool call. A page mirrored to a remote store
/// is skipped: its working copy follows the mirror's own journal.
async fn absorb_lane_drift(
    state: &crate::server::AppState,
    indexer: &Indexer,
    tool: &str,
    page_id: &str,
    incoming: Option<&str>,
) -> Result<(), JsonRpcError> {
    let Some(backend) = state.crdt_backend.as_ref() else {
        return Ok(());
    };
    if crate::mirror_write::mirror_for(state, page_id).is_some() {
        return Ok(());
    }
    absorb_external_edit(indexer, backend, page_id, incoming)
        .await
        .map_err(|e| JsonRpcError::internal(format!("{tool} external edit: {e}")))
}

/// Decide the compare-and-swap for one `update_page`.
///
/// MUST be called with `state.update_page_gate` held: the staleness decision
/// and the write that follows it are one atomic step, and separating them is
/// precisely the race the gate exists to prevent.
pub(super) async fn resolve_base_version(
    state: &crate::server::AppState,
    page_id: &str,
    base_version: Option<&str>,
    require_exact: bool,
    draft: &str,
    head_hlc: u64,
) -> Cas {
    let Some(base) = base_version else {
        return Cas::Clean;
    };
    let Some(backend) = state.crdt_backend.as_ref() else {
        // Asked to guard, unable to guard. See `versioning_unavailable`.
        return Cas::Conflict(versioning_unavailable("base_version"));
    };
    let head = Version::from_op_count(head_hlc);
    if base == head.as_str() {
        return Cas::Clean;
    }
    // Strict callers never reach the merge: for them a stale base is the
    // answer, and a merged document is not an outcome they can accept.
    let merged = if require_exact {
        None
    } else {
        try_auto_merge(backend, page_id, base, draft).await
    };
    match merged {
        Some(merged) => Cas::Merged(merged),
        None => {
            let head_content = hydrate_content(backend, page_id).await.ok().flatten();
            Cas::Conflict(json!({
                "ok": false,
                "head_version": head.as_str(),
                "issues": [{
                    "severity": "error",
                    "code": "conflict",
                    "location": "base_version",
                    "message": format!(
                        "base_version {base} is stale (head is {}) and the edits could \
                         not be auto-merged; re-draft against head_content",
                        head.as_str()
                    ),
                }],
                "head_content": head_content,
            }))
        }
    }
}

/// The validation issues that REFUSE a write, out of everything `validate`
/// reported.
///
/// Extracted from `tool_update_page` so `create_draft` refuses exactly what
/// the eventual `update_page` would refuse. Two lists that "obviously agree"
/// are how a draft becomes approvable and then unlandable — the reviewer
/// approves bytes, and promotion is the wrong moment to discover they were
/// never writable.
pub(super) fn blocking_issues<'a>(
    state: &crate::server::AppState,
    issues: &'a [Issue],
) -> Vec<&'a Issue> {
    blocking_issues_in(state.autonomy_lint, issues)
}

/// [`blocking_issues`] for a caller that has the autonomy lint mode but no
/// `AppState` (the mirror's working copy, also at boot).
pub(crate) fn blocking_issues_in(
    autonomy_lint: crate::server::AutonomyLintMode,
    issues: &[Issue],
) -> Vec<&Issue> {
    issues
        .iter()
        .filter(|i| i.severity == Severity::Error)
        .filter(|i| match i.code.as_str() {
            // Content whose frontmatter does not PARSE. Not previously here
            // because `update_page` never needed it: the write path hits the
            // parse error itself and raises a -32603 internal error, so no
            // amount of validation filtering changed the outcome.
            //
            // `create_draft` made the omission matter. It stores content for
            // a HUMAN to approve, and it accepted a document that could never
            // land — found end-to-end, with a real model: an unquoted
            // `subject: Re: Workshop…` is invalid YAML, the draft was queued,
            // the reviewer saw a perfectly ordinary card, and promotion died
            // with an internal error naming a line number.
            //
            // Blocking it here also upgrades `update_page`'s answer for the
            // same content from that -32603 to `{ok:false, issues:[…]}` —
            // a refusal a client can act on, which an internal error is not.
            "frontmatter_parse" | "frontmatter_type_removed" => true,
            // A link that names a type or a page that does not exist. This is
            // the hole being closed: an agent could cite
            // `[[customer::invented-gmbh]]` and the graph would carry it.
            "dangling_wikilink" => true,
            // Relation findings of a draft session (`validate_with_pending`):
            // a link a skill declares must resolve, and must be able to land.
            "relation_invalid" | "relation_unresolved" | "relation_cycle" => true,
            // ...but only for a WIKILINK. The same code also fires at
            // `frontmatter.skill` when a page declares a skill that is not
            // seeded yet, which is ordering-sensitive: a bulk seed may write
            // instances before their skill page, and escurel's own snapshot
            // tests do exactly that. Pre-existing, not this change's business.
            "unknown_skill" => i.location.starts_with("wikilink"),
            // A page with no `id` indexes but can neither be expanded nor
            // resolved — an identity failure, not a completeness one.
            // Identity, not completeness: a page with no `id` can neither be
            // expanded nor resolved, and one with no `skill` is invisible to
            // `list_instances` — real, linked and unbrowsable. Everything
            // else `required_frontmatter` declares stays non-blocking, for
            // the migration reason above.
            "frontmatter_required_key_missing" => {
                i.location == "frontmatter.id" || i.location == "frontmatter.skill"
            }
            // A skill page declaring an unrecognised `autonomy:` policy
            // (heron#5 / CR-1). GATED, unlike every other arm above, because
            // `autonomy:` has been unvalidated free-form frontmatter: a tenant
            // whose page already carries junk there would find the page
            // unwritable — for any edit, not just an edit to that field —
            // the moment the server upgraded. Off (default) → Log → Enforce
            // lets an operator find those pages first, the same rollout the
            // write ACL gets. `validate` reports it in every mode.
            "frontmatter_autonomy_unknown" => {
                autonomy_lint == crate::server::AutonomyLintMode::Enforce
            }
            // Typed instance fields (#508). UNGATED, unlike `autonomy:` above,
            // and the difference is what makes that safe: `autonomy:` was
            // free-form frontmatter that existing pages already carry junk in,
            // so enforcing it would make those pages unwritable without anyone
            // opting in. A `fields:` block does not exist until an author
            // writes one — declaring the types IS the opt-in, per skill, and a
            // corpus written untyped stays exactly as writable as it was.
            //
            // Blocking is the entire point of the feature: the promise is that
            // an agent physically cannot write `hotness: 5-Cold-ish` into a
            // field declared `enum(hot, warm, cold)`. A non-blocking version of
            // that promise is a lint, and a lint is what `required_frontmatter`
            // already was.
            "frontmatter_field_type" | "frontmatter_enum_value" | "frontmatter_field_range" => true,
            // A schema that cannot be enforced must not ship. `kind: enum` with
            // no `values:` accepts everything — it fails OPEN, which is the
            // shape of mistake nobody notices from the outside.
            "fields_malformed" => true,
            // Rules a skill declares as data (`field_rules`): like typed
            // fields, the declaration is the per-skill opt-in, so these block.
            "field_immutable"
            | "instance_immutable"
            | "instance_frozen"
            | "instance_protected"
            | "field_blank"
            | "field_max_items"
            | "field_required_when"
            | "identity_duplicate"
            | "pack_malformed"
            | "pack_unknown"
            | "pack_hash_mismatch"
            | "skill_rule_malformed"
            | "frontmatter_required_key_missing_strict"
            | "frontmatter_required_key_blank_strict" => true,
            // A source nobody can attach (MySQL / MariaDB are refused) must not be stored as configured.
            "connector_not_supported" => true,
            // A backend key beside `backend:` is ignored by the binding (#861); a skill id under the
            // reserved `escurel-` prefix is hidden by every consumer as a system skill (#857).
            "misplaced_backend_key" | "skill_id_reserved" => true,
            // A `search:` block the search tool cannot read would hide (or fail to hide) a skill's
            // instances other than as written.
            "search_invalid" => true,
            // A `chat-channel` mapping (#830) is authority: one that maps nothing must not be stored
            // as if it applied. A new system skill, so no tenant holds such a page yet.
            "chat_channel_invalid" => true,
            _ => false,
        })
        .collect()
}

/// Whether the caller is a MACHINE: a token minted for an agent run, a narrowed per-skill agent, or one
/// acting for a runner (`run_id` / `skill` / `act.sub` claims). A person on a plain agent-role token
/// (the extension, the CLI) is not: they write directly.
pub(super) fn is_machine_caller(caller: &AclCaller<'_>) -> bool {
    caller.is_machine()
}

/// Event-id prefixes only the bookkeeper ([`AclCaller::may_keep_books`]: the runner's own
/// identity, admin or `escurel:runner`) files. One list, so a new runner-owned namespace is one entry.
const BOOKKEEPER_PREFIXES: &[&str] = &["run:", "sched:", "hook:", "lint-"];

/// Why a caller may not mint `event_id`, when it lies in a namespace the gateway owns.
///
/// * `write-back:<draft>:applied` / `…:<n>:applying|failed` are the promotion bookkeeping: a promote
///   trusts those ids, so a forged `applied` would make it skip the upstream write (and `applying`
///   would make it refuse one).
/// * `runner-status:<runner_id>` is the one overwritten record `report_runner_status` keeps per runner;
///   a squatted row would hide that runner's health behind an inbox row nothing garbage-collects.
///
/// * `run:<id>:*` / `sched:<skill>:<window>` / `lint-<tenant>-<n>` are the runner's run lifecycle,
///   schedule triggers and lint ticks; `hook:<skill>:<delivery>` the gateway's webhook triggers (#827). They are first-writer-wins and read back by id
///   (`usage_report`, `fetch_blob{run_id}`, the schedule budget), so a pre-filed row would hide a
///   run or swallow a trigger: only the bookkeeper (an admin that is not a machine caller, i.e. the
///   runner's own identity) files them.
///
/// Every door that takes a caller-chosen event id (MCP `capture_event`, `/ingest`) asks this first.
pub(crate) fn reserved_event_id_refusal(event_id: &str, caller: &AclCaller<'_>) -> Option<String> {
    if let Some(prefix) = BOOKKEEPER_PREFIXES
        .iter()
        .find(|p| event_id.starts_with(**p))
        && !caller.may_keep_books()
    {
        return Some(format!(
            "event ids starting with `{prefix}` are reserved for the runner's own identity"
        ));
    }
    if event_id.starts_with(crate::write_back::RESERVED_EVENT_ID_PREFIX) {
        return Some(format!(
            "event ids starting with `{}` are reserved for the gateway",
            crate::write_back::RESERVED_EVENT_ID_PREFIX
        ));
    }
    if event_id.starts_with(escurel_index::RUNNER_STATUS_ID_PREFIX) {
        return Some(format!(
            "event ids starting with `{}` are reserved for `report_runner_status`",
            escurel_index::RUNNER_STATUS_ID_PREFIX
        ));
    }
    None
}

/// The skill an INSTANCE page id belongs to (`markdown/instances/<skill>/<id>.md`).
fn instance_skill_of(page_id: &str) -> Option<&str> {
    page_id
        .strip_prefix("markdown/instances/")?
        .split('/')
        .next()
        .filter(|s| !s.is_empty())
}

/// Does `skill` ask for human review of what a machine writes? `autonomy: review | confirm` do, and so
/// does ANY value that is not recognised (a typo must never read as `auto`); only an explicit `auto`,
/// or no `autonomy:` at all, lands directly.
///
/// The pages that define the skill decide ([`escurel_types::skill_page_level`]): the tenant's under
/// `markdown/skills/`, otherwise the pack's. The bytes are judged, not the index, and any page of the
/// deciding level asking for review holds; so does a live `markdown/skills/<skill>.md` that does not
/// parse. With no defining page, whatever else speaks of the id (the kept bytes of a deleted skill,
/// a page elsewhere) can only add a hold.
pub(super) async fn skill_requires_review(
    indexer: &Indexer,
    skill: &str,
) -> Result<bool, JsonRpcError> {
    Ok(review_asked_by(indexer, skill).await?.is_some())
}

/// The page by which [`skill_requires_review`] holds, `None` when it does not.
async fn review_asked_by(indexer: &Indexer, skill: &str) -> Result<Option<String>, JsonRpcError> {
    let read = async |page_id: &str| {
        indexer
            .read_page_markdown(page_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("autonomy gate: {e}")))
    };
    let own_id = format!("markdown/skills/{skill}.md");
    let own = read(&own_id).await?;
    let mut own_defines = false;
    if let Some(md) = own.as_deref().filter(|md| !is_archived(md)) {
        let Ok(page) = escurel_md::parse(md) else {
            return Ok(Some(own_id));
        };
        let fields = &page.frontmatter.fields;
        own_defines = page.frontmatter.page_kind == PageKind::Skill
            && fields.get("id").and_then(escurel_md::YamlValue::as_str) == Some(skill)
            && escurel_index::scenario_of(fields).is_none();
    }
    let mut pages = Vec::new();
    for page_id in indexer
        .skill_page_ids(skill)
        .await
        .map_err(|e| JsonRpcError::internal(format!("autonomy gate: {e}")))?
    {
        let Some(md) = read(&page_id).await? else {
            continue;
        };
        if is_archived(&md) {
            continue;
        }
        pages.push((page_id, md));
    }
    let level = escurel_types::skill_page_level;
    let best = pages
        .iter()
        .map(|(p, _)| level(p))
        .chain(own_defines.then_some(0))
        .min()
        .filter(|best| *best < 2);
    // The file itself, unless another page defines the skill in its place.
    if (own_defines || best.is_none()) && own.as_deref().is_some_and(autonomy_requires_review) {
        return Ok(Some(own_id));
    }
    for (page_id, md) in pages {
        if best.is_none_or(|best| level(&page_id) == best) && autonomy_requires_review(&md) {
            return Ok(Some(page_id));
        }
    }
    Ok(None)
}

/// The `skill:` a page names in its frontmatter.
fn named_skill(page_markdown: &str) -> Option<String> {
    escurel_md::parse(page_markdown)
        .ok()?
        .frontmatter
        .fields
        .get("skill")
        .and_then(escurel_md::YamlValue::as_str)
        .map(str::to_owned)
}

/// The first skill a write of `page_id` answers to that asks for review, with the page that asks:
/// the skill of the folder it lies in, the one `incoming` names and the one the stored page names.
pub(super) async fn write_review_asked(
    indexer: &Indexer,
    page_id: &str,
    incoming: Option<&str>,
) -> Result<Option<(String, String)>, JsonRpcError> {
    let stored = indexer
        .read_page_markdown(page_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("autonomy gate: {e}")))?;
    let skills = [
        instance_skill_of(page_id).map(str::to_owned),
        incoming.and_then(named_skill),
        stored.as_deref().and_then(named_skill),
    ];
    for skill in skills.into_iter().flatten() {
        if let Some(by) = review_asked_by(indexer, &skill).await? {
            return Ok(Some((skill, by)));
        }
    }
    Ok(None)
}

/// Whether these bytes are a deleted page's (`delete_page` keeps them, stamped `archived: true`).
fn is_archived(page_markdown: &str) -> bool {
    escurel_md::parse(page_markdown).is_ok_and(|page| {
        page.frontmatter
            .fields
            .get("archived")
            .and_then(escurel_md::YamlValue::as_bool)
            == Some(true)
    })
}

/// The gate's decision from a skill page's bytes. A page that does not parse cannot say it is `auto`,
/// so it holds: failing OPEN here would let anything that corrupts a skill page switch the gate off.
fn autonomy_requires_review(skill_page_markdown: &str) -> bool {
    let Ok(parsed) = escurel_md::parse(skill_page_markdown) else {
        return true;
    };
    match parsed.frontmatter.fields.get("autonomy") {
        None => false,
        Some(v) => v
            .as_str()
            .and_then(escurel_index::Autonomy::parse)
            .is_none_or(|a| a != escurel_index::Autonomy::Auto),
    }
}

/// The refusal of [`Indexer::skill_place_refusal`], as a write answers it.
pub(super) fn skill_defined_elsewhere(reason: String) -> Value {
    json!({
        "ok": false,
        "issues": [{
            "severity": "error",
            "code": "skill_defined_elsewhere",
            "location": "frontmatter.id",
            "message": reason,
        }],
    })
}

/// The issue of a batch whose members declare one skill twice (`Indexer::batch_skill_place_refusal`):
/// found before anything lands, so that the batch never lands in part.
pub(super) fn batch_skill_place_issue(members: &[(&str, &str)]) -> Option<Value> {
    let (page_id, reason) = Indexer::batch_skill_place_refusal(members)?;
    let mut issue = skill_defined_elsewhere(reason)["issues"][0].clone();
    issue["location"] = json!(page_id);
    Some(issue)
}

/// The base arguments a held `update_page` carried.
#[derive(Clone, Copy, Default)]
pub(super) struct HoldBase<'a> {
    sha256: Option<&'a str>,
    version: Option<&'a str>,
    require_exact: bool,
}

/// The `base_sha256` a held write's draft records (`""` = no page yet), or the
/// refusal to answer instead.
///
/// A draft has no `require_exact_base`, so a stale strict write conflicts now.
/// A stale `base_version` is recorded as the hash of the bytes it names, and
/// conflicts when no snapshot of them is left.
async fn draft_base(
    state: &crate::server::AppState,
    indexer: &Indexer,
    page_id: &str,
    content: &str,
    base: HoldBase<'_>,
) -> Result<Result<String, Value>, JsonRpcError> {
    if base.require_exact && base.version.is_none() {
        return Err(JsonRpcError::invalid_params(
            "update_page: `require_exact_base` needs a `base_version` to be exact about".to_owned(),
        ));
    }
    let _gate = state.update_page_gate.lock().await;
    let head = indexer
        .read_page_markdown(page_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("autonomy gate: {e}")))?;
    let head_sha256 = head
        .as_deref()
        .map(escurel_index::drafts::content_hash)
        .unwrap_or_default();
    let conflict = |location: &str, head_version: Option<&str>, message: String| {
        let mut refusal = json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "conflict",
                "location": location,
                "message": message,
            }],
            "head_sha256": head_sha256,
            "head_content": head,
        });
        if let Some(v) = head_version {
            refusal["head_version"] = json!(v);
        }
        refusal
    };
    let mut from_version = None;
    if let Some(version) = base.version {
        let Some(backend) = state.crdt_backend.as_ref() else {
            return Ok(Err(versioning_unavailable("base_version")));
        };
        absorb_lane_drift(state, indexer, "update_page", page_id, Some(content)).await?;
        let hlc = u64::try_from(backend.max_hlc(page_id).await.unwrap_or(0)).unwrap_or(0);
        let head_version = Version::from_op_count(hlc);
        if version != head_version.as_str() {
            let known = match Version::parse_op_count(version).and_then(|n| i64::try_from(n).ok()) {
                Some(n) if !base.require_exact => backend
                    .snapshot_at(page_id, n)
                    .await
                    .ok()
                    .flatten()
                    .and_then(|s| escurel_crdt::body_from_snapshot(&s).ok()),
                _ => None,
            };
            let Some(known) = known else {
                return Ok(Err(conflict(
                    "base_version",
                    Some(head_version.as_str()),
                    format!(
                        "base_version {version} is stale (head is {}); nothing was held for \
                         review — re-draft against head_content",
                        head_version.as_str()
                    ),
                )));
            };
            from_version = Some(escurel_index::drafts::content_hash(&known));
        }
    }
    match base.sha256 {
        Some(sha) if base.require_exact && sha != head_sha256 => Ok(Err(conflict(
            "base_sha256",
            None,
            "base_sha256 is stale — the page changed since it was read; nothing was held for \
             review — re-diff against head_content"
                .to_owned(),
        ))),
        Some(sha) => Ok(Ok(sha.to_owned())),
        None => Ok(Ok(from_version.unwrap_or(head_sha256))),
    }
}

/// The autonomy gate (owner decision 2026-10-04): a MACHINE caller's direct write to an instance of a
/// skill that asks for review does not land; it becomes an open draft and the answer says so, in the
/// shape `create_draft` answers. `base` is what the caller said it wrote against, and becomes the
/// draft's base: a write held on a stale base is shown and refused as stale, never re-based on a head
/// its author did not read. `Ok(None)` = not held, go on and write.
///
/// Admin tokens, people on plain agent-role tokens and `autonomy: auto` skills are untouched. PROMOTING a
/// draft never comes through here (it re-enters the ungated write), or an approver would hold their own
/// approval for ever.
pub(super) async fn hold_if_review_required(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    page_id: &str,
    content: &str,
    base: HoldBase<'_>,
) -> Result<Option<Value>, JsonRpcError> {
    // A MACHINE is gated even when its token is admin: the runner mints its agents' run tokens with the
    // admin role, and a gate that waved admins through would not apply to the one caller it exists for.
    // In Solo Local Mode (`state.local_mode`), instance writes to skills declaring `autonomy: review | confirm`
    // are also held as drafts so local governance matches the skill contract (promoting via `promote_draft`
    // bypasses this gate, and skill pages remain editable directly).
    let machine = is_machine_caller(caller);
    if !machine && !state.local_mode {
        return Ok(None);
    }
    // A skill page is one by its path or by what it declares, wherever it lies.
    let skill_page = indexer
        .is_skill_page_write(page_id, content)
        .await
        .map_err(|e| JsonRpcError::internal(format!("autonomy gate: {e}")))?;
    // In Solo Local Mode a person's skill pages stay directly editable.
    if !machine && skill_page {
        return Ok(None);
    }
    // A skill page is the gate's own configuration: a run that could edit it could write
    // `autonomy: auto` for itself and then land everything unreviewed. Every machine edit of a skill
    // page is held, whatever the skill says about its instances.
    let asked = if skill_page {
        // A draft of a write that could never land is not worth holding.
        if let Some(reason) = indexer
            .skill_place_refusal(page_id, content, None)
            .await
            .map_err(|e| JsonRpcError::internal(format!("autonomy gate: {e}")))?
        {
            return Ok(Some(skill_defined_elsewhere(reason)));
        }
        None
    } else {
        let Some(asked) = write_review_asked(indexer, page_id, Some(content)).await? else {
            return Ok(None);
        };
        Some(asked)
    };
    let base = match draft_base(state, indexer, page_id, content, base).await? {
        Ok(base) => base,
        Err(refusal) => return Ok(Some(refusal)),
    };
    let mut held = crate::mcp::tools_drafts::tool_create_draft(
        state,
        indexer,
        AclCaller { ..*caller },
        state.event_acl,
        write_acl,
        json!({ "target_page_id": page_id, "content": content, "base_sha256": base }),
    )
    .await?;
    if held.get("ok") == Some(&json!(true)) {
        held["held_for_review"] = json!(true);
        held["message"] = json!(match asked {
            None =>
                "a skill page configures what agents may do, so an agent's edit of it was held as \
                     an open draft; nothing changed until a person promotes it"
                    .to_owned(),
            Some((skill, by)) => format!(
                "`{skill}` asks for human review (`autonomy` on `{by}`), so this write was held as an \
                 open draft; nothing changed on the page until a reviewer promotes it"
            ),
        });
    }
    Ok(Some(held))
}

/// A MOVE or DELETE cannot be held as a draft (a draft carries the proposed bytes of ONE page, and a
/// removal has none), so a machine's attempt on a review skill is refused with a code that says whom to
/// ask, instead of landing unreviewed.
pub(super) async fn refuse_machine_removal(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    page_id: &str,
    incoming: Option<&str>,
    what: &str,
) -> Result<Option<Value>, JsonRpcError> {
    if !is_machine_caller(caller) {
        return Ok(None);
    }
    let message = if indexer
        .is_skill_page_write(page_id, incoming.unwrap_or_default())
        .await
        .map_err(|e| JsonRpcError::internal(format!("autonomy gate: {e}")))?
    {
        format!(
            "a skill page configures what agents may do: an agent run cannot {what} `{page_id}`. \
             Ask a person to do it"
        )
    } else {
        let Some((skill, by)) = write_review_asked(indexer, page_id, incoming).await? else {
            return Ok(None);
        };
        format!(
            "`{skill}` asks for human review (`autonomy` on `{by}`): an agent run cannot {what} \
             `{page_id}` on its own, and this cannot be held as a draft. Propose the change in a \
             draft of the page, or ask a person to do it"
        )
    };
    Ok(Some(json!({
        "ok": false,
        "issues": [{
            "severity": "error",
            "code": "review_required",
            "location": "page_id",
            "message": message,
        }],
    })))
}

/// The review rule asked again where a write is committed. What it asked before may have changed
/// while the write waited: the stored page's `skill:`, a skill's `autonomy:`, or, after an automatic
/// merge, the bytes themselves. Call with `update_page_gate` held. No draft is filed here; the answer
/// says to send the call again, which then meets the gate as it now stands. `incoming` is `None` for
/// a removal.
pub(crate) async fn review_refusal_at_commit(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    page_id: &str,
    incoming: Option<&str>,
) -> Result<Option<Value>, JsonRpcError> {
    let Some(mut refused) =
        refuse_machine_removal(indexer, caller, page_id, incoming, "write").await?
    else {
        return Ok(None);
    };
    refused["issues"][0]["retryable"] = json!(true);
    refused["issues"][0]["message"] = json!(format!(
        "`{page_id}` needs a person's review by the time it would be committed; nothing was written. \
         Send the call again to have it judged as things now stand"
    ));
    Ok(Some(refused))
}

/// The skill-authority gate (owner decision 2026-11-13): a write that adds, removes or changes an
/// authority key (`acl`, `agent`, `autonomy`, `schedule`, …; `escurel_types::skill_authority`) on a
/// SKILL page needs an admin, or a member of the stored page's `acl.update` — see
/// `Indexer::skill_authority_denied`. `incoming` is the page as it would be, `None` for a removal.
///
/// It follows `ESCUREL_WRITE_ACL` like the rest of the write ACL: `Enforce` refuses with `-32003`
/// `authority_keys_need_admin` naming the keys, `Log` records the would-be refusal and allows, `Off`
/// keeps the ungated behaviour. The admin-only system skills (`agent`, `runtime`) are enforced in
/// every mode, as they are for the ordinary write ACL.
pub(super) async fn skill_authority_refusal(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    page_id: &str,
    incoming: Option<&str>,
) -> Result<(), JsonRpcError> {
    let write_acl = write_acl.for_page(page_id, incoming.unwrap_or_default());
    if write_acl == crate::server::WriteAclMode::Off {
        return Ok(());
    }
    let keys = indexer
        .skill_authority_denied(caller, page_id, incoming)
        .await
        .map_err(|e| JsonRpcError::internal(format!("skill authority gate: {e}")))?;
    if keys.is_empty() {
        return Ok(());
    }
    let named = keys
        .iter()
        .map(|k| format!("`{k}`"))
        .collect::<Vec<_>>()
        .join(", ");
    if write_acl == crate::server::WriteAclMode::Log {
        tracing::warn!(
            subject = %caller.subject,
            page_id = %page_id,
            keys = %named,
            "skill-authority gate would deny this write (log mode) — allowing"
        );
        return Ok(());
    }
    // `*` and the default name only `escurel:admin`; a group list names its groups too.
    let admins = indexer.skill_write_policy().describe();
    let mut refusal = JsonRpcError::forbidden(format!(
        "`{page_id}`: changing {named} on a skill page needs {admins}, or membership of the \
         stored page's `acl.update` groups; an agent run never changes them. Propose it as a draft \
         and ask an admin to promote it"
    ))
    .with_code("authority_keys_need_admin", false);
    if let Some(data) = refusal.data.as_mut() {
        data["keys"] = json!(keys);
    }
    Err(refusal)
}

/// The `skill_page_needs_admin` issue when the skill-page rule (`ESCUREL_SKILL_ADMIN_GROUPS`) is
/// what refuses `caller` writing `content` at `page_id`; `None` when it is not. The mode is the
/// caller's to apply: this only names the refusal.
pub(super) async fn skill_page_issue(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    page_id: &str,
    content: &str,
    location: &str,
) -> Result<Option<Value>, JsonRpcError> {
    let denied = indexer
        .skill_page_write_denied(caller, page_id, content)
        .await
        .map_err(|e| JsonRpcError::internal(format!("skill-page rule: {e}")))?;
    Ok(denied.then(|| {
        json!({
            "severity": "error",
            "code": "skill_page_needs_admin",
            "location": location,
            "message": format!(
                "write denied: `{page_id}` is a skill page; writing it or promoting a draft of it \
                 needs {} (ESCUREL_SKILL_ADMIN_GROUPS). Propose the change with `create_draft` and \
                 ask an administrator to promote it",
                indexer.skill_write_policy().describe()
            ),
        })
    }))
}

/// The skill-page rule for one member of a batch (`promote_changeset`, `merge_branch`), asked before
/// any member lands so the batch is refused as a whole: `Some(issue)` to collect under `Enforce`;
/// `Log` records the would-be refusal and allows; `Off` skips.
pub(super) async fn skill_page_batch_issue(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    page_id: &str,
    content: &str,
) -> Result<Option<Value>, JsonRpcError> {
    // Not part of the write ACL: it binds every caller in every mode.
    if let Some(reason) = indexer
        .skill_place_refusal(page_id, content, None)
        .await
        .map_err(|e| JsonRpcError::internal(format!("skill-page rule: {e}")))?
    {
        return Ok(Some(skill_defined_elsewhere(reason)["issues"][0].clone()));
    }
    let mode = write_acl.for_page(page_id, content);
    if mode == crate::server::WriteAclMode::Off {
        return Ok(None);
    }
    let Some(issue) = skill_page_issue(indexer, caller, page_id, content, page_id).await? else {
        return Ok(None);
    };
    if mode == crate::server::WriteAclMode::Log {
        tracing::warn!(
            subject = %caller.subject,
            page_id = %page_id,
            "skill-page rule would refuse this batch member (log mode) — allowing"
        );
        return Ok(None);
    }
    Ok(Some(issue))
}

/// The per-instance WRITE ACL as one decision, shared by `update_page` and by promotion (which must
/// ask it BEFORE a write-back touches an external system). `Off` skips; `Log` records a would-be
/// denial and allows; `Enforce` answers the `forbidden` refusal. `Ok(None)` = go on.
pub(super) async fn write_acl_refusal(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    page_id: &str,
    content: &str,
) -> Result<Option<Value>, JsonRpcError> {
    // An agent's write scope (#823) answers first, by name: the run's record
    // and the agent author both need to tell "outside this agent's scope"
    // apart from "this subject may not write that page".
    if caller.agent_write_denied(page_id) {
        let agent = caller.agent.map_or("", |a| a.id.as_str());
        return Ok(Some(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "agent_scope_denied",
                "location": "page_id",
                "message": format!(
                    "write denied: agent `{agent}` is not scoped to write `{page_id}` \
                     (its `scopes.write`)"
                ),
            }],
        })));
    }
    let mode = write_acl.for_page(page_id, content);
    if mode == crate::server::WriteAclMode::Off {
        return Ok(None);
    }
    let allowed = indexer
        .may_write_page(caller, page_id, content)
        .await
        .map_err(|e| JsonRpcError::internal(format!("update_page acl: {e}")))?;
    if allowed {
        return Ok(None);
    }
    if mode == crate::server::WriteAclMode::Log {
        tracing::warn!(
            subject = %caller.subject,
            page_id = %page_id,
            "write-ACL would deny this write (log mode) — allowing"
        );
        return Ok(None);
    }
    if let Some(issue) = skill_page_issue(indexer, caller, page_id, content, "page_id").await? {
        return Ok(Some(json!({ "ok": false, "issues": [issue] })));
    }
    Ok(Some(json!({
        "ok": false,
        "issues": [{
            "severity": "error",
            "code": "forbidden",
            "location": "frontmatter",
            "message": format!(
                "write denied: caller `{}` does not own instance `{}`",
                caller.subject, page_id
            ),
        }],
    })))
}

/// The write ACL of a promotion: [`write_acl_refusal`] on the page, except for
/// a store proposal for a NEW object, which is judged by the review right on
/// its kind ([`Indexer::may_review_new_page`], author decision 2026-12-05):
/// there is no accepted page, and the proposed bytes (an edit made outside
/// escurel) must not grant their own write through an owner field or an `acl:`
/// block. Follows `ESCUREL_WRITE_ACL` like the page check.
pub(super) async fn promotion_acl_refusal(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    page_id: &str,
    content: &str,
    draft: &escurel_index::drafts::DraftInfo,
) -> Result<Option<Value>, JsonRpcError> {
    if !draft.is_new_object_proposal() {
        return write_acl_refusal(indexer, caller, write_acl, page_id, content).await;
    }
    if caller.agent_write_denied(page_id) {
        return write_acl_refusal(indexer, caller, write_acl, page_id, content).await;
    }
    let mode = write_acl.for_page(page_id, content);
    if mode == crate::server::WriteAclMode::Off {
        return Ok(None);
    }
    let allowed = indexer
        .may_review_new_page(caller, page_id, content)
        .await
        .map_err(|e| JsonRpcError::internal(format!("new object review acl: {e}")))?;
    if allowed {
        return Ok(None);
    }
    if mode == crate::server::WriteAclMode::Log {
        tracing::warn!(
            subject = %caller.subject,
            page_id = %page_id,
            "write-ACL would deny accepting this new object (log mode) — allowing"
        );
        return Ok(None);
    }
    Ok(Some(json!({
        "ok": false,
        "issues": [{
            "severity": "error",
            "code": "forbidden",
            "location": "page_id",
            "message": format!(
                "write denied: caller `{}` may not review pages of the kind of `{}`",
                caller.subject, page_id
            ),
        }],
    })))
}

/// `update_page` as a caller reaches it: the autonomy gate first, then the write.
pub(super) async fn tool_update_page(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: UpdatePageArgs = parse_args(args.clone(), "update_page")?;
    if a.branch.is_none() {
        let base = HoldBase {
            sha256: a.base_sha256.as_deref(),
            version: a.base_version.as_deref(),
            require_exact: a.require_exact_base,
        };
        if let Some(held) = hold_if_review_required(
            state, indexer, &caller, write_acl, &a.page_id, &a.content, base,
        )
        .await?
        {
            return Ok(held);
        }
    }
    tool_update_page_ungated(state, indexer, caller, write_acl, args).await
}

pub(super) async fn tool_update_page_ungated(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    args: Value,
) -> Result<Value, JsonRpcError> {
    update_page_checked(state, indexer, caller, write_acl, args, true, false, None).await
}

/// Internal overlay materialisation for `delete_page { branch }`: the caller already passed
/// `require_open_branch` and `record_fork_point`, and the merge is the review gate.
async fn tool_update_page_branch_overlay(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    args: Value,
) -> Result<Value, JsonRpcError> {
    update_page_checked(state, indexer, caller, write_acl, args, true, true, None).await
}

/// `update_page` for a write whose archive was already judged as part of a batch (a changeset
/// member after `promote_changeset`'s pre-flight, or a branch merge): the in-use guard is not asked
/// again against the saved corpus, where a member that lands first would see a referrer that a
/// later member of the same batch archives.
pub(super) async fn tool_update_page_batch_judged(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    args: Value,
) -> Result<Value, JsonRpcError> {
    update_page_checked(state, indexer, caller, write_acl, args, false, false, None).await
}

/// Promotion uses the same write gate to recheck the evaluated bytes and suite.
pub(super) async fn tool_update_page_promoting_draft(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    args: Value,
    draft: &escurel_index::drafts::DraftInfo,
    reviewer: &str,
) -> Result<Value, JsonRpcError> {
    update_page_checked(
        state,
        indexer,
        caller,
        write_acl,
        args,
        false,
        false,
        Some((draft, reviewer)),
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn update_page_checked(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    args: Value,
    relation_guard: bool,
    branch_overlay: bool,
    // The draft this write promotes, with the subject that accepted it.
    promoting_draft: Option<(&escurel_index::drafts::DraftInfo, &str)>,
) -> Result<Value, JsonRpcError> {
    let mut a: UpdatePageArgs = parse_args(args, "update_page")?;

    // ── Branch write context (#512 §2). ──
    //
    // Resolved FIRST, before any guard reads `page_id` or `content`: a branch
    // write targets a different page and carries a server-stamped
    // `scenario`, so every check below must see the rewritten write rather
    // than the caller's base-timeline version of it.
    //
    // Fork-point sampling happens LATER, under `update_page_gate` (so CRDT
    // `base_version` and `base_sha256` are sampled atomically), and persistence
    // happens ONLY after the write succeeds (so a refused first write never
    // pins a stale fork point). If the branch ALREADY holds this member (e.g.
    // an untracked legacy pre-upgrade overlay), `pending_branch_fork` stays
    // `None` so we never manufacture a fake fork point from the moved base.
    struct PendingBranchFork {
        branch: String,
        base_page_id: String,
        caller_base_sha256: Option<String>,
    }
    let mut pending_branch_fork: Option<PendingBranchFork> = None;
    let parsed_meta = escurel_md::parse(&a.content).ok().map(|d| {
        let scenario = d
            .frontmatter
            .fields
            .get("scenario")
            .and_then(escurel_md::YamlValue::as_str)
            .map(str::to_owned);
        let skill = d
            .frontmatter
            .fields
            .get("skill")
            .and_then(escurel_md::YamlValue::as_str)
            .map(str::to_owned);
        let slug = d
            .frontmatter
            .fields
            .get("id")
            .and_then(escurel_md::YamlValue::as_str)
            .map(str::to_owned);
        (scenario, skill, slug)
    });
    if let Some(branch) = a.branch.clone() {
        match crate::mcp::tools_branches::require_open_branch(indexer, &caller, &branch).await? {
            Ok(_) => {}
            Err(refusal) => return Ok(refusal),
        }
        let base_target = a.page_id.clone();
        let overlay = crate::mcp::tools_branches::overlay_page_id(&a.page_id, &branch);
        let (skill, slug) = parsed_meta
            .as_ref()
            .map(|(_, sk, sl)| (sk.as_deref(), sl.as_deref()))
            .unwrap_or((None, None));
        let already_in_branch = crate::mcp::tools_branches::branch_already_holds_member(
            indexer, &branch, &overlay, skill, slug,
        )
        .await?;
        // On the FIRST write to a page on a branch, honour any caller-supplied
        // `base_sha256` against the BASE page (checked under `update_page_gate`
        // below) rather than discarding it. On subsequent writes to the same
        // branch member, drop it (it cannot apply to the overlay).
        let caller_base_sha256 = a.base_sha256.take();
        if !already_in_branch {
            pending_branch_fork = Some(PendingBranchFork {
                branch: branch.clone(),
                base_page_id: base_target,
                caller_base_sha256,
            });
        }
        a.page_id = overlay;
        a.content = crate::mcp::tools_branches::stamp_scenario(&a.content, &branch);
    } else if let Some((Some(name), skill, slug)) = parsed_meta
        && indexer
            .get_branch(&name)
            .await
            .map_err(|e| JsonRpcError::internal(format!("branch: {e}")))?
            .is_some()
    {
        // A hand-written `scenario:` naming a REGISTERED branch is a write into that branch: it
        // answers to the same ownership rule as the `branch:` argument (the merge selects by
        // scenario, so a planted page would land). An unregistered name stays the legacy overlay.
        if let Err(refusal) =
            crate::mcp::tools_branches::require_open_branch(indexer, &caller, &name).await?
        {
            return Ok(refusal);
        }
        let already_in_branch = crate::mcp::tools_branches::branch_already_holds_member(
            indexer,
            &name,
            &a.page_id,
            skill.as_deref(),
            slug.as_deref(),
        )
        .await?;
        if !already_in_branch {
            let base_twin = match (skill.as_deref(), slug.as_deref()) {
                (Some(sk), Some(sl)) => indexer
                    .base_twin(sk, sl)
                    .await
                    .map_err(|e| JsonRpcError::internal(format!("branch fork point: {e}")))?,
                _ => None,
            };
            let target = base_twin
                .unwrap_or_else(|| crate::mcp::tools_branches::base_page_id(&a.page_id, &name));
            let caller_base_sha256 = a.base_sha256.take();
            pending_branch_fork = Some(PendingBranchFork {
                branch: name,
                base_page_id: target,
                caller_base_sha256,
            });
        }
    }

    // A page mirrored to a remote store is written conditionally on the
    // version the writer read: a write without a base is refused, never
    // guessed (`base_sha256`, `""` for a page that does not exist yet, or
    // `base_version`).
    if a.base_sha256.is_none()
        && a.base_version.is_none()
        && crate::mirror_write::mirror_for(state, &a.page_id).is_some()
    {
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "base_required",
                "location": "base_sha256",
                "message": format!(
                    "`{}` is mirrored to a remote store: a write must name the page it is based on",
                    a.page_id
                ),
                "suggestion": "pass the `content_sha256` `expand` returned as `base_sha256` \
                               (`\"\"` to create the page)",
            }],
        }));
    }

    // `require_exact_base` without a base is a caller bug, and the harmless
    // reading of it — ignore the flag — is the one that loses data: the caller
    // asked for a strict CAS and would get an unguarded write. Rejected as
    // invalid params so a retry cannot help and the mistake is loud.
    if a.require_exact_base && a.base_version.is_none() {
        return Err(JsonRpcError::invalid_params(
            "update_page: `require_exact_base` needs a `base_version` to be exact about".to_owned(),
        ));
    }

    // Read-only-backend guard (REQ-BK-03): reject an attempt to write backend
    // data for a non-writable backend (creating a sql_view/document instance
    // via update_page, or stripping its backend_ref) with a typed
    // `backend_read_only` Issue. Overlay co-authoring stays allowed.
    if let Some(reason) = indexer
        .backend_read_only_rejection(&a.page_id, &a.content)
        .await
        .map_err(|e| JsonRpcError::internal(format!("update_page backend guard: {e}")))?
    {
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "backend_read_only",
                "location": "frontmatter.backend_ref",
                "message": reason,
            }],
        }));
    }

    // A `write_back` intent is not a direct write: it must be a draft.
    if let Some(r) = crate::sql_rows::write_rejection(indexer, &a.page_id, &a.content, false)
        .await
        .map_err(|e| JsonRpcError::internal(format!("update_page rows guard: {e}")))?
    {
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": r.code,
                "location": r.location,
                "message": r.message,
            }],
        }));
    }
    // `instances: rows` guard (stage 3): a row page is the row's linked markdown. The write may not
    // touch a source column, smuggle a `backend_ref`, or invent a row.
    if let Some(r) = indexer
        .rows_write_rejection(&a.page_id, &a.content)
        .await
        .map_err(|e| JsonRpcError::internal(format!("update_page rows guard: {e}")))?
    {
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": r.code,
                "location": r.location,
                "message": r.message,
            }],
        }));
    }
    // The same guard for a row of a REMOTE `rows` skill (REST/MCP).
    if let Some(r) =
        crate::remote_rows::write_rejection(indexer, &state.egress, &a.page_id, &a.content, false)
            .await
            .map_err(|e| JsonRpcError::internal(format!("update_page rows guard: {e}")))?
    {
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": r.code,
                "location": r.location,
                "message": r.message,
            }],
        }));
    }

    // Base-layer guard (REQ-LAYER-02): a page imported from a subscribed
    // pack (`layer: base@<pack>@<version>`) is read-only at this node, and
    // `update_page` may not fabricate one. Same dispatch seam as the
    // backend guard above, lifted from per-backend-kind to per-page-layer.
    if let Some(reason) = indexer
        .layer_read_only_rejection(&a.page_id, &a.content)
        .await
        .map_err(|e| JsonRpcError::internal(format!("update_page layer guard: {e}")))?
    {
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "layer_read_only",
                "location": "frontmatter.layer",
                "message": reason,
            }],
        }));
    }

    // Curator marker guard (REQ-PROMO-01 / AT-PROMO-2): `promotable:
    // true` gates what may leave this node through the promotion
    // harvest, so only a curator (admin in the v1 two-role model) may
    // write it. Fail-closed: any non-admin draft carrying a truthy
    // `promotable` refuses — an agent can neither self-promote a page
    // nor keep the marker alive by re-writing a curated page.
    if !caller.is_admin
        && escurel_md::parse(&a.content).is_ok_and(|p| {
            p.frontmatter
                .fields
                .get("promotable")
                .and_then(escurel_md::YamlValue::as_bool)
                == Some(true)
        })
    {
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "promotable_requires_curator",
                "location": "frontmatter.promotable",
                "message": "`promotable: true` marks content eligible to leave this \
                            node through the promotion harvest; only a curator \
                            (admin role) may set or keep it",
            }],
        }));
    }

    // Shadow-creation gate (REQ-LAYER-03 / agy review): an overlay skill
    // page with a base skill's id changes which DEFINITION governs that
    // id's instances — backend binding, ACL, required_frontmatter. That
    // is curator work; an unprivileged agent authoring one would hijack
    // pack governance. Keyed on the draft's own skill id vs the indexed
    // base pages, so it also holds for the auto-merge path (the id is
    // identical on every side of a merge).
    if !caller.is_admin
        && let Ok(parsed) = escurel_md::parse(&a.content)
        && parsed.frontmatter.page_kind == PageKind::Skill
    {
        let skill_id = parsed
            .frontmatter
            .fields
            .get("id")
            .and_then(escurel_md::YamlValue::as_str)
            .unwrap_or_default()
            .to_owned();
        if !skill_id.is_empty()
            && indexer
                .skill_page_conflict(&skill_id, &a.page_id)
                .await
                .map_err(|e| JsonRpcError::internal(format!("update_page shadow gate: {e}")))?
                .is_some()
        {
            return Ok(json!({
                "ok": false,
                "issues": [{
                    "severity": "error",
                    "code": "shadow_requires_curator",
                    "location": "frontmatter.id",
                    "message": format!(
                        "skill `{skill_id}` is provided by a subscribed pack; authoring \
                         an overlay that shadows it changes which definition governs \
                         its instances — only a curator (admin role) may do that"
                    ),
                }],
            }));
        }
    }

    // Deterministic per-instance WRITE ACL (symmetric to the read ACL):
    // only the resolved owner (or admin) may mutate an owner-private
    // instance; public/no-owner instances are admin-write-only. `Off`
    // skips; `Log` records a would-be denial but allows; `Enforce` rejects.
    let refused = match promoting_draft {
        Some((draft, _)) if draft.is_new_object_proposal() => {
            promotion_acl_refusal(indexer, &caller, write_acl, &a.page_id, &a.content, draft)
                .await?
        }
        _ => write_acl_refusal(indexer, &caller, write_acl, &a.page_id, &a.content).await?,
    };
    if let Some(refused) = refused {
        return Ok(refused);
    }

    // #246 optimistic concurrency + monotonic versions + CRDT auto-merge. The
    // page version is `v<max_hlc>` from the CRDT backend (shared with the
    // apply_op session space). When a client sends a stale `base_version` the
    // head has advanced concurrently; rather than clobber or immediately
    // reject, attempt a Loro three-way auto-merge of (base → head) and
    // (base → incoming). A clean merge is persisted (`auto_merged: true`); an
    // unmergeable one falls back to `{ok:false, code:conflict, head_content}`
    // for the client to re-draft. Enforced only when a CRDT backend is wired;
    // otherwise behaviour is unchanged.
    //
    // The gate makes check-then-write atomic: the staleness decision, the
    // indexed write, and the `new_version` assignment must not interleave
    // with another `update_page`, or N simultaneous writes carrying the
    // same stale base all pass validation and silently last-write-win
    // (observed downstream: 20 racing read-modify-writes converged to one
    // survivor). Held to the end of the version bump below; every early
    // return releases it on drop. A page mirrored to a remote store releases it
    // for the remote call only (`crate::mirror_write`).
    let cas_gate = state.update_page_gate.lock().await;

    // A store proposal's one four-eyes rule, again under the gate, on the
    // draft as it is now (filing adds editors and filers; a newer version
    // replaces it).
    if let Some((draft, reviewer)) = promoting_draft
        && draft.is_store_proposal()
    {
        let current = indexer
            .get_draft(&draft.draft_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("promote_draft current proposal: {e}")))?
            .filter(|d| d.status == "open" && d.content_sha256 == draft.content_sha256);
        let Some(current) = current else {
            return Err(write_error(
                "promote_draft",
                &IndexerError::Store(escurel_storage::StoreError::Changed(
                    crate::mirror_write::mirror_for(state, &draft.target_page_id)
                        .and_then(|m| m.remote_key_of(&draft.target_page_id))
                        .ok_or_else(|| {
                            JsonRpcError::internal(
                                "a store proposal of an unmirrored page".to_owned(),
                            )
                        })?,
                )),
            ));
        };
        // Every person involved, as the draft is now: a member who filed it
        // meanwhile is one of them.
        if let Some(refused) =
            super::tools_drafts::store_acceptance_refusal(state, &caller, reviewer, &current)
        {
            return Ok(refused);
        }
    }

    if let Some((draft, _)) = promoting_draft {
        if let Some(refused) =
            super::skill_improvement::promotion_refusal(indexer, draft, &a.content).await?
        {
            return Ok(refused);
        }
        if super::skill_improvement::request_for_draft(
            indexer,
            draft.event_id.as_deref(),
            draft.root_event_id.as_deref(),
        )
        .await?
        .is_some()
        {
            // A CRDT draft edit also takes this gate. Re-read after acquiring it:
            // the draft snapshot loaded before waiting may no longer be current.
            let current = indexer.get_draft(&draft.draft_id).await.map_err(|e| {
                JsonRpcError::internal(format!("promote_draft current candidate: {e}"))
            })?;
            if current
                .as_ref()
                .is_none_or(|current| current.status != "open" || current.content != draft.content)
            {
                return Ok(super::skill_improvement::refusal(
                    "improvement_evaluation_stale",
                    "The candidate changed while approval was waiting. Review and evaluate its current bytes.",
                ));
            }
            // Evaluation authorizes only these exact bytes; an automatic merge is a new candidate.
            a.base_version = None;
            a.base_sha256 = draft.base_sha256.clone();
        }
    }

    // Content-hash CAS (#354): checked under the same gate as the
    // version CAS so the read-compare-write cannot interleave with a
    // concurrent update. Absent page hashes to the "" sentinel.
    let sampled_branch_fork = if let Some(pending) = &pending_branch_fork {
        let sampled = crate::mcp::tools_branches::sample_fork_point(
            state,
            indexer,
            &pending.branch,
            &pending.base_page_id,
        )
        .await?;
        if let Some(want) = pending.caller_base_sha256.as_deref()
            && want != sampled.base_sha256
        {
            return Ok(json!({
                "ok": false,
                "issues": [{
                    "severity": "error",
                    "code": "conflict",
                    "location": "base_sha256",
                    "message": if sampled.head_markdown.is_none() {
                        "base_sha256 names a page state, but no base page exists yet \
                         (send an empty base_sha256 to create on the branch)"
                            .to_owned()
                    } else {
                        "base_sha256 is stale — the base page changed since you read it; \
                         re-read before writing to the branch"
                            .to_owned()
                    },
                }],
                "head_sha256": sampled.base_sha256,
                "head_content": sampled.head_markdown,
            }));
        }
        Some(sampled)
    } else {
        None
    };

    if let Some(want) = a.base_sha256.as_deref() {
        let current = indexer
            .read_page_markdown(&a.page_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("update_page hash guard: {e}")))?;
        let head_sha256 = current
            .as_deref()
            .map(|c| {
                use sha2::{Digest, Sha256};
                format!("{:x}", Sha256::digest(c.as_bytes()))
            })
            .unwrap_or_default();
        if want != head_sha256 {
            return Ok(json!({
                "ok": false,
                "issues": [{
                    "severity": "error",
                    "code": "conflict",
                    "location": "base_sha256",
                    "message": if current.is_none() {
                        "base_sha256 names a page state, but no page exists yet \
                         (send an empty base_sha256 to approve a create)"
                            .to_owned()
                    } else {
                        "base_sha256 is stale — the page changed since the \
                         held write was drafted; re-diff against head_content"
                            .to_owned()
                    },
                }],
                "head_sha256": head_sha256,
                "head_content": current,
            }));
        }
    }

    absorb_lane_drift(state, indexer, "update_page", &a.page_id, Some(&a.content)).await?;
    let head_hlc = match state.crdt_backend.as_ref() {
        Some(b) => u64::try_from(b.max_hlc(&a.page_id).await.unwrap_or(0)).unwrap_or(0),
        None => 0,
    };
    // The content we ultimately persist — an auto-merge may replace the raw
    // incoming draft with the merged result.
    let (content_to_write, auto_merged) = match resolve_base_version(
        state,
        &a.page_id,
        a.base_version.as_deref(),
        a.require_exact_base,
        &a.content,
        head_hlc,
    )
    .await
    {
        Cas::Conflict(issue) => return Ok(issue),
        Cas::Clean => (a.content.clone(), false),
        Cas::Merged(merged) => (merged, true),
    };

    // Re-run the write guards on the MERGED artifact (agy review): the
    // draft-side checks above saw `a.content`, but a clean auto-merge
    // persists `content_to_write`, whose frontmatter can carry keys the
    // head gained since the caller's base — including a laundered
    // `layer: base@…` or `promotable: true`. Whatever produced the
    // final content, what persists must pass the same gates.
    if auto_merged {
        if let Some(reason) = indexer
            .backend_read_only_rejection(&a.page_id, &content_to_write)
            .await
            .map_err(|e| JsonRpcError::internal(format!("update_page merged backend guard: {e}")))?
        {
            return Ok(json!({
                "ok": false,
                "issues": [{
                    "severity": "error",
                    "code": "backend_read_only",
                    "location": "frontmatter.backend_ref",
                    "message": reason,
                }],
            }));
        }
        if let Some(reason) = indexer
            .layer_read_only_rejection(&a.page_id, &content_to_write)
            .await
            .map_err(|e| JsonRpcError::internal(format!("update_page merged layer guard: {e}")))?
        {
            return Ok(json!({
                "ok": false,
                "issues": [{
                    "severity": "error",
                    "code": "layer_read_only",
                    "location": "frontmatter.layer",
                    "message": reason,
                }],
            }));
        }
        if !caller.is_admin
            && escurel_md::parse(&content_to_write).is_ok_and(|p| {
                p.frontmatter
                    .fields
                    .get("promotable")
                    .and_then(escurel_md::YamlValue::as_bool)
                    == Some(true)
            })
        {
            return Ok(json!({
                "ok": false,
                "issues": [{
                    "severity": "error",
                    "code": "promotable_requires_curator",
                    "location": "frontmatter.promotable",
                    "message": "the auto-merged result would persist `promotable: true`; \
                                only a curator (admin role) may write the marker — \
                                re-draft against the current head",
                }],
            }));
        }
    }

    // The skill-authority gate, under the gate and on what persists: the stored page is the head
    // read inside the lock (an admin's concurrent change cannot be reverted by a write judged
    // against an older head), and `content_to_write` is the auto-merge result, which can carry
    // keys the caller never sent (a refused session's ops live on in the CRDT head). Asked after
    // the ordinary write ACL, so a write that ACL refuses keeps that refusal's shape.
    skill_authority_refusal(
        indexer,
        &caller,
        write_acl,
        &a.page_id,
        Some(&content_to_write),
    )
    .await?;

    // Refuse a write the dry run would have rejected. `update_page` did not
    // validate at all, so `page validate` and `page update` disagreed — and
    // agents call `update`. That is how an instance with no `id:` and links
    // to non-existent customers got into a real tenant.
    //
    // Error severity only: warnings (a forward reference to a page not
    // written yet) stay writable, which is what makes seeding and multi-part
    // `continues:` chains work.
    let issues = indexer
        .validate(Some(&a.page_id), &content_to_write)
        .await
        .map_err(|e| JsonRpcError::internal(format!("update_page validate: {e}")))?;
    // Enforce LINK INTEGRITY and PAGE IDENTITY only — the checks that decide
    // whether a page is reachable and whether its graph edges are real.
    //
    // Deliberately NOT `required_frontmatter` completeness. Enforcing that
    // here immediately broke escurel's own `distill` workflow: the echo
    // harness writes a `distill-claim` with no `target_page`, which its skill
    // requires. That violation is real and predates this change — it was
    // invisible because `update_page` never validated at all — but fixing it
    // is a separate migration with its own blast radius, and it must not
    // gate closing the link-integrity hole. `page validate` still reports it,
    // as it always has.
    let blocking = blocking_issues(state, &issues);

    // Log mode: tell the operator, allow the write, and leave the response
    // identical to an unlinted server's — the point of the middle rung is to
    // measure the blast radius without any client observing a change.
    if state.autonomy_lint == crate::server::AutonomyLintMode::Log
        && let Some(i) = issues
            .iter()
            .find(|i| i.code == "frontmatter_autonomy_unknown")
    {
        tracing::warn!(
            page_id = %a.page_id,
            message = %i.message,
            "autonomy lint (log mode): unrecognised `autonomy:` value written",
        );
    }

    if !blocking.is_empty() {
        // Log it: a refused write is otherwise invisible to the operator —
        // the tool call succeeds and only the `ok:false` payload carries the
        // reason, which an agent may swallow.
        tracing::warn!(
            page_id = %a.page_id,
            issues = %blocking
                .iter()
                .map(|i| format!("{}@{}: {}", i.code, i.location, i.message))
                .collect::<Vec<_>>()
                .join("; "),
            "update_page rejected by validation"
        );
        return Ok(json!({
            "ok": false,
            "issues": issues.iter().map(issue_to_json).collect::<Vec<_>>(),
        }));
    }
    // The in-use guard for an archive that arrives as a write (`archived: true` on a live page),
    // judged against the saved corpus under the same gate as the write. A page that is already
    // archived, a page created archived, and a branch overlay are not archives of a live page.
    if relation_guard
        && a.branch.is_none()
        && escurel_index::drafts::content_is_archived(&content_to_write)
        && indexer
            .read_page_markdown(&a.page_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("update_page archive guard: {e}")))?
            .is_some_and(|stored| !escurel_index::drafts::content_is_archived(&stored))
        && let Some(refused) = relation_in_use_refusal(
            indexer,
            &a.page_id,
            "archive",
            &std::collections::HashMap::new(),
        )
        .await?
    {
        return Ok(refused);
    }
    if !branch_overlay
        && a.branch.is_none()
        && promoting_draft.is_none()
        && let Some(refused) =
            review_refusal_at_commit(indexer, &caller, &a.page_id, Some(&content_to_write)).await?
    {
        return Ok(refused);
    }
    // The write, attributed. `stamped_principal` reads ONLY the verified
    // token subject — nothing from `a`, so no argument, frontmatter key or
    // `provenance` block the caller sent can reach the column (#357).
    let (_cas_gate, written) = crate::mirror_write::write_page(
        state,
        indexer,
        cas_gate,
        &a.page_id,
        &content_to_write,
        stamped_principal(caller.subject),
        promoting_draft
            .map(|(draft, reviewer)| crate::mirror_write::DraftDecision { draft, reviewer }),
    )
    .await;
    match written {
        Ok(written) => {
            // Persist the branch fork point as soon as the local overlay write succeeds, BEFORE
            // `publish_page_sync`: if lake publication fails transiently, retrying the branch
            // write must not leave an untracked overlay with no fork row.
            if let Some(sampled) = sampled_branch_fork.as_ref() {
                crate::mcp::tools_branches::persist_fork_point(indexer, sampled).await?;
            }
            // #558: the write above is only durable in the local DuckDB,
            // which `SingleFileStore::Always` wipes on every writer
            // boot. Publish this page's rows into the lake NOW, still
            // inside this handler, so a client cannot observe `ok:true`
            // before the write survives a restart. Scoped to this one
            // page (`Indexer::publish_page_sync`, O(page)) — the
            // corpus-wide `publish_lake` on its 5-minute timer would be
            // far too expensive to call per write. If this fails, the
            // page content is NOT considered durable: refuse the
            // response rather than returning `ok:true` for a write that
            // only local-DuckDB-deep, matching every other writer path.
            if let Some(cfg) = state.lake.as_ref() {
                indexer
                    .publish_page_sync(cfg, &a.page_id)
                    .await
                    .map_err(|e| {
                        JsonRpcError::internal(format!(
                            "update_page: wrote locally but failed to publish durably to the \
                             lake: {e}"
                        ))
                    })?;
            }
            // Advance the monotonic version: snapshot the new whole-page content
            // at the next hlc so `max_hlc` (and any later `base_version` read)
            // reflects this write. The apply_op session path reads the same
            // space, so co-authoring and whole-page writes share versions.
            let new_version = if let Some(backend) = state.crdt_backend.as_ref() {
                let bytes = snapshot_bytes_from_markdown(&content_to_write)
                    .map_err(|e| JsonRpcError::internal(format!("update_page crdt: {e}")))?;
                // Allocate through the backend rather than stamping
                // `head_hlc + 1` read earlier under the gate: a live session
                // on this page allocates from the same space and does not
                // take that gate, so `head_hlc + 1` could already be spoken
                // for. The backend is the single authority (F1.3).
                let next = backend
                    .snapshot_next(&a.page_id, &Snapshot::new(bytes))
                    .await
                    .map(|h| u64::try_from(h).unwrap_or(head_hlc + 1))
                    .unwrap_or(head_hlc + 1);
                Version::from_op_count(next).as_str().to_owned()
            } else {
                "v1".to_owned()
            };

            // WI-6 absorption instrumentation: count the CONFIRMED write by
            // origin — the same runner/workflow-provenance discriminator the
            // page-edited suppression below uses. The runner/human ratio over
            // time is the interlocked-loops convergence curve.
            let origin = if a
                .provenance
                .as_ref()
                .is_some_and(|p| p.get("workflow").is_some() || p.get("runner").is_some())
            {
                "runner"
            } else {
                "human"
            };
            state.metrics.inc_write(indexer.tenant(), origin);

            // #246 eager per-edit improvement: an OUT-OF-BAND edit (no runner
            // provenance) optionally emits a `page-edited` inbox event so the
            // reactive loop re-lints/re-verifies the touched page. Runner-
            // orchestrated writes carry provenance → suppressed (the cascade
            // already handles them), so there is no loop storm.
            maybe_emit_page_edited(
                state.emit_edit_events,
                indexer,
                &state.events_tx,
                &a.page_id,
                a.provenance.as_ref(),
            )
            .await;

            // Announce the confirmed write as an inbox event, so a consumer
            // can be woken by a write instead of polling for it.
            emit_page_event(indexer, state.webhook.as_ref(), &a, &new_version);
            let mut out = json!({
                "ok": true,
                "issues": [],
                "new_version": new_version,
                "auto_merged": auto_merged,
            });
            // The page and the decision landed, but the decision's review
            // event or inbox assignment could not be stored yet: not an
            // error (nothing to retry for the caller), and recovery
            // announces it from the mirror's journal.
            if !written.announced {
                out["announced"] = json!(false);
            }
            Ok(out)
        }
        // The protected meta-skill rejects the write as an
        // error-severity issue rather than an opaque server error.
        Err(IndexerError::MetaSkillProtected { reason }) => Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "meta_skill_protected",
                "location": "frontmatter",
                "message": reason,
            }],
        })),
        Err(IndexerError::SkillDefinedElsewhere { reason }) => Ok(skill_defined_elsewhere(reason)),
        Err(e) => Err(write_error("update_page", &e)),
    }
}

#[derive(Deserialize)]
pub(super) struct DeletePageArgs {
    page_id: String,
    /// Optimistic-concurrency guard (#300, symmetric with `update_page`): the
    /// version the client last read. A stale value conflicts.
    #[serde(default)]
    base_version: Option<String>,
    /// Content-hash CAS (symmetric with `update_page`, works on every gateway
    /// without a CRDT backend): hex SHA-256 of the page state the caller expects
    /// to delete. A stale hash conflicts under `update_page_gate`.
    #[serde(default)]
    base_sha256: Option<String>,
    /// Delete on a BRANCH (#512 §3): a tombstone, not a retraction. The base
    /// page is untouched; the branch's overlay for that slug is marked
    /// deleted, so the slug reads as absent ON THE BRANCH and lands as a real
    /// delete when the branch merges.
    #[serde(default)]
    branch: Option<String>,
}

#[derive(serde::Deserialize)]
pub(super) struct MovePageArgs {
    #[serde(alias = "from_page_id", alias = "from_page")]
    from: String,
    #[serde(alias = "to_page_id", alias = "to_page")]
    to: String,
}

/// #558 fast-follow: `update_page` already holds `ok:true` for a scoped,
/// synchronous lake publish (`Indexer::publish_page_sync`) so a caller
/// never observes a write that only survives in the local DuckDB
/// `SingleFileStore::Always` wipes on every writer boot. delete/purge/move
/// share that same gap — this is the one-line hook each uses to close it.
/// `page_id`'s local rows may be present (a fresh archive/rename target)
/// or absent (a delete/purge/vacated move source, which correctly
/// publishes zero rows and removes any stale lake copy) — both are valid
/// inputs to the scoped publish.
pub(super) async fn publish_durably(
    state: &crate::server::AppState,
    indexer: &Indexer,
    page_id: &str,
) -> Result<(), JsonRpcError> {
    if let Some(cfg) = state.lake.as_ref() {
        indexer.publish_page_sync(cfg, page_id).await.map_err(|e| {
            JsonRpcError::internal(format!(
                "wrote locally but failed to publish durably to the lake: {e}"
            ))
        })?;
    }
    Ok(())
}

/// The refusal for archiving or renaming `page_id` that the page's skill declares
/// (`instance_frozen`, `instance_immutable`, `instance_protected`, in that order): `None` when
/// the skill declares none of them for this page.
pub(super) async fn removal_refusal(
    indexer: &Indexer,
    page_id: &str,
    action: &str,
) -> Result<Option<Value>, JsonRpcError> {
    let issue = indexer
        .removal_issue(page_id, action)
        .await
        .map_err(|e| JsonRpcError::internal(format!("{action} removal guard: {e}")))?;
    Ok(issue.map(|issue| {
        json!({
            "ok": false,
            "issues": [crate::mcp::tools_read::issue_to_json(&issue)],
        })
    }))
}

/// The `relation_in_use` refusal for archiving or renaming `page_id`: `None`
/// when no live instance holds a declared link to it. `pending` is the
/// content a changeset will write alongside (empty for a single write).
pub(super) async fn relation_in_use_refusal(
    indexer: &Indexer,
    page_id: &str,
    action: &str,
    pending: &std::collections::HashMap<String, String>,
) -> Result<Option<Value>, JsonRpcError> {
    let referrers = indexer
        .relation_referrers(page_id, pending)
        .await
        .map_err(|e| JsonRpcError::internal(format!("{action} relation guard: {e}")))?;
    Ok(referrers.issue(page_id, action).map(|issue| {
        json!({
            "ok": false,
            "issues": [crate::mcp::tools_read::issue_to_json(&issue)],
            "referrers": referrers
                .items
                .iter()
                .map(|r| json!({ "page_id": r.page_id, "field": r.field }))
                .collect::<Vec<_>>(),
            "referrers_total": referrers.total,
        })
    }))
}

/// `move_page`: rename a page id, leaving nothing behind.
///
/// Distinct from `delete_page` on purpose. A delete is a *retraction* and
/// keeps the markdown as the audit record; a move is a *rename* and must not,
/// or every restructure litters the canonical store with husks. Restructuring
/// one tenant's 59 instance ids with update+delete left 59 of them.
pub(super) async fn tool_move_page(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: MovePageArgs = parse_args(args, "move_page")?;
    // Not on the remote store mirror's write sequence yet: refused before
    // anything is written when either end is mirrored, so a move never
    // half-applies (the destination written, the source refused).
    refuse_mirrored(state, "move_page", &[&a.from, &a.to])?;
    // A move writes BOTH ids: it removes `from` and creates `to`, so a machine may not move a page out
    // of a review skill, nor INTO one (that would land bytes in the namespace unreviewed).
    for id in [&a.from, &a.to] {
        if let Some(refused) = refuse_machine_removal(indexer, &caller, id, None, "move").await? {
            return Ok(refused);
        }
    }

    // The gate every page write takes, held from the read of `from` to the move: the checks below
    // (the skill-authority gate among them) judge exactly the bytes that move, and no concurrent
    // write can change them in between.
    let _cas_gate = state.update_page_gate.lock().await;
    let Some(existing) = indexer
        .read_page_markdown(&a.from)
        .await
        .map_err(|e| JsonRpcError::internal(format!("move_page read: {e}")))?
    else {
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "not_found",
                "location": "from",
                "message": format!("no page `{}` to move", a.from),
            }],
        }));
    };

    for (id, incoming) in [(&a.from, None), (&a.to, Some(existing.as_str()))] {
        if let Some(refused) = review_refusal_at_commit(indexer, &caller, id, incoming).await? {
            return Ok(refused);
        }
    }

    // Same gates as delete_page, evaluated against the stored page: a move is
    // a write to both ids, so a backend- or layer-managed page (or moving into
    // a backend-managed skill folder) is off limits.
    if let Some(reason) = indexer
        .backend_read_only_rejection(&a.from, &existing)
        .await
        .map_err(|e| JsonRpcError::internal(format!("move_page backend guard: {e}")))?
    {
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "backend_read_only",
                "location": "frontmatter.backend_ref",
                "message": reason,
            }],
        }));
    }
    if let Some((to_skill, _)) = escurel_index::backend::rows::split_instance_page_id(&a.to) {
        let binding = indexer
            .skill_backend(to_skill)
            .await
            .map_err(|e| JsonRpcError::internal(format!("move_page destination backend: {e}")))?;
        if binding.rows.is_none()
            && !escurel_index::backend::Capabilities::for_kind(binding.kind).writable
        {
            return Ok(json!({
                "ok": false,
                "issues": [{
                    "severity": "error",
                    "code": "backend_read_only",
                    "location": "to",
                    "message": format!(
                        "skill `{to_skill}` is a read-only `{}` backend; instances cannot be moved into it",
                        binding.kind.as_str()
                    ),
                }],
            }));
        }
    }
    if let Some(reason) = indexer
        .layer_read_only_rejection(&a.from, &existing)
        .await
        .map_err(|e| JsonRpcError::internal(format!("move_page layer guard: {e}")))?
    {
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "layer_read_only",
                "location": "frontmatter",
                "message": reason,
            }],
        }));
    }
    // A move removes `from` and creates `to`, so each id gets the write
    // decision a write of these bytes there would: the destination is judged
    // as a create under the skill its path names, for every caller — not only
    // an agent's scope or the admin-only system paths (#823 hardening).
    for (page_id, location) in [(&a.from, "frontmatter"), (&a.to, "to")] {
        if caller.agent_write_denied(page_id) {
            return Ok(json!({
                "ok": false,
                "issues": [{
                    "severity": "error",
                    "code": "agent_scope_denied",
                    "location": location,
                    "message": format!(
                        "move denied: agent `{}` is not scoped to write `{page_id}`",
                        caller.agent.map_or("", |a| a.id.as_str())
                    ),
                }],
            }));
        }
        let write_acl = write_acl.for_page(page_id, &existing);
        if write_acl == crate::server::WriteAclMode::Off
            || indexer
                .may_write_page(&caller, page_id, &existing)
                .await
                .map_err(|e| JsonRpcError::internal(format!("move_page acl: {e}")))?
        {
            continue;
        }
        if write_acl == crate::server::WriteAclMode::Log {
            tracing::warn!(
                subject = %caller.subject,
                page_id = %page_id,
                "write-ACL would deny this move (log mode) — allowing"
            );
            continue;
        }
        if let Some(issue) =
            skill_page_issue(indexer, &caller, page_id, &existing, location).await?
        {
            return Ok(json!({ "ok": false, "issues": [issue] }));
        }
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "forbidden",
                "location": location,
                "message": format!(
                    "move denied: caller `{}` may not write `{page_id}`",
                    caller.subject
                ),
            }],
        }));
    }

    // The skill-authority gate, for the same two writes: removing `from` drops its keys (its stored
    // `acl.update` decides), and `to` is a create carrying them (an admin's, unless `to` is a stored
    // skill whose `acl.update` grants the caller).
    skill_authority_refusal(indexer, &caller, write_acl, &a.from, None).await?;
    skill_authority_refusal(indexer, &caller, write_acl, &a.to, Some(&existing)).await?;
    if let Some(refused) = removal_refusal(indexer, &a.from, "move").await? {
        return Ok(refused);
    }
    if let Some(refused) =
        relation_in_use_refusal(indexer, &a.from, "move", &std::collections::HashMap::new()).await?
    {
        return Ok(refused);
    }

    match indexer.move_page(&a.from, &a.to).await {
        Ok(true) => {
            // Publish the destination (new content) and the source (now
            // vacated — removes any stale copy a prior publish left in
            // the lake under the old id) before this is durable.
            publish_durably(state, indexer, &a.to).await?;
            publish_durably(state, indexer, &a.from).await?;
            state.metrics.inc_write(indexer.tenant(), "human");
            Ok(json!({ "ok": true, "issues": [], "from": a.from, "to": a.to }))
        }
        Ok(false) => Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "not_found",
                "location": "from",
                "message": format!("no page `{}` to move", a.from),
            }],
        })),
        Err(IndexerError::PageExists { page_id }) => Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "conflict",
                "location": "to",
                "message": format!("a live page already exists at `{page_id}`"),
            }],
        })),
        Err(IndexerError::MetaSkillProtected { reason }) => Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "meta_skill_protected",
                "location": "frontmatter",
                "message": reason,
            }],
        })),
        Err(IndexerError::SkillDefinedElsewhere { reason }) => Ok(skill_defined_elsewhere(reason)),
        Err(e) => Err(write_error("move_page", &e)),
    }
}

/// #300 `delete_page`: soft-delete (archive) a markdown page/instance. Mirrors
/// `update_page`'s gates — backend/layer read-only, write-ACL, meta-skill — but
/// evaluates them against the STORED page, since a delete carries no new draft.
/// The page is retracted from discovery (index rows + link edges dropped) while
/// its canonical markdown is retained, re-stamped `archived: true`, for audit.
pub(super) async fn tool_delete_page(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: DeletePageArgs = parse_args(args, "delete_page")?;
    if a.branch.is_none()
        && let Some(refused) =
            refuse_machine_removal(indexer, &caller, &a.page_id, None, "delete").await?
    {
        return Ok(refused);
    }

    // ── A branch delete is a TOMBSTONE, not a retraction (#512 §3). ──
    //
    // The base page is untouched. The branch's overlay for that slug is
    // written (from the base content, if the branch had not touched the slug
    // yet) and marked deleted, so the slug reads as ABSENT on the branch —
    // and the delete lands for real when the branch merges.
    //
    // The overlay row is marked rather than removed on purpose: a tombstone
    // IS the branch's statement about the slug, and deleting the row would
    // make the branch fall back to the base twin instead of hiding it.
    if let Some(branch) = a.branch.clone() {
        match crate::mcp::tools_branches::require_open_branch(indexer, &caller, &branch).await? {
            Ok(_) => {}
            Err(refusal) => return Ok(refusal),
        }
        let overlay = crate::mcp::tools_branches::overlay_page_id(&a.page_id, &branch);
        // Sample the base page atomically under `update_page_gate` (releasing the gate BEFORE
        // `tool_update_page_ungated` below, which acquires the same gate). If the branch already
        // holds this member (e.g. an untracked legacy tombstone/overlay), do NOT fabricate a fresh
        // fork point from the moved base; if `base_sha256` was supplied on the first delete, verify
        // it against the base page and refuse on mismatch.
        let (sampled_fork, base_for_materialise) = {
            let _cas_gate = state.update_page_gate.lock().await;
            let sampled =
                crate::mcp::tools_branches::sample_fork_point(state, indexer, &branch, &a.page_id)
                    .await?;
            let (skill, slug) = sampled
                .head_markdown
                .as_deref()
                .and_then(|md| escurel_md::parse(md).ok())
                .map(|d| {
                    let sk = d
                        .frontmatter
                        .fields
                        .get("skill")
                        .and_then(escurel_md::YamlValue::as_str)
                        .map(str::to_owned);
                    let sl = d
                        .frontmatter
                        .fields
                        .get("id")
                        .and_then(escurel_md::YamlValue::as_str)
                        .map(str::to_owned);
                    (sk, sl)
                })
                .unwrap_or((None, None));
            let already_in_branch = crate::mcp::tools_branches::branch_already_holds_member(
                indexer,
                &branch,
                &overlay,
                skill.as_deref(),
                slug.as_deref(),
            )
            .await?;
            if !already_in_branch
                && let Some(want) = a.base_sha256.as_deref()
                && want != sampled.base_sha256
            {
                return Ok(json!({
                    "ok": false,
                    "issues": [{
                        "severity": "error",
                        "code": "conflict",
                        "location": "base_sha256",
                        "message": "base_sha256 is stale — the base page changed since you read \
                                    it; re-read before tombstoning on the branch",
                    }],
                    "head_sha256": sampled.base_sha256,
                    "head_content": sampled.head_markdown,
                }));
            }
            let base_md = sampled.head_markdown.clone();
            let to_record = (!already_in_branch).then_some(sampled);
            (to_record, base_md)
        };
        if indexer
            .read_page_markdown(&overlay)
            .await
            .map_err(|e| JsonRpcError::internal(format!("delete_page branch read: {e}")))?
            .is_none()
        {
            // Materialise the overlay from the base so the tombstone has a
            // row to mark — and so it WINS the per-slug override, which is
            // what makes the base twin invisible.
            let Some(base) = base_for_materialise else {
                return Ok(json!({
                    "ok": false,
                    "issues": [{
                        "severity": "error",
                        "code": "not_found",
                        "location": "page_id",
                        "message": format!("no page `{}` to tombstone", a.page_id),
                    }],
                }));
            };
            let stamped = crate::mcp::tools_branches::stamp_scenario(&base, &branch);
            let mut mat_args = json!({ "page_id": overlay, "content": stamped });
            // Carry the verified base hash into the nested materialisation write so any base
            // change between releasing `update_page_gate` above and creating the overlay is
            // refused with `conflict` instead of recording a newer baseline.
            if let Some(sampled) = sampled_fork.as_ref() {
                mat_args["base_sha256"] = json!(sampled.base_sha256);
            }
            let wrote =
                tool_update_page_branch_overlay(state, indexer, caller, write_acl, mat_args)
                    .await?;
            if wrote.get("ok").and_then(Value::as_bool) == Some(false) {
                return Ok(wrote);
            }
        }
        indexer
            .tombstone_page(&overlay)
            .await
            .map_err(|e| JsonRpcError::internal(format!("delete_page tombstone: {e}")))?;
        if let Some(sampled) = sampled_fork.as_ref() {
            crate::mcp::tools_branches::persist_fork_point(indexer, sampled).await?;
        }
        return Ok(json!({
            "ok": true,
            "page_id": overlay,
            "branch": branch,
            "tombstoned": true,
        }));
    }

    // Fetch the stored markdown; a missing page is a typed `not_found`, not a
    // 500. Idempotent: a second delete (page already retracted) also
    // reports `not_found`.
    let Some(existing) = indexer
        .read_page_markdown(&a.page_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("delete_page read: {e}")))?
    else {
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "not_found",
                "location": "page_id",
                "message": format!("no page `{}` to delete", a.page_id),
            }],
        }));
    };

    // Read-only-backend guard: a sql_view/document instance is managed by its
    // backend, not the markdown write surface — deleting the overlay here
    // would desync it. Evaluated against the stored content.
    let allow_admin_invalid_cleanup = caller.is_admin
        && indexer
            .has_invalid_backend_ref(&a.page_id, &existing)
            .await
            .map_err(|e| JsonRpcError::internal(format!("delete_page backend check: {e}")))?;
    if !allow_admin_invalid_cleanup
        && let Some(reason) = indexer
            .backend_delete_rejection(&a.page_id, &existing)
            .await
            .map_err(|e| JsonRpcError::internal(format!("delete_page backend guard: {e}")))?
    {
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "backend_read_only",
                "location": "frontmatter.backend_ref",
                "message": reason,
            }],
        }));
    }

    // Base-layer guard: a page imported from a subscribed pack is read-only at
    // this node — it cannot be deleted here (unsubscribe the pack instead).
    if let Some(reason) = indexer
        .layer_read_only_rejection(&a.page_id, &existing)
        .await
        .map_err(|e| JsonRpcError::internal(format!("delete_page layer guard: {e}")))?
    {
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "layer_read_only",
                "location": "frontmatter.layer",
                "message": reason,
            }],
        }));
    }

    // Write ACL: a delete is an overwrite of the existing page, so the caller
    // must own it (or be admin). Passing the stored content as the write
    // content yields the own-the-existing-page (Verb::Update) decision.
    let write_acl = write_acl.for_page(&a.page_id, &existing);
    if write_acl != crate::server::WriteAclMode::Off {
        let allowed = indexer
            .may_write_page(&caller, &a.page_id, &existing)
            .await
            .map_err(|e| JsonRpcError::internal(format!("delete_page acl: {e}")))?;
        if !allowed {
            if write_acl == crate::server::WriteAclMode::Log {
                tracing::warn!(
                    subject = %caller.subject,
                    page_id = %a.page_id,
                    "write-ACL would deny this delete (log mode) — allowing"
                );
            } else {
                if let Some(issue) =
                    skill_page_issue(indexer, &caller, &a.page_id, &existing, "page_id").await?
                {
                    return Ok(json!({ "ok": false, "issues": [issue] }));
                }
                return Ok(json!({
                    "ok": false,
                    "issues": [{
                        "severity": "error",
                        "code": "forbidden",
                        "location": "frontmatter",
                        "message": format!(
                            "delete denied: caller `{}` does not own instance `{}`",
                            caller.subject, a.page_id
                        ),
                    }],
                }));
            }
        }
    }

    // Optimistic concurrency (#300, symmetric with update_page): a stale
    // `base_version` means the page changed since the caller read it — refuse
    // rather than retract a page they have not seen. Held under the same CAS
    // gate so the check-then-delete cannot interleave with an update_page.
    let _cas_gate = state.update_page_gate.lock().await;
    // Deleting a skill page removes its authority keys, its ACL among them; judged on the head
    // read under the gate.
    skill_authority_refusal(indexer, &caller, write_acl, &a.page_id, None).await?;
    // Content-hash CAS (symmetric with `update_page`): checked under the same
    // gate so a concurrent update between pre-flight and delete is rejected.
    if let Some(want) = a.base_sha256.as_deref() {
        let current = indexer
            .read_page_markdown(&a.page_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("delete_page hash guard: {e}")))?;
        let head_sha256 = current
            .as_deref()
            .map(escurel_index::drafts::content_hash)
            .unwrap_or_default();
        if want != head_sha256 {
            return Ok(json!({
                "ok": false,
                "issues": [{
                    "severity": "error",
                    "code": "conflict",
                    "location": "base_sha256",
                    "message": "base_sha256 is stale — the page changed since you read it; \
                                re-read before deleting",
                }],
                "head_sha256": head_sha256,
                "head_content": current,
            }));
        }
    }
    if a.branch.is_none()
        && let Some(refused) = review_refusal_at_commit(indexer, &caller, &a.page_id, None).await?
    {
        return Ok(refused);
    }
    if a.base_version.is_some() && state.crdt_backend.is_none() {
        // Symmetric with update_page: a guard this gateway cannot honour is
        // refused, never silently dropped. See `versioning_unavailable`.
        return Ok(versioning_unavailable("base_version"));
    }
    absorb_lane_drift(state, indexer, "delete_page", &a.page_id, None).await?;
    if let (Some(backend), Some(base)) = (state.crdt_backend.as_ref(), a.base_version.as_deref()) {
        let head_hlc = u64::try_from(backend.max_hlc(&a.page_id).await.unwrap_or(0)).unwrap_or(0);
        let head = Version::from_op_count(head_hlc);
        if base != head.as_str() {
            return Ok(json!({
                "ok": false,
                "issues": [{
                    "severity": "error",
                    "code": "conflict",
                    "location": "base_version",
                    "message": format!(
                        "base_version {base} is stale (head is {}); re-read before deleting",
                        head.as_str()
                    ),
                }],
            }));
        }
    }

    if let Some(refused) = removal_refusal(indexer, &a.page_id, "archive").await? {
        return Ok(refused);
    }
    if let Some(refused) = relation_in_use_refusal(
        indexer,
        &a.page_id,
        "archive",
        &std::collections::HashMap::new(),
    )
    .await?
    {
        return Ok(refused);
    }

    match crate::mirror_write::delete_page(state, indexer, &a.page_id).await {
        Ok(true) => {
            // The index rows are gone locally; publish that removal to
            // the lake before this retraction is durable.
            publish_durably(state, indexer, &a.page_id).await?;
            state.metrics.inc_write(indexer.tenant(), "human");
            Ok(json!({ "ok": true, "issues": [], "page_id": a.page_id }))
        }
        // The page vanished between the read above and here (racing delete).
        Ok(false) => Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "not_found",
                "location": "page_id",
                "message": format!("no page `{}` to delete", a.page_id),
            }],
        })),
        Err(IndexerError::MetaSkillProtected { reason }) => Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "meta_skill_protected",
                "location": "frontmatter",
                "message": reason,
            }],
        })),
        Err(e) => Err(write_error("delete_page", &e)),
    }
}

/// #246 CRDT three-way auto-merge for a stale `base_version`. Returns the
/// validated merged markdown to persist, or `None` when the write should fall
/// back to a plain conflict.
///
/// `None` (→ conflict) is returned when:
/// * `base_version` isn't a `"v<n>"` we can locate, or
/// * no snapshot was stored at that hlc (the base history is gone — e.g. it was
///   a bare session op-count, not an `update_page` snapshot), or
/// * the current head content can't be hydrated, or
/// * the Loro merge itself errors, or
/// * the merged page no longer parses, or its frontmatter matches *neither*
///   side (an interleaved / corrupted frontmatter — never persisted).
///
/// Body interleaving from overlapping same-region edits is *accepted* — that is
/// the CRDT merge semantics; the frontmatter guard only protects page identity.
pub(super) async fn try_auto_merge(
    backend: &std::sync::Arc<dyn CrdtBackend>,
    page_id: &str,
    base_version: &str,
    incoming: &str,
) -> Option<String> {
    // Map base_version "vN" -> the snapshot at hlc N that the client branched
    // from. Every update_page write snapshots at its version's hlc, so this
    // reconstructs the exact base for the three-way merge.
    let base_hlc = i64::try_from(Version::parse_op_count(base_version)?).ok()?;
    let base_snapshot = backend
        .snapshot_at(page_id, base_hlc)
        .await
        .ok()
        .flatten()?;
    let head_content = hydrate_content(backend, page_id).await.ok().flatten()?;

    let merged = three_way_merge(&base_snapshot, &head_content, incoming).ok()?;

    // Safety net: the merged page must still parse, and its frontmatter must
    // be one the two sides actually agree on.
    //
    // The cheap cases first: a body-only merge leaves the frontmatter equal to
    // both sides, and a ONE-sided frontmatter change survives via the CRDT and
    // equals that side.
    let merged_fm = escurel_md::parse(&merged).ok()?.frontmatter.fields;
    let incoming_fm = escurel_md::parse(incoming).ok()?.frontmatter.fields;
    let head_fm = escurel_md::parse(&head_content).ok()?.frontmatter.fields;
    if merged_fm == incoming_fm || merged_fm == head_fm {
        return Some(merged);
    }

    // Then the case those equalities cannot express, and the one #509 §2 is
    // about: both sides changed frontmatter, on DIFFERENT keys. The union then
    // matches neither side — by construction, because it carries both changes
    // — and the old rule read that as a conflict. It is the opposite: it is
    // the merge working.
    //
    // So compare against the BASE, key by key. Disjoint change sets merge; any
    // key both sides moved to different values is a genuine disagreement a
    // human has to settle, which is what `conflict` is for.
    let base_markdown = escurel_crdt::body_from_snapshot(&base_snapshot).ok()?;
    let base_fm = escurel_md::parse(&base_markdown).ok()?.frontmatter.fields;
    let changed = |side: &escurel_md::YamlMapping| -> Vec<String> {
        let mut keys: Vec<String> = Vec::new();
        for (k, v) in side {
            let Some(k) = k.as_str() else { continue };
            if base_fm.get(k) != Some(v) {
                keys.push(k.to_owned());
            }
        }
        // A key the side REMOVED moved too.
        for (k, _) in &base_fm {
            let Some(k) = k.as_str() else { continue };
            if side.get(k).is_none() {
                keys.push(k.to_owned());
            }
        }
        keys
    };
    let head_changed = changed(&head_fm);
    let incoming_changed = changed(&incoming_fm);
    if head_changed.iter().any(|k| incoming_changed.contains(k)) {
        return None;
    }

    // Disjoint. The union must be exactly base + both sides' changes — if the
    // CRDT produced anything else (an interleave inside a value, say), it is
    // not a merge either side would recognise and must not persist.
    let mut expected = base_fm.clone();
    for key in &head_changed {
        match head_fm.get(key.as_str()) {
            Some(v) => {
                expected.insert(escurel_md::YamlValue::from(key.as_str()), v.clone());
            }
            None => {
                expected.remove(escurel_md::YamlValue::from(key.as_str()));
            }
        }
    }
    for key in &incoming_changed {
        match incoming_fm.get(key.as_str()) {
            Some(v) => {
                expected.insert(escurel_md::YamlValue::from(key.as_str()), v.clone());
            }
            None => {
                expected.remove(escurel_md::YamlValue::from(key.as_str()));
            }
        }
    }
    // Key ORDER is not agreement: compare as maps, not as sequences.
    let as_map = |m: &escurel_md::YamlMapping| {
        m.iter()
            .filter_map(|(k, v)| k.as_str().map(|k| (k.to_owned(), v.clone())))
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    if as_map(&merged_fm) == as_map(&expected) {
        Some(merged)
    } else {
        None
    }
}

/// #246 eager per-edit improvement. When `ESCUREL_EMIT_EDIT_EVENTS` is enabled
/// and the write carries NO runner/workflow provenance (a genuine out-of-band
/// edit), capture a `page-edited` inbox event for the touched page so the
/// runner re-lints/re-verifies it. A provenance-carrying (runner-orchestrated)
/// write is suppressed — the cascade already handles it — so the improvement
/// loop's own writes can't storm. Best-effort: a failure is logged, not fatal.
pub(super) async fn maybe_emit_page_edited(
    enabled: bool,
    indexer: &Indexer,
    events_tx: &tokio::sync::broadcast::Sender<std::sync::Arc<EventInfo>>,
    page_id: &str,
    provenance: Option<&Value>,
) {
    let runner_write =
        provenance.is_some_and(|p| p.get("workflow").is_some() || p.get("runner").is_some());
    if !enabled || runner_write {
        return;
    }
    match indexer
        .capture_event(escurel_index::events::NewEvent {
            event_id: None,
            at: None,
            source: "page-edited".to_owned(),
            mime: "text/plain".to_owned(),
            label_skill: "page-edited".to_owned(),
            instance_page_id: Some(page_id.to_owned()),
            title: format!("edited {page_id}"),
            body: format!("Page {page_id} was edited out of band; re-verify."),
            provenance: Some(json!({ "edit": { "page": page_id } })),
            ..Default::default()
        })
        .await
    {
        Ok(stored) => {
            let _ = events_tx.send(std::sync::Arc::new(stored));
        }
        Err(e) => {
            tracing::warn!(page_id, error = %e, "page-edited event capture failed");
        }
    }
}

// --- chat tools (M-Chat, issue #63) -----------------------------

#[derive(Deserialize)]
pub(super) struct AppendMessageArgs {
    chat_group_id: String,
    role: String,
    content: String,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    ts: Option<String>,
    #[serde(default)]
    metadata: Option<Value>,
    #[serde(default)]
    msg_id: Option<String>,
    #[serde(default = "default_embed")]
    embed: bool,
    #[serde(default)]
    page_revision_sha256: Option<String>,
}

pub(super) fn default_embed() -> bool {
    true
}

pub(super) async fn tool_append_message(
    indexer: &Indexer,
    caller: AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    chat_tx: &tokio::sync::broadcast::Sender<std::sync::Arc<ChatMessage>>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: AppendMessageArgs = parse_args(args, "append_message")?;
    let page_chat = escurel_index::is_page_chat(&a.chat_group_id);
    if a.page_revision_sha256.is_some() && !page_chat {
        return Err(JsonRpcError::invalid_params(
            "append_message: `page_revision_sha256` applies to page-bound chat groups \
             (`page-chat:v1:...`) only"
                .to_owned(),
        ));
    }
    // A run token in a page chat: it may post its `assistant` reply into the
    // one group its root event names, and nothing else (the owner / admin
    // rule does not apply to borrowed authority).
    let run_reply = page_chat && caller.run_id.is_some();

    // Chat-surface ACL: only the chat group's owner (or admin) may append.
    if write_acl != crate::server::WriteAclMode::Off {
        let allowed = if run_reply {
            a.role == "assistant"
                && indexer
                    .may_reply_in_page_chat(&caller, &a.chat_group_id)
                    .await
                    .map_err(|e| JsonRpcError::internal(format!("append_message acl: {e}")))?
        } else {
            indexer
                .may_access_chat(&caller, &a.chat_group_id)
                .await
                .map_err(|e| JsonRpcError::internal(format!("append_message acl: {e}")))?
        };
        if !allowed {
            if write_acl == crate::server::WriteAclMode::Log {
                tracing::warn!(
                    subject = %caller.subject, chat_group_id = %a.chat_group_id,
                    "chat-ACL would deny this append (log mode) — allowing"
                );
            } else if run_reply {
                return Err(JsonRpcError::forbidden(format!(
                    "append denied: run `{}` may only post an `assistant` reply into the page \
                     chat its root event names",
                    caller.run_id.unwrap_or_default()
                )));
            } else {
                return Err(JsonRpcError::forbidden(format!(
                    "append denied: caller `{}` does not own chat `{}`",
                    caller.subject, a.chat_group_id
                )));
            }
        }
    }

    // A page chat's author is the verified caller, never a client claim; a
    // run's message also carries its lineage.
    let (author, metadata) = if page_chat {
        (
            Some(caller.subject),
            page_chat_metadata(a.metadata, &caller),
        )
    } else {
        (a.author.as_deref(), a.metadata)
    };
    let input = AppendChatMessage {
        chat_group_id: &a.chat_group_id,
        role: &a.role,
        content: &a.content,
        author,
        ts: a.ts.as_deref(),
        metadata,
        msg_id: a.msg_id.as_deref(),
        embed: a.embed,
    };
    let appended = match (
        a.page_revision_sha256.as_deref(),
        escurel_index::page_chat_page_id(&a.chat_group_id),
    ) {
        (Some(revision), Some(page_id)) => {
            indexer
                .append_chat_message_with_revision_tracked(input, page_id, revision)
                .await
        }
        (Some(_), None) => {
            return Err(JsonRpcError::invalid_params(format!(
                "append_message: `{}` is not a well-formed page chat group",
                a.chat_group_id
            )));
        }
        (None, _) => indexer.append_chat_message_tracked(input).await,
    };
    let (stored, inserted) = appended.map_err(|e| match e {
        IndexerError::RevisionChanged { page_id } => {
            revision_changed_error("append_message", &page_id)
        }
        e => JsonRpcError::internal(format!("append_message: {e}")),
    })?;
    let out = json!({
        "msg_id": stored.msg_id,
        "ts": stored.ts,
    });
    if inserted {
        let _ = chat_tx.send(std::sync::Arc::new(stored));
    }
    Ok(out)
}

/// The metadata stored with a page-chat message: the caller's own object,
/// with the server-owned lineage keys (`run_id`, `event_id`, `actor`)
/// replaced by what the verified token says — removed for a caller that is
/// not a run, so a person cannot assert one.
fn page_chat_metadata(metadata: Option<Value>, caller: &AclCaller<'_>) -> Option<Value> {
    let mut obj = match metadata {
        Some(Value::Object(m)) => m,
        None | Some(Value::Null) => serde_json::Map::new(),
        Some(other) => {
            let mut m = serde_json::Map::new();
            m.insert("metadata".to_owned(), other);
            m
        }
    };
    for key in ["run_id", "event_id", "actor"] {
        obj.remove(key);
    }
    if let Some(run_id) = caller.run_id {
        obj.insert("run_id".to_owned(), json!(run_id));
        if let Some(root) = caller.root_event_id {
            obj.insert("event_id".to_owned(), json!(root));
        }
    }
    if let Some(actor) = caller.actor {
        obj.insert("actor".to_owned(), json!(actor));
    }
    (!obj.is_empty()).then_some(Value::Object(obj))
}

#[derive(Deserialize)]
pub(super) struct ListMessagesArgs {
    chat_group_id: String,
    #[serde(default)]
    since: Option<String>,
    #[serde(default)]
    until: Option<String>,
    #[serde(default = "default_chat_limit")]
    limit: usize,
    #[serde(default)]
    cursor: Option<String>,
    #[serde(default)]
    direction: Option<String>,
}

pub(super) fn default_chat_limit() -> usize {
    100
}

pub(super) async fn tool_list_messages(
    indexer: &Indexer,
    caller: AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: ListMessagesArgs = parse_args(args, "list_messages")?;

    // Chat-surface ACL: only the chat group's owner (or admin) may read its
    // history. A denial returns an EMPTY page (non-leaking, like expand→null),
    // never another member's transcript.
    if write_acl != crate::server::WriteAclMode::Off {
        let allowed = indexer
            .may_access_chat(&caller, &a.chat_group_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("list_messages acl: {e}")))?;
        if !allowed {
            if write_acl == crate::server::WriteAclMode::Log {
                tracing::warn!(
                    subject = %caller.subject, chat_group_id = %a.chat_group_id,
                    "chat-ACL would deny this read (log mode) — allowing"
                );
            } else {
                return Ok(json!({ "messages": [] }));
            }
        }
    }
    // Default to descending — typical "give me the most recent N"
    // call site. Consumers paging the forward log pass "asc".
    let direction = match a
        .direction
        .as_deref()
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        None | Some("") | Some("desc") => OrderDir::Desc,
        Some("asc") => OrderDir::Asc,
        Some(other) => {
            return Err(JsonRpcError::invalid_params(format!(
                "list_messages: direction `{other}`; expected asc|desc",
            )));
        }
    };
    let page = indexer
        .list_chat_messages(ListChatMessages {
            chat_group_id: &a.chat_group_id,
            since: a.since.as_deref(),
            until: a.until.as_deref(),
            limit: a.limit,
            cursor: a.cursor.as_deref(),
            direction,
        })
        .await
        // A garbage cursor is the caller's mistake — same routing as the
        // event surfaces (`list_inbox`/`list_events`), which answer
        // invalid_params for an undecodable cursor, internal otherwise.
        .map_err(|e| cursor_aware_error("list_messages", e))?;
    let messages: Vec<Value> = page.messages.iter().map(chat_message_to_json).collect();
    let mut out = json!({ "messages": messages });
    if let Some(c) = page.next_cursor {
        out["next_cursor"] = json!(c);
    }
    Ok(out)
}

pub(crate) fn chat_message_to_json(m: &ChatMessage) -> Value {
    let mut out = json!({
        "chat_group_id": m.chat_group_id,
        "msg_id": m.msg_id,
        "ts": m.ts,
        "role": m.role,
        "content": m.content,
        "embedded": m.embedded,
    });
    if let Some(author) = &m.author {
        out["author"] = json!(author);
    }
    if let Some(meta) = &m.metadata {
        out["metadata"] = meta.clone();
    }
    out
}

// --- events / inbox tools (M7 — Event-sourcing surface) --------

/// The runner's health label and how many rows of it a tenant keeps.
const RUNNER_STATUS_LABEL: &str = "escurel:runner-status";
const RUNNER_STATUS_KEEP: usize = 50;

#[derive(Deserialize)]
pub(super) struct CaptureEventArgs {
    #[serde(default)]
    event_id: Option<String>,
    #[serde(default)]
    at: Option<String>,
    #[serde(default)]
    source: String,
    #[serde(default)]
    mime: String,
    /// Skill id that knows how to process this event type (the label→skill link).
    #[serde(default)]
    label_skill: String,
    /// Optional candidate instance (Gmail-label style); the event still
    /// lands in the inbox until `assign_event`.
    #[serde(default)]
    instance_page_id: Option<String>,
    #[serde(default)]
    title: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    provenance: Option<Value>,
    /// `user` (the default: work for a skill) or `system` (bookkeeping
    /// about a run — admin-only, skips the inbox when it names a page).
    #[serde(default)]
    kind: Option<String>,
}

/// A run's lineage as its delegating runner recorded it on `run:<run_id>:started`.
pub(super) struct RunStartedLineage {
    run_id: String,
    trigger_event_id: String,
    depth: u64,
    lineage_path: Vec<String>,
    instance_path: Vec<String>,
    target_page_id: Option<String>,
    trace_id: Option<String>,
}

/// The lineage of the run a per-run token works in, read from `run:<run_id>:started` when that event was
/// captured by the token's delegating runner (`act.sub`); `None` otherwise (no run, a run no runner started,
/// or a start someone else filed). A capture inside such a run takes the run's depth, path and instance path,
/// so an agent cannot reset the cascade's depth cap or cycle check by what it writes (#882).
pub(super) async fn run_started_lineage(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
) -> Result<Option<RunStartedLineage>, JsonRpcError> {
    let (Some(run_id), Some(actor)) = (
        caller.run_id.filter(|r| !r.is_empty()),
        caller.actor.filter(|a| !a.is_empty()),
    ) else {
        return Ok(None);
    };
    let Some(started) = indexer
        .get_event(&format!("run:{run_id}:started"))
        .await
        .map_err(|e| JsonRpcError::internal(format!("capture_event: the run's start: {e}")))?
    else {
        return Ok(None);
    };
    if escurel_index::captured_by(&started.provenance) != Some(actor) {
        return Ok(None);
    }
    let runner = &started.provenance["runner"];
    let strings = |v: &Value| -> Vec<String> {
        v.as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|s| s.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    };
    Ok(Some(RunStartedLineage {
        run_id: run_id.to_owned(),
        trigger_event_id: runner["event_id"].as_str().unwrap_or_default().to_owned(),
        depth: runner["depth"].as_u64().unwrap_or(0),
        lineage_path: strings(&runner["lineage_path"]),
        instance_path: strings(&runner["instance_path"]),
        target_page_id: runner["target_page_id"]
            .as_str()
            .filter(|t| !t.is_empty())
            .map(str::to_owned),
        trace_id: runner["trace_id"].as_str().map(str::to_owned),
    }))
}

/// Give a capture made with a per-run token its run's lineage (#882), on every capture path (`capture_event`,
/// `start_operation`, `/ingest`). The root is always the token's. When the delegating runner filed the run's
/// `run-started` ([`run_started_lineage`]), `provenance.runner` is rebuilt from it whatever the agent sent (no
/// block, a forged one, a non-object): `depth` = the run's + 1, `lineage_path` = the run's + this event (an id is
/// minted now when the caller gave none), `instance_path` = the run's + the instance the run works on (its
/// `target_page_id`, as a runner hop adds what it wrote; never the capture's own target, which admission would
/// read as a cycle),
/// `parent_run_id`, `parent_event_id`, `trace_id`. Other keys of the agent's block are kept. Without such a
/// `run-started`, the block still always carries the token's root and a numeric depth, so the runner parses it and
/// the per-root budget holds. Returns the root, or `None` for a caller outside a run.
pub(super) async fn stamp_run_lineage(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    event_id: &mut Option<String>,
    provenance: &mut Option<Value>,
) -> Result<Option<String>, JsonRpcError> {
    let Some(root) = caller.root_event_id.filter(|r| !r.is_empty()) else {
        return Ok(None);
    };
    let started = run_started_lineage(indexer, caller).await?;
    let p = provenance.get_or_insert_with(|| json!({}));
    if !p.is_object() {
        *p = json!({ "provenance": p.take() });
    }
    let Some(map) = p.as_object_mut() else {
        return Ok(Some(root.to_owned()));
    };
    let mut block = match map.remove("runner") {
        Some(Value::Object(b)) => b,
        _ => serde_json::Map::new(),
    };
    let Some(run) = started else {
        // No run the runner recorded: the root is the token's, in a block the runner always parses (so the
        // per-root budget holds); depth and paths are not the gateway's to know (the agent's, else a root hop).
        let depth = block.get("depth").and_then(Value::as_u64).unwrap_or(0);
        block.insert("root_event_id".to_owned(), json!(root));
        block.insert("depth".to_owned(), json!(depth));
        map.insert("runner".to_owned(), Value::Object(block));
        return Ok(Some(root.to_owned()));
    };
    let id = event_id
        .get_or_insert_with(|| ulid::Ulid::new().to_string())
        .clone();
    let mut path = run.lineage_path.clone();
    path.push(id);
    let mut instances = run.instance_path.clone();
    if let Some(page) = run.target_page_id.as_deref()
        && instances.last().map(String::as_str) != Some(page)
    {
        instances.push(page.to_owned());
    }
    block.insert("root_event_id".to_owned(), json!(root));
    block.insert("depth".to_owned(), json!(run.depth + 1));
    block.insert("lineage_path".to_owned(), json!(path));
    block.insert("instance_path".to_owned(), json!(instances));
    block.insert("parent_run_id".to_owned(), json!(run.run_id));
    block.insert("parent_event_id".to_owned(), json!(run.trigger_event_id));
    match &run.trace_id {
        Some(t) => block.insert("trace_id".to_owned(), json!(t)),
        None => block.remove("trace_id"),
    };
    map.insert("runner".to_owned(), Value::Object(block));
    Ok(Some(root.to_owned()))
}

/// Resolve and verify the plan run's lineage for a human plan approval
/// (`provenance.manual.approved_plan_run_id`). Returns `Ok(Some(plan_root))`
/// when `run:<plan_run_id>:started` exists, belongs to a plan run, and the
/// caller may read its root event — stamping gateway-owned keys on both
/// `provenance.manual` and `provenance.runner`. Returns `Ok(None)` otherwise
/// (fail closed: caller-supplied verification keys are already stripped).
async fn resolve_approved_plan_lineage(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    event_acl: crate::server::EventAclMode,
    plan_run_id: &str,
    provenance: &mut Option<Value>,
) -> Result<Option<String>, JsonRpcError> {
    let Some(started) = indexer
        .get_event(&format!("run:{plan_run_id}:started"))
        .await
        .map_err(|e| JsonRpcError::internal(format!("capture_event plan lineage: {e}")))?
    else {
        return Ok(None);
    };
    let finished = indexer
        .get_event(&format!("run:{plan_run_id}:finished"))
        .await
        .map_err(|e| JsonRpcError::internal(format!("capture_event plan finished: {e}")))?;
    let started_runner = &started.provenance["runner"];
    let is_plan_started = started_runner["manual"]["mode"].as_str() == Some("plan");
    let is_plan_finished = finished.as_ref().is_some_and(|f| {
        serde_json::from_str::<Value>(&f.body)
            .ok()
            .and_then(|v| v.get("status").and_then(Value::as_str).map(str::to_owned))
            .as_deref()
            == Some("planned")
    });
    if !is_plan_started && !is_plan_finished {
        return Ok(None);
    }
    let Some(plan_root) = started
        .root_event_id
        .as_deref()
        .filter(|s| !s.is_empty())
        .or_else(|| {
            started_runner["root_event_id"]
                .as_str()
                .filter(|s| !s.is_empty())
        })
        .map(str::to_owned)
    else {
        return Ok(None);
    };
    let Some(root_ev) = indexer
        .get_event(&plan_root)
        .await
        .map_err(|e| JsonRpcError::internal(format!("capture_event plan root: {e}")))?
    else {
        return Ok(None);
    };
    let private = indexer
        .requires_private_event_acl(&root_ev)
        .await
        .map_err(|e| JsonRpcError::internal(format!("capture_event plan root acl: {e}")))?;
    let readable = if event_acl == crate::server::EventAclMode::Off && !private {
        true
    } else {
        indexer
            .may_read_event(caller, &root_ev)
            .await
            .map_err(|e| JsonRpcError::internal(format!("capture_event plan root read: {e}")))?
    };
    if !readable {
        return Ok(None);
    }
    let parent_event_id = started_runner["event_id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let trace_id = started_runner["trace_id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    if let Some(p) = provenance.as_mut().and_then(Value::as_object_mut) {
        if let Some(m) = p.get_mut("manual").and_then(Value::as_object_mut) {
            m.insert("approved_plan_root_event_id".to_owned(), json!(plan_root));
            if let Some(pe) = &parent_event_id {
                m.insert("approved_plan_parent_event_id".to_owned(), json!(pe));
            }
            m.insert("approved_plan_lineage_verified".to_owned(), json!(true));
        }
        let mut runner = match p.remove("runner") {
            Some(Value::Object(b)) => b,
            _ => serde_json::Map::new(),
        };
        runner.insert("root_event_id".to_owned(), json!(plan_root));
        runner.insert("parent_run_id".to_owned(), json!(plan_run_id));
        if let Some(pe) = parent_event_id {
            runner.insert("parent_event_id".to_owned(), json!(pe));
        }
        runner.insert("depth".to_owned(), json!(0));
        runner.insert("instance_path".to_owned(), json!([]));
        runner.remove("run_id");
        if let Some(t) = trace_id {
            runner.insert("trace_id".to_owned(), json!(t));
        }
        p.insert("runner".to_owned(), Value::Object(runner));
    }
    Ok(Some(plan_root))
}

/// The lineage columns, promoted from provenance at capture: the runner's
/// `runner` block (cascade hops, run events) first, then the gateway's
/// `review` block (draft transitions). Server-side only — the wire has no
/// `root_event_id` / `run_id` argument, so filing an event under a lineage
/// means writing the provenance block the runner's own trust guard
/// (`captured_by` / `captured_via`) already scrutinises.
pub(super) fn lineage_from_provenance(
    provenance: Option<&Value>,
) -> (Option<String>, Option<String>) {
    let pick = |key: &str| -> Option<String> {
        let p = provenance?;
        ["runner", "review"].iter().find_map(|block| {
            p.get(block)?
                .get(key)?
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        })
    };
    (pick("root_event_id"), pick("run_id"))
}

/// The principal to persist for a write by `subject` (escurel#357 / CR-6):
/// `pages.last_written_by`, `crdt_ops.principal`.
///
/// The value is the verified token subject and nothing else — no tool
/// argument, frontmatter key or `provenance` block is an input here, which
/// is what makes the stamp unforgeable. Same discipline as
/// [`stamp_captured_by`], one layer down.
///
/// An empty subject becomes `None`. That only arises on a gateway with no
/// verifier wired (the WS dev path), where there is no principal to record
/// and `""` would read as an attributed write by a zero-length name. The
/// HTTP path never produces it: `mcp.rs` substitutes `"anonymous"`, which is
/// itself an honest answer — an open gateway really was written to by
/// someone unidentified, and recording that is more useful than NULL.
pub(crate) fn stamped_principal(subject: &str) -> Option<&str> {
    (!subject.is_empty()).then_some(subject)
}

/// Stamp the verified caller subject into an event's `provenance` as the
/// server-owned `captured_by` claim, replacing anything the client sent
/// under that key (a forged stamp would be an ACL bypass).
///
/// Done in EVERY [`crate::server::EventAclMode`], including `Off`: the
/// stamp is data, not a decision, and without it flipping the mode on
/// later would find a history of events with no recorded owner.
///
/// A non-object `provenance` (a bare string/number a caller supplied) is
/// promoted to `{"provenance": <old>, "captured_by": …}` rather than
/// dropped, so no caller data is lost to the stamp.
///
/// `actor` is the token's `act.sub` (#510): when the caller is a per-run
/// agent acting for a runner, the chain is stamped alongside as
/// `captured_via`. A caller-supplied `captured_via` is REMOVED when there is
/// no delegation — otherwise anyone could assert they were driven by the
/// runner, which is precisely the lineage the runner's own trust guard reads.
pub(super) fn stamp_captured_by(
    provenance: Option<Value>,
    subject: &str,
    actor: Option<&str>,
) -> Option<Value> {
    let mut obj = match provenance {
        Some(Value::Object(m)) => Value::Object(m),
        None | Some(Value::Null) => json!({}),
        Some(other) => json!({ "provenance": other }),
    };
    obj[escurel_index::CAPTURED_BY_FIELD] = json!(subject);
    // The bridge-turn stamps (#830) are the gateway's alone: whatever a caller wrote there goes.
    if let Some(map) = obj.as_object_mut() {
        map.remove(crate::bridge_gate::ASKED_BY_FIELD);
        map.remove(crate::bridge_gate::CAPTURED_GROUPS_FIELD);
        map.remove(super::tools_drafts::RUN_REQUESTER_FIELD);
    }
    match actor {
        Some(a) => obj[escurel_index::CAPTURED_VIA_FIELD] = json!(a),
        None => {
            if let Some(map) = obj.as_object_mut() {
                map.remove(escurel_index::CAPTURED_VIA_FIELD);
            }
        }
    }
    Some(obj)
}

/// Refuse filing onto `page_id` for an agent whose write scope (#823) does not
/// reach it. Filing an event into a record — at capture or by assignment —
/// adds to that record, so it is bounded like a write, whether or not the
/// event ACL is on: `assign_event` checks the target only for an unassigned
/// event, which is narrower than an agent's scope must be.
fn agent_target_refusal(
    caller: &AclCaller<'_>,
    tool: &str,
    page_id: &str,
) -> Result<(), JsonRpcError> {
    if page_id.is_empty() || !caller.agent_write_denied(page_id) {
        return Ok(());
    }
    let agent = caller.agent.map_or("", |a| a.id.as_str());
    Err(JsonRpcError::forbidden(format!(
        "{tool}: agent `{agent}` is not scoped to write `{page_id}` (its `scopes.write`)"
    ))
    .with_code("agent_scope_denied", false))
}

// The dispatch context it reads is spread over the gateway's state; bundling it for one handler
// would hide which parts a capture depends on.
#[allow(clippy::too_many_arguments)]
pub(super) async fn tool_capture_event(
    indexer: &Indexer,
    caller: AclCaller<'_>,
    bridge: Option<crate::bridge_gate::BridgeTurn<'_>>,
    event_acl: crate::server::EventAclMode,
    write_acl: crate::server::WriteAclMode,
    webhook: Option<&crate::webhook::Webhook>,
    events_tx: &tokio::sync::broadcast::Sender<std::sync::Arc<EventInfo>>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let mut a: CaptureEventArgs = parse_args(args, "capture_event")?;
    if a.event_id
        .as_deref()
        .is_some_and(|id| id.starts_with("skill-evaluation:"))
        && a.label_skill != "escurel:skill-evaluation"
    {
        return Err(JsonRpcError::invalid_params(
            "The evaluation event-id namespace is reserved.".to_owned(),
        ));
    }

    agent_target_refusal(
        &caller,
        "capture_event",
        a.instance_page_id.as_deref().unwrap_or(""),
    )?;
    if a.label_skill == "escurel:skill-evaluation" {
        let receipt = super::skill_improvement::bind_receipt(
            indexer,
            &caller,
            a.provenance.as_ref(),
            &a.body,
        )
        .await?;
        a.event_id = Some(receipt.event_id);
        a.kind = Some("system".to_owned());
        a.instance_page_id = None;
        a.at = None;
        a.source = "escurel-runner".to_owned();
        a.body = receipt.body;
        a.provenance = Some(json!({"skill_improvement":receipt.binding,
            "runner":{"root_event_id":receipt.root}}));
    }
    if a.label_skill == super::skill_improvement::REQUEST_LABEL {
        let bound = super::skill_improvement::bind_request(
            indexer,
            &caller,
            a.instance_page_id.as_deref(),
            a.provenance.as_ref(),
        )
        .await?;
        if let Some(existing) = bound.existing {
            return Ok(event_to_json(&existing));
        }
        a.event_id = Some(bound.event_id);
        a.kind = Some("user".to_owned());
        a.at = None;
        // Do not carry caller-supplied runner/workflow/manual authority.
        a.provenance = Some(json!({"requires": {
            "labels": ["escurel:skill-improvement-v1", format!("ledger:{}", bound.binding["runner_ledger_id"].as_str().unwrap_or(""))],
            "harness": bound.binding["configuration"]["harness"]
        }, "skill_improvement": bound.binding}));
    }
    // An event with no `label_skill` is unroutable: the runner selects its
    // system prompt by that label, and `{}` used to mint junk the inbox
    // could never dispatch (API review F4). Refuse at the door.
    if a.label_skill.trim().is_empty() {
        return Err(JsonRpcError::invalid_params(
            "capture_event: `label_skill` is required (the label→skill routing key)".to_owned(),
        ));
    }
    // `provenance.requires` routes the event to a runner that can take it
    // (#818). A malformed one would be satisfied by nobody and sit in the
    // inbox unexplained: refuse it here, where the author still hears why.
    if let Some(raw) = a.provenance.as_ref().and_then(|p| p.get("requires"))
        && !raw.is_null()
        && let Err(msg) = escurel_types::runtime::Requires::parse(raw)
    {
        return Err(
            JsonRpcError::invalid_params(format!("capture_event: provenance.{msg}"))
                .with_code("requires_invalid", false),
        );
    }
    // Reserved namespace (async-ops crew Phase-2 F1): the `escurel:` label prefix
    // is server/runner-owned. An operation's status events live under
    // `escurel:run-status`, and `get_operation` trusts them — so a non-admin
    // caller must not be able to author one (a forged terminal status would move
    // `get_operation`'s answer, and becomes an actuator once Phase 3 delivers on
    // terminal status). Enforced unconditionally, independent of the event ACL
    // mode (which defaults Off): the runner records status with its own admin
    // identity, so only a non-admin caller is refused.
    // The first carve-out (workbench backend P2-2): `escurel:run-control` is
    // how a human asks the runner to cancel/retry/pause/resume/requeue.
    // Authorised per action against the run's target page (see
    // `tools_control`), then stored as bookkeeping on that page with the
    // requester stamped — the caller's own kind/target/control block are
    // replaced, never merged.
    let control = if a.label_skill == super::tools_control::RUN_CONTROL_LABEL {
        let c = super::tools_control::authorise_run_control(indexer, &caller, write_acl, &a.body)
            .await?;
        a.kind = Some("system".to_owned());
        a.instance_page_id = c.instance_page_id.clone();
        // The runner tails this label by `(at, event_id)`: a request
        // backdated by its caller would sort before the tail's cursor and
        // never be acted on. Control requests are timestamped here.
        a.at = Some(escurel_index::now_rfc3339_micros());
        let mut prov = match a.provenance.take() {
            Some(Value::Object(m)) => Value::Object(m),
            _ => json!({}),
        };
        prov["control"] = c.control.clone();
        a.provenance = Some(prov);
        Some(c)
    } else {
        None
    };
    // The second carve-out (VS Code workbench PR-9): `escurel:thread-closed`
    // is how a human dismisses a thread (or reopens it). Authorised by the
    // root's own readability, then stored as bookkeeping on the root's page
    // with the requester stamped — the caller's own kind/target/thread
    // block are replaced, never merged. Re-asking for the state the thread
    // already has answers the stored row with `already: true` and files
    // nothing, so closing a closed thread is a no-op, not an error.
    let thread_close = if a.label_skill == super::tools_control::THREAD_CLOSED_LABEL {
        let t = super::tools_control::authorise_thread_close(indexer, &caller, &a.body).await?;
        if t.current.as_ref().is_some_and(|c| {
            c.provenance.get("thread").and_then(|th| th.get("action")) == t.thread.get("action")
        }) {
            let mut event = event_to_json(t.current.as_ref().expect("checked above"));
            event["already"] = json!(true);
            return Ok(event);
        }
        a.kind = Some("system".to_owned());
        a.instance_page_id = t.instance_page_id.clone();
        // Same tail-cursor reason as a control request above: a close
        // backdated by its caller could sort before a subscriber's cursor.
        a.at = Some(escurel_index::now_rfc3339_micros());
        // Only the server's own `thread` block survives: whatever else the
        // caller sent in `provenance` (a runner lineage, a review or control
        // block, another requester) is dropped, because downstream readers
        // interpret those keys and a human's close request must not forge them.
        a.provenance = Some(json!({ "thread": t.thread.clone() }));
        Some(t)
    } else {
        None
    };
    // The third carve-out (VS Code workbench PR-3): `escurel:review-comment`
    // is how a reviewer says something about a draft. Authorised by the
    // draft's own visibility, then filed as bookkeeping on the draft's target
    // page — a comment is not inbox work, and the reserved prefix is what
    // keeps the runner from ever dispatching it. The caller's own
    // kind/target/review block are replaced, never merged.
    let comment = if a.label_skill == super::tools_control::REVIEW_COMMENT_LABEL {
        let c =
            super::tools_control::authorise_review_comment(indexer, &caller, a.provenance.as_ref())
                .await?;
        a.kind = Some("system".to_owned());
        a.instance_page_id = c.instance_page_id.clone();
        let mut prov = match a.provenance.take() {
            Some(Value::Object(m)) => Value::Object(m),
            _ => json!({}),
        };
        prov["review"] = c.review.clone();
        a.provenance = Some(prov);
        Some(c)
    } else {
        None
    };
    // Ids in the gateway's and the runner's own namespaces (`write-back:*`, `runner-status:*`, `run:*`,
    // `sched:*`, `lint-*`) are addressed by id and trusted by what reads them: a caller must not be
    // able to file one. The same refusal guards `/ingest`.
    if let Some(reason) = a
        .event_id
        .as_deref()
        .and_then(|id| reserved_event_id_refusal(id, &caller))
    {
        return Err(JsonRpcError::invalid_params(format!(
            "capture_event: {reason}"
        )));
    }
    // Bookkeeping rights belong to the runner's and the gateway's own admin identity, NOT to a token
    // bound to a run: the runner mints its harnesses ADMIN run tokens, so `is_admin` alone let an
    // agent run file `escurel:run-status`, a system `run-finished`, or a `provenance.workflow` step.
    let bookkeeper = caller.may_keep_books();
    if a.label_skill.starts_with("escurel:")
        && !bookkeeper
        && control.is_none()
        && comment.is_none()
        && thread_close.is_none()
    {
        return Err(JsonRpcError::invalid_params(
            "capture_event: the `escurel:` label namespace is reserved".to_owned(),
        ));
    }
    // `kind: system` is bookkeeping ABOUT a run — the runner's lifecycle
    // events, the gateway's review transitions. It skips the inbox and is
    // read back as a run's own record, so a non-admin caller must not
    // author one: a forged `run-finished` would be a forged run. Same gate
    // as the `escurel:` label namespace, for the same reason. An unknown
    // kind is a caller mistake, never silently a user event.
    let kind = match a.kind.as_deref() {
        None | Some("") => escurel_index::EventKind::User,
        Some(k) => escurel_index::EventKind::parse(k).ok_or_else(|| {
            JsonRpcError::invalid_params(format!(
                "capture_event: `kind` must be `user` or `system`, got `{k}`"
            ))
        })?,
    };
    if kind == escurel_index::EventKind::System
        && !bookkeeper
        && control.is_none()
        && comment.is_none()
        && thread_close.is_none()
    {
        return Err(JsonRpcError::invalid_params(
            "capture_event: `kind: system` events are written by the runner and the \
             gateway; a caller files `user` events"
                .to_owned(),
        ));
    }
    // Provenance sanitisation (async-ops 2c-ii): `provenance.workflow` is the
    // block that ROUTES an event into the runner's reducer and grants a step
    // its workflow autonomy/tools — so a non-admin CALLER must not forge one and
    // inject a workflow step. The legitimate producers set it another way: the
    // `start_operation` facade constructs it server-side (via the indexer, not
    // this tool), and the runner emits steps under its own admin identity.
    // Deliberately NARROW (owner decision 2026-09-10): only `workflow` is
    // rejected — a caller's `provenance.runner` lineage block still survives, as
    // the capture contract (and `event_acl::caller_supplied_captured_by_is_overwritten`)
    // has always allowed.
    if !bookkeeper
        && a.provenance
            .as_ref()
            .and_then(Value::as_object)
            .is_some_and(|p| p.contains_key("workflow"))
    {
        return Err(JsonRpcError::invalid_params(
            "capture_event: `provenance.workflow` is server-owned \
             (use start_operation to begin a workflow)"
                .to_owned(),
        ));
    }
    // A manual start (workbench backend P2-5): `provenance.manual
    // {harness?, mode?, approved_plan_run_id?}` asks the runner to run this
    // event a particular way. `requested_by` is the token's subject —
    // written here, never trusted from the caller — and `mode` is `run`
    // (default) or `plan`; anything else is a caller mistake.
    if let Some(manual) = a
        .provenance
        .as_mut()
        .and_then(|p| p.get_mut("manual"))
        .filter(|m| !m.is_null())
    {
        let Some(obj) = manual.as_object_mut() else {
            return Err(JsonRpcError::invalid_params(
                "capture_event: `provenance.manual` is an object `{harness?, mode?}`".to_owned(),
            ));
        };
        let mode = match obj.get("mode").and_then(Value::as_str) {
            None | Some("") | Some("run") => "run",
            Some("plan") => "plan",
            Some(other) => {
                return Err(JsonRpcError::invalid_params(format!(
                    "capture_event: `provenance.manual.mode` is `run` or `plan`, got `{other}`"
                )));
            }
        };
        if let Some(h) = obj.get("harness")
            && !h.is_string()
        {
            return Err(JsonRpcError::invalid_params(
                "capture_event: `provenance.manual.harness` is a harness name".to_owned(),
            ));
        }
        let validated_model = match obj.get("model").filter(|v| !v.is_null()) {
            None => None,
            Some(v) => match v
                .as_str()
                .map(str::trim)
                .filter(|s| escurel_types::runtime::is_valid_model_id(s))
            {
                Some(valid) => Some(valid.to_owned()),
                None => {
                    return Err(JsonRpcError::invalid_params(
                        "capture_event: `provenance.manual.model` must be 1..=128 characters \
                         of [A-Za-z0-9._:/@-]"
                            .to_owned(),
                    )
                    .with_code("manual_model_invalid", false));
                }
            },
        };
        let validated_thinking = match obj.get("thinking").filter(|v| !v.is_null()) {
            None => None,
            Some(v) => match v
                .as_str()
                .and_then(escurel_types::runtime::ThinkingLevel::parse)
            {
                Some(level) => Some(level),
                None => {
                    return Err(JsonRpcError::invalid_params(
                        "capture_event: `provenance.manual.thinking` must be `low`, `medium`, \
                         `high`, or `max`"
                            .to_owned(),
                    )
                    .with_code("manual_thinking_invalid", false));
                }
            },
        };
        if let Some(m) = validated_model {
            obj.insert("model".to_owned(), json!(m));
        }
        if let Some(t) = validated_thinking {
            obj.insert("thinking".to_owned(), json!(t.as_str()));
        }
        obj.remove("approved_plan_root_event_id");
        obj.remove("approved_plan_parent_event_id");
        obj.remove("approved_plan_lineage_verified");
        obj.insert("mode".to_owned(), json!(mode));
        obj.insert("requested_by".to_owned(), json!(caller.subject));
    }
    // An Evolve run spends a budget against an owner-authored problem page.
    // Bind the click to the stored bytes at capture time. The expected hash
    // comes from Workbench's displayed page; the stored hash is gateway-owned.
    let evolve_target_skill = escurel_types::evolve_labels::target_skill(&a.label_skill);
    let existing_evolve_event = if evolve_target_skill.is_some() {
        if let Some(event_id) = a.event_id.as_deref() {
            indexer.get_event(event_id).await.map_err(|e| {
                JsonRpcError::internal(format!("capture_event evolve_run retry: {e}"))
            })?
        } else {
            None
        }
    } else {
        None
    };
    if escurel_types::evolve_labels::is_gated_label(&a.label_skill)
        && let Some(existing) = existing_evolve_event.as_ref()
    {
        let requested_manual = a.provenance.as_ref().and_then(|p| p.get("manual"));
        let stored_manual = &existing.provenance["manual"];
        if existing.kind != escurel_index::EventKind::User
            || existing.label_skill != a.label_skill
            || existing.instance_page_id.as_deref() != a.instance_page_id.as_deref()
            || existing.provenance["captured_by"] != caller.subject
            || requested_manual.and_then(|m| m.get("mode")) != stored_manual.get("mode")
            || requested_manual.and_then(|m| m.get("harness")) != stored_manual.get("harness")
            || requested_manual.and_then(|m| m.get("approved_plan_run_id"))
                != stored_manual.get("approved_plan_run_id")
            || requested_manual.and_then(|m| m.get("expected_page_sha256"))
                != stored_manual.get("expected_page_sha256")
            || requested_manual.and_then(|m| m.get("expected_winner_program_id"))
                != stored_manual.get("expected_winner_program_id")
            || requested_manual.and_then(|m| m.get("expected_validation_report_sha256"))
                != stored_manual.get("expected_validation_report_sha256")
            || requested_manual.and_then(|m| m.get("confirm")) != stored_manual.get("confirm")
            || requested_manual.and_then(|m| m.get("review_note"))
                != stored_manual.get("review_note")
            || requested_manual.and_then(|m| m.get("expected_test_sha256"))
                != stored_manual.get("expected_test_sha256")
            || requested_manual.and_then(|m| m.get("rule_sha256s"))
                != stored_manual.get("rule_sha256s")
        {
            return Err(JsonRpcError::invalid_params(
                "capture_event: Evolve event ID belongs to another request".to_owned(),
            ));
        }
    }
    let mut verified_revision = None;
    if let Some(expected_skill) = evolve_target_skill.filter(|_| existing_evolve_event.is_none()) {
        let target = a
            .instance_page_id
            .as_deref()
            .filter(|id| !id.is_empty())
            .ok_or_else(|| {
                JsonRpcError::invalid_params(
                    "capture_event: evolve_run needs a target problem page".to_owned(),
                )
            })?;
        let expanded = indexer
            .expand(target, None, None)
            .await
            .map_err(|e| JsonRpcError::internal(format!("capture_event evolve_run type: {e}")))?
            .ok_or_else(|| {
                JsonRpcError::invalid_params(
                    "capture_event: target problem page unavailable".to_owned(),
                )
            })?;
        if expanded.page.page_kind != PageKind::Instance || expanded.page.skill != expected_skill {
            return Err(JsonRpcError::invalid_params(format!(
                "capture_event: {} target must be an {expected_skill} instance",
                a.label_skill
            )));
        }
        let allowed = if escurel_types::evolve_labels::is_control_label(&a.label_skill) {
            expanded.frontmatter["owner_subject"] == caller.subject
                && indexer
                    .may_read_instance(&caller, &expanded.page.skill, &expanded.frontmatter)
                    .await
                    .map_err(|e| {
                        JsonRpcError::internal(format!(
                            "capture_event evolve validation read acl: {e}"
                        ))
                    })?
        } else {
            indexer
                .may_assign_event_target(&caller, target)
                .await
                .map_err(|e| JsonRpcError::internal(format!("capture_event evolve run acl: {e}")))?
        };
        if !allowed {
            return Err(JsonRpcError::invalid_params(
                "capture_event: target page unavailable to requester".to_owned(),
            ));
        }
        let content = indexer
            .read_page_markdown(target)
            .await
            .map_err(|e| JsonRpcError::internal(format!("capture_event evolve_run page: {e}")))?
            .ok_or_else(|| {
                JsonRpcError::invalid_params(
                    "capture_event: target problem page unavailable".to_owned(),
                )
            })?;
        use sha2::{Digest, Sha256};
        let current_hash = format!("{:x}", Sha256::digest(content.as_bytes()));
        let manual = a
            .provenance
            .as_mut()
            .and_then(|p| p.get_mut("manual"))
            .and_then(Value::as_object_mut)
            .ok_or_else(|| {
                JsonRpcError::invalid_params(
                    "capture_event: evolve_run needs provenance.manual".to_owned(),
                )
            })?;
        if manual.get("expected_page_sha256").and_then(Value::as_str) != Some(current_hash.as_str())
        {
            return Err(JsonRpcError::invalid_params(
                "capture_event: problem page changed since review".to_owned(),
            ));
        }
        if matches!(
            a.label_skill.as_str(),
            "evolve_preflight" | "evolve_prepare_source"
        ) && manual.get("mode").and_then(Value::as_str) != Some("run")
        {
            return Err(JsonRpcError::invalid_params(
                "capture_event: Evolve preflight must run in the background".to_owned(),
            ));
        }
        if a.label_skill == "evolve_validate"
            && (manual.get("mode").and_then(Value::as_str) != Some("run")
                || !matches!(
                    expanded.frontmatter["status"].as_str(),
                    Some("completed" | "finished")
                )
                || expanded.frontmatter["next_validation_action"] != "evolve_validate_winner"
                || manual.get("expected_winner_program_id")
                    != expanded.frontmatter.get("best_program_id"))
        {
            return Err(JsonRpcError::invalid_params(
                "capture_event: evolve validation needs the current completed winner".to_owned(),
            ));
        }
        // The comparison page is both the request and, later, the result. Only a page that
        // is still waiting for its comparison can be clicked, so a finished (or forged
        // "completed") page is never recomputed.
        if a.label_skill == "evolve_compare"
            && (manual.get("mode").and_then(Value::as_str) != Some("run")
                || expanded.frontmatter["status"] != "requested"
                || expanded.frontmatter["next_comparison_action"] != "evolve_compare")
        {
            return Err(JsonRpcError::invalid_params(
                "capture_event: evolve comparison needs a page that is awaiting its comparison"
                    .to_owned(),
            ));
        }
        if a.label_skill == "evolve_publish_candidate"
            && (manual.get("mode").and_then(Value::as_str) != Some("run")
                || manual.get("confirm") != Some(&json!(true))
                || expanded.frontmatter["effective_passed"] != true
                || expanded.frontmatter["status"] != "passed"
                || expanded.frontmatter["next_candidate_action"] != "evolve_publish_candidate"
                || manual.get("expected_winner_program_id")
                    != expanded.frontmatter.get("winner_program_id")
                || manual.get("expected_validation_report_sha256")
                    != expanded.frontmatter.get("report_sha256"))
        {
            return Err(JsonRpcError::invalid_params(
                    "capture_event: candidate publication needs the current passed report and explicit confirmation"
                        .to_owned(),
                ));
        }
        if matches!(
            a.label_skill.as_str(),
            "evolve_rules_propose" | "evolve_rules_test" | "evolve_rules_approve"
        ) && manual.get("mode").and_then(Value::as_str) != Some("run")
        {
            return Err(JsonRpcError::invalid_params(
                "capture_event: rule discovery runs in the background".to_owned(),
            ));
        }
        // A candidate batch is tested exactly once; only one still waiting for it can be clicked.
        if a.label_skill == "evolve_rules_test"
            && (expanded.frontmatter["status"] != "proposed"
                || expanded.frontmatter["next_rule_action"] != "evolve_rules_test")
        {
            return Err(JsonRpcError::invalid_params(
                "capture_event: rule test needs a proposed batch that has not been tested"
                    .to_owned(),
            ));
        }
        // Approval is the human decision: it names the exact test the person reviewed and only
        // rules that test supported, and it needs an explicit boolean confirmation.
        if a.label_skill == "evolve_rules_approve" {
            let is_hash = |v: &Value| {
                v.as_str()
                    .is_some_and(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
            };
            let supported = expanded.frontmatter["supported_rule_sha256s"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let chosen = manual
                .get("rule_sha256s")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let distinct = chosen
                .iter()
                .collect::<std::collections::HashSet<_>>()
                .len();
            if manual.get("confirm") != Some(&json!(true))
                || expanded.frontmatter["status"] != "tested"
                || expanded.frontmatter["next_rule_action"] != "evolve_rules_approve"
                || !manual.get("expected_test_sha256").is_some_and(is_hash)
                || manual.get("expected_test_sha256") != expanded.frontmatter.get("test_sha256")
                || chosen.is_empty()
                || chosen.len() > 64
                || distinct != chosen.len()
                || !chosen.iter().all(|r| is_hash(r) && supported.contains(r))
            {
                return Err(JsonRpcError::invalid_params(
                    "capture_event: rule approval needs the current tested batch, its exact test, supported rules and explicit confirmation"
                        .to_owned(),
                ));
            }
        }
        manual.remove("target_page_sha256");
        manual.remove("target_page_sha256_gateway_verified");
        manual.insert("target_page_sha256".to_owned(), json!(current_hash));
        manual.insert(
            "target_page_sha256_gateway_verified".to_owned(),
            json!(true),
        );
        verified_revision = Some(current_hash);
    }
    // #390: `event_id` is the idempotency key, so "" would make EVERY
    // id-less capture the same event — first writer wins, each later one
    // silently discarded with a success receipt. An empty/whitespace key
    // is a caller bug; refuse it. An ABSENT key still mints a ULID.
    if a.event_id.as_deref().is_some_and(|id| id.trim().is_empty()) {
        return Err(JsonRpcError::invalid_params(
            "capture_event: `event_id` must be non-empty when supplied — it is              the idempotency key (omit it to mint a server id)"
                .to_owned(),
        ));
    }
    // An undated capture gets the gateway's clock (owner decision
    // 2026-09-23): a page's history and the inbox order by `at`, and a
    // null there sorted a row last for ever. A caller's own `at` is kept.
    if a.at.as_deref().is_none_or(|s| s.trim().is_empty()) {
        a.at = Some(escurel_index::now_rfc3339_micros());
    }
    let (root_event_id, run_id) = match (&control, &thread_close) {
        (Some(c), _) => (c.root_event_id.clone(), c.run_id.clone()),
        (_, Some(t)) => (Some(t.root_event_id.clone()), None),
        _ => match caller.root_event_id.filter(|r| !r.is_empty()) {
            // A per-run token captures inside its run: the lineage is the verified token's, never the
            // caller's `provenance.runner` block (which the runner trusts for the next hop, and which
            // separation of duties follows back to the person who asked for the run).
            Some(root) => {
                stamp_run_lineage(indexer, &caller, &mut a.event_id, &mut a.provenance).await?;
                (
                    Some(root.to_owned()),
                    caller
                        .run_id
                        .filter(|r| !r.is_empty())
                        .map(str::to_owned)
                        .or_else(|| lineage_from_provenance(a.provenance.as_ref()).1),
                )
            }
            None => {
                let approved_plan_id = a
                    .provenance
                    .as_ref()
                    .and_then(|p| p.get("manual"))
                    .and_then(|m| m.get("approved_plan_run_id"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned);
                if let Some(plan_run_id) = approved_plan_id {
                    let _ = resolve_approved_plan_lineage(
                        indexer,
                        &caller,
                        event_acl,
                        &plan_run_id,
                        &mut a.provenance,
                    )
                    .await?;
                }
                lineage_from_provenance(a.provenance.as_ref())
            }
        },
    };
    let mut provenance =
        stamp_captured_by(a.provenance, caller.subject, caller.actor).map(|mut p| {
            crate::bridge_gate::stamp_turn(&mut p, bridge, caller.token_groups);
            p
        });
    // A capture inside a run carries the run's requester forward (gateway-owned).
    if let Some(p) = provenance.as_mut() {
        super::tools_drafts::stamp_run_requester(indexer, &caller, "capture_event", p).await?;
    }
    let requested = NewEvent {
        event_id: a.event_id,
        at: a.at,
        source: a.source,
        mime: a.mime,
        label_skill: a.label_skill,
        instance_page_id: a.instance_page_id,
        title: a.title,
        body: a.body,
        provenance,
        kind,
        root_event_id,
        run_id,
    };
    // A re-capture of a known `event_id` is a REPLAY: the stored first-writer event comes back, and
    // the caller is told so (an agent retrying after a timeout must be able to tell "stored now" from
    // "was already stored").
    let replayed = match requested.event_id.as_deref() {
        Some(id) => indexer
            .get_event(id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("capture_event: {e}")))?
            .is_some(),
        None => false,
    };
    // A label no skill answers to is stored (the caller may be ahead of the corpus), but nothing will
    // process it: say so, with the way out, instead of minting a silent dead inbox event.
    let unknown_label = if requested.label_skill.starts_with("escurel:") {
        false
    } else {
        // By id, so a pack's skill counts; the path as well, for a page the index does not hold.
        indexer
            .skill(&requested.label_skill)
            .await
            .map_err(|e| JsonRpcError::internal(format!("capture_event: {e}")))?
            .is_none()
            && indexer
                .read_page_markdown(&format!("markdown/skills/{}.md", requested.label_skill))
                .await
                .map_err(|e| JsonRpcError::internal(format!("capture_event: {e}")))?
                .is_none()
    };
    let mut stored = match verified_revision.as_deref() {
        Some(sha256) => {
            indexer
                .capture_evolve_event(requested.clone(), sha256)
                .await
        }
        None => indexer.capture_event(requested.clone()).await,
    }
    .map_err(|e| JsonRpcError::internal(format!("capture_event: {e}")))?;
    if escurel_types::evolve_labels::is_control_label(&requested.label_skill)
        && stored.label_skill == requested.label_skill
    {
        // This is an Evolve control request, not a runnable skill. Keep it
        // in event history and lineage while removing it from the runner's
        // work inbox before webhook notification.
        let target = requested.instance_page_id.as_deref().ok_or_else(|| {
            JsonRpcError::internal("validation event has no target after capture".to_owned())
        })?;
        indexer
            .assign_event(&stored.event_id, target)
            .await
            .map_err(|e| {
                JsonRpcError::internal(format!("capture_event validation routing: {e}"))
            })?;
        stored = indexer
            .get_event(&stored.event_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("capture_event validation readback: {e}")))?
            .ok_or_else(|| {
                JsonRpcError::internal("validation event missing after routing".to_owned())
            })?;
    }
    // A runner's heartbeat is unbounded by construction; keep the tail that
    // answers "what is the runner's state now?" (workbench backend P2-4).
    if requested.label_skill == RUNNER_STATUS_LABEL
        && let Err(e) = indexer
            .prune_label_events(RUNNER_STATUS_LABEL, RUNNER_STATUS_KEEP)
            .await
    {
        tracing::warn!(error = %e, "capture_event: runner-status prune failed (rows kept)");
    }

    // `capture_event` is idempotent on `event_id` and returns the STORED
    // (first-writer) row — which quietly makes it a READ, and so a way
    // around every filter below if the id can be guessed. It can be:
    // `event_id` IS the caller's idempotency key, chosen client-side.
    //
    // A caller who may not see the stored row gets its OWN submission back
    // instead, wearing the stored id — indistinguishable from a first
    // capture, disclosing neither the other caller's content nor the fact
    // that the id was taken. The owner's retry is untouched: it can read
    // the stored row, so it still gets the authoritative first-writer event
    // that makes a retry converge instead of forking.
    let private = indexer
        .requires_private_event_acl(&stored)
        .await
        .map_err(|e| JsonRpcError::internal(format!("capture_event acl: {e}")))?;
    let visible = (event_acl == crate::server::EventAclMode::Off && !private)
        || indexer
            .may_read_event(&caller, &stored)
            .await
            .map_err(|e| JsonRpcError::internal(format!("capture_event acl: {e}")))?;
    if !visible && event_acl == crate::server::EventAclMode::Log {
        tracing::warn!(
            subject = %caller.subject, event_id = %stored.event_id,
            "event-ACL would hide this idempotent read-back (log mode) — showing"
        );
    }
    let shows_stored = visible || (event_acl == crate::server::EventAclMode::Log && !private);
    let mut event = if shows_stored {
        event_to_json(&stored)
    } else {
        event_to_json(&echoed_event(&stored, &requested))
    };
    // The flag is computed from the stored row, so it is only the caller's to see when the row is:
    // a hidden collision must read exactly like a first capture, or `replayed` tells a guesser the
    // id is taken.
    if replayed && shows_stored {
        event["replayed"] = json!(true);
    }
    if unknown_label {
        event["issues"] = json!([{
            "severity": "warning",
            "code": "unknown_label_skill",
            "location": "label_skill",
            "message": format!(
                "no skill `{}` exists in this tenant, so nothing will process this event",
                requested.label_skill
            ),
            "suggestion": "call `list_skills` for the valid ids; to start a skill action use \
                           `label_skill=<action.event>` from `list_skills.actions[]`",
        }]);
    }
    // Notify any external processor of the new inbox item (opt-in,
    // fire-and-forget; never fails the capture). The gateway is
    // single-tenant per indexer, so `indexer.tenant()` is the
    // authoritative tenant we stamp into the delivered payload (#147).
    //
    // Always the STORED event, never the echo above: the webhook is a
    // server-to-server announcement of what is in the store, and a
    // subscriber that received the echo would process a row that does not
    // exist. The echo exists to withhold data from a caller, not to lie to
    // the pipeline.
    announce_captured(webhook, events_tx, indexer, stored);
    Ok(event)
}

/// Announce a stored event to the outbound webhook (the runner) and to the
/// in-process WS subscribers (#333). Each subscriber's ACL filter runs at
/// delivery, not here. Every door that captures calls this.
pub(crate) fn announce_captured(
    webhook: Option<&crate::webhook::Webhook>,
    events_tx: &tokio::sync::broadcast::Sender<std::sync::Arc<EventInfo>>,
    indexer: &Indexer,
    stored: EventInfo,
) {
    if let Some(hook) = webhook {
        hook.notify(event_to_json(&stored), indexer.tenant());
    }
    let _ = events_tx.send(std::sync::Arc::new(stored));
}

#[derive(Deserialize)]
pub(super) struct StartOperationArgs {
    /// The `kind: workflow` plan skill id to run.
    wf_skill: String,
    /// The invocation body handed to the plan's first step (the question /
    /// task). Optional; defaults to empty.
    #[serde(default)]
    input: String,
    /// A caller-chosen idempotency key: two `start_operation`s with the same
    /// key (from the same caller) map to ONE operation — a retry re-attaches
    /// rather than starting a second run. Absent ⇒ a fresh operation each call.
    #[serde(default)]
    idempotency_key: Option<String>,
    /// An opaque channel reference stored on the operation for the terminal
    /// delivery (async-ops Phase 3); the facade never interprets it.
    #[serde(default)]
    conversation_ref: Option<Value>,
    /// The CHANNEL's tenant (the chat platform's, e.g. an Entra tenant id) —
    /// NOT escurel's, which is the indexer's own and a different namespace.
    ///
    /// Recorded here so the terminal delivery can carry a tenant that did
    /// NOT come out of `conversation_ref`. The delivery side's tenant check
    /// otherwise compares two values the caller supplied — the reference's
    /// tenant against the caller's own — which binds nothing
    /// (DataZooDE/triton#332). Fixing it when the operation STARTS is what
    /// makes it a second, independent side.
    #[serde(default)]
    channel_tenant: Option<String>,
}

/// Deterministic run-board slug for an idempotency key, scoped to
/// `(subject, wf_skill, key)` so two callers' keys never collide AND the same
/// key under a DIFFERENT plan is a distinct operation rather than silently
/// re-attaching to the old plan (crew Phase-2 F-4). A stable, page-safe id so a
/// retry of the same request resolves to the same op.
///
/// When a server `secret` is configured (crew Phase-2 F-4 hardening) the slug is
/// an **HMAC-SHA256** keyed by it, so a peer who knows the (public-ish) subject,
/// plan and key still cannot COMPUTE another caller's slug and squat their board
/// (a silent pending-forever DoS, or a redirected Phase-3 delivery). Without a
/// secret (dev) it degrades to an unkeyed SHA-256 — deterministic but
/// peer-computable; production sets the secret (from the tenant's GCP SM key).
fn operation_slug_for_key(
    subject: &str,
    wf_skill: &str,
    key: &str,
    secret: Option<&str>,
) -> String {
    use sha2::{Digest, Sha256};
    // A single message with 0x00 separators so `(a,"b","c")` and `("a","b",c)`
    // never collide.
    let mut msg = Vec::new();
    msg.extend_from_slice(subject.as_bytes());
    msg.push(0);
    msg.extend_from_slice(wf_skill.as_bytes());
    msg.push(0);
    msg.extend_from_slice(key.as_bytes());
    let digest: [u8; 32] = match secret {
        Some(secret) if !secret.is_empty() => {
            use hmac::{Hmac, Mac};
            let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes())
                .expect("HMAC accepts a key of any size");
            mac.update(&msg);
            mac.finalize().into_bytes().into()
        }
        _ => Sha256::digest(&msg).into(),
    };
    // Encode as lowercase Crockford base32, NOT hex. The slug becomes the
    // run-scoped prefix of every produced page id the workflow harness must
    // reproduce verbatim (`instances/<skill>/<slug>-<phase>-<hash>`); an LLM
    // reliably copies a short base32 token (this is the alphabet ULID uses, and
    // the no-key ULID path already works live) but garbles a long hex string
    // (observed live 2026-09-11: `op-f90ba…` came back as `…fe789e…`, `…fe789g…`
    // — `g` is not even hex — so the write missed its board and the step failed).
    // 80 bits (10 bytes → 16 base32 chars) keeps the HMAC squat-resistance (a
    // peer still cannot compute another caller's slug without the secret) while
    // being copy-safe. Deterministic: same inputs ⇒ same slug (idempotent retry).
    const CROCKFORD: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";
    let mut slug = String::from("op-");
    let mut bits: u32 = 0;
    let mut nbits: u32 = 0;
    for &b in &digest[..10] {
        bits = (bits << 8) | u32::from(b);
        nbits += 8;
        while nbits >= 5 {
            nbits -= 5;
            slug.push(CROCKFORD[((bits >> nbits) & 0x1f) as usize] as char);
        }
    }
    // 80 bits is an exact multiple of 5 → no leftover bits, no padding.
    slug
}

/// `start_operation` — begin an async workflow operation (async-ops Phase 2b).
///
/// The **server-owned** entry point for an async run. The server constructs the
/// operation's identity and its `provenance.workflow` block itself, so a caller
/// can neither forge a workflow invocation nor aim a run at another operation —
/// which is what lets `capture_event` reject a caller-supplied
/// `provenance.workflow` (Phase 2c). It:
///
/// 1. derives the operation id (deterministic from `idempotency_key` for
///    exactly-once, else a fresh ULID);
/// 2. on a key collision returns the existing operation (a retry re-attaches,
///    no second run) — gated by the same read ACL as `get_operation`;
/// 3. creates the owner-scoped run board (`status: pending`, `requested_by` +
///    `requester_groups` for the eventual per-run caller token), stamping the
///    verified subject as the page principal (unforgeable);
/// 4. captures the invocation event with server-built `provenance.workflow`.
///
/// Returns `{operation_id, status:"pending"}` fast; the runner drives the plan
/// from the inbox and `get_operation` polls the status.
pub(super) async fn tool_start_operation(
    indexer: &Indexer,
    caller: AclCaller<'_>,
    webhook: Option<&crate::webhook::Webhook>,
    events_tx: &tokio::sync::broadcast::Sender<std::sync::Arc<EventInfo>>,
    slug_secret: Option<&str>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: StartOperationArgs = parse_args(args, "start_operation")?;
    // Validate + RESOLVE the plan (crew Phase-2 F-5): a `wf_skill` that is not a
    // real `kind: workflow` skill would create an orphan board + an invocation
    // that never drives (fail-slow, `pending` forever). Fail fast instead. The
    // charset check also makes `wf_skill` safe to interpolate into frontmatter
    // (F-1).
    // Rejected before it is interpolated into board frontmatter (crew Phase-2 F-1).
    if !escurel_types::is_safe_skill_id(&a.wf_skill) {
        return Err(JsonRpcError::invalid_params(
            "start_operation: `wf_skill` must be a skill id (letters, digits, _-.)".to_owned(),
        ));
    }
    // The page that defines the skill: the tenant's, else a pack's. A page elsewhere is no plan.
    let plan = match indexer
        .skill_page_ids(&a.wf_skill)
        .await
        .map_err(|e| JsonRpcError::internal(format!("start_operation: {e}")))?
        .into_iter()
        .find(|p| escurel_types::defines_skill(p))
    {
        Some(page_id) => indexer
            .expand(&page_id, None, None)
            .await
            .map_err(|e| JsonRpcError::internal(format!("start_operation: {e}")))?,
        None => None,
    };
    let is_workflow = plan.as_ref().is_some_and(|p| {
        p.frontmatter
            .get("backend")
            .and_then(|b| b.get("kind"))
            .and_then(Value::as_str)
            == Some("workflow")
    });
    // Read-ACL the plan (crew Phase-2 F2): until the per-run caller token (2c),
    // an accepted plan runs under the RUNNER's admin identity, so an agent
    // naming a group-private plan it cannot even list — a skill-editing `eval`
    // plan, a plan that reads another group's data — would get it executed as
    // admin. Plan SELECTION is the confused-deputy boundary and does not wait
    // for 2c. Denial and absence return the identical error (no existence oracle).
    let may_read_plan = if caller.is_admin {
        true
    } else {
        // The entry of that same page: the catalogue ranks pages as the lookup above does.
        let entry = indexer
            .skill(&a.wf_skill)
            .await
            .map_err(|e| JsonRpcError::internal(format!("start_operation: {e}")))?;
        !indexer
            .filter_readable_skills(&caller, entry.into_iter().collect())
            .await
            .map_err(|e| JsonRpcError::internal(format!("start_operation acl: {e}")))?
            .is_empty()
    };
    if !is_workflow || !may_read_plan {
        return Err(JsonRpcError::invalid_params(format!(
            "start_operation: `{}` is not a `kind: workflow` plan skill (a plan lies under \
             `markdown/skills/` or in a pack)",
            a.wf_skill
        )));
    }
    // Bound `conversation_ref` + `input` (crew Phase-2 F5): one start_operation
    // (one Writes quota unit) must not persist a multi-MB / deeply nested blob
    // that every later parse + re-index of the board pays for.
    const MAX_CONVERSATION_REF_BYTES: usize = 4 * 1024;
    const MAX_INPUT_BYTES: usize = 64 * 1024;
    if let Some(cref) = &a.conversation_ref {
        let encoded = serde_json::to_string(cref).unwrap_or_default();
        if encoded.len() > MAX_CONVERSATION_REF_BYTES || json_depth(cref) > 8 {
            return Err(JsonRpcError::invalid_params(
                "start_operation: `conversation_ref` too large or too deeply nested".to_owned(),
            ));
        }
    }
    if a.input.len() > MAX_INPUT_BYTES {
        return Err(JsonRpcError::invalid_params(
            "start_operation: `input` exceeds the size limit".to_owned(),
        ));
    }
    // Validate the idempotency key charset (crew Phase-2 F-1): it is
    // interpolated into board frontmatter, so a newline could forge keys.
    let idem_key = a
        .idempotency_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(key) = idem_key
        && !is_safe_idempotency_key(key)
    {
        return Err(JsonRpcError::invalid_params(
            "start_operation: `idempotency_key` must be 1-128 chars of [A-Za-z0-9_.:-]".to_owned(),
        ));
    }
    let slug = match idem_key {
        Some(key) => operation_slug_for_key(caller.subject, &a.wf_skill, key, slug_secret),
        None => ulid::Ulid::new().to_string().to_ascii_lowercase(),
    };
    let operation_id = format!("markdown/instances/workflow-run/{slug}.md");

    // Idempotency: an existing board means this operation already started. Only
    // its owner (or admin) may re-attach — a non-owner gets a collision error,
    // never a peek at another caller's run. The re-attach reports the DERIVED
    // status (F-3), not a hardcoded `pending` a post-completion retry would lie
    // with.
    if let Some(existing) = indexer
        .expand(&operation_id, None, None)
        .await
        .map_err(|e| JsonRpcError::internal(format!("start_operation: {e}")))?
    {
        let readable = indexer
            .may_read_instance(&caller, &existing.page.skill, &existing.frontmatter)
            .await
            .map_err(|e| JsonRpcError::internal(format!("start_operation acl: {e}")))?;
        if !readable {
            return Err(JsonRpcError::invalid_params(
                "start_operation: idempotency_key collides with another operation".to_owned(),
            ));
        }
        let status = super::tools_read::derive_operation_status(indexer, &operation_id).await?;
        return Ok(json!({
            "operation_id": operation_id,
            "status": status.as_str(),
            "idempotent": true,
        }));
    }

    // Create the owner-scoped run board. `requested_by`/`requester_groups` are
    // the identity the per-run caller token is later minted from (Phase 2c); the
    // verified subject is ALSO the page principal via `update_page_as`. The
    // operation's *status* is NOT stored here — it is derived from the
    // append-only status events (one source of truth, F-3); the board carries
    // only durable request facts. Every interpolated value is either a verified
    // identity or a validated/JSON-encoded scalar (F-1).
    let groups_json =
        serde_json::to_string(caller.token_groups).unwrap_or_else(|_| "[]".to_owned());
    let mut content = format!(
        "---\nkind: instance\nskill: workflow-run\nid: {slug}\nwf_skill: {}\n\
         requested_by: {}\nrequester_groups: {groups_json}\n",
        a.wf_skill,
        json_scalar(caller.subject),
    );
    if let Some(key) = idem_key {
        content.push_str(&format!("idempotency_key: {}\n", json_scalar(key)));
    }
    if let Some(cref) = &a.conversation_ref {
        // Compact JSON is newline-free and a valid YAML flow scalar/collection.
        let encoded = serde_json::to_string(cref).unwrap_or_else(|_| "null".to_owned());
        content.push_str(&format!("conversation_ref: {encoded}\n"));
    }
    if let Some(tenant) = &a.channel_tenant {
        content.push_str(&format!("channel_tenant: {}\n", json_scalar(tenant)));
    }
    // The operation input, stored on the board so the reducer can thread it into
    // each step's event body (fleet #801, option D): a `harness: delegate` step's
    // producer — and any LLM harness — reads the original ask (and, for delegate,
    // the fenced spec) from its step input, which is built from the step event.
    // Without this the input lives only on the invocation event and never reaches
    // a step. JSON-encoded (newline-free, YAML-safe).
    content.push_str(&format!("input: {}\n", json_scalar(&a.input)));
    content.push_str("---\n# operation\n\nAsync operation run board.\n");
    indexer
        .update_page_as(&operation_id, &content, Some(caller.subject))
        .await
        .map_err(|e| JsonRpcError::internal(format!("start_operation: create board: {e}")))?;

    // The invocation event, with SERVER-constructed provenance.workflow — the
    // caller never supplies it, so it cannot forge a workflow hop or its target.
    //
    // The id is a fresh SERVER ULID, deliberately NOT a deterministic function
    // of the (caller-computable) operation slug: a guessable invocation id would
    // let a caller pre-`capture_event` that id with forged content so this
    // server capture no-ops onto the caller's row (ON CONFLICT), hijacking the
    // invocation — including poisoning another caller's keyed operation before
    // they start it. Plan-level exactly-once does NOT depend on this id: the
    // board-existence idempotency check above collapses sequential retries, and
    // for a rare concurrent same-key race the reducer's content-addressed step
    // ids (§3.6) collapse the plan to one execution even if two invoke folds land.
    // A workflow a run starts stays in the run's cascade (#882) and is the run's requester's too.
    let mut invocation_id = None;
    let mut invocation = Some(json!({
        "workflow": { "run": operation_id, "wf_skill": a.wf_skill, "phase": "invoke" }
    }));
    let run_root = stamp_run_lineage(indexer, &caller, &mut invocation_id, &mut invocation).await?;
    let mut provenance = stamp_captured_by(invocation, caller.subject, caller.actor);
    if let Some(p) = provenance.as_mut() {
        super::tools_drafts::stamp_run_requester(indexer, &caller, "start_operation", p).await?;
    }
    let requested = NewEvent {
        event_id: invocation_id,
        at: None,
        source: "escurel:start_operation".to_owned(),
        mime: "text/plain".to_owned(),
        label_skill: a.wf_skill.clone(),
        instance_page_id: Some(operation_id.clone()),
        title: format!("operation: {}", a.wf_skill),
        body: a.input,
        provenance,
        root_event_id: run_root,
        ..Default::default()
    };
    let stored = indexer
        .capture_event(requested)
        .await
        .map_err(|e| JsonRpcError::internal(format!("start_operation: capture: {e}")))?;
    if let Some(hook) = webhook {
        hook.notify(event_to_json(&stored), indexer.tenant());
    }
    let _ = events_tx.send(std::sync::Arc::new(stored));

    Ok(json!({ "operation_id": operation_id, "status": "pending", "idempotent": false }))
}

/// An idempotency key is a short, bounded token safe to interpolate into
/// frontmatter (crew Phase-2 F-1): 1-128 chars of `[A-Za-z0-9_.:-]`.
fn is_safe_idempotency_key(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b':'))
}

/// Encode a string as a JSON scalar (double-quoted, escaped) — a newline-free,
/// injection-safe value valid in YAML frontmatter. Used for any value that is a
/// verified identity but still worth encoding rather than interpolating raw.
fn json_scalar(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_owned())
}

/// Maximum nesting depth of a JSON value (a scalar is depth 0). Used to bound
/// `conversation_ref` so a caller cannot persist a pathologically nested blob.
fn json_depth(v: &Value) -> usize {
    match v {
        Value::Array(items) => 1 + items.iter().map(json_depth).max().unwrap_or(0),
        Value::Object(map) => 1 + map.values().map(json_depth).max().unwrap_or(0),
        _ => 0,
    }
}

/// The response for an idempotent re-capture the caller may NOT read: its
/// own submission, wearing the stored `event_id` and `status`.
///
/// Everything else — title, body, provenance, source, the first writer's
/// timestamp — comes from what THIS caller sent, so the response carries no
/// bit of the stored row and reads exactly like a first capture. Only
/// `event_id` (which the caller supplied anyway) and `status` (always
/// `inbox` for a fresh capture) come from the store.
fn echoed_event(stored: &EventInfo, requested: &NewEvent) -> EventInfo {
    EventInfo {
        event_id: stored.event_id.clone(),
        at: requested.at.clone(),
        source: requested.source.clone(),
        mime: requested.mime.clone(),
        label_skill: requested.label_skill.clone(),
        instance_page_id: requested.instance_page_id.clone(),
        status: "inbox".to_owned(),
        title: requested.title.clone(),
        body: requested.body.clone(),
        provenance: requested.provenance.clone().unwrap_or(Value::Null),
        kind: requested.kind,
        // A first capture reads back SELF-ROOTED; the echo must too, or a
        // guessed id that answers `root_event_id: null` says the id is taken.
        root_event_id: requested
            .root_event_id
            .clone()
            .or_else(|| Some(stored.event_id.clone())),
        run_id: requested.run_id.clone(),
    }
}

/// Announce a confirmed `update_page` write to the outbound webhook.
///
/// ## Notification, not work
///
/// This does **not** capture an inbox item. The inbox is a work queue: the
/// runner drains it and dispatches each entry. Turning every write into an
/// inbox entry makes a write into work, and then
///
///   * a write announces itself,
///   * the runner dispatches the announcement,
///   * processing it writes again,
///
/// which is unbounded — a page-write carries no cascade lineage for #157's
/// depth and budget caps to bite on. Measured, not theorised: with writes
/// enqueued, one demo run produced 122 announcements for a single skill and
/// starved the real workflow behind a quota gate.
///
/// So a page write is delivered as a **notification only**. Consumers that
/// want to be woken by a write subscribe to the webhook; the work queue
/// keeps its meaning. This is also what makes workflow completion
/// observable at all: a runner-authored write is exactly the interesting
/// one, and any inbox-based scheme has to suppress it to avoid the loop.
///
/// Best-effort and fire-and-forget, like the capture webhook: a failure
/// never touches the write, which already succeeded.
pub(super) fn emit_page_event(
    indexer: &Indexer,
    webhook: Option<&crate::webhook::Webhook>,
    a: &UpdatePageArgs,
    new_version: &str,
) {
    let Some(hook) = webhook else { return };
    // Instance pages only: the skill lives in the path
    // (`markdown/instances/<skill>/<id>.md`). A skill-page write is not an
    // instance change and is not announced.
    let Some(skill) = a
        .page_id
        .split('/')
        .nth(2)
        .filter(|_| a.page_id.starts_with("markdown/instances/"))
        .map(str::to_string)
    else {
        return;
    };
    hook.notify(
        json!({
            "kind": "page_write",
            "label_skill": skill,
            "instance_page_id": a.page_id,
            "new_version": new_version,
        }),
        indexer.tenant(),
    );
}

#[derive(Deserialize)]
pub(super) struct ListInboxArgs {
    #[serde(default)]
    include_diagnostics: bool,
    #[serde(default)]
    limit: Option<usize>,
    /// Resume cursor from a previous page's `next_cursor`.
    #[serde(default)]
    cursor: Option<String>,
    /// Also show `kind: system` rows (run bookkeeping that never became
    /// inbox work). Off by default: the inbox is a human's / an agent's
    /// work queue.
    #[serde(default)]
    include_system: bool,
    /// Optional RFC 3339 lower bound (`at_ts >= since`, UTC).
    #[serde(default)]
    since: Option<String>,
    /// Optional `label_skill` equality filter.
    #[serde(default)]
    label_skill: Option<String>,
    /// Optional `source` equality filter.
    #[serde(default)]
    source: Option<String>,
    /// Drain oldest first (`asc: true`) for FIFO triage.
    #[serde(default)]
    oldest_first: bool,
    /// Also return ACL-filtered open drafts (`drafts: [...]`) and `summary`.
    #[serde(default)]
    include_drafts: bool,
    /// Return `summary: { inbox_count, draft_count, total_pending, checked_at }`.
    #[serde(default)]
    include_summary: bool,
}

/// Drop the events `caller` may not see (`Indexer::may_read_event`),
/// preserving order — the same post-filter `list_instances` applies to
/// instance rows. Enumeration must not leak what a direct read would deny.
///
/// In [`crate::server::EventAclMode::Off`] this is the identity function;
/// in `Log` it warns and keeps the row, so an operator can find the
/// callers a switch to `Enforce` would blind before it blinds them.
///
/// `limit` is applied by the query, before this filter, exactly as it is
/// for `list_instances`: a page may come back short, and a caller that
/// needs N rows pages until it has them.
pub(super) async fn acl_filter_events(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    mode: crate::server::EventAclMode,
    tool: &str,
    events: Vec<EventInfo>,
) -> Result<Vec<EventInfo>, JsonRpcError> {
    if events.is_empty() || caller.is_admin || caller.may_keep_books() {
        return Ok(events);
    }
    let full_acl = mode != crate::server::EventAclMode::Off;
    let ctx = indexer
        .event_acl_context_for_mode(caller, &events, full_acl, None)
        .await
        .map_err(|err| JsonRpcError::internal(format!("{tool} acl: {err}")))?;
    let mut out = Vec::with_capacity(events.len());
    for e in events {
        let private = indexer
            .requires_private_event_acl_in(&ctx, &e)
            .await
            .map_err(|err| JsonRpcError::internal(format!("{tool} acl: {err}")))?;
        if mode == crate::server::EventAclMode::Off && !private {
            out.push(e);
            continue;
        }
        let allowed = indexer
            .may_read_event_in(&ctx, caller, &e)
            .await
            .map_err(|err| JsonRpcError::internal(format!("{tool} acl: {err}")))?;
        if allowed {
            out.push(e);
        } else if mode == crate::server::EventAclMode::Log && !private {
            tracing::warn!(
                subject = %caller.subject, event_id = %e.event_id, tool,
                "event-ACL would hide this event (log mode) — showing"
            );
            out.push(e);
        }
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
async fn count_matching_inbox_events(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    event_acl: crate::server::EventAclMode,
    include_system: bool,
    since_ts: Option<escurel_index::EventTs>,
    label_skill: Option<&str>,
    source: Option<&str>,
    oldest_first: bool,
    initial_count: usize,
    mut cursor: Option<String>,
) -> Result<usize, JsonRpcError> {
    let mut total = initial_count;
    // Safety cap: 100 batches * EVENTS_MAX_LIMIT (10,000) = 1M open inbox events.
    for _ in 0..100 {
        let batch = indexer
            .list_inbox_filtered_page(
                escurel_index::EVENTS_MAX_LIMIT,
                cursor.as_deref(),
                include_system,
                since_ts,
                label_skill,
                source,
                oldest_first,
            )
            .await
            .map_err(|e| cursor_aware_error("list_inbox", e))?;
        let visible =
            acl_filter_events(indexer, caller, event_acl, "list_inbox", batch.events).await?;
        total += visible.len();
        match batch.next_cursor {
            Some(next) => cursor = Some(next),
            None => break,
        }
    }
    Ok(total)
}

pub(super) async fn tool_list_inbox(
    indexer: &Indexer,
    claims: &crate::event_claims::EventClaims,
    caller: AclCaller<'_>,
    event_acl: crate::server::EventAclMode,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: ListInboxArgs = parse_args(args, "list_inbox")?;
    let since_ts = match a.since.as_deref() {
        Some(raw) => Some(
            escurel_index::parse_rfc3339_utc(raw, "since").map_err(JsonRpcError::invalid_params)?,
        ),
        None => None,
    };
    let checked_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let page = indexer
        .list_inbox_filtered_page(
            a.limit
                .unwrap_or(escurel_index::EVENTS_MAX_LIMIT)
                .min(if a.include_diagnostics {
                    100
                } else {
                    escurel_index::EVENTS_MAX_LIMIT
                }),
            a.cursor.as_deref(),
            a.include_system,
            since_ts,
            a.label_skill.as_deref(),
            a.source.as_deref(),
            a.oldest_first,
        )
        .await
        .map_err(|e| cursor_aware_error("list_inbox", e))?;
    let events = acl_filter_events(indexer, &caller, event_acl, "list_inbox", page.events).await?;
    let diagnostics = if a.include_diagnostics {
        Some(super::tools_runtimes::inbox_diagnostics(indexer, caller, claims, &events).await)
    } else {
        None
    };
    let page_events_len = events.len();
    let more_after_page = page.next_cursor.clone();
    let mut result = events_page_json(events, page.next_cursor, page.resume_cursor);
    result["checked_at"] = json!(checked_at);
    if let Some(diagnostics) = diagnostics {
        result["diagnostics"] = diagnostics;
    }
    if a.include_drafts || a.include_summary {
        let inbox_count = if a.cursor.is_none() && more_after_page.is_none() {
            page_events_len
        } else if a.cursor.is_none() {
            count_matching_inbox_events(
                indexer,
                &caller,
                event_acl,
                a.include_system,
                since_ts,
                a.label_skill.as_deref(),
                a.source.as_deref(),
                a.oldest_first,
                page_events_len,
                more_after_page,
            )
            .await?
        } else {
            count_matching_inbox_events(
                indexer,
                &caller,
                event_acl,
                a.include_system,
                since_ts,
                a.label_skill.as_deref(),
                a.source.as_deref(),
                a.oldest_first,
                0,
                None,
            )
            .await?
        };
        let drafts = super::tools_drafts::collect_pending_drafts_for_caller(
            indexer,
            &caller,
            a.since.as_deref(),
        )
        .await?;
        let draft_count = drafts.len();
        // Only include the full drafts array on the first page (never repeat it on cursor pages).
        if a.include_drafts && a.cursor.is_none() {
            result["drafts"] = Value::Array(
                drafts
                    .iter()
                    .map(super::tools_drafts::draft_to_json)
                    .collect(),
            );
        }
        result["summary"] = json!({
            "inbox_count": inbox_count,
            "draft_count": draft_count,
            "total_pending": inbox_count + draft_count,
            "checked_at": checked_at,
        });
    }
    Ok(result)
}

/// A write bound to a page revision lost the race: the page changed or is gone.
/// The caller re-reads the page and retries against the new revision.
pub(super) fn revision_changed_error(tool: &str, page_id: &str) -> JsonRpcError {
    JsonRpcError::invalid_params(format!(
        "{tool}: page `{page_id}` changed since it was read"
    ))
    .with_code("revision_changed", false)
}

/// `store_unsequenced` for an operation that is not on the remote store
/// mirror's write sequence yet, when any of `page_ids` is mirrored. Answered
/// before the operation writes anything.
pub(super) fn refuse_mirrored(
    state: &crate::server::AppState,
    tool: &str,
    page_ids: &[&str],
) -> Result<(), JsonRpcError> {
    match page_ids
        .iter()
        .find(|p| crate::mirror_write::mirror_for(state, p).is_some())
    {
        Some(p) => Err(unsequenced(state, tool, p)),
        None => Ok(()),
    }
}

/// `store_unsequenced` for `tool`, naming `path`.
pub(super) fn unsequenced(state: &crate::server::AppState, tool: &str, path: &str) -> JsonRpcError {
    let tenant = state.served_tenant.as_deref().unwrap_or("default");
    match escurel_storage::Key::new(tenant.to_owned(), path.to_owned()) {
        Ok(key) => write_error(
            tool,
            &IndexerError::Store(escurel_storage::StoreError::Unsequenced(key)),
        ),
        Err(e) => JsonRpcError::internal(format!("{tool}: {e}")),
    }
}

/// A page write's indexer error as a JSON-RPC error.
///
/// The lane store's typed answers keep their meaning on the wire instead of
/// collapsing into an unclassified internal error (`protocol.md` §Error
/// `data`): `store_changed` (`-32000`, not retryable: the stored value moved
/// under a conditional write, so read again and decide again) and
/// `store_unavailable` (`-32000`, retryable: the store could not be reached;
/// the same call may succeed later) and `store_codec` (`-32000`, not
/// retryable: the page cannot be held in the remote store's form, e.g. it
/// has no front matter). Everything else stays `-32603`.
pub(crate) fn write_error(tool: &str, e: &IndexerError) -> JsonRpcError {
    let (code, retryable) = match e {
        IndexerError::Store(
            escurel_storage::StoreError::Changed(_) | escurel_storage::StoreError::Reserved { .. },
        ) => ("store_changed", false),
        IndexerError::Store(escurel_storage::StoreError::Unsequenced(_)) => {
            ("store_unsequenced", false)
        }
        IndexerError::Store(escurel_storage::StoreError::Unavailable(_)) => {
            ("store_unavailable", true)
        }
        IndexerError::Store(escurel_storage::StoreError::Codec(_)) => ("store_codec", false),
        IndexerError::SkillDefinedElsewhere { .. } => ("skill_defined_elsewhere", false),
        _ => return JsonRpcError::internal(format!("{tool}: {e}")),
    };
    JsonRpcError {
        code: -32000,
        message: format!("{tool}: {e}"),
        data: None,
    }
    .with_code(code, retryable)
}

/// An undecodable cursor is the caller's mistake (`invalid_params`),
/// not a server fault.
pub(super) fn cursor_aware_error(tool: &str, e: IndexerError) -> JsonRpcError {
    match e {
        // The same typed refusal every paged list gives (it used to be a bare -32602 carrying a
        // decoder message such as "utf-8: invalid utf-8 sequence").
        IndexerError::InvalidCursor(_) => JsonRpcError::domain(
            "invalid_cursor",
            "cursor",
            format!("{tool}: cursor invalid or expired; restart without `cursor`"),
            Some("repeat the call without `cursor` to start from the first page"),
        ),
        e => JsonRpcError::internal(format!("{tool}: {e}")),
    }
}

/// `{events, next_cursor?, has_more?}`.
///
/// `next_cursor` is where THIS page ended (present iff the page is non-empty; omitted — never
/// `null` — on an empty page): pass it back as `cursor` to continue, or poll from it to tail.
/// `has_more: true` says rows already lie past the page (absent when caught up), so a client
/// paging forward can stop without an extra empty round-trip while tailing callers keep polling
/// from `next_cursor`.
fn events_page_json(
    events: Vec<EventInfo>,
    more_cursor: Option<String>,
    end_cursor: Option<String>,
) -> Value {
    let mut out = json!({ "events": events.iter().map(event_to_json).collect::<Vec<_>>() });
    if let Some(c) = end_cursor {
        out["next_cursor"] = json!(c);
    }
    if more_cursor.is_some() {
        out["has_more"] = json!(true);
    }
    out
}

#[derive(Deserialize)]
pub(super) struct ListEventsArgs {
    #[serde(default)]
    instance_page_id: String,
    #[serde(default)]
    limit: Option<usize>,
    /// By-event lookup. When present, returns just that event (whatever its
    /// status) and `instance_page_id` is ignored.
    #[serde(default)]
    event_id: Option<String>,
    /// Resume cursor from a previous page's `next_cursor` (listing
    /// branch only; meaningless with `event_id`).
    #[serde(default)]
    cursor: Option<String>,
    /// A lineage: the root event and everything captured under it (any
    /// status, oldest first). One of the three listing selectors.
    #[serde(default)]
    root_event_id: Option<String>,
    /// One run's own events (always `system`, so this implies
    /// `include_system`). One of the three listing selectors.
    #[serde(default)]
    run_id: Option<String>,
    /// Narrow to `user` or `system` rows; overrides `include_system`.
    #[serde(default)]
    kind: Option<String>,
    /// Also show `kind: system` rows. Off by default.
    #[serde(default)]
    include_system: bool,
    /// Alone: every event under this label, any status — a TAIL for the
    /// runner's subscribers (an `escurel:` label implies `include_system`).
    /// With another selector: a narrowing filter.
    #[serde(default)]
    label_skill: Option<String>,
    /// Turn the listing around: newest first. `limit: 1` is then the
    /// latest row (the workbench reads `escurel:runner-status` this way).
    #[serde(default)]
    newest_first: bool,
    /// RFC 3339: only events at or after this `at`.
    #[serde(default)]
    since: Option<String>,
    /// RFC 3339: only events before this `at` (exclusive).
    #[serde(default)]
    until: Option<String>,
}

/// An optional RFC 3339 tool argument, in UTC; empty reads as absent.
pub(super) fn time_arg(
    tool: &str,
    field: &str,
    raw: Option<&str>,
) -> Result<Option<escurel_index::EventTs>, JsonRpcError> {
    raw.filter(|s| !s.trim().is_empty())
        .map(|s| escurel_index::parse_rfc3339_utc(s, &format!("`{field}`")))
        .transpose()
        .map_err(|e| JsonRpcError::invalid_params(format!("{tool}: {e}")))
}

pub(super) async fn tool_list_events(
    indexer: &Indexer,
    caller: AclCaller<'_>,
    event_acl: crate::server::EventAclMode,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: ListEventsArgs = parse_args(args, "list_events")?;

    // `event_id` answers "where did this event go?" — the question an
    // instance-scoped listing cannot ask, because you would need the answer
    // to form the query. An event with no match is an empty list, not an
    // error: "not found" is a legitimate answer here, and the caller
    // distinguishes it from "found, still in the inbox".
    let (events, next_cursor, resume_cursor) = if let Some(event_id) = a.event_id.as_deref() {
        let events = indexer
            .get_event(event_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("list_events: {e}")))?
            .into_iter()
            .collect::<Vec<_>>();
        (events, None, None)
    } else {
        let label = a
            .label_skill
            .as_deref()
            .filter(|l| !l.trim().is_empty())
            .map(str::to_owned);
        let selectors = [
            !a.instance_page_id.is_empty(),
            a.root_event_id.is_some(),
            a.run_id.is_some(),
        ]
        .into_iter()
        .filter(|s| *s)
        .count();
        if selectors > 1 || (selectors == 0 && label.is_none()) {
            return Err(JsonRpcError::invalid_params(
                "list_events: exactly one of `instance_page_id`, `root_event_id`, `run_id` or \
                 `label_skill` is required (or `event_id` for a by-id lookup); `label_skill` \
                 may also narrow the first three"
                    .to_owned(),
            ));
        }
        // A reserved label IS system bookkeeping: asking for it is asking
        // for system rows.
        let include_system =
            a.include_system || label.as_deref().is_some_and(|l| l.starts_with("escurel:"));
        let kind = match a.kind.as_deref() {
            None | Some("") => None,
            Some(k) => Some(escurel_index::EventKind::parse(k).ok_or_else(|| {
                JsonRpcError::invalid_params(format!(
                    "list_events: `kind` must be `user` or `system`, got `{k}`"
                ))
            })?),
        };
        let mut filter = if !a.instance_page_id.is_empty() {
            // A page's history: assigned events only, as ever.
            escurel_index::EventListFilter {
                instance_page_id: Some(a.instance_page_id.clone()),
                status: Some("processed".to_owned()),
                kind,
                include_system,
                ..Default::default()
            }
        } else if let Some(root) = a.root_event_id.clone() {
            // A lineage is status-agnostic: the root usually still sits in
            // the inbox while its runs and cascades already exist.
            escurel_index::EventListFilter {
                root_event_id: Some(root),
                kind,
                include_system,
                ..Default::default()
            }
        } else if a.run_id.is_some() {
            // A run has only system events; asking for one is asking for them.
            escurel_index::EventListFilter {
                run_id: a.run_id.clone(),
                kind,
                include_system: true,
                ..Default::default()
            }
        } else {
            // A label alone: every event under it, any status — the tail.
            escurel_index::EventListFilter {
                kind,
                include_system,
                ..Default::default()
            }
        };
        filter.label_skill = label;
        filter.since = time_arg("list_events", "since", a.since.as_deref())?;
        filter.until = time_arg("list_events", "until", a.until.as_deref())?;
        let page = indexer
            .list_events_filtered_page(
                &filter,
                !a.newest_first,
                a.limit.unwrap_or(escurel_index::EVENTS_MAX_LIMIT),
                a.cursor.as_deref(),
            )
            .await
            .map_err(|e| cursor_aware_error("list_events", e))?;
        (page.events, page.next_cursor, page.resume_cursor)
    };
    // Both branches are filtered: the by-event lookup is a direct read of
    // one row and must not be a way around the instance-scoped listing.
    // A hidden event comes back as an empty list — the same answer as an
    // event that does not exist, which is what this surface already
    // returns for a miss, so no existence is disclosed here either.
    let events = acl_filter_events(indexer, &caller, event_acl, "list_events", events).await?;
    let mut result = events_page_json(events.clone(), next_cursor, resume_cursor);
    for (i, event) in events.iter().enumerate() {
        if event.kind == escurel_index::EventKind::User
            && escurel_types::evolve_labels::is_gated_label(&event.label_skill)
        {
            let sha = event.provenance["manual"]["target_page_sha256"]
                .as_str()
                .unwrap_or_default();
            result["events"][i]["revision_binding_attested"] = json!(
                indexer
                    .evolve_revision_attested(&event.event_id, sha)
                    .await
                    .map_err(|e| JsonRpcError::internal(format!("list_events attestation: {e}")))?
            );
        }
    }
    Ok(result)
}

#[derive(Deserialize)]
pub(super) struct ListSnapshotsArgs {
    page_id: String,
}

/// `list_snapshots` follows the page's own read ACL — the same
/// `may_read_instance` gate as `list_op_authors`, for the same reason:
/// snapshot history is metadata ABOUT the page, and a shared tenant must
/// not let a non-owner enumerate the history of an owner-private page.
/// Denial is **absence, not error**: a denied caller gets the empty list a
/// page with no history returns, byte-identical to a page that is not
/// there — no existence oracle. Skill pages (the public catalogue) and
/// unindexed page ids are never gated, exactly as in `tool_list_op_authors`.
pub(super) async fn tool_list_snapshots(
    indexer: &Indexer,
    caller: AclCaller<'_>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: ListSnapshotsArgs = parse_args(args, "list_snapshots")?;
    let readable = match indexer
        .expand(&a.page_id, None, None)
        .await
        .map_err(|e| JsonRpcError::internal(format!("list_snapshots acl: {e}")))?
    {
        Some(e) if e.page.page_kind == PageKind::Instance => indexer
            .may_read_instance(&caller, &e.page.skill, &e.frontmatter)
            .await
            .map_err(|e| JsonRpcError::internal(format!("list_snapshots acl: {e}")))?,
        _ => true,
    };
    let snapshots = if readable {
        indexer
            .list_snapshots(&a.page_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("list_snapshots: {e}")))?
    } else {
        Vec::new()
    };
    Ok(json!({ "snapshots": snapshots }))
}

#[derive(Deserialize)]
pub(super) struct AssignEventArgs {
    event_id: String,
    instance_page_id: String,
}

pub(super) async fn tool_assign_event(
    indexer: &Indexer,
    caller: AclCaller<'_>,
    event_acl: crate::server::EventAclMode,
    assigned_tx: &tokio::sync::broadcast::Sender<std::sync::Arc<EventInfo>>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: AssignEventArgs = parse_args(args, "assign_event")?;
    agent_target_refusal(&caller, "assign_event", &a.instance_page_id)?;

    // Claiming an event you may not read is refused as NOT FOUND, using the
    // indexer's own `EventNotFound` so the code and the message are
    // byte-identical to a claim of an event that genuinely does not exist.
    // An error that distinguished the two would be an existence oracle:
    // "forbidden" tells you the event is there and whose it is, which is
    // most of what the listing refuses to tell you.
    //
    // This is a pre-check, NOT a replacement for the compare-and-set below:
    // the CAS is what makes a claim at-most-once under a race, and it still
    // runs unchanged. This check only decides whether the caller is allowed
    // to attempt it at all.
    let event = indexer
        .get_event(&a.event_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("assign_event acl: {e}")))?;
    let private = if let Some(event) = event.as_ref() {
        indexer
            .requires_private_event_acl(event)
            .await
            .map_err(|e| JsonRpcError::internal(format!("assign_event private acl: {e}")))?
    } else {
        false
    };
    // Private lineage protection applies to assignment as well as reads,
    // even while ordinary event ACLs are in Off/Log rollout mode.
    if private || event_acl != crate::server::EventAclMode::Off {
        // Absent here is left to the CAS below, which reports it (and its
        // already-claimed sibling) with the precision the runner relies on.
        if let Some(event) = event {
            let allowed = indexer
                .may_read_event(&caller, &event)
                .await
                .map_err(|e| JsonRpcError::internal(format!("assign_event acl: {e}")))?;
            if !allowed {
                if event_acl == crate::server::EventAclMode::Log && !private {
                    tracing::warn!(
                        subject = %caller.subject, event_id = %a.event_id,
                        "event-ACL would refuse this claim (log mode) — allowing"
                    );
                } else {
                    return Err(JsonRpcError::invalid_params(format!(
                        "assign_event: {}",
                        IndexerError::EventNotFound {
                            event_id: a.event_id.clone(),
                        }
                    ))
                    .with_code("event_not_found", false));
                }
            }
            // The TARGET check (#363): assignment is the operation that
            // decides which record an event belongs to — its body follows
            // the target's read audience from here on — so an unchecked
            // target is a visibility-laundering primitive, not just a
            // missing write check. Gated on the WRITE ACL of the target
            // (`may_assign_event_target`), refused in the same
            // `EventNotFound` shape as everything above so neither the
            // target's existence nor its ownership leaks.
            //
            // Only an UNASSIGNED event's claim is checked: a claim on an
            // already-assigned event never re-files it — the CAS below
            // reports `already assigned` (different target) or idempotent
            // `Ok` (same target), both without moving the event — and
            // collapsing those outcomes into not-found would break the
            // runner recovery path the CAS comment documents.
            let unassigned = event
                .instance_page_id
                .as_deref()
                .is_none_or(|cur| cur.is_empty());
            if unassigned {
                // Write on the target, or an `acl.read_events` grant on the event's label, which
                // lets its holder file the event into an instance it can read.
                let target_ok = indexer
                    .may_assign_event_target(&caller, &a.instance_page_id)
                    .await
                    .map_err(|e| JsonRpcError::internal(format!("assign_event acl: {e}")))?
                    || indexer
                        .may_file_granted_event(&caller, &event, &a.instance_page_id)
                        .await
                        .map_err(|e| JsonRpcError::internal(format!("assign_event acl: {e}")))?;
                if !target_ok {
                    if event_acl == crate::server::EventAclMode::Log && !private {
                        tracing::warn!(
                            subject = %caller.subject,
                            event_id = %a.event_id,
                            target = %a.instance_page_id,
                            "event-ACL would refuse this target (log mode) — allowing"
                        );
                    } else {
                        return Err(JsonRpcError::invalid_params(format!(
                            "assign_event: {}",
                            IndexerError::EventNotFound {
                                event_id: a.event_id.clone(),
                            }
                        ))
                        .with_code("event_not_found", false));
                    }
                }
            }
        }
    }

    indexer
        .assign_event(&a.event_id, &a.instance_page_id)
        .await
        .map_err(|e| match e {
            // Caller errors, not server faults: the event does not exist,
            // or another agent already claimed it. `invalid_params` matches
            // how `PackSkillMissing` is surfaced and — unlike `internal` —
            // tells a retrying caller that retrying will not help.
            // Re-assigning to the SAME instance returns Ok(()) and never
            // reaches here, so runner recovery is unaffected.
            IndexerError::EventNotFound { .. } => {
                JsonRpcError::invalid_params(format!("assign_event: {e}"))
                    .with_code("event_not_found", false)
            }
            IndexerError::EventAlreadyAssigned { .. } => {
                JsonRpcError::invalid_params(format!("assign_event: {e}"))
                    .with_code("already_assigned", false)
            }
            other => JsonRpcError::internal(format!("assign_event: {other}")),
        })?;
    // Announce the filing to `/ws` subscribers (best-effort: the write has
    // landed; a failed re-read only costs the live refresh). An idempotent
    // re-assign announces again, which a client absorbs as a no-op refresh.
    if let Ok(Some(stored)) = indexer.get_event(&a.event_id).await {
        let _ = assigned_tx.send(std::sync::Arc::new(stored));
    }
    Ok(
        json!({ "event_id": a.event_id, "instance_page_id": a.instance_page_id, "status": "processed" }),
    )
}

#[derive(Deserialize)]
pub(super) struct DismissEventArgs {
    event_id: String,
}

pub(super) async fn tool_dismiss_event(
    indexer: &Indexer,
    caller: AclCaller<'_>,
    event_acl: crate::server::EventAclMode,
    assigned_tx: &tokio::sync::broadcast::Sender<std::sync::Arc<EventInfo>>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: DismissEventArgs = parse_args(args, "dismiss_event")?;
    let event = indexer
        .get_event(&a.event_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("dismiss_event acl: {e}")))?;
    let private = if let Some(event) = event.as_ref() {
        indexer
            .requires_private_event_acl(event)
            .await
            .map_err(|e| JsonRpcError::internal(format!("dismiss_event private acl: {e}")))?
    } else {
        false
    };
    if (private || event_acl != crate::server::EventAclMode::Off)
        && let Some(event) = event
    {
        let allowed = indexer
            .may_read_event(&caller, &event)
            .await
            .map_err(|e| JsonRpcError::internal(format!("dismiss_event acl: {e}")))?;
        if !allowed {
            if event_acl == crate::server::EventAclMode::Log && !private {
                tracing::warn!(
                    subject = %caller.subject, event_id = %a.event_id,
                    "event-ACL would refuse this dismiss (log mode) — allowing"
                );
            } else {
                return Err(JsonRpcError::invalid_params(format!(
                    "dismiss_event: {}",
                    IndexerError::EventNotFound {
                        event_id: a.event_id.clone(),
                    }
                ))
                .with_code("event_not_found", false));
            }
        }
    }

    indexer
        .dismiss_event(&a.event_id)
        .await
        .map_err(|e| match e {
            IndexerError::EventNotFound { .. } => {
                JsonRpcError::invalid_params(format!("dismiss_event: {e}"))
                    .with_code("event_not_found", false)
            }
            IndexerError::EventAlreadyAssigned { .. } => {
                JsonRpcError::invalid_params(format!("dismiss_event: {e}"))
                    .with_code("already_assigned", false)
            }
            IndexerError::EventDismissRefused { .. } => {
                JsonRpcError::invalid_params(format!("dismiss_event: {e}"))
                    .with_code("dismiss_refused", false)
            }
            other => JsonRpcError::internal(format!("dismiss_event: {other}")),
        })?;
    if let Ok(Some(stored)) = indexer.get_event(&a.event_id).await {
        let _ = assigned_tx.send(std::sync::Arc::new(stored));
    }
    Ok(json!({ "event_id": a.event_id, "status": "dismissed" }))
}

pub(crate) fn event_to_json(e: &EventInfo) -> Value {
    json!({
        "event_id": e.event_id,
        "at": e.at,
        "source": e.source,
        "mime": e.mime,
        "label_skill": e.label_skill,
        "instance_page_id": e.instance_page_id,
        "status": e.status,
        "title": e.title,
        "body": e.body,
        "provenance": e.provenance,
        "kind": e.kind.as_str(),
        "root_event_id": e.root_event_id,
        "run_id": e.run_id,
    })
}

#[derive(Deserialize)]
pub(super) struct PurgePageArgs {
    page_id: String,
}

/// `purge_page`: hard-remove an archived husk. Admin-shaped rather than
/// agent-shaped — it destroys the audit record a soft delete kept, so the
/// dispatch arm gates it on the admin role and it refuses anything still
/// live.
pub(super) async fn tool_purge_page(
    state: &crate::server::AppState,
    indexer: &Indexer,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: PurgePageArgs = serde_json::from_value(args)
        .map_err(|e| JsonRpcError::invalid_params(format!("purge_page: {e}")))?;

    match indexer.purge_page(&a.page_id).await {
        Ok(true) => {
            // Defensive, same spirit as purge_page's own local re-delete
            // of a half-retracted page's index rows: make sure the lake
            // agrees nothing is left under this id.
            publish_durably(state, indexer, &a.page_id).await?;
            state.metrics.inc_write(indexer.tenant(), "human");
            Ok(json!({ "ok": true, "issues": [], "page_id": a.page_id }))
        }
        Ok(false) => Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "not_found",
                "location": "page_id",
                "message": format!("no page `{}` to purge", a.page_id),
            }],
        })),
        Err(IndexerError::NotArchived { page_id }) => Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "not_archived",
                "location": "page_id",
                "message": format!(
                    "`{page_id}` is live; retract it with delete_page before purging"
                ),
            }],
        })),
        Err(IndexerError::MetaSkillProtected { reason }) => Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "meta_skill_protected",
                "location": "frontmatter",
                "message": reason,
            }],
        })),
        Err(e) => Err(write_error("purge_page", &e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_skill_page_that_does_not_parse_asks_for_review() {
        // Failing OPEN here would let a corrupt skill page switch the gate off.
        assert!(autonomy_requires_review(
            "---\nkind: skill\nid: x\nautonomy: [review\n---\n# x\n"
        ));
        assert!(autonomy_requires_review("no frontmatter at all"));
        assert!(!autonomy_requires_review(
            "---\nkind: skill\nid: x\nautonomy: auto\n---\n# x\n"
        ));
        assert!(!autonomy_requires_review(
            "---\nkind: skill\nid: x\n---\n# x\n"
        ));
        assert!(autonomy_requires_review(
            "---\nkind: skill\nid: x\nautonomy: atuo\n---\n# x\n"
        ));
    }

    /// F-4 hardening: with a server secret the operation slug is an HMAC — a
    /// peer who knows the (guessable) subject, plan and key STILL cannot compute
    /// another caller's slug without the secret (so cannot squat their board).
    /// It stays deterministic (idempotent retries) and scoped to (subject,
    /// wf_skill, key).
    #[test]
    fn operation_slug_hmac_depends_on_the_secret() {
        let a = operation_slug_for_key("alice", "plan", "k1", Some("secret-A"));
        let again = operation_slug_for_key("alice", "plan", "k1", Some("secret-A"));
        let other_secret = operation_slug_for_key("alice", "plan", "k1", Some("secret-B"));
        let unkeyed = operation_slug_for_key("alice", "plan", "k1", None);

        assert_eq!(
            a, again,
            "same inputs + secret ⇒ same slug (idempotent retry)"
        );
        assert_ne!(
            a, other_secret,
            "a different server secret ⇒ a different slug — a peer without THE secret cannot compute it"
        );
        assert_ne!(a, unkeyed, "keyed differs from the dev unkeyed hash");
        // `op-` + 16 lowercase Crockford base32 chars (80 bits) — short and
        // copy-safe so the workflow harness reproduces it into produced page ids,
        // unlike the old 32-char hex it garbled live (2026-09-11).
        let body = a.strip_prefix("op-").expect("op- prefix");
        assert_eq!(body.len(), 16, "16 base32 chars, not 32 hex");
        assert!(
            body.bytes()
                .all(|b| b"0123456789abcdefghjkmnpqrstvwxyz".contains(&b)),
            "Crockford base32 lowercase, no ambiguous chars: {a}"
        );

        // Still scoped: subject / plan / key each change the slug.
        assert_ne!(
            a,
            operation_slug_for_key("bob", "plan", "k1", Some("secret-A"))
        );
        assert_ne!(
            a,
            operation_slug_for_key("alice", "plan2", "k1", Some("secret-A"))
        );
        assert_ne!(
            a,
            operation_slug_for_key("alice", "plan", "k2", Some("secret-A"))
        );
    }
}
