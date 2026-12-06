//! Branches: `create_branch`, `list_branches`, `merge_branch`,
//! `abandon_branch` — and the write context that makes them safe (#512).
//!
//! escurel already read `base ∪ overlay` with a per-slug override, which is a
//! branch VIEW. These are the parts that make it a branch:
//!
//! - a **registry**, so a branch has an author, a base and a decidable
//!   status rather than being a string somebody typed into frontmatter;
//! - the branch as a property of the **WRITE**, not of the page. This is the
//!   dangerous one the issue singles out: an agent "working on branch B" had
//!   to remember to stamp `scenario: B` into every page it wrote, and ONE
//!   forgotten stamp wrote to production. Now the write names its branch out
//!   of band, the server derives the overlay page id and stamps the scenario,
//!   and the agent cannot get it wrong because it never types it;
//! - **tombstones**, so a branch can say "this was wrong, remove it";
//! - a **merge verb**, so a branch can land — through the same three-way
//!   merge `update_page` already performs, not a second one.
//!
//! The merge is all-or-nothing, and for the same reason a changeset is: a
//! branch that lands half its pages leaves the corpus in a state nobody
//! authored. Every member is pre-checked before anything is written.

use super::*;

/// The filename-safe form of a branch name. Not injective (`a/b` and `a-b` both give `a-b`), which is why
/// `create_branch` refuses a name whose slug another branch already uses.
fn branch_slug(branch: &str) -> String {
    branch
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect()
}

/// Derive the overlay page id a branch write lands on.
///
/// `markdown/instances/note/alpha.md` + `wip` →
/// `markdown/instances/note/alpha@wip.md`. The base and its overlay are two
/// files sharing one slug, which is exactly what the scenario read model
/// expects — and deriving it here is what keeps the branch out of the
/// caller's hands.
///
/// The branch name is sanitised into the filename: a name with a `/`
/// (`agent/inbox-scan`, the issue's own example) must not become a directory.
#[must_use]
pub(super) fn overlay_page_id(page_id: &str, branch: &str) -> String {
    let slug_safe = branch_slug(branch);
    match page_id.rsplit_once('.') {
        Some((stem, ext)) => format!("{stem}@{slug_safe}.{ext}"),
        None => format!("{page_id}@{slug_safe}"),
    }
}

/// Stamp `scenario: <branch>` into a document's frontmatter, replacing any
/// value the caller supplied.
///
/// Server-owned, like `captured_by` and `last_written_by`: a caller who could
/// choose the scenario could write into somebody else's branch, and a caller
/// who could omit it would write to the base.
#[must_use]
pub(super) fn stamp_scenario(content: &str, branch: &str) -> String {
    // Unparseable content is refused by validation further down; leave it
    // untouched rather than guessing where its frontmatter ends.
    escurel_md::set_frontmatter_str(content, "scenario", Some(branch))
        .unwrap_or_else(|_| content.to_owned())
}

/// Record the version a branch forks `base_page_id` from: the base twin's CRDT version now, kept by the branch's
/// FIRST write to the page (a later write must not move it). A page with no base twin, or a gateway without a
/// CRDT backend, records nothing and merges against the branch-wide `base_version` as before.
pub(super) async fn record_fork_point(
    state: &crate::server::AppState,
    indexer: &Indexer,
    branch: &str,
    base_page_id: &str,
) -> Result<(), JsonRpcError> {
    let Some(backend) = state.crdt_backend.as_ref() else {
        return Ok(());
    };
    let has_base = indexer
        .read_page_markdown(base_page_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("branch fork point: {e}")))?
        .is_some();
    if !has_base {
        return Ok(());
    }
    let hlc = u64::try_from(backend.max_hlc(base_page_id).await.unwrap_or(0)).unwrap_or(0);
    indexer
        .record_branch_page_base(branch, base_page_id, Version::from_op_count(hlc).as_str())
        .await
        .map_err(|e| JsonRpcError::internal(format!("branch fork point: {e}")))
}

