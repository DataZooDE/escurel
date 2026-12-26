import { expect, fixture, html } from '@open-wc/testing';
import '../../src/components/runs-panel/runs-panel';
import type { EscurelRunsPanel } from '../../src/components/runs-panel/runs-panel';
import { EscurelRpcError, type EscurelTransport } from '../../src/transport';
import type { Event as EscurelEvent, RunToolCall } from '../../src/shared/types';
import { finishedRun, runEvent, toolCall } from '../fixtures/run-events';

const RUN_A = '01AAAAAAAAAAAA';
const RUN_B = '01BBBBBBBBBBBB';
const settle = async (el: EscurelRunsPanel) => {
  await new Promise((r) => setTimeout(r, 40));
  await el.updateComplete;
};

function makeTransport(opts: { events?: EscurelEvent[]; calls?: RunToolCall[]; pageSize?: number } = {}) {
  const state = {
    events: opts.events ?? finishedRun(RUN_A),
    calls: opts.calls ?? [
      toolCall(8, { output: { disposition: 'committed', page_id: 'markdown/instances/learning/normal-line-speed.md', version: 'v2' } }),
      toolCall(9),
      toolCall(10),
    ],
    toolRequests: [] as Array<{ after?: number }>,
  };
  const pageSize = opts.pageSize ?? 100;
  const transport = {
    listRuntimes: async () => ({ runtimes: [] }),
    listSkills: async () => [],
    listEvents: async (req: { run_id?: string }) => ({
      events: req.run_id ? state.events.filter((e) => e.run_id === req.run_id) : state.events,
      has_more: false,
    }),
    listLineage: async (req: { root_event_id: string }) => ({
      root_event_id: req.root_event_id,
      nodes: [
        { id: req.root_event_id, type: 'event', parent: null, state: 'processed', title: 'Line stopped' },
        { id: RUN_A, type: 'run', parent: req.root_event_id, state: state.events.some((e) => e.title === 'run-finished') ? 'processed' : 'running', skill: 'intervention' },
      ],
    }),
    getRunToolCalls: async (req: { run_id: string; after?: number }) => {
      state.toolRequests.push(req);
      const rest = state.calls.filter((c) => c.seq > (req.after ?? 0));
      const page = rest.slice(0, pageSize);
      return { run_id: req.run_id, calls: page, next_after: rest.length > pageSize ? page.at(-1)!.seq : null };
    },
    fetchRunTranscript: async () => {
      throw new EscurelRpcError('nothing stored', 'transcript_absent');
    },
  } as unknown as EscurelTransport;
  return { transport, state };
}

async function mount(opts: Parameters<typeof makeTransport>[0] = {}) {
  const t = makeTransport(opts);
  const el = await fixture<EscurelRunsPanel>(
    html`<escurel-runs-panel .transport=${t.transport}></escurel-runs-panel>`,
  );
  await settle(el);
  const detail = () => el.shadowRoot!.querySelector('escurel-run-detail')!;
  return { el, ...t, detail, detailRoot: () => detail().shadowRoot! };
}

describe('<escurel-runs-panel> run projection and live updates', () => {
  it('shows attempts, the committed page and a stated skill version (UI-06, UI-08, UI-09)', async () => {
    const { detailRoot } = await mount();
    const text = detailRoot().textContent!.replace(/\s+/g, ' ');
    expect(text).to.include('287 ms');
    expect(text).to.include('Open current page');
    expect(text).to.not.include('Unconfirmed tool outcome');
    expect(text).to.include('Skill version was not recorded for this run.');
    expect(Array.from(detailRoot().querySelectorAll('.call-seq')).map((s) => s.textContent)).to.deep.equal(['1', '2', '3']);
  });

  it('keeps the run, its element and the unsent steer text on a live refresh (UI-10)', async () => {
    const { el, state, detail, detailRoot } = await mount({
      events: [
        runEvent(RUN_A, 'run-started', {}, { provenance: { runner: { skill: 'intervention', harness: 'claude' } } }),
      ],
    });
    const before = detail();
    const box = detailRoot().querySelector<HTMLTextAreaElement>('#steer-text')!;
    box.value = 'Check the feeder first';
    box.dispatchEvent(new Event('input'));

    state.events = [runEvent(RUN_B, 'run-started', {}), ...state.events];
    await el.refreshLive();
    await settle(el);

    expect(detail() === before).to.equal(true);
    expect((before as unknown as { view: { runId: string } }).view.runId).to.equal(RUN_A);
    expect(detailRoot().querySelector<HTMLTextAreaElement>('#steer-text')!.value).to.equal('Check the feeder first');
    expect(el.shadowRoot!.querySelectorAll('.run-list button')).to.have.length(2);
  });

  it('shows a missing transcript as neutral status text (UI-11)', async () => {
    const { el, detailRoot } = await mount();
    detailRoot().querySelector<HTMLButtonElement>('#tab-transcript')!.click();
    await settle(el);
    const root = detailRoot().querySelector('escurel-run-transcript')!.shadowRoot!;
    expect(Boolean(root.querySelector('[role="alert"]'))).to.equal(false);
    expect(root.querySelector('[role="status"]')!.textContent).to.include('No transcript');
  });
});

