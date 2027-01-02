//! Agent-surface commands (everything that speaks the `Escurel`
//! service). Each handler builds one request, calls one
//! [`escurel_client::Client`] method, and returns the JSON projection.

use std::io::Read as _;

use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand};
use escurel_client::{
    AppendMessageRequest, AssignEventRequest, BranchRequest, CaptureEventRequest, Client,
    CreateDraftRequest, DecideChangesetRequest, DecideDraftRequest, DeletePageRequest,
    DiffDraftRequest, ExpandRequest, ListChangesetsRequest, ListDraftsRequest, ListEventsRequest,
    ListInboxRequest, ListInstancesRequest, ListMessagesRequest, ListSkillsRequest,
    MovePageRequest, NeighboursRequest, ProvenanceAncestryRequest, ProvenancePathRequest,
    ProvenanceReportRequest, PurgePageRequest, QueryInstanceRequest, ResolveRequest, SearchRequest,
    UpdatePageRequest, ValidateRequest,
};
use serde_json::{Value, json};

use crate::Command;
use crate::convert::{event, json_or_null, opt, page_ref};

// --- argument groups -----------------------------------------------

#[derive(Args, Debug)]
pub struct SearchArgs {
    /// Free-text query.
    pub q: String,
    /// Top-k hits. 0 → server default of 10.
    #[arg(long, default_value_t = 10)]
    pub k: u32,
    /// "skill" | "instance" | "any" (default).
    #[arg(long, default_value = "any")]
    pub page_kind: String,
    /// Restrict to one skill.
    #[arg(long)]
    pub skill: Option<String>,
}

#[derive(Subcommand, Debug)]
pub enum SkillCmd {
    /// Return the tenant's Tier-1 skill catalogue.
    List,
    /// Write skills out as Anthropic-style SKILL.md directories
    /// (`<out>/<skill>/SKILL.md`), or as one `.tar.gz` with `--pack`.
    Export(SkillExportArgs),
    /// Turn a SKILL.md directory into a skill page, held as a DRAFT for a
    /// curator to promote (`draft promote`); nothing lands directly.
    Import(SkillImportArgs),
}

/// What `skill export` writes. One value today; the flag is `--as` because
/// `--format` is the global output switch.
#[derive(clap::ValueEnum, Clone, Copy, Debug, Default)]
pub enum ExportFormat {
    /// Anthropic `SKILL.md`: `name`/`description` frontmatter, the
    /// instructions as the body, escurel-only keys under `metadata.escurel`.
    #[default]
    SkillMd,
}

#[derive(Args, Debug)]
pub struct SkillExportArgs {
    /// Skill ids to export.
    #[arg(required = true)]
    pub skills: Vec<String>,
    #[arg(long = "as", value_enum, default_value_t = ExportFormat::SkillMd)]
    pub export_as: ExportFormat,
    /// Directory to write into (created if missing).
    #[arg(long, default_value = ".")]
    pub out: std::path::PathBuf,
    /// Write one deterministic `<out>/escurel-skills.tar.gz` holding every
    /// `<skill>/SKILL.md` instead of one directory per skill.
    #[arg(long)]
    pub pack: bool,
    /// Overwrite files that exist with different content. Without it the
    /// export refuses (writing nothing) rather than clobber a local edit; a
    /// file that already holds exactly the export is left alone.
    #[arg(long)]
    pub force: bool,
}

#[derive(Args, Debug)]
pub struct SkillImportArgs {
    /// A directory holding `SKILL.md` (other files in it are listed, not uploaded).
    pub dir: std::path::PathBuf,
}

#[derive(Subcommand, Debug)]
pub enum InstanceCmd {
    /// Enumerate instances of a skill.
    List(InstanceListArgs),
}

#[derive(Args, Debug)]
pub struct InstanceListArgs {
    #[arg(long)]
    pub skill: String,
    /// "asc" | "desc"; empty for natural order.
    #[arg(long, default_value = "")]
    pub order_by_at: String,
    /// 0 means no limit.
    #[arg(long, default_value_t = 0)]
    pub limit: u32,
}

#[derive(Args, Debug)]
pub struct ExpandArgs {
    pub page_id: String,
    /// RFC 3339 time-travel cut; the page is null if born after it.
    #[arg(long)]
    pub as_of: Option<String>,
    /// What-if overlay / branch scenario to read against.
    #[arg(long)]
    pub scenario: Option<String>,
    /// Return ALL chunks of a document instance instead of the bounded lead.
    #[arg(long)]
    pub full: bool,
    /// Also return the stored markdown verbatim as `content` (plain reads only).
    #[arg(long)]
    pub raw: bool,
    /// Execute embedded visualization blocks and return SVG data URIs under `rendered_viz`.
    #[arg(long, alias = "viz-render")]
    pub render_viz: bool,
    /// Evaluate embedded visualization blocks and return compact summaries under `visualizations`.
    #[arg(long)]
    pub viz_summary: bool,
    /// Visualization theme variant (`light` or `dark`).
    #[arg(long, value_enum)]
    pub viz_theme: Option<crate::export::VizThemeArg>,
    /// Target visualization pixel width (clamped 240..=1600 server-side).
    #[arg(long)]
    pub viz_width: Option<u32>,
}

#[derive(Subcommand, Debug)]
pub enum PageCmd {
    /// Fetch a page's frontmatter + body + outbound wikilinks.
    Expand(ExpandArgs),
    /// Dry-run the indexer over a draft body (read from stdin) without
    /// committing.
    Validate { page_id: String },
    /// Upsert a markdown page. Body is read from stdin.
    Update { page_id: String },
    /// Soft-delete (archive) a markdown page: retract it from discovery
    /// while retaining the canonical markdown for audit (#300).
    Delete {
        page_id: String,
        /// Optimistic-concurrency guard: the version last read. Omit to
        /// delete unconditionally.
        #[arg(long)]
        base_version: Option<String>,
    },
    /// Move a page to a new id, leaving nothing at the old one. Use this to
    /// restructure ids; use `delete` to retract knowledge.
    Move { from: String, to: String },
    /// Permanently remove an already-archived page, finishing what `delete`
    /// started. Refuses a live page.
    Purge { page_id: String },
    /// Fetch the original retained bytes of a document-backed instance
    /// (base64 + content type) for a faithful preview.
    Blob { page_id: String },
    /// List the CRDT snapshot timestamps of a page — the discrete
    /// state-over-time cuts `page expand --as-of` can replay.
    Snapshots { page_id: String },
    /// Who wrote each live-editing op on a page, oldest first: the
    /// server-verified principal per op, not the Loro peer id.
    OpAuthors { page_id: String },
}

#[derive(Subcommand, Debug)]
pub enum SessionCmd {
    /// Open a live CRDT session on a page, or on one of your own open drafts
    /// with `--draft`; returns a session id + the WS upgrade URL.
    Open {
        /// The page to edit. Omit when `--draft` names a draft instead.
        page_id: Option<String>,
        /// An open draft of yours to edit live. Its ops edit the held bytes,
        /// not the page: the page moves only when the draft is promoted.
        #[arg(long = "draft", conflicts_with = "page_id")]
        draft_id: Option<String>,
    },
    /// Apply a base64-encoded Loro op blob to an open session. The op is
    /// read from stdin unless `--op` is given.
    Apply(SessionApplyArgs),
    /// Close a session; snapshots the doc unless `--no-commit`.
    Close {
        session: String,
        /// Discard the in-memory doc without persisting a snapshot.
        #[arg(long)]
        no_commit: bool,
    },
}

#[derive(Args, Debug)]
pub struct SessionApplyArgs {
    pub session: String,
    /// base64-encoded Loro op bytes. If absent, read from stdin.
    #[arg(long)]
    pub op: Option<String>,
}

#[derive(Args, Debug)]
pub struct IngestArgs {
    /// One or more file or directory paths to ingest.
    #[arg(required_unless_present = "uri", conflicts_with = "uri")]
    pub paths: Vec<std::path::PathBuf>,
    /// Fetch and ingest from a VFS/HTTP/file URI (`source_uri`) instead of local paths.
    #[arg(long, conflicts_with = "paths")]
    pub uri: Option<String>,
    /// MIME type override (e.g. `text/plain` or `application/pdf`). When
    /// omitted, inferred from each file's extension (or URI/header server-side).
    #[arg(long)]
    pub content_type: Option<String>,
    /// Recursively walk directories passed as input paths.
    #[arg(long, short = 'r')]
    pub recursive: bool,
    /// Optional display title for the resulting document instance (in
    /// multi-file mode, defaults to each file's name).
    #[arg(long)]
    pub title: Option<String>,
    /// Pin the handling `document`-backend skill. Omit to resolve it
    /// from the MIME.
    #[arg(long)]
    pub skill: Option<String>,
    /// Park uploaded artifacts in the inbox queue instead of immediately
    /// materialising document pages.
    #[arg(long)]
    pub park_in_inbox: bool,
    /// Exit non-zero if any file fails during batch ingest (summary is still emitted).
    #[arg(long)]
    pub fail_on_error: bool,
}

#[derive(Subcommand, Debug)]
pub enum LinkCmd {
    /// Typed link-graph traversal.
    Neighbours(NeighboursArgs),
}

#[derive(Args, Debug)]
pub struct NeighboursArgs {
    pub page_id: String,
    /// "in" | "out" | "both" (default).
    #[arg(long, default_value = "both")]
    pub direction: String,
    /// Filter to a specific link skill (e.g. "meeting").
    #[arg(long)]
    pub link_skill: Option<String>,
    /// RFC 3339 time-travel cut; edges from sources born after it are hidden.
    #[arg(long)]
    pub as_of: Option<String>,
    /// What-if overlay; edges are filtered by their source page's scenario.
    #[arg(long)]
    pub scenario: Option<String>,
    /// Maximum number of edges to return (0 = all; applied to the returned edge list).
    #[arg(long, default_value_t = 0)]
    pub limit: u32,
}

