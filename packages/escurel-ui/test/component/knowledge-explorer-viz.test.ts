import { expect, fixture, html } from '@open-wc/testing';
import '../../src/components/knowledge-explorer/knowledge-explorer';
import type { EscurelKnowledgeExplorer } from '../../src/components/knowledge-explorer/knowledge-explorer';
import type { EscurelTransport, ExpandVizOptions } from '../../src/transport/types';
import type { ExpandResponse, Skill } from '../../src/shared/types';

const safeSvg =
  'data:image/svg+xml;base64,' +
  btoa('<svg xmlns="http://www.w3.org/2000/svg"><text>OK</text></svg>');
const darkSvg =
  'data:image/svg+xml;base64,' +
  btoa('<svg xmlns="http://www.w3.org/2000/svg"><rect fill="#0f172a"/></svg>');

const dashboardSkill: Skill = {
  id: 'dashboard',
  description: 'Dashboard skill',
  required_frontmatter: [],
  optional_frontmatter: [],
  is_event_typed: false,
  visibility: 'public',
  owner_field: null,
  backend: { kind: 'markdown' },
  capabilities: { writable: true, granularity: 'page', search: 'hybrid', supports_crdt: false },
  layer: 'overlay',
  autonomy: 'auto',
};

const vizBody = [
  '```{sql}',
  '#| label: fig-kpi',
  '#| fig-cap: "Castings lead time"',
  "SELECT 'Castings'::XAXIS, 14::BARCHART;",
  '```',
].join('\n');

function makePage(sha: string, src: string): ExpandResponse {
  return {
    page: {
      page_id: 'markdown/instances/dashboard/q3.md',
      slug: 'q3',
      skill: 'dashboard',
      page_kind: 'instance',
    },
    frontmatter: { title: 'Q3 Reliability' },
    body: vizBody,
    blocks: [],
    wikilinks_out: [],
    content_sha256: sha,
    rendered_viz: [
      {
        index: 0,
        label: 'fig-kpi',
        caption: 'Castings lead time',
        kind: 'chart',
        src,
        alt: 'Bar chart of Castings lead time',
      },
    ],
  };
}

function mockTransport(expandImpl: (pageId: string, full?: boolean, raw?: boolean, renderViz?: boolean | ExpandVizOptions) => Promise<ExpandResponse>): EscurelTransport {
  return {
    whoami: async () => ({ subject: 'tester', is_admin: true }),
    listTools: async () => ['list_skills', 'list_instances', 'expand', 'neighbours'],
    listSkills: async () => [dashboardSkill],
    listInstances: async () => ({
      instances: [
        {
          page_id: 'markdown/instances/dashboard/q3.md',
          skill: 'dashboard',
          frontmatter: { title: 'Q3 Reliability' },
          at: null,
        },
      ],
      next_cursor: null,
    }),
    expand: expandImpl,
    search: async () => ({ hits: [], granularity: 'block' }),
    resolve: async () => ({ parsed: { skill: null, id: null, anchor: null, version: null, alias: null }, page: null, exists: false }),
    neighbours: async (pageId) => ({ page_id: pageId, inbound: [], outbound: [] }),
    updatePage: async () => ({ ok: true, issues: [] }),
    deletePage: async () => ({ ok: true }),
    listDrafts: async () => [],
    getDraft: async () => {
      throw new Error('unused');
    },
    promoteDraft: async () => ({ ok: true }),
    discardDraft: async () => ({ ok: true }),
  };
}

