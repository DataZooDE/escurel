// Hand-written from crates/escurel-server/src/mcp/schema.rs (inputs) and the
// handlers' payloads (outputs). Optional wire keys are optional here; a key
// the gateway omits when empty is modelled as optional too.

/** One instance field a skill declares (`list_skills.fields[]`). */
export interface SkillField {
  name: string;
  /** `string | int | float | bool | date | datetime | enum | link` (a string on purpose: forward-compatible). */
  kind: string;
  required: boolean;
  values?: string[];
  target_skill?: string;
  min?: number;
  max?: number;
  label?: string;
  description?: string;
  /** `text | markdown | date | datetime | money | link | badge` — a display hint, passed through verbatim. */
  render?: string;
}

export interface SkillParam {
  name: string;
  kind: string;
  required: boolean;
  label?: string;
  description?: string;
}

export interface SkillBlock {
  anchor: string;
  title?: string;
  kind?: string;
}

/** Canonical reasoning / thinking effort level supported across harnesses. */
export type ThinkingLevel = 'low' | 'medium' | 'high' | 'max';

export interface Skill {
  id: string;
  description: string;
  required_frontmatter: string[];
  optional_frontmatter: string[];
  is_event_typed: boolean;
  visibility: 'public' | 'owner' | string;
  owner_field: string | null;
  /** Admin callers only; absent for everyone else. */
  acl?: { read?: string[]; create?: string[]; update?: string[]; delete?: string[] };
  backend: {
    kind: string;
    instances?: string;
    filterable?: Array<{ field: string; column: string }>;
  };
  capabilities: { writable: boolean; granularity: string; search: string; supports_crdt: boolean };
  /** `overlay` (tenant-authored, editable) or `base@<pack>@<version>` (read-only at this node). */
  layer: string;
  shadows?: string;
  /** `auto | review | confirm`; ABSENT when unset or unrecognised — treat absence as "hold for review". */
  autonomy?: string;
  summary?: string;
  harness?: string;
  model?: string;
  thinking?: ThinkingLevel;
  /** The cron expression the runner fires the skill on (`CRON_TZ=<zone> ` prefix optional), as written. */
  schedule?: string;
  /** True when `schedule` cannot be read: the runner fires nothing (and files `run-skipped`). */
  schedule_invalid?: boolean;
  /**
   * At most `runs_per_day` scheduled triggers per UTC day. `invalid: true` (with `0`) when the
   * declared budget cannot be read: the runner then fires nothing.
   */
  schedule_budget?: { runs_per_day: number; invalid?: boolean };
  /**
   * What the runner that takes this skill's work must offer (#818); absent = any runner. `invalid`:
   * declared but unreadable, so no runner takes the work.
   */
  requires?: SkillRequires;
  /** `/`-separated path of slugs placing the skill in a tree (`sales/orders`); absent = top level. */
  folder?: string;
  /** `record | process | report | helper`; typed as a string so a newer server's value still parses. */
  role?: string;
  /** OKF tags. */
  tags?: string[];
  /** OKF display title. */
  title?: string;
  /** OKF link to the external thing this skill describes (a table, an API). */
  resource?: string;
  /** OKF provenance keys, as the skill's author wrote them; absent when undeclared. */
  generated?: string;
  verified?: string;
  status?: string;
  /** An RFC 3339 instant or an ISO-8601 duration (`P90D`) counted from `verified`. */
  stale_after?: string;
  /** Links or `{title, url}` objects. */
  sources?: Array<string | { title?: string; url?: string }>;
  /** Peacock's pointer to the report skill that charts this skill's instances. */
  viewer?: { report: string; param?: string };
  overview?: {
    tile: string;
    status_field: string;
    delayed_when: Array<string | number | boolean>;
    sort_field?: string;
  };
  /** What a follow-up from this skill can be: see `SkillAction`. Absent when none are declared. */
  actions?: SkillAction[];
  cascade?: { target?: string; max_depth?: number };
  params?: SkillParam[];
  fields?: SkillField[];
  blocks?: SkillBlock[];
}

