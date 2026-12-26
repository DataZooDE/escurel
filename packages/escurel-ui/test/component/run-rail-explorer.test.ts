import { expect, fixture, html } from '@open-wc/testing';
import '../../src/components/knowledge-explorer/knowledge-explorer';
import '../../src/components/page-as-ui/page-as-ui';
import type { EscurelKnowledgeExplorer } from '../../src/components/knowledge-explorer/knowledge-explorer';
import type { EscurelPageAsUi } from '../../src/components/page-as-ui/page-as-ui';
import type { EscurelRunRail } from '../../src/components/shared/run-rail';
import type { EscurelRunTarget } from '../../src/components/shared/run-target';
import type { EscurelTransport } from '../../src/transport/types';
import type { ListEventsRequest, Runtime, Skill } from '../../src/shared/types';
import type { PageModel } from '../../src/shared/protocol';
import {
  DATAZOO_DRAFTS,
  DATAZOO_INSTANCES,
  DATAZOO_NEIGHBOURS,
  DATAZOO_PAGES,
  DATAZOO_RESOLVE,
  DATAZOO_SEARCH_HITS,
  DATAZOO_SKILLS,
  DATAZOO_TOOLS,
  DATAZOO_WHOAMI,
} from '../fixtures/datazoo';

const MAC_AIR: Runtime = {
  runner_id: 'macbook-air',
  display_name: 'MacBook Air',
  page_id: 'markdown/instances/escurel-runtime/macbook-air.md',
  status: 'online',
  last_seen: '2026-12-26T05:00:00Z',
  age_s: 5,
  stale_after_s: 90,
  version: '0.15.0',
  live_runs: 0,
  max_concurrent: 4,
  default_harness: 'claude',
  default_thinking: 'high',
  allowed_models: ['*'],
  labels: ['runner:macbook-air', 'host:mac'],
  harnesses: [
    {
      name: 'claude',
      available: true,
      default_model: 'opus',
      thinking_levels: ['low', 'medium', 'high', 'max'],
    },
    {
      name: 'codex',
      available: true,
      default_model: 'gpt-5.4',
      thinking_levels: ['low', 'medium', 'high'],
    },
  ],
};

const SKILLS_WITH_ACTIONS: Skill[] = DATAZOO_SKILLS.map((s) =>
  s.id === 'vendor'
    ? {
        ...s,
        actions: [
          { name: 'audit-sla', kind: 'event', label: 'Audit SLA Breach', event: 'sop-plan' },
        ],
      }
    : s,
);

function makeExplorerTransport(opts: { withRuns?: boolean; withNeighbours?: boolean } = {}) {
  const listEventsCalls: ListEventsRequest[] = [];
  const captured: unknown[] = [];
  const withRuns = opts.withRuns ?? true;
  const withNeighbours = opts.withNeighbours ?? true;
  const transport: EscurelTransport = {
    async whoami() {
      return DATAZOO_WHOAMI;
    },
    async listTools() {
      return DATAZOO_TOOLS;
    },
    async listSkills() {
      return SKILLS_WITH_ACTIONS;
    },
    async listInstances(skillId) {
      return { instances: DATAZOO_INSTANCES[skillId] ?? [], next_cursor: null };
    },
    async expand(pageId) {
      return DATAZOO_PAGES[pageId] ?? DATAZOO_PAGES['instances/vendor/nordic-freight']!;
    },
    async search() {
      return { hits: DATAZOO_SEARCH_HITS, granularity: 'block' };
    },
    async resolve(wl) {
      const f = DATAZOO_RESOLVE[wl];
      return {
        parsed: f?.parsed ?? { skill: null, id: null, anchor: null, version: null, alias: null },
        page: f?.page_id ? DATAZOO_PAGES[f.page_id]?.page ?? null : null,
        exists: Boolean(f?.page_id),
      };
    },
    async neighbours(pageId) {
      if (!withNeighbours) return { page_id: pageId, inbound: [], outbound: [] };
      const n = DATAZOO_NEIGHBOURS[pageId] ?? { inbound: [], outbound: [] };
      return { page_id: pageId, ...n };
    },
    async updatePage() {
      return { ok: true, issues: [], new_version: 'v2' };
    },
    async deletePage() {
      return { ok: true };
    },
    async listDrafts() {
      return DATAZOO_DRAFTS;
    },
    async getDraft(id) {
      return DATAZOO_DRAFTS.find((d) => d.draft_id === id) ?? DATAZOO_DRAFTS[0]!;
    },
    async promoteDraft() {
      return { ok: true };
    },
    async discardDraft() {
      return { ok: true };
    },
    async listRuntimes() {
      return { runtimes: [MAC_AIR] };
    },
    async listEvents(req) {
      listEventsCalls.push(req);
      if (!withRuns) return { events: [], has_more: false };
      return {
        events: [
          {
            event_id: 'ev-run-1',
            at: new Date(Date.now() - 4 * 60_000).toISOString(),
            source: 'runner',
            mime: 'application/json',
            label_skill: 'escurel:run',
            instance_page_id: req.instance_page_id ?? 'instances/vendor/nordic-freight',
            status: 'processed',
            title: 'run-finished',
            body: JSON.stringify({ status: 'processed', harness: 'claude' }),
            provenance: { runner: { skill: 'vendor', harness: 'claude' } },
            kind: 'system',
            root_event_id: 'root-1',
            run_id: 'run-recent-1',
          },
          {
            event_id: 'ev-run-2',
            at: new Date(Date.now() - 48 * 3600_000).toISOString(),
            source: 'runner',
            mime: 'application/json',
            label_skill: 'escurel:run',
            instance_page_id: req.instance_page_id ?? 'instances/vendor/nordic-freight',
            status: 'processed',
            title: 'run-finished',
            body: JSON.stringify({ status: 'planned', harness: 'codex' }),
            provenance: { runner: { skill: 'vendor', harness: 'codex' } },
            kind: 'system',
            root_event_id: 'root-2',
            run_id: 'run-recent-2',
          },
        ],
        has_more: false,
      };
    },
    async captureEvent(req) {
      captured.push(req);
      return { event_id: 'evt-rail-1', status: 'inbox', label_skill: req.label_skill };
    },
  };
  return { transport, listEventsCalls, captured };
}

