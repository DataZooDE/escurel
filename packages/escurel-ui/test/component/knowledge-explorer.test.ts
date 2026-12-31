import { expect, fixture, html } from '@open-wc/testing';
import type { EscurelTransport } from '../../src/transport/types';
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
import '../../src/components/knowledge-explorer/knowledge-explorer';
import type { EscurelKnowledgeExplorer } from '../../src/components/knowledge-explorer/knowledge-explorer';

function createFakeTransport(opts: { includeDrafts?: boolean } = {}): EscurelTransport & {
  calls: Array<{ method: string; args: unknown[] }>;
} {
  const includeDrafts = opts.includeDrafts ?? true;
  const calls: Array<{ method: string; args: unknown[] }> = [];
  const drafts = [...DATAZOO_DRAFTS];

  return {
    calls,
    async whoami() {
      calls.push({ method: 'whoami', args: [] });
      return DATAZOO_WHOAMI;
    },
    async listTools() {
      calls.push({ method: 'listTools', args: [] });
      return includeDrafts
        ? DATAZOO_TOOLS
        : DATAZOO_TOOLS.filter((t) => !t.includes('draft'));
    },
    async listSkills() {
      calls.push({ method: 'listSkills', args: [] });
      return DATAZOO_SKILLS;
    },
    async listInstances(skillId, cursor, filter) {
      calls.push({ method: 'listInstances', args: [skillId, cursor, filter] });
      return { instances: DATAZOO_INSTANCES[skillId] ?? [], next_cursor: null };
    },
    async expand(pageId, full, raw) {
      calls.push({ method: 'expand', args: [pageId, full, raw] });
      const p = DATAZOO_PAGES[pageId];
      if (!p) throw new Error(`Unknown page: ${pageId}`);
      return p;
    },
    async search(query) {
      calls.push({ method: 'search', args: [query] });
      return { hits: DATAZOO_SEARCH_HITS, granularity: 'block' };
    },
    async resolve(wikilink) {
      calls.push({ method: 'resolve', args: [wikilink] });
      const found = DATAZOO_RESOLVE[wikilink];
      if (!found || !found.page_id) {
        return {
          parsed: { skill: null, id: null, anchor: null, version: null, alias: null },
          page: null,
          exists: false,
        };
      }
      const page = DATAZOO_PAGES[found.page_id]?.page ?? null;
      return { parsed: found.parsed, page, exists: Boolean(page) };
    },
    async neighbours(pageId, direction) {
      calls.push({ method: 'neighbours', args: [pageId, direction] });
      const n = DATAZOO_NEIGHBOURS[pageId] ?? { inbound: [], outbound: [] };
      return { page_id: pageId, inbound: n.inbound, outbound: n.outbound };
    },
    async updatePage(pageId, content, baseSha256, autonomy) {
      calls.push({ method: 'updatePage', args: [pageId, content, baseSha256, autonomy] });
      return { ok: true, issues: [], new_version: 'v2' };
    },
    async deletePage(pageId) {
      calls.push({ method: 'deletePage', args: [pageId] });
      return { ok: true };
    },
    async listDrafts() {
      calls.push({ method: 'listDrafts', args: [] });
      return drafts;
    },
    async getDraft(draftId) {
      calls.push({ method: 'getDraft', args: [draftId] });
      const d = drafts.find((x) => x.draft_id === draftId);
      if (!d) throw new Error(`Unknown draft: ${draftId}`);
      return d;
    },
    async promoteDraft(draftId) {
      calls.push({ method: 'promoteDraft', args: [draftId] });
      return { ok: true, new_version: 'v3' };
    },
    async discardDraft(draftId) {
      calls.push({ method: 'discardDraft', args: [draftId] });
      return { ok: true };
    },
  };
}

