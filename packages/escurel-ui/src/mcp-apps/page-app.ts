import '../components/page-as-ui/page-as-ui';
import type { EscurelPageAsUi } from '../components/page-as-ui/page-as-ui';
import { buildPageModel } from '../shared/page';
import { bucketVizWidth, hasVizBlocks } from '../shared/markdown';
import { detectVizTheme } from '../theme/detect-viz-theme';
import type { ExpandResponse, Skill } from '../shared/types';
import { McpAppTransport } from '../transport/mcp-app';
import type { ExpandVizOptions } from '../transport/types';
import type { WebviewToHost } from '../shared/protocol';
import { errorText } from '../transport/errors';

const root = document.getElementById('app') ?? document.body;
const transport = new McpAppTransport();
const el = document.createElement('escurel-page-as-ui') as EscurelPageAsUi;
el.hostCapabilities = ['open-wikilink', 'open-page', 'refresh'];
root.replaceChildren(el);

let openPageId: string | undefined;
let openBody = '';
let openSkillId = 'page';
let openGeneration = 0;
let hostTheme: 'light' | 'dark' | undefined;
let lastVizTheme: 'light' | 'dark' | undefined;
let lastVizWidth: number | undefined;
let resizeTimer: number | undefined;

function readThemeFromContext(ctx?: Record<string, unknown>): 'light' | 'dark' | undefined {
  const t = ctx?.theme;
  if (t === 'dark' || t === 'light') return t;
  return undefined;
}

function effectiveTheme(): 'light' | 'dark' {
  return hostTheme ?? detectVizTheme(root);
}

function effectiveWidth(): number {
  const measured = root.clientWidth || document.documentElement?.clientWidth || window.innerWidth || 0;
  return bucketVizWidth(measured);
}

function applyThemeAttribute(theme: 'light' | 'dark'): void {
  document.documentElement?.setAttribute('data-theme', theme);
  el.setAttribute('data-theme', theme);
}

function currentVizOptions(): ExpandVizOptions {
  return {
    renderViz: true,
    vizTheme: effectiveTheme(),
    vizWidth: effectiveWidth(),
  };
}

function reloadActiveVizIfChanged(): void {
  if (!openPageId || !hasVizBlocks(openBody)) return;
  const opts = currentVizOptions();
  if (opts.vizTheme === lastVizTheme && opts.vizWidth === lastVizWidth) return;
  const targetId = openPageId;
  const gen = ++openGeneration;
  lastVizTheme = opts.vizTheme;
  lastVizWidth = opts.vizWidth;
  void transport
    .expand(targetId, true, false, opts)
    .then((expanded) => {
      if (gen === openGeneration && openPageId === targetId) {
        hydratePage(expanded, { skipVizRefetch: true });
      }
    })
    .catch(() => undefined);
}

function applyHostTheme(next: 'light' | 'dark' | undefined): void {
  if (!next) return;
  hostTheme = next;
  applyThemeAttribute(next);
  reloadActiveVizIfChanged();
}

function openPage(pageId: string): void {
  openPageId = pageId;
  const gen = ++openGeneration;
  const opts = currentVizOptions();
  lastVizTheme = opts.vizTheme;
  lastVizWidth = opts.vizWidth;
  el.error = undefined;
  void transport
    .expand(pageId, true, false, opts)
    .then((expanded) => {
      if (gen === openGeneration && openPageId === pageId) {
        hydratePage(expanded, { skipVizRefetch: true });
      }
    })
    .catch((err) => {
      if (gen === openGeneration && openPageId === pageId) el.error = errorText(err);
    });
}

async function openWikilink(wikilink: string): Promise<void> {
  try {
    const target = await transport.resolve(wikilink);
    if (target.exists && target.page?.page_id) openPage(target.page.page_id);
    else el.error = `No page found for ${wikilink}.`;
  } catch (err) {
    el.error = errorText(err);
  }
}

el.addEventListener('escurel-message', (e) => {
  const msg = (e as CustomEvent<WebviewToHost>).detail;
  if (msg.type === 'open-wikilink') void openWikilink(msg.wikilink);
  else if (msg.type === 'open-page') openPage(msg.pageId);
  else if (msg.type === 'refresh' && openPageId) openPage(openPageId);
});

const skillCache = new Map<string, Skill>();
let skillsLoaded: Promise<void> | undefined;

