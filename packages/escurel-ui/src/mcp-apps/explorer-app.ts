import '../components/knowledge-explorer/knowledge-explorer';
import type { EscurelKnowledgeExplorer } from '../components/knowledge-explorer/knowledge-explorer';
import { detectVizTheme } from '../theme/detect-viz-theme';
import { McpAppTransport, type McpAppToolResult } from '../transport/mcp-app';

const root = document.getElementById('app') ?? document.body;
const transport = new McpAppTransport();
const el = document.createElement('escurel-knowledge-explorer') as EscurelKnowledgeExplorer;
root.replaceChildren(el);

let initialized = false;
let hostTheme: 'light' | 'dark' | undefined;
let pendingToolInput: Record<string, unknown> | undefined;
let pendingToolResult: McpAppToolResult | undefined;
/** The page the tool input already opened: its result names the same one. */
let openedPageId: string | undefined;

function readThemeFromContext(ctx?: Record<string, unknown>): 'light' | 'dark' | undefined {
  const t = ctx?.theme;
  if (t === 'dark' || t === 'light') return t;
  return undefined;
}

function applyTheme(theme: 'light' | 'dark'): void {
  document.documentElement?.setAttribute('data-theme', theme);
  el.setAttribute('data-theme', theme);
}

function applyHostTheme(next: 'light' | 'dark' | undefined): void {
  if (!next) return;
  hostTheme = next;
  applyTheme(next);
}

function applyToolInput(params: Record<string, unknown>): void {
  const args = (params.arguments ?? params) as Record<string, unknown>;
  if (typeof args.page_id === 'string') {
    openedPageId = args.page_id;
    void el.openPage(args.page_id);
  } else if (typeof args.skill_id === 'string') el.openSkill(args.skill_id);
  else if (typeof args.draft_id === 'string') void el.openDraft(args.draft_id);
}

transport.onHostContextChange((ctx) => {
  applyHostTheme(readThemeFromContext(ctx));
});

transport.onToolInput((params) => {
  if (initialized) applyToolInput(params);
  else pendingToolInput = params;
});

function applyToolResult(result: McpAppToolResult): void {
  if (result.error) {
    el.reportError(result.error.message);
    return;
  }
  const data = result.data as { page_id?: unknown; page?: { page_id?: unknown } } | null;
  const pageId = data?.page_id ?? data?.page?.page_id;
  if (typeof pageId === 'string' && pageId !== openedPageId) {
    openedPageId = pageId;
    void el.openPage(pageId);
  }
}

transport.onToolResult((result) => {
  if (initialized) applyToolResult(result);
  else pendingToolResult = result;
});

if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
  const mql = window.matchMedia('(prefers-color-scheme: dark)');
  mql.addEventListener?.('change', () => {
    if (!hostTheme) applyTheme(detectVizTheme(root));
  });
}

const ro = new ResizeObserver(() => {
  transport.notifySizeChange(root.scrollWidth, root.scrollHeight);
});
ro.observe(root);

applyTheme(detectVizTheme(root));

void (async () => {
  const init = await transport
    .initialize({ name: 'escurel-explorer', version: '0.1.0' })
    .catch(() => undefined);
  applyHostTheme(readThemeFromContext(init?.hostContext));
  initialized = true;
  el.transport = transport;
  if (pendingToolInput) {
    applyToolInput(pendingToolInput);
    pendingToolInput = undefined;
  }
  if (pendingToolResult) {
    applyToolResult(pendingToolResult);
    pendingToolResult = undefined;
  }
})();