#[derive(Subcommand, Debug)]
pub enum ProvenanceCmd {
    /// Bounded multi-hop provenance ancestry (ADR-0010).
    Ancestry(AncestryArgs),
    /// Decisions resting on a since-superseded expectation.
    Drift(DriftArgs),
    /// Nodes retired by supersession/abandonment.
    Abandoned(AbandonedArgs),
    /// Shortest provenance path / reachability between two pages.
    Path(PathArgs),
}

#[derive(Args, Debug)]
pub struct PathArgs {
    pub from_page: String,
    pub to_page: String,
    /// "up" (rests-on chain, default) | "down" (derived-from).
    #[arg(long, default_value = "up")]
    pub direction: String,
    /// Restrict the walk to these edge kinds (repeatable). Empty = all.
    #[arg(long = "relation")]
    pub relations: Vec<String>,
    /// Hop ceiling (default 5, capped at 12 server-side).
    #[arg(long, default_value_t = 0)]
    pub max_hops: u32,
}

#[derive(Args, Debug)]
pub struct DriftArgs {
    /// Restrict to decisions of this skill.
    #[arg(long)]
    pub skill: Option<String>,
}

#[derive(Args, Debug)]
pub struct AbandonedArgs {
    /// Restrict to retired nodes of this skill.
    #[arg(long)]
    pub skill: Option<String>,
}

#[derive(Args, Debug)]
pub struct AncestryArgs {
    pub page_id: String,
    /// "up" (what this rests on, default) | "down" (what derives from it).
    #[arg(long, default_value = "up")]
    pub direction: String,
    /// Restrict the walk to these edge kinds (repeatable, e.g.
    /// `--relation derived_from --relation motivated_by`). Empty = all.
    #[arg(long = "relation")]
    pub relations: Vec<String>,
    /// Hop ceiling (default 5, capped at 12 server-side).
    #[arg(long, default_value_t = 0)]
    pub max_hops: u32,
    /// RFC 3339 time-travel cut; edges from sources born after it are hidden.
    #[arg(long)]
    pub as_of: Option<String>,
}

#[derive(Subcommand, Debug)]
pub enum EventCmd {
    /// Append an event to the global inbox. Body is read from stdin
    /// unless `--body` is given.
    Capture(CaptureArgs),
    /// List unprocessed inbox events.
    Inbox {
        /// 0 means no limit.
        #[arg(long, default_value_t = 0)]
        limit: u32,
        /// Also list `kind: system` rows (run bookkeeping; hidden by default).
        #[arg(long)]
        include_system: bool,
        /// RFC 3339 lower bound (`at_ts >= since`, UTC).
        #[arg(long)]
        since: Option<String>,
        /// Filter by exact `label_skill`.
        #[arg(long)]
        label: Option<String>,
        /// Filter by exact `source`.
        #[arg(long)]
        source: Option<String>,
        /// Drain oldest events first (FIFO).
        #[arg(long)]
        oldest_first: bool,
        /// Also include ACL-filtered open drafts and summary counts.
        #[arg(long)]
        include_drafts: bool,
        /// Include pending summary counts (`inbox_count`, `draft_count`, `total_pending`, `checked_at`).
        #[arg(long)]
        include_summary: bool,
    },
    /// List an instance's processed event history, a lineage
    /// (`--root-event`), or one run's own events (`--run`). Exactly one.
    List {
        #[arg(long, conflicts_with_all = ["root_event", "run"])]
        instance: Option<String>,
        /// The root event id: it and everything captured under it.
        #[arg(long, conflicts_with = "run")]
        root_event: Option<String>,
        /// A run id: that run's own (system) events.
        #[arg(long)]
        run: Option<String>,
        /// A label: alone, every event under it (a tail); with another
        /// selector, a narrowing filter.
        #[arg(long)]
        label: Option<String>,
        /// Narrow to `user` or `system` rows.
        #[arg(long)]
        kind: Option<String>,
        /// Also list `kind: system` rows (hidden by default).
        #[arg(long)]
        include_system: bool,
        /// Newest first (with `--limit 1`: the latest row).
        #[arg(long)]
        newest_first: bool,
        /// 0 means no limit.
        #[arg(long, default_value_t = 0)]
        limit: u32,
        /// RFC 3339: only events at or after this `at`.
        #[arg(long)]
        since: Option<String>,
        /// RFC 3339: only events before this `at` (exclusive).
        #[arg(long)]
        until: Option<String>,
    },
    /// Bind an inbox event to an instance (→ processed).
    Assign {
        #[arg(long)]
        event: String,
        #[arg(long)]
        instance: String,
    },
}

#[derive(Args, Debug)]
pub struct CaptureArgs {
    #[arg(long, default_value = "manual")]
    pub source: String,
    #[arg(long, default_value = "text/plain")]
    pub mime: String,
    /// Processing skill the event's label links to.
    #[arg(long, default_value = "note")]
    pub label_skill: String,
    #[arg(long)]
    pub title: String,
    /// Event body. If absent, read from stdin.
    #[arg(long)]
    pub body: Option<String>,
    /// Candidate instance to pre-flag (stays in the inbox until
    /// `event assign`).
    #[arg(long)]
    pub instance: Option<String>,
    /// Event time (RFC-3339 UTC). Undated when absent.
    #[arg(long)]
    pub at: Option<String>,
    /// Caller-supplied event id. Server mints a ULID when absent.
    #[arg(long)]
    pub event_id: Option<String>,
    /// Inline JSON provenance value.
    #[arg(long)]
    pub provenance: Option<String>,
    /// `user` (default) or `system` (admin: bookkeeping about a run).
    #[arg(long)]
    pub kind: Option<String>,
}

/// A run's own surface — `progress` needs a run-bound bearer (the runner's
/// per-run agent token, which names the run); `usage` an admin one.
#[derive(Subcommand, Debug)]
pub enum RunCmd {
    /// Report the run's WHOLE plan as a snapshot: `--step "read=completed"
    /// --step "assess=in_progress"`. Status is pending | in_progress |
    /// completed | blocked.
    Progress {
        /// `<step>=<status>`, repeatable, in order.
        #[arg(long = "step", required = true)]
        steps: Vec<String>,
        /// The step in progress.
        #[arg(long)]
        current: Option<String>,
        /// A short free-text note.
        #[arg(long)]
        note: Option<String>,
    },
    /// Everything under a root event — its runs, cascades, changesets and
    /// drafts — as nodes with parents (`list_lineage`).
    Lineage {
        /// The root event id.
        #[arg(long)]
        root_event: String,
        /// `events`, `runs`, `drafts`, `tool_calls`; repeatable. Empty = all node types (`events`, `runs`, `drafts`).
        #[arg(long = "include")]
        include: Vec<String>,
        /// Events per page; 0 = the server's default.
        #[arg(long, default_value_t = 0)]
        limit: u32,
        /// Resume cursor from a previous page.
        #[arg(long)]
        cursor: Option<String>,
    },
    /// A finished run's transcript — every tool call, result, message and
    /// error the harness reported, redacted — one record per element
    /// (`fetch_blob{run_id}`).
    Transcript {
        #[arg(long)]
        run: String,
    },
    /// A run's recorded `/mcp` calls, oldest first (`--after <seq>` pages).
    ToolCalls {
        #[arg(long)]
        run: String,
        #[arg(long, default_value_t = 0)]
        limit: u32,
        #[arg(long, default_value_t = 0)]
        after: i64,
    },
    /// Usage and cost rolled up from finished runs (`usage_report`; needs
    /// an admin bearer): `--group-by skill,model --since 2026-10-01T00:00:00Z`.
    Usage(UsageArgs),
    /// Mint a run-bound bearer for an interactive agent working as
    /// `agent:<skill>` on your behalf (workbench backend P2-6).
    MintToken {
        #[arg(long)]
        skill: String,
        /// The lineage root to work under (default: the run is its own root).
        #[arg(long)]
        root_event: Option<String>,
        /// The page the run works on.
        #[arg(long)]
        target: Option<String>,
        /// Token life in seconds (default 1800).
        #[arg(long, default_value_t = 0)]
        ttl_secs: u64,
    },
}

#[derive(Args, Debug)]
pub struct UsageArgs {
    /// Axes to group by: skill, agent, page, model, day (comma-separated or repeated).
    #[arg(long = "group-by", value_delimiter = ',', required = true)]
    pub group_by: Vec<String>,
    /// RFC 3339, inclusive.
    #[arg(long)]
    pub since: Option<String>,
    /// RFC 3339, exclusive.
    #[arg(long)]
    pub until: Option<String>,
    /// Only this skill's runs.
    #[arg(long)]
    pub skill: Option<String>,
}

/// `run usage` — an admin tool, so `main` dials it with the admin client.
pub async fn usage(client: &escurel_client::AdminClient, a: UsageArgs) -> Result<Value> {
    let resp = client
        .usage_report(escurel_client::UsageReportRequest {
            group_by: a.group_by,
            since: a.since.unwrap_or_default(),
            until: a.until.unwrap_or_default(),
            skill: a.skill.unwrap_or_default(),
        })
        .await?;
    Ok(serde_json::to_value(resp)?)
}

/// Agent profiles (#823) as external agents use them (#829).
#[derive(Subcommand, Debug)]
pub enum AgentCmd {
    /// Tokens for an agent that runs outside escurel (Claude Code, Codex, Multica).
    #[command(subcommand)]
    Token(AgentTokenCmd),
}

