import { expect, fixture, html } from '@open-wc/testing';
import '../../src/components/inbox-panel/inbox-panel';
import type { EscurelInboxPanel } from '../../src/components/inbox-panel/inbox-panel';
import type { EscurelTransport } from '../../src/transport/types';
import type { DiffDraftResponse, Draft, Event as EscurelEvent } from '../../src/shared/types';
import { DATAZOO_SKILLS } from '../fixtures/datazoo';

const makeDraft = (id: string, title: string): Draft => ({
  draft_id: id,
  target_page_id: `markdown/instances/decision/${id}.md`,
  content: `---\nkind: instance\nskill: decision\nid: ${id}\ntitle: "${title}"\nstatus: proposed\n---\n\nBody for ${title}.`,
  content_sha256: `sha-${id}`,
  base_sha256: 'base-sha',
  author: 'escurel-runner',
  event_id: null,
  status: 'open',
  reason: `Reason for ${title}`,
  decided_by: null,
  created_at: '2026-12-26T10:00:00Z',
  changeset_id: null,
  base_version: 'v1',
  run_id: null,
  root_event_id: null,
});

const makeEvent = (id: string, title: string, conv?: string, at = '2026-12-26T10:00:00Z'): EscurelEvent => ({
  event_id: id,
  at,
  source: 'slack',
  mime: 'text/plain',
  label_skill: 'vendor',
  instance_page_id: null,
  status: 'inbox',
  title,
  body: `Body of ${title}`,
  provenance: conv ? { conversation: conv } : null,
  kind: 'user',
  root_event_id: null,
  run_id: null,
});

function createUnifiedTransport(opts: {
  drafts?: Draft[];
  events?: EscurelEvent[];
  assignImpl?: (id: string, target: string) => Promise<{ event_id: string; instance_page_id: string; status: string }>;
  dismissImpl?: (id: string) => Promise<{ event_id: string; status: string }>;
} = {}) {
  const calls: Array<{ method: string; args: unknown[] }> = [];
  let drafts = [...(opts.drafts ?? [])];
  let events = [...(opts.events ?? [])];

  const transport = {
    calls,
    whoami: async () => ({ subject: 'joachim', is_admin: true }),
    listTools: async () => ['list_inbox', 'list_drafts', 'diff_draft', 'promote_draft', 'discard_draft', 'assign_event', 'dismiss_event', 'capture_event'],
    listSkills: async () => DATAZOO_SKILLS,
    listRuntimes: async () => ({ runtimes: [] }),
    listInstances: async () => ({ instances: [], next_cursor: null }),
    listInbox: async () => ({ events, has_more: false }),
    listDrafts: async () => {
      calls.push({ method: 'listDrafts', args: [] });
      return drafts;
    },
    getDraft: async (id: string) => drafts.find((d) => d.draft_id === id)!,
    diffDraft: async (id: string): Promise<DiffDraftResponse> => {
      calls.push({ method: 'diffDraft', args: [id] });
      return {
        ok: true,
        draft_id: id,
        target_page_id: `markdown/instances/decision/${id}.md`,
        exists: true,
        base_moved: false,
        run_id: 'r1',
        root_event_id: 'e1',
        frontmatter_changes: [{ key: 'status', from: 'proposed', to: 'active' }],
        block_changes: [],
        issues: [],
      };
    },
    promoteDraft: async (id: string, o?: { content?: string }) => {
      calls.push({ method: 'promoteDraft', args: [id, o] });
      drafts = drafts.filter((d) => d.draft_id !== id);
      return { ok: true };
    },
    discardDraft: async (id: string) => {
      calls.push({ method: 'discardDraft', args: [id] });
      drafts = drafts.filter((d) => d.draft_id !== id);
      return { ok: true };
    },
    assignEvent: async (id: string, target: string) => {
      calls.push({ method: 'assignEvent', args: [id, target] });
      if (opts.assignImpl) return opts.assignImpl(id, target);
      events = events.filter((e) => e.event_id !== id);
      return { event_id: id, instance_page_id: target, status: 'processed' };
    },
    dismissEvent: async (id: string) => {
      calls.push({ method: 'dismissEvent', args: [id] });
      if (opts.dismissImpl) return opts.dismissImpl(id);
      events = events.filter((e) => e.event_id !== id);
      return { event_id: id, status: 'dismissed' };
    },
    search: async () => ({ hits: [], granularity: 'block' }),
    expand: async (pageId: string) => ({
      page: { page_id: pageId, slug: pageId, skill: 'vendor', page_kind: 'instance' },
      frontmatter: { title: pageId },
      body: '',
      blocks: [],
      wikilinks_out: [],
    }),
    resolve: async () => ({ parsed: { skill: null, id: null, anchor: null, version: null, alias: null }, page: null, exists: false }),
    neighbours: async (pageId: string) => ({ page_id: pageId, inbound: [], outbound: [] }),
    updatePage: async () => ({ ok: true, issues: [] }),
    deletePage: async () => ({ ok: true }),
    captureEvent: async (req: { label_skill: string }) => ({ event_id: 'evt-cap', status: 'inbox', label_skill: req.label_skill }),
    listEvents: async () => ({ events: [], has_more: false }),
  } as unknown as EscurelTransport & { calls: Array<{ method: string; args: unknown[] }> };

  return transport;
}