/// Resolve a named branch that is open, or the refusal that stops the write.
///
/// A write naming a branch that was never opened is REFUSED rather than
/// silently creating one: a typo must not conjure an isolated workspace
/// nobody knows about, which is the failure the registry exists to prevent.
pub(super) async fn require_open_branch(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    name: &str,
) -> Result<Result<escurel_index::BranchInfo, Value>, JsonRpcError> {
    // A branch is its author's workspace (the listing scopes the same way; admin sees all): nobody
    // else writes into it, merges it or abandons it. Someone else's branch answers exactly like a name
    // that does not exist, so a name probe learns nothing.
    let may = |b: &escurel_index::BranchInfo| caller.is_admin || b.author == caller.subject;
    let found = indexer
        .get_branch(name)
        .await
        .map_err(|e| JsonRpcError::internal(format!("branch: {e}")))?
        .filter(|b| may(b));
    let Some(branch) = found else {
        return Ok(Err(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "unknown_branch",
                "location": "branch",
                "message": format!(
                    "no branch `{name}` — open one with `create_branch` first; a write \
                     naming an unknown branch is refused rather than creating one"
                ),
            }],
        })));
    };
    if branch.status != "open" {
        return Ok(Err(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "already_decided",
                "location": "branch",
                "message": format!(
                    "branch `{name}` was already {} by `{}`; an abandoned or merged \
                     workspace must not keep accumulating work",
                    branch.status, branch.decided_by
                ),
            }],
        })));
    }
    Ok(Ok(branch))
}

#[derive(Deserialize)]
pub(super) struct CreateBranchArgs {
    name: String,
}

#[derive(Deserialize)]
pub(super) struct DecideBranchArgs {
    name: String,
    #[serde(default)]
    reason: String,
    /// The human who decided, when an admin or a built-in service credential merges for them (as
    /// `promote_draft`'s `decided_by`). A service credential must name one.
    #[serde(default)]
    decided_by: Option<String>,
}

/// Open an isolated workspace.
pub(super) async fn tool_create_branch(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: CreateBranchArgs = parse_args(args, "create_branch")?;
    let name = a.name.trim();
    if name.is_empty() {
        return Err(JsonRpcError::invalid_params(
            "create_branch: `name` is required — a branch is identified by it".to_owned(),
        ));
    }

    // The corpus state the branch forks from. A merge asks "did the base twin
    // move since the branch started?", and answering that from the branch's
    // own pages would mean trusting whatever the branch contains.
    let base_version = match state.crdt_backend.as_ref() {
        Some(backend) => {
            let hlc = u64::try_from(backend.max_hlc("").await.unwrap_or(0)).unwrap_or(0);
            format!("v{hlc}")
        }
        // No CRDT backend: record the wall clock instead of a version that
        // does not exist. It is not comparable, and the merge says so rather
        // than pretending a `v0` means anything.
        None => format!(
            "t{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0)
        ),
    };

    // Two names that sanitise to one overlay file would write into the same page: refuse the later one.
    let slug = branch_slug(name);
    let taken = indexer
        .list_branches()
        .await
        .map_err(|e| JsonRpcError::internal(format!("create_branch: {e}")))?
        .into_iter()
        .find(|b| b.name != name && branch_slug(&b.name) == slug);
    if let Some(other) = taken {
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "name_collision",
                "location": "name",
                "message": format!(
                    "branch `{name}` would write to the same overlay files as branch `{}` (both map to `@{slug}`) \
                     — pick a name that differs after `/` and similar characters become `-`",
                    other.name
                ),
            }],
        }));
    }

    // Who an agent author acts for (as on drafts): the minter is an author of the branch too.
    let requested_by =
        crate::mcp::tools_drafts::requester_of_run(indexer, &caller, "create_branch").await?;
    match indexer
        .create_branch(
            name,
            caller.subject,
            &base_version,
            crate::mcp::tools_drafts::minter_of(&caller).as_deref(),
            requested_by.as_deref(),
        )
        .await
        .map_err(|e| JsonRpcError::internal(format!("create_branch: {e}")))?
    {
        Some(branch) => Ok(json!({ "ok": true, "branch": branch_to_json(&branch) })),
        None => Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "already_exists",
                "location": "name",
                "message": format!(
                    "branch `{name}` already exists — joining somebody else's workspace \
                     by accident is what a named registry exists to prevent"
                ),
            }],
        })),
    }
}

