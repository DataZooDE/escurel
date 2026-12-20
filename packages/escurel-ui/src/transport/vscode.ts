import type {
  Draft,
  ExpandResponse,
  ListInstancesResponse,
  PromoteDraftResponse,
  ResolveResponse,
  SearchResponse,
  Skill,
  UpdatePageResponse,
} from '../shared/types';
import {
  buildListInstancesArgs,
  normalizeNeighbours,
  toServerNeighbourDirection,
  type DeletePageResponse,
  type DiscardDraftResponse,
  type EscurelTransport,
  type NeighboursResponse,
  type WhoAmI,
} from './types';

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
  error?: { code?: number; message?: string };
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
      call.reject(new Error(data.error.message ?? 'VS Code transport error'));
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
    const res = await this.request<string[] | { tools?: Array<{ name: string }> }>('tools/list');
    if (Array.isArray(res)) return res;
    return (res.tools ?? []).map((t) => t.name);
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

  expand(pageId: string, full?: boolean, raw?: boolean): Promise<ExpandResponse> {
    const params: Record<string, unknown> = { page_id: pageId };
    if (full !== undefined) params.full = full;
    if (raw !== undefined) params.raw = raw;
    return this.request<ExpandResponse>('expand', params);
  }

  search(query: string): Promise<SearchResponse> {
    return this.request<SearchResponse>('search', { q: query });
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

  promoteDraft(draftId: string): Promise<PromoteDraftResponse> {
    return this.request<PromoteDraftResponse>('promote_draft', { draft_id: draftId });
  }

  discardDraft(draftId: string): Promise<DiscardDraftResponse> {
    return this.request<DiscardDraftResponse>('discard_draft', { draft_id: draftId });
  }
}
