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
});
