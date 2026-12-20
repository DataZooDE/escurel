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
  unwrapMcpToolResult,
  type DeletePageResponse,
  type DiscardDraftResponse,
  type EscurelTransport,
  type NeighboursResponse,
  type WhoAmI,
} from './types';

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

interface PendingRpc {
  resolve(value: unknown): void;
  reject(error: Error): void;
}

/**
 * SEP-1865 MCP Apps transport over `window.parent.postMessage` JSON-RPC 2.0.
 * Handles `ui/initialize`, `ui/notifications/initialized`, `ui/notifications/tool-input`,
 * `ui/notifications/tool-result`, `tools/call`, and `ui/size-change`.
 */
export class McpAppTransport implements EscurelTransport {
  private readonly win: McpAppWindowLike;
  private readonly targetOrigin: string;
  private nextId = 1;
  private readonly pending = new Map<number | string, PendingRpc>();
  private readonly toolInputListeners = new Set<(params: Record<string, unknown>) => void>();
  private readonly toolResultListeners = new Set<(params: Record<string, unknown>) => void>();

  private readonly onMessage = (event: MessageEvent): void => {
    if (event.source && event.source !== this.win.parent) return;
    const msg = event.data;
    if (!msg || typeof msg !== 'object') return;
    const rpc = msg as {
      jsonrpc?: string;
      id?: number | string;
      method?: string;
      params?: Record<string, unknown>;
      result?: unknown;
      error?: { code?: number; message?: string };
    };
    if (rpc.jsonrpc !== '2.0') return;

    if (rpc.id !== undefined && this.pending.has(rpc.id)) {
      const call = this.pending.get(rpc.id)!;
      this.pending.delete(rpc.id);
      if (rpc.error) {
        call.reject(new Error(rpc.error.message ?? 'MCP App RPC error'));
      } else {
        call.resolve(rpc.result);
      }
      return;
    }

    if (rpc.method === 'ui/notifications/tool-input' && rpc.params) {
      for (const cb of this.toolInputListeners) cb(rpc.params);
    } else if (rpc.method === 'ui/notifications/tool-result' && rpc.params) {
      for (const cb of this.toolResultListeners) cb(rpc.params);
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

  onToolResult(cb: (params: Record<string, unknown>) => void): () => void {
    this.toolResultListeners.add(cb);
    return () => this.toolResultListeners.delete(cb);
  }

  notifySizeChange(width: number, height: number): void {
    this.rpcNotify('ui/size-change', { width, height });
  }

  private async callTool<T>(name: string, args: Record<string, unknown> = {}): Promise<T> {
    const raw = await this.rpcRequest<unknown>('tools/call', { name, arguments: args });
    return unwrapMcpToolResult<T>(raw);
  }

  whoami(): Promise<WhoAmI> {
    return this.callTool<WhoAmI>('whoami');
  }

  async listTools(): Promise<string[]> {
    const raw = await this.rpcRequest<{ tools?: Array<{ name: string }> } | string[]>('tools/list');
    if (Array.isArray(raw)) return raw;
    return (raw?.tools ?? []).map((t) => t.name);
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

  expand(pageId: string, full?: boolean, raw?: boolean): Promise<ExpandResponse> {
    const args: Record<string, unknown> = { page_id: pageId };
    if (full !== undefined) args.full = full;
    if (raw !== undefined) args.raw = raw;
    return this.callTool<ExpandResponse>('expand', args);
  }

  search(query: string): Promise<SearchResponse> {
    return this.callTool<SearchResponse>('search', { q: query });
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

  promoteDraft(draftId: string): Promise<PromoteDraftResponse> {
    return this.callTool<PromoteDraftResponse>('promote_draft', { draft_id: draftId });
  }

  discardDraft(draftId: string): Promise<DiscardDraftResponse> {
    return this.callTool<DiscardDraftResponse>('discard_draft', { draft_id: draftId });
  }
}
