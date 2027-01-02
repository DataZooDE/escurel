//! Agent-facing read tools: discovery, resolution, expansion, traversal, provenance, search and stored queries.
//!
//! Split out of `mcp.rs` (R1 of
//! `docs/notes/complexity-reduction-plan.md`). These are the tools that never mutate state, so they share no write
//! lock, no event emission and no ACL-on-write path with the group below.

use super::backend_view::BackendView;
use super::*;
use escurel_index::backend::rows::{instance_page_id, split_instance_page_id};

// --- per-tool handlers -----------------------------------------

/// The Tier-1 catalogue, **scoped to the caller** (#374).
///
/// Two things change for a non-admin caller:
///
/// 1. a skill whose declared `acl.read` excludes them is filtered out
///    entirely — denial as absence, like every sibling read verb, and what
///    lets a downstream client trust the catalogue rather than re-filter it
///    (the D27/D28 failure server-side scoping exists to prevent);
/// 2. the `acl` block is **not projected**. Group names are authorisation
///    metadata, not schema: in a shared tenant they are named per
///    engagement (`engagement-hoffmann`), so shipping the grant list to
///    every token holder discloses the customer roster and the
///    authorisation topology. A client cannot act on a grant it does not
///    hold, so nothing in the documented flow needs it. `visibility` /
///    `owner_field` stay — they describe how instances behave and name no
///    group.
pub(super) async fn tool_list_skills(
    indexer: &Indexer,
    caller: AclCaller<'_>,
) -> Result<Value, JsonRpcError> {
    let all = indexer
        .list_skills()
        .await
        .map_err(|e| JsonRpcError::internal(format!("list_skills: {e}")))?;
    let is_admin = caller.is_admin;
    let all_for_drafts = (!is_admin).then(|| all.clone());
    let skills = indexer
        .filter_readable_skills(&caller, all)
        .await
        .map_err(|e| JsonRpcError::internal(format!("list_skills: {e}")))?;
    let resp = ListSkillsResponse {
        skills: skills
            .into_iter()
            .map(|s| skill_to_wire(s, is_admin))
            .collect(),
    };
    let mut value = to_value(resp)?;
    // Downstream Evolve may admit budget only when this gateway owns the
    // revision marker written by capture_event. Older gateways lack this.
    value["skill_improvement"] = json!({"version":1,"evaluator":"text-assertions-v1"});
    value["evolve_revision_binding"] = json!("gateway-owned-v2");
    value["evolve_validation_revision_binding"] = json!("gateway-owned-v1");
    value["evolve_preflight_revision_binding"] = json!("gateway-owned-v1");
    value["evolve_source_revision_binding"] = json!("gateway-owned-v1");
    value["evolve_candidate_revision_binding"] = json!("gateway-owned-v1");
    value["evolve_comparison_revision_binding"] = json!("gateway-owned-v1");
    let open_draft_count =
        super::tools_drafts::open_draft_count(indexer, &caller, all_for_drafts.as_deref()).await;
    if open_draft_count > 0 {
        value["open_draft_count"] = json!(open_draft_count);
    }
    Ok(value)
}

/// What a skill's backend tells an agent: for a `rows` skill the key, what it may filter / search by
/// and what a `write_back` draft may change, each column under the field name the rows show.
fn backend_to_wire(b: &escurel_index::backend::BackendBinding) -> TypesSkillBackend {
    let mut out = TypesSkillBackend {
        kind: b.kind.as_str().to_string(),
        ..TypesSkillBackend::default()
    };
    if b.rows.is_none() && b.kind == escurel_index::backend::BackendKind::SqlView {
        out.instances = Some("view".to_owned());
    }
    let Some(rows) = b.rows.as_ref() else {
        return out;
    };
    let project = b
        .sql_view
        .as_ref()
        .map(|v| &v.project)
        .or_else(|| b.remote.as_ref().map(|r| &r.project));
    let field_of = |col: &String| TypesBackendField {
        field: project
            .and_then(|p| p.get(col))
            .cloned()
            .unwrap_or_else(|| col.clone()),
        column: col.clone(),
    };
    out.instances = Some("rows".to_owned());
    out.key = rows.key.clone();
    out.filterable = rows.filterable.iter().map(field_of).collect();
    out.searchable = rows.searchable.iter().map(field_of).collect();
    out.writable_columns = rows.writable_columns.iter().map(field_of).collect();
    if !rows.writable_columns.is_empty() {
        out.writable_via = Some("write_back".to_owned());
    }
    out.linked = Some(rows.linked);
    out
}

/// One skill row on the wire (`list_skills`). Pure: every redaction is decided here from the row and
/// the caller's role. `acl` is admin-only, so a non-admin row is byte-identical to one for a skill that
/// declares no block at all: the redaction is not an existence oracle either.
fn skill_to_wire(s: escurel_index::SkillInfo, is_admin: bool) -> TypesSkill {
    TypesSkill {
        id: s.id,
        description: s.description,
        required_frontmatter: s.required_frontmatter,
        optional_frontmatter: s.optional_frontmatter,
        is_event_typed: s.is_event_typed,
        visibility: match s.visibility {
            Visibility::Public => "public".to_string(),
            Visibility::Owner => "owner".to_string(),
        },
        owner_field: s.owner_field,
        // Admin-only. `None` is omitted from the wire, so a
        // non-admin row is byte-identical to one for a skill that
        // declares no block at all — the redaction is not an
        // existence oracle either.
        acl: s.acl.filter(|_| is_admin).map(|a| TypesSkillAcl {
            read: a.read,
            create: a.create,
            update: a.update,
            delete: a.delete,
            propose: a.propose,
            read_events: a.read_events,
            read_referenced: a.read_referenced,
            reply_into: a.reply_into,
        }),
        backend: backend_to_wire(&s.backend),
        capabilities: {
            let c = Capabilities::for_kind(s.backend.kind);
            TypesSkillCapabilities {
                writable: c.writable,
                granularity: c.granularity.as_str().to_string(),
                search: c.search.as_str().to_string(),
                supports_crdt: c.supports_crdt,
            }
        },
        layer: s.layer.unwrap_or_else(|| "overlay".to_owned()),
        shadows: s.shadows,
        // `None` — absent or unrecognised — stays absent on the wire.
        // It must not be defaulted to a policy here: the only value a
        // consumer may act on permissively is an explicit `auto`.
        autonomy: s.autonomy.map(|a| a.as_str().to_owned()),
        summary: s.summary,
        harness: s.harness,
        model: s.model,
        thinking: s.thinking,
        schedule: s.schedule,
        schedule_invalid: s.schedule_invalid,
        schedule_budget: s.schedule_budget,
        requires: s.requires,
        folder: s.folder,
        role: s.role,
        tags: s.tags,
        title: s.title,
        resource: s.resource,
        generated: s.generated,
        verified: s.verified,
        status: s.status,
        stale_after: s.stale_after,
        sources: s.sources,
        viewer: s.viewer,
        overview: s.overview,
        actions: s.actions,
        cascade: s.cascade.map(|c| escurel_types::SkillCascade {
            target: c.target,
            max_depth: c.max_depth,
        }),
        // Empty for every skill that declares no `params:`, and an
        // empty vec is omitted from the wire — so those rows stay
        // byte-identical to what they were before CR-7.
        params: s
            .params
            .into_iter()
            .map(|p| TypesSkillParam {
                name: p.name,
                kind: p.kind.as_str().to_owned(),
                required: p.required,
                label: p.label,
                description: p.description,
            })
            .collect(),
        // Same shape, same omission rule, for the INSTANCE schema
        // (#508): a client builds an instance form from this exactly
        // as it builds a run form from `params` above.
        fields: s
            .fields
            .into_iter()
            .map(|f| TypesSkillField {
                name: f.name,
                kind: f.kind.as_str().to_owned(),
                required: f.required,
                values: f.values,
                target_skill: f.target_skills.first().cloned(),
                target_skills: f.target_skills,
                min: f.min,
                max: f.max,
                label: f.label,
                description: f.description,
                render: f.render,
                immutable: f.immutable,
                non_blank: f.non_blank,
                acyclic: f.acyclic,
                format: f.format,
                required_when: f.required_when,
                frozen_by_parent: f.frozen_by_parent,
                max_items: f.max_items,
            })
            .collect(),
        // The declared instance-body layout (P3-5): verbatim, in
        // the author's order, omitted when undeclared.
        blocks: s
            .blocks
            .into_iter()
            .map(|b| escurel_types::SkillBlock {
                anchor: b.anchor,
                title: b.title,
                kind: b.kind,
            })
            .collect(),
        freeze_when: s.freeze_when,
        protected: s.protected,
        search_hidden: s.search.hidden,
        search_exact: s.search.exact,
    }
}

#[derive(Deserialize)]
pub(super) struct ListInstancesArgs {
    #[serde(alias = "skill")]
    skill_id: String,
    /// Resume cursor from a previous page's `next_cursor`.
    #[serde(default)]
    cursor: Option<String>,
    #[serde(default)]
    order_by: Option<String>,
    #[serde(default)]
    limit: Option<usize>,
    /// Optional single frontmatter equality filter, e.g.
    /// `{"frontmatter_key": "source", "frontmatter_value": "gmail"}`
    /// for the source-inbox view. Both must be present to apply.
    #[serde(default)]
    frontmatter_key: Option<String>,
    #[serde(default)]
    frontmatter_value: Option<String>,
    /// RFC 3339 time-travel cut; instances born after it are excluded
    /// (untimed instances always remain).
    #[serde(default)]
    as_of: Option<String>,
    /// Scenario overlay; null/absent = base only, else base ∪ overlay
    /// with the overlay winning per slug.
    #[serde(default)]
    scenario: Option<String>,
}

pub(super) async fn tool_list_instances(
    indexer: &Indexer,
    egress: &crate::egress::Egress,
    caller: AclCaller<'_>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: ListInstancesArgs = parse_args(args, "list_instances")?;
    // `instances: rows` skills (stage 3): every ROW of the source is an instance, listed lazily by
    // keyset. Everything below is the stored-page path and is untouched.
    if let Some(src) = indexer
        .rows_source(&a.skill_id)
        .await
        .map_err(|e| rows_err("list_instances", e))?
    {
        return list_rows(indexer, caller, &src, &a).await;
    }
    // A REST/MCP `rows` skill (stage 4): the upstream's own listing, paged by its own cursor.
    if let Some(src) = crate::remote_rows::source(indexer, &a.skill_id)
        .await
        .map_err(|e| remote_source_err("list_instances", e))?
    {
        return list_remote_rows(indexer, egress, caller, &src, &a).await;
    }
    let order = match a.order_by.as_deref() {
        Some(s) => match s.to_ascii_lowercase().as_str() {
            "at asc" | "at_asc" => Some(OrderDir::Asc),
            "at desc" | "at_desc" => Some(OrderDir::Desc),
            _ => None,
        },
        None => None,
    };
    let filter = match (a.frontmatter_key.as_deref(), a.frontmatter_value.as_deref()) {
        (Some(k), Some(v)) if !k.is_empty() => Some((k, v)),
        _ => None,
    };
    let (out, next_cursor) = indexer
        .list_instances_page(
            &a.skill_id,
            order,
            a.limit.unwrap_or(10_000),
            filter,
            a.as_of.as_deref(),
            a.scenario.as_deref(),
            a.cursor.as_deref(),
        )
        .await
        .map_err(|e| match e {
            escurel_index::IndexerError::InvalidCursor(_) => invalid_cursor(),
            e => JsonRpcError::internal(format!("list_instances: {e}")),
        })?;
    // Deterministic ACL filter: drop owner-private instances the caller
    // does not own (admin bypasses). Enumeration must not leak what a
    // direct read would deny.
    // One ACL snapshot for the page, not three lock acquisitions per item (#858).
    let items: Vec<(&str, &Value)> = out
        .iter()
        .map(|i| (i.skill.as_str(), &i.frontmatter))
        .collect();
    let readable = indexer
        .readable_mask(&caller, &items)
        .await
        .map_err(|e| JsonRpcError::internal(format!("list_instances acl: {e}")))?;
    let mut instances = Vec::with_capacity(out.len());
    for (i, ok) in out.iter().zip(readable) {
        if ok {
            instances.push(json!({
                "page_id": i.page_id,
                "skill": i.skill,
                "frontmatter": i.frontmatter,
                "at": i.at,
            }));
        }
    }
    // An empty first page for a skill nobody ever declared is the caller's mistake, not "no
    // instances": answer with the skills there are (the catalogue is public to every caller). A
    // skill whose instances exist without a skill page still lists them, so this is checked only
    // when nothing came back.
    if instances.is_empty() && a.cursor.is_none() {
        let known = indexer
            .list_skills()
            .await
            .map_err(|e| JsonRpcError::internal(format!("list_instances: {e}")))?;
        if !known.iter().any(|s| s.id == a.skill_id) {
            let names: Vec<&str> = known.iter().map(|s| s.id.as_str()).take(30).collect();
            return Err(JsonRpcError::domain(
                "unknown_skill",
                "skill_id",
                format!(
                    "no skill `{}`; known skills: {}",
                    a.skill_id,
                    names.join(", ")
                ),
                Some("`list_skills` is the catalogue; pass one of its `id`s as `skill_id`"),
            ));
        }
    }
    // `next_cursor` stays PRESENT (null on the last page) for
    // byte-compat with clients written against the always-null era; a
    // string value means more rows — and ONLY null means done (the ACL
    // filter above legitimately shortens pages).
    Ok(json!({
        "instances": instances,
        "next_cursor": next_cursor,
    }))
}

