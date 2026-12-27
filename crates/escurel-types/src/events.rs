//! Event-sourcing surface (M7): capture / inbox / events / assign.
//!
//! Proto messages reconciled with the live MCP wire (`event_to_json`,
//! `tool_capture_event`, `tool_assign_event`).

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::null::null_as_default;

/// A captured event. MCP wire keys: `event_id`, `at`, `source`,
/// `mime`, `label_skill`, `instance_page_id`, `status`, `title`,
/// `body`, `provenance` (a JSON value — the proto encoded this as the
/// string `provenance_json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Event {
    pub event_id: String,
    /// `null` on the wire when the event carries no timestamp.
    #[serde(deserialize_with = "null_as_default")]
    pub at: String,
    pub source: String,
    pub mime: String,
    pub label_skill: String,
    /// `null` on the wire for an unassigned inbox event.
    #[serde(deserialize_with = "null_as_default")]
    pub instance_page_id: String,
    /// `inbox` | `processed`.
    pub status: String,
    pub title: String,
    pub body: String,
    /// MCP wire key `provenance` carries a real JSON value (`null`
    /// when absent); the proto encoded it as the string
    /// `provenance_json`.
    pub provenance: Value,
    /// `user` (work for a skill) | `system` (bookkeeping about a run:
    /// `escurel:run`, `escurel:review`, …). A gateway that predates the
    /// field sends nothing ⇒ `user`.
    #[serde(default = "default_kind")]
    pub kind: String,
    /// The lineage root — every new event has one, a user event being its
    /// own; `null` on the wire only for a pre-lineage row.
    #[serde(deserialize_with = "null_as_default")]
    pub root_event_id: String,
    /// The run a system event belongs to; `null` for user events.
    #[serde(deserialize_with = "null_as_default")]
    pub run_id: String,
}

fn default_kind() -> String {
    "user".to_owned()
}

/// `capture_event` arguments.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CaptureEventRequest {
    pub event_id: String,
    pub at: String,
    pub source: String,
    pub mime: String,
    pub label_skill: String,
    pub instance_page_id: String,
    pub title: String,
    pub body: String,
    /// MCP wire `provenance` object (proto `provenance_json` string).
    pub provenance: Value,
    /// `user` (default; empty sends nothing) or `system` (admin only —
    /// bookkeeping about a run, skips the inbox when a page is named).
    pub kind: String,
}

/// `report_runner_status` arguments: a runner's health as its ONE overwritten
/// record (`runner-status:<runner_id>`) instead of a heartbeat event per tick.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ReportRunnerStatusRequest {
    pub runner_id: String,
    /// `started` | `changed` | `heartbeat` | `stopping`; becomes the record's title.
    pub state: String,
    /// How often this runner reports while idle (seconds).
    pub status_interval_s: u64,
    /// RFC 3339: when the runner process started. Empty sends nothing.
    pub started_at: String,
    /// RFC 3339: when the runner's state last changed. Empty sends nothing.
    pub last_change_at: String,
    /// The runner's snapshot, a JSON object as text.
    pub body: String,
}

/// MCP `report_runner_status` wire keys as named.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ReportRunnerStatusResponse {
    /// `runner-status:<runner_id>`.
    pub event_id: String,
    /// `true` on the runner's first report (its older rows were deleted then).
    pub created: bool,
    pub at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ListInboxRequest {
    /// Include a bounded, read-only admission snapshot (caps the page at 100).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub include_diagnostics: bool,
    pub limit: u32,
    /// Resume cursor from a previous page's `next_cursor`. Empty = first page.
    pub cursor: String,
    /// Also list `kind: system` rows (hidden by default).
    pub include_system: bool,
    /// Optional RFC 3339 lower bound (`at_ts >= since`, UTC).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub since: String,
    /// Optional exact `label_skill` filter.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub label_skill: String,
    /// Optional exact `source` filter.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub source: String,
    /// Return oldest events first (FIFO draining).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub oldest_first: bool,
    /// Include ACL-filtered open drafts (`drafts`) and `summary`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub include_drafts: bool,
    /// Include `summary` counts (`inbox_count`, `draft_count`, `total_pending`, `checked_at`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub include_summary: bool,
}