describe('<escurel-runs-panel> controls (UI-12)', () => {
  it('loads more calls from the cursor, appends them, and can be used again', async () => {
    const { el, state, detailRoot } = await mount({ pageSize: 1 });
    const more = () => detailRoot().querySelector<HTMLButtonElement>('.load-more');
    more()!.click();
    await settle(el);
    expect(state.toolRequests.at(-1)!.after).to.equal(8);
    expect(detailRoot().querySelectorAll('.tool-call')).to.have.length(2);
    expect(more()!.disabled).to.equal(false);
    more()!.click();
    await settle(el);
    expect(detailRoot().querySelectorAll('.tool-call')).to.have.length(3);
    expect(Boolean(more())).to.equal(false);
  });

  it('asks the host to open the skill, the output and the produced page', async () => {
    const { el, detailRoot } = await mount();
    const seen: string[] = [];
    for (const name of ['escurel-view-skill', 'escurel-open-page'])
      el.addEventListener(name, (e) => {
        e.preventDefault();
        seen.push(`${name}:${Object.values((e as CustomEvent<object>).detail).join()}`);
      });
    detailRoot().querySelector<HTMLButtonElement>('.view-skill')!.click();
    detailRoot().querySelector<HTMLButtonElement>('.output-link')!.click();
    detailRoot().querySelector<HTMLButtonElement>('.open-produced')!.click();
    const page = 'markdown/instances/learning/normal-line-speed.md';
    expect(seen).to.deep.equal([
      'escurel-view-skill:intervention',
      `escurel-open-page:${page}`,
      `escurel-open-page:${page}`,
    ]);
  });

  it('says so when no host handles the click', async () => {
    const { el, detailRoot } = await mount();
    detailRoot().querySelector<HTMLButtonElement>('.open-produced')!.click();
    await settle(el);
    expect(el.shadowRoot!.querySelector('.control-banner')!.textContent).to.include('normal-line-speed.md');
  });

  it('collapses, expands and opens nodes in the thread graph', async () => {
    const { el } = await mount();
    el.shadowRoot!.querySelector<HTMLButtonElement>('[data-subtab="thread"]')!.click();
    await settle(el);
    const canvas = el.shadowRoot!.querySelector('escurel-thread-canvas')!;
    const cards = () => canvas.shadowRoot!.querySelectorAll<HTMLElement>('[role="treeitem"]');
    expect(cards()).to.have.length(2);
    canvas.shadowRoot!.querySelector<HTMLButtonElement>('.collapse-toggle')!.click();
    await settle(el);
    expect(cards()).to.have.length(1);
    canvas.shadowRoot!.querySelector<HTMLButtonElement>('[data-action="expand-all"]')!.click();
    await settle(el);
    expect(cards()).to.have.length(2);
    cards()[1]!.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
    await settle(el);
    expect(Boolean(el.shadowRoot!.querySelector('escurel-run-detail'))).to.equal(true);
  });

  it('renders plan summary and plan note as rich Markdown with clickable wikilinks', async () => {
    const { el, detailRoot } = await mount();
    const detail = el.shadowRoot!.querySelector('escurel-run-detail') as HTMLElement & { view: any };
    detail.view = {
      ...detail.view,
      status: 'planned',
      plan: [{ step: 'Check supplier record', status: 'pending' }],
      planNote: '**Risk:** safety stock increases by €12.4k',
      summary: '### Recommendation\n\n1. **Castings (SUP-04)** — update `lead_time` on [[supplier::SUP-04]]',
    };
    await settle(el);
    const root = detailRoot();
    const summaryCard = root.querySelector('.summary-card')!;
    expect(summaryCard, 'summary should render in .summary-card').to.exist;
    expect(summaryCard.querySelector('h3')?.textContent).to.equal('Recommendation');
    expect(summaryCard.querySelector('strong')?.textContent).to.equal('Castings (SUP-04)');
    expect(summaryCard.querySelector('code')?.textContent).to.equal('lead_time');
    expect(summaryCard.querySelector('ol li')).to.exist;
    expect(summaryCard.textContent).to.not.include('###');
    expect(summaryCard.textContent).to.not.include('**');

    const planNote = root.querySelector('.plan-note')!;
    expect(planNote, 'planNote should render under Plan').to.exist;
    expect(planNote.querySelector('strong')?.textContent).to.equal('Risk:');

    let clickedLink = '';
    el.addEventListener('escurel-wikilink', (e) => {
      e.preventDefault();
      clickedLink = (e as CustomEvent<string>).detail;
    });
    summaryCard.querySelector<HTMLButtonElement>('button.wikilink')!.click();
    expect(clickedLink).to.equal('[[supplier::SUP-04]]');
  });

  it('approves a plan using the original event title, body and target page, then marks the plan approved', async () => {
    const captured: Array<Record<string, unknown>> = [];
    const PLAN_RUN = '01PLANRUN00001';
    const EXEC_RUN = '01EXECRUN00002';
    const ROOT_EV = '01ROOTEV000001';
    const APPR_EV = '01APPREV000002';
    const DOC_PATH = 'markdown/instances/document/doc-f89c7fcf1540.md';
    let approved = false;

    const transport = {
      listRuntimes: async () => ({ runtimes: [] }),
      listSkills: async () => [],
      listEvents: async (req: { run_id?: string; event_id?: string }) => {
        if (req.event_id === ROOT_EV) {
          return {
            events: [
              {
                event_id: ROOT_EV,
                label_skill: 'document',
                title: 'Prüfbericht Ofen-Neuzustellung & Übermaß',
                body: 'Original inspection report details for SUP-04.',
                instance_page_id: DOC_PATH,
                status: 'inbox',
                kind: 'user',
                provenance: { manual: { mode: 'plan' } },
              },
            ],
            has_more: false,
          };
        }
        return {
          events: [
            runEvent(PLAN_RUN, 'run-started', {}, {
              root_event_id: ROOT_EV,
              provenance: { runner: { skill: 'document', harness: 'claude', event_id: ROOT_EV, manual: { mode: 'plan' } } },
            }),
            runEvent(PLAN_RUN, 'run-finished', { status: 'planned', summary: 'Update SUP-04 link' }, {
              root_event_id: ROOT_EV,
              provenance: { runner: { skill: 'document', harness: 'claude', event_id: ROOT_EV } },
            }),
          ],
          has_more: false,
        };
      },
      listLineage: async (req: { root_event_id: string; cursor?: string }) => {
        if (!req.cursor && approved) {
          return {
            root_event_id: req.root_event_id,
            nodes: [
              { id: ROOT_EV, type: 'event', parent: null, state: 'processed', title: 'Prüfbericht Ofen-Neuzustellung & Übermaß', instance_page_id: DOC_PATH },
              { id: PLAN_RUN, type: 'run', parent: ROOT_EV, state: 'planned', skill: 'document', manual_mode: 'plan' },
            ],
            next_cursor: 'page2',
          };
        }
        if (req.cursor === 'page2' && approved) {
          return {
            root_event_id: req.root_event_id,
            nodes: [
              { id: APPR_EV, type: 'event', parent: PLAN_RUN, state: 'processed', title: 'Approve: Prüfbericht Ofen-Neuzustellung & Übermaß', approved_plan_run_id: PLAN_RUN, instance_page_id: DOC_PATH },
              { id: EXEC_RUN, type: 'run', parent: APPR_EV, state: 'processed', skill: 'document', approved_plan_run_id: PLAN_RUN, produced_instance: DOC_PATH },
            ],
          };
        }
        return {
          root_event_id: req.root_event_id,
          nodes: [
            { id: ROOT_EV, type: 'event', parent: null, state: 'inbox', title: 'Prüfbericht Ofen-Neuzustellung & Übermaß', instance_page_id: DOC_PATH },
            { id: PLAN_RUN, type: 'run', parent: ROOT_EV, state: 'planned', skill: 'document', manual_mode: 'plan' },
          ],
        };
      },
      captureEvent: async (req: Record<string, unknown>) => {
        captured.push(req);
        approved = true;
        return { event_id: APPR_EV, root_event_id: ROOT_EV };
      },
      getRunToolCalls: async () => ({ run_id: PLAN_RUN, calls: [], next_after: null }),
      fetchRunTranscript: async () => {
        throw new EscurelRpcError('nothing stored', 'transcript_absent');
      },
    } as unknown as EscurelTransport;

    const el = await fixture<EscurelRunsPanel>(
      html`<escurel-runs-panel .transport=${transport} .initialRunId=${PLAN_RUN}></escurel-runs-panel>`,
    );
    await settle(el);

    const detailRoot = () => el.shadowRoot!.querySelector('escurel-run-detail')!.shadowRoot!;
    const approveBtn = Array.from(detailRoot().querySelectorAll<HTMLButtonElement>('button.run-control')).find((b) =>
      b.textContent?.includes('Approve plan'),
    );
    expect(approveBtn, 'Approve plan button should be visible before approval').to.exist;
    approveBtn!.click();
    await settle(el);

    expect(captured).to.have.length(1);
    expect(captured[0]!.title).to.equal('Approve: Prüfbericht Ofen-Neuzustellung & Übermaß');
    expect(captured[0]!.body).to.equal('Original inspection report details for SUP-04.');
    expect(captured[0]!.instance_page_id).to.equal(DOC_PATH);

    // After approval + paginated lineage reload, Approve button is gone and banner links to executing run.
    const bannersText = Array.from(el.shadowRoot!.querySelectorAll('.control-banner.ok'))
      .map((b) => b.textContent)
      .join(' ');
    expect(bannersText).to.include('This plan was approved');
    expect(
      Array.from(detailRoot().querySelectorAll<HTMLButtonElement>('button.run-control')).some((b) =>
        b.textContent?.includes('Approve plan'),
      ),
    ).to.equal(false);
    // Verify Outputs boilerplate is suppressed for planned runs with no outputs.
    expect(detailRoot().textContent).to.not.include('outcome unknown');

    // Thread Graph shows approved plan, approval event, executing run, and synthesized applied document node.
    el.shadowRoot!.querySelector<HTMLButtonElement>('[data-subtab="thread"]')!.click();
    await settle(el);
    const canvas = el.shadowRoot!.querySelector('escurel-thread-canvas')!;
    const cards = Array.from(canvas.shadowRoot!.querySelectorAll<HTMLElement>('[role="treeitem"]'));
    expect(cards.length).to.equal(5);

    const planCard = cards.find((c) => c.dataset.nodeId === PLAN_RUN)!;
    expect(planCard.querySelector('.chip')?.textContent?.trim()).to.equal('approved');
    expect(planCard.querySelector('.chip')?.classList.contains('state-ok')).to.equal(true);
    expect(planCard.classList.contains('needs-you')).to.equal(false);

    const rootCard = cards.find((c) => c.dataset.nodeId === ROOT_EV)!;
    expect(rootCard.querySelector('.chip')?.textContent?.trim()).to.equal('done');
    expect(rootCard.querySelector('.chip')?.classList.contains('state-ok')).to.equal(true);

    const pageCard = cards.find((c) => c.dataset.nodeId?.startsWith(`page:${EXEC_RUN}:`))!;
    expect(pageCard, 'synthesized applied document node should exist').to.exist;
    expect(pageCard.querySelector('.chip')?.textContent?.trim()).to.equal('applied');
    expect(pageCard.querySelector('.chip')?.classList.contains('state-ok')).to.equal(true);

    // Selecting the page node shows the action bar with Open Document.
    pageCard.click();
    await settle(el);
    const actionBar = el.shadowRoot!.querySelector('.thread-action-bar')!;
    expect(actionBar).to.exist;
    const opened: string[] = [];
    el.addEventListener('escurel-open-page', (e) => {
      e.preventDefault();
      opened.push((e as CustomEvent<{ pageId: string }>).detail.pageId);
    });
    const openDocBtn = Array.from(actionBar.querySelectorAll<HTMLButtonElement>('button')).find((b) =>
      b.textContent?.includes('Open Document'),
    );
    expect(openDocBtn).to.exist;
    openDocBtn!.click();
    expect(opened).to.deep.equal([DOC_PATH]);

    // Double-clicking also opens the document directly.
    pageCard.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
    await settle(el);
    expect(opened).to.deep.equal([DOC_PATH, DOC_PATH]);
  });

  it('opens a promoted draft page directly instead of review', async () => {
    const DOC_PATH = 'markdown/instances/supplier/sup-04.md';
    const transport = {
      listRuntimes: async () => ({ runtimes: [] }),
      listSkills: async () => [],
      listEvents: async () => ({ events: finishedRun(RUN_A), has_more: false }),
      listLineage: async (req: { root_event_id: string }) => ({
        root_event_id: req.root_event_id,
        nodes: [
          { id: req.root_event_id, type: 'event', parent: null, state: 'processed', title: 'Update SUP-04' },
          { id: RUN_A, type: 'run', parent: req.root_event_id, state: 'processed', skill: 'supplier', produced_instance: DOC_PATH },
          { id: 'draft-1', type: 'draft', parent: RUN_A, state: 'promoted', target_page_id: DOC_PATH },
        ],
      }),
      getRunToolCalls: async () => ({ run_id: RUN_A, calls: [], next_after: null }),
      fetchRunTranscript: async () => {
        throw new EscurelRpcError('nothing stored', 'transcript_absent');
      },
    } as unknown as EscurelTransport;

    const el = await fixture<EscurelRunsPanel>(
      html`<escurel-runs-panel .transport=${transport} .initialRunId=${RUN_A}></escurel-runs-panel>`,
    );
    await settle(el);
    el.shadowRoot!.querySelector<HTMLButtonElement>('[data-subtab="thread"]')!.click();
    await settle(el);

    const canvas = el.shadowRoot!.querySelector('escurel-thread-canvas')!;
    const cards = Array.from(canvas.shadowRoot!.querySelectorAll<HTMLElement>('[role="treeitem"]'));
    // Should NOT synthesize a duplicate page node because draft-1 already targets DOC_PATH.
    expect(cards.length).to.equal(3);

    const openedPages: string[] = [];
    const reviewedDrafts: string[] = [];
    el.addEventListener('escurel-open-page', (e) => {
      e.preventDefault();
      openedPages.push((e as CustomEvent<{ pageId: string }>).detail.pageId);
    });
    el.addEventListener('escurel-review-draft', (e) => {
      e.preventDefault();
      reviewedDrafts.push((e as CustomEvent<{ draftId: string }>).detail.draftId);
    });
    cards.find((c) => c.dataset.nodeId === 'draft-1')!.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
    await settle(el);
    expect(openedPages).to.deep.equal([DOC_PATH]);
    expect(reviewedDrafts).to.deep.equal([]);
  });
});

