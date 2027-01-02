import { toRpcError } from './errors';
import type {
  AppendMessageRequest,
  AppendMessageResponse,
  CaptureEventRequest,
  DiffDraftResponse,
  Draft,
  EventsPage,
  ExpandResponse,
  FetchRunTranscriptResponse,
  GetRunToolCallsRequest,
  GetRunToolCallsResponse,
  IngestUploadRequest,
  IngestUploadResponse,
  Instance,
  ListEventsRequest,
  ListInboxRequest,
  ListInstancesResponse,
  ListLineageRequest,
  ListLineageResponse,
  ListMessagesRequest,
  ListMessagesResponse,
  ListRuntimesResponse,
  PromoteDraftResponse,
  QueryInstanceRequest,
  QueryInstanceResponse,
  ResolveResponse,
  Runtime,
  RuntimeHarness,
  SearchRequest,
  SearchResponse,
  Skill,
  ThinkingLevel,
  UpdatePageResponse,
  UsageReportRequest,
  UsageReportResponse,
} from '../shared/types';
import { findControlResult, type ControlResult } from '../shared/controlResult';
import { pollControlResult, type SendOutcome } from '../shared/controlWait';
import { pageSlug } from '../shared/pageId';
import { runnerIdentityLabel } from '../shared/routing';
import { injectTextProblem } from '../shared/steer';

export interface WhoAmI {
  subject: string;
  tenant?: string;
  is_admin?: boolean;
  service?: 'runner' | 'bridge';
  role?: string;
  workspace?: string;
  capabilities?: Record<string, boolean>;
  [key: string]: unknown;
}

export interface ToolAnnotations {
  readOnlyHint?: boolean;
  destructiveHint?: boolean;
  idempotentHint?: boolean;
  openWorldHint?: boolean;
}

export interface ToolDescriptor {
  name: string;
  description?: string;
  scope?: 'agent' | 'admin' | string;
  annotations?: ToolAnnotations;
  inputSchema?: Record<string, unknown>;
  outputSchema?: Record<string, unknown>;
  _meta?: {
    escurel?: { execution?: string };
    ui?: { resourceUri?: string };
    [key: string]: unknown;
  };
}

export interface EscurelCapabilities {
  isAdmin: boolean;
  subject: string;
  tenant?: string;
  workspace?: string;
  service?: string;
  availableTools: string[];
  hasRuns: boolean;
  hasChat: boolean;
  hasAgents: boolean;
  hasRuntimes: boolean;
  hasBackends: boolean;
  hasWebhooks: boolean;
  hasInbox: boolean;
  hasCaptureEvent: boolean;
  hasAssignEvent: boolean;
  hasDismissEvent: boolean;
  hasRunControl: boolean;
}

export interface CaptureEventResponse {
  event_id: string;
  status?: string;
  label_skill?: string;
  instance_page_id?: string | null;
  root_event_id?: string | null;
  run_id?: string | null;
  [key: string]: unknown;
}

export interface AssignEventResponse {
  event_id: string;
  instance_page_id: string;
  status?: string;
  [key: string]: unknown;
}

export interface DismissEventResponse {
  event_id: string;
  status?: string;
  [key: string]: unknown;
}

export type RunControlInput =
  | { action: 'cancel' | 'retry'; runId: string; reason?: string }
  | { action: 'inject'; runId: string; text: string; reason?: string }
  | { action: 'requeue'; eventId: string; reason?: string }
  | { action: 'pause' | 'resume'; reason?: string };

export interface SendRunControlOptions {
  timeoutMs?: number;
  intervalMs?: number;
  cancelled?: () => boolean;
  now?: () => number;
  sleep?: (ms: number) => Promise<void>;
}

export interface OnlineRuntimeSummary {
  onlineCount: number;
  onlineRunners: Runtime[];
  harnesses: RuntimeHarness[];
  liveRuns: number;
  maxConcurrent: number;
}

/** Label used by `escurel-server` for run control request events. */
export const RUN_CONTROL_LABEL = 'escurel:run-control';