/// Derived admission evidence; never a durable workflow status.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct InboxDiagnostics {
    pub checked_at: String,
    pub complete: bool,
    pub events: std::collections::BTreeMap<String, InboxEligibility>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct InboxEligibility {
    /// Present only when the caller can read the skill catalogue entry.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill_page_id: Option<String>,
    pub state: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ListInboxResponse {
    /// Optional on older gateways and when not requested.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagnostics: Option<InboxDiagnostics>,
    pub events: Vec<Event>,
    /// Where THIS page ended (present iff the page is non-empty, full or
    /// not): pass it back as `cursor` to continue, or poll from it to
    /// tail. **Only its absence means the listing is complete**; a short
    /// page never does (the per-event ACL filter runs after the limit and
    /// legitimately shortens pages), and a client paging until it is
    /// absent makes one extra call that comes back empty. It replaces
    /// the old `resume_cursor`, which no longer exists.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    /// `true` iff rows already lie past this page — for a client that
    /// wants to know without the extra empty call.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub has_more: bool,
    /// Server timestamp when this listing was checked (RFC 3339).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked_at: Option<String>,
    /// Open drafts when `include_drafts: true` was requested.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drafts: Option<Vec<serde_json::Value>>,
    /// Pending counts summary when `include_drafts` or `include_summary` was requested.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ListEventsRequest {
    pub instance_page_id: String,
    pub limit: u32,
    /// Look a **single event up by id** instead of listing an instance's
    /// history. When set, `instance_page_id` is ignored and the response
    /// carries just that event — including the `instance_page_id` that
    /// `assign_event` bound it to.
    ///
    /// This exists because there was otherwise no way to ask *where an event
    /// went*. Reconciling a run whose trigger had no pre-flagged target — the
    /// ordinary shape for an LLM harness, which decides for itself which
    /// instance to fold an event into — could see the event leave the inbox
    /// but never learn which page it landed on, so the effect could not be
    /// confirmed and the run never cascaded.
    pub event_id: Option<String>,
    /// Resume cursor from a previous page's `next_cursor` (listing
    /// branch only; meaningless with `event_id`). Empty = first page.
    pub cursor: String,
    /// A lineage: the root event and everything captured under it, any
    /// status, oldest first. One of the three listing selectors
    /// (`instance_page_id` / `root_event_id` / `run_id`); the client sends
    /// whichever is set, `event_id` first, then `run_id`, then this.
    pub root_event_id: String,
    /// One run's own events (always `system`; implies `include_system`).
    pub run_id: String,
    /// Narrow to `user` or `system` rows; empty = both per `include_system`.
    pub kind: String,
    /// Also list `kind: system` rows (hidden by default).
    pub include_system: bool,
    /// Newest first instead of the oldest-first tail; `limit: 1` is then
    /// the latest row (how `escurel:runner-status` is read).
    pub newest_first: bool,
    /// Alone (no other selector): every event under this label, any status
    /// — the tail the runner's subscribers poll (an `escurel:` label implies
    /// `include_system`). With a selector: a narrowing filter.
    pub label_skill: String,
    /// RFC 3339: only events at or after this `at`. Empty = unbounded.
    pub since: String,
    /// RFC 3339: only events before this `at` (exclusive). Empty = unbounded.
    pub until: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ListEventsResponse {
    pub events: Vec<Event>,
    /// See [`ListInboxResponse::next_cursor`] — same contract.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    /// See [`ListInboxResponse::has_more`].
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub has_more: bool,
    /// On an `event_id` lookup only: the live claim lease on that event
    /// (`claim_event`, #818). Absent when nobody holds one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub claim: Option<crate::runtime::EventClaim>,
}

/// One step of an agent's plan, as `report_progress` snapshots it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PlanStep {
    pub step: String,
    /// `pending` | `in_progress` | `completed` | `blocked`.
    pub status: String,
}

/// `report_progress` arguments: the WHOLE plan, every time (a snapshot, not
/// a delta). Only a run-bound bearer (the runner's per-run agent token) may
/// call it — the run is read from the token, never sent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ReportProgressRequest {
    pub plan: Vec<PlanStep>,
    /// The step in progress, if any (empty sends nothing).
    pub current: String,
    /// A short free-text note (empty sends nothing).
    pub note: String,
}

/// `report_progress` ack: the `run-progress` event written (the same
/// `event_id` for the same snapshot) and how many steps it holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ReportProgressResponse {
    pub ok: bool,
    pub event_id: String,
    pub run_id: String,
    pub steps: u32,
}

/// `get_run_tool_calls` arguments (workbench backend P3-2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct GetRunToolCallsRequest {
    pub run_id: String,
    /// 0 = the server's default (100).
    pub limit: u32,
    /// The `seq` of the last call seen; 0 = from the start.
    pub after: i64,
}