describe('<escurel-runs-panel> push-first mode', () => {
  it('suppresses 2.5s livePollTimer when pushActive is true, refreshes on notifyPushEvent, and resumes fallback polling on disconnect', async () => {
    const origSetInterval = window.setInterval;
    const origClearInterval = window.clearInterval;
    const activeIntervals = new Map<number, number>();
    let nextId = 9000;
    window.setInterval = ((_fn: TimerHandler, ms?: number) => {
      const id = ++nextId;
      activeIntervals.set(id, Number(ms ?? 0));
      return id;
    }) as typeof window.setInterval;
    window.clearInterval = ((id?: number) => {
      if (typeof id === 'number') activeIntervals.delete(id);
    }) as typeof window.clearInterval;

    try {
      const { transport, state } = makeTransport({
        events: [
          runEvent(RUN_A, 'run-started', {}, { provenance: { runner: { skill: 'intervention', harness: 'claude' } } }),
        ],
      });
      const el = await fixture<EscurelRunsPanel>(
        html`<escurel-runs-panel .transport=${transport} .pushActive=${true}></escurel-runs-panel>`,
      );
      await settle(el);

      expect(activeIntervals.size, 'no 2.5s livePollTimer while pushActive is true').to.equal(0);

      // Push event arrives with finished run -> immediate refresh without waiting on a timer.
      state.events = finishedRun(RUN_A);
      el.notifyPushEvent({ kind: 'event', label_skill: 'escurel:run' });
      await settle(el);

      const detailRoot = el.shadowRoot!.querySelector('escurel-run-detail')!.shadowRoot!;
      expect(detailRoot.textContent).to.include('Open current page');

      // Reset to a running run and drop pushActive -> fallback 2500ms interval must start.
      state.events = [
        runEvent(RUN_A, 'run-started', {}, { provenance: { runner: { skill: 'intervention', harness: 'claude' } } }),
      ];
      el.notifyPushEvent({ kind: 'event', label_skill: 'escurel:run' });
      await settle(el);
      expect(activeIntervals.size).to.equal(0);

      el.pushActive = false;
      await settle(el);
      expect(Array.from(activeIntervals.values())).to.include(2500);

      // Reconnecting push clears the fallback polling timer.
      el.pushActive = true;
      await settle(el);
      expect(activeIntervals.size).to.equal(0);
    } finally {
      window.setInterval = origSetInterval;
      window.clearInterval = origClearInterval;
    }
  });

  it('drains a push event that arrives while discoverRuns() is in flight with zero runs', async () => {
    let releaseFirst!: () => void;
    const firstGate = new Promise<void>((resolve) => {
      releaseFirst = resolve;
    });
    let listCalls = 0;
    const state = { events: [] as EscurelEvent[] };
    const base = makeTransport({ events: [] });
    base.transport.listEvents = async (req: { run_id?: string }) => {
      listCalls += 1;
      if (listCalls === 1) {
        await firstGate;
        return { events: [], has_more: false };
      }
      return {
        events: req.run_id ? state.events.filter((e) => e.run_id === req.run_id) : state.events,
        has_more: false,
      };
    };

    const el = await fixture<EscurelRunsPanel>(
      html`<escurel-runs-panel .transport=${base.transport} .pushActive=${true}></escurel-runs-panel>`,
    );
    // Wait a tick so discoverRuns() enters listEvents and holds loading = true.
    await new Promise((r) => setTimeout(r, 20));

    // A new run arrives via push while the initial empty discoverRuns() is still in flight.
    state.events = finishedRun(RUN_A);
    el.notifyPushEvent({ kind: 'event', label_skill: 'escurel:run', run_id: RUN_A });

    // Release the initial empty response; discoverRuns() must drain pendingPushRefresh and load RUN_A.
    releaseFirst();
    await settle(el);
    await settle(el);

    expect(el.shadowRoot!.querySelectorAll('.run-list button')).to.have.length(1);
    expect(el.shadowRoot!.querySelector('escurel-run-detail')).to.exist;
  });
});

