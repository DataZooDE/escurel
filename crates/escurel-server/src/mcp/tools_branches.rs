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

/// A base-page fork point sampled atomically under `update_page_gate` and persisted only after the
/// branch write succeeds.
pub(super) struct SampledForkPoint {
    pub branch: String,
    pub base_page_id: String,
    pub base_version: String,
    pub base_sha256: String,
    pub head_markdown: Option<String>,
}

/// Whether `branch` already holds a member at `overlay_page_id` (in the lane or in `pages`,
/// including tombstones). When true and no `branch_page_bases` row exists, the member is a legacy
/// pre-upgrade overlay whose original ancestor is unknown — we MUST NOT fabricate a fork point
/// from the current base page.
pub(super) async fn branch_already_holds_member(
    indexer: &Indexer,
    branch: &str,
    overlay_page_id: &str,
    skill: Option<&str>,
    slug: Option<&str>,
) -> Result<bool, JsonRpcError> {
    if indexer
        .read_page_markdown(overlay_page_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("branch member check: {e}")))?
        .is_some()
    {
        return Ok(true);
    }
    indexer
        .branch_has_member(branch, overlay_page_id, skill, slug)
        .await
        .map_err(|e| JsonRpcError::internal(format!("branch member check: {e}")))
}

/// Sample the base page's current CRDT version (when active and the page exists) and content
/// SHA-256 (`""` when no page exists yet). Must be called while holding `state.update_page_gate`
/// so `base_version` and `base_sha256` describe the exact same base state.
pub(super) async fn sample_fork_point(
    state: &crate::server::AppState,
    indexer: &Indexer,
    branch: &str,
    base_page_id: &str,
) -> Result<SampledForkPoint, JsonRpcError> {
    let head_markdown = indexer
        .read_page_markdown(base_page_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("branch fork point: {e}")))?;
    let base_sha256 = head_markdown
        .as_deref()
        .map(escurel_index::drafts::content_hash)
        .unwrap_or_default();
    let base_version = match (state.crdt_backend.as_ref(), head_markdown.is_some()) {
        (Some(backend), true) => {
            let hlc = u64::try_from(backend.max_hlc(base_page_id).await.unwrap_or(0)).unwrap_or(0);
            Version::from_op_count(hlc).as_str().to_owned()
        }
        _ => String::new(),
    };
    Ok(SampledForkPoint {
        branch: branch.to_owned(),
        base_page_id: base_page_id.to_owned(),
        base_version,
        base_sha256,
        head_markdown,
    })
}