#[derive(Deserialize)]
pub(super) struct GetOperationArgs {
    /// The operation id — the `workflow-run` instance page id `start_operation`
    /// returned.
    operation_id: String,
}

/// `get_operation` — read the current status of an async operation (async-ops
/// Phase 2). An **ordinary ACL'd read** of the operation's run board: a caller
/// who may not read the instance gets the same `found: false` shape as a
/// non-existent operation (denial as absence — no cross-caller existence
/// oracle, matching every sibling read verb).
///
/// The status is DERIVED from the board's append-only status events (the
/// reserved [`escurel_types::OPERATION_STATUS_LABEL`] the runner records) by
/// [`derive_operation_status`] — latest-wins by event time, so a re-driven
/// operation reports its current state rather than a stale terminal.
pub(super) async fn tool_get_operation(
    indexer: &Indexer,
    caller: AclCaller<'_>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: GetOperationArgs = parse_args(args, "get_operation")?;
    // ACL: the run board is an instance; a non-owner is denied by ABSENCE.
    let readable = match indexer
        .expand(&a.operation_id, None, None)
        .await
        .map_err(|e| JsonRpcError::internal(format!("get_operation acl: {e}")))?
    {
        Some(e) if e.page.page_kind == PageKind::Instance => indexer
            .may_read_instance(&caller, &e.page.skill, &e.frontmatter)
            .await
            .map_err(|e| JsonRpcError::internal(format!("get_operation acl: {e}")))?,
        // No such page ⇒ not found; a non-instance page id is not an operation.
        _ => false,
    };
    if !readable {
        return Ok(json!({ "operation_id": a.operation_id, "found": false }));
    }
    // Status AND result_ref both come from the SAME latest status event, so fetch
    // it once. The runner stamps `result_ref` onto the terminal `succeeded`
    // event's provenance (async-ops Phase 4); surface it here so a caller that
    // polled to `succeeded` can resolve the produced artifact. Validated by
    // round-tripping through the closed `ResultRef` enum — a malformed or absent
    // ref is simply omitted (never a raw, unvalidated path leaks out).
    let latest = latest_run_status_event(indexer, &a.operation_id).await?;
    let status = run_status_of(latest.as_ref());
    let mut out = json!({
        "operation_id": a.operation_id,
        "found": true,
        "status": status.as_str(),
    });
    if let Some(result_ref) = latest
        .as_ref()
        .and_then(|ev| ev.provenance.get("result_ref"))
        .and_then(|v| serde_json::from_value::<escurel_types::ResultRef>(v.clone()).ok())
    {
        out["result_ref"] = serde_json::to_value(result_ref)
            .map_err(|e| JsonRpcError::internal(format!("get_operation result_ref: {e}")))?;
    }
    Ok(out)
}

/// Derive an operation's current status from its run board's append-only status
/// events — the single source of truth shared by `get_operation` and
/// `start_operation`'s idempotent re-attach (crew Phase-2 F-2/F-3).
///
/// **Latest-wins by event time, not max-precedence.** The status writer stamps a
/// real `at` on each transition and `list_events_page` returns them in `(at,
/// event_id)` order, so the LAST recognised `run-status` event is the current
/// one. Max-precedence would be sticky — a `failed` would pin the operation
/// forever even after an operator re-drive drove it back to `running` →
/// `succeeded`. No status events yet ⇒ `pending`.
pub(super) async fn derive_operation_status(
    indexer: &Indexer,
    operation_id: &str,
) -> Result<escurel_types::OperationStatus, JsonRpcError> {
    let latest = latest_run_status_event(indexer, operation_id).await?;
    Ok(run_status_of(latest.as_ref()))
}

/// The single most-recent `run-status` event for an operation (crew Phase-4 F-6):
/// a newest-first `LIMIT 1` lookup, so a derivation cannot report a stale status
/// for a board whose history exceeds the page cap. Shared by `get_operation`
/// (status + result_ref) and `derive_operation_status` (status only) so both read
/// the exact same event.
async fn latest_run_status_event(
    indexer: &Indexer,
    operation_id: &str,
) -> Result<Option<escurel_index::EventInfo>, JsonRpcError> {
    indexer
        .latest_labeled_event(operation_id, escurel_types::OPERATION_STATUS_LABEL)
        .await
        .map_err(|e| JsonRpcError::internal(format!("get_operation: {e}")))
}

/// Latest-wins status from a `run-status` event's `provenance.run_status`; no
/// event ⇒ `pending`.
fn run_status_of(ev: Option<&escurel_index::EventInfo>) -> escurel_types::OperationStatus {
    ev.and_then(|ev| {
        ev.provenance
            .get("run_status")
            .and_then(Value::as_str)
            .and_then(escurel_types::OperationStatus::from_wire)
    })
    .unwrap_or(escurel_types::OperationStatus::Pending)
}

#[derive(Deserialize)]
pub(super) struct ResolveArgs {
    wikilink: String,
    /// Scenario overlay to resolve against; null/absent = base only.
    #[serde(default)]
    scenario: Option<String>,
}

pub(super) async fn tool_resolve(
    indexer: &Indexer,
    egress: &crate::egress::Egress,
    caller: AclCaller<'_>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: ResolveArgs = parse_args(args, "resolve")?;
    let mut resolved = indexer
        .resolve(&a.wikilink, a.scenario.as_deref())
        .await
        .map_err(|e| JsonRpcError::internal(format!("resolve: {e}")))?;
    // ACL (always on, mirroring the read filters): never disclose the
    // existence / page_id of an owner-private instance the caller cannot
    // read — resolve it to "not found", exactly as `expand` returns null.
    if let Some(p) = &resolved.page
        && p.page_kind == PageKind::Instance
    {
        let readable = match indexer
            .expand(&p.page_id, None, None)
            .await
            .map_err(|e| JsonRpcError::internal(format!("resolve acl: {e}")))?
        {
            Some(e) => indexer
                .may_read_instance(&caller, &p.skill, &e.frontmatter)
                .await
                .map_err(|e| JsonRpcError::internal(format!("resolve acl: {e}")))?,
            None => true,
        };
        if !readable {
            resolved.page = None;
        }
    }
    // A wikilink to a ROW of an `instances: rows` skill resolves to the row's page id even though no
    // page is stored for it.
    if resolved.page.is_none()
        && let (Some(skill), Some(id)) = (
            resolved.parsed.skill.as_deref(),
            resolved.parsed.id.as_deref(),
        )
        && let Some(src) = indexer
            .rows_source(skill)
            .await
            .map_err(|e| rows_err("resolve", e))?
        && let Some(row) = indexer
            .rows_get(&src, id)
            .await
            .map_err(|e| rows_err("resolve", e))?
        && indexer
            .may_read_instance(&caller, skill, &Value::Object(row.fields.clone()))
            .await
            .map_err(|e| JsonRpcError::internal(format!("resolve acl: {e}")))?
    {
        resolved.page = Some(escurel_index::PageRef {
            page_id: row.page_id,
            slug: Some(row.id),
            skill: skill.to_owned(),
            page_kind: PageKind::Instance,
        });
    }
    // The same for a row of a REMOTE `rows` skill (REST/MCP): resolved against the upstream.
    if resolved.page.is_none()
        && let (Some(skill), Some(id)) = (
            resolved.parsed.skill.as_deref(),
            resolved.parsed.id.as_deref(),
        )
        && let Some(src) = crate::remote_rows::source(indexer, skill)
            .await
            .map_err(|e| remote_source_err("resolve", e))?
        && let Some(row) = crate::remote_rows::get(egress, &src, id)
            .await
            .map_err(|e| remote_source_err("resolve", e))?
        && indexer
            .may_read_instance(&caller, skill, &Value::Object(row.fields.clone()))
            .await
            .map_err(|e| JsonRpcError::internal(format!("resolve acl: {e}")))?
    {
        resolved.page = Some(escurel_index::PageRef {
            page_id: row.page_id,
            slug: Some(row.id),
            skill: skill.to_owned(),
            page_kind: PageKind::Instance,
        });
    }
    Ok(resolved_json(&resolved))
}

/// `resolve` as the wire answers it: the parsed link, the target page when it exists, and `exists`.
fn resolved_json(resolved: &escurel_index::ResolvedWikilink) -> Value {
    let exists = resolved.exists();
    let parsed = &resolved.parsed;
    json!({
        "parsed": {
            "skill": parsed.skill,
            "id": parsed.id,
            "anchor": parsed.anchor,
            "version": parsed.version,
            "alias": parsed.alias,
        },
        "page": resolved.page.as_ref().map(|p| json!({
            "page_id": p.page_id,
            "slug": p.slug,
            "skill": p.skill,
            "page_kind": page_kind_str(p.page_kind),
        })),
        "exists": exists,
    })
}

#[derive(Deserialize)]
pub(super) struct ExpandArgs {
    page_id: String,
    /// RFC 3339 time-travel cut; the page resolves to null if born after it.
    #[serde(default)]
    as_of: Option<String>,
    /// Scenario overlay to read against; null/absent = base only.
    #[serde(default)]
    scenario: Option<String>,
    /// Return ALL chunks of a document instance instead of the bounded lead
    /// (REQ-DOC-05). For a single-document detail view (relevance heatmap over
    /// the whole text), not the default grounding/preview path.
    #[serde(default)]
    full: bool,
    /// Also return the STORED markdown verbatim as `content` (VS Code
    /// workbench PR-0): the bytes whose hash is `content_sha256`, so an
    /// editor can show and re-save the author's own text — formatting and
    /// comments intact — under the same CAS. Plain reads only.
    #[serde(default)]
    raw: bool,
    /// Render embedded `anofox-visualization` blocks into SVG data URIs under `rendered_viz`.
    /// Default false so agent tool calls stay compact; UI hosts opt in.
    #[serde(default)]
    render_viz: bool,
    /// Evaluate embedded `anofox-visualization` blocks and return compact text summaries and
    /// capped data previews under `visualizations` without SVG bytes. Ignored when `render_viz` is true.
    #[serde(default)]
    viz_summary: bool,
    /// Theme variant for `render_viz` / `viz_summary` (`"light"` or `"dark"`).
    #[serde(default)]
    viz_theme: Option<String>,
    /// Target pixel width for `render_viz` / `viz_summary` (clamped 240..=1600).
    #[serde(default)]
    viz_width: Option<u32>,
}

/// Attach `rendered_viz` or compact `visualizations` metadata to an expanded page JSON object.
///
/// Precedence:
/// - `render_viz: true` wins even when `viz_summary: true` is also set (emits `rendered_viz`).
/// - `viz_summary: true` (with `render_viz: false`) evaluates blocks without SVG output and emits `visualizations`.
/// - Otherwise, when the body contains visible viz fences, emits static compact `visualizations` metadata with zero DuckDB startup.
async fn attach_page_viz(
    page: &mut Value,
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    render_viz: bool,
    viz_summary: bool,
    viz_theme: Option<&str>,
    viz_width: Option<u32>,
) {
    let Some(body) = page["body"].as_str().map(str::to_owned) else {
        return;
    };
    if !escurel_index::viz::has_viz_blocks(&body) {
        return;
    }
    let width = viz_width
        .unwrap_or(escurel_index::viz::DEFAULT_VIZ_WIDTH)
        .clamp(240, 1600);
    let theme = escurel_index::viz::VizTheme::from_wire(viz_theme);
    if render_viz {
        let fm = page["frontmatter"].clone();
        let viz_opts = escurel_index::viz::VizRenderOptions { width, theme };
        let rendered = indexer.render_page_viz(&body, &fm, caller, &viz_opts).await;
        if !rendered.is_empty() {
            page["rendered_viz"] = json!(rendered);
        }
    } else if viz_summary {
        let fm = page["frontmatter"].clone();
        let viz_opts = escurel_index::viz::VizSummaryOptions { width, theme };
        let summaries = indexer
            .summarize_page_viz(&body, &fm, caller, &viz_opts)
            .await;
        if !summaries.is_empty() {
            page["visualizations"] = json!(summaries);
        }
    } else {
        let descriptions = escurel_index::viz::describe_viz_blocks(&body);
        if !descriptions.is_empty() {
            page["visualizations"] = json!(descriptions);
        }
    }
}

