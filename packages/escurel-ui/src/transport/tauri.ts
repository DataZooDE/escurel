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
  SearchRequest,
  SearchResponse,
  Skill,
  UpdatePageResponse,
  UsageReportRequest,
  UsageReportResponse,
} from '../shared/types';
import {
  AGENT_SKILL_ID,
  applyExpandVizArgs,
  buildListInstancesArgs,
  buildSearchArgs,
  deriveCapabilities,
  normalizeNeighbours,
  normalizeToolDescriptors,
  sendRunControlViaTransport,
  toServerNeighbourDirection,
  unwrapMcpToolResult,
  type AssignEventResponse,
  type CaptureEventResponse,
  type DeletePageResponse,
  type DiscardDraftResponse,
  type DismissEventResponse,
  type EscurelCapabilities,
  type EscurelTransport,
  type ExpandVizOptions,
  type ListCredentialsResponse,
  type ListEndpointsResponse,
  type ListPacksResponse,
  type NeighboursResponse,
  type RunControlInput,
  type SendRunControlOptions,
  type ToolDescriptor,
  type ValidateBindingsResponse,
  type ValidateEndpointsResponse,
  type WebhookDeliveriesResponse,
  type WhoAmI,
} from './types';
import type { ControlResult } from '../shared/controlResult';
import type { SendOutcome } from '../shared/controlWait';

export type TauriInvokeFn = (
  cmd: string,
  args?: Record<string, unknown>,
) => Promise<unknown>;

export interface TauriTransportOptions {
  workspace: string;
  targetId?: string;
  onOfflineStale?: (stale: boolean, cachedAtMs?: number) => void;
  invoke?: TauriInvokeFn;
}

function defaultTauriInvoke(): TauriInvokeFn {
  const g = globalThis as unknown as {
    __TAURI__?: { core?: { invoke?: TauriInvokeFn } };
  };
  const fn = g.__TAURI__?.core?.invoke;
  if (!fn) {
    throw new Error('window.__TAURI__.core.invoke is not available');
  }
  return fn;
}

const DEDUP_READ_TOOLS = new Set([
  'list_skills',
  'list_drafts',
  'list_runtimes',
  'list_instances',
  'list_inbox',
]);
const READ_CACHE_TTL_MS: Record<string, number> = {
  list_skills: 30_000,
  list_drafts: 15_000,
  list_inbox: 15_000,
  list_runtimes: 15_000,
  list_instances: 10_000,
};
const MUTATION_INVALIDATES: Record<string, string[]> = {
  update_page: ['list_instances', 'list_skills', 'list_drafts'],
  delete_page: ['list_instances', 'list_skills'],
  promote_draft: ['list_drafts', 'list_inbox', 'list_instances', 'list_skills'],
  discard_draft: ['list_drafts', 'list_inbox'],
  capture_event: ['list_inbox'],
  assign_event: ['list_inbox', 'list_instances'],
  dismiss_event: ['list_inbox'],
};
interface ReadCacheEntry {
  toolName: string;
  value: unknown;
  expiresAt: number;
}
interface InFlightEntry {
  toolName: string;
  promise: Promise<unknown>;
}
const sharedInFlight = new Map<string, InFlightEntry>();
const sharedToolsCache = new Map<string, ToolDescriptor[]>();
const sharedReadCache = new Map<string, ReadCacheEntry>();
let readCacheGeneration = 0;
let toolsCacheGeneration = 0;

function canonicalArgsKey(value: unknown): string {
  if (value === null || typeof value !== 'object') {
    return JSON.stringify(value);
  }
  if (Array.isArray(value)) {
    return `[${value.map(canonicalArgsKey).join(',')}]`;
  }
  const entries = Object.entries(value as Record<string, unknown>)
    .filter(([, v]) => v !== undefined)
    .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
  return `{${entries.map(([k, v]) => `${JSON.stringify(k)}:${canonicalArgsKey(v)}`).join(',')}}`;
}