describe('<escurel-runs-panel> Log & Transcript access on ALL runs (including successful)', () => {
  function encodeJsonl(records: Array<Record<string, unknown>>): {
    raw: string;
    bytes_base64: string;
    size: number;
  } {
    const raw = records.map((r) => JSON.stringify(r)).join('\n') + '\n';
    const bytes = new TextEncoder().encode(raw);
    const bytes_base64 = btoa(String.fromCharCode(...bytes));
    return { raw, bytes_base64, size: bytes.byteLength };
  }

  it('exposes Log & Transcript for successful processed runs (with & without metadata), filters, search, Pretty|Raw, and Open local runner.log', async () => {
    const blob = encodeJsonl([
      {
        ts: '2026-12-26T05:00:00.000000Z',
        attempt: 1,
        kind: 'message',
        summary: 'Auditing **SUP-04** delivery cadence.',
      },
      {
        ts: '2026-12-26T05:00:00.900000Z',
        attempt: 1,
        kind: 'tool_call',
        name: 'expand',
        args_digest: 'sha256:beef01',
        summary: '{"page_id":"markdown/instances/supplier/sup-04.md"}',
      },
      {
        ts: '2026-12-26T05:00:01.300000Z',
        attempt: 1,
        kind: 'tool_result',
        name: 'expand',
        summary: '{"status":"ok","rows":3}',
      },
      {
        ts: '2026-12-26T05:00:02.000000Z',
        attempt: 1,
        kind: 'stderr',
        summary: 'non-fatal stderr notice',
      },
    ]);

    const fetchedRunIds: string[] = [];
    const { transport } = makeTransport({
      events: finishedRun(RUN_A, 'processed', {
        transcript: { records: 4, bytes: blob.size, sha256: 'sha256:deadbeef' },
      }),
    });
    transport.fetchRunTranscript = async (runId: string) => {
      fetchedRunIds.push(runId);
      return {
        blob: {
          run_id: runId,
          content_type: 'application/x-ndjson',
          size: blob.size,
          bytes_base64: blob.bytes_base64,
        },
      };
    };

    const el = await fixture<EscurelRunsPanel>(
      html`<escurel-runs-panel .transport=${transport}></escurel-runs-panel>`,
    );
    await settle(el);

    expect(fetchedRunIds).to.include(RUN_A);

    // Prominent Log & Transcript tab is always available on successful runs with record count
    const logTab = el.shadowRoot!.querySelector<HTMLButtonElement>('[data-subtab="log"]')!;
    expect(logTab, 'top-level Log & Transcript tab must exist on successful runs').to.exist;
    expect(logTab.textContent).to.include('Log & Transcript');

    // Quick access bar in Detail view shows transcript metadata and Open local runner.log on successful run
    const logStrip = el.shadowRoot!.querySelector('.run-log-strip')!;
    expect(logStrip, 'quick Log & Transcript strip must appear on successful runs').to.exist;
    expect(logStrip.textContent).to.include('4 records');

    const runnerLogEvents: Array<{ runId: string; bubbles: boolean; composed: boolean }> = [];
    el.addEventListener('escurel-open-runner-log', (e) => {
      e.preventDefault();
      const ce = e as CustomEvent<{ runId: string }>;
      runnerLogEvents.push({ runId: ce.detail.runId, bubbles: ce.bubbles, composed: ce.composed });
    });

    const openLogBtn = logStrip.querySelector<HTMLButtonElement>('[data-action="open-runner-log"]')!;
    expect(openLogBtn).to.exist;
    openLogBtn.click();
    expect(runnerLogEvents).to.deep.equal([{ runId: RUN_A, bubbles: true, composed: true }]);

    // Open the prominent Log & Transcript view
    logTab.click();
    await settle(el);

    const tx = el.shadowRoot!.querySelector('escurel-run-transcript')!;
    expect(tx, 'Log & Transcript tab must mount <escurel-run-transcript>').to.exist;
    const txRoot = tx.shadowRoot!;

    // Renders assistant output, collapsible tool calls, and results cleanly
    expect(txRoot.querySelector('.record[data-kind="message"] strong')?.textContent).to.equal('SUP-04');
    expect(txRoot.querySelector('.record[data-kind="tool_call"] details.tool-disclosure')).to.exist;
    expect(txRoot.querySelector('.record[data-kind="tool_result"]')).to.exist;

    // Filter pills work
    txRoot.querySelector<HTMLButtonElement>('[data-filter="tools"]')!.click();
    await settle(el);
    expect(
      Array.from(txRoot.querySelectorAll('.record')).map((r) => r.getAttribute('data-kind')),
    ).to.deep.equal(['tool_call', 'tool_result']);

    txRoot.querySelector<HTMLButtonElement>('[data-filter="errors"]')!.click();
    await settle(el);
    expect(
      Array.from(txRoot.querySelectorAll('.record')).map((r) => r.getAttribute('data-kind')),
    ).to.deep.equal(['stderr']);

    txRoot.querySelector<HTMLButtonElement>('[data-filter="output"]')!.click();
    await settle(el);
    expect(
      Array.from(txRoot.querySelectorAll('.record')).map((r) => r.getAttribute('data-kind')),
    ).to.deep.equal(['message']);

    txRoot.querySelector<HTMLButtonElement>('[data-filter="all"]')!.click();
    await settle(el);

    // Search filter works
    const search = txRoot.querySelector<HTMLInputElement>('input.tx-search')!;
    search.value = 'cadence';
    search.dispatchEvent(new Event('input'));
    await settle(el);
    expect(txRoot.querySelectorAll('.record')).to.have.length(1);
    search.value = '';
    search.dispatchEvent(new Event('input'));
    await settle(el);

    // Pretty | Raw toggle works
    txRoot.querySelector<HTMLButtonElement>('[data-view="raw"]')!.click();
    await settle(el);
    expect(txRoot.querySelector('pre.tx-raw')?.textContent).to.include('"kind":"tool_call"');
  });

  it('exposes Log & Transcript and Open local runner.log on successful planned runs even without run.transcript metadata', async () => {
    const blob = encodeJsonl([
      {
        ts: '2026-12-26T05:05:00.000000Z',
        attempt: 1,
        kind: 'message',
        summary: 'Proposed 2-step plan for SUP-04.',
      },
    ]);
    const fetchedRunIds: string[] = [];
    const { transport } = makeTransport({
      events: finishedRun(RUN_A, 'planned'),
    });
    transport.fetchRunTranscript = async (runId: string) => {
      fetchedRunIds.push(runId);
      return {
        blob: {
          run_id: runId,
          content_type: 'application/x-ndjson',
          size: blob.size,
          bytes_base64: blob.bytes_base64,
        },
      };
    };

    const el = await fixture<EscurelRunsPanel>(
      html`<escurel-runs-panel .transport=${transport}></escurel-runs-panel>`,
    );
    await settle(el);

    expect(fetchedRunIds).to.include(RUN_A);
    el.shadowRoot!.querySelector<HTMLButtonElement>('[data-subtab="log"]')!.click();
    await settle(el);

    const txRoot = el.shadowRoot!.querySelector('escurel-run-transcript')!.shadowRoot!;
    expect(txRoot.textContent).to.include('Proposed 2-step plan for SUP-04.');

    const opened: string[] = [];
    el.addEventListener('escurel-open-runner-log', (e) => {
      e.preventDefault();
      opened.push((e as CustomEvent<{ runId: string }>).detail.runId);
    });
    el.shadowRoot!
      .querySelector<HTMLButtonElement>('.log-pane-header [data-action="open-runner-log"]')!
      .click();
    expect(opened).to.deep.equal([RUN_A]);
  });

  it('supports Retry and Open local runner.log when a run has no stored transcript', async () => {
    let calls = 0;
    const { transport } = makeTransport();
    transport.fetchRunTranscript = async () => {
      calls += 1;
      if (calls === 1) return { blob: null };
      const blob = encodeJsonl([
        { ts: '2026-12-26T05:10:00Z', attempt: 1, kind: 'message', summary: 'Loaded after retry.' },
      ]);
      return {
        blob: {
          run_id: RUN_A,
          content_type: 'application/x-ndjson',
          size: blob.size,
          bytes_base64: blob.bytes_base64,
        },
      };
    };

    const el = await fixture<EscurelRunsPanel>(
      html`<escurel-runs-panel .transport=${transport}></escurel-runs-panel>`,
    );
    await settle(el);

    el.shadowRoot!.querySelector<HTMLButtonElement>('[data-subtab="log"]')!.click();
    await settle(el);

    const txRoot = () => el.shadowRoot!.querySelector('escurel-run-transcript')!.shadowRoot!;
    expect(txRoot().querySelector('.transcript-empty')?.textContent).to.include('No transcript');

    const opened: string[] = [];
    el.addEventListener('escurel-open-runner-log', (e) => {
      e.preventDefault();
      opened.push((e as CustomEvent<{ runId: string }>).detail.runId);
    });
    txRoot().querySelector<HTMLButtonElement>('button.tx-open-runner-log')!.click();
    expect(opened).to.deep.equal([RUN_A]);

    txRoot().querySelector<HTMLButtonElement>('button.tx-retry')!.click();
    await settle(el);
    expect(calls).to.be.greaterThan(1);
    expect(txRoot().textContent).to.include('Loaded after retry.');
  });
});