/** Label polled for runner responses to run control events. */
export const RUN_CONTROL_RESULT_LABEL = 'escurel:run-control-result';

/** Summarize online runners and deduplicated available harnesses from `list_runtimes`. */
export function summarizeOnlineRuntimes(runtimes: readonly Runtime[]): OnlineRuntimeSummary {
  const onlineRunners = runtimes.filter((r) => r.status === 'online');
  const byName = new Map<string, RuntimeHarness>();
  let liveRuns = 0;
  let maxConcurrent = 0;
  for (const runner of onlineRunners) {
    liveRuns += runner.live_runs ?? 0;
    maxConcurrent += runner.max_concurrent ?? 0;
    for (const h of runner.harnesses ?? []) {
      if (h.available === false) continue;
      const key = h.name.trim().toLowerCase();
      if (!key) continue;
      const existing = byName.get(key);
      if (!existing) {
        byName.set(key, h);
      } else if (existing.supports_inject !== true && h.supports_inject === true) {
        byName.set(key, h);
      }
    }
  }
  return {
    onlineCount: onlineRunners.length,
    onlineRunners,
    harnesses: [...byName.values()],
    liveRuns,
    maxConcurrent,
  };
}

/**
 * Build a manual skill-trigger `capture_event` payload.
 * Emits `provenance.manual = { mode, harness?, model?, thinking? }` AND mirrors explicit
 * routing constraints into `provenance.requires = { harness?, labels? }` (omitted when empty).
 */
export function buildManualTriggerEvent(req: {
  skill: string;
  pageId?: string;
  mode: 'run' | 'plan';
  harness?: string;
  model?: string;
  thinking?: ThinkingLevel;
  /** Pin to a specific runner by `runner_id` (converted to `runner:<slug>`). */
  runnerId?: string;
  /** Pre-resolved `runner:<slug>` identity label (takes precedence over `runnerId`). */
  runnerLabel?: string;
  title?: string;
  body?: string;
  eventId?: string;
  extraProvenance?: Record<string, unknown>;
}): CaptureEventRequest {
  const skill = req.skill.trim();
  if (!skill) throw new Error('A skill name is required to trigger a run.');
  const target = req.pageId?.trim();
  const harness = req.harness?.trim();
  const model = req.model?.trim();
  const thinking = req.thinking;
  const rawRunnerLabel = req.runnerLabel?.trim();
  const rawRunnerId = req.runnerId?.trim();
  const runnerLabel = rawRunnerLabel
    ? rawRunnerLabel
    : rawRunnerId
      ? rawRunnerId.startsWith('runner:')
        ? rawRunnerId
        : runnerIdentityLabel(rawRunnerId)
      : undefined;
  const title = req.title?.trim() || (target ? pageSlug(target) : 'Started from the workbench');
  const body = req.body?.trim() || 'Started from the workbench.';

  const manual: Record<string, unknown> = {
    mode: req.mode,
    ...(harness ? { harness } : {}),
    ...(model ? { model } : {}),
    ...(thinking ? { thinking } : {}),
  };
  const requires: { harness?: string; labels?: string[] } = {};
  if (harness) requires.harness = harness;
  if (runnerLabel) requires.labels = [runnerLabel];

  const provenance: Record<string, unknown> = {
    manual,
    ...(requires.harness || requires.labels ? { requires } : {}),
    ...(req.extraProvenance ?? {}),
  };

  const eventId = req.eventId?.trim();
  return {
    ...(eventId ? { event_id: eventId } : {}),
    label_skill: skill,
    ...(target ? { instance_page_id: target } : {}),
    source: 'workbench',
    mime: 'text/plain',
    title,
    body,
    provenance,
  };
}