/// Persist a previously sampled fork point (first write wins via `ON CONFLICT DO NOTHING`).
pub(super) async fn persist_fork_point(
    indexer: &Indexer,
    sampled: &SampledForkPoint,
) -> Result<(), JsonRpcError> {
    indexer
        .record_branch_page_base(
            &sampled.branch,
            &sampled.base_page_id,
            &sampled.base_version,
            &sampled.base_sha256,
        )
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
            let incoming = indexer
                .read_page_markdown(&page.page_id)
                .await
                .map_err(|e| JsonRpcError::internal(format!("merge_branch: {e}")))?;
            if let Some(refused) = crate::mcp::tools_write::refuse_machine_removal(
                indexer,
                &caller,
                &target,
                incoming.as_deref(),
                "merge",
            )
            .await?
            {
                return Ok(refused);
            }
        }
    }

    // ── Pre-flight. Nothing is written until every member could be. ──
    enum MergeAction {
        /// The base already holds the exact landed bytes (re-run after a partial merge).
        AlreadyLanded { target: String },
        /// Create or update `target`, guarded by `base_version` (CRDT) or `base_sha256`.
        Write {
            target: String,
            content: String,
            base_version: Option<String>,
            base_sha256: Option<String>,
        },
        /// Delete `base`, guarded by `base_version` (CRDT) or `base_sha256`.
        Delete {
            base: String,
            base_version: Option<String>,
            base_sha256: Option<String>,
        },
        /// Tombstone for a slug the base does not have (never existed or already deleted).
        TombstoneNoOp { target: String },
    }

    let mut issues = Vec::new();
    let mut plan: Vec<(escurel_index::BranchPage, MergeAction)> = Vec::new();
    for page in &pages {
        let base_twin = indexer
            .base_twin(&page.skill, &page.slug)
            .await
            .map_err(|e| JsonRpcError::internal(format!("merge_branch: {e}")))?;
        let target = base_twin
            .clone()
            .unwrap_or_else(|| base_page_id(&page.page_id, &branch.name));
        // Look up the fork point by `target` even when `base_twin` is `None`, so a base page
        // deleted after the fork is still recognized as having existed at fork time.
        let fork = indexer
            .branch_page_base(&branch.name, &target)
            .await
            .map_err(|e| JsonRpcError::internal(format!("merge_branch: {e}")))?;
        let fork_version = fork
            .as_ref()
            .map(|f| f.base_version.clone())
            .filter(|v| !v.is_empty());
        let fork_sha = fork.as_ref().and_then(|f| f.base_sha256.as_deref());
        let head_markdown = indexer
            .read_page_markdown(&target)
            .await
            .map_err(|e| JsonRpcError::internal(format!("merge_branch head: {e}")))?;
        let head_sha = head_markdown
            .as_deref()
            .map(escurel_index::drafts::content_hash);

        if page.deleted {
            // A tombstone needs something to remove. A branch that deleted a slug the base does
            // not currently have (never existed, already deleted on base, or already landed by an
            // earlier partial merge) is a no-op rather than a conflict.
            let Some(base) = base_twin else {
                // If the base page was renamed via `move_page` before being deleted locally in a
                // prior partial merge, `target` derived from the overlay filename still names the
                // old path while `branch_page_bases` holds the renamed path. Resolve it from any
                // recorded archived page matching `(page.skill, page.slug)` so `TombstoneNoOp`
                // republishes absence at the renamed path.
                let mut resolved_target = target;
                if fork.is_none() {
                    let recorded_ids = indexer
                        .branch_page_base_ids(&branch.name)
                        .await
                        .map_err(|e| JsonRpcError::internal(format!("merge_branch: {e}")))?;
                    for candidate in recorded_ids {
                        if let Some(md) = indexer
                            .read_page_markdown(&candidate)
                            .await
                            .map_err(|e| JsonRpcError::internal(format!("merge_branch: {e}")))?
                            && let Ok(parsed) = escurel_md::parse(&md)
                            && parsed
                                .frontmatter
                                .fields
                                .get("skill")
                                .and_then(escurel_md::YamlValue::as_str)
                                == Some(page.skill.as_str())
                            && parsed
                                .frontmatter
                                .fields
                                .get("id")
                                .and_then(escurel_md::YamlValue::as_str)
                                == Some(page.slug.as_str())
                        {
                            resolved_target = candidate;
                            break;
                        }
                    }
                }
                plan.push((
                    page.clone(),
                    MergeAction::TombstoneNoOp {
                        target: resolved_target,
                    },
                ));
                continue;
            };

            // A tombstone of a page the base EDITED (or independently created) since the fork is a
            // conflict: landing it would silently destroy that newer state. Never emit an
            // unguarded delete.
            let (del_version, del_sha) = if let (Some(backend), Some(forked)) = (
                state.crdt_backend.as_ref(),
                fork_version.as_deref().filter(|v| v.starts_with('v')),
            ) {
                let head_hlc =
                    u64::try_from(backend.max_hlc(&base).await.unwrap_or(0)).unwrap_or(0);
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
                // Also detect content drift that did not advance the CRDT HLC (e.g. mirrored
                // pages where `absorb_lane_drift` skips the page).
                if let Some(expected_sha) = fork_sha
                    && escurel_index::drafts::base_moved(head_sha.as_deref(), Some(expected_sha))
                {
                    issues.push(json!({
                        "severity": "error",
                        "code": "conflict",
                        "location": base,
                        "message": format!(
                            "branch `{}` deletes `{base}`, but the base changed since the fork; \
                             deleting it now would destroy that newer edit; nothing in the branch lands",
                            branch.name
                        ),
                    }));
                    continue;
                }
                (Some(forked.to_owned()), fork_sha.map(str::to_owned))
            } else {
                // No usable `v...` fork version (either no CRDT backend, a page created then
                // deleted on the branch with `base_version = ""`, a branch written without CRDT
                // and merged after enabling CRDT, a renamed base page, or a legacy pre-upgrade
                // branch). Enforce `base_sha256` or fail closed — never emit an unguarded delete.
                let Some(expected_sha) = fork_sha else {
                    issues.push(json!({
                        "severity": "error",
                        "code": "conflict",
                        "location": base,
                        "message": format!(
                            "branch `{}` has no recorded fork point for `{base}` (opened before \
                             content-hash fork tracking); cannot verify whether the base moved; \
                             nothing in the branch lands",
                            branch.name
                        ),
                    }));
                    continue;
                };
                if escurel_index::drafts::base_moved(head_sha.as_deref(), Some(expected_sha)) {
                    let msg = if expected_sha.is_empty() {
                        format!(
                            "branch `{}` deletes `{base}`, which did not exist at fork time and \
                             was created on the base since; deleting it now would destroy that \
                             page; nothing in the branch lands",
                            branch.name
                        )
                    } else {
                        format!(
                            "branch `{}` deletes `{base}`, but the base changed since the fork; \
                             deleting it now would destroy that newer edit; nothing in the branch lands",
                            branch.name
                        )
                    };
                    issues.push(json!({
                        "severity": "error",
                        "code": "conflict",
                        "location": base,
                        "message": msg,
                    }));
                    continue;
                }
                (None, Some(expected_sha.to_owned()))
            };

            // Deleting a skill removes its authority keys: refused before anything lands.
            crate::mcp::tools_write::skill_authority_refusal(
                indexer, &caller, write_acl, &base, None,
            )
            .await?;
            // And deleting a skill page is a skill-page write (`ESCUREL_SKILL_ADMIN_GROUPS`).
            let stored = head_markdown.unwrap_or_default();
            if let Some(issue) = crate::mcp::tools_write::skill_page_batch_issue(
                indexer, &caller, write_acl, &base, &stored,
            )
            .await?
            {
                issues.push(issue);
                continue;
            }
            plan.push((
                page.clone(),
                MergeAction::Delete {
                    base,
                    base_version: del_version,
                    base_sha256: del_sha,
                },
            ));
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
        if let Some(reason) = indexer
            .backend_read_only_rejection(&target, &landed)
            .await
            .map_err(|e| JsonRpcError::internal(format!("merge_branch backend guard: {e}")))?
        {
            issues.push(json!({
                "severity": "error",
                "code": "backend_read_only",
                "location": page.page_id,
                "message": reason,
            }));
            continue;
        }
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

        // An already-landed member (the base already holds these exact bytes) is not a conflict on
        // a partial-merge re-run — symmetric with `promote_draft`'s `already_applied` (#489).
        let already_landed = head_markdown.as_deref() == Some(landed.as_str());

        // Hand-written `scenario:` create whose `page_id` carries no `@<branch>` suffix and has no
        // separate base twin: the file at `target` IS this branch's overlay itself (`content`),
        // not a competing base page. Guard the overwrite with the overlay's own current hash so
        // any mid-flight change to `target` still conflicts cleanly.
        let in_place_overlay_create = base_twin.is_none() && target == page.page_id;
        if in_place_overlay_create {
            let legacy_crdt_create = state.crdt_backend.is_some()
                && fork.is_none()
                && branch.base_version.starts_with('v');
            if !legacy_crdt_create {
                let Some(expected_sha) = fork_sha else {
                    issues.push(json!({
                        "severity": "error",
                        "code": "conflict",
                        "location": target,
                        "message": format!(
                            "branch `{}` has no recorded fork point for `{target}` (opened before \
                             content-hash fork tracking); cannot verify whether the base moved; \
                             nothing in the branch lands",
                            branch.name
                        ),
                    }));
                    continue;
                };
                if !expected_sha.is_empty() {
                    issues.push(json!({
                        "severity": "error",
                        "code": "conflict",
                        "location": target,
                        "message": format!(
                            "`{target}` moved on the base since branch `{}` forked; \
                             nothing in the branch lands",
                            branch.name
                        ),
                    }));
                    continue;
                }
            }
            plan.push((
                page.clone(),
                MergeAction::Write {
                    target,
                    content: landed,
                    base_version: None,
                    base_sha256: Some(escurel_index::drafts::content_hash(&content)),
                },
            ));
            continue;
        }

        // **Did the base twin move since the branch forked, and can the two
        // be reconciled?** (#512 §4.) This is the question a merge exists to
        // ask, and it is asked HERE — before anything is written — because a
        // branch may be hours of work and a half-landed one is far harder to
        // reason back out of than a half-landed changeset.
        let usable_crdt_fork = if state.crdt_backend.is_some() {
            fork_version
                .clone()
                .filter(|v| v.starts_with('v'))
                .or_else(|| {
                    (fork.is_none() && branch.base_version.starts_with('v'))
                        .then(|| branch.base_version.clone())
                })
        } else {
            None
        };

        if let (Some(backend), Some(base), Some(page_fork)) = (
            state.crdt_backend.as_ref(),
            base_twin.as_deref(),
            usable_crdt_fork,
        ) {
            if already_landed {
                plan.push((page.clone(), MergeAction::AlreadyLanded { target }));
                continue;
            }
            // Page created on BOTH branch and base after the fork: no common ancestor to merge.
            if fork_sha == Some("") && head_markdown.is_some() {
                issues.push(json!({
                    "severity": "error",
                    "code": "conflict",
                    "location": target,
                    "message": format!(
                        "`{target}` was created on both the base and branch `{}` since the fork; \
                         nothing in the branch lands",
                        branch.name
                    ),
                }));
                continue;
            }
            let head_hlc = u64::try_from(backend.max_hlc(base).await.unwrap_or(0)).unwrap_or(0);
            let head = Version::from_op_count(head_hlc);
            let apply_sha = if head.as_str() != page_fork {
                if crate::mcp::tools_write::try_auto_merge(backend, base, &page_fork, &landed)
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
                None
            } else {
                if let Some(expected_sha) = fork_sha
                    && escurel_index::drafts::base_moved(head_sha.as_deref(), Some(expected_sha))
                {
                    // HLC stayed equal while the lane bytes changed (e.g. mirrored page drift).
                    issues.push(json!({
                        "severity": "error",
                        "code": "conflict",
                        "location": base,
                        "message": format!(
                            "`{base}` changed on the base since branch `{}` forked; \
                             nothing in the branch lands",
                            branch.name
                        ),
                    }));
                    continue;
                }
                // For a mirrored page on a CRDT gateway (`absorb_lane_drift` skips mirrored
                // pages), also send `base_sha256` at apply so a mirror pull between pre-flight
                // and apply that does not advance HLC is rejected cleanly under `update_page_gate`.
                (crate::mirror_write::mirror_for(state, &target).is_some())
                    .then(|| fork_sha.map(str::to_owned))
                    .flatten()
            };
            plan.push((
                page.clone(),
                MergeAction::Write {
                    target,
                    content: landed,
                    base_version: Some(page_fork),
                    base_sha256: apply_sha,
                },
            ));
        } else {
            // Content-hash pre-flight & CAS path. Covers:
            // - every gateway without a CRDT backend;
            // - branch creates (`base_twin.is_none()`) on CRDT gateways;
            // - branches written without CRDT (`t...` / `base_version = ""`) or renamed base
            //   pages merged after enabling CRDT;
            // - legacy untracked branches (no recorded `base_sha256`, except pre-0031 CRDT
            //   creates whose `branch.base_version` starts with `v`).
            let legacy_crdt_create = state.crdt_backend.is_some()
                && base_twin.is_none()
                && fork.is_none()
                && branch.base_version.starts_with('v');
            let expected_sha = if let Some(sha) = fork_sha {
                sha
            } else if legacy_crdt_create {
                ""
            } else {
                issues.push(json!({
                    "severity": "error",
                    "code": "conflict",
                    "location": target,
                    "message": format!(
                        "branch `{}` has no recorded fork point for `{target}` (opened before \
                         content-hash fork tracking); cannot verify whether the base moved; \
                         nothing in the branch lands",
                        branch.name
                    ),
                }));
                continue;
            };
            if already_landed {
                plan.push((page.clone(), MergeAction::AlreadyLanded { target }));
                continue;
            }
            if escurel_index::drafts::base_moved(head_sha.as_deref(), Some(expected_sha)) {
                let reason = if expected_sha.is_empty() {
                    format!(
                        "`{target}` was created on both the base and branch `{}` since the fork; \
                         nothing in the branch lands",
                        branch.name
                    )
                } else if base_twin.is_none() {
                    format!(
                        "`{target}` was deleted on the base since branch `{}` forked; \
                         nothing in the branch lands",
                        branch.name
                    )
                } else {
                    format!(
                        "`{target}` moved on the base since branch `{}` forked; \
                         nothing in the branch lands",
                        branch.name
                    )
                };
                issues.push(json!({
                    "severity": "error",
                    "code": "conflict",
                    "location": target,
                    "message": reason,
                }));
                continue;
            }
            plan.push((
                page.clone(),
                MergeAction::Write {
                    target,
                    content: landed,
                    base_version: None,
                    base_sha256: Some(expected_sha.to_owned()),
                },
            ));
        }
    }
    let declared: Vec<(&str, &str)> = plan
        .iter()
        .filter_map(|(_, action)| match action {
            MergeAction::Write {
                target, content, ..
            } => Some((target.as_str(), content.as_str())),
            _ => None,
        })
        .collect();
    issues.extend(crate::mcp::tools_write::batch_skill_place_issue(&declared));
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
    for (_, action) in &plan {
        if let MergeAction::Delete { base, .. } = action {
            crate::mcp::tools_write::refuse_mirrored(state, "merge_branch", &[base])?;
        }
    }

    // ── Apply. ──
    let mut results = Vec::new();
    let mut published_targets = std::collections::HashSet::new();
    for (page, action) in plan {
        let (target, out) = match action {
            MergeAction::AlreadyLanded { target } => {
                let _reindexed = indexer
                    .reindex_if_stale(
                        &target,
                        crate::mcp::tools_write::stamped_principal(caller.subject),
                    )
                    .await
                    .map_err(|e| {
                        crate::mcp::tools_write::write_error("merge_branch re-index", &e)
                    })?;
                // Always publish durably on retry: an earlier run may have updated the local lane
                // and index before failing `publish_page_sync`, leaving `reindex_if_stale` false
                // while the lake still holds stale bytes.
                crate::mcp::tools_write::publish_durably(state, indexer, &target).await?;
                (target, json!({ "ok": true, "already_applied": true }))
            }
            MergeAction::Write {
                target,
                content,
                base_version,
                base_sha256,
            } => {
                // `base_version` (CRDT) or `base_sha256` (non-CRDT / create / mirrored CRDT)
                // travels with every write so the CAS gate rejects any mid-flight change between
                // pre-flight and write.
                let mut args = json!({ "page_id": target, "content": content });
                if let Some(v) = base_version {
                    args["base_version"] = json!(v);
                }
                if let Some(sha) = base_sha256 {
                    args["base_sha256"] = json!(sha);
                }
                let out = crate::mcp::tools_write::tool_update_page_batch_judged(
                    state, indexer, caller, write_acl, args,
                )
                .await?;
                (target, out)
            }
            MergeAction::Delete {
                base,
                base_version,
                base_sha256,
            } => {
                let mut args = json!({ "page_id": base });
                if let Some(v) = base_version {
                    args["base_version"] = json!(v);
                }
                if let Some(sha) = base_sha256 {
                    args["base_sha256"] = json!(sha);
                }
                let out = crate::mcp::tools_write::tool_delete_page(
                    state, indexer, caller, write_acl, args,
                )
                .await?;
                (base, out)
            }
            // A tombstone for a slug the base does not currently have: nothing to delete locally,
            // but republish the absence durably so a retry after a failed delete-publish clears
            // any stale copy from the lake before the branch closes.
            MergeAction::TombstoneNoOp { target } => {
                crate::mcp::tools_write::publish_durably(state, indexer, &target).await?;
                (target, json!({ "ok": true, "no_op": true }))
            }
        };
        let landed_ok = out.get("ok").and_then(Value::as_bool) != Some(false);
        if landed_ok {
            published_targets.insert(target.clone());
        }
        let mut entry = json!({
            "page_id": page.page_id,
            "target": target,
            "deleted": page.deleted,
            "ok": landed_ok,
        });
        if out.get("already_applied") == Some(&json!(true)) {
            entry["already_applied"] = json!(true);
        }
        results.push(entry);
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

    // Ensure every target recorded in `branch_page_bases` is durably published before closing the
    // branch (catches retries of renamed-then-purged tombstones or in-place hand-written scenario
    // creates whose `scenario:` was stripped on an earlier partial run before publish failed).
    if state.lake.is_some() {
        let recorded_ids = indexer
            .branch_page_base_ids(&branch.name)
            .await
            .map_err(|e| JsonRpcError::internal(format!("merge_branch publish: {e}")))?;
        for base_id in recorded_ids {
            if !published_targets.contains(&base_id) {
                crate::mcp::tools_write::publish_durably(state, indexer, &base_id).await?;
            }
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
/// [`overlay_page_id`], used when the base twin does not exist yet (the branch
/// CREATED the page) or was deleted after the fork.
pub(super) fn base_page_id(overlay: &str, branch: &str) -> String {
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
