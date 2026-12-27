import { expect, fixture, html } from '@open-wc/testing';
import '../../src/components/knowledge-explorer/knowledge-explorer';
import type { EscurelKnowledgeExplorer } from '../../src/components/knowledge-explorer/knowledge-explorer';
import type { EscurelTransport } from '../../src/transport';
import type { Draft } from '../../src/shared/types';
import { DATAZOO_SKILLS } from '../fixtures/datazoo';

const SKU = { ...DATAZOO_SKILLS[0]!, id: 'sku', title: 'SKU', autonomy: 'auto' as const };
const ICE_TEA = 'markdown/instances/sku/s02-ice-tea.md';
const COLA = 'markdown/instances/sku/s01-cola.md';

const page = (id: string, title: string, extra: Record<string, unknown> = {}) => ({
  page: { page_id: id, skill: 'sku', slug: id.split('/').pop()!.replace('.md', ''), page_kind: 'instance' },
  frontmatter: { title, supplier: '[[supplier::alpine-beverages]]', sites: ['Ulm', 'Graz'], ...extra },
  body: `Body of ${title}`,
  content: `Raw of ${title}`,
  content_sha256: 'a'.repeat(64),
});

const draft = (id: string, title: string, over: Partial<Draft> = {}): Draft => ({
  draft_id: id,
  target_page_id: ICE_TEA,
  content: `---\ntitle: ${title}\n---\nBody`,
  content_sha256: 'b'.repeat(64),
  base_sha256: 'a'.repeat(64),
  author: 'agent:buyer',
  event_id: null,
  status: 'open',
  reason: null,
  decided_by: null,
  created_at: '2026-12-22T08:00:00Z',
  changeset_id: null,
  base_version: null,
  run_id: null,
  root_event_id: null,
  ...over,
});

function make(over: Record<string, unknown> = {}) {
  const calls: string[] = [];
  const transport = {
    listTools: async () => ['list_drafts'],
    listSkills: async () => [SKU],
    listInstances: async () => ({
      instances: [
        { page_id: ICE_TEA, skill: 'sku', frontmatter: { title: 'Ice tea 1.5 l' }, at: '' },
        { page_id: COLA, skill: 'sku', frontmatter: { title: 'Cola' }, at: '' },
      ],
      next_cursor: null,
    }),
    listDrafts: async () => [
      draft('01DRAFTONE', 'Order 200 cases'),
      draft('01DRAFTTWO', 'Order 90 cases', { base_sha256: null, target_page_id: 'markdown/instances/sku/new.md' }),
    ],
    getDraft: async (id: string) => draft(id, 'Order 200 cases'),
    diffDraft: async () => ({
      exists: true,
      base_moved: false,
      frontmatter_changes: [],
      block_changes: [{ anchor: 'body', kind: 'insert', preview: 'x'.repeat(280) }],
    }),
    expand: async (id: string) => page(id, id === COLA ? 'Cola' : 'Ice tea 1.5 l'),
    neighbours: async (id: string) => ({
      page_id: id,
      inbound: [],
      outbound: id === COLA ? [{ page_id: 's02-ice-tea', skill: 'sku', direction: 'outbound' }] : [],
    }),
    resolve: async (w: string) => {
      calls.push(`resolve ${w}`);
      return { parsed: {}, exists: true, page: { page_id: ICE_TEA } };
    },
    promoteDraft: async (id: string) => {
      calls.push(`promote ${id}`);
      await new Promise((r) => setTimeout(r, 10));
      return { ok: true };
    },
    discardDraft: async (id: string) => {
      calls.push(`discard ${id}`);
      return { ok: true };
    },
    ...over,
  } as unknown as EscurelTransport;
  return { transport, calls };
}

const settle = async (el: EscurelKnowledgeExplorer) => {
  await new Promise((r) => setTimeout(r, 40));
  await el.updateComplete;
};

async function mount(over: Record<string, unknown> = {}, width?: string) {
  const t = make(over);
  const el = await fixture<EscurelKnowledgeExplorer>(
    html`<escurel-knowledge-explorer .transport=${t.transport}></escurel-knowledge-explorer>`,
  );
  if (width) el.style.width = width;
  await settle(el);
  const root = el.shadowRoot!;
  return { el, root, ...t, text: () => root.textContent!.replace(/\s+/g, ' ') };
}

