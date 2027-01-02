//! Event inbox/listing/triage tools, ACL filtering, and run-lineage / provenance stamping helpers.

use escurel_index::{AclCaller, Indexer, IndexerError};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::mcp::{EventInfo, JsonRpcError, parse_args};

use super::cursor_aware_error;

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

/// A run's lineage as its delegating runner recorded it on `run:<run_id>:started`.
struct RunStartedLineage {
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
async fn run_started_lineage(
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
pub(in crate::mcp) async fn stamp_run_lineage(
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

/// The lineage columns, promoted from provenance at capture: the runner's
/// `runner` block (cascade hops, run events) first, then the gateway's
/// `review` block (draft transitions). Server-side only — the wire has no
/// `root_event_id` / `run_id` argument, so filing an event under a lineage
/// means writing the provenance block the runner's own trust guard
/// (`captured_by` / `captured_via`) already scrutinises.
pub(in crate::mcp) fn lineage_from_provenance(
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
pub(in crate::mcp) fn stamp_captured_by(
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
        map.remove(crate::mcp::tools_drafts::RUN_REQUESTER_FIELD);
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
pub(super) fn agent_target_refusal(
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
struct ListInboxArgs {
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
pub(in crate::mcp) async fn acl_filter_events(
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

pub(in crate::mcp) async fn tool_list_inbox(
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
        Some(crate::mcp::tools_runtimes::inbox_diagnostics(indexer, caller, claims, &events).await)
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
        let drafts = crate::mcp::tools_drafts::collect_pending_drafts_for_caller(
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
                    .map(crate::mcp::tools_drafts::draft_to_json)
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
struct ListEventsArgs {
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
pub(in crate::mcp) fn time_arg(
    tool: &str,
    field: &str,
    raw: Option<&str>,
) -> Result<Option<escurel_index::EventTs>, JsonRpcError> {
    raw.filter(|s| !s.trim().is_empty())
        .map(|s| escurel_index::parse_rfc3339_utc(s, &format!("`{field}`")))
        .transpose()
        .map_err(|e| JsonRpcError::invalid_params(format!("{tool}: {e}")))
}

pub(in crate::mcp) async fn tool_list_events(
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
struct AssignEventArgs {
    event_id: String,
    instance_page_id: String,
}

pub(in crate::mcp) async fn tool_assign_event(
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
struct DismissEventArgs {
    event_id: String,
}

pub(in crate::mcp) async fn tool_dismiss_event(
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