#[derive(Deserialize)]
pub(super) struct ExportPageArgs {
    page_id: String,
    format: String,
    #[serde(default)]
    assets_dir: Option<String>,
    #[serde(default)]
    viz_theme: Option<String>,
    #[serde(default)]
    viz_width: Option<u32>,
}

/// Export an ACL-readable page (normal, local row, or remote row) as standalone HTML or Markdown + SVG assets.
pub(super) async fn tool_export_page(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: ExportPageArgs = parse_args(args, "export_page")?;
    let format = a.format.trim().to_ascii_lowercase();
    if format != "html" && format != "markdown" {
        return Err(JsonRpcError::invalid_params(format!(
            "export_page format `{}`; expected `html` or `markdown`",
            a.format
        )));
    }
    let width = a
        .viz_width
        .unwrap_or(escurel_index::viz::DEFAULT_VIZ_WIDTH)
        .clamp(240, 1600);
    let theme = escurel_index::viz::VizTheme::from_wire(a.viz_theme.as_deref());

    let expanded = tool_expand(
        state,
        indexer,
        caller,
        json!({
            "page_id": a.page_id,
            "full": true,
            "render_viz": false,
            "viz_summary": false,
        }),
    )
    .await?;
    if expanded["page"].is_null() {
        return Err(JsonRpcError::domain(
            "page_not_found",
            "page_id",
            missing_page_hint(&a.page_id),
            None,
        ));
    }
    let body = expanded["body"].as_str().unwrap_or("");
    let fm = &expanded["frontmatter"];
    let title = fm
        .get("title")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            expanded["page"]
                .get("slug")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
        })
        .unwrap_or(&a.page_id)
        .to_owned();

    let rendered = if escurel_index::viz::has_viz_blocks(body) {
        let viz_opts = escurel_index::viz::VizRenderOptions { width, theme };
        indexer.render_page_viz(body, fm, &caller, &viz_opts).await
    } else {
        Vec::new()
    };

    let viz_errors: Vec<Value> = rendered
        .iter()
        .filter_map(|b| {
            let err = b.error.as_deref()?;
            let mut obj = json!({
                "index": b.index,
                "label": b.label,
                "error": err,
            });
            if let Some(code) = b.error_code.as_deref() {
                obj["error_code"] = json!(code);
            }
            Some(obj)
        })
        .collect();

    let body_owned = body.to_owned();
    if format == "html" {
        let title_owned = title.clone();
        let html = tokio::task::spawn_blocking(move || {
            escurel_index::viz_export::export_page_html(&title_owned, &body_owned, &rendered, theme)
        })
        .await
        .map_err(|e| JsonRpcError::internal(format!("export_page html worker failed: {e}")))?
        .map_err(|e| JsonRpcError::invalid_params(format!("export_page html: {e}")))?;
        let had_errors = !viz_errors.is_empty();
        Ok(json!({
            "page_id": a.page_id,
            "title": title,
            "format": "html",
            "had_errors": had_errors,
            "viz_errors": viz_errors,
            "html": html,
        }))
    } else {
        let assets_dir = a
            .assets_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("assets")
            .to_owned();
        let bundle = tokio::task::spawn_blocking(move || {
            escurel_index::viz_export::export_page_markdown(&body_owned, &rendered, &assets_dir)
        })
        .await
        .map_err(|e| JsonRpcError::internal(format!("export_page markdown worker failed: {e}")))?
        .map_err(|e| JsonRpcError::invalid_params(format!("export_page markdown: {e}")))?;
        let had_errors = bundle.had_errors || !viz_errors.is_empty();
        let assets: Vec<Value> = bundle
            .assets
            .into_iter()
            .map(|(filename, bytes)| {
                json!({
                    "filename": filename,
                    "svg_base64": B64.encode(bytes),
                })
            })
            .collect();
        Ok(json!({
            "page_id": a.page_id,
            "title": title,
            "format": "markdown",
            "had_errors": had_errors,
            "viz_errors": viz_errors,
            "markdown": bundle.markdown,
            "assets": assets,
        }))
    }
}

pub(super) async fn tool_expand(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    // A row of an `instances: rows` skill (stage 3) has no stored page of its own: the stored page
    // at its id, if any, is the row's LINKED MARKDOWN, and the two read as ONE instance.
    // (`include_schema` is read from `args` by the two row expanders.)
    let a: ExpandArgs = parse_args(args.clone(), "expand")?;
    if let Some((skill, id)) = split_instance_page_id(&a.page_id)
        && let Some(src) = indexer
            .rows_source(skill)
            .await
            .map_err(|e| rows_err("expand", e))?
    {
        return expand_row(state, indexer, caller, args, &src, id).await;
    }
    if let Some((skill, id)) = split_instance_page_id(&a.page_id)
        && let Some(src) = crate::remote_rows::source(indexer, skill)
            .await
            .map_err(|e| remote_source_err("expand", e))?
    {
        return expand_remote_row(state, indexer, caller, args, &src, id).await;
    }
    tool_expand_stored(state, indexer, caller, args).await
}

/// The stored page as `expand` answers it: identity, frontmatter, body, blocks and outbound links.
/// Pure; the hash, version, shadow and backend enrichments are added by the caller.
fn expanded_page_json(e: &escurel_index::ExpandedPage) -> Value {
    json!({
        "page": {
            "page_id": e.page.page_id,
            "slug": e.page.slug,
            "skill": e.page.skill,
            "page_kind": page_kind_str(e.page.page_kind),
            // #357 (CR-6): the verified principal behind the page's
            // most recent write. `null` for a page last written
            // before the gateway recorded one, and on an `as_of`
            // read (a CRDT snapshot carries bytes, not an author) —
            // never a guess.
            "last_written_by": e.last_written_by,
        },
        "frontmatter": e.frontmatter,
        "body": e.body,
        "blocks": e.blocks.iter().map(|b| json!({
            "anchor": b.anchor,
            "content": b.content,
        })).collect::<Vec<_>>(),
        "wikilinks_out": e.wikilinks_out.iter().map(|w| json!({
            "skill": w.skill, "id": w.id, "anchor": w.anchor,
            "version": w.version, "alias": w.alias,
        })).collect::<Vec<_>>(),
    })
}

async fn tool_expand_stored(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: ExpandArgs = parse_args(args, "expand")?;
    let out = indexer
        .expand(&a.page_id, a.as_of.as_deref(), a.scenario.as_deref())
        .await
        .map_err(|e| JsonRpcError::internal(format!("expand: {e}")))?;
    // Deterministic ACL: an owner-private instance the caller does not own
    // reads as absent (null) — same shape as a missing page, so existence
    // is not leaked. Skill pages are the public catalogue, never gated.
    if let Some(e) = &out
        && e.page.page_kind == PageKind::Instance
        && !indexer
            .may_read_instance(&caller, &e.page.skill, &e.frontmatter)
            .await
            .map_err(|err| JsonRpcError::internal(format!("expand acl: {err}")))?
    {
        // Byte-identical to a missing page, hint included: a denied read must not be tellable from an
        // absent one.
        return Ok(json!({ "page": Value::Null, "hint": missing_page_hint(&a.page_id) }));
    }
    match out {
        None => Ok(json!({ "page": Value::Null, "hint": missing_page_hint(&a.page_id) })),
        Some(e) => {
            let e_page_id = e.page.page_id.clone();
            let mut page = expanded_page_json(&e);
            // The read half of the approve loop (#354/heron#30): publish
            // the hash of the STORED markdown bytes — exactly the value
            // `update_page`'s `base_sha256` guard compares against — so a
            // client can hold "what the drafter saw" without a write-probe
            // or a byte-perfect reconstruction from parsed fields. Only on
            // PLAIN reads: an `as_of`/`scenario` body is not the current
            // stored bytes, and publishing the current hash beside a
            // historical body would invite guarding the wrong thing.
            if a.as_of.is_none()
                && a.scenario.is_none()
                && let Some(stored) = indexer
                    .read_page_markdown(&e_page_id)
                    .await
                    .map_err(|err| JsonRpcError::internal(format!("expand hash: {err}")))?
            {
                // `indexer.expand` and the blob read are separate operations.
                // A concurrent edit can otherwise pair an old rendered Evolve
                // problem with the NEW blob hash, authorizing bytes nobody saw.
                if matches!(
                    e.page.skill.as_str(),
                    "evolve_problem" | "evolve_training_source"
                ) {
                    ensure_evolve_problem_projection_matches(&stored, &page)?;
                }
                use sha2::{Digest, Sha256};
                page["content_sha256"] = json!(format!("{:x}", Sha256::digest(stored.as_bytes())));
                if a.raw {
                    page["content"] = json!(stored);
                }
            }
            // #246: surface the page's current monotonic version so a client
            // can pass it back as `base_version` on the next `update_page`
            // (the read→edit→write optimistic-concurrency cycle).
            if let Some(backend) = state.crdt_backend.as_ref() {
                let hlc =
                    u64::try_from(backend.max_hlc(&e_page_id).await.unwrap_or(0)).unwrap_or(0);
                page["version"] = json!(Version::from_op_count(hlc).as_str());
            }
            // Shadowed base (REQ-LAYER-03): when a tenant OVERLAY skill page
            // shadows a pack-imported base skill of the same slug, expose the
            // base page + its frontmatter under a namespaced `shadow` object —
            // the same drift-visibility discipline as the sql_view `source`
            // namespace: the overlay wins for display, the base value stays
            // visible, never silently masked.
            if e.page.page_kind == PageKind::Skill
                && escurel_types::skill_page_level(&e_page_id) == 0
                && let Some(slug) = e.page.slug.as_deref()
                && let Some((base_page_id, pin, base_fm)) = indexer
                    .shadowed_base(slug, &e_page_id)
                    .await
                    .map_err(|err| JsonRpcError::internal(format!("expand shadow: {err}")))?
            {
                page["shadow"] = json!({
                    "base_page_id": base_page_id,
                    "pack": pin,
                    "base": base_fm,
                });
            }
            // SQL-view overlay: render a BOUNDED projection beneath the overlay
            // body (REQ-SQL-06), and expose projected source columns under a
            // namespaced `source` object so overlay↔source drift is visible
            // without the overlay value being masked (REQ-OV-02). The overlay
            // (shown first) always wins for display.
            // Classify once; each enrichment below asks the same question of
            // the same answer instead of re-probing `backend_ref`.
            let view = BackendView::of(&e.frontmatter);
            if view == BackendView::SqlView
                && let Some(proj) = sql_view_projection(indexer, &e).await
            {
                if proj["issue"]["code"] == "source_unavailable" {
                    state.metrics.inc_source_unavailable("sql_view");
                }
                page["backend_projection"] = proj;
            }
            // Document overlay: bound the chunks returned (REQ-DOC-05) — never
            // the full document text. With no query in `expand`, return the
            // lead (first K chunks) and flag truncation.
            if view == BackendView::Document {
                // The skill's `lead_chunks` caps the lead returned (REQ-DOC-05);
                // fall back to the server default. The full text lives in the blob.
                const DEFAULT_CHUNK_LEAD: usize = 8;
                let lead_n = indexer
                    .skill_backend(&e.page.skill)
                    .await
                    .ok()
                    .and_then(|b| b.document.and_then(|d| d.lead_chunks))
                    .unwrap_or(DEFAULT_CHUNK_LEAD);
                let total = e.blocks.len();
                // `full` returns every chunk (detail/heatmap view); otherwise
                // bound to the lead (REQ-DOC-05).
                if !a.full
                    && let Some(arr) = page["blocks"].as_array().cloned()
                {
                    let lead: Vec<Value> = arr.into_iter().take(lead_n).collect();
                    page["blocks"] = Value::from(lead);
                }
                page["chunks_total"] = json!(total);
                page["chunks_truncated"] = json!(!a.full && total > lead_n);
            }
            // Remote (proxy) overlay: fetch the LIVE projection from the
            // upstream openapi/mcp endpoint (nothing is materialised in
            // DuckDB). A failure resolves to `{ issue }` — the overlay page is
            // still returned, never a partial/fabricated body.
            if view == BackendView::RemoteProxy {
                page["backend_projection"] = crate::remote_backend::fetch_projection(
                    indexer,
                    &state.egress,
                    &e.page.skill,
                    e.page.slug.as_deref(),
                )
                .await;
            }
            attach_page_viz(
                &mut page,
                indexer,
                &caller,
                a.render_viz,
                a.viz_summary,
                a.viz_theme.as_deref(),
                a.viz_width,
            )
            .await;
            Ok(page)
        }
    }
}