describe('<escurel-knowledge-explorer>', () => {
  it('renders 3 panes, loads skills tree + pending drafts when capability-gated', async () => {
    const transport = createFakeTransport({ includeDrafts: true });
    const el = await fixture<EscurelKnowledgeExplorer>(
      html`<escurel-knowledge-explorer .transport=${transport} .showDraftsInSidebar=${true}></escurel-knowledge-explorer>`,
    );
    await el.updateComplete;
    await new Promise((r) => setTimeout(r, 20));
    await el.updateComplete;

    expect(el.shadowRoot?.querySelector('.pane-catalogue')).to.exist;
    expect(el.shadowRoot?.querySelector('.pane-document')).to.exist;
    expect(el.shadowRoot?.querySelector('.pane-context')).to.exist;

    // Skills rendered in catalogue
    const text = el.shadowRoot?.textContent ?? '';
    expect(text).to.include('Supplier Risk & Vendor SLA');
    expect(text).to.include('S&OP Forecasting');
    expect(text).to.include('CRM Accounts');
    expect(text).to.include('Pending Drafts');
    expect(el.shadowRoot?.querySelector('escurel-overview')).to.exist;
    expect(el.shadowRoot?.querySelector('.pane-context')?.textContent ?? '').to.not.include(
      'Select a node in a thread',
    );
    expect(el.shadowRoot?.querySelector('[style]')).to.not.exist;
  });

  it('hides Pending Drafts section when list_drafts is absent from tools/list', async () => {
    const transport = createFakeTransport({ includeDrafts: false });
    const el = await fixture<EscurelKnowledgeExplorer>(
      html`<escurel-knowledge-explorer .transport=${transport}></escurel-knowledge-explorer>`,
    );
    await el.updateComplete;
    await new Promise((r) => setTimeout(r, 20));
    await el.updateComplete;

    expect(el.shadowRoot?.textContent ?? '').to.not.include('Pending Drafts');
    expect(transport.calls.some((c) => c.method === 'listDrafts')).to.be.false;
  });

  it('searches via transport.search and opens selected instance with neighbours context', async () => {
    const transport = createFakeTransport();
    const el = await fixture<EscurelKnowledgeExplorer>(
      html`<escurel-knowledge-explorer .transport=${transport}></escurel-knowledge-explorer>`,
    );
    await el.updateComplete;
    await new Promise((r) => setTimeout(r, 20));
    await el.updateComplete;

    const searchInput = el.shadowRoot?.querySelector<HTMLInputElement>('.search-input');
    expect(searchInput).to.exist;
    searchInput!.value = 'Gothenburg';
    searchInput!.dispatchEvent(new Event('input', { bubbles: true, composed: true }));
    await new Promise((r) => setTimeout(r, 280));
    await el.updateComplete;

    expect(transport.calls.some((c) => c.method === 'search' && c.args[0] === 'Gothenburg')).to.be.true;
    const hitBtn = el.shadowRoot?.querySelector<HTMLButtonElement>('.search-hit');
    expect(hitBtn).to.exist;
    hitBtn!.click();
    await new Promise((r) => setTimeout(r, 30));
    await el.updateComplete;

    expect(el.shadowRoot?.querySelector('escurel-page-as-ui')).to.exist;
    expect(transport.calls.some((c) => c.method === 'neighbours')).to.be.true;
    const railText = el.shadowRoot?.querySelector('escurel-run-rail')?.shadowRoot?.textContent ?? '';
    expect(railText).to.include('Q1 2027 EMEA Demand Plan');
  });

  it('toggles Raw Markdown editor and saves with CAS base_sha256', async () => {
    const transport = createFakeTransport();
    const el = await fixture<EscurelKnowledgeExplorer>(
      html`<escurel-knowledge-explorer
        .transport=${transport}
        .initialPageId=${'instances/vendor/nordic-freight'}
      ></escurel-knowledge-explorer>`,
    );
    await new Promise((r) => setTimeout(r, 30));
    await el.updateComplete;

    const toggleBtn = el.shadowRoot?.querySelector<HTMLButtonElement>('.toggle-raw');
    expect(toggleBtn).to.exist;
    toggleBtn!.click();
    await el.updateComplete;

    const editor = el.shadowRoot?.querySelector<HTMLTextAreaElement>('.raw-editor');
    expect(editor).to.exist;
    editor!.value = '# Nordic Freight Updated';
    editor!.dispatchEvent(new Event('input'));
    await el.updateComplete;

    const saveBtn = el.shadowRoot?.querySelector<HTMLButtonElement>('.save-raw');
    expect(saveBtn).to.exist;
    saveBtn!.click();
    await new Promise((r) => setTimeout(r, 30));
    await el.updateComplete;

    const updateCall = transport.calls.find((c) => c.method === 'updatePage');
    expect(updateCall).to.exist;
    expect(updateCall!.args[0]).to.equal('instances/vendor/nordic-freight');
    expect(updateCall!.args[1]).to.equal('# Nordic Freight Updated');
    expect(updateCall!.args[2]).to.equal('sha256-nordic-v1');

    // Verify expand requested raw: true initially and re-expanded after save.
    const expandCalls = transport.calls.filter(
      (c) => c.method === 'expand' && c.args[0] === 'instances/vendor/nordic-freight',
    );
    expect(expandCalls.length).to.equal(2);
    expect(expandCalls[0]!.args[2]).to.equal(true);
    expect(expandCalls[1]!.args[2]).to.equal(true);
  });

  it('wires show-raw event from escurel-page-as-ui into the raw editor', async () => {
    const transport = createFakeTransport();
    const el = await fixture<EscurelKnowledgeExplorer>(
      html`<escurel-knowledge-explorer
        .transport=${transport}
        .initialPageId=${'instances/vendor/nordic-freight'}
      ></escurel-knowledge-explorer>`,
    );
    await new Promise((r) => setTimeout(r, 30));
    await el.updateComplete;

    const pageEl = el.shadowRoot?.querySelector('escurel-page-as-ui');
    expect(pageEl).to.exist;
    pageEl!.dispatchEvent(
      new CustomEvent('escurel-message', {
        detail: { type: 'show-raw' },
        bubbles: true,
        composed: true,
      }),
    );
    await el.updateComplete;
    expect(el.shadowRoot?.querySelector('.raw-editor')).to.exist;
  });

  it('opens held-for-review draft with Approve & Discard actions', async () => {
    const transport = createFakeTransport();
    const el = await fixture<EscurelKnowledgeExplorer>(
      html`<escurel-knowledge-explorer .transport=${transport} .showDraftsInSidebar=${true}></escurel-knowledge-explorer>`,
    );
    await new Promise((r) => setTimeout(r, 30));
    await el.updateComplete;

    const draftBtn = el.shadowRoot?.querySelector<HTMLButtonElement>('.draft-item');
    expect(draftBtn).to.exist;
    draftBtn!.click();
    await new Promise((r) => setTimeout(r, 30));
    await el.updateComplete;

    const reviewEl = el.shadowRoot?.querySelector('escurel-review-preview') as
      | (HTMLElement & { view?: { sections: Array<{ id: string }> } })
      | null;
    expect(reviewEl).to.exist;
    expect(reviewEl!.view?.sections.length).to.be.greaterThan(0);
    expect(el.shadowRoot?.querySelector('[style]')).to.not.exist;
    const draftReview = el.shadowRoot?.querySelector('escurel-draft-review');
    expect(draftReview).to.exist;
    const approveBtn = draftReview?.shadowRoot?.querySelector<HTMLButtonElement>('.draft-approve');
    expect(approveBtn).to.exist;
    approveBtn!.click();
    await new Promise((r) => setTimeout(r, 30));
    await el.updateComplete;

    expect(transport.calls.some((c) => c.method === 'promoteDraft' && c.args[0] === 'draft-nordic-sla-01')).to.be.true;
  });

  it('navigates wikilinks via transport.resolve', async () => {
    const transport = createFakeTransport();
    const el = await fixture<EscurelKnowledgeExplorer>(
      html`<escurel-knowledge-explorer
        .transport=${transport}
        .initialPageId=${'instances/vendor/nordic-freight'}
      ></escurel-knowledge-explorer>`,
    );
    await new Promise((r) => setTimeout(r, 30));
    await el.updateComplete;

    await el.openWikilink('[[sop-plan::q1-2027-emea]]');
    await new Promise((r) => setTimeout(r, 30));
    await el.updateComplete;

    expect(transport.calls.some((c) => c.method === 'resolve' && c.args[0] === '[[sop-plan::q1-2027-emea]]')).to.be.true;
    expect(el.activePageId).to.equal('instances/sop-plan/q1-2027-emea');
  });

  it('collapses internal escurel* system skills and shows only user skill count in header/overview', async () => {
    const base = createFakeTransport();
    const systemSkills = [
      { ...DATAZOO_SKILLS[0]!, id: 'escurel-agent', title: 'Agent Profile' },
      { ...DATAZOO_SKILLS[0]!, id: 'escurel-runtime', title: 'Runtime' },
    ];
    const transport: EscurelTransport = {
      ...base,
      async listSkills() {
        return [...DATAZOO_SKILLS, ...systemSkills];
      },
      async listInstances(skillId) {
        if (skillId.startsWith('escurel-')) return { instances: [], next_cursor: null };
        return base.listInstances(skillId);
      },
    };
    const el = await fixture<EscurelKnowledgeExplorer>(
      html`<escurel-knowledge-explorer .transport=${transport}></escurel-knowledge-explorer>`,
    );
    await new Promise((r) => setTimeout(r, 30));
    await el.updateComplete;

    const brandChip = el.shadowRoot?.querySelector('.brand-row .chip')?.textContent?.trim();
    expect(brandChip).to.equal(String(DATAZOO_SKILLS.length));
    const sysDetails = el.shadowRoot?.querySelector<HTMLDetailsElement>('details.system-skills');
    expect(sysDetails).to.exist;
    expect(sysDetails!.open).to.equal(false);
    expect(sysDetails!.querySelector('summary')?.textContent).to.include('System skills (2)');
  });

  it('toggles the context rail drawer via the rail toggle button', async () => {
    const transport = createFakeTransport();
    const el = await fixture<EscurelKnowledgeExplorer>(
      html`<escurel-knowledge-explorer
        .transport=${transport}
        .initialPageId=${'instances/vendor/nordic-freight'}
      ></escurel-knowledge-explorer>`,
    );
    await new Promise((r) => setTimeout(r, 30));
    await el.updateComplete;

    const toggle = el.shadowRoot?.querySelector<HTMLButtonElement>('button[data-action="toggle-context"]');
    expect(toggle).to.exist;
    expect(toggle!.getAttribute('aria-expanded')).to.equal('false');
    toggle!.click();
    await el.updateComplete;
    expect(toggle!.getAttribute('aria-expanded')).to.equal('true');
    expect(el.shadowRoot?.querySelector('.shell')?.classList.contains('context-open')).to.equal(true);
    const closeBtn = el.shadowRoot
      ?.querySelector('escurel-run-rail')
      ?.shadowRoot?.querySelector<HTMLButtonElement>('button[data-action="close-context"]');
    expect(closeBtn).to.exist;
    closeBtn!.click();
    await el.updateComplete;
    expect(el.shadowRoot?.querySelector('.shell')?.classList.contains('context-open')).to.equal(false);
  });

  it('renders structured diff_draft changes above collapsible raw markdown and refreshes tree after approve', async () => {
    let promoted = false;
    const base = createFakeTransport();
    const transport: EscurelTransport & { calls: Array<{ method: string; args: unknown[] }> } = {
      ...base,
      calls: base.calls,
      async listInstances(skillId) {
        base.calls.push({ method: 'listInstances', args: [skillId] });
        const existing = DATAZOO_INSTANCES[skillId] ?? [];
        if (promoted && skillId === 'vendor') {
          return {
            instances: [
              ...existing,
              {
                page_id: 'instances/vendor/new-approved',
                skill: 'vendor',
                frontmatter: { title: 'New Approved Vendor' },
                at: '2026-12-22T08:00:00Z',
              },
            ],
            next_cursor: null,
          };
        }
        return { instances: existing, next_cursor: null };
      },
      async listDrafts() {
        return promoted ? [] : DATAZOO_DRAFTS;
      },
      async diffDraft(draftId) {
        base.calls.push({ method: 'diffDraft', args: [draftId] });
        return {
          ok: true,
          draft_id: draftId,
          target_page_id: 'instances/vendor/nordic-freight',
          exists: true,
          base_moved: true,
          run_id: 'r1',
          root_event_id: 'e1',
          frontmatter_changes: [{ key: 'sla_pct', from: 98, to: 95 }],
          block_changes: [{ anchor: 'summary', kind: 'replace', preview: 'SLA breached due to storm.' }],
          issues: [],
        };
      },
      async promoteDraft(draftId) {
        promoted = true;
        return base.promoteDraft(draftId);
      },
    };

    const el = await fixture<EscurelKnowledgeExplorer>(
      html`<escurel-knowledge-explorer .transport=${transport} .showDraftsInSidebar=${true}></escurel-knowledge-explorer>`,
    );
    await new Promise((r) => setTimeout(r, 30));
    await el.updateComplete;

    const draftBtn = el.shadowRoot?.querySelector<HTMLButtonElement>('.draft-item');
    draftBtn!.click();
    await new Promise((r) => setTimeout(r, 30));
    await el.updateComplete;

    expect(transport.calls.some((c) => c.method === 'diffDraft')).to.equal(true);
    const reviewRoot = el.shadowRoot?.querySelector('escurel-draft-review')?.shadowRoot;
    const diffText = reviewRoot?.textContent ?? '';
    expect(diffText).to.include('Sla Pct');
    expect(diffText).to.include('98');
    expect(diffText).to.include('95');
    expect(diffText).to.include('SLA breached due to storm.');
    expect(diffText).to.include('Target changed since draft');

    const rawDetails = el.shadowRoot?.querySelector<HTMLDetailsElement>('details.raw-draft-details');
    expect(rawDetails).to.exist;
    expect(rawDetails!.open).to.equal(false);

    const callsBeforeApprove = transport.calls.filter((c) => c.method === 'listInstances').length;
    reviewRoot?.querySelector<HTMLButtonElement>('.draft-approve')!.click();
    await new Promise((r) => setTimeout(r, 50));
    await el.updateComplete;

    const callsAfterApprove = transport.calls.filter((c) => c.method === 'listInstances').length;
    expect(callsAfterApprove).to.be.greaterThan(callsBeforeApprove);
    const vendorRow = Array.from(el.shadowRoot?.querySelectorAll('.skill-row') ?? []).find((b) =>
      b.textContent?.includes('Supplier Risk'),
    );
    expect(vendorRow?.querySelector('.count-badge')?.textContent?.trim()).to.equal(
      String((DATAZOO_INSTANCES.vendor?.length ?? 0) + 1),
    );
  });

  it('hides duplicate Page/Markdown view toggle inside page-as-ui when embedded in Explore', async () => {
    const transport = createFakeTransport();
    const el = await fixture<EscurelKnowledgeExplorer>(
      html`<escurel-knowledge-explorer
        .transport=${transport}
        .initialPageId=${'instances/vendor/nordic-freight'}
      ></escurel-knowledge-explorer>`,
    );
    await new Promise((r) => setTimeout(r, 30));
    await el.updateComplete;

    const pageEl = el.shadowRoot?.querySelector('escurel-page-as-ui');
    expect(pageEl).to.exist;
    expect(pageEl?.shadowRoot?.querySelector('.toggle')).to.not.exist;
    expect(el.shadowRoot?.querySelector('.toggle-raw')?.textContent?.trim()).to.equal('Edit');
  });

  it('confirms inline before deleting an instance and surfaces backend refusal messages', async () => {
    const base = createFakeTransport();
    const deleted: string[] = [];
    let refuse = false;
    const transport: EscurelTransport = {
      ...base,
      async deletePage(pageId) {
        if (refuse) {
          return {
            ok: false as unknown as true,
            issues: [{ message: 'cannot delete: referenced by another record' }],
          };
        }
        deleted.push(pageId);
        return { ok: true };
      },
    };
    const el = await fixture<EscurelKnowledgeExplorer>(
      html`<escurel-knowledge-explorer
        .transport=${transport}
        .initialPageId=${'instances/vendor/nordic-freight'}
      ></escurel-knowledge-explorer>`,
    );
    await new Promise((r) => setTimeout(r, 40));
    await el.updateComplete;

    // 1. Refusal surfaces cleanly as an error banner without deleting.
    refuse = true;
    el.shadowRoot?.querySelector<HTMLButtonElement>('button[data-action="delete-page"]')?.click();
    await el.updateComplete;
    expect(el.shadowRoot?.querySelector('.confirm')).to.exist;
    el.shadowRoot?.querySelector<HTMLButtonElement>('button.confirm-yes')?.click();
    await new Promise((r) => setTimeout(r, 40));
    await el.updateComplete;
    expect(el.shadowRoot?.textContent).to.include('referenced by another record');
    expect(deleted).to.deep.equal([]);

    // 2. Successful delete calls deletePage and shows confirmation.
    refuse = false;
    el.shadowRoot?.querySelector<HTMLButtonElement>('button[data-action="delete-page"]')?.click();
    await el.updateComplete;
    el.shadowRoot?.querySelector<HTMLButtonElement>('button.confirm-yes')?.click();
    await new Promise((r) => setTimeout(r, 50));
    await el.updateComplete;
    expect(deleted).to.deep.equal(['instances/vendor/nordic-freight']);
    expect(el.shadowRoot?.textContent).to.include('Deleted:');
  });

  it('shows progress bar and spinners while loading pages, saving raw markdown, and approving drafts', async () => {
    const base = createFakeTransport();
    let resolveExpand!: (v: Awaited<ReturnType<EscurelTransport['expand']>>) => void;
    let resolveSave!: (v: Awaited<ReturnType<NonNullable<EscurelTransport['updatePage']>>>) => void;
    let resolvePromote!: (v: Awaited<ReturnType<NonNullable<EscurelTransport['promoteDraft']>>>) => void;
    let deferExpand = true;

    const transport: EscurelTransport = {
      ...base,
      async expand(pageId, includeBody, includeLinks, includeBacklinks) {
        if (deferExpand) {
          return new Promise((res) => {
            resolveExpand = res;
          });
        }
        return base.expand(pageId, includeBody, includeLinks, includeBacklinks);
      },
      async updatePage() {
        return new Promise((res) => {
          resolveSave = res;
        });
      },
      async promoteDraft() {
        return new Promise((res) => {
          resolvePromote = res;
        });
      },
    };

    const el = await fixture<EscurelKnowledgeExplorer>(
      html`<escurel-knowledge-explorer .transport=${transport}></escurel-knowledge-explorer>`,
    );
    await new Promise((r) => setTimeout(r, 30));
    await el.updateComplete;

    // 1. Page loading indicator
    const openPromise = el.openPage('instances/vendor/nordic-freight');
    await el.updateComplete;
    const pageLoader = el.shadowRoot?.querySelector('escurel-loading-state[variant="bar"]') as
      | (HTMLElement & { active?: boolean; label?: string })
      | null;
    expect(pageLoader).to.exist;
    expect(pageLoader?.active).to.equal(true);
    expect(pageLoader?.label).to.equal('Loading page…');
    expect(el.shadowRoot?.textContent).to.include('Loading page…');
    deferExpand = false;
    resolveExpand(await base.expand('instances/vendor/nordic-freight', true, true, true));
    await openPromise;
    await el.updateComplete;
    expect(el.shadowRoot?.querySelector('escurel-loading-state[variant="bar"]')).to.not.exist;

    // 2. Saving raw markdown spinner + progress bar
    el.shadowRoot?.querySelector<HTMLButtonElement>('button.toggle-raw')?.click();
    await el.updateComplete;
    const saveBtn = () => el.shadowRoot?.querySelector<HTMLButtonElement>('button[data-action="save-raw"]');
    saveBtn()?.click();
    await el.updateComplete;
    const saveLoader = el.shadowRoot?.querySelector('escurel-loading-state[variant="bar"]') as
      | (HTMLElement & { active?: boolean; label?: string })
      | null;
    expect(saveLoader).to.exist;
    expect(saveLoader?.active).to.equal(true);
    expect(saveLoader?.label).to.equal('Saving changes…');
    expect(saveBtn()?.querySelector('.escurel-spinner')).to.exist;
    expect(saveBtn()?.textContent).to.include('Saving…');
    resolveSave({ ok: true, page_id: 'instances/vendor/nordic-freight', new_version: 'v2', issues: [] });
    await new Promise((r) => setTimeout(r, 40));
    await el.updateComplete;
    expect(el.shadowRoot?.querySelector('escurel-loading-state[variant="bar"]')).to.not.exist;

    // 3. Approving draft spinner + progress bar
    await el.openDraft('draft-nordic-sla-01');
    await new Promise((r) => setTimeout(r, 30));
    await el.updateComplete;
    const approveBtn = () =>
      el.shadowRoot?.querySelector('escurel-draft-review')?.shadowRoot?.querySelector<HTMLButtonElement>('.draft-approve');
    approveBtn()?.click();
    await el.updateComplete;
    expect(el.shadowRoot?.querySelector('.escurel-progress-bar')).to.exist;
    expect(approveBtn()?.textContent).to.include('Approving…');
    expect(approveBtn()?.querySelector('.escurel-spinner')).to.exist;
    resolvePromote({ ok: true });
    await new Promise((r) => setTimeout(r, 40));
    await el.updateComplete;
    expect(el.shadowRoot?.querySelector('.escurel-progress-bar')).to.not.exist;
  });

  it('uses single-column master-detail layout at 390×844 with Back button and zero horizontal clipping', async () => {
    const transport = createFakeTransport({ includeDrafts: true });
    const wrapper = await fixture<HTMLDivElement>(
      html`<div style="width: 390px; height: 844px; overflow: hidden;">
        <escurel-knowledge-explorer
          .transport=${transport}
          .showDraftsInSidebar=${true}
        ></escurel-knowledge-explorer>
      </div>`,
    );
    const el = wrapper.querySelector('escurel-knowledge-explorer') as EscurelKnowledgeExplorer;
    await new Promise((r) => setTimeout(r, 40));
    await el.updateComplete;

    const shell = () => el.shadowRoot!.querySelector('.shell') as HTMLElement;
    const catalogue = () => el.shadowRoot!.querySelector('.pane-catalogue') as HTMLElement;
    const docPane = () => el.shadowRoot!.querySelector('.pane-document') as HTMLElement;
    const contextPane = () => el.shadowRoot!.querySelector('.pane-context') as HTMLElement;

    // Default narrow view shows catalogue list full-width, hides document & context rail.
    expect(getComputedStyle(catalogue()).display).to.not.equal('none');
    expect(getComputedStyle(docPane()).display).to.equal('none');
    expect(getComputedStyle(contextPane()).display).to.equal('none');
    expect(catalogue().getBoundingClientRect().width).to.be.closeTo(390, 2);
    expect(shell().scrollWidth).to.be.at.most(390);

    // Expand a skill and tap a record -> switches to full-width document pane with Back button.
    const skillBtn = Array.from(catalogue().querySelectorAll<HTMLButtonElement>('button.skill-row')).find((b) =>
      b.textContent?.includes('Supplier Risk & Vendor SLA'),
    );
    expect(skillBtn).to.exist;
    skillBtn!.click();
    await new Promise((r) => setTimeout(r, 30));
    await el.updateComplete;

    // Clicking skill opens skill detail pane with Back button; go back and open an instance record.
    expect(getComputedStyle(docPane()).display).to.not.equal('none');
    expect(getComputedStyle(catalogue()).display).to.equal('none');
    expect(docPane().getBoundingClientRect().width).to.be.closeTo(390, 2);
    expect(getComputedStyle(contextPane()).display).to.equal('none');

    const skillBack = docPane().querySelector<HTMLButtonElement>('button[data-action="mobile-back"]');
    expect(skillBack).to.exist;
    expect(skillBack!.textContent).to.include('Back');
    expect(getComputedStyle(skillBack!).display).to.not.equal('none');
    skillBack!.click();
    await el.updateComplete;

    expect(getComputedStyle(catalogue()).display).to.not.equal('none');
    expect(getComputedStyle(docPane()).display).to.equal('none');

    const instBtn = Array.from(catalogue().querySelectorAll<HTMLButtonElement>('button.instance-row'))[0];
    expect(instBtn).to.exist;
    instBtn!.click();
    await new Promise((r) => setTimeout(r, 50));
    await el.updateComplete;

    expect(getComputedStyle(catalogue()).display).to.equal('none');
    expect(getComputedStyle(docPane()).display).to.not.equal('none');
    expect(docPane().getBoundingClientRect().width).to.be.closeTo(390, 2);
    expect(shell().scrollWidth).to.be.at.most(390);
    expect(docPane().scrollWidth).to.be.at.most(390);

    const toolbar = docPane().querySelector('.doc-toolbar') as HTMLElement;
    expect(toolbar).to.exist;
    expect(toolbar.scrollWidth).to.be.at.most(toolbar.clientWidth + 1);

    // Toggling context rail opens it as an overlay sheet, not a squeezed column.
    docPane().querySelector<HTMLButtonElement>('button[data-action="toggle-context"]')?.click();
    await el.updateComplete;
    expect(getComputedStyle(contextPane()).display).to.not.equal('none');
    expect(getComputedStyle(contextPane()).position).to.equal('absolute');

    // Back returns to catalogue and closes overlay rail.
    const pageBack = docPane().querySelector<HTMLButtonElement>('button[data-action="mobile-back"]');
    expect(pageBack).to.exist;
    pageBack!.click();
    await el.updateComplete;
    expect(getComputedStyle(catalogue()).display).to.not.equal('none');
    expect(getComputedStyle(docPane()).display).to.equal('none');
    expect(getComputedStyle(contextPane()).display).to.equal('none');
  });

  it('supports compactMobile property in wide containers including draft view', async () => {
    const transport = createFakeTransport({ includeDrafts: true });
    const wrapper = await fixture<HTMLDivElement>(
      html`<div style="width: 1120px; height: 844px;">
        <escurel-knowledge-explorer
          .transport=${transport}
          .showDraftsInSidebar=${true}
          .compactMobile=${true}
        ></escurel-knowledge-explorer>
      </div>`,
    );
    const el = wrapper.querySelector('escurel-knowledge-explorer') as EscurelKnowledgeExplorer;
    await new Promise((r) => setTimeout(r, 40));
    await el.updateComplete;

    const catalogue = () => el.shadowRoot!.querySelector('.pane-catalogue') as HTMLElement;
    const docPane = () => el.shadowRoot!.querySelector('.pane-document') as HTMLElement;
    const contextPane = () => el.shadowRoot!.querySelector('.pane-context') as HTMLElement;

    expect(getComputedStyle(catalogue()).display).to.not.equal('none');
    expect(getComputedStyle(docPane()).display).to.equal('none');
    expect(getComputedStyle(contextPane()).display).to.equal('none');

    await el.openDraft('draft-nordic-sla-01');
    await new Promise((r) => setTimeout(r, 40));
    await el.updateComplete;

    expect(getComputedStyle(catalogue()).display).to.equal('none');
    expect(getComputedStyle(docPane()).display).to.not.equal('none');
    expect(getComputedStyle(contextPane()).display).to.equal('none');

    const backBtn = docPane().querySelector<HTMLButtonElement>('button[data-action="mobile-back"]');
    expect(backBtn).to.exist;
    expect(getComputedStyle(backBtn!).display).to.not.equal('none');
    backBtn!.click();
    await el.updateComplete;

    expect(getComputedStyle(catalogue()).display).to.not.equal('none');
    expect(getComputedStyle(docPane()).display).to.equal('none');
  });
});