const settle = async (el: { updateComplete: Promise<boolean> }, ms = 40) => {
  await new Promise((r) => setTimeout(r, ms));
  await el.updateComplete;
};

describe('<escurel-page-as-ui> hasSideRail gating', () => {
  const sampleModel: PageModel = {
    pageId: 'instances/vendor/nordic-freight',
    title: 'Nordic Freight AG',
    skill: {
      id: 'vendor',
      description: 'Supplier SLA',
      autonomy: 'review',
      layer: 'overlay',
      readOnly: false,
      backend: 'git',
    },
    fields: [],
    body: 'Body text',
    editable: false,
    actions: [{ skill: 'sop-plan', label: 'Audit SLA Breach' }],
    thread: { rootEventId: 'root-1', runId: 'run-1', runStatus: 'processed' },
  };

  it('keeps page-meta, thread-strip, Runs link, and follow-up split buttons intact by default (VS Code standalone)', async () => {
    const el = await fixture<EscurelPageAsUi>(
      html`<escurel-page-as-ui .model=${sampleModel}></escurel-page-as-ui>`,
    );
    await el.updateComplete;
    const root = el.shadowRoot!;
    expect(root.querySelector('details.page-meta')).to.exist;
    expect(root.querySelector('.thread-strip')).to.exist;
    expect(root.querySelector('.show-runs')).to.exist;
    expect(root.querySelector('escurel-split-button')).to.exist;
  });

  it('hides duplicate page-meta, thread-strip, top Runs link, and split buttons when hasSideRail is true', async () => {
    const el = await fixture<EscurelPageAsUi>(
      html`<escurel-page-as-ui .model=${sampleModel} .hasSideRail=${true}></escurel-page-as-ui>`,
    );
    await el.updateComplete;
    const root = el.shadowRoot!;
    expect(root.querySelector('details.page-meta')).to.not.exist;
    expect(root.querySelector('.thread-strip')).to.not.exist;
    expect(root.querySelector('.show-runs')).to.not.exist;
    expect(root.querySelector('escurel-split-button')).to.not.exist;
  });
});

