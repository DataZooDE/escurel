import { expect } from '@open-wc/testing';

type Rpc = { id?: number; method?: string; params?: { name?: string; arguments?: Record<string, unknown> }; result?: unknown };

/** Hosts one BUILT app in an iframe the way an MCP host does: real postMessage, real document. */
async function host(name: string, tools: Record<string, (args: Record<string, unknown>) => unknown> = {}) {
  const frame = document.createElement('iframe');
  const received: Rpc[] = [];
  let ready!: () => void;
  const initialized = new Promise<void>((r) => (ready = r));
  const post = (msg: object) => frame.contentWindow!.postMessage({ jsonrpc: '2.0', ...msg }, '*');
  const onMessage = (e: MessageEvent<Rpc>) => {
    if (e.source !== frame.contentWindow) return;
    received.push(e.data);
    const { id, method, params } = e.data;
    if (method === 'ui/notifications/initialized') ready();
    if (id === undefined || !method) return;
    if (method === 'ui/initialize') return post({ id, result: {} });
    const tool = tools[params?.name ?? ''];
    post({ id, result: tool ? { structuredContent: tool(params!.arguments ?? {}) } : { isError: true, content: [{ type: 'text', text: `no ${params?.name ?? method}` }] } });
  };
  window.addEventListener('message', onMessage);
  frame.src = `/dist/mcp-apps/${name}.html`;
  document.body.append(frame);
  await initialized;
  const settle = () => new Promise((r) => setTimeout(r, 80));
  await settle();
  return {
    doc: () => frame.contentDocument!,
    received,
    settle,
    post,
    result: async (params: object) => {
      post({ method: 'ui/notifications/tool-result', params });
      await settle();
    },
    done: () => {
      window.removeEventListener('message', onMessage);
      frame.remove();
    },
  };
}

const failed = { isError: true, content: [{ type: 'text', text: 'page not found' }] };

describe('built MCP Apps in a host (UI-13, UI-17, UI-18)', () => {
  for (const [name, tag] of [['page', 'escurel-page-as-ui'], ['skill', 'escurel-skill-page'], ['run', 'escurel-runs-panel'], ['explorer', 'escurel-knowledge-explorer']] as const)
    it(`${name} shows a failed tool result instead of loading for ever`, async () => {
      const h = await host(name);
      await h.result(failed);
      expect(h.doc().querySelector(tag)!.shadowRoot!.textContent).to.include('page not found');
      h.done();
    });

  it('run opens the run its tool result names', async () => {
    const asked: unknown[] = [];
    const h = await host('run', { list_events: (a) => (asked.push(a.run_id), { events: [], has_more: false }) });
    await h.result({ content: [], structuredContent: { run_id: 'r-42' } });
    expect(asked).to.include('r-42');
    h.done();
  });

  it('page follows a wikilink and offers no action it cannot perform', async () => {
    const page = (id: string, body: string) => ({
      page: { page_id: id, skill: 'sku', slug: id, page_kind: 'instance' },
      frontmatter: { title: id },
      body,
    });
    const h = await host('page', {
      list_skills: () => ({ skills: [] }),
      resolve: () => ({ parsed: {}, exists: true, page: { page_id: 'second' } }),
      expand: (a) => page(String(a.page_id), 'There'),
    });
    await h.result({ content: [], structuredContent: page('first', 'See [[sku::second]].') });
    const root = h.doc().querySelector('escurel-page-as-ui')!.shadowRoot!;
    expect(root.querySelectorAll('.show-runs, .skill-link, .toggle')).to.have.length(0);
    root.querySelector<HTMLButtonElement>('.wikilink')!.click();
    await h.settle();
    expect(root.querySelector('h1')!.textContent).to.equal('second');
    h.done();
  });

  it('review sends one approval, asks before discarding, and is usable for the next draft', async () => {
    const sent: string[] = [];
    const draft = (id: string) => ({ draft_id: id, target_page_id: 'p', content: '# T', author: 'a', status: 'open', reason: null, base_sha256: null });
    const h = await host('review', {
      promote_draft: (a) => (sent.push(`promote ${a.draft_id}`), { ok: true }),
      discard_draft: (a) => (sent.push(`discard ${a.draft_id}`), { ok: true }),
    });
    await h.result({ content: [], structuredContent: draft('d1') });
    expect(h.doc().body.textContent).to.include('no diff_draft');
    const [approve, discard] = [...h.doc().querySelectorAll('button')] as HTMLButtonElement[];
    approve!.click();
    approve!.click();
    await h.settle();
    expect(sent).to.deep.equal(['promote d1']);
    await h.result({ content: [], structuredContent: draft('d2') });
    expect(approve!.disabled).to.equal(false);
    discard!.click();
    await h.settle();
    expect(sent).to.have.length(1);
    discard!.click();
    await h.settle();
    expect(sent.at(-1)).to.equal('discard d2');
    h.done();
  });

  it('answers a teardown request', async () => {
    const h = await host('inbox');
    h.post({ id: 'bye', method: 'ui/resource-teardown', params: {} });
    await h.settle();
    expect(h.received.at(-1)).to.deep.include({ id: 'bye', result: {} });
    h.done();
  });
});
