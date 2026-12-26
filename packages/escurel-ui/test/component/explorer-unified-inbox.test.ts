import { expect, fixture, html } from '@open-wc/testing';
import '../../src/components/knowledge-explorer/knowledge-explorer';
import type { EscurelKnowledgeExplorer } from '../../src/components/knowledge-explorer/knowledge-explorer';
import type { EscurelTransport } from '../../src/transport/types';
import { DATAZOO_DRAFTS, DATAZOO_INSTANCES, DATAZOO_PAGES, DATAZOO_SKILLS, DATAZOO_TOOLS } from '../fixtures/datazoo';

function makeExplorerTransport(): EscurelTransport {
  return {
    whoami: async () => ({ subject: 'joachim', is_admin: true }),
    listTools: async () => DATAZOO_TOOLS,
    listSkills: async () => DATAZOO_SKILLS,
    listInstances: async (skillId) => ({ instances: DATAZOO_INSTANCES[skillId] ?? [], next_cursor: null }),
    expand: async (pageId) => DATAZOO_PAGES[pageId]!,
    search: async () => ({ hits: [], granularity: 'block' }),
    resolve: async (wl) => ({
      parsed: { skill: null, id: null, anchor: null, version: null, alias: null },
      page: wl.includes('q1-2027-emea') ? DATAZOO_PAGES['instances/sop-plan/q1-2027-emea']!.page : null,
      exists: wl.includes('q1-2027-emea'),
    }),
    neighbours: async (pageId) => ({
      page_id: pageId,
      inbound: [
        { page_id: 'instances/sop-plan/q1-2027-emea', skill: 'sop-plan', direction: 'inbound' },
      ],
      outbound: [
        { page_id: 'instances/vendor/nordic-freight', skill: 'vendor', direction: 'outbound' },
        { page_id: 'instances/account/acme', skill: 'account', direction: 'outbound' },
        { page_id: 'instances/vendor/alpine', skill: 'vendor', direction: 'outbound' },
      ],
    }),
    updatePage: async () => ({ ok: true, issues: [] }),
    deletePage: async () => ({ ok: true }),
    listDrafts: async () => [
      { ...DATAZOO_DRAFTS[0]!, draft_id: 'd-nordic', target_page_id: 'instances/vendor/nordic-freight' },
    ],
    getDraft: async () => DATAZOO_DRAFTS[0]!,
    promoteDraft: async () => ({ ok: true }),
    discardDraft: async () => ({ ok: true }),
  };
}

describe('<escurel-knowledge-explorer> Phase 1 cleanup & Connections', () => {
  it('hides Pending Drafts sidebar list by default (showDraftsInSidebar = false) and emits drafts count', async () => {
    const counts: Array<Record<string, number>> = [];
    const el = await fixture<EscurelKnowledgeExplorer>(html`
      <escurel-knowledge-explorer></escurel-knowledge-explorer>
    `);
    el.addEventListener('escurel-counts-changed', (e) => counts.push((e as CustomEvent).detail));
    el.transport = makeExplorerTransport();
    await new Promise((r) => setTimeout(r, 40));
    await el.updateComplete;

    expect(el.showDraftsInSidebar).to.equal(false);
    expect(el.shadowRoot!.querySelector('.drafts-section')).to.not.exist;
    expect(el.shadowRoot!.textContent).to.not.include('Pending Drafts');
    expect(counts[counts.length - 1]).to.deep.include({ drafts: 1 });
  });

  it('shows slim contextual draft banner for the active page and emits escurel-open-inbox-draft', async () => {
    const el = await fixture<EscurelKnowledgeExplorer>(html`
      <escurel-knowledge-explorer .transport=${makeExplorerTransport()} .initialPageId=${'instances/vendor/nordic-freight'}></escurel-knowledge-explorer>
    `);
    await new Promise((r) => setTimeout(r, 50));
    await el.updateComplete;

    const opened: Array<{ draftId: string }> = [];
    el.addEventListener('escurel-open-inbox-draft', (e) => opened.push((e as CustomEvent).detail));

    const banner = el.shadowRoot!.querySelector('[data-page-draft-banner]');
    expect(banner).to.exist;
    expect(banner!.textContent).to.include('1 pending draft for this page');
    expect(banner!.textContent).to.include('Review in Inbox');

    banner!.querySelector<HTMLButtonElement>('button')!.click();
    expect(opened).to.deep.equal([{ draftId: 'd-nordic' }]);
  });

  it('renders grouped Connections section sorted by skill count desc and opens clicked page', async () => {
    const el = await fixture<EscurelKnowledgeExplorer>(html`
      <escurel-knowledge-explorer .transport=${makeExplorerTransport()} .initialPageId=${'instances/vendor/nordic-freight'}></escurel-knowledge-explorer>
    `);
    await new Promise((r) => setTimeout(r, 50));
    await el.updateComplete;

    const section = el.shadowRoot!.querySelector('[data-connections-section]');
    expect(section).to.exist;
    const groups = [...section!.querySelectorAll('[data-connection-skill]')].map((g) => ({
      skill: g.getAttribute('data-connection-skill'),
      text: g.textContent,
    }));
    // vendor has 2 edges, account and sop-plan have 1 each -> vendor comes first
    expect(groups[0]?.skill).to.equal('vendor');
    expect(groups[0]?.text).to.include('2');

    const sopBtn = section!.querySelector<HTMLButtonElement>('button[data-connection-page="instances/sop-plan/q1-2027-emea"]');
    expect(sopBtn).to.exist;
    sopBtn!.click();
    await new Promise((r) => setTimeout(r, 50));
    await el.updateComplete;
    expect(el.activePageId).to.equal('instances/sop-plan/q1-2027-emea');
  });
});
