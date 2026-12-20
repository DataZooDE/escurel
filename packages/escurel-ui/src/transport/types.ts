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

export interface WhoAmI {
  subject: string;
  role?: string;
  workspace?: string;
  capabilities?: Record<string, boolean>;
  [key: string]: unknown;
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
