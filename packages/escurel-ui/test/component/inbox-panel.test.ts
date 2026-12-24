import { expect, fixture, html } from '@open-wc/testing';
import type { EscurelTransport } from '../../src/transport/types';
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
    async listInstances() {
      return { instances: [], next_cursor: null };
    },
    async expand(pageId) {
      return { page: { page_id: pageId, slug: pageId, skill: 'vendor', page_kind: 'instance' }, frontmatter: {}, body: '', blocks: [], wikilinks_out: [] };
    },
    async search() {
      return { hits: [], granularity: 'block' };
    },
    async resolve() {
      return { parsed: { skill: null, id: null, anchor: null, version: null, alias: null }, page: null, exists: false };
    },
    async neighbours(pageId) {
      return { page_id: pageId, inbound: [], outbound: [] };
    },
    async updatePage() {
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

describe('<escurel-inbox-panel>', () => {
  it('renders Inbox rows with admission diagnostics and passes include_diagnostics: true', async () => {
    const transport = createInboxTransport(true);
    const el = await fixture<EscurelInboxPanel>(html`<escurel-inbox-panel></escurel-inbox-panel>`);
    el.transport = transport;
    await el.refresh();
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
    await el.updateComplete;

    const openedRuns: unknown[] = [];
    el.addEventListener('escurel-open-run', (e) => openedRuns.push((e as CustomEvent).detail));
    const openedPages: unknown[] = [];
    el.addEventListener('escurel-open-page', (e) => openedPages.push((e as CustomEvent).detail));

    const openPageBtn = el.shadowRoot?.querySelector<HTMLButtonElement>('button[data-open-page]');
    openPageBtn?.click();
    expect(openedPages.length).to.equal(1);

    const logTab = el.shadowRoot?.querySelector<HTMLButtonElement>('button[data-tab="log"]');
    logTab?.click();
    await el.updateComplete;
    await new Promise((r) => setTimeout(r, 20));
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

  it('opens Capture Event drawer and submits manual trigger with provenance.manual', async () => {
    const transport = createInboxTransport(true);
    const el = await fixture<EscurelInboxPanel>(html`<escurel-inbox-panel></escurel-inbox-panel>`);
    el.transport = transport;
    await el.refresh();
    await el.updateComplete;

    el.shadowRoot?.querySelector<HTMLButtonElement>('button[data-action="toggle-capture"]')?.click();
    await el.updateComplete;

    const skillInput = el.shadowRoot?.querySelector<HTMLInputElement>('input[name="capture-skill"]');
    const titleInput = el.shadowRoot?.querySelector<HTMLInputElement>('input[name="capture-title"]');
    const submitBtn = el.shadowRoot?.querySelector<HTMLButtonElement>('button[data-action="submit-capture"]');
    expect(skillInput).to.exist;
    expect(submitBtn).to.exist;

    skillInput!.value = 'vendor';
    skillInput!.dispatchEvent(new Event('input', { bubbles: true }));
    if (titleInput) {
      titleInput.value = 'Manual SLA check';
      titleInput.dispatchEvent(new Event('input', { bubbles: true }));
    }
    submitBtn!.click();
    await new Promise((r) => setTimeout(r, 30));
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

  it('assigns an unassigned inbox event via assignEvent', async () => {
    const transport = createInboxTransport(true);
    const el = await fixture<EscurelInboxPanel>(html`<escurel-inbox-panel></escurel-inbox-panel>`);
    el.transport = transport;
    await el.refresh();
    await el.updateComplete;

    const assignInput = el.shadowRoot?.querySelector<HTMLInputElement>(
      'input[data-assign-input="evt:workshop-action-03"]',
    );
    const assignBtn = el.shadowRoot?.querySelector<HTMLButtonElement>(
      'button[data-assign-btn="evt:workshop-action-03"]',
    );
    expect(assignInput).to.exist;
    expect(assignBtn).to.exist;

    assignInput!.value = 'instances/workshop/anofox-kickoff';
    assignInput!.dispatchEvent(new Event('input', { bubbles: true }));
    assignBtn!.click();
    await new Promise((r) => setTimeout(r, 30));
    await el.updateComplete;

    const assignCall = transport.calls.find((c) => c.method === 'assignEvent');
    expect(assignCall?.args).to.deep.equal([
      'evt:workshop-action-03',
      'instances/workshop/anofox-kickoff',
    ]);
  });

  it('emits escurel-start-runner when no runner is online', async () => {
    const transport = createInboxTransport(false);
    const el = await fixture<EscurelInboxPanel>(html`<escurel-inbox-panel></escurel-inbox-panel>`);
    el.transport = transport;
    await el.refresh();
    await el.updateComplete;

    let started = false;
    el.addEventListener('escurel-start-runner', () => {
      started = true;
    });
    const btn = el.shadowRoot?.querySelector<HTMLButtonElement>('button[data-action="start-runner"]');
    expect(btn).to.exist;
    btn!.click();
    expect(started).to.equal(true);
  });

  it('maps real server diagnostic states accurately and clears stale lastCaptured after assign', async () => {
    const transport = createInboxTransport(true);
    let includeDiag = true;
    transport.listInbox = async () => ({
      events: [
        { ...DATAZOO_INBOX_PAGE.events[0]!, event_id: 'evt-elig' },
        { ...DATAZOO_INBOX_PAGE.events[1]!, event_id: 'evt-claim' },
        { ...DATAZOO_INBOX_PAGE.events[2]!, event_id: 'evt-unmet' },
        { ...DATAZOO_INBOX_PAGE.events[2]!, event_id: 'evt-inc' },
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
                'evt-inc': { state: 'incomplete', reason: 'budget exceeded' },
              },
            },
          }
        : {}),
    });

    const el = await fixture<EscurelInboxPanel>(html`<escurel-inbox-panel></escurel-inbox-panel>`);
    el.transport = transport;
    await el.refresh();
    await el.updateComplete;

    expect(
      [...(el.shadowRoot?.querySelectorAll('[data-event-id="evt-elig"] .badge.ok') ?? [])].map((n) => n.textContent?.trim()),
    ).to.include('Ready');
    expect(
      [...(el.shadowRoot?.querySelectorAll('[data-event-id="evt-claim"] .badge.accent') ?? [])].map((n) => n.textContent?.trim()),
    ).to.include('Agent working');
    expect(
      [...(el.shadowRoot?.querySelectorAll('[data-event-id="evt-unmet"] .badge.warn') ?? [])].map((n) => n.textContent?.trim()),
    ).to.include('Paused');
    expect(
      [...(el.shadowRoot?.querySelectorAll('[data-event-id="evt-inc"] .badge.warn') ?? [])].map((n) => n.textContent?.trim()),
    ).to.include('Incomplete');
    expect(el.shadowRoot?.querySelector('[data-event-id="evt-unmet"] [data-diag-state="requirements_unmet"]')).to.exist;

    // Trigger a capture so lastCaptured is set, then assign and verify the stale Open run link clears.
    el.shadowRoot?.querySelector<HTMLButtonElement>('button[data-action="toggle-capture"]')?.click();
    await el.updateComplete;
    const skillInput = el.shadowRoot?.querySelector<HTMLInputElement>('input[name="capture-skill"]')!;
    skillInput.value = 'vendor';
    skillInput.dispatchEvent(new Event('input', { bubbles: true }));
    el.shadowRoot?.querySelector<HTMLButtonElement>('button[data-action="submit-capture"]')?.click();
    await new Promise((r) => setTimeout(r, 30));
    await el.updateComplete;
    expect(el.shadowRoot?.textContent).to.include('Open run →');

    includeDiag = false;
    const assignInput = el.shadowRoot?.querySelector<HTMLInputElement>('input[data-assign-input="evt-unmet"]')!;
    assignInput.value = 'instances/workshop/anofox-kickoff';
    assignInput.dispatchEvent(new Event('input', { bubbles: true }));
    el.shadowRoot?.querySelector<HTMLButtonElement>('button[data-assign-btn="evt-unmet"]')?.click();
    await new Promise((r) => setTimeout(r, 30));
    await el.updateComplete;

    expect(el.shadowRoot?.textContent).to.not.include('Open run →');
    expect(el.shadowRoot?.querySelector('[data-event-id="evt-elig"]')?.textContent).to.not.include('eligible');
  });
});
