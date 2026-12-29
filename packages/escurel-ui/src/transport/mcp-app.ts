import { toRpcError, type EscurelRpcError } from './errors';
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

export interface PostMessageTarget {
  postMessage(message: unknown, targetOrigin: string): void;
}

export interface McpAppWindowLike {
  parent: PostMessageTarget;
  addEventListener(type: string, listener: (event: MessageEvent) => void): void;
  removeEventListener(type: string, listener: (event: MessageEvent) => void): void;
}

export interface McpAppInitResult {
  protocolVersion?: string;
  hostInfo?: Record<string, unknown>;
  hostCapabilities?: Record<string, unknown>;
  hostContext?: Record<string, unknown>;
  [key: string]: unknown;
}

export interface McpAppTransportOptions {
  targetWindow?: McpAppWindowLike;
  targetOrigin?: string;
}

/** What the host's tool call returned: its unwrapped payload, or the error it reported. */
export type McpAppToolResult =
  | { data: unknown; error?: undefined }
  | { error: EscurelRpcError; data?: undefined };

function readToolResult(params: Record<string, unknown>): McpAppToolResult {
  try {
    return { data: unwrapMcpToolResult<unknown>(params) };
  } catch (err) {
    return { error: toRpcError(err) };
  }
}

interface PendingRpc {
  resolve(value: unknown): void;
  reject(error: Error): void;
}

/**
 * SEP-1865 MCP Apps transport over `window.parent.postMessage` JSON-RPC 2.0.
 * Handles `ui/initialize`, `ui/notifications/initialized`, `ui/notifications/tool-input`,
 * `ui/notifications/tool-result`, `tools/call`, `ui/notifications/size-changed`, and `ui/resource-teardown`.
 */
export class McpAppTransport implements EscurelTransport {
  private readonly win: McpAppWindowLike;
  private readonly targetOrigin: string;
  private nextId = 1;
  private readonly pending = new Map<number | string, PendingRpc>();
  private readonly toolInputListeners = new Set<(params: Record<string, unknown>) => void>();
  private readonly toolResultListeners = new Set<(result: McpAppToolResult) => void>();
  private readonly hostContextListeners = new Set<(ctx: Record<string, unknown>) => void>();

  private readonly onMessage = (event: MessageEvent): void => {
    if (event.source !== (this.win.parent as unknown)) return;
    const msg = event.data;
    if (!msg || typeof msg !== 'object') return;
    const rpc = msg as {
      jsonrpc?: string;
      id?: number | string;
      method?: string;
      params?: Record<string, unknown>;
      result?: unknown;
      error?: { code?: number | string; message?: string; data?: { code?: string } };
    };
    if (rpc.jsonrpc !== '2.0') return;

    // A request from the host counts its ids separately, so one may equal a pending call of ours.
    if (rpc.method === 'ui/resource-teardown' && rpc.id !== undefined) {
      this.win.parent.postMessage({ jsonrpc: '2.0', id: rpc.id, result: {} }, this.targetOrigin);
      return;
    }

    if (rpc.method === undefined && rpc.id !== undefined && this.pending.has(rpc.id)) {
      const call = this.pending.get(rpc.id)!;
      this.pending.delete(rpc.id);
      if (rpc.error) {
        call.reject(toRpcError(rpc.error, 'MCP App RPC error'));
      } else {
        call.resolve(rpc.result);
      }
      return;
    }

    if (rpc.method === 'ui/notifications/tool-input' && rpc.params) {
      for (const cb of this.toolInputListeners) cb(rpc.params);
    } else if (rpc.method === 'ui/notifications/tool-result' && rpc.params) {
      const result = readToolResult(rpc.params);
      for (const cb of this.toolResultListeners) cb(result);
    } else if (rpc.method === 'ui/notifications/host-context-changed' && rpc.params) {
      for (const cb of this.hostContextListeners) cb(rpc.params);
    }
  };

  constructor(options: McpAppTransportOptions = {}) {
    this.win = options.targetWindow ?? (window as unknown as McpAppWindowLike);
    this.targetOrigin = options.targetOrigin ?? '*';
    this.win.addEventListener('message', this.onMessage);
  }

  dispose(): void {
    this.win.removeEventListener('message', this.onMessage);
    for (const [, call] of this.pending) {
      call.reject(new Error('McpAppTransport disposed'));
    }
    this.pending.clear();
    this.toolInputListeners.clear();
    this.toolResultListeners.clear();
    this.hostContextListeners.clear();
  }

  private rpcRequest<T>(method: string, params: Record<string, unknown> = {}): Promise<T> {
    const id = this.nextId++;
    return new Promise<T>((resolve, reject) => {
      this.pending.set(id, {
        resolve: (value) => resolve(value as T),
        reject,
      });
      this.win.parent.postMessage({ jsonrpc: '2.0', id, method, params }, this.targetOrigin);
    });
  }

  private rpcNotify(method: string, params: Record<string, unknown> = {}): void {
    this.win.parent.postMessage({ jsonrpc: '2.0', method, params }, this.targetOrigin);
  }

  async initialize(appInfo: { name: string; version: string }): Promise<McpAppInitResult> {
    const result = await this.rpcRequest<McpAppInitResult>('ui/initialize', {
      protocolVersion: '2025-11-21',
      appInfo,
      appCapabilities: {},
    });
    this.rpcNotify('ui/notifications/initialized', {});
    return result;
  }

  onToolInput(cb: (params: Record<string, unknown>) => void): () => void {
    this.toolInputListeners.add(cb);
    return () => this.toolInputListeners.delete(cb);
  }

  onToolResult(cb: (result: McpAppToolResult) => void): () => void {
    this.toolResultListeners.add(cb);
    return () => this.toolResultListeners.delete(cb);
  }

  onHostContextChange(cb: (ctx: Record<string, unknown>) => void): () => void {
    this.hostContextListeners.add(cb);
    return () => this.hostContextListeners.delete(cb);
  }

  notifySizeChange(width: number, height: number): void {
    this.rpcNotify('ui/notifications/size-changed', { width, height });
  }

  private async callTool<T>(name: string, args: Record<string, unknown> = {}): Promise<T> {
    const raw = await this.rpcRequest<unknown>('tools/call', { name, arguments: args });
    return unwrapMcpToolResult<T>(raw);
  }

  whoami(): Promise<WhoAmI> {
    return this.callTool<WhoAmI>('whoami');
  }

  async listTools(): Promise<string[]> {
    return (await this.listToolDescriptors()).map((t) => t.name);
  }

  async listToolDescriptors(): Promise<ToolDescriptor[]> {
    const raw = await this.rpcRequest<unknown>('tools/list');
    return normalizeToolDescriptors(raw);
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
    return Array.isArray(res) ? res : (res?.skills ?? []);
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
    return Array.isArray(res) ? res : (res?.drafts ?? []);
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

  // ── Phase 2 wire methods ─────────────────────────────────────────────────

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

  listInbox(req: ListInboxRequest = {}): Promise<EventsPage> {
    return this.callTool<EventsPage>('list_inbox', { ...req });
  }

  captureEvent(req: CaptureEventRequest): Promise<CaptureEventResponse> {
    return this.callTool<CaptureEventResponse>('capture_event', { ...req });
  }

  ingestUpload(req: IngestUploadRequest): Promise<IngestUploadResponse> {
    return this.callTool<IngestUploadResponse>('ingest_upload', { ...req });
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
