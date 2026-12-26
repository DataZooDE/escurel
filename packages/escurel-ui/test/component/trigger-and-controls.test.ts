import { expect, fixture, html } from '@open-wc/testing';
import type { EscurelTransport } from '../../src/transport/types';
import {
  DATAZOO_DRAFTS,
  DATAZOO_INSTANCES,
  DATAZOO_LINEAGE_RESPONSE,
  DATAZOO_NEIGHBOURS,
  DATAZOO_PAGES,
  DATAZOO_RESOLVE,
  DATAZOO_RUNTIMES,
  DATAZOO_SEARCH_HITS,
  DATAZOO_SKILLS,
  DATAZOO_TEAM_TOOLS,
  DATAZOO_WHOAMI,
} from '../fixtures/datazoo';
import '../../src/components/shared/trigger-dialog';
import '../../src/components/knowledge-explorer/knowledge-explorer';
import '../../src/components/runs-panel/runs-panel';
import type { EscurelTriggerDialog } from '../../src/components/shared/trigger-dialog';
import type { EscurelKnowledgeExplorer } from '../../src/components/knowledge-explorer/knowledge-explorer';
import type { EscurelRunsPanel } from '../../src/components/runs-panel/runs-panel';

function createControlTransport(opts: { online?: boolean; runStatus?: string } = {}): EscurelTransport & {
  calls: Array<{ method: string; args: unknown[] }>;
} {
  const online = opts.online ?? true;
  const runStatus = opts.runStatus ?? 'running';
  const calls: Array<{ method: string; args: unknown[] }> = [];
  return {
    calls,
    async whoami() {
      return DATAZOO_WHOAMI;
    },
    async listTools() {
      return DATAZOO_TEAM_TOOLS;
    },
    async listSkills() {
      return DATAZOO_SKILLS;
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
      return { parsed: f?.parsed ?? { skill: null, id: null, anchor: null, version: null, alias: null }, page: null, exists: Boolean(f?.page_id) };
    },
    async neighbours(pageId) {
      const n = DATAZOO_NEIGHBOURS[pageId] ?? { inbound: [], outbound: [] };
      return { page_id: pageId, ...n };
    },
    async updatePage() {
      return { ok: true, issues: [] };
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
      calls.push({ method: 'listRuntimes', args: [] });
      return {
        runtimes: online
          ? DATAZOO_RUNTIMES
          : DATAZOO_RUNTIMES.map((r) => ({ ...r, status: 'stopped' })),
      };
    },
    async listEvents(req) {
      calls.push({ method: 'listEvents', args: [req] });
      if (req.label_skill === 'escurel:run-control-result') {
        return { events: [], has_more: false };
      }
      return {
        events: [
          {
            event_id: 'evt:run-live-1',
            at: '2026-12-21T08:00:00Z',
            source: 'runner',
            mime: 'application/json',
            label_skill: 'escurel:run',
            instance_page_id: 'instances/vendor/nordic-freight',
            status: runStatus,
            title: 'run-started',
            body: '{}',
            provenance: { runner: { harness: 'claude-code' } },
            kind: 'system',
            root_event_id: 'evt:root-live-1',
            run_id: 'run-live-1',
          },
        ],
        has_more: false,
      };
    },
    async listLineage() {
      return {
        ...DATAZOO_LINEAGE_RESPONSE,
        root_event_id: 'evt:root-live-1',
        nodes: [
          {
            id: 'evt:root-live-1',
            type: 'event',
            parent: null,
            state: 'processed',
            title: 'SLA check',
            at: '2026-12-21T08:00:00Z',
          },
          {
            id: 'run-live-1',
            type: 'run',
            parent: 'evt:root-live-1',
            state: runStatus,
            title: 'run-live-1',
            skill: 'vendor',
            at: '2026-12-21T08:00:01Z',
          },
        ],
      };
    },
    async getRunToolCalls() {
      return { run_id: 'run-live-1', calls: [], next_after: null };
    },
    async captureEvent(req) {
      calls.push({ method: 'captureEvent', args: [req] });
      return { event_id: 'evt-ctrl-1', status: 'inbox', label_skill: req.label_skill };
    },
    async sendRunControl(req) {
      calls.push({ method: 'sendRunControl', args: [req] });
      if (req.action === 'inject') {
        return {
          kind: 'result',
          result: { action: 'inject', outcome: 'injected', runId: req.runId, requestEventId: 'evt-ctrl-1' },
        };
      }
      if (req.action === 'cancel') {
        return {
          kind: 'result',
          result: { action: 'cancel', outcome: 'cancelled', runId: req.runId, requestEventId: 'evt-ctrl-1' },
        };
      }
      if (req.action === 'retry') {
        return {
          kind: 'result',
          result: { action: 'retry', outcome: 'requeued', runId: req.runId, newRunId: 'run-live-2', requestEventId: 'evt-ctrl-1' },
        };
      }
      if (req.action === 'pause') {
        return {
          kind: 'result',
          result: { action: 'pause', outcome: 'paused', runId: null, requestEventId: 'evt-ctrl-1' },
        };
      }
      return {
        kind: 'result',
        result: { action: req.action, outcome: 'resumed', runId: null, requestEventId: 'evt-ctrl-1' },
      };
    },
  };
}