/**
 * One entry of a skill's `actions:` (Peacock's object form). `event` actions name the skill an event
 * is filed under; `prompt` actions are a chat turn in another app. The title/body templates are not
 * on the wire.
 */
export interface SkillAction {
  name: string;
  kind: 'event' | 'prompt';
  label: string;
  event?: string;
  prompt?: string;
}

export interface ListInstancesRequest {
  skill_id: string;
  cursor?: string;
  order_by?: 'at asc' | 'at desc';
  limit?: number;
  frontmatter_key?: string;
  frontmatter_value?: string;
}

export interface Instance {
  page_id: string;
  skill: string;
  frontmatter: Record<string, unknown>;
  at: string | null;
}

export interface ListInstancesResponse {
  instances: Instance[];
  /** Always present; `null` means the last page (a short page is normal — the ACL filter shortens pages). */
  next_cursor: string | null;
}

export interface PageRef {
  page_id: string;
  slug: string | null;
  skill: string;
  page_kind: 'skill' | 'instance' | string;
  last_written_by?: string | null;
}

export type VizErrorCode =
  | 'timeout'
  | 'sql_error'
  | 'sandbox_blocked'
  | 'safety_rejected'
  | 'setup_failed';

export interface VizActiveFilter {
  name: string;
  value: string;
}

export interface VizDataPreview {
  columns: string[];
  rows: unknown[][];
  shown_rows: number;
  total_rows: number;
  truncated: boolean;
}

export interface VizBlockSummary {
  index: number;
  label?: string;
  kind: string;
  caption?: string;
  alt_hint?: string;
  text_summary?: string;
  data_preview?: VizDataPreview;
  truncated?: boolean;
  error?: string;
  error_code?: VizErrorCode | string;
  hint?: string;
}

export interface RenderedVizBlock {
  index: number;
  label?: string;
  caption?: string;
  kind: 'chart' | 'table' | 'kpi' | 'map' | 'diagram' | 'dashboard' | string;
  src?: string;
  alt?: string;
  text_summary?: string;
  truncated?: boolean;
  active_filters?: VizActiveFilter[];
  error?: string;
  error_code?: VizErrorCode | string;
}

export interface ExpandRequest {
  page_id: string;
  as_of?: string;
  scenario?: string;
  full?: boolean;
  /** Also return the stored markdown verbatim as `content` (plain reads only). */
  raw?: boolean;
  /** Render embedded `anofox-visualization` blocks into SVG data URIs under `rendered_viz`. */
  render_viz?: boolean;
  /** Return compact evaluated text/data summaries without base64 SVG bytes. */
  viz_summary?: boolean;
  viz_theme?: 'light' | 'dark';
  viz_width?: number;
}

export interface WikilinkParsed {
  skill: string | null;
  id: string | null;
  anchor: string | null;
  version: string | null;
  alias: string | null;
}

export interface FetchBlobResponse {
  blob: { content_type: string; size: number; bytes_base64: string } | null;
}

/** `fetch_blob{run_id}`: the run's transcript as JSONL (`application/x-ndjson`). */
export interface FetchRunTranscriptResponse {
  blob: { run_id: string; content_type: string; size: number; bytes_base64: string } | null;
}

export type UsageDimension = 'skill' | 'agent' | 'page' | 'model' | 'day';

export interface UsageReportRequest {
  group_by: UsageDimension[];
  /** RFC 3339, inclusive. */
  since?: string;
  /** RFC 3339, exclusive. */
  until?: string;
  skill?: string;
}

export interface UsageTotals {
  runs: number;
  /** Runs per terminal status (`processed`, `failed`, `dead_letter`, …). */
  by_status: Record<string, number>;
  input_tokens: number;
  output_tokens: number;
  /** The sum over the PRICED runs only; an unpriced run's spend is not in it. */
  cost_usd: number;
  /** Runs whose harness reported a cost. Absent from an older gateway. */
  priced_runs?: number;
  /** Runs whose harness reported no cost (codex, a run without usage). */
  unpriced_runs?: number;
}

