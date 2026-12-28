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

  it('refreshLive() applies updated rendered_viz even when content_sha256 is unchanged, while protecting dirty edits', async () => {
    let currentSrc = safeSvg;
    let currentAlt = 'Initial chart';
    const transport = mockTransport(async () => {
      const page = makePage('sha-same', currentSrc);
      page.rendered_viz![0]!.alt = currentAlt;
      return page;
    });

    const el = await fixture<EscurelKnowledgeExplorer>(
      html`<escurel-knowledge-explorer .transport=${transport} .initialPageId=${'markdown/instances/dashboard/q3.md'}></escurel-knowledge-explorer>`,
    );
    await new Promise((r) => setTimeout(r, 80));
    await el.updateComplete;

    const getRendered = () => {
      const pageEl = el.shadowRoot!.querySelector('escurel-page-as-ui') as {
        model?: { renderedViz?: Array<{ src?: string; alt?: string }> };
      };
      return pageEl?.model?.renderedViz?.[0];
    };
    expect(getRendered()?.src).to.equal(safeSvg);
    expect(getRendered()?.alt).to.equal('Initial chart');

    // External data changes while Markdown content_sha256 stays identical.
    currentSrc = darkSvg;
    currentAlt = 'Updated chart data';
    await el.refreshLive();
    await el.updateComplete;
    expect(getRendered()?.src).to.equal(darkSvg);
    expect(getRendered()?.alt).to.equal('Updated chart data');

    // Enter Edit mode and dirty the editor; refreshLive must NOT overwrite unsaved edits.
    const editBtn = el.shadowRoot!.querySelector<HTMLButtonElement>('button.toggle-raw');
    expect(editBtn).to.exist;
    editBtn!.click();
    await el.updateComplete;

    const editorHost = el.shadowRoot!.querySelector('textarea.raw-editor, escurel-markdown-editor');
    expect(editorHost).to.exist;
    (el as unknown as { rawContent: string }).rawContent = '# Unsaved edit';
    const callsBefore = { count: 0 };
    const origExpand = transport.expand;
    transport.expand = async (...args) => {
      callsBefore.count += 1;
      return origExpand(...args);
    };

    currentSrc = safeSvg;
    await el.refreshLive();
    await el.updateComplete;
    expect(callsBefore.count).to.equal(0);
    expect((el as unknown as { rawContent: string }).rawContent).to.equal('# Unsaved edit');
  });

  it('refreshLive() awaiting bootstrap() never bumps vizRequestGeneration or drops an active save result/hash', async () => {
    let releaseBootstrap!: () => void;
    let bootstrapGate: Promise<void> | undefined;
    let releaseSaveExpand!: (page: ExpandResponse) => void;
    let saveExpandStarted = false;
    let expandCallsDuringSave = 0;

    const transport = mockTransport(async (_id, _full, _raw, _renderViz) => {
      if (saveExpandStarted) {
        expandCallsDuringSave += 1;
        if (expandCallsDuringSave === 1) {
          return new Promise<ExpandResponse>((resolve) => {
            releaseSaveExpand = resolve;
          });
        }
        return makePage('sha-stale-refresh', safeSvg);
      }
      return makePage('sha-v1', safeSvg);
    });
    const origListSkills = transport.listSkills;
    transport.listSkills = async () => {
      if (bootstrapGate) await bootstrapGate;
      return origListSkills();
    };
    transport.updatePage = async () => ({ ok: true, new_version: 'v2', issues: [] });

    const el = await fixture<EscurelKnowledgeExplorer>(
      html`<escurel-knowledge-explorer .transport=${transport} .initialPageId=${'markdown/instances/dashboard/q3.md'}></escurel-knowledge-explorer>`,
    );
    await new Promise((r) => setTimeout(r, 80));
    await el.updateComplete;

    // Enter Edit mode (without blocking save button).
    el.shadowRoot!.querySelector<HTMLButtonElement>('button.toggle-raw')!.click();
    await el.updateComplete;

    // Start refreshLive() and pause it inside bootstrap().
    bootstrapGate = new Promise<void>((resolve) => {
      releaseBootstrap = resolve;
    });
    const livePromise = el.refreshLive();
    await new Promise((r) => setTimeout(r, 20));

    // Trigger Save while refreshLive() is suspended in bootstrap().
    saveExpandStarted = true;
    const saveBtn = el.shadowRoot!.querySelector<HTMLButtonElement>('button[data-action="save-raw"]')!;
    expect(saveBtn).to.exist;
    saveBtn.click();
    await new Promise((r) => setTimeout(r, 40));

    // Now let refreshLive()'s bootstrap finish while save's expand is still in flight.
    releaseBootstrap();
    await livePromise;

    // Complete save's expand.
    expect(releaseSaveExpand).to.be.a('function');
    releaseSaveExpand(makePage('sha-saved-v2', darkSvg));
    await new Promise((r) => setTimeout(r, 60));
    await el.updateComplete;

    const internal = el as unknown as { activePage?: ExpandResponse };
    expect(internal.activePage?.content_sha256).to.equal('sha-saved-v2');
    expect(internal.activePage?.rendered_viz?.[0]?.src).to.equal(darkSvg);
    el.shadowRoot!.querySelector<HTMLButtonElement>('button[data-mode="read"]')!.click();
    await el.updateComplete;
    const pageEl = el.shadowRoot!.querySelector('escurel-page-as-ui') as {
      model?: { renderedViz?: Array<{ src?: string }> };
    };
    expect(pageEl?.model?.renderedViz?.[0]?.src).to.equal(darkSvg);
    expect(expandCallsDuringSave).to.equal(1);
  });
});