describe('<escurel-trigger-dialog> and <escurel-knowledge-explorer> run trigger', () => {
  it('populates harnesses from list_runtimes, submits Run/Plan trigger, and shows jump-to-run link', async () => {
    const transport = createControlTransport({ online: true });
    const dlg = await fixture<EscurelTriggerDialog>(html`
      <escurel-trigger-dialog
        .open=${true}
        .transport=${transport}
        skill="vendor"
        pageId="instances/vendor/nordic-freight"
      ></escurel-trigger-dialog>
    `);
    await new Promise((r) => setTimeout(r, 20));
    await dlg.updateComplete;

    const runTarget = dlg.shadowRoot!.querySelector('escurel-run-target') as HTMLElement & {
      expanded: boolean;
      updateComplete: Promise<boolean>;
    };
    expect(runTarget).to.exist;
    runTarget.expanded = true;
    await runTarget.updateComplete;
    const targetText = runTarget.shadowRoot?.textContent ?? '';
    expect(targetText).to.include('claude-code');
    expect(targetText).to.include('codex');

    const planBtn = dlg.shadowRoot?.querySelector<HTMLButtonElement>('button[data-mode="plan"]');
    planBtn?.click();
    await dlg.updateComplete;

    const submitBtn = dlg.shadowRoot?.querySelector<HTMLButtonElement>('button[data-action="submit"]');
    submitBtn?.click();
    await new Promise((r) => setTimeout(r, 30));
    await dlg.updateComplete;

    const cap = transport.calls.find((c) => c.method === 'captureEvent');
    expect(cap).to.exist;
    const req = cap!.args[0] as Record<string, unknown>;
    expect(req.label_skill).to.equal('vendor');
    expect(req.instance_page_id).to.equal('instances/vendor/nordic-freight');
    expect((req.provenance as { manual: { mode: string } }).manual.mode).to.equal('plan');

    let openedRun: unknown;
    dlg.addEventListener('escurel-open-run', (e) => {
      openedRun = (e as CustomEvent).detail;
    });
    const jump = dlg.shadowRoot?.querySelector<HTMLButtonElement>('button[data-action="jump-run"]');
    expect(jump).to.exist;
    jump!.click();
    expect(openedRun).to.exist;
  });

  it('offers Start Local Runner button when no runner is online', async () => {
    const transport = createControlTransport({ online: false });
    const dlg = await fixture<EscurelTriggerDialog>(html`
      <escurel-trigger-dialog
        .open=${true}
        .transport=${transport}
        skill="vendor"
      ></escurel-trigger-dialog>
    `);
    await new Promise((r) => setTimeout(r, 20));
    await dlg.updateComplete;

    let started = false;
    dlg.addEventListener('escurel-start-runner', () => {
      started = true;
    });
    const startBtn = dlg.shadowRoot
      ?.querySelector('escurel-run-target')
      ?.shadowRoot?.querySelector<HTMLButtonElement>('button[data-action="start-runner"]');
    expect(startBtn).to.exist;
    startBtn!.click();
    expect(started).to.equal(true);
  });

  it('pre-selects the active page skill inside <escurel-knowledge-explorer> right run rail (no modal dialog)', async () => {
    const transport = createControlTransport({ online: true });
    const el = await fixture<EscurelKnowledgeExplorer>(
      html`<escurel-knowledge-explorer
        style="width: 1200px; height: 700px;"
        .transport=${transport}
        initialPageId="instances/vendor/nordic-freight"
      ></escurel-knowledge-explorer>`,
    );
    await new Promise((r) => setTimeout(r, 40));
    await el.updateComplete;

    expect(el.shadowRoot?.querySelector('button[data-action="run-with-harness"]')).to.not.exist;
    expect(el.shadowRoot?.querySelector('escurel-trigger-dialog')).to.not.exist;
    const rail = el.shadowRoot?.querySelector('escurel-run-rail');
    expect(rail).to.exist;
    const select = rail?.shadowRoot?.querySelector<HTMLSelectElement>('select[data-field="skill"]');
    expect(select?.value).to.equal('vendor');
  });

  it('refreshes live runtimes on reopen even when parent passes a stale runtimes array', async () => {
    let online = false;
    const base = createControlTransport({ online: false });
    const transport: EscurelTransport = {
      ...base,
      async listRuntimes() {
        return {
          runtimes: online
            ? DATAZOO_RUNTIMES
            : DATAZOO_RUNTIMES.map((r) => ({ ...r, status: 'stopped' })),
        };
      },
    };
    const dlg = await fixture<EscurelTriggerDialog>(html`
      <escurel-trigger-dialog
        .open=${true}
        .transport=${transport}
        .runtimes=${[]}
        .skills=${DATAZOO_SKILLS}
        skill="custom-unlisted"
      ></escurel-trigger-dialog>
    `);
    await new Promise((r) => setTimeout(r, 20));
    await dlg.updateComplete;
    const targetText = () =>
      dlg.shadowRoot?.querySelector('escurel-run-target')?.shadowRoot?.textContent ?? '';
    expect(targetText()).to.include('No runner online');
    expect(dlg.shadowRoot?.querySelector<HTMLSelectElement>('select[name="skill"]')?.value).to.equal('custom-unlisted');

    dlg.open = false;
    await dlg.updateComplete;
    online = true;
    dlg.open = true;
    await new Promise((r) => setTimeout(r, 20));
    await dlg.updateComplete;
    expect(targetText()).to.include('Auto → anofox-runner-eu1');
    expect(targetText()).to.include('claude-code');
  });
});