/// Every branch, newest first — including decided ones.
#[derive(serde::Deserialize, Default)]
struct ListBranchesArgs {
    #[serde(default)]
    limit: Option<usize>,
    #[serde(default)]
    cursor: Option<String>,
}

pub(super) async fn tool_list_branches(
    indexer: &Indexer,
    caller: AclCaller<'_>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: ListBranchesArgs = super::parse_args(args, "list_branches")?;
    let branches = indexer
        .list_branches()
        .await
        .map_err(|e| JsonRpcError::internal(format!("list_branches: {e}")))?;

    // Scope to the caller's own workspaces.
    //
    // This took `_caller` — underscore-prefixed, deliberately unused — and
    // returned the whole registry to anyone. The names are the disclosure:
    // by this codebase's own convention a branch is called something like
    // `agent/acme-renegotiation`, so the listing said what every other agent
    // was working on, and on whose records, without reading a page.
    //
    // `author` is recorded at creation and is the same scope the draft queue
    // uses. Admin sees everything, as everywhere.
    let visible: Vec<&escurel_index::BranchInfo> = branches
        .iter()
        .filter(|b| caller.is_admin || b.author == caller.subject)
        .collect();

    // Newest first by creation time (the name breaks ties), then the page.
    let (page, next) = super::tools_drafts::page_newest_first(
        &format!("branches:{}", indexer.tenant()),
        visible,
        |b| format!("{}|{}", b.created_at, b.name),
        a.limit,
        a.cursor.as_deref(),
    )?;
    let mut out = json!({
        "branches": page.into_iter().map(branch_to_json).collect::<Vec<_>>(),
    });
    if let Some(c) = next {
        out["next_cursor"] = json!(c);
    }
    Ok(out)
}

fn branch_to_json(b: &escurel_index::BranchInfo) -> Value {
    json!({
        "name": b.name,
        "base_version": b.base_version,
        "author": b.author,
        "status": b.status,
        "reason": b.reason,
        "decided_by": b.decided_by,
        "created_at": b.created_at,
        "minted_by": b.minted_by,
        "requested_by": b.requested_by,
    })
}

