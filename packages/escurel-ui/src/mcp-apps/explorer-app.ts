import '../components/knowledge-explorer/knowledge-explorer';
import type { EscurelKnowledgeExplorer } from '../components/knowledge-explorer/knowledge-explorer';
import { McpAppTransport, type McpAppToolResult } from '../transport/mcp-app';

type ThemeProvenance = 'host' | 'user' | 'os';

const root = document.getElementById('app') ?? document.body;
const transport = new McpAppTransport();
const el = document.createElement('escurel-knowledge-explorer') as EscurelKnowledgeExplorer;
root.replaceChildren(el);

const colorSchemeMedia =
  typeof window !== 'undefined' && typeof window.matchMedia === 'function'
    ? window.matchMedia('(prefers-color-scheme: dark)')
    : undefined;

function detectInitialTheme(): { theme: 'light' | 'dark'; provenance: ThemeProvenance } {
  const explicit =
    root?.getAttribute('data-theme') ??
    root?.closest?.('[data-theme]')?.getAttribute('data-theme') ??
    (typeof document !== 'undefined'
      ? document.documentElement?.getAttribute('data-theme') ??
        document.body?.getAttribute('data-theme')
      : null);
  if (explicit === 'dark' || explicit === 'light') {
    return { theme: explicit, provenance: 'user' };
  }
  return { theme: colorSchemeMedia?.matches ? 'dark' : 'light', provenance: 'os' };
}

const initialTheme = detectInitialTheme();
let initialized = false;
let themeProvenance: ThemeProvenance = initialTheme.provenance;
let currentTheme: 'light' | 'dark' = initialTheme.theme;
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
  themeProvenance = 'host';
  currentTheme = next;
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

colorSchemeMedia?.addEventListener?.('change', (ev) => {
  if (themeProvenance === 'os') {
    currentTheme = (ev?.matches ?? colorSchemeMedia.matches) ? 'dark' : 'light';
    applyTheme(currentTheme);
  }
});

const ro = new ResizeObserver(() => {
  transport.notifySizeChange(root.scrollWidth, root.scrollHeight);
});
ro.observe(root);

applyTheme(currentTheme);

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