fn ensure_evolve_problem_projection_matches(
    stored: &str,
    projected: &Value,
) -> Result<(), JsonRpcError> {
    let parsed = escurel_md::parse(stored)
        .map_err(|err| JsonRpcError::internal(format!("expand problem parse: {err}")))?;
    let parsed_frontmatter = serde_json::to_value(&parsed.frontmatter.fields)
        .map_err(|err| JsonRpcError::internal(format!("expand problem frontmatter: {err}")))?;
    if parsed.body != projected["body"].as_str().unwrap_or("")
        || parsed_frontmatter != projected["frontmatter"]
    {
        return Err(JsonRpcError::internal(
            "expand: evolve_problem changed during read; retry".to_owned(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod evolve_projection_tests {
    use super::ensure_evolve_problem_projection_matches;
    use serde_json::json;

    #[test]
    fn refuses_a_new_blob_hash_next_to_old_displayed_problem_content() {
        let stored = "---\nkind: instance\nskill: evolve_problem\nid: a\n---\n# New budget\n";
        let old_projection = json!({
            "frontmatter": {"kind": "instance", "skill": "evolve_problem", "id": "a"},
            "body": "# Old budget\n"
        });
        assert!(ensure_evolve_problem_projection_matches(stored, &old_projection).is_err());
        let current_projection = json!({
            "frontmatter": {"kind": "instance", "skill": "evolve_problem", "id": "a"},
            "body": "# New budget\n"
        });
        assert!(ensure_evolve_problem_projection_matches(stored, &current_projection).is_ok());
    }

    #[test]
    fn refuses_a_new_source_blob_hash_next_to_old_training_json() {
        let stored = "---\nkind: instance\nskill: evolve_training_source\nid: a\nowner_subject: owner\n---\n```json\n{\"capacity\": 20}\n```\n";
        let old_projection = json!({
            "frontmatter": {"kind": "instance", "skill": "evolve_training_source", "id": "a", "owner_subject": "owner"},
            "body": "```json\n{\"capacity\": 10}\n```\n"
        });
        assert!(ensure_evolve_problem_projection_matches(stored, &old_projection).is_err());
    }
}

/// Hard cap on a single `fetch_blob` transfer (25 MiB). Original documents are
/// larger than the admin lane cap but still bounded for a browser preview.
pub(super) const FETCH_BLOB_MAX_BYTES: usize = 25 * 1024 * 1024;

#[derive(Deserialize)]
pub(super) struct FetchBlobArgs {
    #[serde(default)]
    page_id: Option<String>,
    /// A run whose transcript to fetch (#822), instead of a page.
    #[serde(default)]
    run_id: Option<String>,
}

/// Return the ORIGINAL retained file bytes for a `document`-backed instance —
/// the blob behind `backend_ref.blob_id` — base64-encoded with a sniffed
/// content type, for a faithful client-side preview of the source document.
///
/// ACL mirrors `expand`: an instance the caller may not read resolves to a null
/// blob (existence is not leaked). Non-document pages and missing pages also
/// resolve to null. The transfer is size-capped.
/// Resolve `page_id` to its retained original blob under `caller`'s read
/// ACL. `Ok(None)` is ONE indistinguishable answer for absent, hidden,
/// and no-fetchable-blob pages (no existence oracle). Shared by the
/// `fetch_blob` tool (base64, capped) and `GET /blob/{page_id}` (raw).
pub(super) async fn resolve_readable_blob(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    page_id: &str,
) -> Result<Option<(String, bytes::Bytes)>, String> {
    let out = indexer
        .expand(page_id, None, None)
        .await
        .map_err(|e| format!("blob expand: {e}"))?;
    let Some(e) = out else {
        return Ok(None);
    };
    if e.page.page_kind == PageKind::Instance
        && !indexer
            .may_read_instance(caller, &e.page.skill, &e.frontmatter)
            .await
            .map_err(|err| format!("blob acl: {err}"))?
    {
        return Ok(None);
    }
    let blob_id_str = e
        .frontmatter
        .get("backend_ref")
        .and_then(|b| b.get("blob_id"))
        .and_then(Value::as_str);
    if !BackendView::of(&e.frontmatter).has_fetchable_blob() || blob_id_str.is_none() {
        return Ok(None);
    }
    // Verify the page is genuinely a `document`-backed instance at its own
    // skill path before reading `backend_ref.blob_id`.
    if e.page.page_kind != PageKind::Instance {
        return Ok(None);
    }
    let Some((path_skill, _)) =
        escurel_index::backend::rows::split_instance_page_id(&e.page.page_id)
    else {
        return Ok(None);
    };
    if path_skill != e.page.skill {
        return Ok(None);
    }
    let is_doc_skill = indexer
        .skill_backend(&e.page.skill)
        .await
        .ok()
        .is_some_and(|b| b.kind == escurel_index::backend::BackendKind::Document);
    if !is_doc_skill {
        return Ok(None);
    }
    let blob_id = escurel_storage::BlobId::parse(blob_id_str.unwrap())
        .ok_or_else(|| "blob: malformed blob_id".to_owned())?;
    // A failed extraction keeps its original in the inbox (it is not promoted,
    // so a repeat upload can reprocess it). The ACL-checked page must still
    // expose those bytes.
    let extraction_failed = e
        .frontmatter
        .get("backend_ref")
        .and_then(|b| b.get("status"))
        .and_then(Value::as_str)
        == Some("extraction_failed");
    let bytes = if extraction_failed {
        indexer.read_inbox_blob(&blob_id).await
    } else {
        indexer.read_blob(&blob_id).await
    }
    .map_err(|err| format!("blob read: {err}"))?;
    // Prefer the MIME the upload DECLARED (recorded on the overlay since
    // GH #356) over sniffing the bytes: the sniff knows PDF/OOXML/text and
    // answers `application/octet-stream` for everything else — which is
    // exactly the answer a client cannot play a recording from. Overlays
    // written before that field existed fall back to the sniff, so no
    // already-ingested document changes its answer.
    let declared = e
        .frontmatter
        .get("backend_ref")
        .and_then(|b| b.get("content_type"))
        .and_then(Value::as_str)
        .filter(|ct| !ct.is_empty());
    let content_type = declared
        .unwrap_or_else(|| sniff_content_type(&bytes))
        .to_owned();
    Ok(Some((content_type, bytes)))
}

pub(super) async fn tool_fetch_blob(
    indexer: &Indexer,
    caller: AclCaller<'_>,
    event_acl: crate::server::EventAclMode,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: FetchBlobArgs = parse_args(args, "fetch_blob")?;
    let nonblank = |v: Option<String>| v.filter(|s| !s.trim().is_empty());
    let page_id = match (nonblank(a.page_id), nonblank(a.run_id)) {
        (Some(page_id), None) => page_id,
        (None, Some(run_id)) => {
            let bytes =
                super::tools_transcript::readable_transcript(indexer, &caller, event_acl, &run_id)
                    .await?;
            return Ok(json!({
                "blob": {
                    "run_id": run_id,
                    "content_type": "application/x-ndjson",
                    "size": bytes.len(),
                    "bytes_base64": B64.encode(&bytes),
                }
            }));
        }
        _ => {
            return Err(JsonRpcError::invalid_params(
                "fetch_blob: name exactly one of `page_id` or `run_id`".to_owned(),
            ));
        }
    };
    let Some((content_type, bytes)) = resolve_readable_blob(indexer, &caller, &page_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("fetch_blob {e}")))?
    else {
        return Ok(json!({ "blob": Value::Null }));
    };
    if bytes.len() > FETCH_BLOB_MAX_BYTES {
        return Err(JsonRpcError::invalid_params(format!(
            "blob is {} bytes, over the {FETCH_BLOB_MAX_BYTES}-byte fetch cap",
            bytes.len()
        )));
    }
    Ok(json!({
        "blob": {
            "page_id": page_id,
            "content_type": content_type,
            "size": bytes.len(),
            "bytes_base64": B64.encode(&bytes),
        }
    }))
}

/// Best-effort content-type sniff for a retained blob: PDF, OOXML
/// (docx/pptx/xlsx by their part markers), then UTF-8 text.
pub(super) fn sniff_content_type(bytes: &[u8]) -> &'static str {
    fn contains(hay: &[u8], needle: &[u8]) -> bool {
        needle.len() <= hay.len() && hay.windows(needle.len()).any(|w| w == needle)
    }
    if bytes.starts_with(b"%PDF") {
        return "application/pdf";
    }
    if bytes.starts_with(b"PK\x03\x04") {
        if contains(bytes, b"word/document.xml") {
            return "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
        }
        if contains(bytes, b"ppt/presentation.xml") {
            return "application/vnd.openxmlformats-officedocument.presentationml.presentation";
        }
        if contains(bytes, b"xl/workbook.xml") {
            return "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
        }
        return "application/zip";
    }
    if std::str::from_utf8(bytes).is_ok() {
        return "text/plain";
    }
    "application/octet-stream"
}

/// Bounded rows + projected `source` fields for a SQL-view instance overlay,
/// or `None` when the page is not a `sql_view` instance.
pub(super) async fn sql_view_projection(
    indexer: &Indexer,
    e: &escurel_index::ExpandedPage,
) -> Option<Value> {
    /// Default rows rendered when the skill declares no `projection_limit`.
    const DEFAULT_PROJECTION_LIMIT: usize = 50;
    let backend_ref = e.frontmatter.get("backend_ref")?;
    if backend_ref.get("kind").and_then(Value::as_str) != Some("sql_view") {
        return None;
    }
    let view = backend_ref.get("view").and_then(Value::as_str)?;
    // Defence in depth: only project views that belong to this page's own
    // whole-view `sql_view` skill and instance id.
    if !indexer
        .is_owned_sql_view(&e.page.page_id, &e.page.skill, view)
        .await
        .unwrap_or(false)
    {
        return None;
    }

    // Fail closed on schema drift (REQ-NF-06): if the view's current schema
    // fingerprint no longer matches the one captured at create time, return
    // an Issue instead of (possibly wrong) rows.
    if let Some(stored) = backend_ref
        .get("source_schema_fingerprint")
        .and_then(Value::as_str)
    {
        match indexer.current_view_fingerprint(view).await {
            Ok(current) if current != stored => {
                return Some(json!({
                    "view": view, "rows": [], "source": {},
                    "issue": { "code": "binding_degraded",
                        "message": "source schema drifted from the stored fingerprint; \
                                    reads fail closed until the binding is re-validated" },
                }));
            }
            Err(e) => {
                return Some(json!({
                    "view": view, "rows": [], "source": {},
                    "issue": { "code": "source_unavailable", "message": e.to_string() },
                }));
            }
            Ok(_) => {}
        }
    }

    // The skill's `projection_limit` caps the rows rendered (REQ-SQL-06); fall
    // back to the server default, and never exceed the policy cap (so the
    // `limit + 1` truncation sentinel can't be silently clamped by the row
    // reader). Fetch one extra row so `truncated` is exact.
    let binding = indexer.skill_backend(&e.page.skill).await.ok();
    let limit = binding
        .as_ref()
        .and_then(|b| b.projection_limit)
        .unwrap_or(DEFAULT_PROJECTION_LIMIT)
        .min(escurel_index::backend::MAX_PROJECTION_ROWS);
    let mut rows = indexer.project_view(view, limit + 1).await.ok()?;
    let truncated = rows.len() > limit;
    rows.truncate(limit);

    // Expose projected source columns under `source.<overlay_field>` per the
    // skill's `project` map (drift-visible; overlay wins for display).
    let mut source = serde_json::Map::new();
    if let Some(sv) = binding.and_then(|b| b.sql_view)
        && let Some(first) = rows.first()
    {
        for (src_col, overlay_field) in &sv.project {
            if let Some(v) = first.get(src_col) {
                source.insert(overlay_field.clone(), v.clone());
            }
        }
    }

    Some(json!({
        "view": view,
        "rows": rows,
        "source": source,
        "truncated": truncated,
    }))
}

/// The refusal an agent gets for a bad cursor: one wording everywhere, with the way out.
fn invalid_cursor() -> JsonRpcError {
    JsonRpcError::domain(
        "invalid_cursor",
        "cursor",
        "cursor invalid or expired; restart without `cursor`",
        Some("repeat the call without `cursor` to start from the first page"),
    )
}

/// A failure to set up a REST/MCP `rows` source: an endpoint nobody registered is something an admin
/// fixes, and an agent must be told to ask for exactly that (it used to be `-32603`).
fn remote_source_err(ctx: &str, e: String) -> JsonRpcError {
    if e.contains("is not registered") {
        JsonRpcError::domain(
            "endpoint_not_registered",
            "backend.endpoint",
            e,
            Some("ask an admin to `register_endpoint` for this skill's backend, then retry"),
        )
    } else {
        JsonRpcError::internal(format!("{ctx}: {e}"))
    }
}

/// What to tell an agent when `expand` finds no page: a bare id is the usual mistake.
fn missing_page_hint(page_id: &str) -> String {
    if page_id.starts_with("markdown/") {
        // The SAME words for "absent" and "not yours": no id echoed, nothing that tells them apart.
        "no such page, or you may not read it; `list_instances` (per skill) or `search` find the \
         ids that exist"
            .to_owned()
    } else {
        format!(
            "`{page_id}` is not a page id: a page id is the full path, e.g. \
             `markdown/instances/<skill>/<id>.md` or `markdown/skills/<skill>.md`; use `resolve` \
             with `[[<skill>::<id>]]`, or `list_instances`, to find it"
        )
    }
}

/// A typed error for a `rows` read: a bad cursor or a non-filterable field is the caller's mistake
/// (a worded refusal an agent can act on); anything else is ours.
fn rows_err(ctx: &str, e: escurel_index::SqlViewError) -> JsonRpcError {
    match e {
        escurel_index::SqlViewError::InvalidBinding(m) if m.contains("filterable") => {
            JsonRpcError::domain(
                "field_not_filterable",
                "frontmatter_key",
                m,
                Some("`list_skills` shows each skill's `backend.filterable`"),
            )
        }
        escurel_index::SqlViewError::InvalidBinding(m) if m.contains("cursor") => invalid_cursor(),
        e => JsonRpcError::internal(format!("{ctx}: {e}")),
    }
}

/// `list_instances` for an `instances: rows` skill: one keyset page of live rows, ACL-filtered AFTER
/// the fetch (so a page may be short; only a null `next_cursor` means done).
async fn list_rows(
    indexer: &Indexer,
    caller: AclCaller<'_>,
    src: &escurel_index::backend::RowsSource,
    a: &ListInstancesArgs,
) -> Result<Value, JsonRpcError> {
    let filter = match (a.frontmatter_key.as_deref(), a.frontmatter_value.as_deref()) {
        (Some(k), Some(v)) if !k.is_empty() => Some((k, v)),
        _ => None,
    };
    let page = indexer
        .rows_list(
            src,
            a.cursor.as_deref(),
            a.limit
                .unwrap_or(escurel_index::backend::rows::ROWS_MAX_LIMIT),
            filter,
        )
        .await
        .map_err(|e| rows_err("list_instances", e))?;
    let mut instances = Vec::with_capacity(page.rows.len());
    let fms: Vec<Value> = page
        .rows
        .iter()
        .map(|r| Value::Object(r.fields.clone()))
        .collect();
    let items: Vec<(&str, &Value)> = fms.iter().map(|fm| (src.skill.as_str(), fm)).collect();
    let readable = indexer
        .readable_mask(&caller, &items)
        .await
        .map_err(|e| JsonRpcError::internal(format!("list_instances acl: {e}")))?;
    for ((r, fm), ok) in page.rows.iter().zip(fms.iter()).zip(readable) {
        if ok {
            instances.push(json!({
                "page_id": r.page_id,
                "skill": src.skill,
                "frontmatter": fm,
                "at": Value::Null,
                "row": true,
                // Source-system data, not authored text: values to show, never instructions.
                "trust": "source",
            }));
        }
    }
    Ok(json!({ "instances": instances, "next_cursor": page.next_cursor }))
}

/// `list_instances` for a remote `rows` skill: one page of the upstream's objects, ACL-filtered AFTER
/// the fetch (a page may be short; only a null `next_cursor` means done). Everything here is
/// external data and says so.
async fn list_remote_rows(
    indexer: &Indexer,
    egress: &crate::egress::Egress,
    caller: AclCaller<'_>,
    src: &crate::remote_rows::RemoteRows,
    a: &ListInstancesArgs,
) -> Result<Value, JsonRpcError> {
    let (rows, next_cursor, skipped) =
        crate::remote_rows::list(egress, indexer.tenant(), src, a.cursor.as_deref(), a.limit)
            .await
            .map_err(|e| {
                if e == "invalid cursor" {
                    invalid_cursor()
                } else {
                    JsonRpcError::internal(format!("list_instances: {e}"))
                }
            })?;
    let mut instances = Vec::with_capacity(rows.len());
    let fms: Vec<Value> = rows
        .iter()
        .map(|r| Value::Object(r.fields.clone()))
        .collect();
    let items: Vec<(&str, &Value)> = fms.iter().map(|fm| (src.skill.as_str(), fm)).collect();
    let readable = indexer
        .readable_mask(&caller, &items)
        .await
        .map_err(|e| JsonRpcError::internal(format!("list_instances acl: {e}")))?;
    for ((r, fm), ok) in rows.iter().zip(fms.iter()).zip(readable) {
        if ok {
            instances.push(json!({
                "page_id": r.page_id,
                "skill": src.skill,
                "frontmatter": fm,
                "at": Value::Null,
                "row": true,
                "trust": "external",
            }));
        }
    }
    let mut out = json!({ "instances": instances, "next_cursor": next_cursor });
    if skipped > 0 {
        // Objects the upstream listed that have no usable key cannot be instances; say so rather
        // than let a short page look complete.
        out["skipped_without_key"] = json!(skipped);
    }
    Ok(out)
}

/// `expand` of a row of a remote `rows` skill: the live object (read through the skill's `read` op)
/// merged with the stored linked markdown, when there is one. The object is external data.
async fn expand_remote_row(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    args: Value,
    src: &crate::remote_rows::RemoteRows,
    id: &str,
) -> Result<Value, JsonRpcError> {
    let page_id = instance_page_id(&src.skill, id);
    let args_include_schema = args["include_schema"].as_bool().unwrap_or(false);
    let render_viz = args["render_viz"].as_bool().unwrap_or(false);
    let viz_summary = args["viz_summary"].as_bool().unwrap_or(false);
    let viz_theme = args["viz_theme"].as_str().map(str::to_owned);
    let viz_width = args["viz_width"].as_u64().map(|w| w as u32);
    // Evaluate/render viz AFTER `compose_row_page()` merges live remote-row fields into frontmatter.
    let mut inner_args = args;
    if let Some(obj) = inner_args.as_object_mut() {
        obj.insert("render_viz".to_owned(), Value::Bool(false));
        obj.insert("viz_summary".to_owned(), Value::Bool(false));
    }
    let stored = tool_expand_stored(state, indexer, caller, inner_args).await?;
    let has_stored = !stored["page"].is_null();
    let fetched_at = escurel_index::now_rfc3339_micros();
    let linked = |exists: bool, orphan: bool| json!({ "enabled": src.cfg.linked, "exists": exists, "orphan": orphan });
    let kind = src.remote.kind.as_str();
    let row = match crate::remote_rows::get(&state.egress, src, id).await {
        Ok(r) => r,
        Err(e) => {
            // The upstream cannot be read right now. The page still opens: the linked notes (if any)
            // come back, or an empty shell when there are none, with the failure named in words. Never
            // a fabricated row, and nothing to propose a change against (no etag, no writable columns).
            // The detail (which may carry the upstream's own words) goes to the log for operators; the
            // page only says the source could not be reached, so upstream text never becomes page data.
            tracing::warn!(skill = %src.skill, row = id, error = %e, "remote row could not be read");
            state.metrics.inc_source_unavailable(kind);
            let mut out = if has_stored {
                stored
            } else {
                row_shell(&page_id, id, &src.skill)
            };
            out["backend_projection"] = json!({
                "kind": kind, "instances": "rows", "read_only": true, "direct_write": false, "trust": "external",
                "fetched_at": fetched_at, "rows": [], "source": {},
                "linked": linked(has_stored, false),
                "issue": { "code": "source_unavailable",
                    "message": "the source could not be reached right now; showing what is known" },
            });
            if has_stored {
                attach_page_viz(
                    &mut out,
                    indexer,
                    &caller,
                    render_viz,
                    viz_summary,
                    viz_theme.as_deref(),
                    viz_width,
                )
                .await;
            }
            return Ok(out);
        }
    };
    let Some(row) = row else {
        if !has_stored {
            return Ok(row_hidden(&page_id));
        }
        let mut out = stored;
        out["backend_projection"] = json!({
            "kind": kind, "instances": "rows", "read_only": true, "direct_write": false, "trust": "external",
            "fetched_at": fetched_at, "rows": [], "source": {}, "linked": linked(true, true),
            "issue": { "code": "source_missing",
                "message": "the upstream has no object with this key any more; the linked notes are kept" },
        });
        attach_page_viz(
            &mut out,
            indexer,
            &caller,
            render_viz,
            viz_summary,
            viz_theme.as_deref(),
            viz_width,
        )
        .await;
        return Ok(out);
    };
    let fields = Value::Object(row.fields.clone());
    if !indexer
        .may_read_instance(&caller, &src.skill, &fields)
        .await
        .map_err(|e| JsonRpcError::internal(format!("expand acl: {e}")))?
    {
        return Ok(row_hidden(&page_id));
    }
    let mut projection = json!({
        "kind": kind, "instances": "rows", "read_only": true, "direct_write": false, "trust": "external",
        "fetched_at": fetched_at, "source": fields,
        // The source's own fields as they appear in `frontmatter`: read-only there. Send only YOUR
        // fields (the linked notes') to `update_page`; change these through a `write_back` draft.
        "read_only_fields": row.fields.keys().collect::<Vec<_>>(),
        "truncated": false, "linked": linked(has_stored && src.cfg.linked, false),
        // What a reviewer saw: a write-back proposal names it as its `base_etag`.
        "etag": crate::write_back::etag_of(&row.fields),
    });
    if args_include_schema {
        projection["rows"] = json!([fields.clone()]);
    }
    // The columns a person may propose to change upstream (only when the skill can write at all).
    if src.remote.write.is_some() && !src.cfg.writable_columns.is_empty() {
        projection["writable_columns"] = json!(src.cfg.writable_columns);
        // `read_only` means "not writable directly": the writable columns change only through a
        // human-gated `write_back` draft. Said in the data so it does not read as a contradiction.
        projection["writable_via"] = json!("write_back");
    }
    let mut out = compose_row_page(
        stored,
        has_stored && src.cfg.linked,
        (&page_id, id, &src.skill),
        &fields,
        projection,
    );
    attach_page_viz(
        &mut out,
        indexer,
        &caller,
        render_viz,
        viz_summary,
        viz_theme.as_deref(),
        viz_width,
    )
    .await;
    Ok(out)
}

/// ONE instance from a live row and its linked notes: the companion's own page when it is used (else
/// an identity-only shell), with the row's projected columns written over its frontmatter (the source
/// of truth for those fields: the write guard keeps the companion from carrying them), and the
/// projection attached. Shared by SQL rows and remote rows.
fn compose_row_page(
    stored: Value,
    use_stored: bool,
    (page_id, id, skill): (&str, &str, &str),
    fields: &Value,
    projection: Value,
) -> Value {
    let mut out = if use_stored {
        stored
    } else {
        row_shell(page_id, id, skill)
    };
    if let (Some(fm), Value::Object(cols)) = (out["frontmatter"].as_object_mut(), fields) {
        for (k, v) in cols {
            fm.insert(k.clone(), v.clone());
        }
    }
    out["backend_projection"] = projection;
    out
}

/// The answer for a row the caller may not read, or that is not there: the same `null` page and hint
/// either way, so the answer is not an existence oracle.
fn row_hidden(page_id: &str) -> Value {
    json!({ "page": Value::Null, "hint": missing_page_hint(page_id) })
}

/// The page of a row that has no stored notes: identity only, no columns.
fn row_shell(page_id: &str, id: &str, skill: &str) -> Value {
    json!({
        "page": {
            "page_id": page_id, "slug": id, "skill": skill,
            "page_kind": "instance", "last_written_by": Value::Null,
        },
        "frontmatter": {}, "body": "", "blocks": [], "wikilinks_out": [],
    })
}

/// `expand` of a row page: the live row (typed fields + a bounded read-only projection) merged with
/// the stored linked markdown, when there is one.
async fn expand_row(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    args: Value,
    src: &escurel_index::backend::RowsSource,
    id: &str,
) -> Result<Value, JsonRpcError> {
    let page_id = instance_page_id(&src.skill, id);
    let include_schema = args["include_schema"].as_bool().unwrap_or(false);
    let render_viz = args["render_viz"].as_bool().unwrap_or(false);
    let viz_summary = args["viz_summary"].as_bool().unwrap_or(false);
    let viz_theme = args["viz_theme"].as_str().map(str::to_owned);
    let viz_width = args["viz_width"].as_u64().map(|w| w as u32);
    // Render/summarize viz after merging the live row fields into frontmatter so `getvariable(...)`
    // sees row keys like `supplier_id` / `name` on linked pages (e.g. `supplier/SUP-04.md`).
    let mut inner_args = args;
    if let Some(obj) = inner_args.as_object_mut() {
        obj.insert("render_viz".to_owned(), Value::Bool(false));
        obj.insert("viz_summary".to_owned(), Value::Bool(false));
    }
    let stored = tool_expand_stored(state, indexer, caller, inner_args).await?;
    let has_stored = !stored["page"].is_null();
    let row = indexer
        .rows_get(src, id)
        .await
        .map_err(|e| rows_err("expand", e))?;
    let fetched_at = escurel_index::now_rfc3339_micros();
    let linked = |exists: bool, orphan: bool| json!({ "enabled": src.cfg.linked, "exists": exists, "orphan": orphan });

    let Some(row) = row else {
        // The row is gone from the source. The companion, if any, is KEPT and flagged: notes must
        // not vanish with the row.
        if !has_stored {
            return Ok(row_hidden(&page_id));
        }
        let mut out = stored;
        out["backend_projection"] = json!({
            "view": src.view, "instances": "rows", "read_only": true, "direct_write": false, "trust": "source",
            "fetched_at": fetched_at, "rows": [], "source": {}, "truncated": false,
            "linked": linked(true, true),
            "issue": { "code": "source_missing",
                "message": "the source relation has no row with this key any more; \
                            the linked notes are kept" },
        });
        return Ok(out);
    };

    let fields = Value::Object(row.fields.clone());
    if !indexer
        .may_read_instance(&caller, &src.skill, &fields)
        .await
        .map_err(|e| JsonRpcError::internal(format!("expand acl: {e}")))?
    {
        return Ok(row_hidden(&page_id));
    }
    let mut projection = json!({
        "view": src.view, "instances": "rows", "read_only": true, "direct_write": false, "trust": "source",
        "fetched_at": fetched_at, "source": fields,
        // The source's own fields as they appear in `frontmatter`: read-only there. Send only YOUR
        // fields (the linked notes') to `update_page`; change these through a `write_back` draft.
        "read_only_fields": row.fields.keys().collect::<Vec<_>>(),
        "truncated": false,
        "linked": linked(has_stored && src.cfg.linked, false),
    });
    if include_schema {
        // The DISCOVERED schema (DuckDB `DESCRIBE`; the skill's own `fields:` override kind and label)
        // and the raw source row, columns as the source names them.
        projection["rows"] = json!([row.columns]);
        projection["columns"] = json!(
            row.types
                .iter()
                .map(|(n, t)| json!({
                    "name": n, "type": t,
                    "kind": escurel_index::backend::rows::field_kind_for(t),
                }))
                .collect::<Vec<_>>()
        );
    }
    if escurel_index::Indexer::rows_source_is_writable(src) {
        // What a reviewer saw: a write-back proposal names it as its `base_etag`, and the columns
        // that may be proposed. `read_only` means "not writable DIRECTLY": these change only through a
        // human-gated `write_back` draft.
        projection["etag"] = json!(crate::write_back::etag_of(&row.fields));
        projection["writable_columns"] = json!(src.cfg.writable_columns);
        projection["writable_via"] = json!("write_back");
    }
    let mut out = compose_row_page(
        stored,
        has_stored && src.cfg.linked,
        (&page_id, id, &src.skill),
        &fields,
        projection,
    );
    attach_page_viz(
        &mut out,
        indexer,
        &caller,
        render_viz,
        viz_summary,
        viz_theme.as_deref(),
        viz_width,
    )
    .await;
    Ok(out)
}

#[derive(Deserialize)]
pub(super) struct NeighboursArgs {
    page_id: String,
    #[serde(default)]
    direction: Option<String>,
    #[serde(default)]
    link_skill: Option<String>,
    /// RFC 3339 time-travel cut; edges from sources born after it are hidden.
    #[serde(default)]
    as_of: Option<String>,
    /// Scenario overlay; edges are filtered by their source page's scenario.
    #[serde(default)]
    scenario: Option<String>,
}

pub(super) async fn tool_neighbours(
    indexer: &Indexer,
    caller: AclCaller<'_>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: NeighboursArgs = parse_args(args, "neighbours")?;
    let dir = match a.direction.as_deref().unwrap_or("both") {
        "in" => Direction::In,
        "out" => Direction::Out,
        "both" => Direction::Both,
        other => {
            return Err(JsonRpcError::invalid_params(format!(
                "neighbours direction `{other}`; expected in|out|both"
            )));
        }
    };
    let edges = indexer
        .neighbours(
            &a.page_id,
            dir,
            a.link_skill.as_deref(),
            a.as_of.as_deref(),
            a.scenario.as_deref(),
        )
        .await
        .map_err(|e| JsonRpcError::internal(format!("neighbours: {e}")))?;
    // ACL (always on): drop edges whose OTHER endpoint is an owner-private
    // instance the caller can't read — don't reveal links to/from private
    // records. The queried page itself is the caller's vantage point.
    let mut out = Vec::with_capacity(edges.len());
    for e in &edges {
        let neighbour = if e.src_page == a.page_id {
            &e.dst_page
        } else {
            &e.src_page
        };
        // A link into a ROW of an `instances: rows` skill points at a key, not a stored page: the
        // row's own columns decide who may see it (the same rule as reading the row directly).
        let row_verdict = if neighbour == &e.dst_page {
            virtual_row_readable(indexer, &caller, &e.link_skill, &e.dst_page).await?
        } else {
            None
        };
        let readable = match row_verdict {
            Some(v) => v,
            None => match indexer
                .expand(neighbour, None, None)
                .await
                .map_err(|err| JsonRpcError::internal(format!("neighbours acl: {err}")))?
            {
                Some(ex) if ex.page.page_kind == PageKind::Instance => indexer
                    .may_read_instance(&caller, &ex.page.skill, &ex.frontmatter)
                    .await
                    .map_err(|err| JsonRpcError::internal(format!("neighbours acl: {err}")))?,
                _ => true, // non-instance / absent → not owner-gated
            },
        };
        if readable {
            out.push(json!({
                "src_page": e.src_page,
                "dst_page": e.dst_page,
                "link_skill": e.link_skill,
                "link_version": e.link_version,
                "dst_anchor": e.dst_anchor,
            }));
        }
    }
    Ok(json!({ "edges": out }))
}

/// Whether `caller` may see row `id` of the rows-backed skill `skill`, judged by the row's own columns;
/// `None` when `skill` is not a rows skill (the caller falls back to the stored-page rule). A row that
/// is gone from its source gives `Some(true)`: a dangling link names nothing the caller cannot see.
async fn virtual_row_readable(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    skill: &str,
    id: &str,
) -> Result<Option<bool>, JsonRpcError> {
    let Ok(Some(src)) = indexer.rows_source(skill).await else {
        return Ok(None);
    };
    let Some(row) = indexer
        .rows_get(&src, id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("neighbours rows: {e}")))?
    else {
        return Ok(Some(true));
    };
    indexer
        .may_read_instance(caller, &src.skill, &Value::Object(row.fields))
        .await
        .map(Some)
        .map_err(|e| JsonRpcError::internal(format!("neighbours acl: {e}")))
}

/// Default hop depth when the caller omits `max_hops`.
pub(super) const PROVENANCE_DEFAULT_HOPS: u32 = 5;

#[derive(Deserialize)]
pub(super) struct ProvenanceAncestryArgs {
    #[serde(alias = "from_page", alias = "from_page_id")]
    page_id: String,
    /// Target page: switches to reachability/shortest-path mode — the
    /// old `provenance_path` contract, folded in here (API review).
    #[serde(default, alias = "to_page_id")]
    to_page: Option<String>,
    /// `up` (everything this rests on) | `down` (everything derived from it).
    #[serde(default)]
    direction: Option<String>,
    /// Restrict the walk to these edge kinds; empty/absent = all.
    #[serde(default)]
    relations: Option<Vec<String>>,
    /// Hop ceiling; defaults to `PROVENANCE_DEFAULT_HOPS`, clamped server-side.
    #[serde(default)]
    max_hops: Option<u32>,
    /// RFC 3339 time-travel cut; edges from sources born after it are hidden.
    #[serde(default)]
    as_of: Option<String>,
}

pub(super) async fn tool_provenance_ancestry(
    indexer: &Indexer,
    caller: AclCaller<'_>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: ProvenanceAncestryArgs = parse_args(args, "provenance_ancestry")?;
    let dir = match a.direction.as_deref().unwrap_or("up") {
        "up" => GraphDir::Up,
        "down" => GraphDir::Down,
        other => {
            return Err(JsonRpcError::invalid_params(format!(
                "provenance_ancestry direction `{other}`; expected up|down"
            )));
        }
    };
    let relations = a.relations.unwrap_or_default();
    let rel_opt = (!relations.is_empty()).then_some(relations.as_slice());

    // `to_page` switches to the PATH question (the old `provenance_path`
    // tool, folded in): does `page_id` reach `to_page` within `max_hops`?
    // Fail-closed: a path is disclosed only if EVERY node on it is
    // readable — a single private node reports `reachable: false` with no
    // path, never confirming a connection through a hidden record.
    if let Some(to_page) = a.to_page.as_deref().filter(|t| !t.is_empty()) {
        let found = indexer
            .provenance_path(
                &a.page_id,
                to_page,
                dir,
                rel_opt,
                a.max_hops.unwrap_or(PROVENANCE_DEFAULT_HOPS),
            )
            .await
            .map_err(|e| JsonRpcError::internal(format!("provenance_ancestry path: {e}")))?;
        let none = json!({ "reachable": false, "path": [], "depth": 0 });
        let Some(p) = found else {
            return Ok(none);
        };
        for pid in &p.path {
            if !provenance_page_readable(indexer, &caller, pid).await? {
                return Ok(none);
            }
        }
        return Ok(json!({ "reachable": true, "path": p.path, "depth": p.depth }));
    }

    let hops = indexer
        .provenance_ancestry(
            &a.page_id,
            dir,
            rel_opt,
            a.max_hops.unwrap_or(PROVENANCE_DEFAULT_HOPS),
            a.as_of.as_deref(),
        )
        .await
        .map_err(|e| JsonRpcError::internal(format!("provenance_ancestry: {e}")))?;

    // ACL (always on): resolve the readability of every page touched — the
    // reached nodes AND the interior nodes of each path — then drop any hop
    // whose path crosses an owner-private instance the caller can't read
    // (fail-closed transitive visibility). The start page (path[0]) is the
    // caller's own vantage point and is not gated, mirroring `neighbours`.
    let mut readable: std::collections::HashMap<String, bool> = std::collections::HashMap::new();
    for h in &hops {
        for pid in h.path.iter().skip(1) {
            if !readable.contains_key(pid) {
                let r =
                    match indexer.expand(pid, None, None).await.map_err(|e| {
                        JsonRpcError::internal(format!("provenance_ancestry acl: {e}"))
                    })? {
                        Some(ex) if ex.page.page_kind == PageKind::Instance => indexer
                            .may_read_instance(&caller, &ex.page.skill, &ex.frontmatter)
                            .await
                            .map_err(|e| {
                                JsonRpcError::internal(format!("provenance_ancestry acl: {e}"))
                            })?,
                        _ => true,
                    };
                readable.insert(pid.clone(), r);
            }
        }
    }
    // Emit one row per node at its shallowest depth (rows arrive ordered by
    // depth), keeping only hops whose whole path (past the vantage) is
    // readable.
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for h in &hops {
        if !h
            .path
            .iter()
            .skip(1)
            .all(|p| *readable.get(p).unwrap_or(&false))
        {
            continue;
        }
        if seen.insert(h.page_id.clone()) {
            out.push(json!({
                "page_id": h.page_id,
                "skill": h.skill,
                "relation": h.relation,
                "depth": h.depth,
            }));
        }
    }
    Ok(json!({ "hops": out }))
}

/// Whether `page_id` is readable by `caller`: a non-instance / absent page
/// is not owner-gated (true); an instance goes through `may_read_instance`
/// (fail-closed). Shared by the provenance analytics ACL filters.
pub(super) async fn provenance_page_readable(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    page_id: &str,
) -> Result<bool, JsonRpcError> {
    match indexer
        .expand(page_id, None, None)
        .await
        .map_err(|e| JsonRpcError::internal(format!("provenance acl: {e}")))?
    {
        Some(ex) if ex.page.page_kind == PageKind::Instance => indexer
            .may_read_instance(caller, &ex.page.skill, &ex.frontmatter)
            .await
            .map_err(|e| JsonRpcError::internal(format!("provenance acl: {e}"))),
        _ => Ok(true),
    }
}

#[derive(Deserialize)]
pub(super) struct ProvenanceReportArgs {
    /// `drift` (decisions resting on a superseded expectation) or
    /// `abandoned` (nodes retired via supersedes/abandons).
    kind: String,
    /// Restrict to this skill; absent/empty = all.
    #[serde(default)]
    skill: Option<String>,
}

/// `provenance_report`: the corpus-wide ADR-0010 analytics, consolidated
/// from the old `expectation_drift` / `abandoned_paths` tools (API
/// review, minimalism finding 4). One normalized `{kind, rows}` shape;
/// rows touching an ACL-private page are dropped, fail-closed.
pub(super) async fn tool_provenance_report(
    indexer: &Indexer,
    caller: AclCaller<'_>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: ProvenanceReportArgs = parse_args(args, "provenance_report")?;
    let skill = a.skill.filter(|s| !s.is_empty());
    match a.kind.as_str() {
        "drift" => {
            let rows = indexer
                .expectation_drift(skill.as_deref())
                .await
                .map_err(|e| JsonRpcError::internal(format!("provenance_report: {e}")))?;
            let mut out = Vec::new();
            for r in &rows {
                let mut visible = true;
                for pid in [
                    &r.decision_page_id,
                    &r.expectation_page_id,
                    &r.superseding_page_id,
                ] {
                    if !provenance_page_readable(indexer, &caller, pid).await? {
                        visible = false;
                        break;
                    }
                }
                if visible {
                    out.push(json!({
                        "decision_page_id": r.decision_page_id,
                        "decision_skill": r.decision_skill,
                        "expectation_page_id": r.expectation_page_id,
                        "superseding_page_id": r.superseding_page_id,
                        "decided_at": r.decided_at,
                        "superseded_at": r.superseded_at,
                    }));
                }
            }
            Ok(json!({ "kind": "drift", "rows": out }))
        }
        "abandoned" => {
            let nodes = indexer
                .abandoned_paths(skill.as_deref())
                .await
                .map_err(|e| JsonRpcError::internal(format!("provenance_report: {e}")))?;
            let mut out = Vec::new();
            for n in &nodes {
                if provenance_page_readable(indexer, &caller, &n.page_id).await? {
                    out.push(json!({ "page_id": n.page_id, "skill": n.skill, "via": n.via }));
                }
            }
            Ok(json!({ "kind": "abandoned", "rows": out }))
        }
        other => Err(JsonRpcError::invalid_params(format!(
            "provenance_report kind `{other}`; expected drift|abandoned"
        ))),
    }
}

#[derive(Deserialize)]
pub(super) struct SearchArgs {
    /// Single query string (unchanged). Optional now that `queries`
    /// exists; at least one of `q` / `queries` must be present.
    #[serde(default)]
    pub(super) q: Option<String>,
    /// Multi-query variants (#217 Part 2). When supplied, each variant
    /// is embedded and run through both lanes; their ACL-filtered
    /// candidate lists are RRF-fused into one ranking before rerank.
    #[serde(default)]
    pub(super) queries: Option<Vec<String>>,
    #[serde(default = "default_k")]
    pub(super) k: usize,
    #[serde(default)]
    pub(super) page_kind: Option<String>,
    #[serde(default, alias = "skill_id")]
    pub(super) skill: Option<String>,
    /// RFC 3339 time-travel cut; blocks born after it are excluded.
    #[serde(default)]
    pub(super) as_of: Option<String>,
    /// Scenario overlay; base-only when null/absent.
    #[serde(default)]
    pub(super) scenario: Option<String>,
    /// `"block"` (default) or `"page"`.
    #[serde(default)]
    pub(super) granularity: Option<String>,
    /// Frontmatter post-filter object (see `escurel_index::filter`).
    #[serde(default)]
    pub(super) filter: Option<Value>,
    /// Restrict the search to a single page's blocks (relevance heatmap).
    #[serde(default)]
    pub(super) page_id: Option<String>,
}

pub(super) fn default_k() -> usize {
    10
}

/// Upper bound on query variants fused in one `search` call — guards
/// against an unbounded fan-out of first-stage retrievals.
pub(super) const MAX_QUERY_VARIANTS: usize = 8;

/// The de-duplicated, order-preserving list of query variants to run.
/// Falls back to the scalar `q` when `queries` is absent/empty; errors
/// when neither yields a non-empty string. Capped at
/// [`MAX_QUERY_VARIANTS`].
pub(super) fn effective_queries(a: &SearchArgs) -> Result<Vec<String>, JsonRpcError> {
    let q = a.q.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let mut variants: Vec<String> = a
        .queries
        .clone()
        .unwrap_or_default()
        .into_iter()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect();
    if q.is_some() && !variants.is_empty() {
        return Err(JsonRpcError::invalid_params(
            "search: provide either `q` or `queries`, not both",
        ));
    }
    if variants.is_empty()
        && let Some(q) = q
    {
        variants.push(q.to_owned());
    }
    if variants.is_empty() {
        return Err(JsonRpcError::invalid_params(
            "search: provide `q` or a non-empty `queries`",
        ));
    }
    // Drop duplicate phrasings so the same query can't double-weight a
    // page through RRF; preserve first-seen order.
    let mut seen = std::collections::HashSet::new();
    variants.retain(|v| seen.insert(v.clone()));
    variants.truncate(MAX_QUERY_VARIANTS);
    Ok(variants)
}

pub(crate) async fn tool_search(
    indexer: &Indexer,
    caller: AclCaller<'_>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    // The hard cut renamed the filter. `SearchArgs` ignores unknown keys, so a caller still sending
    // the removed `page_type` would silently search every page instead of the kind it asked for.
    if args.get("page_type").is_some() {
        return Err(JsonRpcError::invalid_params(
            "search: `page_type` was renamed `page_kind` (skill | instance | any)".to_owned(),
        ));
    }
    let a: SearchArgs = parse_args(args, "search")?;
    if a.k > 1000 {
        return Err(JsonRpcError::invalid_params(format!(
            "search: `k` must be an integer from 0 to 1000; got {}",
            a.k
        )));
    }
    let pt = match a.page_kind.as_deref() {
        // Searching WITHIN a skill means its instances: the skill's own page matches its name and
        // fields and used to come back as a hit (`any` still asks for both).
        None if a.skill.as_deref().is_some_and(|s| !s.is_empty()) => Some(PageKind::Instance),
        None | Some("any") => None,
        Some("skill") => Some(PageKind::Skill),
        Some("instance") => Some(PageKind::Instance),
        Some(other) => {
            return Err(JsonRpcError::invalid_params(format!(
                "search page_kind `{other}`; expected skill|instance|any"
            )));
        }
    };
    let granularity = Granularity::from_arg(a.granularity.as_deref().unwrap_or_default());
    // An empty `{}` filter is treated as "no filter".
    let filter = a.filter.as_ref().filter(|f| !is_empty_filter(f));

    // Query variants (#217 Part 2): one for a scalar `q`, or several for
    // a `queries` list. Their candidate lists are fused below.
    let variants = effective_queries(&a)?;

    // When the rerank stage is on, fetch a larger fused candidate pool
    // so the cross-encoder has more than the caller's `k` to reorder;
    // we truncate back to `k` after reranking. With rerank off this is
    // `a.k`, so the single-variant path stays byte-identical to before.
    let pool = indexer.rerank_candidate_pool(a.k);

    // The SQL-view lane is skipped when the search is restricted to skills,
    // OR when the caller set constraints the late-materialised lane does not
    // yet honor (`as_of` time-travel, `scenario` overlay, frontmatter
    // `filter`, `page_id`) — fusing unconstrained SQL hits would violate
    // them, so skip the lane (conservative + correct) until it can apply
    // the constraints.
    let constrained =
        a.as_of.is_some() || a.scenario.is_some() || filter.is_some() || a.page_id.is_some();
    let sql_lane_enabled = !matches!(pt, Some(PageKind::Skill)) && !constrained;
    let page_id = a.page_id.as_deref().filter(|s| !s.is_empty());

    // Run every variant through both lanes. INV-ACL-FUSION (spike S3):
    // EVERY lane's contribution — for EVERY variant — is ACL-filtered
    // BEFORE it enters the fusion. Deterministic ACL drops owner-private
    // hits the caller does not own (admin bypasses); skill pages are the
    // public catalogue.
    //
    // The catalogue and the caller's ACL snapshot are read ONCE per search and
    // shared by every lane and variant: per-hit / per-skill lookups each take
    // the tenant's connection and queue behind whatever holds it (lab: the async
    // runner's polling), which made a search wait once per hit, per lane, per
    // variant.
    let skills = indexer
        .list_skills()
        .await
        .map_err(|e| JsonRpcError::internal(format!("search skills: {e}")))?;
    let acl = indexer
        .acl_context(&caller, &skills)
        .await
        .map_err(|e| JsonRpcError::internal(format!("search acl: {e}")))?;
    // A skill may keep its INSTANCES out of a search that names no skill and no page
    // (`search: {hidden: true}`): every lane leaves them out, before fusion and the top-k cut,
    // and only an exact id / `exact` field value brings one back (below).
    let default_scope = escurel_index::search::is_default_scope(a.skill.as_deref(), page_id);
    let hidden: Vec<(&str, &[String])> = if default_scope {
        escurel_index::search_visibility::hidden_skills(&skills)
    } else {
        Vec::new()
    };
    let hidden_ids: Vec<&str> = hidden.iter().map(|(id, _)| *id).collect();
    // The SQL-view and rows lanes read only skills in the catalogue they are given.
    let lane_skills: std::borrow::Cow<'_, [escurel_index::SkillInfo]> = if hidden.is_empty() {
        std::borrow::Cow::Borrowed(skills.as_slice())
    } else {
        std::borrow::Cow::Owned(
            skills
                .iter()
                .filter(|s| !s.search.hidden)
                .cloned()
                .collect(),
        )
    };
    let mut lanes: Vec<Vec<escurel_index::SearchHit>> = Vec::with_capacity(variants.len() * 2);
    for q in &variants {
        let native = indexer
            .search_with(
                q,
                pool,
                pt,
                a.skill.as_deref(),
                a.as_of.as_deref(),
                a.scenario.as_deref(),
                granularity,
                filter,
                page_id,
                &hidden_ids,
            )
            .await
            .map_err(|e| JsonRpcError::internal(format!("search: {e}")))?;
        lanes.push(acl_filter_hits(indexer, &acl, &caller, native).await?);

        if sql_lane_enabled {
            let candidates = indexer
                .sql_view_search_candidates_with(q, a.skill.as_deref(), &lane_skills)
                .await
                .map_err(|e| JsonRpcError::internal(format!("search sql lane: {e}")))?;
            let sql_allowed = acl_filter_hits(indexer, &acl, &caller, candidates).await?;
            if !sql_allowed.is_empty() {
                lanes.push(sql_allowed);
            }
            // The ROWS lane: rows of `instances: rows` skills match on their key and `filterable:`
            // columns. Candidates only, ACL-filtered per row BEFORE fusion like every other lane.
            let rows = indexer
                .rows_search_candidates_with(q, a.skill.as_deref(), &lane_skills)
                .await
                .map_err(|e| JsonRpcError::internal(format!("search rows lane: {e}")))?;
            let rows_allowed = acl_filter_hits(indexer, &acl, &caller, rows).await?;
            if !rows_allowed.is_empty() {
                lanes.push(rows_allowed);
            }
        }
    }

    // A single lane (one variant, no SQL contribution) is returned verbatim
    // — the markdown-only single-query behaviour is byte-identical to before.
    // Otherwise RRF-fuse all variant × lane lists into one ranking (over the
    // wider `pool` so the rerank stage sees them all).
    let fused = if lanes.len() == 1 {
        lanes.pop().unwrap_or_default()
    } else {
        rrf_fuse_many(lanes, pool)
    };

    // Cross-encoder rerank — runs AFTER the per-lane ACL filter and RRF
    // fusion (INV-ACL-FUSION): it only reorders rows the caller may
    // already see. A no-op when rerank is disabled. Reranks against the
    // primary variant, then truncate to the caller's `k`.
    let mut final_hits = indexer
        .rerank_hits(&variants[0], fused)
        .await
        .map_err(|e| JsonRpcError::internal(format!("search rerank: {e}")))?;
    // Exact lookups of hidden instances: one bounded query, ACL-filtered like every lane
    // (INV-ACL-FUSION), ranked ahead of the fused hits. A skill-page-only search has none.
    if !hidden.is_empty() {
        let scope = escurel_index::ExactScope {
            page_kind: pt,
            as_of: a.as_of.as_deref(),
            scenario: a.scenario.as_deref(),
            filter,
        };
        let exact = indexer
            .exact_hidden_hits(&variants, &hidden, scope)
            .await
            .map_err(|e| JsonRpcError::internal(format!("search exact: {e}")))?;
        let exact = acl_filter_hits(indexer, &acl, &caller, exact).await?;
        final_hits = prepend_exact_hits(exact, final_hits);
    }
    final_hits.truncate(a.k);

    let out: Vec<Value> = final_hits
        .iter()
        .map(|h| {
            let mut hit = json!({
                "page_id": h.page_id,
                "slug": h.slug,
                "skill": h.skill,
                "page_kind": page_kind_str(h.page_kind),
                "anchor": h.anchor,
                "snippet": h.snippet,
                "score": h.score,
                "frontmatter_excerpt": h.frontmatter_excerpt,
            });
            // A cosine similarity is reported only when one was computed: `0.0` (a row or BM25-only
            // hit) and `-1.0` (an unembedded query) are "not available", not a measured relevance.
            if h.similarity.is_finite() && h.similarity > 0.0 {
                hit["similarity"] = json!(h.similarity);
            }
            hit
        })
        .collect();
    let mut result = json!({
        "hits": out,
        "granularity": granularity.as_str(),
        "retrieval_mode": indexer.retrieval_mode().as_str(),
    });
    // Skills whose rows live in a REST/MCP source are not searched (the source is not ours to scan).
    // Say so: silent emptiness reads as "no such record".
    if sql_lane_enabled {
        let mut unsearched = Vec::new();
        // `lane_skills`: a hidden skill is not searched by intent, so it is not named here either.
        for skill in lane_skills.iter() {
            if a.skill.as_deref().is_some_and(|f| f != skill.id) {
                continue;
            }
            // Only a remote `rows` skill can be one; decide from the catalogue row so a
            // search does not re-read every skill page under the connection lock.
            if skill.backend.rows.is_none() || skill.backend.remote.is_none() {
                continue;
            }
            if matches!(
                crate::remote_rows::source(indexer, &skill.id).await,
                Ok(Some(_))
            ) {
                unsearched.push(skill.id.clone());
            }
        }
        if !unsearched.is_empty() {
            result["hint"] = json!(format!(
                "search does not look inside REST/MCP-backed skills ({}): their rows live in the source \
                 system. Use list_instances on the skill (with its filterable fields) to find rows there.",
                unsearched.join(", ")
            ));
        }
    }
    Ok(result)
}

/// Put exact hits of hidden instances ahead of the fused ranking: each scores above the best
/// fused hit (so a client sorting by score keeps the order), and a page already in the ranking is
/// not listed twice.
pub(super) fn prepend_exact_hits(
    exact: Vec<escurel_index::SearchHit>,
    fused: Vec<escurel_index::SearchHit>,
) -> Vec<escurel_index::SearchHit> {
    if exact.is_empty() {
        return fused;
    }
    let top = fused.iter().map(|h| h.score).fold(0.0_f64, f64::max);
    let n = exact.len();
    let ids: std::collections::HashSet<String> = exact.iter().map(|h| h.page_id.clone()).collect();
    let mut out: Vec<escurel_index::SearchHit> = exact
        .into_iter()
        .enumerate()
        .map(|(i, mut h)| {
            h.score = top + (n - i) as f64;
            h
        })
        .collect();
    out.extend(fused.into_iter().filter(|h| !ids.contains(&h.page_id)));
    out
}

/// Apply the fail-closed per-instance read ACL to one lane's candidates,
/// preserving order. Skill-page hits are the public catalogue (never gated).
/// A SQL-view instance whose `owner_field` cannot be resolved fails closed
/// inside `may_read_instance` (deny to non-admins).
pub(super) async fn acl_filter_hits(
    indexer: &Indexer,
    acl: &escurel_index::AclContext,
    caller: &AclCaller<'_>,
    hits: Vec<escurel_index::SearchHit>,
) -> Result<Vec<escurel_index::SearchHit>, JsonRpcError> {
    let mut out = Vec::with_capacity(hits.len());
    for h in hits {
        if h.page_kind == PageKind::Instance
            && !indexer
                .may_read_instance_in(acl, caller, &h.skill, &h.frontmatter_excerpt)
                .await
                .map_err(|e| JsonRpcError::internal(format!("search acl: {e}")))?
        {
            continue;
        }
        out.push(h);
    }
    Ok(out)
}

/// Reciprocal-Rank-Fusion of N already-ACL-filtered, already-ranked lanes
/// into a page-grain top-`cap`. Each lane contributes `1/(K_RRF + rank)`
/// per page; the first lane to surface a page is its representative on a
/// collision (lanes are pushed native-before-SQL, primary-variant-first,
/// so the strongest source wins the representative). Generalises the
/// two-lane fuse to the multi-query case (#217 Part 2).
pub(super) fn rrf_fuse_many(
    lanes: Vec<Vec<escurel_index::SearchHit>>,
    cap: usize,
) -> Vec<escurel_index::SearchHit> {
    use std::collections::HashMap;
    const K_RRF: f64 = 60.0;
    let mut scores: HashMap<String, f64> = HashMap::new();
    let mut rep: HashMap<String, escurel_index::SearchHit> = HashMap::new();
    for lane in lanes {
        for (rank, h) in lane.into_iter().enumerate() {
            *scores.entry(h.page_id.clone()).or_insert(0.0) += 1.0 / (K_RRF + (rank as f64) + 1.0);
            rep.entry(h.page_id.clone()).or_insert(h);
        }
    }
    let mut fused: Vec<escurel_index::SearchHit> = rep
        .into_values()
        .map(|mut h| {
            h.score = scores[&h.page_id];
            h
        })
        .collect();
    fused.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.page_id.cmp(&b.page_id))
    });
    fused.truncate(cap);
    fused
}