export interface UsageReportRow extends UsageTotals {
  group: Partial<Record<UsageDimension, string | null>>;
}

/** `usage_report` (admin): usage and cost folded from every `run-finished` in the window. */
export interface UsageReportResponse {
  group_by: UsageDimension[];
  since?: string | null;
  until?: string | null;
  rows: UsageReportRow[];
  total: UsageTotals;
}

/** A skill's or an event's `requires:` (#818). */
export interface SkillRequires {
  harness?: string;
  labels?: string[];
  /** Declared but malformed: no runner satisfies it. */
  invalid?: boolean;
}

/**
 * One harness a runtime offers, with the CLI version its probe read (`null`: in-process or
 * unreadable). The gateway shows versions to admins only; a member's read has no `version`.
 */
export interface RuntimeHarness {
  name: string;
  version?: string | null;
  /** `false` when the harness's CLI probe failed: the runner takes no work that requires it. Absent reads as available. */
  available?: boolean;
  /** Why the probe failed (admins only). */
  probe_error?: string | null;
  /** Whether a live run on it takes a message (`inject_into_run`); absent from an older runner: unknown. */
  supports_inject?: boolean | null;
  /** Runner's configured default model for this harness, if advertised. */
  default_model?: string | null;
  /** Supported thinking levels for this harness (`[]` = unsupported; absent = unknown/older runner). */
  thinking_levels?: ThinkingLevel[] | null;
}

/** One registered runner as `list_runtimes` reports it (#818). */
export interface Runtime {
  runner_id: string;
  /** Human-friendly display name (falls back to `runner_id` when absent). */
  display_name?: string | null;
  page_id: string;
  harnesses: RuntimeHarness[];
  /** Runner's configured default harness. */
  default_harness?: string | null;
  /** Runner's configured default thinking level. */
  default_thinking?: ThinkingLevel | null;
  /** When true, runner skips auto-claimed work unless the skill asks for it or a human pins this runner. */
  exclusive?: boolean;
  /** Model allow-list (`[]` = locked, `["*"]`/absent = free with presets, explicit list = fixed choices). */
  allowed_models?: string[] | null;
  labels: string[];
  max_concurrent: number | null;
  /** The holder string this runner's claim leases carry: matches `Event.claim.holder`. Admins only. */
  claim_holder?: string | null;
  /** `online | stale | stopped | unknown` (no status record); a string so a newer value still parses. */
  status: string;
  /** RFC 3339: the runner's last status report. */
  last_seen: string | null;
  age_s: number | null;
  /** The age past which the runtime reads stale (3 x its reporting interval). */
  stale_after_s: number | null;
  version: string | null;
  live_runs: number;
  /** The built-in role the runner's credential holds (#828); absent from an older gateway. */
  role?: 'admin' | 'runner' | string | null;
}

export interface ListRuntimesResponse {
  runtimes: Runtime[];
}

export interface ExpandResponse {
  /** `null` when the page does not exist or the caller may not read it (absence, never a leak). */
  page: PageRef | null;
  frontmatter: Record<string, unknown>;
  body: string;
  blocks: { anchor: string; content: string }[];
  wikilinks_out: WikilinkParsed[];
  /** Hex sha256 of the stored bytes — `update_page.base_sha256`'s guard. Plain reads only. */
  content_sha256?: string;
  /** The stored markdown verbatim; only with `raw: true` on a plain read. */
  content?: string;
  /** Only on a gateway with a live CRDT backend. */
  version?: string;
  shadow?: unknown;
  /** `sql_view`: `{view, rows, source, truncated?, issue?}`; `openapi`/`mcp`: `{source, fields}` or `{issue}`. */
  backend_projection?: unknown;
  /** `document` pages: how many chunks the document has, and whether `blocks` holds only the lead. */
  chunks_total?: number;
  chunks_truncated?: boolean;
  /** Compact visualization metadata (and optional evaluated summaries when `viz_summary: true`). */
  visualizations?: VizBlockSummary[];
  /** Server-rendered `anofox-visualization` SVG blocks when `render_viz: true`. */
  rendered_viz?: RenderedVizBlock[];
}

