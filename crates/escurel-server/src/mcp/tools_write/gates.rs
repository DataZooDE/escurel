//! Write validation, autonomy/review gates, skill-authority checks, and write/removal ACLs.

use escurel_crdt::Version;
use escurel_index::{AclCaller, Indexer, Issue, Severity};
use escurel_md::PageKind;
use serde_json::{Value, json};

use crate::mcp::JsonRpcError;

use super::branches::{absorb_lane_drift, versioning_unavailable};

/// The validation issues that REFUSE a write, out of everything `validate`
/// reported.
///
/// Extracted from `tool_update_page` so `create_draft` refuses exactly what
/// the eventual `update_page` would refuse. Two lists that "obviously agree"
/// are how a draft becomes approvable and then unlandable — the reviewer
/// approves bytes, and promotion is the wrong moment to discover they were
/// never writable.
pub(in crate::mcp) fn blocking_issues<'a>(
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
pub(in crate::mcp) fn is_machine_caller(caller: &AclCaller<'_>) -> bool {
    caller.is_machine()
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
pub(in crate::mcp) async fn skill_requires_review(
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
pub(in crate::mcp) async fn write_review_asked(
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
pub(in crate::mcp) fn skill_defined_elsewhere(reason: String) -> Value {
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
pub(in crate::mcp) fn batch_skill_place_issue(members: &[(&str, &str)]) -> Option<Value> {
    let (page_id, reason) = Indexer::batch_skill_place_refusal(members)?;
    let mut issue = skill_defined_elsewhere(reason)["issues"][0].clone();
    issue["location"] = json!(page_id);
    Some(issue)
}

/// The base arguments a held `update_page` carried.
#[derive(Clone, Copy, Default)]
pub(in crate::mcp) struct HoldBase<'a> {
    pub(super) sha256: Option<&'a str>,
    pub(super) version: Option<&'a str>,
    pub(super) require_exact: bool,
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
pub(in crate::mcp) async fn hold_if_review_required(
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
pub(in crate::mcp) async fn refuse_machine_removal(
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
pub(in crate::mcp) async fn skill_authority_refusal(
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
pub(in crate::mcp) async fn skill_page_batch_issue(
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
pub(in crate::mcp) async fn write_acl_refusal(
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
pub(in crate::mcp) async fn promotion_acl_refusal(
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
pub(in crate::mcp) async fn relation_in_use_refusal(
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
}