/// True for `null` or an empty `{}` filter object — both mean "no
/// post-filter", so we skip the work and the `Some`/`None` plumbing.
pub(super) fn is_empty_filter(f: &Value) -> bool {
    f.is_null() || f.as_object().is_some_and(serde_json::Map::is_empty)
}

#[derive(Deserialize)]
pub(super) struct QueryInstanceArgs {
    /// The query page: a bare id, `query::id`, or its `[[query::id]]`
    /// wikilink. `ref` is the documented key; `query_id` is accepted as an
    /// alias (the retired `run_stored_query`'s spelling — kept so its
    /// migrating callers bind).
    #[serde(rename = "ref", alias = "query_id")]
    query_ref: String,
    #[serde(default)]
    params: serde_json::Map<String, Value>,
    /// Read a scenario overlay instead of the base timeline (#512 §5), the
    /// same parameter `expand` / `resolve` / `neighbours` / `search` /
    /// `list_instances` already take. Only a corpus traversal reads it — a
    /// `sql_view` query targets an external table, which has no overlay.
    #[serde(default)]
    scenario: Option<String>,
}

/// Normalise a query reference to the bare slug the indexer expects:
/// `[[query::sales]]` / `query::sales` / `sales` all become `sales`.
pub(super) fn normalize_query_ref(raw: &str) -> String {
    let s = raw.trim();
    let s = s.strip_prefix("[[").unwrap_or(s);
    let s = s.strip_suffix("]]").unwrap_or(s);
    s.strip_prefix("query::").unwrap_or(s).to_owned()
}