export interface ValidationIssue {
  severity: 'error' | 'warning' | string;
  code: string;
  location: string;
  message: string;
  suggestion?: string;
}

export interface UpdatePageRequest {
  page_id: string;
  content: string;
  base_sha256?: string;
  base_version?: string;
  require_exact_base?: boolean;
  branch?: string;
  provenance?: Record<string, unknown>;
}

export interface UpdatePageResponse {
  ok: true;
  issues: ValidationIssue[];
  new_version?: string;
  auto_merged?: boolean;
  /**
   * The write did NOT land: the skill asks for human review and the caller is a machine, so it was
   * held as an open draft. `ok` is still true; `new_version` is absent and the page is unchanged.
   */
  held_for_review?: boolean;
  draft?: { draft_id: string; target_page_id: string; status: string };
  [key: string]: unknown;
}

export interface ValidateRequest {
  content: string;
  as_page_id?: string;
}

export interface ValidateResponse {
  ok: boolean;
  issues: ValidationIssue[];
}

export interface SearchRequest {
  q: string;
  k?: number;
  granularity?: 'block' | 'page';
  page_kind?: 'skill' | 'instance' | 'any';
  skill?: string;
  filter?: Record<string, unknown>;
}

export interface SearchHit {
  page_id: string;
  slug: string | null;
  skill: string;
  page_kind: string;
  anchor: string | null;
  snippet: string;
  score: number;
  similarity?: number;
  frontmatter_excerpt?: Record<string, unknown>;
}

export interface SearchResponse {
  hits: SearchHit[];
  granularity: string;
}

export interface ResolveResponse {
  parsed: WikilinkParsed;
  page: PageRef | null;
  exists: boolean;
}

export interface Event {
  event_id: string;
  at: string | null;
  source: string | null;
  mime: string | null;
  label_skill: string;
  instance_page_id: string | null;
  status: 'inbox' | 'processed' | string;
  title: string | null;
  body: string | null;
  provenance: Record<string, unknown> | null;
  kind: 'user' | 'system' | string;
  root_event_id: string | null;
  run_id: string | null;
  /** Server-owned Evolve revision attestation; absent on older gateways. */
  revision_binding_attested?: boolean;
}

/** A live claim lease on an inbox event: which runner holds it (`claim_event`, #818). */
export interface EventClaim {
  /** The runner's token `sub`, `#<holder_id>` when it sent one; a runtime's `claim_holder`. */
  holder: string;
  /** RFC 3339: when the lease lapses unless renewed. */
  expires_at: string;
}

export interface ListEventsRequest {
  instance_page_id?: string;
  event_id?: string;
  root_event_id?: string;
  run_id?: string;
  label_skill?: string;
  kind?: 'user' | 'system';
  include_system?: boolean;
  newest_first?: boolean;
  limit?: number;
  cursor?: string;
}

/** Read-only, bounded admission evidence from list_inbox. */
export interface InboxDiagnostics {
  checked_at: string;
  complete: boolean;
  events: Record<string, { state: string; reason: string; skill_page_id?: string }>;
}

export interface EventsPage {
  diagnostics?: InboxDiagnostics;
  events: Event[];
  /**
   * Where THIS page ended; present iff the page is non-empty. Pass it back as `cursor` to continue
   * or to tail. Only its absence means done: a client paging until it is absent makes one extra call
   * that comes back empty. (`resume_cursor`, its old twin, no longer exists.)
   */
  next_cursor?: string;
  /** True iff rows already lie past this page; absent otherwise. */
  has_more?: boolean;
  /** `list_events {event_id}` only: the event's live claim lease; absent when nobody holds one. */
  claim?: EventClaim;
  checked_at?: string;
  drafts?: Draft[];
  summary?: { inbox_count: number; draft_count: number; total_pending: number; checked_at: string };
}

export interface ListInboxRequest {
  include_diagnostics?: boolean;
  limit?: number;
  cursor?: string;
  include_system?: boolean;
  since?: string;
  label_skill?: string;
  source?: string;
  oldest_first?: boolean;
  include_drafts?: boolean;
  include_summary?: boolean;
}