#[derive(Subcommand, Debug)]
pub enum AgentTokenCmd {
    /// Issue a bearer that runs as the agent profile, confined by its scopes
    /// (`issue_agent_token`, admin). The token is printed once: store it where
    /// the harness reads it.
    Issue {
        /// The agent profile id (`markdown/instances/escurel-agent/<agent>.md`).
        agent: String,
        /// Token life: seconds, or a number with `h` / `d` (`12h`, `30d`).
        /// Default 30d, at most 90d.
        #[arg(long, value_parser = parse_ttl)]
        ttl: Option<u64>,
    },
    /// Revoke every token issued so far for the agent — external and run
    /// tokens alike (`revoke_agent_tokens`, admin). The gateway moves the
    /// page's `token_epoch` forward on its own clock; the next call with an
    /// older token is `agent_token_revoked`.
    Revoke {
        /// The agent profile id.
        agent: String,
    },
}

/// `3600`, `12h`, `30d` → seconds.
fn parse_ttl(raw: &str) -> Result<u64, String> {
    let raw = raw.trim();
    let (num, unit) = match raw.char_indices().last() {
        Some((i, 'h')) => (&raw[..i], 3600),
        Some((i, 'd')) => (&raw[..i], 86_400),
        Some((i, 's')) => (&raw[..i], 1),
        _ => (raw, 1),
    };
    num.parse::<u64>()
        .ok()
        .and_then(|n| n.checked_mul(unit))
        .filter(|n| *n > 0)
        .ok_or_else(|| format!("`{raw}` is not a duration (seconds, or e.g. `12h`, `30d`)"))
}

/// `agent token issue` — an admin tool, so `main` dials it with the admin client.
pub async fn issue_agent_token(
    client: &escurel_client::AdminClient,
    agent: String,
    ttl: Option<u64>,
) -> Result<Value> {
    let resp = client
        .issue_agent_token(escurel_client::IssueAgentTokenRequest {
            agent,
            ttl_secs: ttl.unwrap_or(0),
        })
        .await?;
    Ok(serde_json::to_value(resp)?)
}

/// `agent token revoke` — an admin tool, so `main` dials it with the admin
/// client. The gateway computes the epoch; this side only names the agent.
pub async fn revoke_agent_tokens(
    client: &escurel_client::AdminClient,
    agent: &str,
) -> Result<Value> {
    Ok(serde_json::to_value(
        client.revoke_agent_tokens(agent).await?,
    )?)
}

/// Runner processes that registered themselves (#818).
#[derive(Subcommand, Debug)]
pub enum RuntimeCmd {
    /// Every registered runtime with its harnesses (and CLI versions), labels,
    /// capacity and liveness — `online`, `stale`, `stopped` or `unknown`
    /// (`list_runtimes`).
    List,
}

/// Held writes — the review queue for `autonomy: review` skills.
#[derive(Subcommand, Debug)]
pub enum DraftCmd {
    /// Hold a finished write for a human instead of landing it. Content is
    /// read from stdin unless `--content` is given.
    Create(CreateDraftArgs),
    /// Everything still waiting for a decision, newest first.
    List {
        /// 0 means the server's default.
        #[arg(long, default_value_t = 0)]
        limit: u32,
        /// Print each draft's full proposed markdown, not just its head.
        #[arg(long)]
        full: bool,
    },
    /// What approving a held write would change — which frontmatter keys
    /// move, what happens to the body, and whether the target moved since
    /// the draft was taken. Reads nothing into the corpus.
    Diff {
        #[arg(long)]
        draft: String,
    },
    /// Land a held write. A target that moved since drafting conflicts and
    /// leaves the draft open.
    Promote {
        #[arg(long)]
        draft: String,
    },
    /// Refuse a held write. Nothing is written to the target.
    Discard {
        #[arg(long)]
        draft: String,
        #[arg(long, default_value = "")]
        reason: String,
    },
}

/// Branches: an isolated workspace whose writes never touch the base
/// timeline (#512).
#[derive(Subcommand, Debug)]
pub enum BranchCmd {
    /// Open a branch. Its name is also the scenario its pages carry.
    Create {
        #[arg(long)]
        name: String,
    },
    /// Every branch, newest first, including decided ones.
    List,
    /// Land a branch onto the base timeline. All-or-nothing.
    Merge {
        #[arg(long)]
        name: String,
    },
    /// Close a branch without landing anything.
    Abandon {
        #[arg(long)]
        name: String,
        #[arg(long, default_value = "")]
        reason: String,
    },
}

/// A run's held writes, decided together (#509 §1).
#[derive(Subcommand, Debug)]
pub enum ChangesetCmd {
    /// The review queue by RUN rather than by page.
    List {
        /// 0 means the server's default.
        #[arg(long, default_value_t = 0)]
        limit: u32,
    },
    /// Land every member as one decision. Nothing lands unless all of them
    /// can; safe to re-run if it was interrupted.
    Promote {
        #[arg(long)]
        changeset: String,
    },
    /// Refuse the whole proposal. Nothing is written to any target.
    Discard {
        #[arg(long)]
        changeset: String,
        #[arg(long, default_value = "")]
        reason: String,
    },
}

#[derive(Args, Debug)]
pub struct CreateDraftArgs {
    /// The page this write is FOR. It need not exist yet.
    #[arg(long)]
    pub target: String,
    /// The whole proposed markdown. If absent, read from stdin.
    #[arg(long)]
    pub content: Option<String>,
    /// The target's `content_sha256` at drafting time, from `page expand`.
    /// Pass an empty string to mean "I expect no page yet".
    #[arg(long)]
    pub base_sha256: Option<String>,
    /// The inbox event this draft answers.
    #[arg(long)]
    pub event: Option<String>,
}

#[derive(Subcommand, Debug)]
pub enum QueryCmd {
    /// Run a `[[query::<id>]]` report (declaring `target: [[skill::id]]`)
    /// against that sql_view instance's view; params are bound, not
    /// interpolated (issue #205). (The legacy `query run` /
    /// `run_stored_query` twin was retired — this is the one query
    /// surface.)
    Instance(QueryInstanceArgs),
}

#[derive(Args, Debug)]
pub struct QueryInstanceArgs {
    /// Query id or its `[[query::id]]` wikilink; its `target` names the
    /// sql_view instance to read.
    pub query_ref: String,
    /// JSON object of runtime parameters, e.g. `{"from":"2026-01-01"}`.
    #[arg(long, default_value = "{}")]
    pub params: String,
}

#[derive(Subcommand, Debug)]
pub enum ChatCmd {
    /// Append a message to a chat group. Content is read from stdin
    /// unless `--content` is given.
    Append(ChatAppendArgs),
    /// Read back a chat group's history.
    List(ChatListArgs),
}

#[derive(Args, Debug)]
pub struct ChatAppendArgs {
    #[arg(long, short = 'g')]
    pub group: String,
    /// `user` | `assistant` | `system` | `tool`.
    #[arg(long, default_value = "user")]
    pub role: String,
    /// Message content. If absent, read from stdin.
    #[arg(long)]
    pub content: Option<String>,
    #[arg(long)]
    pub author: Option<String>,
    /// Event time (RFC-3339 UTC). Server stamps `CURRENT_TIMESTAMP`
    /// when absent.
    #[arg(long)]
    pub ts: Option<String>,
    /// Inline JSON metadata.
    #[arg(long)]
    pub metadata: Option<String>,
    /// Caller-supplied message id. Server mints a ULID when absent.
    #[arg(long)]
    pub msg_id: Option<String>,
    /// Skip embedding.
    #[arg(long)]
    pub no_embed: bool,
    /// Page-bound chat groups only: SHA-256 of the page markdown you saw;
    /// refused with `revision_changed` when the page moved.
    #[arg(long)]
    pub page_revision_sha256: Option<String>,
}

#[derive(Args, Debug)]
pub struct ChatListArgs {
    #[arg(long, short = 'g')]
    pub group: String,
    /// Inclusive lower bound (RFC-3339).
    #[arg(long)]
    pub since: Option<String>,
    /// Exclusive upper bound (RFC-3339).
    #[arg(long)]
    pub until: Option<String>,
    /// 0 → server default (100); hard cap 1000.
    #[arg(long, default_value_t = 0)]
    pub limit: u32,
    /// Opaque cursor from a previous `next_cursor`.
    #[arg(long)]
    pub cursor: Option<String>,
    /// `asc` | `desc` (default `desc`).
    #[arg(long, default_value = "desc")]
    pub direction: String,
}

// --- dispatch ------------------------------------------------------