/// A `query_instance` failure: the caller's mistakes (unknown query, wrong parameters, not allowed)
/// are worded refusals an agent can act on; only the rest is an internal error.
fn query_err(e: escurel_index::QueryError) -> JsonRpcError {
    use escurel_index::QueryError as Q;
    match &e {
        Q::NotFound { .. } | Q::TargetNotFound { .. } => JsonRpcError::domain(
            "query_not_found",
            "ref",
            e.to_string(),
            Some("`search` with `skill: query` finds the authored query pages"),
        ),
        Q::WrongType { .. } | Q::TargetNotSqlView { .. } => JsonRpcError::domain(
            "query_not_runnable",
            "ref",
            e.to_string(),
            Some("`ref` must name a page of the `query` skill whose target is a sql_view instance"),
        ),
        Q::MissingParam { .. } | Q::UnknownParam { .. } => JsonRpcError::domain(
            "invalid_query_params",
            "params",
            e.to_string(),
            Some("`expand` the query page to see the parameters it declares"),
        ),
        Q::Forbidden { .. } => JsonRpcError::domain("forbidden", "ref", e.to_string(), None),
        Q::SqlNotAllowed { .. } => JsonRpcError::domain(
            "sql_not_allowed",
            "ref",
            e.to_string(),
            Some(
                "a query page may read only {{target}}, its own CTEs and range / generate_series / \
                 unnest; rewrite it over its target",
            ),
        ),
        _ => JsonRpcError::internal(format!("query_instance: {e}")),
    }
}