/** Clear cached read-tool responses (e.g. after push events, manual refresh, or mutations). */
export function clearTauriReadCache(keyPrefix?: string, toolNames?: string[]): void {
  readCacheGeneration += 1;
  const toolSet = toolNames && toolNames.length > 0 ? new Set(toolNames) : null;
  if (!keyPrefix && !toolSet) {
    sharedReadCache.clear();
  } else {
    for (const [key, entry] of sharedReadCache.entries()) {
      if (keyPrefix && !key.startsWith(keyPrefix)) continue;
      if (toolSet && !toolSet.has(entry.toolName)) continue;
      sharedReadCache.delete(key);
    }
  }
  // Evict matching read-tool in-flight requests so callers after an invalidation/mutation
  // never coalesce onto a stale pre-invalidation request still on the wire.
  for (const [key, entry] of sharedInFlight.entries()) {
    if (entry.toolName === '') continue;
    if (keyPrefix && !key.startsWith(keyPrefix)) continue;
    if (toolSet && !toolSet.has(entry.toolName)) continue;
    sharedInFlight.delete(key);
  }
}

/** Clear cached `tools/list` descriptors and read caches (e.g. after switching/unpairing or in tests). */
export function clearTauriToolsCache(keyPrefix?: string): void {
  toolsCacheGeneration += 1;
  clearTauriReadCache(keyPrefix);
  if (!keyPrefix) {
    sharedToolsCache.clear();
    for (const [key, entry] of sharedInFlight.entries()) {
      if (entry.toolName === '') sharedInFlight.delete(key);
    }
    return;
  }
  for (const key of sharedToolsCache.keys()) {
    if (key.startsWith(keyPrefix)) sharedToolsCache.delete(key);
  }
  for (const [key, entry] of sharedInFlight.entries()) {
    if (entry.toolName === '' && key.startsWith(keyPrefix)) sharedInFlight.delete(key);
  }
}

/**
 * Transport adapter for Tauri Desktop.
 * Routes every call through Rust's `mcp_call_cmd` command so ZERO bearer tokens ever enter WebView JS.
 * Deduplicates concurrent and short-TTL identical read-only calls across Inbox/Notes/Skills so
 * startup and tab switches never fetch the same payload twice, while mutations, push events,
 * manual refresh, and sign-out invalidate cached entries cleanly.
 */
export class TauriTransport implements EscurelTransport {
  private readonly workspace: string;
  private readonly targetId?: string;
  private readonly onOfflineStale?: (stale: boolean, cachedAtMs?: number) => void;
  private readonly invoke: TauriInvokeFn;
  private warmInFlight: Promise<void> | null = null;

  constructor(options: TauriTransportOptions) {
    this.workspace = options.workspace;
    this.targetId = options.targetId;
    this.onOfflineStale = options.onOfflineStale;
    this.invoke = options.invoke ?? defaultTauriInvoke();
  }

  private scopePrefix(): string {
    return `${this.targetId ?? ''}|${this.workspace}|`;
  }

  private cacheKey(method: string, name: string, args: Record<string, unknown>): string {
    return `${this.scopePrefix()}${method}|${name}|${canonicalArgsKey(args)}`;
  }

  /** Rust rejects with `{message, code}`; a view needs the code, never `[object Object]`. */
  private async rpc(args: Record<string, unknown>): Promise<unknown> {
    try {
      return await this.invoke('mcp_call_cmd', args);
    } catch (err) {
      throw toRpcError(err, 'The Escurel daemon did not answer.');
    }
  }

  private async callTool<T>(name: string, args: Record<string, unknown> = {}): Promise<T> {
    const isReadDedup = DEDUP_READ_TOOLS.has(name);
    if (!isReadDedup) {
      const raw = await this.rpc({
        workspace: this.workspace,
        method: 'tools/call',
        params: { name, arguments: args },
      });
      const result = unwrapMcpToolResult<T>(raw);
      const invalidates = MUTATION_INVALIDATES[name];
      if (invalidates) {
        clearTauriReadCache(this.scopePrefix(), invalidates);
      }
      return result;
    }

    const key = this.cacheKey('tools/call', name, args);
    const cached = sharedReadCache.get(key);
    if (cached) {
      if (cached.expiresAt > Date.now()) {
        return cached.value as T;
      }
      sharedReadCache.delete(key);
    }
    const existing = sharedInFlight.get(key);
    if (existing) {
      return (await existing.promise) as T;
    }
    const startGen = readCacheGeneration;
    const ttlMs = READ_CACHE_TTL_MS[name] ?? 0;
    const pending = this.rpc({
      workspace: this.workspace,
      method: 'tools/call',
      params: { name, arguments: args },
    })
      .then((raw) => {
        const result = unwrapMcpToolResult<T>(raw);
        if (ttlMs > 0 && readCacheGeneration === startGen) {
          sharedReadCache.set(key, {
            toolName: name,
            value: result,
            expiresAt: Date.now() + ttlMs,
          });
        }
        return result;
      })
      .finally(() => {
        if (sharedInFlight.get(key)?.promise === pending) {
          sharedInFlight.delete(key);
        }
      });
    sharedInFlight.set(key, { toolName: name, promise: pending });
    return (await pending) as T;
  }