pub async fn run(client: &Client, cmd: Command) -> Result<Value> {
    match cmd {
        Command::Search(a) => search(client, a).await,
        Command::Resolve { wikilink } => resolve(client, wikilink).await,
        Command::Whoami => Ok(serde_json::to_value(client.whoami().await?)?),
        Command::Skill(SkillCmd::List) => list_skills(client).await,
        Command::Skill(SkillCmd::Export(a)) => crate::skill_io::export(client, a).await,
        Command::Skill(SkillCmd::Import(a)) => crate::skill_io::import(client, a).await,
        Command::Instance(InstanceCmd::List(a)) => list_instances(client, a).await,
        Command::Page(PageCmd::Expand(a)) => expand(client, a).await,
        Command::Page(PageCmd::Validate { page_id }) => validate(client, page_id).await,
        Command::Page(PageCmd::Update { page_id }) => update_page(client, page_id).await,
        Command::Page(PageCmd::Delete {
            page_id,
            base_version,
        }) => delete_page(client, page_id, base_version).await,
        Command::Page(PageCmd::Move { from, to }) => move_page(client, from, to).await,
        Command::Page(PageCmd::Purge { page_id }) => purge_page(client, page_id).await,
        Command::Page(PageCmd::Blob { page_id }) => fetch_blob(client, page_id).await,
        Command::Page(PageCmd::Snapshots { page_id }) => list_snapshots(client, page_id).await,
        Command::Page(PageCmd::OpAuthors { page_id }) => list_op_authors(client, page_id).await,
        Command::Link(LinkCmd::Neighbours(a)) => neighbours(client, a).await,
        Command::Provenance(ProvenanceCmd::Ancestry(a)) => provenance_ancestry(client, a).await,
        Command::Provenance(ProvenanceCmd::Drift(a)) => expectation_drift(client, a).await,
        Command::Provenance(ProvenanceCmd::Abandoned(a)) => abandoned_paths(client, a).await,
        Command::Provenance(ProvenanceCmd::Path(a)) => provenance_path(client, a).await,
        Command::Event(c) => event_cmd(client, c).await,
        Command::Run(c) => run_cmd(client, c).await,
        Command::Agent(AgentCmd::Token(_)) => {
            unreachable!("agent token issue|revoke handled in main (admin client)")
        }
        Command::Runtime(RuntimeCmd::List) => {
            Ok(serde_json::to_value(client.list_runtimes().await?)?)
        }
        Command::Draft(c) => draft_cmd(client, c).await,
        Command::Branch(c) => branch_cmd(client, c).await,
        Command::Changeset(c) => changeset_cmd(client, c).await,
        Command::Query(QueryCmd::Instance(a)) => query_instance(client, a).await,
        Command::Chat(ChatCmd::Append(a)) => chat_append(client, a).await,
        Command::Chat(ChatCmd::List(a)) => chat_list(client, a).await,
        Command::Session(c) => session_cmd(client, c).await,
        Command::Ingest(a) => ingest(client, a).await,
        // Local lifecycle / Admin / Ui are dispatched in main before reaching here.
        Command::Init(_)
        | Command::Workspace(_)
        | Command::Up(_)
        | Command::Down(_)
        | Command::Status
        | Command::Embedding(_)
        | Command::Uninstall(_)
        | Command::Doctor(_)
        | Command::Backup(_)
        | Command::Restore(_)
        | Command::Mirror(_) => unreachable!("local lifecycle commands handled in main"),
        Command::Admin(_) => unreachable!("admin handled by admin::run"),
        Command::Workflow(_) => unreachable!("workflow handled by workflow::run"),
        Command::Export(_) => unreachable!("export handled by export::cmd_export"),
        Command::Ui => unreachable!("ui handled by escurel_tui::run"),
    }
}

fn read_stdin(what: &str) -> Result<String> {
    let mut buf = String::new();
    std::io::stdin()
        .read_to_string(&mut buf)
        .with_context(|| format!("read {what} from stdin"))?;
    if buf.is_empty() {
        bail!("{what} is empty — pipe it into stdin");
    }
    Ok(buf)
}

async fn search(client: &Client, a: SearchArgs) -> Result<Value> {
    let resp = client
        .search(SearchRequest {
            q: a.q,
            k: a.k,
            page_kind: a.page_kind,
            skill: a.skill.unwrap_or_default(),
            ..Default::default()
        })
        .await?;
    let hits: Vec<Value> = resp
        .hits
        .into_iter()
        .map(|h| {
            json!({
                "page_id": h.page_id,
                "slug": opt(&h.slug),
                "skill": h.skill,
                "page_kind": h.page_kind,
                "anchor": opt(&h.anchor),
                "snippet": h.snippet,
                "score": h.score,
                "frontmatter_excerpt": json_or_null(&h.frontmatter_excerpt),
            })
        })
        .collect();
    Ok(json!({ "hits": hits, "granularity": opt(&resp.granularity) }))
}

async fn resolve(client: &Client, wikilink: String) -> Result<Value> {
    let resp = client
        .resolve(ResolveRequest {
            wikilink,
            ..Default::default()
        })
        .await?;
    Ok(json!({
        "exists": resp.exists,
        "parsed": resp.parsed.map(|p| json!({
            "skill": opt(&p.skill),
            "id": opt(&p.id),
            "anchor": opt(&p.anchor),
            "version": opt(&p.version),
            "alias": opt(&p.alias),
        })),
        "page": resp.page.map(page_ref),
    }))
}

async fn list_skills(client: &Client) -> Result<Value> {
    let resp = client.list_skills(ListSkillsRequest::default()).await?;
    let skills: Vec<Value> = resp
        .skills
        .into_iter()
        .map(|s| {
            let mut skill = json!({
                "id": s.id,
                "description": s.description,
                "required_frontmatter": s.required_frontmatter,
                "optional_frontmatter": s.optional_frontmatter,
                "is_event_typed": s.is_event_typed,
                // REQ-LAYER-04: `overlay` (tenant-authored, editable) or
                // `base@<pack>@<version>` (pack-imported, read-only).
                "layer": s.layer,
            });
            // REQ-LAYER-03: the shadowed base's pin, only when this
            // overlay shadows a pack skill of the same id.
            if let Some(shadows) = s.shadows {
                skill["shadows"] = json!(shadows);
            }
            // The declared policy and the workbench contract keys, as the
            // wire carries them: present only when declared.
            if let Some(a) = s.autonomy {
                skill["autonomy"] = json!(a);
            }
            if let Some(v) = s.summary {
                skill["summary"] = json!(v);
            }
            if let Some(v) = s.harness {
                skill["harness"] = json!(v);
            }
            // The tree vocabulary (folder / role / tags / title / resource), as on the wire.
            if let Some(v) = s.folder {
                skill["folder"] = json!(v);
            }
            if let Some(v) = s.role {
                skill["role"] = json!(v);
            }
            if !s.tags.is_empty() {
                skill["tags"] = json!(s.tags);
            }
            if let Some(v) = s.title {
                skill["title"] = json!(v);
            }
            if let Some(v) = s.resource {
                skill["resource"] = json!(v);
            }
            // The OKF provenance keys and Peacock's viewer, as on the wire.
            for (key, value) in [
                ("generated", s.generated),
                ("verified", s.verified),
                ("status", s.status),
                ("stale_after", s.stale_after),
            ] {
                if let Some(v) = value {
                    skill[key] = json!(v);
                }
            }
            if !s.sources.is_empty() {
                skill["sources"] = json!(s.sources);
            }
            if let Some(v) = s.viewer {
                skill["viewer"] = json!(v);
            }
            if !s.actions.is_empty() {
                skill["actions"] = json!(s.actions);
            }
            if let Some(c) = s.cascade {
                skill["cascade"] = serde_json::to_value(c).unwrap_or(Value::Null);
            }
            // The typed shapes (#508 / CR-7 / P3-5), as the wire carries
            // them: what one run takes, what the instances look like (with
            // each field's `render` hint), and the instance-body layout.
            // Omitted when the skill declares none, as on the wire.
            if !s.params.is_empty() {
                skill["params"] = serde_json::to_value(s.params).unwrap_or(Value::Null);
            }
            if !s.fields.is_empty() {
                skill["fields"] = serde_json::to_value(s.fields).unwrap_or(Value::Null);
            }
            if !s.blocks.is_empty() {
                skill["blocks"] = serde_json::to_value(s.blocks).unwrap_or(Value::Null);
            }
            skill
        })
        .collect();
    Ok(json!({ "skills": skills }))
}

async fn list_instances(client: &Client, a: InstanceListArgs) -> Result<Value> {
    let resp = client
        .list_instances(ListInstancesRequest {
            skill: a.skill,
            order_by_at: a.order_by_at,
            limit: a.limit,
            ..Default::default()
        })
        .await?;
    let instances: Vec<Value> = resp
        .instances
        .into_iter()
        .map(|i| {
            json!({
                "page_id": i.page_id,
                "skill": i.skill,
                "frontmatter": json_or_null(&i.frontmatter),
                "at": opt(&i.at),
            })
        })
        .collect();
    Ok(json!({ "instances": instances }))
}

async fn expand(client: &Client, a: ExpandArgs) -> Result<Value> {
    let resp = client
        .expand(ExpandRequest {
            page_id: a.page_id,
            anchor: String::new(),
            version: String::new(),
            as_of: a.as_of.unwrap_or_default(),
            scenario: a.scenario.unwrap_or_default(),
            full: a.full,
            raw: a.raw,
            render_viz: a.render_viz,
            viz_summary: a.viz_summary,
            viz_theme: a.viz_theme.map(|t| t.as_wire().to_owned()),
            viz_width: a.viz_width,
        })
        .await?;
    Ok(expand_json(resp))
}

fn expand_json(resp: escurel_client::ExpandResponse) -> Value {
    let mut out = json!({
        "page": resp.page.map(page_ref),
        "frontmatter": json_or_null(&resp.frontmatter),
        "body": resp.body,
        "blocks": resp.blocks.into_iter().map(|b| json!({
            "anchor": b.anchor,
            "content": b.content,
        })).collect::<Vec<_>>(),
        "wikilinks_out": resp.wikilinks_out.into_iter().map(|w| json!({
            "skill": opt(&w.skill),
            "id": opt(&w.id),
            "anchor": opt(&w.anchor),
            "version": opt(&w.version),
            "alias": opt(&w.alias),
        })).collect::<Vec<_>>(),
    });
    if let Some(sha) = resp.content_sha256 {
        out["content_sha256"] = json!(sha);
    }
    if let Some(version) = resp.version {
        out["version"] = json!(version);
    }
    if let Some(content) = resp.content {
        out["content"] = json!(content);
    }
    // Shadowed-base drift object (REQ-LAYER-03): printed only when the
    // server reports one (a tenant overlay shadowing a pack base skill).
    if let Some(shadow) = resp.shadow {
        out["shadow"] = shadow;
    }
    if let Some(proj) = resp.backend_projection {
        out["backend_projection"] = proj;
    }
    if let Some(viz) = resp.visualizations {
        out["visualizations"] = viz;
    }
    if let Some(rendered) = resp.rendered_viz {
        out["rendered_viz"] = rendered;
    }
    out
}