/** Build a plan-approval `capture_event` payload matching `editors/vscode/src/start/startEvent.ts`. */
export function buildApprovalEvent(req: {
  skill: string;
  pageId?: string;
  planRunId: string;
  harness?: string;
  model?: string;
  thinking?: ThinkingLevel;
  /** Pin to a specific runner by `runner_id` (converted to `runner:<slug>`). */
  runnerId?: string;
  /** Pre-resolved `runner:<slug>` identity label (takes precedence over `runnerId`). */
  runnerLabel?: string;
  /** Additional routing labels from the original plan event's `provenance.requires.labels`. */
  requiresLabels?: readonly string[];
  /** Explicit `provenance.requires.harness` constraint from the original plan event. */
  requiresHarness?: string;
  title?: string;
  body?: string;
}): CaptureEventRequest {
  const skill = req.skill.trim();
  const planRunId = req.planRunId.trim();
  if (!skill) throw new Error('A skill name is required to approve a plan.');
  if (!planRunId) throw new Error('Approving a plan needs the plan run id.');
  const target = req.pageId?.trim();
  const harness = req.harness?.trim();
  const model = req.model?.trim();
  const thinking = req.thinking;
  const rawRunnerLabel = req.runnerLabel?.trim();
  const rawRunnerId = req.runnerId?.trim();
  const runnerLabel = rawRunnerLabel
    ? rawRunnerLabel
    : rawRunnerId
      ? rawRunnerId.startsWith('runner:')
        ? rawRunnerId
        : runnerIdentityLabel(rawRunnerId)
      : undefined;

  const labels: string[] = [];
  if (runnerLabel) labels.push(runnerLabel);
  for (const raw of req.requiresLabels ?? []) {
    const trimmed = raw.trim();
    if (trimmed && !labels.includes(trimmed)) labels.push(trimmed);
  }
  const requiresHarness =
    req.requiresHarness?.trim() || (labels.length > 0 && harness ? harness : undefined);
  const requires: { harness?: string; labels?: string[] } = {};
  if (requiresHarness) requires.harness = requiresHarness;
  if (labels.length > 0) requires.labels = labels;

  const title = req.title?.trim() || (target ? pageSlug(target) : 'Started from the workbench');
  const body = req.body?.trim() || 'Started from the workbench.';
  return {
    label_skill: skill,
    ...(target ? { instance_page_id: target } : {}),
    source: 'workbench',
    mime: 'text/plain',
    title,
    body,
    provenance: {
      manual: {
        mode: 'run',
        ...(harness ? { harness } : {}),
        ...(model ? { model } : {}),
        ...(thinking ? { thinking } : {}),
        approved_plan_run_id: planRunId,
      },
      ...(requires.harness || requires.labels ? { requires } : {}),
    },
  };
}

/** Build an `escurel:run-control` event matching `crates/escurel-server/src/mcp/tools_control.rs`. */
export function buildRunControlEvent(req: RunControlInput): CaptureEventRequest {
  const body: Record<string, string> = { action: req.action };
  if (req.action === 'cancel' || req.action === 'retry' || req.action === 'inject') {
    const runId = req.runId.trim();
    if (!runId) throw new Error(`${req.action} needs the run (a run id)`);
    body.run_id = runId;
  }
  if (req.action === 'inject') {
    const problem = injectTextProblem(req.text);
    if (problem) throw new Error(`inject needs a message: ${problem}`);
    body.text = req.text;
  } else if (req.action === 'requeue') {
    const eventId = req.eventId.trim();
    if (!eventId) throw new Error('requeue needs the dead-lettered event (an event id)');
    body.event_id = eventId;
  }
  const reason = req.reason?.trim();
  if (reason) body.reason = reason;
  return {
    label_skill: RUN_CONTROL_LABEL,
    kind: 'system',
    source: 'workbench',
    mime: 'application/json',
    body: JSON.stringify(body),
  };
}