const wait = (ms = 50) => new Promise((r) => setTimeout(r, ms));

describe('<escurel-inbox-panel> Phase 1 Unified Inbox', () => {
  it('fetches drafts + inbox, shows All/Approvals/Captures filter pills, emits unified counts, and promotes with edited content', async () => {
    const d1 = makeDraft('d-1', 'Raise Castings lead time');
    const e1 = makeEvent('e-1', 'Slack thread msg 1', 'conv-a', '2026-12-26T10:00:00Z');
    const e2 = makeEvent('e-2', 'Slack thread msg 2', 'conv-a', '2026-12-26T10:05:00Z');
    const transport = createUnifiedTransport({ drafts: [d1], events: [e1, e2] });

    const counts: Array<Record<string, number>> = [];
    const el = await fixture<EscurelInboxPanel>(html`<escurel-inbox-panel .holdMs=${20}></escurel-inbox-panel>`);
    el.addEventListener('escurel-counts-changed', (ev) => {
      counts.push((ev as CustomEvent<Record<string, number>>).detail);
    });
    el.transport = transport;
    await el.refresh();
    await wait();
    await el.updateComplete;

    const root = el.shadowRoot!;
    expect(transport.calls.some((c) => c.method === 'listDrafts')).to.equal(true);
    expect(root.querySelector('button[data-inbox-filter="all"]')?.textContent).to.include('All');
    expect(root.querySelector('button[data-inbox-filter="approvals"]')?.textContent).to.include('1');
    expect(root.querySelector('button[data-inbox-filter="captures"]')?.textContent).to.include('1');

    const lastCount = counts[counts.length - 1];
    expect(lastCount).to.deep.include({ inbox: 2, drafts: 1, captures: 1 });

    // Select draft via Approvals pill
    root.querySelector<HTMLButtonElement>('button[data-inbox-filter="approvals"]')!.click();
    await wait();
    await el.updateComplete;
    expect(transport.calls.some((c) => c.method === 'diffDraft' && c.args[0] === 'd-1')).to.equal(true);

    const reviewEl = root.querySelector('escurel-draft-review')!;
    expect(reviewEl).to.exist;
    reviewEl.shadowRoot!.querySelector<HTMLButtonElement>('button[data-action="toggle-edit"]')!.click();
    await el.updateComplete;
    const statusInput = reviewEl.shadowRoot!.querySelector<HTMLInputElement>('input[data-edit-field="status"]')!;
    statusInput.value = 'approved';
    statusInput.dispatchEvent(new Event('input', { bubbles: true }));
    await el.updateComplete;
    reviewEl.shadowRoot!.querySelector<HTMLButtonElement>('button.draft-approve')!.click();
    await wait();
    await el.updateComplete;

    const promoteCall = transport.calls.find((c) => c.method === 'promoteDraft');
    expect(promoteCall?.args[0]).to.equal('d-1');
    expect((promoteCall?.args[1] as { content?: string })?.content).to.include('status: "approved"');
  });

  it('groups captures by provenance.conversation, acts on all eventIds, and reports partial failure honestly', async () => {
    const e1 = makeEvent('e-1', 'Msg 1', 'thread-99', '2026-12-26T10:01:00Z');
    const e2 = makeEvent('e-2', 'Msg 2', 'thread-99', '2026-12-26T10:02:00Z');
    const e3 = makeEvent('e-3', 'Msg 3', 'thread-99', '2026-12-26T10:03:00Z');

    const transport = createUnifiedTransport({
      events: [e1, e2, e3],
      assignImpl: async (id, target) => {
        if (id === 'e-2') throw new Error('server timeout');
        return { event_id: id, instance_page_id: target, status: 'processed' };
      },
    });

    const el = await fixture<EscurelInboxPanel>(html`<escurel-inbox-panel></escurel-inbox-panel>`);
    el.transport = transport;
    await el.refresh();
    await wait();
    await el.updateComplete;

    const root = el.shadowRoot!;
    const rows = root.querySelectorAll('.inbox-row');
    expect(rows).to.have.length(1);
    expect(rows[0]!.textContent).to.include('3');
    expect(rows[0]!.textContent).to.include('Msg 3');

    // Assign via direct path
    const searchInput = root.querySelector<HTMLInputElement>('input[data-spotlight-search]')!;
    searchInput.value = 'markdown/instances/vendor/acme.md';
    searchInput.dispatchEvent(new Event('input', { bubbles: true }));
    await el.updateComplete;
    root.querySelector<HTMLButtonElement>('button[data-assign-direct-btn]')!.click();
    await wait();
    await el.updateComplete;

    const assignedIds = transport.calls
      .filter((c) => c.method === 'assignEvent')
      .map((c) => c.args[0])
      .sort();
    expect(assignedIds).to.deep.equal(['e-1', 'e-2', 'e-3']);
    const text = root.textContent ?? '';
    expect(text).to.include('Assigned 2 of 3; 1 failed');
    expect(text).to.include('server timeout');
  });

  it('supports Review stack (N) batch mode with keyboard shortcuts, 8s Undo bar on active + completion screen, and flushes on disconnect', async () => {
    const d1 = makeDraft('d-1', 'First decision');
    const d2 = makeDraft('d-2', 'Second decision');
    const transport = createUnifiedTransport({ drafts: [d1, d2], events: [] });

    const el = await fixture<EscurelInboxPanel>(html`<escurel-inbox-panel></escurel-inbox-panel>`);
    el.transport = transport;
    await el.refresh();
    await wait();
    await el.updateComplete;

    const root = el.shadowRoot!;
    const stackBtn = root.querySelector<HTMLButtonElement>('button[data-action="review-stack"]')!;
    expect(stackBtn).to.exist;
    expect(stackBtn.textContent).to.include('2');
    stackBtn.click();
    await el.updateComplete;

    expect(root.querySelector('[data-stack-mode]')?.textContent).to.include('1 of 2');
    // Keyboard shortcut A approves d-1 into held queue
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'a' }));
    await el.updateComplete;

    // Not yet committed (held for 8s)
    expect(transport.calls.filter((c) => c.method === 'promoteDraft')).to.have.length(0);
    expect(root.querySelector('[data-undo-bar]')).to.exist;
    expect(root.querySelector('[data-stack-mode]')?.textContent).to.include('2 of 2');

    // Undo via Z shortcut restores d-1
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'z' }));
    await el.updateComplete;
    expect(root.querySelector('[data-stack-mode]')?.textContent).to.include('1 of 2');

    // Approve both via A then R (discard d-2)
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'a' }));
    await el.updateComplete;
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'r' }));
    await el.updateComplete;

    // Completion screen still shows Undo bar for the last decision
    expect(root.querySelector('[data-stack-complete]')).to.exist;
    expect(root.querySelector('[data-undo-bar]')).to.exist;

    // Removing the element triggers disconnectedCallback -> flushNow() commits both held decisions!
    el.remove();
    await wait(30);

    expect(transport.calls.some((c) => c.method === 'promoteDraft' && c.args[0] === 'd-1')).to.equal(true);
    expect(transport.calls.some((c) => c.method === 'discardDraft' && c.args[0] === 'd-2')).to.equal(true);
  });

  it('renders outbox banner only when non-empty, emits escurel-outbox-flush & escurel-quick-capture, and supports initialDraftId', async () => {
    const d1 = makeDraft('d-1', 'Draft One');
    const d2 = makeDraft('d-2', 'Draft Two');
    const transport = createUnifiedTransport({ drafts: [d1, d2], events: [] });

    const el = await fixture<EscurelInboxPanel>(html`
      <escurel-inbox-panel .initialDraftId=${'d-2'}></escurel-inbox-panel>
    `);
    el.transport = transport;
    await el.refresh();
    await wait();
    await el.updateComplete;

    const root = el.shadowRoot!;
    expect(root.querySelector('[data-outbox-banner]')).to.not.exist;
    expect(root.querySelector('escurel-draft-review')?.shadowRoot?.textContent).to.include('Draft Two');

    let captureFired = false;
    el.addEventListener('escurel-quick-capture', () => {
      captureFired = true;
    });
    root.querySelector<HTMLButtonElement>('button[data-action="quick-capture"]')!.click();
    expect(captureFired).to.equal(true);

    let flushFired = false;
    el.addEventListener('escurel-outbox-flush', () => {
      flushFired = true;
    });
    el.outboxItems = [
      {
        event_id: 'out-1',
        title: 'Offline note',
        mime: 'text/plain',
        status: 'failed',
        delivery_state: 'saved_local',
        delivery_label: 'Saved on this phone',
        error: 'Waiting for your computer to reconnect',
      },
    ];
    await el.updateComplete;
    const banner = root.querySelector('[data-outbox-banner]');
    expect(banner).to.exist;
    expect(banner!.classList.contains('needs-attention')).to.equal(false);
    expect(banner!.getAttribute('data-delivery-state')).to.equal('saved_local');
    expect(banner!.textContent).to.include('Offline note');
    expect(banner!.textContent).to.include('Waiting for your computer to reconnect');
    banner!.querySelector<HTMLButtonElement>('button[data-action="retry-outbox"]')!.click();
    expect(flushFired).to.equal(true);

    el.outboxItems = [
      {
        event_id: 'out-2',
        title: 'Big video',
        mime: 'video/mp4',
        status: 'failed',
        delivery_state: 'needs_attention',
        delivery_label: 'Needs attention',
        action_label: 'File too large',
        error: 'This file is too large to send.',
      },
    ];
    await el.updateComplete;
    const warnBanner = root.querySelector('[data-outbox-banner]');
    expect(warnBanner).to.exist;
    expect(warnBanner!.classList.contains('needs-attention')).to.equal(true);
    expect(warnBanner!.getAttribute('data-delivery-state')).to.equal('needs_attention');
    expect(warnBanner!.textContent).to.include('File too large');
  });

  it('surfaces backend issues[].message on { ok: false } draft refusals', async () => {
    const d1 = makeDraft('d-conflict', 'Conflict Draft');
    const transport = createUnifiedTransport({ drafts: [d1], events: [] });
    transport.promoteDraft = async () => ({
      ok: false as unknown as true,
      issues: [{ severity: 'error', code: 'conflict', location: 'draft', message: 'Target changed (CAS conflict)' }],
    });

    const el = await fixture<EscurelInboxPanel>(html`<escurel-inbox-panel .holdMs=${20}></escurel-inbox-panel>`);
    el.transport = transport;
    await el.refresh();
    await wait();
    await el.updateComplete;

    const reviewEl = el.shadowRoot!.querySelector('escurel-draft-review')!;
    reviewEl.shadowRoot!.querySelector<HTMLButtonElement>('button.draft-approve')!.click();
    await wait(60);
    await el.updateComplete;

    expect(el.shadowRoot!.textContent).to.include('Target changed (CAS conflict)');
  });

  it('refuses stack decisions when transport is missing without dropping the draft', async () => {
    const d1 = makeDraft('d-keep', 'Keep Draft');
    const transport = createUnifiedTransport({ drafts: [d1], events: [] });
    const el = await fixture<EscurelInboxPanel>(html`<escurel-inbox-panel></escurel-inbox-panel>`);
    el.transport = transport;
    await el.refresh();
    await wait();
    await el.updateComplete;

    el.shadowRoot!.querySelector<HTMLButtonElement>('button[data-action="review-stack"]')!.click();
    await el.updateComplete;
    el.transport = undefined;
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'a' }));
    await el.updateComplete;

    expect(el.shadowRoot!.querySelector('[data-stack-mode]')?.textContent).to.include('1 of 1');
    expect(el.shadowRoot!.querySelector('[data-stack-complete]')).to.not.exist;
    expect(el.shadowRoot!.textContent).to.include('No transport');
  });

  it('aligns Inbox tab badge and All pill with emitCountsChanged when assigned captures exist', async () => {
    const d1 = makeDraft('d-open', 'Open Draft');
    const unassigned = makeEvent('e-u', 'Needs triage');
    const assigned = { ...makeEvent('e-a', 'Already assigned'), instance_page_id: 'instances/vendor/acme' };
    const transport = createUnifiedTransport({ drafts: [d1], events: [unassigned, assigned] });

    const counts: Array<Record<string, number>> = [];
    const el = await fixture<EscurelInboxPanel>(html`<escurel-inbox-panel .holdMs=${20}></escurel-inbox-panel>`);
    el.addEventListener('escurel-counts-changed', (ev) => {
      counts.push((ev as CustomEvent<Record<string, number>>).detail);
    });
    el.transport = transport;
    await el.refresh();
    await wait();
    await el.updateComplete;

    const last = counts[counts.length - 1]!;
    expect(last).to.deep.include({ inbox: 2, drafts: 1, captures: 1 });
    expect(el.shadowRoot!.querySelector('[data-tab="inbox"]')?.textContent?.trim()).to.equal('Inbox (2)');
    expect(el.shadowRoot!.querySelector('button[data-inbox-filter="all"]')?.textContent).to.include('2 open');
  });

  it('keeps narrow mobile Inbox panes bounded, independently scrollable, and non-overlapping', async () => {
    const events = Array.from({ length: 8 }, (_, idx) =>
      makeEvent(`e-${idx + 1}`, `Capture item ${idx + 1}`, undefined, `2026-12-26T10:0${idx}:00Z`),
    );
    const transport = createUnifiedTransport({ drafts: [], events });

    const wrapper = await fixture<HTMLDivElement>(html`
      <div style="width: 390px; height: 640px; display: flex; flex-direction: column;">
        <escurel-inbox-panel style="width: 100%; height: 100%;"></escurel-inbox-panel>
      </div>
    `);
    const el = wrapper.querySelector<EscurelInboxPanel>('escurel-inbox-panel')!;
    el.transport = transport;
    await el.refresh();
    await wait();
    await el.updateComplete;

    const sheetText = (el.constructor as typeof HTMLElement & { styles: unknown[] }).styles
      .map((s) => String((s as { cssText?: string }).cssText ?? s))
      .join('\n');
    const containerIdx = sheetText.indexOf('@container (max-width: 780px)');
    expect(containerIdx).to.be.greaterThan(-1);
    const narrowBlock = sheetText.slice(containerIdx, containerIdx + 700);
    expect(narrowBlock).to.include('overflow: hidden');
    expect(narrowBlock).to.include('overflow-y: auto');
    expect(narrowBlock).to.include('overflow-x: hidden');
    expect(narrowBlock).to.include('border-bottom: 1px solid var(--escurel-border)');
    expect(narrowBlock).to.include('background: var(--escurel-surface, var(--vscode-editor-background, #fff))');

    const root = el.shadowRoot!;
    const queuePane = root.querySelector<HTMLElement>('.queue-pane')!;
    const detailPane = root.querySelector<HTMLElement>('.detail-pane')!;
    const queueStyle = getComputedStyle(queuePane);
    const detailStyle = getComputedStyle(detailPane);
    expect(queueStyle.overflowY).to.equal('auto');
    expect(queueStyle.overflowX).to.equal('hidden');
    expect(detailStyle.overflowY).to.equal('auto');
    expect(detailStyle.backgroundColor).to.not.equal('rgba(0, 0, 0, 0)');
    expect(queuePane.getBoundingClientRect().bottom).to.be.at.most(
      detailPane.getBoundingClientRect().top + 1,
    );
  });

  it('shows conversation message count/peers and "Dismiss N events" confirm for grouped captures', async () => {
    const e1 = makeEvent('e-1', 'Kickoff question', 'conv-grp', '2026-12-26T10:01:00Z');
    const e2 = makeEvent('e-2', 'Follow-up details', 'conv-grp', '2026-12-26T10:05:00Z');
    const e3 = makeEvent('e-3', 'Final confirmation', 'conv-grp', '2026-12-26T10:09:00Z');
    const transport = createUnifiedTransport({ drafts: [], events: [e1, e2, e3] });

    const el = await fixture<EscurelInboxPanel>(html`<escurel-inbox-panel></escurel-inbox-panel>`);
    el.transport = transport;
    await el.refresh();
    await wait();
    await el.updateComplete;

    const root = el.shadowRoot!;
    const convPanel = root.querySelector('[data-conversation-group]');
    expect(convPanel).to.exist;
    expect(convPanel!.textContent).to.include('3 messages in conversation');
    expect(convPanel!.textContent).to.include('Kickoff question');
    expect(convPanel!.textContent).to.include('Follow-up details');
    expect(convPanel!.textContent).to.include('Final confirmation');

    root.querySelector<HTMLButtonElement>('button[data-action="dismiss-event"]')!.click();
    await el.updateComplete;

    const confirmBtn = root.querySelector<HTMLButtonElement>('button.confirm-yes');
    expect(confirmBtn?.textContent?.trim()).to.equal('Dismiss 3 events');
    expect(root.textContent).to.include('3 events');
  });

  it('syncs detail pane selection when switching All, Approvals, and Captures filter pills', async () => {
    const d1 = makeDraft('d-sync-1', 'Pending approval draft');
    const e1 = makeEvent('e-sync-1', 'Incoming capture event');
    const transport = createUnifiedTransport({ drafts: [d1], events: [e1] });

    const el = await fixture<EscurelInboxPanel>(html`<escurel-inbox-panel></escurel-inbox-panel>`);
    el.transport = transport;
    await el.refresh();
    await wait();
    await el.updateComplete;

    const root = el.shadowRoot!;
    // Initially on All, capture e-sync-1 is selected
    expect(root.querySelector('[data-detail-event-id="e-sync-1"]')).to.exist;

    // Switch All -> Approvals: stale capture must close and draft d-sync-1 opens
    root.querySelector<HTMLButtonElement>('button[data-inbox-filter="approvals"]')!.click();
    await wait();
    await el.updateComplete;
    expect(root.querySelector('[data-detail-event-id]')).to.not.exist;
    expect(root.querySelector('escurel-draft-review')).to.exist;

    // Switch Approvals -> Captures: draft closes and capture e-sync-1 opens
    root.querySelector<HTMLButtonElement>('button[data-inbox-filter="captures"]')!.click();
    await wait();
    await el.updateComplete;
    expect(root.querySelector('escurel-draft-review')).to.not.exist;
    expect(root.querySelector('[data-detail-event-id="e-sync-1"]')).to.exist;

    // With 0 approvals, switching to Approvals clears stale capture and shows empty state
    const emptyApprovalsTransport = createUnifiedTransport({ drafts: [], events: [e1] });
    el.transport = emptyApprovalsTransport;
    await el.refresh();
    await wait();
    await el.updateComplete;
    expect(root.querySelector('[data-detail-event-id="e-sync-1"]')).to.exist;
    root.querySelector<HTMLButtonElement>('button[data-inbox-filter="approvals"]')!.click();
    await el.updateComplete;
    expect(root.querySelector('[data-detail-event-id]')).to.not.exist;
    expect(root.querySelector('escurel-draft-review')).to.not.exist;
    expect(root.querySelector('.detail-pane')?.textContent).to.include('No pending approvals');
  });
});