describe('<escurel-runs-panel> runner status bar and live run controls', () => {
  it('renders runner status bar, pauses runner, and wires steer + cancel outcomes', async () => {
    const transport = createControlTransport({ online: true, runStatus: 'running' });
    const el = await fixture<EscurelRunsPanel>(
      html`<escurel-runs-panel .transport=${transport} initialRunId="run-live-1"></escurel-runs-panel>`,
    );
    await new Promise((r) => setTimeout(r, 50));
    await el.updateComplete;

    const barText = el.shadowRoot?.querySelector('.runner-bar')?.textContent ?? '';
    expect(barText).to.include('anofox-runner-eu1');
    expect(barText).to.include('claude-code');

    const pauseBtn = el.shadowRoot?.querySelector<HTMLButtonElement>('button[data-action="pause-runner"]');
    expect(pauseBtn).to.exist;
    pauseBtn!.click();
    await new Promise((r) => setTimeout(r, 30));
    await el.updateComplete;

    expect(transport.calls.some((c) => c.method === 'sendRunControl' && (c.args[0] as { action: string }).action === 'pause')).to.equal(true);
    expect(el.shadowRoot?.textContent).to.include('Agents paused');

    const detail = el.shadowRoot?.querySelector('escurel-run-detail');
    expect(detail).to.exist;
    detail!.dispatchEvent(
      new CustomEvent('escurel-message', {
        detail: { type: 'steer', text: 'Focus on Gothenburg port' },
        bubbles: true,
        composed: true,
      }),
    );
    await new Promise((r) => setTimeout(r, 30));
    await el.updateComplete;

    const steerCall = transport.calls.find(
      (c) => c.method === 'sendRunControl' && (c.args[0] as { action: string }).action === 'inject',
    );
    expect(steerCall?.args[0]).to.deep.equal({
      action: 'inject',
      runId: 'run-live-1',
      text: 'Focus on Gothenburg port',
    });

    detail!.dispatchEvent(
      new CustomEvent('escurel-message', {
        detail: { type: 'run-control', action: 'cancel', runId: 'run-live-1' },
        bubbles: true,
        composed: true,
      }),
    );
    await new Promise((r) => setTimeout(r, 30));
    await el.updateComplete;

    expect(el.shadowRoot?.textContent).to.include('Run cancelled');
  });

  it('wires retry and requeue on dead_letter run', async () => {
    const transport = createControlTransport({ online: true, runStatus: 'dead_letter' });
    const el = await fixture<EscurelRunsPanel>(
      html`<escurel-runs-panel .transport=${transport} initialRunId="run-live-1"></escurel-runs-panel>`,
    );
    await new Promise((r) => setTimeout(r, 50));
    await el.updateComplete;

    const detail = el.shadowRoot?.querySelector('escurel-run-detail');
    detail!.dispatchEvent(
      new CustomEvent('escurel-message', {
        detail: { type: 'run-control', action: 'requeue', runId: 'run-live-1' },
        bubbles: true,
        composed: true,
      }),
    );
    await new Promise((r) => setTimeout(r, 30));
    await el.updateComplete;

    const reqCall = transport.calls.find(
      (c) => c.method === 'sendRunControl' && (c.args[0] as { action: string }).action === 'requeue',
    );
    expect(reqCall?.args[0]).to.deep.equal({
      action: 'requeue',
      eventId: 'evt:root-live-1',
    });
  });

  it('wires Approve plan on a planned run via captureEvent with approved_plan_run_id and never uses escurel:run as skill', async () => {
    const transport = createControlTransport({ online: true, runStatus: 'planned' });
    const el = await fixture<EscurelRunsPanel>(
      html`<escurel-runs-panel .transport=${transport} initialRunId="run-live-1"></escurel-runs-panel>`,
    );
    await new Promise((r) => setTimeout(r, 50));
    await el.updateComplete;

    const detail = el.shadowRoot?.querySelector('escurel-run-detail');
    expect(detail).to.exist;
    detail!.dispatchEvent(
      new CustomEvent('escurel-message', {
        detail: { type: 'run-control', action: 'approve', runId: 'run-live-1' },
        bubbles: true,
        composed: true,
      }),
    );
    await new Promise((r) => setTimeout(r, 30));
    await el.updateComplete;

    const cap = transport.calls.find((c) => c.method === 'captureEvent');
    expect(cap).to.exist;
    const req = cap!.args[0] as Record<string, unknown>;
    expect(req.label_skill).to.equal('vendor');
    expect(req.instance_page_id).to.equal('instances/vendor/nordic-freight');
    expect(req.provenance).to.deep.equal({
      manual: {
        mode: 'run',
        harness: 'claude-code',
        approved_plan_run_id: 'run-live-1',
      },
    });
    expect(el.shadowRoot?.textContent).to.include('Plan approved');

    // Verify escurel:run is never used as skill when lineage node lacks skill.
    const noSkillTransport = createControlTransport({ online: true, runStatus: 'planned' });
    const origLineage = noSkillTransport.listLineage!;
    noSkillTransport.listLineage = async (r) => {
      const res = await origLineage(r);
      return {
        ...res,
        nodes: res.nodes.map((n) => (n.type === 'run' ? { ...n, skill: undefined } : n)),
      };
    };
    const el2 = await fixture<EscurelRunsPanel>(
      html`<escurel-runs-panel .transport=${noSkillTransport} initialRunId="run-live-1"></escurel-runs-panel>`,
    );
    await new Promise((r) => setTimeout(r, 50));
    await el2.updateComplete;
    el2.shadowRoot?.querySelector('escurel-run-detail')?.dispatchEvent(
      new CustomEvent('escurel-message', {
        detail: { type: 'run-control', action: 'approve', runId: 'run-live-1' },
        bubbles: true,
        composed: true,
      }),
    );
    await new Promise((r) => setTimeout(r, 30));
    await el2.updateComplete;
    expect(noSkillTransport.calls.some((c) => c.method === 'captureEvent')).to.equal(false);
    expect(el2.shadowRoot?.textContent).to.include('skill name is unavailable');
  });

  it('clears stale Thread Graph and renders newly selected run lineage when switching run IDs', async () => {
    const base = createControlTransport({ online: true, runStatus: 'processed' });
    const transport: EscurelTransport = {
      ...base,
      async listEvents(req) {
        if (req.run_id === 'run-B') {
          return {
            events: [
              {
                event_id: 'evt:root-B',
                at: '2026-12-22T09:00:00Z',
                source: 'workbench',
                mime: 'text/plain',
                label_skill: 'claim',
                instance_page_id: null,
                status: 'inbox',
                title: 'FNOL-B plan request',
                body: '{}',
                provenance: { manual: { mode: 'plan', harness: 'echo' } },
                kind: 'user',
                root_event_id: 'evt:root-B',
                run_id: 'run-B',
              },
              {
                event_id: 'evt:fin-B',
                at: '2026-12-22T09:00:02Z',
                source: 'runner',
                mime: 'application/json',
                label_skill: 'escurel:run',
                instance_page_id: null,
                status: 'inbox',
                title: 'run-planned',
                body: '{}',
                provenance: { runner: { skill: 'claim', harness: 'echo' } },
                kind: 'system',
                root_event_id: 'evt:root-B',
                run_id: 'run-B',
              },
            ],
            has_more: false,
          };
        }
        return {
          events: [
            {
              event_id: 'evt:fin-A',
              at: '2026-12-22T08:00:05Z',
              source: 'runner',
              mime: 'application/json',
              label_skill: 'escurel:run',
              instance_page_id: null,
              status: 'processed',
              title: 'run-finished',
              body: '{}',
              provenance: { runner: { skill: 'triage-policy', harness: 'echo' } },
              kind: 'system',
              root_event_id: 'evt:root-A',
              run_id: 'run-A',
            },
            {
              event_id: 'evt:fin-B',
              at: '2026-12-22T09:00:02Z',
              source: 'runner',
              mime: 'application/json',
              label_skill: 'escurel:run',
              instance_page_id: null,
              status: 'inbox',
              title: 'run-planned',
              body: '{}',
              provenance: { runner: { skill: 'claim', harness: 'echo' } },
              kind: 'system',
              root_event_id: 'evt:root-B',
              run_id: 'run-B',
            },
          ],
          has_more: false,
        };
      },
      async listLineage(req) {
        if (req.root_event_id === 'evt:root-B') {
          return {
            root_event_id: 'evt:root-B',
            nodes: [
              { id: 'evt:root-B', type: 'event', parent: null, state: 'inbox', title: 'Lineage-B Root', at: '2026-12-22T09:00:00Z' },
              { id: 'run-B', type: 'run', parent: 'evt:root-B', state: 'planned', title: 'run-B', skill: 'claim', at: '2026-12-22T09:00:01Z' },
            ],
          };
        }
        return {
          root_event_id: 'evt:root-A',
          nodes: [
            { id: 'evt:root-A', type: 'event', parent: null, state: 'processed', title: 'Lineage-A Root', at: '2026-12-22T08:00:00Z' },
            { id: 'run-A', type: 'run', parent: 'evt:root-A', state: 'done', title: 'run-A', skill: 'triage-policy', at: '2026-12-22T08:00:01Z' },
          ],
        };
      },
    };

    const el = await fixture<EscurelRunsPanel>(
      html`<escurel-runs-panel .transport=${transport}></escurel-runs-panel>`,
    );
    await new Promise((r) => setTimeout(r, 60));
    await el.updateComplete;

    // Verify Recent pills never show literal run-finished / (processed) / (inbox).
    const pills = Array.from(el.shadowRoot?.querySelectorAll('.run-list button') ?? []);
    expect(pills.length).to.equal(2);
    const pillTexts = pills.map((p) => p.textContent?.trim() ?? '').join(' | ');
    expect(pillTexts).to.not.include('run-finished');
    expect(pillTexts).to.not.include('(processed)');
    expect(pillTexts).to.not.include('(inbox)');

    // Open Thread Graph for run-A.
    el.shadowRoot?.querySelector<HTMLButtonElement>('button[data-subtab="thread"]')?.click();
    await new Promise((r) => setTimeout(r, 30));
    await el.updateComplete;
    let canvas = el.shadowRoot?.querySelector('escurel-thread-canvas') as (HTMLElement & { view?: { rootEventId: string } }) | null;
    expect(canvas?.view?.rootEventId).to.equal('evt:root-A');

    // Switch input to run-B and press Enter (without clicking the sidebar row).
    const input = el.shadowRoot?.querySelector<HTMLInputElement>('input.run-input')!;
    input.value = 'run-B';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await el.updateComplete;

    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    await new Promise((r) => setTimeout(r, 60));
    await el.updateComplete;

    canvas = el.shadowRoot?.querySelector('escurel-thread-canvas') as (HTMLElement & { view?: { rootEventId: string } }) | null;
    expect(canvas?.view?.rootEventId).to.equal('evt:root-B');
  });
});