/// Parse an optional CLI string argument as JSON; empty/absent → `null`.
/// Malformed JSON is rejected with a clear usage error instead of being
/// silently wrapped as a JSON string.
fn parse_json_arg(flag: &str, s: Option<String>) -> Result<Value> {
    match s {
        None => Ok(Value::Null),
        Some(s) if s.trim().is_empty() => Ok(Value::Null),
        Some(s) => serde_json::from_str(&s)
            .with_context(|| format!("invalid JSON for {flag} (quote plain strings as \"...\")")),
    }
}

async fn validate(client: &Client, page_id: String) -> Result<Value> {
    let content = read_stdin("page body")?;
    let resp = client
        .validate(ValidateRequest {
            content,
            as_page_id: page_id,
        })
        .await?;
    Ok(json!({
        "ok": resp.ok,
        "issues": resp.issues.into_iter().map(|i| json!({
            "severity": i.severity,
            "code": i.code,
            "family": i.family,
            "message": i.message,
            "location": opt(&i.location),
            "suggestion": i.suggestion,
        })).collect::<Vec<_>>(),
    }))
}

async fn update_page(client: &Client, page_id: String) -> Result<Value> {
    let content = read_stdin("page body")?;
    let resp = client
        .update_page(UpdatePageRequest {
            page_id,
            content,
            ..Default::default()
        })
        .await?;
    Ok(json!({
        "ok": resp.ok,
        "issues": resp.issues.into_iter().map(|i| json!({
            "severity": i.severity,
            "code": i.code,
            "family": i.family,
            "message": i.message,
            "location": opt(&i.location),
            "suggestion": i.suggestion,
        })).collect::<Vec<_>>(),
        "new_version": opt(&resp.new_version),
    }))
}

async fn purge_page(client: &Client, page_id: String) -> Result<Value> {
    let resp = client.purge_page(PurgePageRequest { page_id }).await?;
    Ok(json!({
        "ok": resp.ok,
        "issues": resp.issues.into_iter().map(|i| json!({
            "severity": i.severity,
            "code": i.code,
            "family": i.family,
            "message": i.message,
            "location": opt(&i.location),
            "suggestion": i.suggestion,
        })).collect::<Vec<_>>(),
        "page_id": opt(&resp.page_id),
    }))
}

async fn move_page(client: &Client, from: String, to: String) -> Result<Value> {
    let resp = client.move_page(MovePageRequest { from, to }).await?;
    Ok(json!({
        "ok": resp.ok,
        "issues": resp.issues.into_iter().map(|i| json!({
            "severity": i.severity,
            "code": i.code,
            "family": i.family,
            "message": i.message,
            "location": opt(&i.location),
            "suggestion": i.suggestion,
        })).collect::<Vec<_>>(),
        "from": opt(&resp.from),
        "to": opt(&resp.to),
    }))
}

async fn delete_page(
    client: &Client,
    page_id: String,
    base_version: Option<String>,
) -> Result<Value> {
    let resp = client
        .delete_page(DeletePageRequest {
            page_id,
            base_version: base_version.unwrap_or_default(),
        })
        .await?;
    Ok(json!({
        "ok": resp.ok,
        "issues": resp.issues.into_iter().map(|i| json!({
            "severity": i.severity,
            "code": i.code,
            "family": i.family,
            "message": i.message,
            "location": opt(&i.location),
            "suggestion": i.suggestion,
        })).collect::<Vec<_>>(),
        "page_id": opt(&resp.page_id),
    }))
}

async fn fetch_blob(client: &Client, page_id: String) -> Result<Value> {
    Ok(client
        .call_raw("fetch_blob", json!({ "page_id": page_id }))
        .await?)
}

async fn list_snapshots(client: &Client, page_id: String) -> Result<Value> {
    Ok(client
        .call_raw("list_snapshots", json!({ "page_id": page_id }))
        .await?)
}

async fn list_op_authors(client: &Client, page_id: String) -> Result<Value> {
    Ok(client
        .call_raw("list_op_authors", json!({ "page_id": page_id }))
        .await?)
}

/// The three live-CRDT session tools are raw pass-throughs: the CLI
/// carries the base64 op bytes verbatim, so it stays independent of the
/// Loro wire format. A co-editing peer (browser, editor) is the real
/// driver; the CLI is here for scripted open/apply/close.
async fn session_cmd(client: &Client, cmd: SessionCmd) -> Result<Value> {
    let (tool, args) = match cmd {
        SessionCmd::Open { page_id, draft_id } => {
            let mut args = json!({});
            if let Some(page_id) = page_id {
                args["page_id"] = json!(page_id);
            }
            if let Some(draft_id) = draft_id {
                args["draft_id"] = json!(draft_id);
            }
            ("open_session", args)
        }
        SessionCmd::Apply(a) => {
            let op = match a.op {
                Some(o) => o,
                None => read_stdin("op blob")?,
            };
            ("apply_op", json!({ "session": a.session, "op": op.trim() }))
        }
        SessionCmd::Close { session, no_commit } => (
            "close_session",
            json!({ "session": session, "commit": !no_commit }),
        ),
    };
    Ok(client.call_raw(tool, args).await?)
}

/// Infer a standard MIME type from a file extension.
fn infer_mime_from_path(path: &std::path::Path) -> Option<&'static str> {
    escurel_types::mime::infer_mime_from_path(path)
}

/// Resolve the content type for `path` using the explicit override when
/// provided, or falling back to extension inference.
fn resolve_mime<'a>(path: &std::path::Path, explicit: Option<&'a str>) -> Result<&'a str> {
    if let Some(mime) = explicit.map(str::trim).filter(|m| !m.is_empty()) {
        return Ok(mime);
    }
    infer_mime_from_path(path).ok_or_else(|| {
        anyhow::anyhow!(
            "cannot infer content type for `{}` (unknown or missing extension); \
             pass `--content-type <mime>` explicitly \
             (supported extensions: {})",
            path.display(),
            escurel_types::mime::SUPPORTED_EXTENSIONS_LABEL
        )
    })
}

/// Return true for OS metadata and Office lock/temp files skipped by default.
fn is_ignored_temp_file(path: &std::path::Path) -> bool {
    escurel_types::ignore::is_ignored_temp_file(path)
}

/// Collect candidate files from `paths`, walking directories deterministically
/// without following symlinks.
fn collect_ingest_entries(
    paths: &[std::path::PathBuf],
    recursive: bool,
) -> Result<Vec<(std::path::PathBuf, bool)>> {
    let mut out = Vec::new();
    for path in paths {
        let meta = std::fs::symlink_metadata(path)
            .with_context(|| format!("path does not exist: {}", path.display()))?;
        if meta.file_type().is_symlink() {
            bail!("refusing to follow symlink input path: {}", path.display());
        }
        if meta.is_dir() {
            walk_dir_entries(path, recursive, &mut out)?;
        } else {
            out.push((path.clone(), false));
        }
    }
    Ok(out)
}

fn walk_dir_entries(
    dir: &std::path::Path,
    recursive: bool,
    out: &mut Vec<(std::path::PathBuf, bool)>,
) -> Result<()> {
    let max_depth = if recursive { usize::MAX } else { 1 };
    let walker = walkdir::WalkDir::new(dir)
        .follow_links(false)
        .max_depth(max_depth)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|e| {
            if e.depth() == 0 {
                return true;
            }
            if e.file_type().is_symlink() {
                return false;
            }
            if e.file_type().is_dir() {
                let name = e.file_name().to_string_lossy();
                return !escurel_types::ignore::is_ignored_dir_name(&name);
            }
            true
        });

    for entry in walker {
        let entry = entry.with_context(|| format!("walk directory {}", dir.display()))?;
        if entry.depth() > 0 && entry.file_type().is_file() {
            out.push((entry.into_path(), true));
        }
    }
    Ok(())
}

/// Check if bytes with `sha256` (`sha256:<hex>`) are already indexed with `status == "ok"`
/// on the server so we can skip uploading identical file bytes.
async fn check_already_indexed(
    client: &Client,
    sha256: &str,
    skill: Option<&str>,
) -> Option<String> {
    let hex = sha256.strip_prefix("sha256:")?;
    let slug = format!("doc-{}", &hex[..12.min(hex.len())]);
    let wikilink = match skill {
        Some(sk) => format!("[[{sk}::{slug}]]"),
        None => format!("[[{slug}]]"),
    };
    let resolved = client
        .resolve(ResolveRequest {
            wikilink,
            ..Default::default()
        })
        .await
        .ok()?;
    if !resolved.exists {
        return None;
    }
    let page_id = resolved.page?.page_id;
    let expanded = client
        .expand(ExpandRequest {
            page_id: page_id.clone(),
            ..Default::default()
        })
        .await
        .ok()?;
    let backend = expanded.frontmatter.get("backend_ref")?;
    let matches_blob = backend.get("blob_id").and_then(Value::as_str) == Some(sha256);
    let status_ok = backend.get("status").and_then(Value::as_str) == Some("ok");
    (matches_blob && status_ok).then_some(page_id)
}