describe('<escurel-knowledge-explorer> navigation (UI-14, UI-16)', () => {
  it('titles an outbound slug link and opens it through resolve', async () => {
    const { el, root, calls } = await mount();
    await el.openPage(COLA);
    await settle(el);
    const railRoot = root.querySelector('escurel-run-rail')!.shadowRoot!;
    const link = [...railRoot.querySelectorAll<HTMLButtonElement>('.edge-link')][0]!;
    expect(link.textContent).to.include('Ice tea 1.5 l');
    link.click();
    await settle(el);
    expect(calls).to.include('resolve [[sku::s02-ice-tea]]');
    expect(root.querySelector('.doc-path')!.getAttribute('title')).to.equal(ICE_TEA);
  });

  it('never lets a slow page replace the one opened after it', async () => {
    let release!: () => void;
    const { el, root } = await mount({
      expand: (id: string) =>
        id === COLA
          ? new Promise((r) => (release = () => r(page(COLA, 'Cola'))))
          : Promise.resolve(page(ICE_TEA, 'Ice tea 1.5 l')),
    });
    void el.openPage(COLA);
    await el.openPage(ICE_TEA);
    release();
    await settle(el);
    const shown = root.querySelector('escurel-page-as-ui') as unknown as { model: { title: string } };
    expect(shown.model.title).to.equal('Ice tea 1.5 l');
  });

  it('shows no earlier content and nothing to edit when a page fails to load', async () => {
    const { el, root, text } = await mount({
      expand: async (id: string) => {
        if (id === COLA) throw new Error('page is gone');
        return page(id, 'Ice tea 1.5 l');
      },
    });
    await el.openPage(ICE_TEA);
    await el.openPage(COLA);
    await settle(el);
    expect(text()).to.include('page is gone');
    expect(Boolean(root.querySelector('escurel-page-as-ui'))).to.equal(false);
    expect(Boolean(root.querySelector('.toggle-raw'))).to.equal(false);
  });

  it('clears the page context when going home', async () => {
    const { el, root } = await mount();
    await el.openPage(ICE_TEA);
    await settle(el);
    root.querySelector<HTMLButtonElement>('.home-btn')!.click();
    await settle(el);
    expect(Boolean(root.querySelector('escurel-details'))).to.equal(false);
    const railRoot = root.querySelector('escurel-run-rail')!.shadowRoot!;
    expect(railRoot.textContent).to.include('INFO');
    expect(railRoot.textContent).to.include('Skills');
  });
});

describe('<escurel-knowledge-explorer> draft decisions (UI-15, UI-17, UI-34)', () => {
  it('tells drafts apart by proposed title and new/update', async () => {
    const { el, root } = await mount();
    el.showDraftsInSidebar = true;
    await el.updateComplete;
    const names = [...root.querySelectorAll('.draft-item')].map((b) => b.textContent!.replace(/\s+/g, ' ').trim());
    expect(names[0]).to.include('Order 200 cases').and.include('Update');
    expect(names[1]).to.include('Order 90 cases').and.include('New');
  });

  it('says a preview is shortened and opens the full text', async () => {
    const { el, root, text } = await mount();
    await el.openDraft('01DRAFTONE');
    await settle(el);
    expect(text()).to.include('Preview shortened');
    expect(root.querySelector<HTMLDetailsElement>('.raw-draft-details')!.open).to.equal(true);
  });

  it('sends one approval for a double click and names the draft, not its id', async () => {
    const { el, root, calls, text } = await mount();
    await el.openDraft('01DRAFTONE');
    await settle(el);
    const reviewRoot = root.querySelector('escurel-draft-review')!.shadowRoot!;
    const approve = reviewRoot.querySelector<HTMLButtonElement>('.draft-approve')!;
    approve.click();
    approve.click();
    await settle(el);
    expect(calls).to.deep.equal(['promote 01DRAFTONE']);
    expect(text()).to.include('Approved: Order 200 cases');
    expect(root.querySelector('[role="status"]')!.textContent).to.not.include('01DRAFTONE');
  });

  it('asks before it discards', async () => {
    const { el, root, calls } = await mount();
    await el.openDraft('01DRAFTONE');
    await settle(el);
    const reviewRoot = root.querySelector('escurel-draft-review')!.shadowRoot!;
    reviewRoot.querySelector<HTMLButtonElement>('.draft-discard')!.click();
    await settle(el);
    expect(calls).to.deep.equal([]);
    root.querySelector<HTMLButtonElement>('.confirm-yes')!.click();
    await settle(el);
    expect(calls).to.deep.equal(['discard 01DRAFTONE']);
  });

  it('says so when the changes could not be loaded', async () => {
    const { el, root } = await mount({ diffDraft: async () => Promise.reject(new Error('diff timed out')) });
    await el.openDraft('01DRAFTONE');
    await settle(el);
    const reviewText = root.querySelector('escurel-draft-review')?.shadowRoot?.textContent ?? '';
    expect(reviewText).to.include('diff timed out');
  });
});

