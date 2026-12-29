import '../components/page-as-ui/page-as-ui';
import type { EscurelPageAsUi } from '../components/page-as-ui/page-as-ui';
import { buildPageModel } from '../shared/page';
import { bucketVizWidth, hasVizBlocks } from '../shared/markdown';
import type { ExpandResponse, Skill } from '../shared/types';
import { McpAppTransport } from '../transport/mcp-app';
import type { ExpandVizOptions } from '../transport/types';
import type { WebviewToHost } from '../shared/protocol';
import { errorText } from '../transport/errors';

type ThemeProvenance = 'host' | 'user' | 'os';

const root = document.getElementById('app') ?? document.body;
const transport = new McpAppTransport();
const el = document.createElement('escurel-page-as-ui') as EscurelPageAsUi;
el.hostCapabilities = ['open-wikilink', 'open-page', 'refresh'];
root.replaceChildren(el);

let openPageId: string | undefined;
let openBody = '';
let openSkillId = 'page';
let openGeneration = 0;
let lastVizTheme: 'light' | 'dark' | undefined;
let lastVizWidth: number | undefined;
let appliedVizKey: string | undefined;
let inFlightExpand: { key: string; gen: number } | undefined;
let resizeTimer: number | undefined;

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
let themeProvenance: ThemeProvenance = initialTheme.provenance;
let currentTheme: 'light' | 'dark' = initialTheme.theme;

function readThemeFromContext(ctx?: Record<string, unknown>): 'light' | 'dark' | undefined {
  const t = ctx?.theme;
  if (t === 'dark' || t === 'light') return t;
  return undefined;
}