/// The `title:` a Markdown file declares in its frontmatter. Anything unusable
/// (other type, not UTF-8, no or malformed frontmatter, blank or non-string
/// title) is `None`: a title is never a reason to refuse an upload.
fn markdown_title(path: &std::path::Path, mime: &str, bytes: &[u8]) -> Option<String> {
    let markdown =
        mime.split(';')
            .next()
            .is_some_and(|m| m.trim().eq_ignore_ascii_case("text/markdown"))
            || path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown")
            });
    if !markdown {
        return None;
    }
    let (fields, _body) = escurel_md::split_frontmatter(std::str::from_utf8(bytes).ok()?).ok()?;
    let title = fields.get("title")?.as_str()?.trim();
    (!title.is_empty()).then(|| title.to_owned())
}

async fn ingest(client: &Client, a: IngestArgs) -> Result<Value> {
    if let Some(uri) = a.uri.as_deref() {
        return Ok(client
            .ingest_upload_uri(
                uri,
                a.content_type.as_deref(),
                a.title,
                a.skill,
                a.park_in_inbox,
            )
            .await?);
    }

    let batch_mode =
        a.recursive || a.paths.len() > 1 || a.paths.first().is_some_and(|p| p.is_dir());

    if !batch_mode {
        let file = &a.paths[0];
        let mime = resolve_mime(file, a.content_type.as_deref())?;
        let bytes = std::fs::read(file).with_context(|| format!("read {}", file.display()))?;
        let title = a.title.or_else(|| markdown_title(file, mime, &bytes));
        let filename = file.file_name().map(|n| n.to_string_lossy().into_owned());
        return Ok(client
            .ingest_upload_with_options(mime, &bytes, title, a.skill, filename, a.park_in_inbox)
            .await?);
    }

    let entries = collect_ingest_entries(&a.paths, a.recursive)?;
    let mut indexed = 0usize;
    let mut skipped = 0usize;
    let mut failed = 0usize;
    let mut files = Vec::with_capacity(entries.len());

    for (path, from_dir) in entries {
        let path_str = path.display().to_string();
        if is_ignored_temp_file(&path) {
            skipped += 1;
            files.push(json!({
                "path": path_str,
                "status": "skipped",
                "reason": "ignored_temp_file",
            }));
            continue;
        }
        let mime = match resolve_mime(&path, a.content_type.as_deref()) {
            Ok(m) => m,
            Err(e) => {
                if from_dir {
                    skipped += 1;
                    files.push(json!({
                        "path": path_str,
                        "status": "skipped",
                        "reason": "unsupported_type",
                    }));
                } else {
                    failed += 1;
                    files.push(json!({
                        "path": path_str,
                        "status": "failed",
                        "reason": e.to_string(),
                    }));
                }
                continue;
            }
        };
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                failed += 1;
                files.push(json!({
                    "path": path_str,
                    "status": "failed",
                    "content_type": mime,
                    "reason": format!("read failed: {e}"),
                }));
                continue;
            }
        };
        let sha256 = escurel_types::pack::content_hash(&bytes);
        if let Some(existing_page_id) =
            check_already_indexed(client, &sha256, a.skill.as_deref()).await
        {
            skipped += 1;
            files.push(json!({
                "path": path_str,
                "status": "skipped",
                "reason": "unchanged",
                "content_type": mime,
                "sha256": sha256,
                "page_id": existing_page_id,
            }));
            continue;
        }

        let title = a
            .title
            .clone()
            .or_else(|| markdown_title(&path, mime, &bytes))
            .or_else(|| path.file_name().map(|n| n.to_string_lossy().into_owned()));

        match client
            .ingest_upload_with_options(
                mime,
                &bytes,
                title,
                a.skill.clone(),
                path.file_name().map(|n| n.to_string_lossy().into_owned()),
                a.park_in_inbox,
            )
            .await
        {
            Ok(resp) => match resp.get("status").and_then(Value::as_str) {
                Some("inbox") => {
                    indexed += 1;
                    files.push(json!({
                        "path": path_str,
                        "status": "inbox",
                        "content_type": mime,
                        "sha256": sha256,
                        "event_id": resp.get("event_id").cloned().unwrap_or(Value::Null),
                        "blob_id": resp.get("blob_id").cloned().unwrap_or(Value::Null),
                    }));
                }
                Some("existing_document" | "duplicate") => {
                    skipped += 1;
                    files.push(json!({
                        "path": path_str,
                        "status": "skipped",
                        "reason": "already_indexed",
                        "content_type": mime,
                        "sha256": sha256,
                        "page_id": resp.get("page_id").cloned().unwrap_or(Value::Null),
                    }));
                }
                Some("materialised") => {
                    indexed += 1;
                    files.push(json!({
                        "path": path_str,
                        "status": "indexed",
                        "content_type": mime,
                        "sha256": sha256,
                        "page_id": resp.get("page_id").cloned().unwrap_or(Value::Null),
                        "chunk_count": resp.get("chunk_count").cloned().unwrap_or(Value::Null),
                    }));
                }
                Some(other) => {
                    failed += 1;
                    let reason = resp
                        .get("issue")
                        .and_then(|i| i.get("message"))
                        .and_then(Value::as_str)
                        .unwrap_or(other);
                    files.push(json!({
                        "path": path_str,
                        "status": "failed",
                        "content_type": mime,
                        "sha256": sha256,
                        "reason": reason,
                    }));
                }
                None => {
                    failed += 1;
                    files.push(json!({
                        "path": path_str,
                        "status": "failed",
                        "content_type": mime,
                        "sha256": sha256,
                        "reason": "unexpected response from server",
                    }));
                }
            },
            Err(e) => {
                failed += 1;
                files.push(json!({
                    "path": path_str,
                    "status": "failed",
                    "content_type": mime,
                    "sha256": sha256,
                    "reason": e.to_string(),
                }));
            }
        }
    }

    Ok(json!({
        "indexed": indexed,
        "skipped": skipped,
        "failed": failed,
        "files": files,
    }))
}

async fn neighbours(client: &Client, a: NeighboursArgs) -> Result<Value> {
    let resp = client
        .neighbours(NeighboursRequest {
            page_id: a.page_id,
            direction: a.direction,
            link_skill: a.link_skill.unwrap_or_default(),
            as_of: a.as_of.unwrap_or_default(),
            scenario: a.scenario.unwrap_or_default(),
        })
        .await?;
    let mut edges: Vec<Value> = resp
        .edges
        .into_iter()
        .map(|e| {
            json!({
                "src_page": e.src_page,
                "dst_page": e.dst_page,
                "link_skill": e.link_skill,
                "link_version": opt(&e.link_version),
                "dst_anchor": opt(&e.dst_anchor),
            })
        })
        .collect();
    if a.limit > 0 {
        edges.truncate(a.limit as usize);
    }
    Ok(json!({ "edges": edges }))
}

async fn provenance_ancestry(client: &Client, a: AncestryArgs) -> Result<Value> {
    let resp = client
        .provenance_ancestry(ProvenanceAncestryRequest {
            page_id: a.page_id,
            to_page: String::new(),
            direction: a.direction,
            relations: a.relations,
            max_hops: a.max_hops,
            as_of: a.as_of.unwrap_or_default(),
        })
        .await?;
    let hops: Vec<Value> = resp
        .hops
        .into_iter()
        .map(|h| {
            json!({
                "page_id": h.page_id,
                "skill": h.skill,
                "relation": opt(&h.relation),
                "depth": h.depth,
            })
        })
        .collect();
    Ok(json!({ "hops": hops }))
}

async fn expectation_drift(client: &Client, a: DriftArgs) -> Result<Value> {
    let resp = client
        .provenance_report(ProvenanceReportRequest {
            kind: "drift".to_owned(),
            skill: a.skill.unwrap_or_default(),
        })
        .await?;
    Ok(json!({ "rows": resp.rows }))
}

async fn abandoned_paths(client: &Client, a: AbandonedArgs) -> Result<Value> {
    let resp = client
        .provenance_report(ProvenanceReportRequest {
            kind: "abandoned".to_owned(),
            skill: a.skill.unwrap_or_default(),
        })
        .await?;
    Ok(json!({ "rows": resp.rows }))
}

async fn provenance_path(client: &Client, a: PathArgs) -> Result<Value> {
    let resp = client
        .provenance_path(ProvenancePathRequest {
            from_page: a.from_page,
            to_page: a.to_page,
            direction: a.direction,
            relations: a.relations,
            max_hops: a.max_hops,
        })
        .await?;
    Ok(json!({ "reachable": resp.reachable, "path": resp.path, "depth": resp.depth }))
}

