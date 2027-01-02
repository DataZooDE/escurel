import { expect } from '@open-wc/testing';

type Rpc = { id?: number; method?: string; params?: { name?: string; arguments?: Record<string, unknown> }; result?: unknown };

/** Hosts one BUILT app in an iframe the way an MCP host does: real postMessage, real document. */
async function host(
  name: string,
  tools: Record<string, (args: Record<string, unknown>) => unknown> = {},
  options: { hostContext?: Record<string, unknown>; width?: number; height?: number; initialPrefersDark?: boolean } = {},
) {
  const frame = document.createElement('iframe');
  if (options.width) frame.style.width = `${options.width}px`;
  if (options.height) frame.style.height = `${options.height}px`;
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
    if (method === 'ui/initialize') return post({ id, result: options.hostContext ? { hostContext: options.hostContext } : {} });
    const tool = tools[params?.name ?? ''];
    if (!tool) {
      return post({ id, result: { isError: true, content: [{ type: 'text', text: `no ${params?.name ?? method}` }] } });
    }
    const maybe = tool(params!.arguments ?? {});
    Promise.resolve(maybe).then(
      (value) => {
        if (value && typeof value === 'object' && '__isError' in (value as Record<string, unknown>)) {
          const msg = String((value as { message?: unknown }).message ?? 'error');
          post({ id, result: { isError: true, content: [{ type: 'text', text: msg }] } });
        } else {
          post({ id, result: { structuredContent: value } });
        }
      },
      (err) => {
        post({ id, result: { isError: true, content: [{ type: 'text', text: err instanceof Error ? err.message : String(err) }] } });
      },
    );
  };
  window.addEventListener('message', onMessage);
  if (options.initialPrefersDark !== undefined) {
    const rawHtml = await fetch(`/dist/mcp-apps/${name}.html`).then((r) => r.text());
    const shim = `<base href="/dist/mcp-apps/"><script>
      (function () {
        var dark = ${JSON.stringify(options.initialPrefersDark)};
        var listeners = [];
        var mql = {
          get matches() { return dark; },
          media: '(prefers-color-scheme: dark)',
          addEventListener: function (ev, fn) { if (ev === 'change') listeners.push(fn); },
          removeEventListener: function (ev, fn) { if (ev === 'change') listeners = listeners.filter(function (f) { return f !== fn; }); },
          addListener: function (fn) { listeners.push(fn); },
          removeListener: function (fn) { listeners = listeners.filter(function (f) { return f !== fn; }); },
        };
        window.matchMedia = function () { return mql; };
        window.__setOsDark = function (next) {
          dark = !!next;
          var ev = { matches: dark, media: mql.media };
          listeners.slice().forEach(function (fn) { fn(ev); });
        };
      })();
    </script>`;
    frame.srcdoc = rawHtml.replace('<head>', `<head>${shim}`);
  } else {
    frame.src = `/dist/mcp-apps/${name}.html`;
  }
  document.body.append(frame);
  await initialized;
  const settle = () => new Promise((r) => setTimeout(r, 80));
  await settle();
  return {
    win: () => frame.contentWindow! as Window & { __setOsDark?: (dark: boolean) => void },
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

describe('built MCP Apps in a host (UI-13, UI-17, UI-18)', function () {
  this.timeout(10_000);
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

  it('inbox renders master-detail triage with semantic suggestion, inline preview, and assign_event', async () => {
    const calls: Array<{ name: string; args: Record<string, unknown> }> = [];
    const h = await host('inbox', {
      list_runtimes: () => ({ runtimes: [] }),
      list_skills: () => ({ skills: [] }),
      list_inbox: () => ({
        events: [
          {
            event_id: 'evt-mcp-1',
            at: '2026-12-24T08:15:00Z',
            source: 'lead_time_monitor',
            mime: 'text/plain',
            label_skill: 'triage_drift_alarm',
            instance_page_id: null,
            status: 'inbox',
            title: 'CUSUM alarm: Castings (SUP-04)',
            body: 'Furnace relining pushed lead time above threshold.',
            provenance: null,
            kind: 'user',
            root_event_id: 'evt-mcp-1',
            run_id: null,
          },
        ],
        has_more: false,
      }),
      search: (a) => {
        calls.push({ name: 'search', args: a });
        return {
          hits: [
            {
              page_id: 'markdown/instances/supplier/SUP-04.md',
              slug: 'SUP-04',
              skill: 'supplier',
              page_kind: 'instance',
              anchor: null,
              snippet: 'Castings supplier furnace relining disruption.',
              score: 0.9,
              similarity: 0.72,
              frontmatter_excerpt: { title: 'Castings (SUP-04)' },
            },
          ],
          granularity: 'block',
        };
      },
      expand: (a) => ({
        page: { page_id: String(a.page_id), skill: 'supplier', slug: 'SUP-04', page_kind: 'instance' },
        frontmatter: { title: 'Castings (SUP-04)', summary: 'EU castings supplier.' },
        body: 'Delivering pump housings and impeller covers.',
        blocks: [],
        wikilinks_out: [],
      }),
      assign_event: (a) => {
        calls.push({ name: 'assign_event', args: a });
        return { event_id: String(a.event_id), instance_page_id: String(a.instance_page_id), status: 'processed' };
      },
    });
    await h.result({ content: [], structuredContent: { events: [] } });
    await new Promise((r) => setTimeout(r, 120));

    const root = h.doc().querySelector('escurel-inbox-panel')!.shadowRoot!;
    expect(root.querySelector('.triage-split')).to.exist;
    expect(root.textContent).to.include('Assign to "Castings (SUP-04)"');

    // Preview expands inline inside the MCP App iframe.
    const previewBtn = [...root.querySelectorAll('.candidate-actions button')].find(
      (b) => b.textContent?.trim() === 'Preview',
    ) as HTMLButtonElement | undefined;
    expect(previewBtn).to.exist;
    previewBtn!.click();
    await new Promise((r) => setTimeout(r, 80));
    expect(root.querySelector('[data-inline-preview="markdown/instances/supplier/SUP-04.md"]')?.textContent).to.include(
      'EU castings supplier.',
    );
    root.querySelector<HTMLButtonElement>('button[data-action="close-inline-preview"]')?.click();

    // Assign calls assign_event over JSON-RPC tools/call.
    root.querySelector<HTMLButtonElement>('button[data-assign-candidate-btn="markdown/instances/supplier/SUP-04.md"]')?.click();
    await new Promise((r) => setTimeout(r, 80));
    expect(calls.find((c) => c.name === 'assign_event')?.args).to.deep.equal({
      event_id: 'evt-mcp-1',
      instance_page_id: 'markdown/instances/supplier/SUP-04.md',
    });
    h.done();
  });

  it('inbox handles ingest_upload parked in inbox by selecting event_id and refreshing', async () => {
    let inboxFetches = 0;
    const h = await host('inbox', {
      list_runtimes: () => ({ runtimes: [] }),
      list_skills: () => ({ skills: [] }),
      list_drafts: () => ({ drafts: [] }),
      list_inbox: () => {
        inboxFetches += 1;
        return {
          events: [
            {
              event_id: 'evt-old',
              at: '2026-12-26T08:00:00Z',
              source: 'slack',
              mime: 'text/plain',
              label_skill: 'vendor',
              instance_page_id: null,
              status: 'inbox',
              title: 'Earlier capture',
              body: 'Older message',
              provenance: null,
              kind: 'user',
              root_event_id: null,
              run_id: null,
            },
            {
              event_id: 'evt-upload-1',
              at: '2026-12-26T09:00:00Z',
              source: 'upload',
              mime: 'text/markdown',
              label_skill: 'note',
              instance_page_id: null,
              status: 'inbox',
              title: 'Uploaded RFP PDF',
              body: 'Key requirements summary',
              provenance: null,
              kind: 'user',
              root_event_id: null,
              run_id: null,
            },
          ],
          has_more: false,
        };
      },
      search: () => ({ hits: [], granularity: 'block' }),
    });
    const fetchesBefore = inboxFetches;
    h.post({
      method: 'ui/notifications/tool-input',
      params: { name: 'ingest_upload', arguments: { filename: 'rfp.pdf', park_in_inbox: true } },
    });
    await h.result({
      content: [],
      structuredContent: {
        ok: true,
        status: 'inbox',
        event_id: 'evt-upload-1',
        title: 'Uploaded RFP PDF',
      },
    });
    await new Promise((r) => setTimeout(r, 80));

    const root = h.doc().querySelector('escurel-inbox-panel')!.shadowRoot!;
    expect(inboxFetches).to.be.greaterThan(fetchesBefore);
    expect(root.querySelector('.detail-title')?.textContent).to.include('Uploaded RFP PDF');
    h.done();
  });

  it('inbox handles ingest_upload materialized directly into page_id with a non-intrusive notice and refresh', async () => {
    let inboxFetches = 0;
    const h = await host('inbox', {
      list_runtimes: () => ({ runtimes: [] }),
      list_skills: () => ({ skills: [] }),
      list_drafts: () => ({ drafts: [] }),
      list_inbox: () => {
        inboxFetches += 1;
        return { events: [], has_more: false };
      },
    });
    const fetchesBefore = inboxFetches;
    h.post({
      method: 'ui/notifications/tool-input',
      params: { name: 'ingest_upload', arguments: { filename: 'spec.md', title: 'Architecture Spec' } },
    });
    await h.result({
      content: [],
      structuredContent: {
        ok: true,
        status: 'ingested',
        event_id: 'evt-direct-1',
        page_id: 'markdown/instances/document/architecture-spec.md',
        title: 'Architecture Spec',
      },
    });
    await new Promise((r) => setTimeout(r, 80));

    const root = h.doc().querySelector('escurel-inbox-panel')!.shadowRoot!;
    expect(inboxFetches).to.be.greaterThan(fetchesBefore);
    const statusBanner = root.querySelector('.banner.ok[role="status"]');
    expect(statusBanner).to.exist;
    expect(statusBanner!.textContent).to.include('Architecture Spec');
    expect(statusBanner!.textContent).to.include('markdown/instances/document/architecture-spec.md');
    expect(root.querySelector('.banner.error')).to.not.exist;
    h.done();
  });

  it('inbox handles capture_event, assign_event, dismiss_event, and unified draft approve/edit/discard over McpAppTransport', async () => {
    const calls: Array<{ name: string; args: Record<string, unknown> }> = [];
    let drafts = [
      {
        draft_id: 'd-mcp-1',
        target_page_id: 'markdown/instances/decision/d-mcp-1.md',
        content: '---\nkind: instance\nskill: decision\nid: d-mcp-1\ntitle: "MCP Decision"\nstatus: proposed\n---\n\nProposed body.',
        content_sha256: 'sha-1',
        base_sha256: 'base-1',
        author: 'runner',
        event_id: null,
        status: 'open',
        reason: 'Needs review',
        decided_by: null,
        created_at: '2026-12-26T10:00:00Z',
        changeset_id: null,
        base_version: 'v1',
        run_id: null,
        root_event_id: null,
      },
    ];
    let events: Array<Record<string, unknown>> = [
      {
        event_id: 'evt-a',
        at: '2026-12-26T09:00:00Z',
        source: 'slack',
        mime: 'text/plain',
        label_skill: 'vendor',
        instance_page_id: null,
        status: 'inbox',
        title: 'First item',
        body: 'Body A',
        provenance: null,
        kind: 'user',
        root_event_id: null,
        run_id: null,
      },
    ];
    const h = await host('inbox', {
      list_runtimes: () => ({ runtimes: [] }),
      list_skills: () => ({ skills: [] }),
      list_inbox: () => ({ events, has_more: false }),
      list_drafts: () => ({ drafts }),
      diff_draft: (a) => ({
        ok: true,
        draft_id: String(a.draft_id),
        target_page_id: 'markdown/instances/decision/d-mcp-1.md',
        exists: true,
        base_moved: false,
        run_id: null,
        root_event_id: null,
        frontmatter_changes: [{ key: 'status', from: 'proposed', to: 'active' }],
        block_changes: [],
        issues: [],
      }),
      promote_draft: (a) => {
        calls.push({ name: 'promote_draft', args: a });
        drafts = drafts.filter((d) => d.draft_id !== a.draft_id);
        return { ok: true };
      },
      discard_draft: (a) => {
        calls.push({ name: 'discard_draft', args: a });
        drafts = drafts.filter((d) => d.draft_id !== a.draft_id);
        return { ok: true };
      },
      capture_event: (a) => {
        calls.push({ name: 'capture_event', args: a });
        const created = {
          event_id: 'evt-quick-1',
          at: '2026-12-26T11:00:00Z',
          source: String(a.source ?? 'mcp-app'),
          mime: String(a.mime ?? 'text/plain'),
          label_skill: String(a.label_skill ?? 'note'),
          instance_page_id: null,
          status: 'inbox',
          title: String(a.title ?? ''),
          body: String(a.body ?? ''),
          provenance: null,
          kind: 'user',
          root_event_id: null,
          run_id: null,
        };
        events = [created, ...events];
        return { event_id: created.event_id, status: 'inbox', label_skill: created.label_skill };
      },
      ingest_upload: (a) => {
        calls.push({ name: 'ingest_upload', args: a });
        return { ok: true, status: 'ingested', page_id: 'markdown/instances/note/quick.md', title: String(a.title ?? 'Quick') };
      },
      search: () => ({ hits: [], granularity: 'block' }),
    });

    // dismiss_event result shows non-intrusive status confirmation
    h.post({ method: 'ui/notifications/tool-input', params: { name: 'dismiss_event', arguments: { event_id: 'evt-gone' } } });
    await h.result({ content: [], structuredContent: { event_id: 'evt-gone', status: 'dismissed' } });
    const root = h.doc().querySelector('escurel-inbox-panel')!.shadowRoot!;
    expect(root.querySelector('.banner.ok[role="status"]')?.textContent).to.include('Dismissed');

    // assign_event result shows non-intrusive status confirmation
    h.post({ method: 'ui/notifications/tool-input', params: { name: 'assign_event', arguments: { event_id: 'evt-a' } } });
    await h.result({
      content: [],
      structuredContent: { event_id: 'evt-a', instance_page_id: 'markdown/instances/vendor/acme.md', status: 'processed' },
    });
    expect(root.querySelector('.banner.ok[role="status"]')?.textContent).to.include('acme.md');

    // Quick Capture modal works directly in MCP App mode via capture_event
    root.querySelector<HTMLButtonElement>('button[data-action="quick-capture"]')!.click();
    await h.settle();
    const dlg = h.doc().querySelector<HTMLDialogElement>('dialog[data-mcp-quick-capture]');
    expect(dlg).to.exist;
    expect(dlg!.open).to.equal(true);
    dlg!.querySelector<HTMLInputElement>('input[name="title"]')!.value = 'Call supplier';
    dlg!.querySelector<HTMLTextAreaElement>('textarea[name="body"]')!.value = 'Confirm delivery window';
    dlg!.querySelector<HTMLInputElement>('input[name="skill"]')!.value = 'vendor';
    dlg!.querySelector<HTMLButtonElement>('button[type="submit"]')!.click();
    await new Promise((r) => setTimeout(r, 120));
    expect(calls.find((c) => c.name === 'capture_event')?.args).to.deep.include({
      label_skill: 'vendor',
      title: 'Call supplier',
      body: 'Confirm delivery window',
    });
    expect(dlg!.open).to.equal(false);

    // Unified draft edit + approve works over McpAppTransport (routes through undo snackbar then commits)
    const inboxPanelEl = h.doc().querySelector('escurel-inbox-panel') as HTMLElement & { holdMs: number };
    inboxPanelEl.holdMs = 20;
    root.querySelector<HTMLButtonElement>('button[data-inbox-filter="approvals"]')!.click();
    await new Promise((r) => setTimeout(r, 80));
    const reviewEl = root.querySelector('escurel-draft-review')!;
    expect(reviewEl).to.exist;
    reviewEl.shadowRoot!.querySelector<HTMLButtonElement>('button[data-action="toggle-edit"]')!.click();
    await h.settle();
    const statusInput = reviewEl.shadowRoot!.querySelector<HTMLInputElement>('input[data-edit-field="status"]')!;
    statusInput.value = 'approved';
    statusInput.dispatchEvent(new Event('input', { bubbles: true }));
    await h.settle();
    reviewEl.shadowRoot!.querySelector<HTMLButtonElement>('button.draft-approve')!.click();
    await new Promise((r) => setTimeout(r, 80));
    const promoteCall = calls.find((c) => c.name === 'promote_draft');
    expect(promoteCall?.args.draft_id).to.equal('d-mcp-1');
    expect(String(promoteCall?.args.content ?? '')).to.include('status: "approved"');
    h.done();
  });

  it('answers a teardown request', async () => {
    const h = await host('inbox');
    h.post({ id: 'bye', method: 'ui/resource-teardown', params: {} });
    await h.settle();
    expect(h.received.at(-1)).to.deep.include({ id: 'bye', result: {} });
    h.done();
  });

  it('page app forwards SEP-1865 hostContext theme, dynamic theme switch, and bucketed width to expand', async () => {
    const expandArgs: Array<Record<string, unknown>> = [];
    const safeSvg =
      'data:image/svg+xml;base64,' +
      btoa('<svg xmlns="http://www.w3.org/2000/svg"><text>OK</text></svg>');
    const vizPage = (theme?: unknown) => ({
      page: { page_id: 'dashboard/q3.md', skill: 'dashboard', slug: 'q3', page_kind: 'instance' },
      frontmatter: { title: 'Q3 Viz' },
      body: '```{sql}\n#| label: fig-1\nSELECT 1::BARCHART;\n```',
      rendered_viz: [{ index: 0, label: 'fig-1', kind: 'chart', src: safeSvg, alt: `Chart ${String(theme ?? 'light')}` }],
    });

    const h = await host(
      'page',
      {
        list_skills: () => ({ skills: [] }),
        expand: (a) => {
          expandArgs.push(a);
          return vizPage(a.viz_theme);
        },
      },
      { hostContext: { theme: 'dark' }, width: 380, height: 600 },
    );

    // Compact initial result without rendered_viz triggers iframe-side expand with host theme & width.
    await h.result({
      content: [],
      structuredContent: {
        page: { page_id: 'dashboard/q3.md', skill: 'dashboard', slug: 'q3', page_kind: 'instance' },
        frontmatter: { title: 'Q3 Viz' },
        body: '```{sql}\n#| label: fig-1\nSELECT 1::BARCHART;\n```',
      },
    });
    await new Promise((r) => setTimeout(r, 80));

    expect(h.doc().documentElement.getAttribute('data-theme')).to.equal('dark');
    expect(expandArgs.length).to.be.greaterThan(0);
    expect(expandArgs[0]).to.deep.include({
      page_id: 'dashboard/q3.md',
      render_viz: true,
      viz_theme: 'dark',
      viz_width: 360,
    });

    // Dynamic host theme switch reloads with updated viz_theme.
    h.post({ method: 'ui/notifications/host-context-changed', params: { theme: 'light' } });
    await new Promise((r) => setTimeout(r, 120));
    expect(h.doc().documentElement.getAttribute('data-theme')).to.equal('light');
    expect(expandArgs.at(-1)?.viz_theme).to.equal('light');
    h.done();
  });

  it('explorer app applies SEP-1865 hostContext theme and reacts to host-context-changed', async () => {
    const expandArgs: Array<Record<string, unknown>> = [];
    const safeSvg =
      'data:image/svg+xml;base64,' +
      btoa('<svg xmlns="http://www.w3.org/2000/svg"><text>OK</text></svg>');
    const h = await host(
      'explorer',
      {
        list_skills: () => ({ skills: [] }),
        list_instances: () => ({ instances: [], next_cursor: null }),
        neighbours: () => ({ edges: [] }),
        expand: (a) => {
          expandArgs.push(a);
          return {
            page: { page_id: String(a.page_id), skill: 'dashboard', slug: 'q3', page_kind: 'instance' },
            frontmatter: { title: 'Q3' },
            body: '```{sql}\n#| label: fig-1\nSELECT 1::BARCHART;\n```',
            blocks: [],
            wikilinks_out: [],
            rendered_viz: [{ index: 0, label: 'fig-1', kind: 'chart', src: safeSvg }],
          };
        },
      },
      { hostContext: { theme: 'dark' }, width: 420, height: 640 },
    );

    expect(h.doc().documentElement.getAttribute('data-theme')).to.equal('dark');
    await h.result({ content: [], structuredContent: { page_id: 'dashboard/q3.md' } });
    await new Promise((r) => setTimeout(r, 120));

    expect(expandArgs.at(-1)).to.deep.include({
      render_viz: true,
      viz_theme: 'dark',
      viz_width: 360,
    });

    h.post({ method: 'ui/notifications/host-context-changed', params: { theme: 'light' } });
    await new Promise((r) => setTimeout(r, 380));
    expect(h.doc().documentElement.getAttribute('data-theme')).to.equal('light');
    expect(expandArgs.at(-1)?.viz_theme).to.equal('light');
    h.done();
  });

  it('page app tracks OS theme provenance so matchMedia switches dynamically until host overrides', async () => {
    const expandArgs: Array<Record<string, unknown>> = [];
    const safeSvg =
      'data:image/svg+xml;base64,' +
      btoa('<svg xmlns="http://www.w3.org/2000/svg"><text>OS</text></svg>');

    const h = await host(
      'page',
      {
        list_skills: () => ({ skills: [] }),
        expand: (a) => {
          expandArgs.push(a);
          return {
            page: { page_id: 'dashboard/os.md', skill: 'dashboard', slug: 'os', page_kind: 'instance' },
            frontmatter: { title: 'OS Theme' },
            body: '```{sql}\n#| label: fig-1\nSELECT 1::BARCHART;\n```',
            rendered_viz: [{ index: 0, label: 'fig-1', kind: 'chart', src: safeSvg }],
          };
        },
      },
      { width: 640, height: 600, initialPrefersDark: false },
    );

    await h.result({
      content: [],
      structuredContent: {
        page: { page_id: 'dashboard/os.md', skill: 'dashboard', slug: 'os', page_kind: 'instance' },
        frontmatter: { title: 'OS Theme' },
        body: '```{sql}\n#| label: fig-1\nSELECT 1::BARCHART;\n```',
      },
    });
    await new Promise((r) => setTimeout(r, 80));
    expect(h.doc().documentElement.getAttribute('data-theme')).to.equal('light');
    expect(expandArgs.at(-1)?.viz_theme).to.equal('light');

    // OS switches light -> dark with no host override.
    h.win().__setOsDark!(true);
    await new Promise((r) => setTimeout(r, 100));
    expect(h.doc().documentElement.getAttribute('data-theme')).to.equal('dark');
    expect(expandArgs.at(-1)?.viz_theme).to.equal('dark');

    // OS switches dark -> light.
    h.win().__setOsDark!(false);
    await new Promise((r) => setTimeout(r, 100));
    expect(h.doc().documentElement.getAttribute('data-theme')).to.equal('light');
    expect(expandArgs.at(-1)?.viz_theme).to.equal('light');

    // Host sets explicit override -> OS changes must no longer override it.
    h.post({ method: 'ui/notifications/host-context-changed', params: { theme: 'dark' } });
    await new Promise((r) => setTimeout(r, 100));
    expect(h.doc().documentElement.getAttribute('data-theme')).to.equal('dark');
    h.win().__setOsDark!(false);
    await new Promise((r) => setTimeout(r, 100));
    expect(h.doc().documentElement.getAttribute('data-theme')).to.equal('dark');
    h.done();
  });

  it('explorer app tracks OS theme provenance so matchMedia switches dynamically until host overrides', async () => {
    const expandArgs: Array<Record<string, unknown>> = [];
    const safeSvg =
      'data:image/svg+xml;base64,' +
      btoa('<svg xmlns="http://www.w3.org/2000/svg"><text>OS</text></svg>');
    const h = await host(
      'explorer',
      {
        list_skills: () => ({ skills: [] }),
        list_instances: () => ({ instances: [], next_cursor: null }),
        neighbours: () => ({ edges: [] }),
        expand: (a) => {
          expandArgs.push(a);
          return {
            page: { page_id: String(a.page_id), skill: 'dashboard', slug: 'os', page_kind: 'instance' },
            frontmatter: { title: 'OS' },
            body: '```{sql}\n#| label: fig-1\nSELECT 1::BARCHART;\n```',
            blocks: [],
            wikilinks_out: [],
            rendered_viz: [{ index: 0, label: 'fig-1', kind: 'chart', src: safeSvg }],
          };
        },
      },
      { width: 640, height: 600, initialPrefersDark: false },
    );

    expect(h.doc().documentElement.getAttribute('data-theme')).to.equal('light');
    await h.result({ content: [], structuredContent: { page_id: 'dashboard/os.md' } });
    await new Promise((r) => setTimeout(r, 120));
    expect(expandArgs.at(-1)?.viz_theme).to.equal('light');

    h.win().__setOsDark!(true);
    await new Promise((r) => setTimeout(r, 380));
    expect(h.doc().documentElement.getAttribute('data-theme')).to.equal('dark');
    expect(expandArgs.at(-1)?.viz_theme).to.equal('dark');

    h.post({ method: 'ui/notifications/host-context-changed', params: { theme: 'light' } });
    await new Promise((r) => setTimeout(r, 380));
    expect(h.doc().documentElement.getAttribute('data-theme')).to.equal('light');
    h.win().__setOsDark!(true);
    await new Promise((r) => setTimeout(r, 380));
    expect(h.doc().documentElement.getAttribute('data-theme')).to.equal('light');
    h.done();
  });

  it('page app coalesces duplicate tool-input and compact tool-result expands for the same page/theme/width', async () => {
    let expandCount = 0;
    let releaseExpand!: (val: unknown) => void;
    const safeSvg =
      'data:image/svg+xml;base64,' +
      btoa('<svg xmlns="http://www.w3.org/2000/svg"><text>DEDUP</text></svg>');
    const h = await host(
      'page',
      {
        list_skills: () => ({ skills: [] }),
        expand: (a) => {
          expandCount += 1;
          return new Promise((resolve) => {
            releaseExpand = () =>
              resolve({
                page: { page_id: String(a.page_id), skill: 'dashboard', slug: 'q3', page_kind: 'instance' },
                frontmatter: { title: 'Q3 Dedup' },
                body: '```{sql}\n#| label: fig-1\nSELECT 1::BARCHART;\n```',
                rendered_viz: [{ index: 0, label: 'fig-1', kind: 'chart', src: safeSvg }],
              });
          });
        },
      },
      { hostContext: { theme: 'dark' }, width: 380, height: 600 },
    );

    h.post({ method: 'ui/notifications/tool-input', params: { arguments: { page_id: 'dashboard/q3.md' } } });
    await new Promise((r) => setTimeout(r, 30));
    // Compact tool-result arrives while tool-input's expand is still in flight.
    await h.result({
      content: [],
      structuredContent: {
        page: { page_id: 'dashboard/q3.md', skill: 'dashboard', slug: 'q3', page_kind: 'instance' },
        frontmatter: { title: 'Q3 Dedup' },
        body: '```{sql}\n#| label: fig-1\nSELECT 1::BARCHART;\n```',
      },
    });
    expect(expandCount).to.equal(1);

    releaseExpand(undefined);
    await new Promise((r) => setTimeout(r, 80));
    const pageEl = h.doc().querySelector('escurel-page-as-ui') as { model?: { renderedViz?: Array<{ src?: string }> } };
    expect(pageEl?.model?.renderedViz?.[0]?.src).to.equal(safeSvg);
    h.done();
  });

  it('page app guards deferred skill resolution so stale compact response never overwrites newer rendered model', async () => {
    let releaseSkills!: () => void;
    const skillsReady = new Promise<unknown>((resolve) => {
      releaseSkills = () =>
        resolve({
          skills: [
            {
              id: 'dashboard',
              description: 'Real skill description',
              required_frontmatter: [],
              optional_frontmatter: [],
              is_event_typed: false,
              visibility: 'public',
              owner_field: null,
              backend: { kind: 'markdown' },
              capabilities: { writable: true, granularity: 'page', search: 'hybrid', supports_crdt: false },
              layer: 'overlay',
              autonomy: 'auto',
            },
          ],
        });
    });
    const safeSvg =
      'data:image/svg+xml;base64,' +
      btoa('<svg xmlns="http://www.w3.org/2000/svg"><text>KEEP</text></svg>');
    const h = await host(
      'page',
      {
        list_skills: () => skillsReady,
        expand: () => ({
          page: { page_id: 'dashboard/race.md', skill: 'dashboard', slug: 'race', page_kind: 'instance' },
          frontmatter: { title: 'Race Test' },
          body: '```{sql}\n#| label: fig-1\nSELECT 1::BARCHART;\n```',
          rendered_viz: [{ index: 0, label: 'fig-1', kind: 'chart', src: safeSvg }],
        }),
      },
      { hostContext: { theme: 'light' }, width: 640, height: 600 },
    );

    await h.result({
      content: [],
      structuredContent: {
        page: { page_id: 'dashboard/race.md', skill: 'dashboard', slug: 'race', page_kind: 'instance' },
        frontmatter: { title: 'Race Test' },
        body: '```{sql}\n#| label: fig-1\nSELECT 1::BARCHART;\n```',
      },
    });
    await new Promise((r) => setTimeout(r, 80));

    const pageEl = h.doc().querySelector('escurel-page-as-ui') as {
      model?: { renderedViz?: Array<{ src?: string }>; skill?: { description?: string } };
    };
    expect(pageEl?.model?.renderedViz?.[0]?.src).to.equal(safeSvg);

    // Resolve delayed list_skills AFTER the rendered expand has already replaced the compact model.
    releaseSkills();
    await new Promise((r) => setTimeout(r, 80));
    expect(pageEl?.model?.renderedViz?.[0]?.src).to.equal(safeSvg);
    h.done();
  });

  it('page app shows visible error + Retry on failed viz expand and only marks applied theme/width on success', async () => {
    const expandThemes: string[] = [];
    let shouldFail = true;
    const safeSvg =
      'data:image/svg+xml;base64,' +
      btoa('<svg xmlns="http://www.w3.org/2000/svg"><text>RECOVERED</text></svg>');
    const h = await host(
      'page',
      {
        list_skills: () => ({ skills: [] }),
        expand: (a) => {
          expandThemes.push(String(a.viz_theme));
          if (shouldFail) {
            return { __isError: true, message: 'Render timed out' };
          }
          return {
            page: { page_id: 'dashboard/err.md', skill: 'dashboard', slug: 'err', page_kind: 'instance' },
            frontmatter: { title: 'Err Recovery' },
            body: '```{sql}\n#| label: fig-1\nSELECT 1::BARCHART;\n```',
            rendered_viz: [{ index: 0, label: 'fig-1', kind: 'chart', src: safeSvg }],
          };
        },
      },
      { hostContext: { theme: 'dark' }, width: 640, height: 600 },
    );

    await h.result({
      content: [],
      structuredContent: {
        page: { page_id: 'dashboard/err.md', skill: 'dashboard', slug: 'err', page_kind: 'instance' },
        frontmatter: { title: 'Err Recovery' },
        body: '```{sql}\n#| label: fig-1\nSELECT 1::BARCHART;\n```',
      },
    });
    await new Promise((r) => setTimeout(r, 80));

    const root = h.doc().querySelector('escurel-page-as-ui')!.shadowRoot!;
    expect(root.textContent).to.include('Render timed out');
    expect(root.querySelector('.anofox-viz-pending')).to.not.exist;
    const retryBtn = root.querySelector<HTMLButtonElement>('button.viz-retry-btn');
    expect(retryBtn).to.exist;

    // Retry succeeds with dark theme (not suppressed as already applied).
    shouldFail = false;
    retryBtn!.click();
    await new Promise((r) => setTimeout(r, 100));
    expect(expandThemes).to.deep.equal(['dark', 'dark']);
    expect(root.querySelector('figure.anofox-viz img')?.getAttribute('src')).to.equal(safeSvg);
    h.done();
  });

  it('page app cancels in-flight dark fetch when toggled light -> dark -> light quickly', async () => {
    const lightSvg =
      'data:image/svg+xml;base64,' +
      btoa('<svg xmlns="http://www.w3.org/2000/svg"><text>LIGHT</text></svg>');
    const darkSvg =
      'data:image/svg+xml;base64,' +
      btoa('<svg xmlns="http://www.w3.org/2000/svg"><text>DARK</text></svg>');
    const calls: string[] = [];
    let releaseDark!: () => void;
    const darkGate = new Promise<void>((resolve) => {
      releaseDark = resolve;
    });
    const h = await host(
      'page',
      {
        list_skills: () => ({ skills: [] }),
        expand: async (a) => {
          const theme = String(a.viz_theme);
          calls.push(theme);
          if (theme === 'dark') {
            await darkGate;
            return {
              page: { page_id: 'dashboard/toggle.md', skill: 'dashboard', slug: 'toggle', page_kind: 'instance' },
              frontmatter: { title: 'Toggle Test' },
              body: '```{sql}\n#| label: fig-1\nSELECT 1::BARCHART;\n```',
              rendered_viz: [{ index: 0, label: 'fig-1', kind: 'chart', src: darkSvg }],
            };
          }
          return {
            page: { page_id: 'dashboard/toggle.md', skill: 'dashboard', slug: 'toggle', page_kind: 'instance' },
            frontmatter: { title: 'Toggle Test' },
            body: '```{sql}\n#| label: fig-1\nSELECT 1::BARCHART;\n```',
            rendered_viz: [{ index: 0, label: 'fig-1', kind: 'chart', src: lightSvg }],
          };
        },
      },
      { hostContext: { theme: 'light' }, width: 640, height: 600 },
    );

    await h.result({
      content: [],
      structuredContent: {
        page: { page_id: 'dashboard/toggle.md', skill: 'dashboard', slug: 'toggle', page_kind: 'instance' },
        frontmatter: { title: 'Toggle Test' },
        body: '```{sql}\n#| label: fig-1\nSELECT 1::BARCHART;\n```',
      },
    });
    await new Promise((r) => setTimeout(r, 80));

    // Toggle dark (stays in flight), then immediately back to light before dark resolves.
    h.post({ jsonrpc: '2.0', method: 'ui/notifications/host-context-changed', params: { theme: 'dark' } });
    await new Promise((r) => setTimeout(r, 20));
    h.post({ jsonrpc: '2.0', method: 'ui/notifications/host-context-changed', params: { theme: 'light' } });
    await new Promise((r) => setTimeout(r, 80));

    // Stale dark response returns late — must NOT overwrite light chart.
    releaseDark();
    await new Promise((r) => setTimeout(r, 80));

    expect(calls).to.deep.equal(['light', 'dark', 'light']);
    const img = h.doc().querySelector('escurel-page-as-ui')!.shadowRoot!.querySelector('figure.anofox-viz img');
    expect(img?.getAttribute('src')).to.equal(lightSvg);
    h.done();
  });
});