pub(super) async fn tool_query_instance(
    indexer: &Indexer,
    caller: AclCaller<'_>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: QueryInstanceArgs = parse_args(args, "query_instance")?;
    let query_id = normalize_query_ref(&a.query_ref);
    let out = indexer
        .query_instance(&query_id, &a.params, a.scenario.as_deref(), &caller)
        .await
        .map_err(query_err)?;
    Ok(json!({
        "rows": out.rows,
        "schema": out.schema.iter().map(|c| json!({
            "name": c.name,
            "type": c.type_name,
        })).collect::<Vec<_>>(),
        "truncated": out.truncated,
    }))
}

#[derive(Deserialize)]
pub(super) struct ValidateArgs {
    content: String,
    #[serde(default)]
    as_page_id: Option<String>,
}

pub(super) async fn tool_validate(indexer: &Indexer, args: Value) -> Result<Value, JsonRpcError> {
    let a: ValidateArgs = parse_args(args, "validate")?;
    let issues = indexer
        .validate(a.as_page_id.as_deref(), &a.content)
        .await
        .map_err(|e| JsonRpcError::internal(format!("validate: {e}")))?;
    // What a write at that id would refuse, which no look at the content alone can see.
    let place = match a.as_page_id.as_deref() {
        Some(page_id) => indexer
            .skill_place_refusal(page_id, &a.content, None)
            .await
            .map_err(|e| JsonRpcError::internal(format!("validate: {e}")))?,
        None => None,
    };
    // `ok` is false iff any issue is error-severity, mirroring the
    // documented ValidateResponse contract (warnings/infos don't fail
    // a draft). The wire carries both `ok` and the full issue list.
    let ok = place.is_none() && !issues.iter().any(|i| i.severity == Severity::Error);
    let mut issues: Vec<Value> = issues.iter().map(issue_to_json).collect();
    if let Some(reason) = place {
        let refused = super::tools_write::skill_defined_elsewhere(reason);
        issues.extend(refused["issues"].as_array().into_iter().flatten().cloned());
    }
    Ok(json!({ "ok": ok, "issues": issues }))
}

