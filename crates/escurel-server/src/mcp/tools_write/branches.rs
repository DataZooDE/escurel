//! Optimistic concurrency (CAS), CRDT versioning/auto-merge, and branch-write fork helpers.

use escurel_crdt::{CrdtBackend, Version};
use escurel_index::{AclCaller, Indexer};
use serde_json::{Value, json};

use crate::mcp::tools_branches::{self, SampledForkPoint};
use crate::mcp::{
    JsonRpcError, Snapshot, hydrate_content, snapshot_bytes_from_markdown, three_way_merge,
};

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
pub(super) fn versioning_unavailable(location: &str) -> Value {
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
async fn absorb_external_edit(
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
pub(super) async fn absorb_lane_drift(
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
pub(in crate::mcp) async fn try_auto_merge(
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

/// Pending fork point to sample under `update_page_gate` and persist only after
/// a branch write succeeds.
pub(super) struct PendingBranchFork {
    branch: String,
    base_page_id: String,
    caller_base_sha256: Option<String>,
}

/// Resolve the branch write context (#512 §2) before any guard reads `page_id` or `content`.
///
/// A branch write targets an overlay page id and carries a server-stamped `scenario`, so
/// every downstream guard must see the rewritten write rather than the caller's base-timeline
/// version of it.
///
/// Fork-point sampling happens later under `update_page_gate` (so CRDT `base_version` and
/// `base_sha256` are sampled atomically), and persistence happens only after the write
/// succeeds (so a refused first write never pins a stale fork point). If the branch already
/// holds this member (e.g. an untracked legacy pre-upgrade overlay), `Ok(Ok(None))` is
/// returned so we never manufacture a fake fork point from the moved base.
pub(super) async fn resolve_branch_write_context(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    page_id: &mut String,
    content: &mut String,
    branch: Option<&str>,
    base_sha256: &mut Option<String>,
) -> Result<Result<Option<PendingBranchFork>, Value>, JsonRpcError> {
    let mut pending_branch_fork: Option<PendingBranchFork> = None;
    let parsed_meta = escurel_md::parse(content).ok().map(|d| {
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
    if let Some(branch) = branch {
        match tools_branches::require_open_branch(indexer, caller, branch).await? {
            Ok(_) => {}
            Err(refusal) => return Ok(Err(refusal)),
        }
        let base_target = page_id.clone();
        let overlay = tools_branches::overlay_page_id(page_id, branch);
        let (skill, slug) = parsed_meta
            .as_ref()
            .map(|(_, sk, sl)| (sk.as_deref(), sl.as_deref()))
            .unwrap_or((None, None));
        let already_in_branch =
            tools_branches::branch_already_holds_member(indexer, branch, &overlay, skill, slug)
                .await?;
        // On the FIRST write to a page on a branch, honour any caller-supplied
        // `base_sha256` against the BASE page (checked under `update_page_gate`
        // below) rather than discarding it. On subsequent writes to the same
        // branch member, drop it (it cannot apply to the overlay).
        let caller_base_sha256 = base_sha256.take();
        if !already_in_branch {
            pending_branch_fork = Some(PendingBranchFork {
                branch: branch.to_owned(),
                base_page_id: base_target,
                caller_base_sha256,
            });
        }
        *page_id = overlay;
        *content = tools_branches::stamp_scenario(content, branch);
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
        if let Err(refusal) = tools_branches::require_open_branch(indexer, caller, &name).await? {
            return Ok(Err(refusal));
        }
        let already_in_branch = tools_branches::branch_already_holds_member(
            indexer,
            &name,
            page_id,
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
            let target = base_twin.unwrap_or_else(|| tools_branches::base_page_id(page_id, &name));
            let caller_base_sha256 = base_sha256.take();
            pending_branch_fork = Some(PendingBranchFork {
                branch: name,
                base_page_id: target,
                caller_base_sha256,
            });
        }
    }
    Ok(Ok(pending_branch_fork))
}

/// Sample a branch write's base fork point under `update_page_gate` and verify any
/// caller-supplied `base_sha256` against the base page.
///
/// MUST be called with `state.update_page_gate` held.
pub(super) async fn sample_branch_fork_for_write(
    state: &crate::server::AppState,
    indexer: &Indexer,
    pending: &PendingBranchFork,
) -> Result<Result<SampledForkPoint, Value>, JsonRpcError> {
    let sampled =
        tools_branches::sample_fork_point(state, indexer, &pending.branch, &pending.base_page_id)
            .await?;
    if let Some(want) = pending.caller_base_sha256.as_deref()
        && want != sampled.base_sha256
    {
        return Ok(Err(json!({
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
        })));
    }
    Ok(Ok(sampled))
}

/// Sample the base page atomically under `update_page_gate` for a branch tombstone
/// (releasing the gate before any nested overlay materialisation write, which acquires the
/// same gate). If the branch already holds this member (e.g. an untracked legacy
/// tombstone/overlay), do NOT fabricate a fresh fork point from the moved base; if
/// `base_sha256` was supplied on the first delete, verify it against the base page and
/// refuse on mismatch.
pub(super) async fn sample_branch_fork_for_delete(
    state: &crate::server::AppState,
    indexer: &Indexer,
    branch: &str,
    page_id: &str,
    overlay: &str,
    base_sha256: Option<&str>,
) -> Result<Result<(Option<SampledForkPoint>, Option<String>), Value>, JsonRpcError> {
    let _cas_gate = state.update_page_gate.lock().await;
    let sampled = tools_branches::sample_fork_point(state, indexer, branch, page_id).await?;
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
    let already_in_branch = tools_branches::branch_already_holds_member(
        indexer,
        branch,
        overlay,
        skill.as_deref(),
        slug.as_deref(),
    )
    .await?;
    if !already_in_branch
        && let Some(want) = base_sha256
        && want != sampled.base_sha256
    {
        return Ok(Err(json!({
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
        })));
    }
    let base_md = sampled.head_markdown.clone();
    let to_record = (!already_in_branch).then_some(sampled);
    Ok(Ok((to_record, base_md)))
}