/// Land a branch onto the base timeline.
///
/// All-or-nothing by pre-flight, exactly like `promote_changeset`: every page
/// the branch carries is checked first, and a single member that could not
/// land blocks the whole merge. A branch that landed half its pages would
/// leave the corpus in a state nobody authored — and unlike a changeset, a
/// branch may be hours of work, so the half-landed state would be much harder
/// to reason back out of.
///
/// Each member goes through the ORDINARY write path (`update_page` /
/// `delete_page`) so the layer, backend, curator and validation guards, the
/// CAS, the lake publish and the provenance stamp all apply. The merge is not
/// a second write path, and it introduces no second merge algorithm: a base
/// twin that moved is handled by the three-way merge `update_page` already
/// performs.
pub(super) async fn tool_merge_branch(
    state: &crate::server::AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: DecideBranchArgs = parse_args(args, "merge_branch")?;
    let branch = match require_open_branch(indexer, &caller, &a.name).await? {
        Ok(b) => b,
        Err(refusal) => return Ok(refusal),
    };

    let pages = indexer
        .branch_pages(&branch.name)
        .await
        .map_err(|e| JsonRpcError::internal(format!("merge_branch: {e}")))?;
    if pages.is_empty() {
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "empty_branch",
                "location": "name",
                "message": format!("branch `{}` carries no pages; nothing to merge", branch.name),
            }],
        }));
    }

    // A merge lands the branch's bytes on the BASE timeline through the ungated write below, so it is
    // the way round the autonomy gate: a machine's branch write is only a view, but merging it is a
    // direct write. A machine may not merge a branch that touches a review skill (or a skill page);
    // a person merges it, which is the review.
    if crate::mcp::tools_write::is_machine_caller(&caller) {
        for page in &pages {
            // The page the merge would WRITE: the base twin when there is one, else the id the overlay
            // strips back to. A skill page (an edit of one, or a brand-new one) must be judged as a skill
            // page, not as an instance that happens to share its name.
            let target = match indexer
                .base_twin(&page.skill, &page.slug)
                .await
                .map_err(|e| JsonRpcError::internal(format!("merge_branch: {e}")))?
            {
                Some(base) => base,
                None => base_page_id(&page.page_id, &branch.name),
            };
            if let Some(refused) =
                crate::mcp::tools_write::refuse_machine_removal(indexer, &caller, &target, "merge")
                    .await?
            {
                return Ok(refused);
            }
        }
    }

    // ── Pre-flight. Nothing is written until every member could be. ──
    let mut issues = Vec::new();
    let mut plan = Vec::new();
    for page in &pages {
        let base_twin = indexer
            .base_twin(&page.skill, &page.slug)
            .await
            .map_err(|e| JsonRpcError::internal(format!("merge_branch: {e}")))?;
        // The version this page forked from: its own fork point when the branch recorded one, else the
        // branch-wide value (a page created on the branch, or a branch from before fork points existed).
        let fork_version = match &base_twin {
            Some(base) => indexer
                .branch_page_base(&branch.name, base)
                .await
                .map_err(|e| JsonRpcError::internal(format!("merge_branch: {e}")))?,
            None => None,
        };
        if page.deleted {
            // A tombstone needs something to remove. A branch that deleted a
            // slug the base never had is not a conflict — it is a no-op, and
            // saying so beats refusing the whole merge over it.
            //
            // A tombstone of a page the base EDITED since the fork is a conflict: landing it would silently
            // destroy the newer edit. (No recorded fork point: the branch predates fork points, so the
            // tombstone lands as it always did.)
            if let (Some(base), Some(forked), Some(backend)) =
                (&base_twin, &fork_version, state.crdt_backend.as_ref())
            {
                let head_hlc = u64::try_from(backend.max_hlc(base).await.unwrap_or(0)).unwrap_or(0);
                let head = Version::from_op_count(head_hlc);
                if head.as_str() != forked {
                    issues.push(json!({
                        "severity": "error",
                        "code": "conflict",
                        "location": base,
                        "message": format!(
                            "branch `{}` deletes `{base}`, but the base edited it since the fork \
                             ({forked} -> {}); deleting it now would destroy that newer edit; \
                             nothing in the branch lands",
                            branch.name,
                            head.as_str()
                        ),
                    }));
                    continue;
                }
            }
            if let Some(base) = &base_twin {
                // Deleting a skill removes its authority keys: refused before anything lands.
                crate::mcp::tools_write::skill_authority_refusal(
                    indexer, &caller, write_acl, base, None,
                )
                .await?;
                // And deleting a skill page is a skill-page write (`ESCUREL_SKILL_ADMIN_GROUPS`).
                let stored = indexer
                    .read_page_markdown(base)
                    .await
                    .map_err(|e| JsonRpcError::internal(format!("merge_branch: {e}")))?
                    .unwrap_or_default();
                if let Some(issue) = crate::mcp::tools_write::skill_page_batch_issue(
                    indexer, &caller, write_acl, base, &stored,
                )
                .await?
                {
                    issues.push(issue);
                    continue;
                }
            }
            plan.push((page.clone(), base_twin, None, String::new()));
            continue;
        }
        let content = indexer
            .read_page_markdown(&page.page_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("merge_branch: {e}")))?;
        let Some(content) = content else {
            issues.push(json!({
                "severity": "error",
                "code": "conflict",
                "location": page.page_id,
                "message": format!(
                    "branch page `{}` has no stored markdown; the branch cannot land",
                    page.page_id
                ),
            }));
            continue;
        };
        // The content that lands on the base is the branch's content with the
        // scenario stamp REMOVED — a merged page belongs to the base
        // timeline, and a `scenario:` left on it would make it an overlay of
        // itself.
        let landed = strip_scenario(&content);
        // A member that changes a skill's authority keys refuses the merge before anything lands;
        // each write re-judges it under the gate, on the merged bytes.
        let target = base_twin
            .clone()
            .unwrap_or_else(|| base_page_id(&page.page_id, &branch.name));
        crate::mcp::tools_write::skill_authority_refusal(
            indexer,
            &caller,
            write_acl,
            &target,
            Some(&landed),
        )
        .await?;
        // A skill page the merger may not write refuses the merge before anything lands.
        if let Some(issue) = crate::mcp::tools_write::skill_page_batch_issue(
            indexer, &caller, write_acl, &target, &landed,
        )
        .await?
        {
            issues.push(issue);
            continue;
        }
        let validation = indexer
            .validate(base_twin.as_deref(), &landed)
            .await
            .map_err(|e| JsonRpcError::internal(format!("merge_branch validate: {e}")))?;
        for issue in crate::mcp::tools_write::blocking_issues(state, &validation) {
            issues.push(crate::mcp::tools_read::issue_to_json(issue));
        }

        // **Did the base twin move since the branch forked, and can the two
        // be reconciled?** (#512 §4.) This is the question a merge exists to
        // ask, and it is asked HERE — before anything is written — because a
        // branch may be hours of work and a half-landed one is far harder to
        // reason back out of than a half-landed changeset.
        //
        // The answer comes from the merge that already ships: base twin
        // unchanged → land; moved with disjoint frontmatter keys →
        // three-way merge; the same key on both sides, or an unparseable
        // result → conflict. No second merge algorithm.
        let page_fork = fork_version
            .clone()
            .unwrap_or_else(|| branch.base_version.clone());
        if let (Some(base), Some(backend)) = (&base_twin, state.crdt_backend.as_ref())
            && page_fork.starts_with('v')
        {
            let head_hlc = u64::try_from(backend.max_hlc(base).await.unwrap_or(0)).unwrap_or(0);
            let head = Version::from_op_count(head_hlc);
            if head.as_str() != page_fork
                && crate::mcp::tools_write::try_auto_merge(backend, base, &page_fork, &landed)
                    .await
                    .is_none()
            {
                issues.push(json!({
                    "severity": "error",
                    "code": "conflict",
                    "location": base,
                    "message": format!(
                        "`{base}` moved since branch `{}` forked at {} (head is {}) and the \
                         edits could not be auto-merged; nothing in the branch lands",
                        branch.name,
                        page_fork,
                        head.as_str()
                    ),
                }));
                continue;
            }
        }
        plan.push((page.clone(), base_twin, Some(landed), page_fork));
    }
    if !issues.is_empty() {
        return Ok(json!({ "ok": false, "name": branch.name, "issues": issues }));
    }
    // Separation of duties, as for drafts, after the pre-flight (so a caller who may not make a write hears
    // that first) and before anything lands: the merge into trunk is another person's (an admin's) decision,
    // never the author's — under any of the author's subjects (`same_person`).
    let decided_by =
        crate::mcp::tools_drafts::decided_by_or_caller(a.decided_by.as_deref(), &caller)?;
    if crate::mcp::tools_drafts::service_needs_human(&caller, &decided_by) {
        return Ok(crate::mcp::tools_drafts::service_needs_human_refusal(
            &branch.name,
        ));
    }
    if crate::mcp::tools_drafts::self_review(
        &caller,
        &decided_by,
        &branch.author,
        &[branch.minted_by.as_deref(), branch.requested_by.as_deref()],
    ) {
        let mut refusal = crate::mcp::tools_drafts::self_review_refusal(&branch.name);
        refusal["issues"][0]["location"] = json!("name");
        return Ok(refusal);
    }

    // A tombstone of a page mirrored to a remote store would be a
    // `delete_page`, which is not on the mirror's write sequence yet: refused
    // here, before anything lands, rather than after the branch's edits did.
    for (_, base_twin, landed, _) in &plan {
        if landed.is_none()
            && let Some(base) = base_twin
        {
            crate::mcp::tools_write::refuse_mirrored(state, "merge_branch", &[base])?;
        }
    }

    // ── Apply. ──
    let mut results = Vec::new();
    for (page, base_twin, landed, page_fork) in plan {
        let target = base_twin
            .clone()
            .unwrap_or_else(|| base_page_id(&page.page_id, &branch.name));
        let out = match landed {
            Some(content) => {
                // `base_version` travels so the write takes the SAME merge
                // path pre-flight just simulated — including ADR-0008's
                // re-run of the write guards on the merged artifact.
                let mut args = json!({ "page_id": target, "content": content });
                if base_twin.is_some() && page_fork.starts_with('v') {
                    args["base_version"] = json!(page_fork);
                } else if crate::mirror_write::mirror_for(state, &target).is_some() {
                    // A mirrored page is written against a base. The branch's
                    // fork point is used where it records one (the
                    // `base_version` above). A page the branch creates (no
                    // base twin) is a create: `""`, so a page someone made
                    // meanwhile conflicts instead of being overwritten.
                    // Otherwise no fork point is recorded (no CRDT backend):
                    // the merge is based on the page as it stands now, read
                    // outside the gate, which is what a merge always wrote
                    // (`docs/spec/storage.md` §"Store proposals").
                    let head = match &base_twin {
                        None => None,
                        Some(_) => indexer.read_page_markdown(&target).await.map_err(|e| {
                            JsonRpcError::internal(format!("merge_branch head: {e}"))
                        })?,
                    };
                    args["base_sha256"] = json!(
                        head.as_deref()
                            .map(escurel_index::drafts::content_hash)
                            .unwrap_or_default()
                    );
                }
                crate::mcp::tools_write::tool_update_page_batch_judged(
                    state, indexer, caller, write_acl, args,
                )
                .await?
            }
            None => match &base_twin {
                Some(base) => {
                    crate::mcp::tools_write::tool_delete_page(
                        state,
                        indexer,
                        caller,
                        write_acl,
                        json!({ "page_id": base }),
                    )
                    .await?
                }
                // A tombstone for a slug the base never had: nothing to do,
                // and reported as such rather than as a failure.
                None => json!({ "ok": true, "no_op": true }),
            },
        };
        let landed_ok = out.get("ok").and_then(Value::as_bool) != Some(false);
        results.push(json!({
            "page_id": page.page_id,
            "target": target,
            "deleted": page.deleted,
            "ok": landed_ok,
        }));
        if !landed_ok {
            // Pre-flight said every member could land, so this is a race or
            // an I/O fault. Stop rather than pressing on; the members already
            // landed stay landed, and the branch stays OPEN so a re-run
            // completes it.
            tracing::warn!(
                branch = %branch.name,
                page_id = %page.page_id,
                outcome = %out,
                "merge_branch: a pre-flighted page refused mid-apply; stopping. \
                 Re-running the merge completes it."
            );
            return Ok(json!({
                "ok": false,
                "name": branch.name,
                "partial": true,
                "results": results,
                "issues": out.get("issues").cloned().unwrap_or(json!([])),
            }));
        }
    }

    indexer
        .close_branch(&branch.name, "merged", &decided_by, "")
        .await
        .map_err(|e| JsonRpcError::internal(format!("merge_branch close: {e}")))?;

    Ok(json!({
        "ok": true,
        "name": branch.name,
        "decided_by": decided_by,
        "results": results,
    }))
}