  whoami(): Promise<WhoAmI> {
    return this.callTool<WhoAmI>('whoami');
  }

  async listTools(): Promise<string[]> {
    return (await this.listToolDescriptors()).map((t) => t.name);
  }

  async listToolDescriptors(): Promise<ToolDescriptor[]> {
    const key = this.cacheKey('tools/list', '', {});
    const cached = sharedToolsCache.get(key);
    if (cached) {
      return [...cached];
    }
    const existing = sharedInFlight.get(key);
    if (existing) {
      return [...((await existing.promise) as ToolDescriptor[])];
    }
    const startGen = toolsCacheGeneration;
    const pending = this.rpc({
      workspace: this.workspace,
      method: 'tools/list',
      params: {},
    })
      .then((raw) => {
        const descriptors = normalizeToolDescriptors(raw);
        if (descriptors.length > 0 && toolsCacheGeneration === startGen) {
          sharedToolsCache.set(key, descriptors);
        }
        return descriptors;
      })
      .finally(() => {
        if (sharedInFlight.get(key)?.promise === pending) {
          sharedInFlight.delete(key);
        }
      });
    sharedInFlight.set(key, { toolName: '', promise: pending });
    return [...((await pending) as ToolDescriptor[])];
  }

  async getCapabilities(): Promise<EscurelCapabilities> {
    const [me, tools] = await Promise.all([
      this.whoami().catch(() => ({ subject: 'local', is_admin: false })),
      this.listTools().catch(() => [] as string[]),
    ]);
    return deriveCapabilities(me, tools);
  }

  async listSkills(): Promise<Skill[]> {
    const res = await this.callTool<Skill[] | { skills?: Skill[] }>('list_skills');
    const list = Array.isArray(res) ? res : (res?.skills ?? []);
    return [...list];
  }

  listInstances(
    skillId: string,
    cursor?: string,
    filter?: Record<string, string>,
  ): Promise<ListInstancesResponse> {
    return this.callTool<ListInstancesResponse>(
      'list_instances',
      buildListInstancesArgs(skillId, cursor, filter),
    );
  }

  expand(
    pageId: string,
    full?: boolean,
    raw?: boolean,
    renderViz?: boolean | ExpandVizOptions,
  ): Promise<ExpandResponse> {
    const args: Record<string, unknown> = { page_id: pageId };
    if (full !== undefined) args.full = full;
    if (raw !== undefined) args.raw = raw;
    applyExpandVizArgs(args, renderViz);
    return this.callTool<ExpandResponse>('expand', args);
  }

  search(query: string, opts?: Omit<SearchRequest, 'q'>): Promise<SearchResponse> {
    return this.callTool<SearchResponse>('search', buildSearchArgs(query, opts));
  }

  resolve(wikilink: string): Promise<ResolveResponse> {
    return this.callTool<ResolveResponse>('resolve', { wikilink });
  }

  async neighbours(
    pageId: string,
    direction: 'inbound' | 'outbound' | 'both' | 'in' | 'out' = 'both',
  ): Promise<NeighboursResponse> {
    const raw = await this.callTool<unknown>('neighbours', {
      page_id: pageId,
      direction: toServerNeighbourDirection(direction),
    });
    return normalizeNeighbours(pageId, raw);
  }

  updatePage(
    pageId: string,
    content: string,
    baseSha256: string,
    _autonomy?: string,
  ): Promise<UpdatePageResponse> {
    return this.callTool<UpdatePageResponse>('update_page', {
      page_id: pageId,
      content,
      base_sha256: baseSha256,
    });
  }