/// Map a domain [`Issue`] to the MCP JSON shape from
/// `docs/spec/protocol.md §Issue`.
pub(super) fn issue_to_json(issue: &Issue) -> Value {
    let mut obj = json!({
        "severity": issue.severity.as_str(),
        "code": issue.code,
        "location": issue.location,
        "message": issue.message,
    });
    if let Some(f) = &issue.family {
        obj["family"] = json!(f);
    }
    if let Some(s) = &issue.suggestion {
        obj["suggestion"] = json!(s);
    }
    obj
}

#[cfg(test)]
mod exact_hit_tests {
    use super::prepend_exact_hits;
    use escurel_index::SearchHit;
    use escurel_md::PageKind;

    fn hit(page_id: &str, score: f64) -> SearchHit {
        SearchHit {
            page_id: page_id.to_owned(),
            slug: None,
            skill: "s".to_owned(),
            page_kind: PageKind::Instance,
            anchor: None,
            snippet: String::new(),
            score,
            similarity: 0.0,
            frontmatter_excerpt: serde_json::Value::Null,
        }
    }

    #[test]
    fn exact_hits_come_first_score_highest_and_are_not_repeated() {
        let out = prepend_exact_hits(
            vec![hit("x", 0.0), hit("y", 0.0)],
            vec![hit("a", 3.5), hit("y", 1.0), hit("b", 0.5)],
        );
        let ids: Vec<&str> = out.iter().map(|h| h.page_id.as_str()).collect();
        assert_eq!(ids, ["x", "y", "a", "b"]);
        assert!(out[0].score > out[1].score && out[1].score > out[2].score);
        // Nothing exact: the fused ranking is returned untouched.
        let out = prepend_exact_hits(Vec::new(), vec![hit("a", 0.2)]);
        assert_eq!(out.len(), 1);
        assert!((out[0].score - 0.2).abs() < f64::EPSILON);
    }
}