describe('<escurel-knowledge-explorer> host fit and layout (UI-13, UI-22, UI-25, UI-26, UI-35)', () => {
  const pageRoot = (root: ShadowRoot) => root.querySelector('escurel-page-as-ui')!.shadowRoot!;

  it('offers only what this host can do', async () => {
    const { el, root } = await mount();
    expect(Boolean(root.querySelector('escurel-overview')!.shadowRoot!.querySelector('.focus-toggle'))).to.equal(false);
    await el.openPage(ICE_TEA);
    await settle(el);
    const railRoot = () => root.querySelector('escurel-run-rail')!.shadowRoot!;
    expect(Boolean(pageRoot(root).querySelector('.show-runs'))).to.equal(false);
    expect(Boolean(railRoot().querySelector('[data-action="show-all-runs"]'))).to.equal(false);
    expect(Boolean(root.querySelector('escurel-details'))).to.equal(false);

    el.hostCapabilities = ['show-runs'];
    await settle(el);
    let shown = '';
    el.addEventListener('escurel-show-runs', (e) => (shown = (e as CustomEvent<{ pageId: string }>).detail.pageId));
    railRoot().querySelector<HTMLButtonElement>('[data-action="show-all-runs"]')!.click();
    expect(shown).to.equal(ICE_TEA);
  });

  it('shows the calm Auto-updated gate chip on a page that needs no review', async () => {
    const { el, root } = await mount();
    await el.openPage(ICE_TEA);
    await settle(el);
    const gate = pageRoot(root).querySelector('.gate')!.textContent!;
    expect(gate).to.include('Auto-updated');
    expect(gate).to.not.include('draft');
  });

  it('keeps the file name readable in a 672px document', async () => {
    const { el, root } = await mount({}, '672px');
    await el.openPage('markdown/instances/sku/s02-ice-tea.md');
    await settle(el);
    const path = root.querySelector<HTMLElement>('.doc-path')!;
    expect(path.getBoundingClientRect().width).to.be.at.least(120);
    expect(path.textContent!.trim()).to.include('s02-ice-tea');
  });

  it('docks the run/info rail open by default at 1220px and remembers manual collapse', async () => {
    try {
      localStorage.removeItem('escurel:explorer-rail-open');
    } catch {
      // ignore
    }
    const { el, root } = await mount({}, '1220px');
    await el.openPage(ICE_TEA);
    await settle(el);
    const shell = root.querySelector<HTMLElement>('.shell')!;
    expect(shell.classList.contains('context-open')).to.equal(true);
    const railRoot = root.querySelector('escurel-run-rail')!.shadowRoot!;
    expect(railRoot.textContent).to.include('ABOUT');
    root.querySelector<HTMLButtonElement>('button[data-action="toggle-context"]')!.click();
    await settle(el);
    expect(shell.classList.contains('context-open')).to.equal(false);
    // Persisted collapse stays closed across page navigation at >= 1040px.
    await el.openPage(COLA);
    await settle(el);
    expect(shell.classList.contains('context-open')).to.equal(false);
    try {
      localStorage.removeItem('escurel:explorer-rail-open');
    } catch {
      // ignore
    }
  });

  it('picks up new drafts live but leaves an edited page alone', async () => {
    let drafts = [draft('01DRAFTONE', 'Order 200 cases')];
    const { el, root } = await mount({ listDrafts: async () => drafts });
    el.showDraftsInSidebar = true;
    await el.updateComplete;
    drafts = [...drafts, draft('01DRAFTTWO', 'Order 90 cases')];
    await el.refreshLive();
    await settle(el);
    expect(root.querySelectorAll('.draft-item')).to.have.length(2);

    await el.openPage(ICE_TEA);
    await settle(el);
    root.querySelector<HTMLButtonElement>('.toggle-raw')!.click();
    await settle(el);
    const editor = root.querySelector<HTMLTextAreaElement>('.raw-editor')!;
    editor.value = 'my edit';
    editor.dispatchEvent(new Event('input'));
    drafts = [];
    await el.refreshLive();
    await settle(el);
    expect(root.querySelectorAll('.draft-item')).to.have.length(2);
    expect(root.querySelector<HTMLTextAreaElement>('.raw-editor')!.value).to.equal('my edit');
  });

  it('shows a dash, not zero, for a list it could not load', async () => {
    const { root } = await mount({ listInstances: async () => Promise.reject(new Error('no')) });
    expect(root.querySelector('.skill-row .count-badge')!.textContent!.trim()).to.equal('—');
  });
});