export interface IngestUploadRequest {
  content?: string;
  bytes_b64?: string;
  source_uri?: string;
  filename?: string;
  content_type?: string;
  title?: string;
  skill?: string;
  park_in_inbox?: boolean;
  event_id?: string;
}

export interface IngestUploadResponse {
  ok?: boolean;
  status?: string;
  event_id?: string;
  blob_id?: string;
  page_id?: string;
  content_type?: string;
  title?: string;
  [key: string]: unknown;
}

export interface CaptureEventRequest {
  label_skill: string;
  event_id?: string;
  kind?: 'user' | 'system';
  at?: string;
  source?: string;
  mime?: string;
  instance_page_id?: string;
  title?: string;
  body?: string;
  provenance?: Record<string, unknown>;
}

export interface ListLineageRequest {
  root_event_id: string;
  include?: ('events' | 'runs' | 'drafts' | 'tool_calls')[];
  limit?: number;
  cursor?: string;
}

export interface LineageNode {
  id: string;
  type: 'event' | 'run' | 'changeset' | 'draft' | string;
  parent: string | null;
  state: string;
  approved_plan_run_id?: string | null;
  manual_mode?: string | null;
  [attr: string]: unknown;
}

export interface ListLineageResponse {
  root_event_id: string;
  /** Keyed by `id` — merge pages by id, never concatenate. */
  nodes: LineageNode[];
  next_cursor?: string;
}

export interface GetRunToolCallsRequest {
  run_id: string;
  limit?: number;
  /** The `seq` of the last call seen. */
  after?: number;
}

export interface RunOutput {
  branch?: string;
  base_page_id?: string;
  current_unavailable?: boolean;
  disposition: 'committed' | 'proposed' | 'discarded' | 'unconfirmed';
  page_id?: string;
  version?: string;
  draft_id?: string;
}

export interface RunToolCall {
  output?: RunOutput;
  seq: number;
  tool: string;
  status: 'ok' | 'rejected' | 'error' | string;
  error_code: string | null;
  duration_ms: number;
  request_bytes: number;
  response_bytes: number;
  subject: string;
  at: string;
  /** A bounded, redacted summary of what was asked; absent when the gateway kept none. */
  args_summary?: string | null;
  /** The same for the result, or the failure's reason. */
  result_summary?: string | null;
}

export interface GetRunToolCallsResponse {
  coverage?: 'partial';
  run_id: string;
  calls: RunToolCall[];
  next_after: number | null;
}

export interface MintAgentTokenRequest {
  skill: string;
  root_event_id?: string;
  target_page_id?: string;
  ttl_secs?: number;
  trace_id?: string;
}

export interface QueryInstanceRequest {
  /** A query id or its `[[query::id]]` wikilink. */
  ref: string;
  /** Values bound to the query's `:param` placeholders (never interpolated into SQL). */
  params?: Record<string, string | number | boolean>;
}

/** The rows a stored query returned. Matches real `escurel-server` `{ rows, schema, truncated }`. */
export interface QueryInstanceResponse {
  rows?: Array<Record<string, unknown>>;
  schema?: Array<{ name: string; type: string }>;
  truncated?: boolean;
}

/** `issue_agent_token` (#829): a revocable bearer for an external agent. Admin only. */
export interface IssueAgentTokenRequest {
  agent: string;
  /** Seconds, 3600..=7776000; the gateway's default is 30 days. */
  ttl_secs?: number;
}

/** `token` is shown once: never logged, never stored. */
export interface IssueAgentTokenResponse {
  token: string;
  agent: string;
  subject: string;
  expires_at: string;
}

/** `revoke_agent_tokens` (#829): the epoch the gateway set; tokens issued before it are refused. */
export interface RevokeAgentTokensResponse {
  agent: string;
  page_id: string;
  token_epoch: number;
  new_version?: string | null;
}

export interface MintAgentTokenResponse {
  token: string;
  run_id: string;
  root_event_id: string;
  subject: string;
  expires_at: string;
}

