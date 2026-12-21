import type {
  AppendMessageRequest,
  AppendMessageResponse,
  Draft,
  EventsPage,
  ExpandResponse,
  FetchRunTranscriptResponse,
  GetRunToolCallsRequest,
  GetRunToolCallsResponse,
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
  SearchResponse,
  Skill,
  UpdatePageResponse,
  UsageReportRequest,
  UsageReportResponse,
} from '../shared/types';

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
  expand(pageId: string, full?: boolean, raw?: boolean): Promise<ExpandResponse>;
  search(query: string): Promise<SearchResponse>;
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
  promoteDraft(draftId: string): Promise<PromoteDraftResponse>;
  discardDraft(draftId: string): Promise<DiscardDraftResponse>;

  // Phase 2 capability-aware methods (all 3 concrete adapters implement these).
  listToolDescriptors?(): Promise<ToolDescriptor[]>;
  getCapabilities?(): Promise<EscurelCapabilities>;
  listAgents?(): Promise<Instance[]>;
  usageReport?(req: UsageReportRequest): Promise<UsageReportResponse>;
  listRuntimes?(): Promise<ListRuntimesResponse>;
  listEvents?(req: ListEventsRequest): Promise<EventsPage>;
  listInbox?(req?: ListInboxRequest): Promise<EventsPage>;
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
      throw new Error(firstText?.text ?? 'MCP tool call failed');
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