  deletePage(pageId: string): Promise<DeletePageResponse> {
    return this.callTool<DeletePageResponse>('delete_page', { page_id: pageId });
  }

  async listDrafts(): Promise<Draft[]> {
    const res = await this.callTool<Draft[] | { drafts?: Draft[] }>('list_drafts');
    const list = Array.isArray(res) ? res : (res?.drafts ?? []);
    return [...list];
  }

  async getDraft(draftId: string): Promise<Draft> {
    const res = await this.callTool<Draft | { draft: Draft }>('get_draft', { draft_id: draftId });
    return 'draft' in res ? res.draft : res;
  }

  diffDraft(draftId: string): Promise<DiffDraftResponse> {
    return this.callTool<DiffDraftResponse>('diff_draft', { draft_id: draftId });
  }

  promoteDraft(draftId: string, opts?: { content?: string }): Promise<PromoteDraftResponse> {
    return this.callTool<PromoteDraftResponse>('promote_draft', {
      draft_id: draftId,
      ...(opts?.content ? { content: opts.content } : {}),
    });
  }

  discardDraft(draftId: string): Promise<DiscardDraftResponse> {
    return this.callTool<DiscardDraftResponse>('discard_draft', { draft_id: draftId });
  }

  // ── Phase 2 wire methods (exact escurel-server contracts) ────────────────

  async listAgents(): Promise<Instance[]> {
    const res = await this.callTool<ListInstancesResponse>('list_instances', {
      skill_id: AGENT_SKILL_ID,
      limit: 100,
    });
    return res?.instances ?? [];
  }

  usageReport(req: UsageReportRequest): Promise<UsageReportResponse> {
    return this.callTool<UsageReportResponse>('usage_report', { ...req });
  }

  listRuntimes(): Promise<ListRuntimesResponse> {
    return this.callTool<ListRuntimesResponse>('list_runtimes', {});
  }

  listEvents(req: ListEventsRequest): Promise<EventsPage> {
    return this.callTool<EventsPage>('list_events', { ...req });
  }

  private warmOfflineCache(): Promise<void> {
    if (this.warmInFlight) return this.warmInFlight;
    const run = (async () => {
      for (let i = 0; i < 5; i += 1) {
        const res = (await this.invoke('sync_delta_cached_cmd', {
          targetId: this.targetId,
          workspace: this.workspace,
          sinceCursor: null,
          limit: 200,
        })) as { has_more?: boolean; offline_stale?: boolean };
        if (!res?.has_more || res?.offline_stale) break;
      }
    })()
      .catch(() => {})
      .finally(() => {
        this.warmInFlight = null;
      });
    this.warmInFlight = run;
    return run;
  }

  async listInbox(req: ListInboxRequest = {}): Promise<EventsPage> {
    if (this.targetId && this.targetId !== 'local') {
      try {
        // Always try online MCP `list_inbox` first to preserve newest-first ordering,
        // diagnostics, filters, and Team/Org gateways without `/sync/delta`.
        const online = await this.callTool<EventsPage>('list_inbox', { ...req });
        this.onOfflineStale?.(false);
        // Deduplicated bounded catch-up of the encrypted offline cache (max 200/page).
        if (!req.cursor) {
          void this.warmOfflineCache();
        }
        return online;
      } catch (onlineErr) {
        const errStatus = (onlineErr as { status?: number })?.status;
        const errCode = (onlineErr as { code?: string })?.code;
        const errMsg =
          onlineErr instanceof Error ? onlineErr.message : String(onlineErr ?? '');
        const allowRefreshTransportFallback = errCode === 'refresh_transport';
        const isAuthFailure =
          !allowRefreshTransportFallback &&
          (errStatus === 401 ||
            errStatus === 403 ||
            errCode === 'tenant_suspended' ||
            errCode === 'auth_rejected' ||
            /\b(401|403|unauthorized|forbidden|revoked|tenant_suspended)\b/i.test(errMsg));
        if (req.cursor || isAuthFailure) {
          throw onlineErr;
        }
        // Fall back to the encrypted local read cache on first-page transport failures only.
        try {
          const cached = (await this.invoke('sync_delta_cached_cmd', {
            targetId: this.targetId,
            workspace: this.workspace,
            sinceCursor: null,
            limit: 200,
          })) as {
            events?: EventsPage['events'];
            next_cursor?: string;
            has_more?: boolean;
            cursor_expired?: boolean;
            offline_stale?: boolean;
            cached_at_ms?: number;
          };
          if (cached?.offline_stale) {
            this.onOfflineStale?.(true, cached.cached_at_ms);
            let events = Array.isArray(cached.events) ? [...cached.events] : [];
            if (req.source) {
              events = events.filter((e) => e.source === req.source);
            }
            if (req.label_skill) {
              events = events.filter((e) => e.label_skill === req.label_skill);
            }
            if (!req.oldest_first) {
              events.reverse();
            }
            if (typeof req.limit === 'number' && req.limit > 0) {
              events = events.slice(0, req.limit);
            }
            return {
              events,
              next_cursor: cached.next_cursor,
              has_more: false,
            };
          }
          if (cached?.cursor_expired) {
            throw onlineErr;
          }
        } catch {
          // Preserve the original online error if cache is empty/unavailable/revoked.
        }
        throw onlineErr;
      }
    }
    this.onOfflineStale?.(false);
    return this.callTool<EventsPage>('list_inbox', { ...req });
  }