describe('knowledge-explorer visualization theme, width, live refresh, and race handling', function () {
  this.timeout(10_000);

  afterEach(() => {
    document.documentElement.removeAttribute('data-theme');
  });

  it('refreshLive() preserves renderViz: true along with theme and width', async () => {
    const calls: Array<boolean | ExpandVizOptions | undefined> = [];
    let sha = 'sha-v1';
    const transport = mockTransport(async (_id, _full, _raw, renderViz) => {
      calls.push(renderViz);
      return makePage(sha, safeSvg);
    });

    const el = await fixture<EscurelKnowledgeExplorer>(
      html`<escurel-knowledge-explorer .transport=${transport} .initialPageId=${'markdown/instances/dashboard/q3.md'}></escurel-knowledge-explorer>`,
    );
    await new Promise((r) => setTimeout(r, 80));
    await el.updateComplete;
    expect(calls.length).to.be.greaterThan(0);

    sha = 'sha-v2';
    await el.refreshLive();
    const last = calls.at(-1);
    const preservesRenderViz = last === true || (typeof last === 'object' && last?.renderViz === true);
    expect(preservesRenderViz).to.equal(true);
    if (typeof last === 'object' && last) {
      expect(last.vizTheme).to.be.oneOf(['light', 'dark']);
      expect(last.vizWidth).to.be.a('number');
    }
  });

  it('compactMobile sends 360 width bucket and dark theme sends viz_theme: "dark"', async () => {
    const calls: Array<boolean | ExpandVizOptions | undefined> = [];
    document.documentElement.setAttribute('data-theme', 'dark');

    const transport = mockTransport(async (_id, _full, _raw, renderViz) => {
      calls.push(renderViz);
      return makePage('sha-1', darkSvg);
    });

    const wrap = await fixture<HTMLDivElement>(html`
      <div style="width: 390px; height: 800px;">
        <escurel-knowledge-explorer
          .transport=${transport}
          .compactMobile=${true}
          .initialPageId=${'markdown/instances/dashboard/q3.md'}
        ></escurel-knowledge-explorer>
      </div>
    `);
    const el = wrap.querySelector<EscurelKnowledgeExplorer>('escurel-knowledge-explorer')!;
    await new Promise((r) => setTimeout(r, 80));
    await el.updateComplete;

    const opts = calls.find((c): c is ExpandVizOptions => typeof c === 'object' && c !== null);
    expect(opts).to.exist;
    expect(opts!.renderViz).to.equal(true);
    expect(opts!.vizTheme).to.equal('dark');
    expect(opts!.vizWidth).to.equal(360);
  });

  it('discards stale viz responses (latest-request-wins) on rapid theme changes and disconnects ResizeObserver on unmount', async () => {
    let disconnected = 0;
    const OrigRO = window.ResizeObserver;
    window.ResizeObserver = class MockRO {
      observe() {}
      unobserve() {}
      disconnect() {
        disconnected += 1;
      }
    } as unknown as typeof ResizeObserver;

    const resolvers: Array<(res: ExpandResponse) => void> = [];
    let callCount = 0;
    const transport = mockTransport(async (_id, _full, _raw, renderViz) => {
      callCount += 1;
      if (callCount === 1) return makePage('sha-1', safeSvg);
      const isDark = typeof renderViz === 'object' && renderViz?.vizTheme === 'dark';
      return new Promise<ExpandResponse>((resolve) => {
        resolvers.push(() => resolve(makePage('sha-1', isDark ? darkSvg : safeSvg)));
      });
    });

    try {
      document.documentElement.setAttribute('data-theme', 'light');
      const el = await fixture<EscurelKnowledgeExplorer>(
        html`<escurel-knowledge-explorer .transport=${transport} .initialPageId=${'markdown/instances/dashboard/q3.md'}></escurel-knowledge-explorer>`,
      );
      await new Promise((r) => setTimeout(r, 60));

      // Trigger first debounced reload (dark)
      document.documentElement.setAttribute('data-theme', 'dark');
      await new Promise((r) => setTimeout(r, 320));
      // Trigger second debounced reload (light) before dark finishes
      document.documentElement.setAttribute('data-theme', 'light');
      await new Promise((r) => setTimeout(r, 320));

      expect(resolvers.length).to.be.at.least(2);
      // Resolve LATEST (light) first, then STALE (dark) second
      resolvers[1]!({} as ExpandResponse);
      await new Promise((r) => setTimeout(r, 40));
      resolvers[0]!({} as ExpandResponse);
      await new Promise((r) => setTimeout(r, 40));
      await el.updateComplete;

      const pageEl = el.shadowRoot!.querySelector('escurel-page-as-ui') as { model?: { renderedViz?: Array<{ src?: string }> } };
      expect(pageEl?.model?.renderedViz?.[0]?.src).to.equal(safeSvg);

      el.remove();
      expect(disconnected).to.be.greaterThan(0);
    } finally {
      window.ResizeObserver = OrigRO;
    }
  });
});