/// One recorded `/mcp` call of a run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct RunToolCall {
    /// Structured result evidence, filtered by current page/draft ACL. Absent on older gateways.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<RunOutput>,
    pub seq: i64,
    pub tool: String,
    /// `ok` | `rejected` (the gateway answered `ok: false`) | `error` (a
    /// JSON-RPC error).
    pub status: String,
    #[serde(deserialize_with = "null_as_default")]
    pub error_code: String,
    pub duration_ms: f64,
    pub request_bytes: u64,
    pub response_bytes: u64,
    pub subject: String,
    pub at: String,
    /// A bounded, redacted summary of the arguments (`None` = not recorded: older calls, or
    /// the gateway runs with `ESCUREL_TOOLCALL_DETAIL=off`).
    #[serde(
        deserialize_with = "null_as_default",
        skip_serializing_if = "Option::is_none"
    )]
    pub args_summary: Option<String>,
    /// A bounded, redacted summary of the result, or of the failure's reason.
    #[serde(
        deserialize_with = "null_as_default",
        skip_serializing_if = "Option::is_none"
    )]
    pub result_summary: Option<String>,
}

/// A reference to a recorded write, never inferred from text summaries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct RunOutput {
    /// Original evidence remains, but current state/permissions cannot be resolved; identifiers are omitted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_unavailable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_page_id: Option<String>,
    /// `committed` | `proposed` | `discarded` | `unconfirmed`.
    pub disposition: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draft_id: Option<String>,
}

/// `get_run_tool_calls` result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct GetRunToolCallsResponse {
    /// Recording is best-effort: `partial` never asserts that missing records mean no changes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coverage: Option<String>,
    pub run_id: String,
    pub calls: Vec<RunToolCall>,
    #[serde(deserialize_with = "null_as_default")]
    pub next_after: Option<i64>,
}

/// `mint_agent_token` arguments (workbench backend P2-6).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MintAgentTokenRequest {
    /// The skill the agent works as (`agent:<skill>`).
    pub skill: String,
    /// The lineage root to work under; empty = the run is its own root.
    pub root_event_id: String,
    /// The page the run works on.
    pub target_page_id: String,
    /// Token life in seconds; 0 = the server's default (1800).
    pub ttl_secs: u64,
    pub trace_id: String,
}

/// `mint_agent_token` result: the bearer and the run it names.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MintAgentTokenResponse {
    pub token: String,
    pub run_id: String,
    pub root_event_id: String,
    pub subject: String,
    pub expires_at: String,
}

/// `mint_run_token` arguments (#828): one run's bearer, minted by the gateway
/// for a runner that holds no signing key.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MintRunTokenRequest {
    pub run_id: String,
    /// Empty = the run is its own root.
    pub root_event_id: String,
    pub trace_id: String,
    /// The run's label skill.
    pub skill: String,
    /// The agent profile the run executes as; empty = none.
    pub agent: String,
    /// `wide` asks for the admin authority (honoured for an admin caller
    /// only); empty = narrowed.
    pub grant: String,
    /// Token life in seconds; 0 = the server's default (1800).
    pub ttl_secs: u64,
}

/// `mint_run_token` result: the same shape as [`MintAgentTokenResponse`].
pub type MintRunTokenResponse = MintAgentTokenResponse;

/// `list_lineage` arguments.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ListLineageRequest {
    pub root_event_id: String,
    /// `events` | `runs` | `drafts` (drafts implies changesets); empty = all.
    pub include: Vec<String>,
    /// Events per page; `0` = the server's default.
    pub limit: u32,
    pub cursor: String,
}

/// One node of a lineage: `id`, `type` (`event` | `run` | `changeset` |
/// `draft`), `parent` (`null` for the root, empty here), `state`, and the
/// type's own attributes flattened into `extra`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct LineageNode {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(deserialize_with = "null_as_default")]
    pub parent: String,
    #[serde(deserialize_with = "null_as_default")]
    pub state: String,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

/// `list_lineage` result: the nodes under a root, plus the resume cursor
/// over the lineage's events (nodes are keyed by id — merge pages by id).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ListLineageResponse {
    pub root_event_id: String,
    pub nodes: Vec<LineageNode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

/// `assign_event` arguments. MCP wire keys: `event_id`,
/// `instance_page_id`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AssignEventRequest {
    pub event_id: String,
    pub instance_page_id: String,
}

/// MCP `assign_event` ack: `{event_id, instance_page_id, status}`.
/// (The proto `AssignEventResponse` carries only `event_id` +
/// `instance_page_id`; the live wire adds `status: "processed"`.)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AssignEventResponse {
    pub event_id: String,
    pub instance_page_id: String,
    pub status: String,
}
