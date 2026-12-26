import '../components/page-as-ui/page-as-ui';
import type { EscurelPageAsUi } from '../components/page-as-ui/page-as-ui';
import { buildPageModel } from '../shared/page';
import { hasVizBlocks } from '../shared/markdown';
import type { ExpandResponse, Skill } from '../shared/types';
import { McpAppTransport } from '../transport/mcp-app';
import type { WebviewToHost } from '../shared/protocol';
import { errorText } from '../transport/errors';

const root = document.getElementById('app') ?? document.body;
const transport = new McpAppTransport();
const el = document.createElement('escurel-page-as-ui') as EscurelPageAsUi;
el.hostCapabilities = ['open-wikilink', 'open-page', 'refresh'];
root.replaceChildren(el);

let openPageId: string | undefined;

function openPage(pageId: string): void {
  openPageId = pageId;
  el.error = undefined;
  void transport
    .expand(pageId, true, false, true)
    .then((expanded) => {
      if (openPageId === pageId) hydratePage(expanded);
    })
    .catch((err) => {
      if (openPageId === pageId) el.error = errorText(err);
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

function hydratePage(data: unknown): void {
  const expanded = data as (ExpandResponse & { skill?: Skill }) | null;
  if (!expanded?.page) return;
  el.error = undefined;
  openPageId = expanded.page.page_id;
  const skillId = expanded.page.skill ?? 'page';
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
        if (resolved) {
          renderExpanded(expanded, resolved);
        }
      });
    }
  }
  // When Claude called `expand` without `render_viz`, fetch rendered SVGs iframe-side (0 LLM tokens).
  if (
    typeof expanded.body === 'string' &&
    hasVizBlocks(expanded.body) &&
    !expanded.rendered_viz?.length
  ) {
    const targetId = expanded.page.page_id;
    void transport
      .expand(targetId, true, false, true)
      .then((withViz) => {
        if (openPageId === targetId && withViz.rendered_viz?.length) {
          const sk = skillCache.get(skillId) ?? fallbackSkill(skillId);
          renderExpanded(withViz, sk);
        }
      })
      .catch(() => undefined);
  }
}

transport.onToolResult((result) => {
  if (result.error) el.error = result.error.message;
  else hydratePage(result.data);
});
transport.onToolInput((params) => {
  const args = (params.arguments ?? params) as Record<string, unknown>;
  if (typeof args.page_id === 'string') openPage(args.page_id);
});

void transport.initialize({ name: 'escurel-page', version: '0.1.0' }).catch(() => undefined);