function effectiveTheme(): 'light' | 'dark' {
  return currentTheme;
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

function vizKey(pageId: string, opts: ExpandVizOptions): string {
  return `${pageId}|${opts.vizTheme ?? ''}|${opts.vizWidth ?? ''}`;
}

function fetchPageViz(pageId: string, opts: ExpandVizOptions, force = false): void {
  const key = vizKey(pageId, opts);
  if (!force && inFlightExpand?.key === key) return;
  const gen = ++openGeneration;
  inFlightExpand = { key, gen };
  el.error = undefined;
  void transport
    .expand(pageId, true, false, opts)
    .then((expanded) => {
      if (gen !== openGeneration || openPageId !== pageId) return;
      inFlightExpand = undefined;
      openGeneration += 1;
      lastVizTheme = opts.vizTheme;
      lastVizWidth = opts.vizWidth;
      appliedVizKey = key;
      hydratePage(expanded, { skipVizRefetch: true });
    })
    .catch((err) => {
      if (gen !== openGeneration || openPageId !== pageId) return;
      inFlightExpand = undefined;
      openGeneration += 1;
      el.error = errorText(err);
    });
}

function reloadActiveVizIfChanged(): void {
  if (!openPageId) return;
  const pendingForPage = inFlightExpand?.key.startsWith(`${openPageId}|`) === true;
  if (!hasVizBlocks(openBody) && !pendingForPage) return;
  const opts = currentVizOptions();
  const key = vizKey(openPageId, opts);
  if (key === inFlightExpand?.key) return;
  if (
    !inFlightExpand &&
    appliedVizKey === key &&
    opts.vizTheme === lastVizTheme &&
    opts.vizWidth === lastVizWidth
  ) {
    return;
  }
  fetchPageViz(openPageId, opts, true);
}

function applyHostTheme(next: 'light' | 'dark' | undefined): void {
  if (!next) return;
  themeProvenance = 'host';
  currentTheme = next;
  applyThemeAttribute(next);
  reloadActiveVizIfChanged();
}

function openPage(pageId: string, options: { force?: boolean } = {}): void {
  if (pageId !== openPageId) {
    openBody = '';
    appliedVizKey = undefined;
    lastVizTheme = undefined;
    lastVizWidth = undefined;
    inFlightExpand = undefined;
  }
  openPageId = pageId;
  fetchPageViz(pageId, currentVizOptions(), options.force === true);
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
  else if (msg.type === 'refresh' && openPageId) openPage(openPageId, { force: true });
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

function renderWithSkillLookup(
  expanded: ExpandResponse & { skill?: Skill },
  modelGen: number,
): void {
  const targetId = expanded.page?.page_id;
  const skillId = expanded.page?.skill ?? 'page';
  const payloadSkill =
    expanded.skill && typeof expanded.skill.id === 'string' ? expanded.skill : undefined;
  if (payloadSkill) {
    skillCache.set(payloadSkill.id, payloadSkill);
    renderExpanded(expanded, payloadSkill);
    return;
  }
  const cached = skillCache.get(skillId);
  if (cached) {
    renderExpanded(expanded, cached);
    return;
  }
  // Render immediately while resolving real skill autonomy & description via list_skills.
  renderExpanded(expanded, fallbackSkill(skillId));
  void ensureSkillsLoaded().then(() => {
    const resolved = skillCache.get(skillId);
    if (resolved && modelGen === openGeneration && openPageId === targetId) {
      renderExpanded(expanded, resolved);
    }
  });
}

function hydratePage(data: unknown, opts: { skipVizRefetch?: boolean } = {}): void {
  const expanded = data as (ExpandResponse & { skill?: Skill }) | null;
  if (!expanded?.page) return;
  const targetId = expanded.page.page_id;
  const nextBody = typeof expanded.body === 'string' ? expanded.body : '';
  const hasViz = hasVizBlocks(nextBody);
  const hasRendered = Boolean(expanded.rendered_viz?.length);
  const skillId = expanded.page.skill ?? 'page';

  // When the host sent a compact payload (no `rendered_viz`), coalesce with any matching
  // in-flight or already-applied expand and prevent stale skill callbacks from overwriting.
  if (!opts.skipVizRefetch && hasViz && !hasRendered) {
    const vizOpts = currentVizOptions();
    const key = vizKey(targetId, vizOpts);
    if (openPageId === targetId && appliedVizKey === key) {
      return;
    }
    openPageId = targetId;
    openBody = nextBody;
    openSkillId = skillId;
    if (inFlightExpand?.key === key) {
      if (el.model?.pageId !== targetId) {
        renderWithSkillLookup(expanded, inFlightExpand.gen);
      }
      return;
    }
    el.error = undefined;
    const compactGen = openGeneration;
    renderWithSkillLookup(expanded, compactGen);
    fetchPageViz(targetId, vizOpts, true);
    return;
  }

  if (!opts.skipVizRefetch) {
    openGeneration += 1;
    inFlightExpand = undefined;
    if (targetId !== openPageId) {
      appliedVizKey = undefined;
      lastVizTheme = undefined;
      lastVizWidth = undefined;
    }
  }

  el.error = undefined;
  openPageId = targetId;
  openBody = nextBody;
  openSkillId = skillId;
  renderWithSkillLookup(expanded, openGeneration);
}

transport.onHostContextChange((ctx) => {
  applyHostTheme(readThemeFromContext(ctx));
});

transport.onToolResult((result) => {
  if (result.error) {
    openGeneration += 1;
    inFlightExpand = undefined;
    el.error = result.error.message;
  } else {
    hydratePage(result.data);
  }
});
transport.onToolInput((params) => {
  const args = (params.arguments ?? params) as Record<string, unknown>;
  if (typeof args.page_id === 'string') openPage(args.page_id);
});

colorSchemeMedia?.addEventListener?.('change', (ev) => {
  if (themeProvenance === 'os') {
    currentTheme = (ev?.matches ?? colorSchemeMedia.matches) ? 'dark' : 'light';
    applyThemeAttribute(currentTheme);
    reloadActiveVizIfChanged();
  }
});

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