/// Close a branch without landing anything.
pub(super) async fn tool_abandon_branch(
    indexer: &Indexer,
    caller: AclCaller<'_>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: DecideBranchArgs = parse_args(args, "abandon_branch")?;
    match require_open_branch(indexer, &caller, &a.name).await? {
        Ok(_) => {}
        Err(refusal) => return Ok(refusal),
    }
    indexer
        .close_branch(&a.name, "abandoned", caller.subject, &a.reason)
        .await
        .map_err(|e| JsonRpcError::internal(format!("abandon_branch: {e}")))?;
    // The overlay pages are deliberately LEFT in place: they are the record
    // of what was proposed, they are invisible to the base timeline, and
    // deleting them would destroy the only evidence of an abandoned run.
    Ok(json!({
        "ok": true,
        "name": a.name,
        "decided_by": caller.subject,
        "reason": a.reason,
    }))
}

/// The base page id an overlay corresponds to — the inverse of
/// [`overlay_page_id`], used only when the base twin does not exist yet (the
/// branch CREATED the page).
fn base_page_id(overlay: &str, branch: &str) -> String {
    let slug_safe: String = branch
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect();
    overlay.replace(&format!("@{slug_safe}"), "")
}

/// Remove `scenario:` from a document's frontmatter.
///
/// A merged page belongs to the base timeline; a `scenario:` left on it would
/// make it an overlay of itself, invisible to every base read.
fn strip_scenario(content: &str) -> String {
    escurel_md::set_frontmatter_str(content, "scenario", None)
        .unwrap_or_else(|_| content.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_overlay_page_id_is_the_base_one_with_the_branch_appended() {
        assert_eq!(
            overlay_page_id("markdown/instances/note/alpha.md", "wip"),
            "markdown/instances/note/alpha@wip.md"
        );
        // A branch name with a slash is the issue's own example
        // (`agent/inbox-scan`) and must NOT become a directory.
        assert_eq!(
            overlay_page_id("markdown/instances/note/alpha.md", "agent/inbox-scan"),
            "markdown/instances/note/alpha@agent-inbox-scan.md"
        );
        assert_eq!(
            base_page_id("markdown/instances/note/alpha@wip.md", "wip"),
            "markdown/instances/note/alpha.md"
        );
    }

    #[test]
    fn the_scenario_stamp_is_server_owned_in_both_directions() {
        let doc = "---\nkind: instance\nskill: note\nid: a\n---\n# a\nbody\n";
        let stamped = stamp_scenario(doc, "wip");
        let fm = escurel_md::parse(&stamped)
            .expect("parses")
            .frontmatter
            .fields;
        assert_eq!(
            fm.get("scenario").and_then(escurel_md::YamlValue::as_str),
            Some("wip")
        );
        assert!(stamped.contains("body"), "the body survives: {stamped}");

        // A caller-supplied scenario is REPLACED, not honoured: choosing it
        // would mean writing into somebody else's branch.
        let forged = "---\nkind: instance\nskill: note\nid: a\nscenario: theirs\n---\n# a\n";
        let fm = escurel_md::parse(&stamp_scenario(forged, "mine"))
            .expect("parses")
            .frontmatter
            .fields;
        assert_eq!(
            fm.get("scenario").and_then(escurel_md::YamlValue::as_str),
            Some("mine")
        );

        // And stripping is the exact inverse: a merged page must not be an
        // overlay of itself.
        let merged = strip_scenario(&stamp_scenario(doc, "wip"));
        let fm = escurel_md::parse(&merged)
            .expect("parses")
            .frontmatter
            .fields;
        assert!(fm.get("scenario").is_none(), "{merged}");
        assert!(merged.contains("body"));
    }
}
