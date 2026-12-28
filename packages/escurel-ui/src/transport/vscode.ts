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
export interface VsCodeMessenger {
  postMessage(message: unknown): void;
}

export interface MessageEventTargetLike {
  addEventListener(type: string, listener: (event: MessageEvent) => void): void;
  removeEventListener(type: string, listener: (event: MessageEvent) => void): void;
}

interface PendingCall {
  resolve(value: unknown): void;
  reject(error: Error): void;
}

interface TransportResponseMsg {
  type: 'escurel-transport-response';
  requestId: string;
  result?: unknown;
  error?: { code?: number | string; message?: string; data?: { code?: string } };
}

/**
 * Transport adapter for VS Code webviews bridging `acquireVsCodeApi().postMessage(...)`.
 */
export class VsCodeTransport implements EscurelTransport {
  private nextId = 1;
  private readonly pending = new Map<string, PendingCall>();
  private readonly onMessage = (event: MessageEvent): void => {
    const data = event.data as Partial<TransportResponseMsg> | undefined;
    if (!data || data.type !== 'escurel-transport-response' || typeof data.requestId !== 'string') {
      return;
    }
    const call = this.pending.get(data.requestId);
    if (!call) return;
    this.pending.delete(data.requestId);
    if (data.error) {
      call.reject(toRpcError(data.error, 'VS Code transport error'));
    } else {
      call.resolve(data.result);
    }
  };

  constructor(
    private readonly messenger: VsCodeMessenger,
    private readonly target: MessageEventTargetLike = window,
  ) {
    this.target.addEventListener('message', this.onMessage);
  }

  dispose(): void {
    this.target.removeEventListener('message', this.onMessage);
    for (const [, call] of this.pending) {
      call.reject(new Error('VsCodeTransport disposed'));
    }
    this.pending.clear();
  }

  private request<T>(method: string, params: Record<string, unknown> = {}): Promise<T> {
    const requestId = `vsc-${this.nextId++}`;
    return new Promise<T>((resolve, reject) => {
      this.pending.set(requestId, {
        resolve: (value) => resolve(value as T),
        reject,
      });
      this.messenger.postMessage({
        type: 'escurel-transport-request',
        requestId,
        method,
        params,
      });
    });
  }

  whoami(): Promise<WhoAmI> {
    return this.request<WhoAmI>('whoami');
  }

  async listTools(): Promise<string[]> {
    return (await this.listToolDescriptors()).map((t) => t.name);
  }

  async listToolDescriptors(): Promise<ToolDescriptor[]> {
    const res = await this.request<unknown>('tools/list');
    return normalizeToolDescriptors(res);
  }

  async getCapabilities(): Promise<EscurelCapabilities> {
    const [me, tools] = await Promise.all([
      this.whoami().catch(() => ({ subject: 'local', is_admin: false })),
      this.listTools().catch(() => [] as string[]),
    ]);
    return deriveCapabilities(me, tools);
  }

  async listSkills(): Promise<Skill[]> {
    const res = await this.request<Skill[] | { skills?: Skill[] }>('list_skills');
    return Array.isArray(res) ? res : (res.skills ?? []);
  }