async fn run_cmd(client: &Client, cmd: RunCmd) -> Result<Value> {
    match cmd {
        RunCmd::Progress {
            steps,
            current,
            note,
        } => {
            let plan = steps
                .iter()
                .map(|s| {
                    let (step, status) = s.rsplit_once('=').ok_or_else(|| {
                        anyhow::anyhow!("--step expects <step>=<status>, got `{s}`")
                    })?;
                    Ok(escurel_client::PlanStep {
                        step: step.to_owned(),
                        status: status.to_owned(),
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            let resp = client
                .report_progress(escurel_client::ReportProgressRequest {
                    plan,
                    current: current.unwrap_or_default(),
                    note: note.unwrap_or_default(),
                })
                .await?;
            Ok(json!({
                "ok": resp.ok,
                "event_id": resp.event_id,
                "run_id": resp.run_id,
                "steps": resp.steps,
            }))
        }
        RunCmd::Usage(_) => bail!("`run usage` is dialled with the admin client"),
        RunCmd::Lineage {
            root_event,
            include,
            limit,
            cursor,
        } => {
            let resp = client
                .list_lineage(escurel_client::ListLineageRequest {
                    root_event_id: root_event,
                    include,
                    limit,
                    cursor: cursor.unwrap_or_default(),
                })
                .await?;
            Ok(serde_json::to_value(resp)?)
        }
        RunCmd::Transcript { run } => {
            use base64::Engine as _;
            let resp = client
                .fetch_blob(escurel_client::FetchBlobRequest {
                    run_id: run.clone(),
                    ..Default::default()
                })
                .await?;
            let blob = resp
                .blob
                .ok_or_else(|| anyhow::anyhow!("run `{run}` returned no transcript"))?;
            let bytes = base64::engine::general_purpose::STANDARD.decode(blob.bytes_base64)?;
            let records = String::from_utf8_lossy(&bytes)
                .lines()
                .filter(|l| !l.trim().is_empty())
                .map(serde_json::from_str)
                .collect::<Result<Vec<Value>, _>>()?;
            Ok(json!({ "run_id": run, "records": records }))
        }
        RunCmd::ToolCalls { run, limit, after } => {
            let resp = client
                .get_run_tool_calls(escurel_client::GetRunToolCallsRequest {
                    run_id: run,
                    limit,
                    after,
                })
                .await?;
            Ok(serde_json::to_value(resp)?)
        }
        RunCmd::MintToken {
            skill,
            root_event,
            target,
            ttl_secs,
        } => {
            let resp = client
                .mint_agent_token(escurel_client::MintAgentTokenRequest {
                    skill,
                    root_event_id: root_event.unwrap_or_default(),
                    target_page_id: target.unwrap_or_default(),
                    ttl_secs,
                    ..Default::default()
                })
                .await?;
            Ok(serde_json::to_value(resp)?)
        }
    }
}

async fn event_cmd(client: &Client, cmd: EventCmd) -> Result<Value> {
    match cmd {
        EventCmd::Capture(a) => {
            let body = match a.body {
                Some(b) => b,
                None => read_stdin("event body")?,
            };
            let stored = client
                .capture_event(CaptureEventRequest {
                    event_id: a.event_id.unwrap_or_default(),
                    at: a.at.unwrap_or_default(),
                    source: a.source,
                    mime: a.mime,
                    label_skill: a.label_skill,
                    instance_page_id: a.instance.unwrap_or_default(),
                    title: a.title,
                    body,
                    provenance: parse_json_arg("--provenance", a.provenance)?,
                    kind: a.kind.unwrap_or_default(),
                })
                .await?;
            Ok(event(stored))
        }
        EventCmd::Inbox {
            limit,
            include_system,
            since,
            label,
            source,
            oldest_first,
            include_drafts,
            include_summary,
        } => {
            let resp = client
                .list_inbox(ListInboxRequest {
                    limit,
                    include_system,
                    since: since.unwrap_or_default(),
                    label_skill: label.unwrap_or_default(),
                    source: source.unwrap_or_default(),
                    oldest_first,
                    include_drafts,
                    include_summary,
                    ..Default::default()
                })
                .await?;
            let mut out =
                json!({ "events": resp.events.into_iter().map(event).collect::<Vec<_>>() });
            if let Some(checked_at) = resp.checked_at {
                out["checked_at"] = json!(checked_at);
            }
            if let Some(drafts) = resp.drafts {
                out["drafts"] = Value::Array(drafts);
            }
            if let Some(summary) = resp.summary {
                out["summary"] = summary;
            }
            Ok(out)
        }
        EventCmd::List {
            instance,
            root_event,
            run,
            label,
            kind,
            include_system,
            newest_first,
            limit,
            since,
            until,
        } => {
            if instance.is_none() && root_event.is_none() && run.is_none() && label.is_none() {
                anyhow::bail!(
                    "event list: one of --instance, --root-event, --run or --label is required"
                );
            }
            let resp = client
                .list_events(ListEventsRequest {
                    instance_page_id: instance.unwrap_or_default(),
                    root_event_id: root_event.unwrap_or_default(),
                    run_id: run.unwrap_or_default(),
                    label_skill: label.unwrap_or_default(),
                    kind: kind.unwrap_or_default(),
                    include_system,
                    newest_first,
                    limit,
                    since: since.unwrap_or_default(),
                    until: until.unwrap_or_default(),
                    ..Default::default()
                })
                .await?;
            Ok(json!({ "events": resp.events.into_iter().map(event).collect::<Vec<_>>() }))
        }
        EventCmd::Assign { event, instance } => {
            let ack = client
                .assign_event(AssignEventRequest {
                    event_id: event,
                    instance_page_id: instance,
                })
                .await?;
            Ok(json!({
                "event_id": ack.event_id,
                "instance_page_id": ack.instance_page_id,
            }))
        }
    }
}

/// Extract a readable single-line title or body preview from draft markdown
/// for `--format table` output (skipping YAML frontmatter delimiters so tables
/// never display bare `---`).
pub(crate) fn draft_preview(content: &str) -> String {
    let mut fm_title: Option<&str> = None;
    let body = if let Some(rest) = content
        .strip_prefix("---\n")
        .or_else(|| content.strip_prefix("---\r\n"))
    {
        if let Some((fm, after)) = rest
            .split_once("\n---\n")
            .or_else(|| rest.split_once("\n---\r\n"))
        {
            for line in fm.lines() {
                if let Some(val) = line.strip_prefix("title:") {
                    let trimmed = val.trim().trim_matches('"').trim_matches('\'').trim();
                    if !trimmed.is_empty() {
                        fm_title = Some(trimmed);
                        break;
                    }
                }
            }
            after
        } else {
            rest
        }
    } else {
        content
    };

    let candidate = fm_title
        .or_else(|| {
            body.lines()
                .map(|l| l.trim().trim_start_matches('#').trim())
                .find(|l| !l.is_empty())
        })
        .or_else(|| {
            content
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty() && *l != "---")
        })
        .unwrap_or("");

    const MAX_CHARS: usize = 80;
    if candidate.chars().count() > MAX_CHARS {
        let mut s: String = candidate.chars().take(MAX_CHARS - 1).collect();
        s.push('…');
        s
    } else {
        candidate.to_owned()
    }
}

/// Render one draft. JSON output always carries the full proposed markdown;
/// table mode swaps `content` for [`draft_preview`] unless `--full` is passed.
pub(crate) fn draft_json(d: escurel_client::Draft, full: bool) -> Value {
    let content = if full {
        json!(d.content)
    } else {
        json!(draft_preview(&d.content))
    };
    json!({
        "draft_id": d.draft_id,
        "target_page_id": d.target_page_id,
        "content": content,
        "content_sha256": d.content_sha256,
        "base_sha256": d.base_sha256,
        "author": d.author,
        "event_id": d.event_id,
        "status": d.status,
        "created_at": d.created_at,
    })
}

async fn branch_cmd(client: &Client, cmd: BranchCmd) -> Result<Value> {
    match cmd {
        BranchCmd::Create { name } => {
            let resp = client
                .create_branch(BranchRequest {
                    name,
                    reason: String::new(),
                })
                .await?;
            Ok(json!({ "ok": resp.ok, "branch": resp.branch, "issues": resp.issues }))
        }
        BranchCmd::List => {
            let resp = client.list_branches().await?;
            Ok(json!({ "branches": resp.branches }))
        }
        BranchCmd::Merge { name } => {
            let resp = client
                .merge_branch(BranchRequest {
                    name,
                    reason: String::new(),
                })
                .await?;
            Ok(json!({
                "ok": resp.ok,
                "name": resp.name,
                "results": resp.results,
                "partial": resp.partial,
                "issues": resp.issues,
            }))
        }
        BranchCmd::Abandon { name, reason } => {
            let resp = client
                .abandon_branch(BranchRequest { name, reason })
                .await?;
            Ok(json!({ "ok": resp.ok, "name": resp.name, "reason": resp.reason }))
        }
    }
}

async fn changeset_cmd(client: &Client, cmd: ChangesetCmd) -> Result<Value> {
    match cmd {
        ChangesetCmd::List { limit } => {
            let resp = client
                .list_changesets(ListChangesetsRequest { limit })
                .await?;
            Ok(json!({ "changesets": resp.changesets }))
        }
        ChangesetCmd::Promote { changeset } => {
            let resp = client
                .promote_changeset(DecideChangesetRequest {
                    changeset_id: changeset,
                    reason: String::new(),
                })
                .await?;
            Ok(json!({
                "ok": resp.ok,
                "changeset_id": resp.changeset_id,
                "results": resp.results,
                "already_decided": resp.already_decided,
                "partial": resp.partial,
                "issues": resp.issues,
            }))
        }
        ChangesetCmd::Discard { changeset, reason } => {
            let resp = client
                .discard_changeset(DecideChangesetRequest {
                    changeset_id: changeset,
                    reason,
                })
                .await?;
            Ok(json!({ "ok": resp.ok, "discarded": resp.discarded, "issues": resp.issues }))
        }
    }
}

async fn draft_cmd(client: &Client, cmd: DraftCmd) -> Result<Value> {
    match cmd {
        DraftCmd::Create(a) => {
            let content = match a.content {
                Some(c) => c,
                None => read_stdin("draft content")?,
            };
            let resp = client
                .create_draft(CreateDraftRequest {
                    target_page_id: a.target,
                    content,
                    base_sha256: a.base_sha256,
                    event_id: a.event.unwrap_or_default(),
                })
                .await?;
            Ok(json!({
                "ok": resp.ok,
                "draft": resp.draft.map(|d| draft_json(d, true)),
                "issues": resp.issues,
            }))
        }
        DraftCmd::List { limit, full: _ } => {
            let resp = client.list_drafts(ListDraftsRequest { limit }).await?;
            Ok(json!({
                "drafts": resp
                    .drafts
                    .into_iter()
                    .map(|d| draft_json(d, true))
                    .collect::<Vec<_>>(),
            }))
        }
        DraftCmd::Diff { draft } => {
            let resp = client
                .diff_draft(DiffDraftRequest { draft_id: draft })
                .await?;
            Ok(json!({
                "ok": resp.ok,
                "target_page_id": resp.target_page_id,
                "exists": resp.exists,
                "base_moved": resp.base_moved,
                "frontmatter_changes": resp.frontmatter_changes,
                "block_changes": resp.block_changes,
                "issues": resp.issues,
            }))
        }
        DraftCmd::Promote { draft } => {
            let resp = client
                .promote_draft(DecideDraftRequest {
                    draft_id: draft,
                    reason: String::new(),
                })
                .await?;
            Ok(json!({
                "ok": resp.ok,
                "issues": resp.issues,
                "head_content": resp.head_content,
            }))
        }
        DraftCmd::Discard { draft, reason } => {
            let resp = client
                .discard_draft(DecideDraftRequest {
                    draft_id: draft,
                    reason,
                })
                .await?;
            Ok(json!({ "ok": resp.ok, "issues": resp.issues }))
        }
    }
}

async fn query_instance(client: &Client, a: QueryInstanceArgs) -> Result<Value> {
    let resp = client
        .query_instance(QueryInstanceRequest {
            query_ref: a.query_ref,
            params: parse_json_arg("--params", Some(a.params))?,
        })
        .await?;
    Ok(json!({
        "rows": json_or_null(&resp.rows),
        "schema": resp.schema.into_iter().map(|c| json!({
            "name": c.name,
            "type": c.type_name,
        })).collect::<Vec<_>>(),
        "truncated": resp.truncated,
    }))
}

async fn chat_append(client: &Client, a: ChatAppendArgs) -> Result<Value> {
    let content = match a.content {
        Some(c) => c,
        None => read_stdin("message content")?,
    };
    let resp = client
        .append_message(AppendMessageRequest {
            chat_group_id: a.group,
            role: a.role,
            content,
            author: a.author.unwrap_or_default(),
            ts: a.ts.unwrap_or_default(),
            metadata: parse_json_arg("--metadata", a.metadata)?,
            msg_id: a.msg_id.unwrap_or_default(),
            embed: !a.no_embed,
            page_revision_sha256: a.page_revision_sha256.unwrap_or_default(),
        })
        .await?;
    Ok(json!({ "msg_id": resp.msg_id, "ts": resp.ts }))
}

async fn chat_list(client: &Client, a: ChatListArgs) -> Result<Value> {
    let resp = client
        .list_messages(ListMessagesRequest {
            chat_group_id: a.group,
            since: a.since.unwrap_or_default(),
            until: a.until.unwrap_or_default(),
            limit: a.limit,
            cursor: a.cursor.unwrap_or_default(),
            direction: a.direction,
        })
        .await?;
    Ok(json!({
        "messages": resp.messages.into_iter().map(|m| json!({
            "chat_group_id": m.chat_group_id,
            "msg_id": m.msg_id,
            "ts": m.ts,
            "role": m.role,
            "author": opt(m.author.as_deref().unwrap_or("")),
            "content": m.content,
            "metadata": m.metadata.as_ref().map(json_or_null).unwrap_or(Value::Null),
            "embedded": m.embedded,
        })).collect::<Vec<_>>(),
        "next_cursor": opt(resp.next_cursor.as_deref().unwrap_or("")),
    }))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{infer_mime_from_path, is_ignored_temp_file, markdown_title, resolve_mime};

    #[test]
    fn infer_mime_covers_standard_extensions_case_insensitively() {
        let cases = [
            ("report.pdf", "application/pdf"),
            (
                "MEMO.DOCX",
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            ),
            (
                "deck.pptx",
                "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            ),
            (
                "budget.xlsx",
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            ),
            ("readme.md", "text/markdown"),
            ("notes.markdown", "text/markdown"),
            ("plain.txt", "text/plain"),
            ("data.csv", "text/csv"),
            ("config.json", "application/json"),
        ];
        for (file, expected) in cases {
            assert_eq!(
                infer_mime_from_path(Path::new(file)),
                Some(expected),
                "extension mismatch for {file}"
            );
        }
        assert_eq!(infer_mime_from_path(Path::new("archive.bin")), None);
        assert_eq!(infer_mime_from_path(Path::new("noext")), None);
    }

    #[test]
    fn markdown_title_reads_frontmatter_and_never_fails() {
        let md = |raw: &[u8]| markdown_title(Path::new("n.md"), "text/markdown", raw);
        for (raw, want) in [
            ("---\ntitle: Plain\n---\nx", Some("Plain")),
            ("---\ntitle: \"Q4: Plan\"\n---\nx", Some("Q4: Plan")),
            ("---\r\ntitle: Crlf\r\n---\r\nx", Some("Crlf")),
            ("\u{feff}---\ntitle: Bom\n---\nx", Some("Bom")),
            ("---\ntitle: \"  \"\n---\nx", None),
            ("---\ntitle: 42\n---\nx", None),
            ("---\ntitle: [unclosed\n---\nx", None),
            ("---\ntitle: Unterminated\n", None),
            ("# title: none\n", None),
        ] {
            assert_eq!(md(raw.as_bytes()).as_deref(), want, "{raw:?}");
        }
        assert_eq!(md(b"---\ntitle: \xff\n---\n"), None);
        let raw = b"---\ntitle: T\n---\n";
        assert_eq!(markdown_title(Path::new("n.txt"), "text/plain", raw), None);
        assert!(markdown_title(Path::new("n.markdown"), "text/plain", raw).is_some());
        assert!(markdown_title(Path::new("n"), "text/markdown; charset=utf-8", raw).is_some());
    }

    #[test]
    fn resolve_mime_prefers_explicit_override() {
        assert_eq!(
            resolve_mime(Path::new("unknown.xyz"), Some("text/plain")).unwrap(),
            "text/plain"
        );
        assert_eq!(
            resolve_mime(Path::new("notes.md"), Some("text/plain")).unwrap(),
            "text/plain"
        );
        assert!(resolve_mime(Path::new("unknown.xyz"), None).is_err());
    }

    #[test]
    fn ignored_temp_file_patterns() {
        assert!(is_ignored_temp_file(Path::new("docs/~$draft.docx")));
        assert!(is_ignored_temp_file(Path::new(".DS_Store")));
        assert!(is_ignored_temp_file(Path::new("folder/Thumbs.db")));
        assert!(is_ignored_temp_file(Path::new("folder/thumbs.db")));
        assert!(is_ignored_temp_file(Path::new("scratch.tmp")));
        assert!(is_ignored_temp_file(Path::new("SCRATCH.TMP")));
        assert!(!is_ignored_temp_file(Path::new("draft.docx")));
        assert!(!is_ignored_temp_file(Path::new("notes.md")));
    }

    #[test]
    fn expand_json_preserves_content_sha256_and_version_when_present() {
        let resp = escurel_client::ExpandResponse {
            content_sha256: Some("a".repeat(64)),
            version: Some("v42".to_owned()),
            rendered_viz: Some(serde_json::json!([{ "id": "v1" }])),
            visualizations: Some(serde_json::json!([{ "label": "s1" }])),
            ..Default::default()
        };
        let with_guard = super::expand_json(resp);
        assert_eq!(with_guard["content_sha256"], "a".repeat(64));
        assert_eq!(with_guard["version"], "v42");
        assert_eq!(with_guard["rendered_viz"][0]["id"], "v1");
        assert_eq!(with_guard["visualizations"][0]["label"], "s1");

        let empty = super::expand_json(escurel_client::ExpandResponse::default());
        assert!(empty.get("content_sha256").is_none());
        assert!(empty.get("version").is_none());
        assert!(empty.get("rendered_viz").is_none());
        assert!(empty.get("visualizations").is_none());
    }

    #[test]
    fn parse_json_arg_parses_valid_json_and_rejects_malformed() {
        assert_eq!(
            super::parse_json_arg("--params", None).unwrap(),
            serde_json::Value::Null
        );
        assert_eq!(
            super::parse_json_arg("--params", Some("   ".to_owned())).unwrap(),
            serde_json::Value::Null
        );
        assert_eq!(
            super::parse_json_arg("--params", Some(r#"{"a":1}"#.to_owned())).unwrap(),
            serde_json::json!({ "a": 1 })
        );
        assert_eq!(
            super::parse_json_arg("--metadata", Some(r#""plain""#.to_owned())).unwrap(),
            serde_json::json!("plain")
        );
        for bad in ["{bad", "[1,2", "not-json", r#"{"a":}"#] {
            let err = super::parse_json_arg("--provenance", Some(bad.to_owned())).unwrap_err();
            assert!(
                err.to_string().contains("--provenance"),
                "expected flag name in error for `{bad}`, got: {err}"
            );
        }
    }

    #[test]
    fn draft_preview_prefers_frontmatter_title_or_first_body_line() {
        let with_title = "---\nkind: instance\ntitle: \"Q3 Supplier Review\"\n---\n\nBody text.\n";
        assert_eq!(super::draft_preview(with_title), "Q3 Supplier Review");

        let without_title = "---\nkind: instance\nid: note-1\n---\n\n# Heading Preview\n\nMore.\n";
        assert_eq!(super::draft_preview(without_title), "Heading Preview");

        let plain = "Plain draft body line\nSecond line";
        assert_eq!(super::draft_preview(plain), "Plain draft body line");

        let long = format!("---\nid: x\n---\n\n{}", "a".repeat(120));
        let preview = super::draft_preview(&long);
        assert_eq!(preview.chars().count(), 80);
        assert!(preview.ends_with('…'));
    }
}
