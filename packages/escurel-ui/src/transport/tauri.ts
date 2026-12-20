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

export type TauriInvokeFn = (
  cmd: string,
  args?: Record<string, unknown>,
) => Promise<unknown>;

export interface TauriTransportOptions {
  workspace: string;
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

/**
 * Transport adapter for Tauri Desktop.
 * Routes every call through Rust's `mcp_call_cmd` command so ZERO bearer tokens ever enter WebView JS.
 */
export class TauriTransport implements EscurelTransport {
  private readonly workspace: string;
  private readonly invoke: TauriInvokeFn;

  constructor(options: TauriTransportOptions) {
    this.workspace = options.workspace;
    this.invoke = options.invoke ?? defaultTauriInvoke();
  }

  private async callTool<T>(name: string, args: Record<string, unknown> = {}): Promise<T> {
    const raw = await this.invoke('mcp_call_cmd', {
      workspace: this.workspace,
      method: 'tools/call',
      params: { name, arguments: args },
    });
    return unwrapMcpToolResult<T>(raw);
  }

  whoami(): Promise<WhoAmI> {
    return this.callTool<WhoAmI>('whoami');
  }

  async listTools(): Promise<string[]> {
    const raw = (await this.invoke('mcp_call_cmd', {
      workspace: this.workspace,
      method: 'tools/list',
      params: {},
    })) as { tools?: Array<{ name: string }> } | string[];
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