/** Capture a run-control request and poll `escurel:run-control-result` until answered or timed out. */
export async function sendRunControlViaTransport(
  transport: Pick<EscurelTransport, 'captureEvent' | 'listEvents'>,
  req: RunControlInput,
  opts: SendRunControlOptions = {},
): Promise<SendOutcome<ControlResult>> {
  if (!transport.captureEvent || !transport.listEvents) {
    return { kind: 'refused', message: 'Run controls are not exposed by this transport.' };
  }
  let eventId: string;
  try {
    const res = await transport.captureEvent(buildRunControlEvent(req));
    eventId = res.event_id;
  } catch (error) {
    return {
      kind: 'refused',
      message: error instanceof Error ? error.message : String(error),
    };
  }
  const runId = 'runId' in req ? req.runId : undefined;
  return pollControlResult({
    find: () =>
      findControlResult(
        (cursor) =>
          transport.listEvents!({
            label_skill: RUN_CONTROL_RESULT_LABEL,
            newest_first: true,
            include_system: true,
            limit: 50,
            ...(cursor ? { cursor } : {}),
          }),
        { eventId, action: req.action, ...(runId ? { runId } : {}) },
      ),
    now: opts.now ?? Date.now,
    sleep: opts.sleep ?? ((ms) => new Promise<void>((resolve) => setTimeout(resolve, ms))),
    timeoutMs: opts.timeoutMs ?? 30_000,
    intervalMs: opts.intervalMs ?? 500,
    cancelled: opts.cancelled ?? (() => false),
  });
}

export interface CredentialSummary {
  name: string;
  connector: string;
  created_at: string | null;
  created_by: string | null;
}

export interface ListCredentialsResponse {
  credentials: CredentialSummary[];
}

export interface EndpointSummary {
  name: string;
  kind: string;
  base_url: string;
  auth_scheme: string;
  secret_kind?: string | null;
  created_at: string | null;
  created_by: string | null;
}

export interface ListEndpointsResponse {
  endpoints: EndpointSummary[];
}

export interface EndpointProbeResult {
  name: string;
  kind: string;
  status: string;
  detail?: string | null;
}

export interface ValidateEndpointsResponse {
  ok: boolean;
  unreachable: number;
  endpoints: EndpointProbeResult[];
}

export interface BindingProbeResult {
  page_id: string;
  view: string;
  status: string;
  detail?: string | null;
}

export interface ValidateBindingsResponse {
  ok: boolean;
  degraded: number;
  bindings: BindingProbeResult[];
}

export interface PackSummary {
  pack_id: string;
  version: string;
  vertical?: string | null;
  publisher?: string | null;
  content_hash?: string | null;
}

export interface ListPacksResponse {
  packs: PackSummary[];
}

export interface WebhookDelivery {
  event_id: string;
  at_ms: number;
  ok: boolean;
  http_status: number | null;
  error: string | null;
}

export interface WebhookDeliveriesResponse {
  configured: boolean;
  deliveries: WebhookDelivery[];
}

export interface NeighbourEdge {
  page_id: string;
  title?: string;
  skill?: string;
  direction: 'inbound' | 'outbound';
  link_type?: string;
}

export interface NeighboursResponse {
  page_id: string;
  inbound: NeighbourEdge[];
  outbound: NeighbourEdge[];
}

export interface DeletePageResponse {
  ok: true;
  [key: string]: unknown;
}

export interface DiscardDraftResponse {
  ok: true;
  [key: string]: unknown;
}

export interface UnavailableCapabilityHint {
  available: false;
  tool: string;
  reason: string;
}

/** Canonical system skill id for agent profile instances in `escurel-server`. */
export const AGENT_SKILL_ID = 'escurel-agent';

export interface ExpandVizOptions {
  renderViz?: boolean;
  vizTheme?: 'light' | 'dark';
  vizWidth?: number;
}

/** Populate `expand` viz wire arguments from a backward-compatible boolean or `ExpandVizOptions`. */
export function applyExpandVizArgs(
  args: Record<string, unknown>,
  renderViz?: boolean | ExpandVizOptions,
): void {
  if (typeof renderViz === 'boolean') {
    if (renderViz) args.render_viz = true;
    return;
  }
  if (!renderViz) return;
  if (renderViz.renderViz) args.render_viz = true;
  if (renderViz.vizTheme === 'light' || renderViz.vizTheme === 'dark') {
    args.viz_theme = renderViz.vizTheme;
  }
  if (typeof renderViz.vizWidth === 'number' && Number.isFinite(renderViz.vizWidth)) {
    args.viz_width = Math.max(240, Math.min(1600, Math.round(renderViz.vizWidth)));
  }
}