  listInstances(
    skillId: string,
    cursor?: string,
    filter?: Record<string, string>,
  ): Promise<ListInstancesResponse> {
    return this.request<ListInstancesResponse>(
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
    const params: Record<string, unknown> = { page_id: pageId };
    if (full !== undefined) params.full = full;
    if (raw !== undefined) params.raw = raw;
    applyExpandVizArgs(params, renderViz);
    return this.request<ExpandResponse>('expand', params);
  }

  search(query: string, opts?: Omit<SearchRequest, 'q'>): Promise<SearchResponse> {
    return this.request<SearchResponse>('search', buildSearchArgs(query, opts));
  }

  resolve(wikilink: string): Promise<ResolveResponse> {
    return this.request<ResolveResponse>('resolve', { wikilink });
  }

  async neighbours(
    pageId: string,
    direction: 'inbound' | 'outbound' | 'both' | 'in' | 'out' = 'both',
  ): Promise<NeighboursResponse> {
    const raw = await this.request<unknown>('neighbours', {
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
    return this.request<UpdatePageResponse>('update_page', {
      page_id: pageId,
      content,
      base_sha256: baseSha256,
    });
  }

  deletePage(pageId: string): Promise<DeletePageResponse> {
    return this.request<DeletePageResponse>('delete_page', { page_id: pageId });
  }

  async listDrafts(): Promise<Draft[]> {
    const res = await this.request<Draft[] | { drafts?: Draft[] }>('list_drafts');
    return Array.isArray(res) ? res : (res.drafts ?? []);
  }

  async getDraft(draftId: string): Promise<Draft> {
    const res = await this.request<Draft | { draft: Draft }>('get_draft', { draft_id: draftId });
    return 'draft' in res ? res.draft : res;
  }

  diffDraft(draftId: string): Promise<DiffDraftResponse> {
    return this.request<DiffDraftResponse>('diff_draft', { draft_id: draftId });
  }

  promoteDraft(draftId: string, opts?: { content?: string }): Promise<PromoteDraftResponse> {
    return this.request<PromoteDraftResponse>('promote_draft', {
      draft_id: draftId,
      ...(opts?.content ? { content: opts.content } : {}),
    });
  }

  discardDraft(draftId: string): Promise<DiscardDraftResponse> {
    return this.request<DiscardDraftResponse>('discard_draft', { draft_id: draftId });
  }

  // ── Phase 2 wire methods ─────────────────────────────────────────────────

  async listAgents(): Promise<Instance[]> {
    const res = await this.request<ListInstancesResponse>('list_instances', {
      skill_id: AGENT_SKILL_ID,
      limit: 100,
    });
    return res?.instances ?? [];
  }

  usageReport(req: UsageReportRequest): Promise<UsageReportResponse> {
    return this.request<UsageReportResponse>('usage_report', { ...req });
  }

  listRuntimes(): Promise<ListRuntimesResponse> {
    return this.request<ListRuntimesResponse>('list_runtimes', {});
  }

  listEvents(req: ListEventsRequest): Promise<EventsPage> {
    return this.request<EventsPage>('list_events', { ...req });
  }

  listInbox(req: ListInboxRequest = {}): Promise<EventsPage> {
    return this.request<EventsPage>('list_inbox', { ...req });
  }

  captureEvent(req: CaptureEventRequest): Promise<CaptureEventResponse> {
    return this.request<CaptureEventResponse>('capture_event', { ...req });
  }

  assignEvent(eventId: string, instancePageId: string): Promise<AssignEventResponse> {
    return this.request<AssignEventResponse>('assign_event', {
      event_id: eventId,
      instance_page_id: instancePageId,
    });
  }

  dismissEvent(eventId: string): Promise<DismissEventResponse> {
    return this.request<DismissEventResponse>('dismiss_event', {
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
    return this.request<ListLineageResponse>('list_lineage', { ...req });
  }

  getRunToolCalls(req: GetRunToolCallsRequest): Promise<GetRunToolCallsResponse> {
    return this.request<GetRunToolCallsResponse>('get_run_tool_calls', { ...req });
  }

  fetchRunTranscript(runId: string): Promise<FetchRunTranscriptResponse> {
    return this.request<FetchRunTranscriptResponse>('fetch_blob', { run_id: runId });
  }

  listMessages(req: ListMessagesRequest): Promise<ListMessagesResponse> {
    return this.request<ListMessagesResponse>('list_messages', { ...req });
  }

  appendMessage(req: AppendMessageRequest): Promise<AppendMessageResponse> {
    return this.request<AppendMessageResponse>('append_message', { ...req });
  }

  listCredentials(): Promise<ListCredentialsResponse> {
    return this.request<ListCredentialsResponse>('list_credentials', {});
  }

  listEndpoints(): Promise<ListEndpointsResponse> {
    return this.request<ListEndpointsResponse>('list_endpoints', {});
  }

  validateEndpoints(): Promise<ValidateEndpointsResponse> {
    return this.request<ValidateEndpointsResponse>('validate_endpoints', {});
  }

  validateBindings(): Promise<ValidateBindingsResponse> {
    return this.request<ValidateBindingsResponse>('validate_bindings', {});
  }

  queryInstance(req: QueryInstanceRequest): Promise<QueryInstanceResponse> {
    return this.request<QueryInstanceResponse>('query_instance', { ...req });
  }

  listPacks(): Promise<ListPacksResponse> {
    return this.request<ListPacksResponse>('list_packs', {});
  }

  listWebhookDeliveries(limit?: number): Promise<WebhookDeliveriesResponse> {
    return this.request<WebhookDeliveriesResponse>(
      'admin_webhook_deliveries',
      limit !== undefined ? { limit } : {},
    );
  }
}