  captureEvent(req: CaptureEventRequest): Promise<CaptureEventResponse> {
    return this.callTool<CaptureEventResponse>('capture_event', { ...req });
  }

  assignEvent(eventId: string, instancePageId: string): Promise<AssignEventResponse> {
    return this.callTool<AssignEventResponse>('assign_event', {
      event_id: eventId,
      instance_page_id: instancePageId,
    });
  }

  dismissEvent(eventId: string): Promise<DismissEventResponse> {
    return this.callTool<DismissEventResponse>('dismiss_event', {
      event_id: eventId,
    });
  }

  sendRunControl(
    req: RunControlInput,
    opts?: SendRunControlOptions,
  ): Promise<SendOutcome<ControlResult>> {
    return sendRunControlViaTransport(this, req, opts);
  }

  listLineage(req: ListLineageRequest): Promise<ListLineageResponse> {
    return this.callTool<ListLineageResponse>('list_lineage', { ...req });
  }

  getRunToolCalls(req: GetRunToolCallsRequest): Promise<GetRunToolCallsResponse> {
    return this.callTool<GetRunToolCallsResponse>('get_run_tool_calls', { ...req });
  }

  async fetchRunTranscript(runId: string): Promise<FetchRunTranscriptResponse> {
    const res = await this.callTool<FetchRunTranscriptResponse>('fetch_blob', { run_id: runId });
    return res && typeof res === 'object' && 'blob' in res ? res : { blob: null };
  }

  listMessages(req: ListMessagesRequest): Promise<ListMessagesResponse> {
    return this.callTool<ListMessagesResponse>('list_messages', { ...req });
  }

  appendMessage(req: AppendMessageRequest): Promise<AppendMessageResponse> {
    return this.callTool<AppendMessageResponse>('append_message', { ...req });
  }

  listCredentials(): Promise<ListCredentialsResponse> {
    return this.callTool<ListCredentialsResponse>('list_credentials', {});
  }

  listEndpoints(): Promise<ListEndpointsResponse> {
    return this.callTool<ListEndpointsResponse>('list_endpoints', {});
  }

  validateEndpoints(): Promise<ValidateEndpointsResponse> {
    return this.callTool<ValidateEndpointsResponse>('validate_endpoints', {});
  }

  validateBindings(): Promise<ValidateBindingsResponse> {
    return this.callTool<ValidateBindingsResponse>('validate_bindings', {});
  }

  queryInstance(req: QueryInstanceRequest): Promise<QueryInstanceResponse> {
    return this.callTool<QueryInstanceResponse>('query_instance', { ...req });
  }

  listPacks(): Promise<ListPacksResponse> {
    return this.callTool<ListPacksResponse>('list_packs', {});
  }

  listWebhookDeliveries(limit?: number): Promise<WebhookDeliveriesResponse> {
    return this.callTool<WebhookDeliveriesResponse>(
      'admin_webhook_deliveries',
      limit !== undefined ? { limit } : {},
    );
  }
}