/**
 * Host-agnostic transport contract shared by VS Code webviews, Tauri Desktop, and SEP-1865 MCP Apps.
 * Implementations never expose raw bearer tokens or API keys to browser/WebView JS.
 */
export interface EscurelTransport {
  whoami(): Promise<WhoAmI>;
  listTools(): Promise<string[]>;
  listSkills(): Promise<Skill[]>;
  listInstances(
    skillId: string,
    cursor?: string,
    filter?: Record<string, string>,
  ): Promise<ListInstancesResponse>;
  expand(
    pageId: string,
    full?: boolean,
    raw?: boolean,
    renderViz?: boolean | ExpandVizOptions,
  ): Promise<ExpandResponse>;
  search(query: string, opts?: Omit<SearchRequest, 'q'>): Promise<SearchResponse>;
  resolve(wikilink: string): Promise<ResolveResponse>;
  neighbours(
    pageId: string,
    direction?: 'inbound' | 'outbound' | 'both' | 'in' | 'out',
  ): Promise<NeighboursResponse>;
  updatePage(
    pageId: string,
    content: string,
    baseSha256: string,
    autonomy?: string,
  ): Promise<UpdatePageResponse>;
  deletePage(pageId: string): Promise<DeletePageResponse>;
  listDrafts(): Promise<Draft[]>;
  getDraft(draftId: string): Promise<Draft>;
  diffDraft?(draftId: string): Promise<DiffDraftResponse>;
  promoteDraft(draftId: string, opts?: { content?: string }): Promise<PromoteDraftResponse>;
  discardDraft(draftId: string): Promise<DiscardDraftResponse>;

  // Phase 2 capability-aware methods (all 3 concrete adapters implement these).
  listToolDescriptors?(): Promise<ToolDescriptor[]>;
  getCapabilities?(): Promise<EscurelCapabilities>;
  listAgents?(): Promise<Instance[]>;
  usageReport?(req: UsageReportRequest): Promise<UsageReportResponse>;
  listRuntimes?(): Promise<ListRuntimesResponse>;
  listEvents?(req: ListEventsRequest): Promise<EventsPage>;
  listInbox?(req?: ListInboxRequest): Promise<EventsPage>;
  captureEvent?(req: CaptureEventRequest): Promise<CaptureEventResponse>;
  ingestUpload?(req: IngestUploadRequest): Promise<IngestUploadResponse>;
  assignEvent?(eventId: string, instancePageId: string): Promise<AssignEventResponse>;
  dismissEvent?(eventId: string): Promise<DismissEventResponse>;
  sendRunControl?(
    req: RunControlInput,
    opts?: SendRunControlOptions,
  ): Promise<SendOutcome<ControlResult>>;
  listLineage?(req: ListLineageRequest): Promise<ListLineageResponse>;
  getRunToolCalls?(req: GetRunToolCallsRequest): Promise<GetRunToolCallsResponse>;
  fetchRunTranscript?(runId: string): Promise<FetchRunTranscriptResponse>;
  listMessages?(req: ListMessagesRequest): Promise<ListMessagesResponse>;
  appendMessage?(req: AppendMessageRequest): Promise<AppendMessageResponse>;
  listCredentials?(): Promise<ListCredentialsResponse>;
  listEndpoints?(): Promise<ListEndpointsResponse>;
  validateEndpoints?(): Promise<ValidateEndpointsResponse>;
  validateBindings?(): Promise<ValidateBindingsResponse>;
  queryInstance?(req: QueryInstanceRequest): Promise<QueryInstanceResponse>;
  listPacks?(): Promise<ListPacksResponse>;
  listWebhookDeliveries?(limit?: number): Promise<WebhookDeliveriesResponse>;
}