export interface ReportProgressRequest {
  plan: { step: string; status: 'pending' | 'in_progress' | 'completed' | 'blocked' }[];
  current?: string;
  note?: string;
}

export interface Draft {
  draft_id: string;
  target_page_id: string;
  content: string;
  content_sha256: string;
  base_sha256: string | null;
  author: string;
  event_id: string | null;
  status: 'open' | 'promoted' | 'discarded' | string;
  reason: string | null;
  decided_by: string | null;
  created_at: string;
  changeset_id: string | null;
  base_version: string | null;
  run_id: string | null;
  root_event_id: string | null;
}

export interface CreateDraftRequest {
  target_page_id: string;
  content: string;
  base_sha256?: string;
  event_id?: string;
  changeset_id?: string;
  new_changeset?: boolean;
}

export interface CreateDraftResponse {
  ok: true;
  draft: Draft;
}

export interface Changeset {
  changeset_id: string;
  drafts: number;
  status: 'open' | 'promoted' | 'discarded' | 'mixed' | string;
  author: string;
  created_at: string;
  run_id: string | null;
  root_event_id: string | null;
  event_ids: string[];
  target_page_ids: string[];
}

export interface DiffDraftResponse {
  /** Optional verified evaluation envelope; the renderer explicitly allowlists its fields. */
  skill_improvement?: unknown;
  ok: true;
  draft_id: string;
  target_page_id: string;
  exists: boolean;
  /** The target moved since drafting: promotion will conflict or need a merge. */
  base_moved: boolean;
  run_id: string | null;
  root_event_id: string | null;
  frontmatter_changes: { key: string; from: unknown; to: unknown }[];
  block_changes: { anchor: string; kind: string; preview: string }[];
  issues?: unknown[];
}

export interface PromoteDraftResponse {
  ok: true;
  already_applied?: boolean;
  decided_by?: string;
  new_version?: string;
  [key: string]: unknown;
}

export interface PromoteChangesetResponse {
  ok: true;
  changeset_id: string;
  already_decided?: boolean;
  decided_by?: string;
  partial?: boolean;
  results: {
    draft_id: string;
    page_id: string;
    ok?: boolean;
    already_applied?: boolean;
    status?: string;
  }[];
}

export interface OpenSessionRequest {
  page_id?: string;
  draft_id?: string;
}

export interface OpenSessionResponse {
  session: string;
  head_version: string;
  ws_url: string;
  snapshot: string | null;
}

export interface ApplyOpRequest {
  session: string;
  op: string;
}

export interface ApplyOpResponse {
  ok: true;
  merged_version: string;
}

export interface CloseSessionRequest {
  session: string;
  commit?: boolean;
}

export interface CloseSessionResponse {
  ok: true;
  final_version?: string;
  issues?: ValidationIssue[];
  [key: string]: unknown;
}

// ── chat (append_message / list_messages; crates/escurel-server/src/mcp/schema.rs) ──

/** One stored chat message (`list_messages` row, `/ws` `chat_message.msg`). */
export interface ChatMessage {
  chat_group_id: string;
  msg_id: string;
  ts: string;
  role: string;
  content: string;
  embedded: boolean;
  author?: string;
  metadata?: Record<string, unknown>;
}

export interface AppendMessageRequest {
  chat_group_id: string;
  role: 'user' | 'assistant' | 'system';
  content: string;
  /** Idempotency key: a retry with the same id echoes the stored row. */
  msg_id?: string;
  metadata?: Record<string, unknown>;
  embed?: boolean;
  /** Page chats only: the revision (sha256 of the page markdown) the person saw. */
  page_revision_sha256?: string;
}

export interface AppendMessageResponse {
  msg_id: string;
  ts: string;
}

export interface ListMessagesRequest {
  chat_group_id: string;
  since?: string;
  until?: string;
  limit?: number;
  cursor?: string;
  direction?: 'asc' | 'desc';
}

export interface ListMessagesResponse {
  messages: ChatMessage[];
  next_cursor?: string;
}
