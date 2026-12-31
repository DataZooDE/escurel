import { expect, fixture, html } from '@open-wc/testing';
import type { EscurelTransport } from '../../src/transport/types';
import type { Event as EscurelEvent, SearchHit } from '../../src/shared/types';
import {
  DATAZOO_INBOX_PAGE,
  DATAZOO_RUNTIMES,
  DATAZOO_SKILLS,
  DATAZOO_TEAM_TOOLS,
} from '../fixtures/datazoo';
import '../../src/components/inbox-panel/inbox-panel';
import type { EscurelInboxPanel } from '../../src/components/inbox-panel/inbox-panel';

function createInboxTransport(online = true): EscurelTransport & {
  calls: Array<{ method: string; args: unknown[] }>;
} {
  const calls: Array<{ method: string; args: unknown[] }> = [];
  return {
    calls,
    async whoami() {
      return { subject: 'joachim@datazoo.de', is_admin: true, tenant: 'datazoo' };
    },
    async listTools() {
      return DATAZOO_TEAM_TOOLS;
    },
    async listSkills() {
      return DATAZOO_SKILLS;
    },
    async listInstances(skillId) {
      calls.push({ method: 'listInstances', args: [skillId] });
      return { instances: [], next_cursor: null };
    },
    async expand(pageId) {
      return {
        page: { page_id: pageId, slug: pageId, skill: 'vendor', page_kind: 'instance' },
        frontmatter: { title: pageId },
        body: '',
        blocks: [],
        wikilinks_out: [],
      };
    },
    async search(query, opts) {
      calls.push({ method: 'search', args: [query, opts] });
      return { hits: [], granularity: 'block' };
    },
    async resolve() {
      return {
        parsed: { skill: null, id: null, anchor: null, version: null, alias: null },
        page: null,
        exists: false,
      };
    },
    async neighbours(pageId) {
      return { page_id: pageId, inbound: [], outbound: [] };
    },
    async updatePage(pageId, content, baseSha256) {
      calls.push({ method: 'updatePage', args: [pageId, content, baseSha256] });
      return { ok: true, issues: [] };
    },
    async deletePage() {
      return { ok: true };
    },
    async listDrafts() {
      return [];
    },
    async getDraft(draftId) {
      throw new Error(`No draft ${draftId}`);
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
    async listInbox(req) {
      calls.push({ method: 'listInbox', args: [req] });
      return DATAZOO_INBOX_PAGE;
    },
    async listEvents(req) {
      calls.push({ method: 'listEvents', args: [req] });
      return {
        events: [
          {
            event_id: 'evt:run-log-1',
            at: '2026-12-20T23:45:00Z',
            source: 'runner',
            mime: 'application/json',
            label_skill: req.label_skill ?? 'escurel:run',
            instance_page_id: 'instances/vendor/nordic-freight',
            status: 'processed',
            title: 'run-finished',
            body: '{}',
            provenance: {},
            kind: 'system',
            root_event_id: 'evt:supplier-risk-audit-01',
            run_id: 'supplier-risk-audit',
          },
        ],
        has_more: false,
      };
    },
    async captureEvent(req) {
      calls.push({ method: 'captureEvent', args: [req] });
      return { event_id: 'evt-captured-99', status: 'inbox', label_skill: req.label_skill };
    },
    async assignEvent(eventId, instancePageId) {
      calls.push({ method: 'assignEvent', args: [eventId, instancePageId] });
      return { event_id: eventId, instance_page_id: instancePageId, status: 'processed' };
    },
  };
}

const wait = (ms = 35) => new Promise((r) => setTimeout(r, ms));

describe('<escurel-inbox-panel>', () => {
  it('renders master-detail Inbox queue with admission diagnostics and passes include_diagnostics: true', async () => {
    const transport = createInboxTransport(true);
    const el = await fixture<EscurelInboxPanel>(html`<escurel-inbox-panel></escurel-inbox-panel>`);
    el.transport = transport;
    await el.refresh();
    await wait();
    await el.updateComplete;

    const inboxCall = transport.calls.find((c) => c.method === 'listInbox');
    expect(inboxCall?.args[0]).to.deep.include({ include_diagnostics: true });

    const text = el.shadowRoot?.textContent ?? '';
    expect(text).to.include('Gothenburg SLA breach');
    expect(text).to.include('S&OP demand shock');
    expect(text).to.include('Unassigned workshop action');
    expect(text).to.include('Needs assignment');
    expect(el.shadowRoot?.querySelector('[data-diag-state="awaiting_assignment"]')).to.exist;
  });

  it('filters Event Log using a required label_skill filter and emits open-run / open-page', async () => {
    const transport = createInboxTransport(true);
    const el = await fixture<EscurelInboxPanel>(html`<escurel-inbox-panel></escurel-inbox-panel>`);
    el.transport = transport;
    await el.refresh();
    await wait();
    await el.updateComplete;

    const openedRuns: unknown[] = [];
    el.addEventListener('escurel-open-run', (e) => openedRuns.push((e as CustomEvent).detail));
    const openedPages: unknown[] = [];
    el.addEventListener('escurel-open-page', (e) => openedPages.push((e as CustomEvent).detail));

    // Select an assigned item to verify Open record emits escurel-open-page.
    el.shadowRoot?.querySelector<HTMLButtonElement>('.inbox-row[data-event-id="evt:gothenburg-sla-01"]')?.click();
    await el.updateComplete;
    const openPageBtn = el.shadowRoot?.querySelector<HTMLButtonElement>('button[data-open-page]');
    openPageBtn?.click();
    expect(openedPages.length).to.equal(1);

    const logTab = el.shadowRoot?.querySelector<HTMLButtonElement>('button[data-tab="log"]');
    logTab?.click();
    await wait();
    await el.updateComplete;

    const listEvCall = transport.calls.find((c) => c.method === 'listEvents');
    expect(listEvCall).to.exist;
    const req = listEvCall!.args[0] as Record<string, unknown>;
    expect(typeof req.label_skill).to.equal('string');
    expect((req.label_skill as string).length).to.be.greaterThan(0);

    const openRunBtn = el.shadowRoot?.querySelector<HTMLButtonElement>('button[data-open-run]');
    openRunBtn?.click();
    expect(openedRuns.length).to.equal(1);
  });

  it('opens streamlined Run Skill dialog and submits manual trigger with provenance.manual', async () => {
    const transport = createInboxTransport(true);
    const el = await fixture<EscurelInboxPanel>(html`<escurel-inbox-panel></escurel-inbox-panel>`);
    el.transport = transport;
    await el.refresh();
    await wait();
    await el.updateComplete;

    el.shadowRoot?.querySelector<HTMLButtonElement>('button[data-action="toggle-capture"]')?.click();
    await el.updateComplete;
    await wait();

    const dlg = el.shadowRoot?.querySelector('escurel-trigger-dialog') as
      | (HTMLElement & { open: boolean; updateComplete: Promise<boolean> })
      | null;
    expect(dlg?.open).to.equal(true);
    const dlgRoot = dlg!.shadowRoot!;
    const skillSelect = dlgRoot.querySelector<HTMLSelectElement>('select[name="skill"]');
    const titleInput = dlgRoot.querySelector<HTMLInputElement>('input[name="title"]');
    const submitBtn = dlgRoot.querySelector<HTMLButtonElement>('button[data-action="submit"]');
    expect(skillSelect).to.exist;
    expect(submitBtn).to.exist;

    skillSelect!.value = 'vendor';
    skillSelect!.dispatchEvent(new Event('change', { bubbles: true }));
    if (titleInput) {
      titleInput.value = 'Manual SLA check';
      titleInput.dispatchEvent(new Event('input', { bubbles: true }));
    }
    await dlg!.updateComplete;
    submitBtn!.click();
    await wait();
    await el.updateComplete;

    const capCall = transport.calls.find((c) => c.method === 'captureEvent');
    expect(capCall).to.exist;
    const payload = capCall!.args[0] as Record<string, unknown>;
    expect(payload.label_skill).to.equal('vendor');
    expect(payload.source).to.equal('workbench');
    expect(payload.mime).to.equal('text/plain');
    expect(payload.provenance).to.deep.equal({ manual: { mode: 'run' } });
    expect(el.shadowRoot?.textContent).to.include('evt-captured-99');
  });

  it('suggests semantic matches automatically, assigns in one click, and advances to the next unassigned item', async () => {
    const transport = createInboxTransport(true);
    let assignedFirst = false;
    const ev1: EscurelEvent = {
      ...DATAZOO_INBOX_PAGE.events[2]!,
      event_id: 'evt-unassigned-1',
      title: 'CUSUM alarm: Castings (SUP-04)',
      body: 'Furnace relining pushed lead time to 21.4 days.',
      instance_page_id: null,
    };
    const ev2: EscurelEvent = {
      ...DATAZOO_INBOX_PAGE.events[2]!,
      event_id: 'evt-unassigned-2',
      title: 'Second unassigned item',
      body: 'Completely unrelated topic.',
      instance_page_id: null,
    };
    transport.listInbox = async () => ({
      events: [assignedFirst ? { ...ev1, instance_page_id: 'markdown/instances/supplier/SUP-04.md' } : ev1, ev2],
      has_more: false,
      diagnostics: {
        checked_at: '2026-12-24T08:00:00Z',
        complete: false,
        events: {
          'evt-unassigned-1': {
            state: 'incomplete',
            reason: 'No match in visible current evidence; other runtimes may be eligible',
          },
        },
      },
    });
    transport.search = async (q, opts) => {
      transport.calls.push({ method: 'search', args: [q, opts] });
      const hits: SearchHit[] = q.includes('Castings')
        ? [
            {
              page_id: 'markdown/instances/supplier/SUP-04.md',
              slug: 'SUP-04',
              skill: 'supplier',
              page_kind: 'instance',
              anchor: null,
              snippet: 'Castings supplier hit by furnace relining in Q3.',
              score: 0.91,
              similarity: 0.78,
              frontmatter_excerpt: { title: 'Castings (SUP-04)' },
            },
          ]
        : [];
      return { hits, granularity: 'block' };
    };
    transport.assignEvent = async (eventId, pageId) => {
      assignedFirst = true;
      transport.calls.push({ method: 'assignEvent', args: [eventId, pageId] });
      return { event_id: eventId, instance_page_id: pageId, status: 'processed' };
    };

    const el = await fixture<EscurelInboxPanel>(html`<escurel-inbox-panel></escurel-inbox-panel>`);
    el.transport = transport;
    await el.refresh();
    await wait(60);
    await el.updateComplete;

    // Raw backend jargon must NEVER show in the main card body; badge reads "Match suggested".
    const detailText = el.shadowRoot?.querySelector('.detail-inner')?.textContent ?? '';
    expect(detailText).to.include('Match suggested');
    expect(detailText).to.include('Assign to "Castings (SUP-04)"');
    expect(el.shadowRoot?.querySelector('.diag-line')?.textContent ?? '').to.not.include(
      'No match in visible current evidence',
    );
    expect(transport.calls.some((c) => c.method === 'search' && (c.args[1] as { page_kind?: string })?.page_kind === 'instance')).to.equal(true);

    // One-click assign advances cleanly to evt-unassigned-2.
    el.shadowRoot?.querySelector<HTMLButtonElement>('button[data-assign-candidate-btn="markdown/instances/supplier/SUP-04.md"]')?.click();
    await wait(60);
    await el.updateComplete;

    expect(transport.calls.find((c) => c.method === 'assignEvent')?.args).to.deep.equal([
      'evt-unassigned-1',
      'markdown/instances/supplier/SUP-04.md',
    ]);
    expect(el.shadowRoot?.querySelector('.detail-inner')?.getAttribute('data-detail-event-id')).to.equal(
      'evt-unassigned-2',
    );
  });

  it('auto-opens guided assistant when no match is found, supports Spotlight search and Create & Assign', async () => {
    const transport = createInboxTransport(true);
    transport.listSkills = async () => [
      {
        id: 'note',
        title: 'Note',
        description: 'Topical note',
        required_frontmatter: ['title'],
        optional_frontmatter: [],
        is_event_typed: false,
        visibility: 'public',
        owner_field: null,
        backend: { kind: 'markdown' },
        capabilities: { writable: true, granularity: 'page', search: 'hybrid', supports_crdt: false },
        layer: 'overlay',
      },
      {
        id: 'document',
        title: 'Document',
        description: 'Uploaded file',
        required_frontmatter: [],
        optional_frontmatter: [],
        is_event_typed: false,
        visibility: 'public',
        owner_field: null,
        backend: { kind: 'document' },
        capabilities: { writable: false, granularity: 'page', search: 'hybrid', supports_crdt: false },
        layer: 'overlay',
      },
    ];
    transport.listInbox = async () => ({
      events: [
        {
          ...DATAZOO_INBOX_PAGE.events[2]!,
          event_id: 'evt-nomatch',
          title: 'Q4 Munich Office Lease',
          body: 'Landlord sent draft renewal terms.',
          label_skill: 'document',
          instance_page_id: null,
        },
      ],
      has_more: false,
    });
    transport.search = async (q) => {
      if (q.includes('lease-lookup')) {
        return {
          hits: [
            {
              page_id: 'markdown/instances/note/munich-office.md',
              slug: 'munich-office',
              skill: 'note',
              page_kind: 'instance',
              anchor: null,
              snippet: 'Existing office notes.',
              score: 0.7,
              frontmatter_excerpt: { title: 'Munich Office' },
            },
          ],
          granularity: 'block',
        };
      }
      return { hits: [], granularity: 'block' };
    };

    const el = await fixture<EscurelInboxPanel>(html`<escurel-inbox-panel></escurel-inbox-panel>`);
    el.transport = transport;
    await el.refresh();
    await wait(60);
    await el.updateComplete;

    expect(el.shadowRoot?.querySelector('[data-assist-panel="evt-nomatch"]')).to.exist;
    expect(el.shadowRoot?.textContent).to.include('No strong match found yet');

    // Spotlight search finds matching record.
    const searchInput = el.shadowRoot?.querySelector<HTMLInputElement>('input[data-spotlight-search="evt-nomatch"]')!;
    searchInput.value = 'lease-lookup';
    searchInput.dispatchEvent(new Event('input', { bubbles: true }));
    await wait(260);
    await el.updateComplete;
    expect(el.shadowRoot?.querySelector('[data-search-hit="markdown/instances/note/munich-office.md"]')).to.exist;

    // Switch to Create New and verify writable markdown skill creation + assign.
    el.shadowRoot?.querySelector<HTMLButtonElement>('button[data-assist-mode="create"]')?.click();
    await el.updateComplete;
    el.shadowRoot?.querySelector<HTMLButtonElement>('button[data-create-assign-btn="evt-nomatch"]')?.click();
    await wait(60);
    await el.updateComplete;

    const updateCall = transport.calls.find((c) => c.method === 'updatePage');
    const assignCall = transport.calls.find((c) => c.method === 'assignEvent');
    expect(updateCall?.args[0]).to.equal('markdown/instances/note/q4-munich-office-lease.md');
    expect(updateCall?.args[2]).to.equal('');
    expect(assignCall?.args).to.deep.equal([
      'evt-nomatch',
      'markdown/instances/note/q4-munich-office-lease.md',
    ]);
  });

  it('supports harness-assisted triage online and Start Local Runner + Copy Prompt offline', async () => {
    // 1. Online runner: capture triage helper, hide it from queue, surface run-progress recommendation.
    const transport = createInboxTransport(true);
    const parentEv: EscurelEvent = {
      ...DATAZOO_INBOX_PAGE.events[2]!,
      event_id: 'evt-parent',
      title: 'Ambiguous invoice',
      body: 'PDF invoice from unknown vendor.',
      instance_page_id: null,
    };
    const helperEv: EscurelEvent = {
      ...DATAZOO_INBOX_PAGE.events[2]!,
      event_id: 'evt-helper-1',
      title: 'Triage: Ambiguous invoice',
      provenance: { manual: { mode: 'plan' }, triage_for_event_id: 'evt-parent' },
      instance_page_id: null,
    };
    transport.listInbox = async () => ({ events: [parentEv, helperEv], has_more: false });
    transport.captureEvent = async (req) => {
      transport.calls.push({ method: 'captureEvent', args: [req] });
      return { event_id: 'evt-helper-1', status: 'inbox', label_skill: req.label_skill };
    };
    transport.listEvents = async (req) => {
      if (req.root_event_id === 'evt-helper-1') {
        return {
          events: [
            {
              ...parentEv,
              event_id: 'sys-prog',
              kind: 'system',
              label_skill: 'escurel:run',
              title: 'run-progress',
              root_event_id: 'evt-helper-1',
              run_id: 'run-triage-1',
              body: JSON.stringify({
                plan: [{ step: 'Recommend markdown/instances/supplier/SUP-04.md for this invoice.' }],
              }),
            },
          ],
          has_more: false,
        };
      }
      return { events: [], has_more: false };
    };

    const el = await fixture<EscurelInboxPanel>(html`<escurel-inbox-panel></escurel-inbox-panel>`);
    el.transport = transport;
    await el.refresh();
    await wait(60);
    await el.updateComplete;

    // Helper event is hidden from Inbox queue.
    expect(el.shadowRoot?.querySelectorAll('.inbox-row')).to.have.length(1);
    expect(el.shadowRoot?.querySelector('[data-tab="inbox"]')?.textContent?.trim()).to.equal('Inbox (1)');

    // Ask harness surfaces the recommendation card with 1-click Assign.
    el.shadowRoot?.querySelector<HTMLButtonElement>('button[data-assist-mode="harness"]')?.click();
    await el.updateComplete;
    el.shadowRoot?.querySelector<HTMLButtonElement>('button[data-ask-harness-btn="evt-parent"]')?.click();
    await wait(80);
    await el.updateComplete;

    const cap = transport.calls.find((c) => c.method === 'captureEvent')?.args[0] as {
      provenance?: { triage_for_event_id?: string };
    };
    expect(cap?.provenance?.triage_for_event_id).to.equal('evt-parent');
    expect(el.shadowRoot?.querySelector('[data-assign-harness-btn="markdown/instances/supplier/SUP-04.md"]')).to.exist;

    // 2. Offline runner emits escurel-start-runner and shows Copy Triage Prompt.
    const offline = createInboxTransport(false);
    offline.listInbox = async () => ({ events: [parentEv], has_more: false });
    const elOff = await fixture<EscurelInboxPanel>(html`<escurel-inbox-panel></escurel-inbox-panel>`);
    elOff.transport = offline;
    await elOff.refresh();
    await wait(60);
    await elOff.updateComplete;

    let started = false;
    elOff.addEventListener('escurel-start-runner', () => {
      started = true;
    });
    elOff.shadowRoot?.querySelector<HTMLButtonElement>('button[data-assist-mode="harness"]')?.click();
    await elOff.updateComplete;
    expect(elOff.shadowRoot?.querySelector('button[data-copy-prompt-btn="evt-parent"]')).to.exist;
    elOff.shadowRoot?.querySelector<HTMLButtonElement>('button[data-action="start-runner"]')?.click();
    expect(started).to.equal(true);
  });

  it('maps real server diagnostic states accurately for assigned items and clears stale lastCaptured after assign', async () => {
    const transport = createInboxTransport(true);
    let includeDiag = true;
    transport.listInbox = async () => ({
      events: [
        { ...DATAZOO_INBOX_PAGE.events[0]!, event_id: 'evt-elig' },
        { ...DATAZOO_INBOX_PAGE.events[1]!, event_id: 'evt-claim' },
        { ...DATAZOO_INBOX_PAGE.events[0]!, event_id: 'evt-unmet' },
        { ...DATAZOO_INBOX_PAGE.events[2]!, event_id: 'evt-inc-unassigned', instance_page_id: null },
      ],
      has_more: false,
      ...(includeDiag
        ? {
            diagnostics: {
              checked_at: '2026-12-21T09:00:00Z',
              complete: true,
              events: {
                'evt-elig': { state: 'eligible', reason: 'ready' },
                'evt-claim': { state: 'claimed', reason: 'leased' },
                'evt-unmet': { state: 'requirements_unmet', reason: 'missing harness' },
                'evt-inc-unassigned': { state: 'incomplete', reason: 'No match in visible current evidence' },
              },
            },
          }
        : {}),
    });

    const el = await fixture<EscurelInboxPanel>(html`<escurel-inbox-panel></escurel-inbox-panel>`);
    el.transport = transport;
    await el.refresh();
    await wait(60);
    await el.updateComplete;

    expect(
      el.shadowRoot?.querySelector('.inbox-row[data-event-id="evt-elig"]')?.textContent,
    ).to.include('Ready');
    expect(
      el.shadowRoot?.querySelector('.inbox-row[data-event-id="evt-claim"]')?.textContent,
    ).to.include('Agent working');
    expect(
      el.shadowRoot?.querySelector('.inbox-row[data-event-id="evt-unmet"]')?.textContent,
    ).to.include('Paused');
    // Unassigned item with `incomplete` diagnostic shows calm "Needs assignment" instead of "Incomplete".
    expect(
      el.shadowRoot?.querySelector('.inbox-row[data-event-id="evt-inc-unassigned"]')?.textContent,
    ).to.include('Needs assignment');
    expect(
      el.shadowRoot?.querySelector('.inbox-row[data-event-id="evt-unmet"][data-diag-state="requirements_unmet"]'),
    ).to.exist;

    // Trigger a run via streamlined dialog so lastCaptured is set, then assign evt-inc-unassigned via direct path and verify Open run link clears.
    el.shadowRoot?.querySelector<HTMLButtonElement>('button[data-action="toggle-capture"]')?.click();
    await el.updateComplete;
    const dlg = el.shadowRoot?.querySelector('escurel-trigger-dialog') as HTMLElement & {
      close: () => void;
      updateComplete: Promise<boolean>;
    };
    const skillSel = dlg.shadowRoot!.querySelector<HTMLSelectElement>('select[name="skill"]')!;
    skillSel.value = 'vendor';
    skillSel.dispatchEvent(new Event('change', { bubbles: true }));
    await dlg.updateComplete;
    dlg.shadowRoot!.querySelector<HTMLButtonElement>('button[data-action="submit"]')?.click();
    await wait();
    dlg.close();
    await el.updateComplete;
    expect(el.shadowRoot?.textContent).to.include('Open run →');

    includeDiag = false;
    el.shadowRoot?.querySelector<HTMLButtonElement>('.inbox-row[data-event-id="evt-inc-unassigned"]')?.click();
    await el.updateComplete;
    const searchInput = el.shadowRoot?.querySelector<HTMLInputElement>('input[data-spotlight-search="evt-inc-unassigned"]')!;
    searchInput.value = 'instances/workshop/anofox-kickoff';
    searchInput.dispatchEvent(new Event('input', { bubbles: true }));
    await el.updateComplete;
    el.shadowRoot?.querySelector<HTMLButtonElement>('button[data-assign-direct-btn="evt-inc-unassigned"]')?.click();
    await wait(60);
    await el.updateComplete;

    expect(el.shadowRoot?.textContent).to.not.include('Open run →');
    expect(el.shadowRoot?.querySelector('[data-event-id="evt-elig"]')?.textContent).to.not.include('eligible');
  });

  it('gates Dismiss on dismiss_event, confirms inline, dismisses, and advances to next unassigned item', async () => {
    const ev1: EscurelEvent = {
      ...DATAZOO_INBOX_PAGE.events[2]!,
      event_id: 'evt-dismiss-1',
      title: 'Noise event',
      instance_page_id: null,
    };
    const ev2: EscurelEvent = {
      ...DATAZOO_INBOX_PAGE.events[2]!,
      event_id: 'evt-dismiss-2',
      title: 'Follow-up event',
      instance_page_id: null,
    };
    let dismissedFirst = false;

    // 1. Hidden when dismiss_event is not advertised.
    const withoutTool = createInboxTransport(true);
    withoutTool.listTools = async () => ['list_inbox', 'assign_event'];
    withoutTool.listInbox = async () => ({ events: [ev1, ev2], has_more: false });
    const elNo = await fixture<EscurelInboxPanel>(html`<escurel-inbox-panel></escurel-inbox-panel>`);
    elNo.transport = withoutTool;
    await elNo.refresh();
    await wait(40);
    await elNo.updateComplete;
    expect(elNo.shadowRoot?.querySelector('button[data-action="dismiss-event"]')).to.not.exist;

    // 2. Shown when dismiss_event is advertised and wired.
    const transport = createInboxTransport(true);
    transport.listTools = async () => ['list_inbox', 'assign_event', 'dismiss_event'];
    transport.listInbox = async () => ({
      events: dismissedFirst ? [ev2] : [ev1, ev2],
      has_more: false,
    });
    transport.dismissEvent = async (eventId) => {
      dismissedFirst = true;
      transport.calls.push({ method: 'dismissEvent', args: [eventId] });
      return { event_id: eventId, status: 'dismissed' };
    };
    const el = await fixture<EscurelInboxPanel>(html`<escurel-inbox-panel></escurel-inbox-panel>`);
    el.transport = transport;
    await el.refresh();
    await wait(40);
    await el.updateComplete;

    el.shadowRoot?.querySelector<HTMLButtonElement>('button[data-dismiss-event="evt-dismiss-1"]')?.click();
    await el.updateComplete;
    expect(el.shadowRoot?.textContent).to.include('Dismiss "Noise event" from Inbox?');
    el.shadowRoot?.querySelector<HTMLButtonElement>('button.confirm-yes')?.click();
    await wait(60);
    await el.updateComplete;

    expect(transport.calls.find((c) => c.method === 'dismissEvent')?.args).to.deep.equal(['evt-dismiss-1']);
    expect(el.shadowRoot?.querySelector('.detail-inner')?.getAttribute('data-detail-event-id')).to.equal(
      'evt-dismiss-2',
    );
  });

  it('shows progress bar and spinner while dismissing an event', async () => {
    const ev1: EscurelEvent = {
      ...DATAZOO_INBOX_PAGE.events[2]!,
      event_id: 'evt-busy-1',
      title: 'Slow dismiss item',
      instance_page_id: null,
    };
    let resolveDismiss!: (v: { event_id: string; status: 'dismissed' }) => void;
    const transport = createInboxTransport(true);
    transport.listTools = async () => ['list_inbox', 'assign_event', 'dismiss_event'];
    transport.listInbox = async () => ({ events: [ev1], has_more: false });
    transport.dismissEvent = async () =>
      new Promise((res) => {
        resolveDismiss = res;
      });

    const el = await fixture<EscurelInboxPanel>(html`<escurel-inbox-panel></escurel-inbox-panel>`);
    el.transport = transport;
    await el.refresh();
    await wait(40);
    await el.updateComplete;

    el.shadowRoot?.querySelector<HTMLButtonElement>('button[data-dismiss-event="evt-busy-1"]')?.click();
    await el.updateComplete;
    const confirmYes = () => el.shadowRoot?.querySelector<HTMLButtonElement>('button.confirm-yes');
    confirmYes()?.click();
    await el.updateComplete;

    expect(el.shadowRoot?.querySelector('.escurel-progress-bar')).to.exist;
    expect(confirmYes()?.disabled).to.equal(true);
    expect(confirmYes()?.querySelector('.escurel-spinner')).to.exist;
    expect(confirmYes()?.textContent).to.include('Dismissing…');

    resolveDismiss({ event_id: 'evt-busy-1', status: 'dismissed' });
    await wait(40);
    await el.updateComplete;
    expect(el.shadowRoot?.querySelector('.escurel-progress-bar')).to.not.exist;
  });

  it('offers Run and Plan controls for an assigned inbox event when a runner is online, and Start Local Runner when offline', async () => {
    const alarm: EscurelEvent = {
      ...DATAZOO_INBOX_PAGE.events[2]!,
      event_id: 'mac-slt-cusum-alarm-1',
      label_skill: 'triage_drift_alarm',
      title: 'CUSUM alarm: Castings (SUP-04) crossed 5.0 threshold',
      body: 'PO-26412 took 21.4 days against 14.6 days planned.',
      instance_page_id: 'markdown/instances/supplier/SUP-04.md',
      status: 'inbox',
      run_id: null,
    };

    // Offline runner: offers Start Local Runner + Open record.
    const offline = createInboxTransport(false);
    offline.listInbox = async () => ({ events: [alarm], has_more: false });
    const elOff = await fixture<EscurelInboxPanel>(html`<escurel-inbox-panel></escurel-inbox-panel>`);
    elOff.transport = offline;
    await elOff.refresh();
    await wait(40);
    await elOff.updateComplete;
    let startEvents = 0;
    elOff.addEventListener('escurel-start-runner', () => {
      startEvents += 1;
    });
    const startBtn = elOff.shadowRoot
      ?.querySelector('.assigned-card escurel-run-target')
      ?.shadowRoot?.querySelector<HTMLButtonElement>('button[data-action="start-runner"]');
    expect(startBtn, 'Start Runner should appear inside assigned run target when offline').to.exist;
    startBtn!.click();
    expect(startEvents).to.equal(1);

    // Online runner: offers Run Triage Drift Alarm, Plan, inline run-target, and Open record.
    const online = createInboxTransport(true);
    online.listInbox = async () => ({
      events: [alarm],
      has_more: false,
      diagnostics: {
        checked_at: '2026-12-24T10:57:00Z',
        complete: true,
        events: {
          'mac-slt-cusum-alarm-1': {
            state: 'recovering',
            reason: 'Server recently restarted',
          },
        },
      },
    });
    const elOn = await fixture<EscurelInboxPanel>(html`<escurel-inbox-panel></escurel-inbox-panel>`);
    elOn.transport = online;
    await elOn.refresh();
    await wait(40);
    await elOn.updateComplete;

    expect(elOn.shadowRoot?.textContent).to.include('Recovering');
    const runBtn = elOn.shadowRoot?.querySelector<HTMLButtonElement>('button[data-run-assigned="mac-slt-cusum-alarm-1"]');
    const planBtn = elOn.shadowRoot?.querySelector<HTMLButtonElement>('button[data-plan-assigned="mac-slt-cusum-alarm-1"]');
    expect(runBtn?.textContent).to.include('Run Triage Drift Alarm');
    expect(planBtn?.textContent?.trim()).to.equal('Plan');

    planBtn!.click();
    await wait(60);
    await elOn.updateComplete;
    const cap = online.calls.find((c) => c.method === 'captureEvent');
    expect(cap).to.exist;
    const payload = cap!.args[0] as Record<string, unknown>;
    expect(payload.label_skill).to.equal('triage_drift_alarm');
    expect(payload.instance_page_id).to.equal('markdown/instances/supplier/SUP-04.md');
    expect((payload.provenance as { manual: { mode: string } }).manual.mode).to.equal('plan');
    expect(elOn.shadowRoot?.querySelector('.assigned-card button[data-open-run]')).to.exist;
  });

  it('renders failed dead_letter triage as clean error with login hint and Markdown triage summaries with clickable wikilinks', async () => {
    const evErr: EscurelEvent = {
      ...DATAZOO_INBOX_PAGE.events[2]!,
      event_id: 'evt-h-err',
      title: 'Triage auth fail',
      instance_page_id: null,
    };
    const evOk: EscurelEvent = {
      ...DATAZOO_INBOX_PAGE.events[2]!,
      event_id: 'evt-h-ok',
      title: 'Triage markdown ok',
      instance_page_id: null,
    };
    const helperErr: EscurelEvent = {
      ...DATAZOO_INBOX_PAGE.events[2]!,
      event_id: 'helper-err',
      title: 'Triage helper',
      instance_page_id: null,
      provenance: { triage_for_event_id: 'evt-h-err', manual: { mode: 'plan', harness: 'claude' } },
    };
    const helperOk: EscurelEvent = {
      ...DATAZOO_INBOX_PAGE.events[2]!,
      event_id: 'helper-ok',
      title: 'Triage helper ok',
      instance_page_id: null,
      provenance: { triage_for_event_id: 'evt-h-ok', manual: { mode: 'plan', harness: 'claude' } },
    };

    const transport = createInboxTransport(true);
    transport.listInbox = async () => ({ events: [evErr, evOk, helperErr, helperOk], has_more: false });
    transport.listEvents = async (req) => {
      if (req.root_event_id === 'helper-err') {
        return {
          events: [
            {
              ...evErr,
              event_id: 'sys-err',
              kind: 'system',
              label_skill: 'escurel:run',
              title: 'run-finished',
              root_event_id: 'helper-err',
              run_id: 'run-err',
              body: JSON.stringify({
                status: 'dead_letter',
                attempts: 1,
                summary: '',
                reason: 'permanent',
                error: 'harness "claude" exited with status Some(1): Not logged in · Please run /login',
              }),
            },
          ],
          has_more: false,
        };
      }
      if (req.root_event_id === 'helper-ok') {
        return {
          events: [
            {
              ...evOk,
              event_id: 'sys-ok',
              kind: 'system',
              label_skill: 'escurel:run',
              title: 'run-finished',
              root_event_id: 'helper-ok',
              run_id: 'run-ok',
              body: JSON.stringify({
                status: 'planned',
                summary: '### Recommended Target\n\n- **Castings** [[supplier::SUP-04]]',
              }),
            },
          ],
          has_more: false,
        };
      }
      return { events: [], has_more: false };
    };
    const openedPages: string[] = [];
    transport.resolve = async () => ({
      parsed: { skill: 'supplier', id: 'SUP-04', anchor: null, version: null, alias: null },
      page: {
        page_id: 'markdown/instances/supplier/SUP-04.md',
        slug: 'SUP-04',
        skill: 'supplier',
        page_kind: 'instance',
      },
      exists: true,
    });

    const el = await fixture<EscurelInboxPanel>(html`<escurel-inbox-panel></escurel-inbox-panel>`);
    el.transport = transport;
    el.addEventListener('escurel-open-page', (e) => {
      openedPages.push((e as CustomEvent<{ pageId: string }>).detail.pageId);
    });
    await el.refresh();
    await wait(120);
    await el.updateComplete;
    el.shadowRoot?.querySelector<HTMLButtonElement>('.inbox-row[data-event-id="evt-h-err"]')?.click();
    await wait(40);
    await el.updateComplete;

    const errCard = el.shadowRoot?.querySelector('section.harness-card.failed[data-harness-triage="evt-h-err"]');
    expect(errCard, 'failed harness card should have .failed class').to.exist;
    expect(errCard!.textContent).to.include('Harness triage failed');
    expect(errCard!.textContent).to.include('Not logged in · Please run /login');
    expect(errCard!.textContent).to.include('claude /login');
    expect(errCard!.textContent).to.not.include('{"status":');

    // Select second event and verify Markdown summary + clickable wikilink.
    el.shadowRoot?.querySelector<HTMLButtonElement>('.inbox-row[data-event-id="evt-h-ok"]')?.click();
    await wait(60);
    await el.updateComplete;
    const okCard = el.shadowRoot?.querySelector('section.harness-card[data-harness-triage="evt-h-ok"]');
    expect(okCard).to.exist;
    expect(okCard!.classList.contains('failed')).to.equal(false);
    expect(okCard!.querySelector('.harness-summary h3')?.textContent).to.equal('Recommended Target');
    expect(okCard!.querySelector('.harness-summary strong')?.textContent).to.equal('Castings');
    expect(okCard!.textContent).to.not.include('###');
    okCard!.querySelector<HTMLButtonElement>('button.wikilink')?.click();
    await wait(40);
    expect(openedPages).to.include('markdown/instances/supplier/SUP-04.md');
  });

  it('suppresses 2.5s harnessPollTimer when pushActive is true, updates on notifyPushEvent, and resumes fallback polling on disconnect', async () => {
    const origSetInterval = window.setInterval;
    const origClearInterval = window.clearInterval;
    const activeIntervals = new Map<number, number>();
    let nextId = 8000;
    window.setInterval = ((_fn: TimerHandler, ms?: number) => {
      const id = ++nextId;
      activeIntervals.set(id, Number(ms ?? 0));
      return id;
    }) as typeof window.setInterval;
    window.clearInterval = ((id?: number) => {
      if (typeof id === 'number') activeIntervals.delete(id);
    }) as typeof window.clearInterval;

    try {
      const evParent: EscurelEvent = {
        ...DATAZOO_INBOX_PAGE.events[2]!,
        event_id: 'evt-push-parent',
        title: 'Push triage item',
        instance_page_id: null,
      };
      const evHelper: EscurelEvent = {
        ...DATAZOO_INBOX_PAGE.events[2]!,
        event_id: 'helper-push-1',
        title: 'Triage helper',
        instance_page_id: null,
        provenance: { triage_for_event_id: 'evt-push-parent', manual: { mode: 'plan', harness: 'claude' } },
      };
      let finished = false;
      const transport = createInboxTransport(true);
      transport.listInbox = async () => ({ events: [evParent, evHelper], has_more: false });
      transport.listEvents = async (req) => {
        if (req.root_event_id === 'helper-push-1') {
          return {
            events: finished
              ? [
                  {
                    ...evParent,
                    event_id: 'sys-push-ok',
                    kind: 'system',
                    label_skill: 'escurel:run',
                    title: 'run-finished',
                    root_event_id: 'helper-push-1',
                    run_id: 'run-push-1',
                    body: JSON.stringify({ status: 'planned', summary: 'Matched via push' }),
                  },
                ]
              : [
                  {
                    ...evParent,
                    event_id: 'sys-push-start',
                    kind: 'system',
                    label_skill: 'escurel:run',
                    title: 'run-started',
                    root_event_id: 'helper-push-1',
                    run_id: 'run-push-1',
                    body: '{}',
                  },
                ],
            has_more: false,
          };
        }
        return { events: [], has_more: false };
      };

      const el = await fixture<EscurelInboxPanel>(
        html`<escurel-inbox-panel .pushActive=${true}></escurel-inbox-panel>`,
      );
      el.transport = transport;
      await el.refresh();
      await wait(80);
      await el.updateComplete;

      expect(activeIntervals.size, 'no 2.5s harnessPollTimer while pushActive is true').to.equal(0);

      // Dropping pushActive resumes 2.5s fallback polling while harness triage is still running.
      el.pushActive = false;
      await wait(40);
      await el.updateComplete;
      expect(Array.from(activeIntervals.values())).to.include(2500);

      // Reconnecting push stops the fallback timer.
      el.pushActive = true;
      await wait(40);
      await el.updateComplete;
      expect(activeIntervals.size).to.equal(0);

      // Push event arrives with finished run -> immediate update without polling timer.
      finished = true;
      el.notifyPushEvent({ kind: 'event', label_skill: 'escurel:run' });
      await wait(80);
      await el.updateComplete;
      const card = el.shadowRoot?.querySelector('section.harness-card[data-harness-triage="evt-push-parent"]');
      expect(card).to.exist;
      expect(card!.textContent).to.include('Matched via push');
    } finally {
      window.setInterval = origSetInterval;
      window.clearInterval = origClearInterval;
    }
  });

  it('compactMobile hides duplicate + Capture and Runner offline chrome while keeping triage & draft review functional', async () => {
    const transport = createInboxTransport(false);
    transport.listTools = async () => [
      ...DATAZOO_TEAM_TOOLS,
      'list_drafts',
      'get_draft',
      'promote_draft',
      'discard_draft',
    ];
    const promoted: string[] = [];
    const draft = {
      draft_id: 'draft-mobile-1',
      target_page_id: 'instances/vendor/nordic-freight',
      content: '---\ntitle: Nordic Freight SLA\n---\n\nUpdated SLA terms for mobile review.\n',
      content_sha256: 'abc123',
      base_sha256: null,
      author: 'agent',
      event_id: null,
      status: 'open',
      reason: 'Updated SLA terms',
      decided_by: null,
      created_at: '2026-12-26T10:00:00Z',
      changeset_id: null,
      base_version: null,
      run_id: null,
      root_event_id: null,
    };
    transport.listDrafts = async () => [draft];
    transport.getDraft = async () => draft;
    transport.promoteDraft = async (draftId) => {
      promoted.push(draftId);
      return { ok: true };
    };
    const evPaused: EscurelEvent = {
      event_id: 'evt-mobile-paused',
      at: '2026-12-26T09:00:00Z',
      source: 'email',
      mime: 'text/plain',
      label_skill: 'vendor',
      instance_page_id: 'instances/vendor/nordic-freight',
      status: 'inbox',
      title: 'Freight delay notice',
      body: 'Carrier reported a port delay.',
      provenance: {},
      kind: 'user',
      root_event_id: 'evt-mobile-paused',
      run_id: null,
    };
    transport.listInbox = async () => ({
      events: [evPaused],
      has_more: false,
      diagnostics: {
        checked_at: '2026-12-26T09:05:00Z',
        complete: true,
        events: {
          'evt-mobile-paused': { state: 'requirements_unmet', reason: 'no_runner' },
        },
      },
    });

    const wrapper = await fixture<HTMLDivElement>(
      html`<div style="width: 390px; height: 844px; overflow: hidden;">
        <escurel-inbox-panel
          .transport=${transport}
          .hideHeader=${true}
          .compactMobile=${true}
          .holdMs=${20}
        ></escurel-inbox-panel>
      </div>`,
    );
    const el = wrapper.querySelector('escurel-inbox-panel') as EscurelInboxPanel;
    await wait(80);
    await el.updateComplete;

    // Duplicate + Capture and Runner offline chrome must be hidden on compactMobile.
    expect(el.shadowRoot?.querySelector('button[data-action="quick-capture"]')).to.not.exist;
    expect(el.shadowRoot?.querySelector('button[data-action="start-runner"]')).to.not.exist;
    expect(el.shadowRoot?.textContent).to.not.include('Runner offline');
    expect(el.shadowRoot?.textContent).to.not.include('start the local runner');

    // Triage event status hint must not instruct user to start local runner.
    const eventRow = el.shadowRoot?.querySelector<HTMLButtonElement>('.inbox-row[data-event-id="evt-mobile-paused"]');
    expect(eventRow).to.exist;
    eventRow!.click();
    await wait(40);
    await el.updateComplete;
    expect(el.shadowRoot?.textContent).to.not.include('start the local runner');

    // Navigate back from detail view to list before selecting Approvals filter.
    expect(el.closeMobileDetail()).to.equal(true);
    await el.updateComplete;

    // Draft review remains fully functional on mobile.
    const approvalsBtn = el.shadowRoot?.querySelector<HTMLButtonElement>('button[data-inbox-filter="approvals"]');
    expect(approvalsBtn).to.exist;
    approvalsBtn!.click();
    await wait(40);
    await el.updateComplete;

    const draftRow = el.shadowRoot?.querySelector<HTMLButtonElement>('.inbox-row.draft-queue-row');
    expect(draftRow).to.exist;
    draftRow!.click();
    await wait(40);
    await el.updateComplete;

    const draftReview = el.shadowRoot?.querySelector('escurel-draft-review');
    expect(draftReview).to.exist;
    const approveBtn = draftReview?.shadowRoot?.querySelector<HTMLButtonElement>('.draft-approve');
    expect(approveBtn).to.exist;
    approveBtn!.click();
    await wait(80);
    await el.updateComplete;
    expect(promoted).to.deep.equal(['draft-mobile-1']);

    // Default desktop mode (compactMobile = false) still shows + Capture and Runner offline · Start.
    const desktopEl = await fixture<EscurelInboxPanel>(
      html`<escurel-inbox-panel .transport=${transport} .hideHeader=${true}></escurel-inbox-panel>`,
    );
    await wait(60);
    await desktopEl.updateComplete;
    expect(desktopEl.shadowRoot?.querySelector('button[data-action="quick-capture"]')).to.exist;
    expect(desktopEl.shadowRoot?.querySelector('button[data-action="start-runner"]')).to.exist;
  });
});