/** Combine `whoami` + `tools/list` names into host-agnostic Phase 2 capability flags. */
export function deriveCapabilities(
  whoami: WhoAmI,
  toolNames: readonly string[],
): EscurelCapabilities {
  const set = new Set(toolNames);
  const isAdmin = Boolean(whoami.is_admin === true || whoami.role === 'admin');
  const has = (name: string) => set.has(name);
  return {
    isAdmin,
    subject: whoami.subject,
    ...(typeof whoami.tenant === 'string' ? { tenant: whoami.tenant } : {}),
    ...(typeof whoami.workspace === 'string' ? { workspace: whoami.workspace } : {}),
    ...(typeof whoami.service === 'string' ? { service: whoami.service } : {}),
    availableTools: [...set].sort((a, b) => a.localeCompare(b)),
    hasRuns: has('list_events') || has('list_lineage') || has('get_run_tool_calls'),
    hasChat: has('list_messages') && has('append_message'),
    hasAgents:
      has('list_instances') &&
      (has('usage_report') || has('list_runtimes') || has('list_events')),
    hasRuntimes: has('list_runtimes'),
    hasBackends:
      isAdmin &&
      (has('list_credentials') ||
        has('list_endpoints') ||
        has('validate_bindings') ||
        has('list_packs')),
    hasWebhooks: isAdmin && has('admin_webhook_deliveries'),
    hasInbox: has('list_inbox'),
    hasCaptureEvent: has('capture_event'),
    hasAssignEvent: has('assign_event'),
    hasDismissEvent: has('dismiss_event'),
    hasRunControl: has('capture_event') && has('list_events'),
  };
}

/** Normalize raw `tools/list` payloads (descriptor objects or plain strings) to `ToolDescriptor[]`. */
export function normalizeToolDescriptors(raw: unknown): ToolDescriptor[] {
  if (Array.isArray(raw)) {
    return raw.flatMap((item): ToolDescriptor[] => {
      if (typeof item === 'string') return [{ name: item }];
      if (item && typeof item === 'object' && typeof (item as { name?: unknown }).name === 'string') {
        return [item as ToolDescriptor];
      }
      return [];
    });
  }
  if (raw && typeof raw === 'object' && Array.isArray((raw as { tools?: unknown }).tools)) {
    return normalizeToolDescriptors((raw as { tools: unknown[] }).tools);
  }
  return [];
}

/** Helper to unwrap MCP `tools/call` responses (`structuredContent` or JSON text block). */
export function unwrapMcpToolResult<T>(raw: unknown): T {
  if (raw && typeof raw === 'object') {
    const obj = raw as Record<string, unknown>;
    if (obj.isError) {
      const content = Array.isArray(obj.content) ? obj.content : [];
      const firstText = content.find(
        (c): c is { type: string; text: string } =>
          typeof c === 'object' && c !== null && 'text' in c && typeof c.text === 'string',
      );
      const detail = obj.structuredContent as { code?: unknown } | undefined;
      throw toRpcError({ message: firstText?.text, code: detail?.code }, 'MCP tool call failed');
    }
    if ('structuredContent' in obj && obj.structuredContent !== undefined) {
      return obj.structuredContent as T;
    }
    if (Array.isArray(obj.content)) {
      const textItem = obj.content.find(
        (c): c is { type: string; text: string } =>
          typeof c === 'object' && c !== null && 'text' in c && typeof c.text === 'string',
      );
      if (textItem) {
        try {
          return JSON.parse(textItem.text) as T;
        } catch {
          return textItem.text as unknown as T;
        }
      }
    }
  }
  return raw as T;
}

/** Build `search` MCP arguments cleanly, omitting undefined keys so `{ q }` stays verbatim. */
export function buildSearchArgs(
  query: string,
  opts?: Omit<SearchRequest, 'q'>,
): Record<string, unknown> {
  const args: Record<string, unknown> = { q: query };
  if (opts) {
    if (opts.k !== undefined) args.k = opts.k;
    if (opts.granularity !== undefined) args.granularity = opts.granularity;
    if (opts.page_kind !== undefined) args.page_kind = opts.page_kind;
    if (opts.skill !== undefined && opts.skill !== '') args.skill = opts.skill;
    if (opts.filter !== undefined) args.filter = opts.filter;
  }
  return args;
}