function ensureSkillsLoaded(): Promise<void> {
  if (!skillsLoaded) {
    skillsLoaded = transport
      .listSkills()
      .then((skills) => {
        for (const s of skills) {
          skillCache.set(s.id, s);
        }
      })
      .catch(() => undefined);
  }
  return skillsLoaded;
}

function fallbackSkill(id: string): Skill {
  return {
    id: id || 'page',
    description: '',
    required_frontmatter: [],
    optional_frontmatter: [],
    is_event_typed: false,
    visibility: 'public',
    owner_field: null,
    backend: { kind: 'git' },
    capabilities: { writable: true, granularity: 'page', search: 'hybrid', supports_crdt: false },
    layer: 'overlay',
    autonomy: 'review',
  };
}

function renderExpanded(expanded: ExpandResponse, skill: Skill): void {
  el.model = buildPageModel(expanded, skill);
  transport.notifySizeChange(root.scrollWidth, root.scrollHeight);
}

function hydratePage(data: unknown, opts: { skipVizRefetch?: boolean } = {}): void {
  const expanded = data as (ExpandResponse & { skill?: Skill }) | null;
  if (!expanded?.page) return;
  el.error = undefined;
  openPageId = expanded.page.page_id;
  openBody = typeof expanded.body === 'string' ? expanded.body : '';
  const skillId = expanded.page.skill ?? 'page';
  openSkillId = skillId;
  const payloadSkill =
    expanded.skill && typeof expanded.skill.id === 'string' ? expanded.skill : undefined;
  if (payloadSkill) {
    skillCache.set(payloadSkill.id, payloadSkill);
    renderExpanded(expanded, payloadSkill);
  } else {
    const cached = skillCache.get(skillId);
    if (cached) {
      renderExpanded(expanded, cached);
    } else {
      // Render immediately while resolving real skill autonomy & description via list_skills.
      renderExpanded(expanded, fallbackSkill(skillId));
      void ensureSkillsLoaded().then(() => {
        const resolved = skillCache.get(skillId);
        if (resolved && openPageId === expanded.page?.page_id) {
          renderExpanded(expanded, resolved);
        }
      });
    }
  }
  // When the host called `expand` without `render_viz`, fetch rendered SVGs iframe-side (0 LLM tokens).
  if (
    !opts.skipVizRefetch &&
    hasVizBlocks(openBody) &&
    !expanded.rendered_viz?.length
  ) {
    const targetId = expanded.page.page_id;
    const gen = ++openGeneration;
    const vizOpts = currentVizOptions();
    lastVizTheme = vizOpts.vizTheme;
    lastVizWidth = vizOpts.vizWidth;
    void transport
      .expand(targetId, true, false, vizOpts)
      .then((withViz) => {
        if (gen === openGeneration && openPageId === targetId && withViz.rendered_viz?.length) {
          const sk = skillCache.get(openSkillId) ?? fallbackSkill(openSkillId);
          renderExpanded(withViz, sk);
        }
      })
      .catch(() => undefined);
  }
}

transport.onHostContextChange((ctx) => {
  applyHostTheme(readThemeFromContext(ctx));
});

transport.onToolResult((result) => {
  if (result.error) el.error = result.error.message;
  else hydratePage(result.data);
});
transport.onToolInput((params) => {
  const args = (params.arguments ?? params) as Record<string, unknown>;
  if (typeof args.page_id === 'string') openPage(args.page_id);
});

if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
  const mql = window.matchMedia('(prefers-color-scheme: dark)');
  mql.addEventListener?.('change', () => {
    if (!hostTheme) {
      applyThemeAttribute(effectiveTheme());
      reloadActiveVizIfChanged();
    }
  });
}

if (typeof ResizeObserver !== 'undefined') {
  const ro = new ResizeObserver(() => {
    transport.notifySizeChange(root.scrollWidth, root.scrollHeight);
    if (resizeTimer !== undefined) window.clearTimeout(resizeTimer);
    resizeTimer = window.setTimeout(() => {
      resizeTimer = undefined;
      reloadActiveVizIfChanged();
    }, 250);
  });
  ro.observe(root);
}

applyThemeAttribute(effectiveTheme());

void transport
  .initialize({ name: 'escurel-page', version: '0.1.0' })
  .then((init) => {
    applyHostTheme(readThemeFromContext(init?.hostContext));
  })
  .catch(() => undefined);