describe('Explore Wave 3 document-first toolbar and unified right rail', () => {
  beforeEach(() => {
    try {
      localStorage.removeItem('escurel:explorer-rail-open');
    } catch {
      // ignore
    }
  });

  it('removes Run with Harness…, escurel-trigger-dialog, escurel-details, and .context-card boxes; docks rail open >= 1040px on page view', async () => {
    const { transport, listEventsCalls, captured } = makeExplorerTransport({ withRuns: true });
    const el = await fixture<EscurelKnowledgeExplorer>(html`
      <escurel-knowledge-explorer
        style="width: 1200px; height: 740px;"
        .transport=${transport}
        .hostCapabilities=${['show-runs', 'open-run', 'open-thread']}
        initialPageId="instances/vendor/nordic-freight"
      ></escurel-knowledge-explorer>
    `);
    await settle(el, 60);

    const root = el.shadowRoot!;
    expect(root.querySelector('button[data-action="run-with-harness"]')).to.not.exist;
    expect(root.querySelector('escurel-trigger-dialog')).to.not.exist;
    expect(root.querySelector('escurel-details')).to.not.exist;
    expect(root.querySelector('.context-card')).to.not.exist;

    // Slim toolbar has Read | Edit (Save hidden in Read), overflow menu with Delete & Copy page ID, rail toggle
    expect(root.querySelector('button[data-mode="read"]')).to.exist;
    expect(root.querySelector('button[data-mode="edit"]')).to.exist;
    expect(root.querySelector('button[data-action="save-raw"]')).to.not.exist;
    expect(root.querySelector('details.doc-overflow button[data-action="delete-page"]')).to.exist;
    expect(root.querySelector('details.doc-overflow button[data-action="copy-page-id"]')).to.exist;

    // Docked open at >= 1040px on page view
    expect(root.querySelector('.shell')?.classList.contains('context-open')).to.equal(true);

    // Verified exact RECENT RUNS query
    const runQuery = listEventsCalls.find(
      (q) => q.instance_page_id === 'instances/vendor/nordic-freight' && q.label_skill === 'escurel:run',
    );
    expect(runQuery).to.deep.equal({
      instance_page_id: 'instances/vendor/nordic-freight',
      label_skill: 'escurel:run',
      include_system: true,
      newest_first: true,
      limit: 20,
    });

    // Rail exposes Follow-ups optgroup, RECENT RUNS, LINKS, ABOUT, and runs in-place
    const rail = root.querySelector<EscurelRunRail>('escurel-run-rail')!;
    expect(rail).to.exist;
    const railRoot = rail.shadowRoot!;
    expect(railRoot.querySelector('optgroup[label="Follow-ups"]')?.textContent).to.include('Audit SLA Breach');
    expect(railRoot.textContent).to.include('RECENT RUNS');
    expect(railRoot.textContent).to.include('claude');
    expect(railRoot.textContent).to.include('LINKS');
    expect(railRoot.textContent).to.include('Q1 2027 EMEA Demand Plan');
    expect(railRoot.textContent).to.include('ABOUT');

    // Run target shows 1-click Auto -> MacBook Air summary and submits cleanly
    const target = railRoot.querySelector<EscurelRunTarget>('escurel-run-target')!;
    expect(target.shadowRoot?.textContent).to.include('Auto → MacBook Air');
    railRoot.querySelector<HTMLButtonElement>('button[data-action="rail-run"]')!.click();
    await settle(el, 40);
    expect(captured).to.have.length(1);
    const req = captured[0] as { label_skill: string; instance_page_id: string; provenance: Record<string, unknown> };
    expect(req.label_skill).to.equal('vendor');
    expect(req.instance_page_id).to.equal('instances/vendor/nordic-freight');
    expect(req.provenance).to.deep.equal({ manual: { mode: 'run' } });
  });

  it('omits RECENT RUNS and LINKS sections completely when empty (no empty link cards)', async () => {
    const { transport } = makeExplorerTransport({ withRuns: false, withNeighbours: false });
    const el = await fixture<EscurelKnowledgeExplorer>(html`
      <escurel-knowledge-explorer
        style="width: 1200px; height: 740px;"
        .transport=${transport}
        initialPageId="instances/vendor/nordic-freight"
      ></escurel-knowledge-explorer>
    `);
    await settle(el, 60);

    const railRoot = el.shadowRoot!.querySelector('escurel-run-rail')!.shadowRoot!;
    expect(railRoot.textContent).to.not.include('RECENT RUNS');
    expect(railRoot.textContent).to.not.include('LINKS');
    expect(railRoot.textContent).to.not.include('No inbound backlinks');
    expect(railRoot.textContent).to.not.include('No outbound links');
  });

  it('starts closed below 1040px, opens as overlay, and closes on Escape', async () => {
    const { transport } = makeExplorerTransport();
    const el = await fixture<EscurelKnowledgeExplorer>(html`
      <escurel-knowledge-explorer
        style="width: 820px; height: 640px;"
        .transport=${transport}
        initialPageId="instances/vendor/nordic-freight"
      ></escurel-knowledge-explorer>
    `);
    await settle(el, 60);

    const root = el.shadowRoot!;
    expect(root.querySelector('.shell')?.classList.contains('context-open')).to.equal(false);

    root.querySelector<HTMLButtonElement>('button[data-action="toggle-context"]')!.click();
    await el.updateComplete;
    expect(root.querySelector('.shell')?.classList.contains('context-open')).to.equal(true);

    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    await el.updateComplete;
    expect(root.querySelector('.shell')?.classList.contains('context-open')).to.equal(false);
  });

  it('prefills and opens right rail when EscurelSkillPage emits start-skill', async () => {
    const { transport } = makeExplorerTransport();
    const el = await fixture<EscurelKnowledgeExplorer>(html`
      <escurel-knowledge-explorer
        style="width: 820px; height: 640px;"
        .transport=${transport}
        initialSkillId="vendor"
      ></escurel-knowledge-explorer>
    `);
    await settle(el, 60);

    const root = el.shadowRoot!;
    const skillPage = root.querySelector('escurel-skill-page')!;
    expect(skillPage).to.exist;
    skillPage.dispatchEvent(
      new CustomEvent('escurel-message', {
        detail: { type: 'start-skill', skill: 'sop-plan', mode: 'plan' },
        bubbles: true,
        composed: true,
      }),
    );
    await settle(el, 30);

    expect(root.querySelector('.shell')?.classList.contains('context-open')).to.equal(true);
    const rail = root.querySelector<EscurelRunRail>('escurel-run-rail')!;
    const skillSel = rail.shadowRoot!.querySelector<HTMLSelectElement>('select[data-field="skill"]')!;
    expect(skillSel.value).to.equal('sop-plan');
    const planBtn = rail.shadowRoot!.querySelector<HTMLButtonElement>('button[data-mode="plan"]')!;
    expect(planBtn.getAttribute('aria-pressed')).to.equal('true');
  });
});