/** Build `list_instances` MCP arguments cleanly from optional cursor and filter. */
export function buildListInstancesArgs(
  skillId: string,
  cursor?: string,
  filter?: Record<string, string>,
): Record<string, unknown> {
  const args: Record<string, unknown> = { skill_id: skillId };
  if (cursor) args.cursor = cursor;
  if (filter) {
    const entries = Object.entries(filter);
    if (entries[0]) {
      args.frontmatter_key = entries[0][0];
      args.frontmatter_value = entries[0][1];
    }
  }
  return args;
}

/** Map friendly direction aliases to escurel-server's strict `in|out|both` wire enum. */
export function toServerNeighbourDirection(
  direction: 'inbound' | 'outbound' | 'both' | 'in' | 'out' = 'both',
): 'in' | 'out' | 'both' {
  if (direction === 'inbound' || direction === 'in') return 'in';
  if (direction === 'outbound' || direction === 'out') return 'out';
  return 'both';
}

interface RawServerEdge {
  src_page?: unknown;
  dst_page?: unknown;
  link_skill?: unknown;
  link_version?: unknown;
  dst_anchor?: unknown;
}

/** Normalize neighbours response across real `escurel-server` `{ edges }` and legacy `{ inbound, outbound }`. */
export function normalizeNeighbours(pageId: string, raw: unknown): NeighboursResponse {
  if (raw && typeof raw === 'object') {
    const obj = raw as Record<string, unknown>;
    if (Array.isArray(obj.edges)) {
      const inbound: NeighbourEdge[] = [];
      const outbound: NeighbourEdge[] = [];
      for (const item of obj.edges as RawServerEdge[]) {
        if (!item || typeof item !== 'object') continue;
        const src = typeof item.src_page === 'string' ? item.src_page : undefined;
        const dst = typeof item.dst_page === 'string' ? item.dst_page : undefined;
        const skill = typeof item.link_skill === 'string' ? item.link_skill : undefined;
        if (dst === pageId && src && src !== pageId) {
          inbound.push({ page_id: src, skill, direction: 'inbound', link_type: 'wikilink' });
        } else if (src === pageId && dst) {
          outbound.push({ page_id: dst, skill, direction: 'outbound', link_type: 'wikilink' });
        } else if (src && src !== pageId) {
          inbound.push({ page_id: src, skill, direction: 'inbound', link_type: 'wikilink' });
        } else if (dst && dst !== pageId) {
          outbound.push({ page_id: dst, skill, direction: 'outbound', link_type: 'wikilink' });
        }
      }
      return { page_id: pageId, inbound, outbound };
    }
    const inbound = Array.isArray(obj.inbound)
      ? (obj.inbound as NeighbourEdge[])
      : Array.isArray(obj.backlinks)
        ? (obj.backlinks as NeighbourEdge[])
        : [];
    const outbound = Array.isArray(obj.outbound)
      ? (obj.outbound as NeighbourEdge[])
      : Array.isArray(obj.links)
        ? (obj.links as NeighbourEdge[])
        : [];
    return { page_id: typeof obj.page_id === 'string' ? obj.page_id : pageId, inbound, outbound };
  }
  return { page_id: pageId, inbound: [], outbound: [] };
}

/** Resolve capabilities via any transport, tolerating hosts without `whoami` or `listToolDescriptors`. */
export async function resolveCapabilities(transport: EscurelTransport): Promise<EscurelCapabilities> {
  if (transport.getCapabilities) return transport.getCapabilities();
  const [me, tools] = await Promise.all([
    transport.whoami().catch(() => ({ subject: 'local', is_admin: false })),
    transport.listTools().catch(() => [] as string[]),
  ]);
  return deriveCapabilities(me, tools);
}
