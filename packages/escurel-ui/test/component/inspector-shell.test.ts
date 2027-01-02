import { expect, fixture, html } from '@open-wc/testing';
import type { EscurelTransport, ToolDescriptor } from '../../src/transport/types';
import { deriveCapabilities } from '../../src/transport/types';
import {
  DATAZOO_AGENTS,
  DATAZOO_AGENT_USAGE,
  DATAZOO_BINDING_PROBES,
  DATAZOO_CHAT_MESSAGES,
  DATAZOO_CREDENTIALS,
  DATAZOO_DRAFTS,
  DATAZOO_ENDPOINTS,
  DATAZOO_ENDPOINT_PROBES,
  DATAZOO_EVENTS_PAGE,
  DATAZOO_INSTANCES,
  DATAZOO_LINEAGE_RESPONSE,
  DATAZOO_NEIGHBOURS,
  DATAZOO_PACKS,
  DATAZOO_PAGES,
  DATAZOO_QUERY_INSTANCE_RESULT,
  DATAZOO_RESOLVE,
  DATAZOO_RUNTIMES,
  DATAZOO_RUN_VIEW,
  DATAZOO_SEARCH_HITS,
  DATAZOO_SKILLS,
  DATAZOO_SOLO_TOOLS,
  DATAZOO_TOOL_DESCRIPTORS,
  DATAZOO_WEBHOOK_DELIVERIES,
} from '../fixtures/datazoo';
import '../../src/components/inspector/inspector-shell';
import { SAMPLE_MARKDOWN } from '../fixtures/inspector-sample';
import '../../src/components/runs-panel/runs-panel';
import '../../src/components/chat-panel/chat-panel';
import type { EscurelInspectorShell } from '../../src/components/inspector/inspector-shell';
import type { EscurelRunsPanel } from '../../src/components/runs-panel/runs-panel';
import type { EscurelChatPanel } from '../../src/components/chat-panel/chat-panel';

function makePhase2Transport(mode: 'admin' | 'solo' = 'admin'): EscurelTransport & {
  probes: { endpoints: number; bindings: number; queries: number; messages: string[] };
} {
  const isAdmin = mode === 'admin';
  const descriptors: ToolDescriptor[] = isAdmin
    ? DATAZOO_TOOL_DESCRIPTORS
    : DATAZOO_TOOL_DESCRIPTORS.filter((t) => DATAZOO_SOLO_TOOLS.includes(t.name));
  const toolNames = descriptors.map((t) => t.name);
  const whoamiData = {
    subject: isAdmin ? 'joachim@datazoo.de' : 'solo@local',
    is_admin: isAdmin,
    tenant: isAdmin ? 'datazoo' : 'personal',
  };
  const chatLog = [...DATAZOO_CHAT_MESSAGES.messages];
  const probes = { endpoints: 0, bindings: 0, queries: 0, messages: [] as string[] };

  return {
    probes,
    whoami: async () => whoamiData,
    listTools: async () => toolNames,
    listToolDescriptors: async () => descriptors,
    getCapabilities: async () => deriveCapabilities(whoamiData, toolNames),
    listSkills: async () => DATAZOO_SKILLS,
    listInstances: async (skillId) => ({ instances: DATAZOO_INSTANCES[skillId] ?? [], next_cursor: null }),
    expand: async (pageId) => {
      const p = DATAZOO_PAGES[pageId];
      if (!p) throw new Error(`missing ${pageId}`);
      return p;
    },
    search: async () => ({ hits: DATAZOO_SEARCH_HITS, granularity: 'block' }),
    resolve: async (wikilink) => {
      const found = DATAZOO_RESOLVE[wikilink];
      if (!found?.page_id) {
        return {
          parsed: { skill: null, id: null, anchor: null, version: null, alias: null },
          page: null,
          exists: false,
        };
      }
      const page = DATAZOO_PAGES[found.page_id]?.page ?? null;
      return { parsed: found.parsed, page, exists: Boolean(page) };
    },
    neighbours: async (pageId) => ({
      page_id: pageId,
      inbound: DATAZOO_NEIGHBOURS[pageId]?.inbound ?? [],
      outbound: DATAZOO_NEIGHBOURS[pageId]?.outbound ?? [],
    }),
    updatePage: async () => ({ ok: true, issues: [], new_version: 'v2' }),
    deletePage: async () => ({ ok: true }),
    listDrafts: async () => DATAZOO_DRAFTS,
    getDraft: async (id) => DATAZOO_DRAFTS.find((d) => d.draft_id === id) ?? DATAZOO_DRAFTS[0]!,
    promoteDraft: async (id) => ({ ok: true, draft_id: id, page_id: 'instances/vendor/nordic-freight' }),
    discardDraft: async () => ({ ok: true }),
    listAgents: async () => DATAZOO_AGENTS,
    usageReport: async () => DATAZOO_AGENT_USAGE,
    listRuntimes: async () => ({ runtimes: DATAZOO_RUNTIMES }),
    listCredentials: async () => ({ credentials: DATAZOO_CREDENTIALS }),
    listEndpoints: async () => ({ endpoints: DATAZOO_ENDPOINTS }),
    validateEndpoints: async () => {
      probes.endpoints += 1;
      return DATAZOO_ENDPOINT_PROBES;
    },
    validateBindings: async () => {
      probes.bindings += 1;
      return DATAZOO_BINDING_PROBES;
    },
    queryInstance: async () => {
      probes.queries += 1;
      return DATAZOO_QUERY_INSTANCE_RESULT;
    },
    listPacks: async () => ({ packs: DATAZOO_PACKS }),
    listWebhookDeliveries: async () => DATAZOO_WEBHOOK_DELIVERIES,
    listEvents: async () => DATAZOO_EVENTS_PAGE,
    listInbox: async () => ({ events: [], has_more: false }),
    listLineage: async () => DATAZOO_LINEAGE_RESPONSE,
    getRunToolCalls: async () => ({
      run_id: DATAZOO_RUN_VIEW.runId,
      calls: [],
      next_after: null,
      coverage: 'partial',
    }),
    fetchRunTranscript: async () => ({ blob: null }),
    listMessages: async () => ({ messages: [...chatLog] }),
    appendMessage: async (req) => {
      probes.messages.push(req.content);
      const next = {
        chat_group_id: req.chat_group_id,
        msg_id: `msg-${chatLog.length + 200}`,
        ts: '2026-12-20T23:59:00Z',
        role: req.role,
        author: 'joachim@datazoo.de',
        content: req.content,
        embedded: false,
      };
      chatLog.push(next);
      return { msg_id: next.msg_id, ts: next.ts };
    },
  };
}

describe('<escurel-inspector-shell>', () => {
  it('renders Markdown Inspector offline in Solo mode and hides admin-only tabs cleanly', async () => {
    const el = await fixture<EscurelInspectorShell>(
      html`<escurel-inspector-shell .markdownSource=${SAMPLE_MARKDOWN}></escurel-inspector-shell>`,
    );
    el.transport = makePhase2Transport('solo');
    await el.updateComplete;
    await new Promise((r) => setTimeout(r, 40));
    await el.updateComplete;

    const text = el.shadowRoot?.textContent ?? '';
    expect(text).to.include('Markdown');
    expect(text).to.include('Tools');
    expect(text).to.include('[[sop-plan::q1-2027-emea]]');
    // Admin tabs are marked unavailable or hidden
    const backendsTab = el.shadowRoot?.querySelector('[data-tab="backends"]');
    expect(backendsTab).to.equal(null);
  });

  it('renders all 6 capability-aware tabs in Team/Admin mode with live probes & query_instance', async () => {
    const transport = makePhase2Transport('admin');
    const el = await fixture<EscurelInspectorShell>(
      html`<escurel-inspector-shell .initialQueryRef=${'sop-forecast'}></escurel-inspector-shell>`,
    );
    el.transport = transport;
    await new Promise((r) => setTimeout(r, 60));
    await el.updateComplete;

    // Tools tab
    el.activeTab = 'tools';
    await el.updateComplete;
    await new Promise((r) => setTimeout(r, 30));
    expect(el.shadowRoot?.textContent ?? '').to.include('usage_report');
    expect(el.shadowRoot?.textContent ?? '').to.include('admin');

    // Agents tab
    el.activeTab = 'agents';
    await el.updateComplete;
    await new Promise((r) => setTimeout(r, 30));
    expect(el.shadowRoot?.textContent ?? '').to.include('sla-monitor');
    expect(el.shadowRoot?.textContent ?? '').to.include('34 runs');

    // Runtimes tab
    el.activeTab = 'runtimes';
    await el.updateComplete;
    await new Promise((r) => setTimeout(r, 30));
    expect(el.shadowRoot?.textContent ?? '').to.include('anofox-runner-eu1');
    expect(el.shadowRoot?.textContent ?? '').to.include('online');

    // Backends & Packs tab + probes + query runner
    el.activeTab = 'backends';
    await el.updateComplete;
    await new Promise((r) => setTimeout(r, 40));
    expect(el.shadowRoot?.textContent ?? '').to.include('duckdb-sop-prod');
    expect(el.shadowRoot?.textContent ?? '').to.include('anofox-forecast-api');
    expect(el.shadowRoot?.textContent ?? '').to.include('datazoo-supply-chain');

    const epBtn = el.shadowRoot?.querySelector('[data-action="probe-endpoints"]') as HTMLButtonElement | null;
    epBtn?.click();
    const bindBtn = el.shadowRoot?.querySelector('[data-action="probe-bindings"]') as HTMLButtonElement | null;
    bindBtn?.click();
    const queryBtn = el.shadowRoot?.querySelector('[data-action="run-query"]') as HTMLButtonElement | null;
    queryBtn?.click();
    await new Promise((r) => setTimeout(r, 40));
    expect(transport.probes.endpoints).to.equal(1);
    expect(transport.probes.bindings).to.equal(1);
    expect(transport.probes.queries).to.equal(1);
    expect(el.shadowRoot?.textContent ?? '').to.include('MED-1042');

    // Webhooks tab
    el.activeTab = 'webhooks';
    await el.updateComplete;
    await new Promise((r) => setTimeout(r, 30));
    expect(el.shadowRoot?.textContent ?? '').to.include('evt:supplier-risk-audit-01');
    expect(el.shadowRoot?.textContent ?? '').to.include('503');
  });

  it('filters Tools tab across Personal (19), Knowledge (23), and All (<N>) profiles', async () => {
    const fullDescriptors: ToolDescriptor[] = [
      { name: 'list_skills', scope: 'agent', description: 'List skills' },
      { name: 'list_instances', scope: 'agent', description: 'List instances' },
      { name: 'search', scope: 'agent', description: 'Search KB' },
      { name: 'resolve', scope: 'agent', description: 'Resolve wikilink' },
      { name: 'expand', scope: 'agent', description: 'Expand page' },
      { name: 'export_page', scope: 'agent', description: 'Export page' },
      { name: 'neighbours', scope: 'agent', description: 'Page neighbours' },
      { name: 'update_page', scope: 'agent', description: 'Update page' },
      { name: 'delete_page', scope: 'agent', description: 'Delete page' },
      { name: 'ingest_upload', scope: 'agent', description: 'Ingest upload' },
      { name: 'provenance_ancestry', scope: 'agent', description: 'Provenance ancestry' },
      { name: 'fetch_blob', scope: 'agent', description: 'Fetch blob' },
      { name: 'validate', scope: 'agent', description: 'Validate page' },
      { name: 'capture_event', scope: 'agent', description: 'Capture event' },
      { name: 'list_events', scope: 'agent', description: 'List events' },
      { name: 'list_inbox', scope: 'agent', description: 'List inbox' },
      { name: 'assign_event', scope: 'agent', description: 'Assign event' },
      { name: 'dismiss_event', scope: 'agent', description: 'Dismiss event' },
      { name: 'query_instance', scope: 'agent', description: 'Query SQL view' },
      { name: 'list_drafts', scope: 'agent', description: 'List drafts' },
      { name: 'diff_draft', scope: 'agent', description: 'Diff draft' },
      { name: 'promote_draft', scope: 'agent', description: 'Promote draft' },
      { name: 'discard_draft', scope: 'agent', description: 'Discard draft' },
      { name: 'whoami', scope: 'agent', description: 'Caller identity' },
      { name: 'usage_report', scope: 'admin', description: 'Admin usage report' },
    ];
    const base = makePhase2Transport('admin');
    const transport: EscurelTransport = {
      ...base,
      listTools: async () => fullDescriptors.map((t) => t.name),
      listToolDescriptors: async () => fullDescriptors,
      getCapabilities: async () =>
        deriveCapabilities(
          { subject: 'joachim@datazoo.de', is_admin: true, tenant: 'datazoo' },
          fullDescriptors.map((t) => t.name),
        ),
    };

    const el = await fixture<EscurelInspectorShell>(html`<escurel-inspector-shell></escurel-inspector-shell>`);
    el.activeTab = 'tools';
    el.transport = transport;
    await new Promise((r) => setTimeout(r, 60));
    await el.updateComplete;

    const personalBtn = el.shadowRoot?.querySelector(
      '[data-tool-profile="personal"]',
    ) as HTMLButtonElement | null;
    const knowledgeBtn = el.shadowRoot?.querySelector(
      '[data-tool-profile="knowledge"]',
    ) as HTMLButtonElement | null;
    const allBtn = el.shadowRoot?.querySelector(
      '[data-tool-profile="all"]',
    ) as HTMLButtonElement | null;
    expect(personalBtn).to.not.equal(null);
    expect(knowledgeBtn).to.not.equal(null);
    expect(allBtn).to.not.equal(null);
    expect(personalBtn?.textContent?.trim()).to.equal('Personal (Claude/Codex · 19)');
    expect(knowledgeBtn?.textContent?.trim()).to.equal('Knowledge (23)');
    expect(allBtn?.textContent?.trim()).to.equal('All (25)');
    // Default without defaultToolProfile is All
    expect(allBtn?.getAttribute('aria-pressed')).to.equal('true');
    expect(el.shadowRoot?.querySelectorAll('tbody tr').length).to.equal(25);

    personalBtn!.click();
    await el.updateComplete;
    expect(personalBtn?.getAttribute('aria-pressed')).to.equal('true');
    expect(el.shadowRoot?.querySelectorAll('tbody tr').length).to.equal(19);
    expect(el.shadowRoot?.textContent ?? '').to.include('export_page');
    expect(el.shadowRoot?.textContent ?? '').to.not.include('fetch_blob');
    expect(el.shadowRoot?.textContent ?? '').to.not.include('usage_report');
    expect(el.shadowRoot?.textContent ?? '').to.not.include('Admin Scope Tools');

    knowledgeBtn!.click();
    await el.updateComplete;
    expect(knowledgeBtn?.getAttribute('aria-pressed')).to.equal('true');
    expect(el.shadowRoot?.querySelectorAll('tbody tr').length).to.equal(23);
    expect(el.shadowRoot?.textContent ?? '').to.include('fetch_blob');
    expect(el.shadowRoot?.textContent ?? '').to.not.include('whoami');
    expect(el.shadowRoot?.textContent ?? '').to.not.include('usage_report');

    allBtn!.click();
    await el.updateComplete;
    expect(el.shadowRoot?.querySelectorAll('tbody tr').length).to.equal(25);
    expect(el.shadowRoot?.textContent ?? '').to.include('Admin Scope Tools');
  });

  it('respects defaultToolProfile="personal" and never clips anonymous · personal in header', async () => {
    const fullDescriptors: ToolDescriptor[] = [
      { name: 'list_skills', scope: 'agent' },
      { name: 'list_instances', scope: 'agent' },
      { name: 'search', scope: 'agent' },
      { name: 'resolve', scope: 'agent' },
      { name: 'expand', scope: 'agent' },
      { name: 'neighbours', scope: 'agent' },
      { name: 'update_page', scope: 'agent' },
      { name: 'delete_page', scope: 'agent' },
      { name: 'ingest_upload', scope: 'agent' },
      { name: 'provenance_ancestry', scope: 'agent' },
      { name: 'fetch_blob', scope: 'agent' },
      { name: 'validate', scope: 'agent' },
      { name: 'capture_event', scope: 'agent' },
      { name: 'list_events', scope: 'agent' },
      { name: 'query_instance', scope: 'agent' },
      { name: 'usage_report', scope: 'admin' },
    ];
    const base = makePhase2Transport('solo');
    const transport: EscurelTransport = {
      ...base,
      whoami: async () => ({ subject: 'anonymous', is_admin: false, tenant: 'personal' }),
      listTools: async () => fullDescriptors.map((t) => t.name),
      listToolDescriptors: async () => fullDescriptors,
      getCapabilities: async () =>
        deriveCapabilities(
          { subject: 'anonymous', is_admin: false, tenant: 'personal' },
          fullDescriptors.map((t) => t.name),
        ),
    };

    const el = await fixture<EscurelInspectorShell>(
      html`<escurel-inspector-shell></escurel-inspector-shell>`,
    );
    (el as EscurelInspectorShell & { defaultToolProfile?: string }).defaultToolProfile = 'personal';
    el.activeTab = 'tools';
    el.transport = transport;
    await new Promise((r) => setTimeout(r, 60));
    await el.updateComplete;

    expect(
      el.shadowRoot?.querySelector('[data-tool-profile="personal"]')?.getAttribute('aria-pressed'),
    ).to.equal('true');
    expect(el.shadowRoot?.querySelectorAll('tbody tr').length).to.equal(11);

    const header = el.shadowRoot?.querySelector('header.shell-header') as HTMLElement;
    const meta = el.shadowRoot?.querySelector('.meta') as HTMLElement;
    expect(meta.textContent?.replace(/\s+/g, ' ').trim()).to.equal('anonymous · personal');

    for (const width of [960, 1100, 1280]) {
      el.style.width = `${width}px`;
      await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
      const headerRect = header.getBoundingClientRect();
      const metaRect = meta.getBoundingClientRect();
      expect(header.scrollWidth).to.be.at.most(header.clientWidth + 0.5);
      expect(metaRect.right).to.be.at.most(headerRect.right - 8);
    }
  });
});

describe('<escurel-runs-panel>', () => {
  it('shows an explicit empty state when opened without runs instead of hanging', async () => {
    const emptyTransport = {
      ...makePhase2Transport('admin'),
      listEvents: async () => ({ events: [], has_more: false }),
      listInbox: async () => ({ events: [], has_more: false }),
    };
    const el = await fixture<EscurelRunsPanel>(html`<escurel-runs-panel></escurel-runs-panel>`);
    el.transport = emptyTransport;
    await new Promise((r) => setTimeout(r, 60));
    await el.updateComplete;

    expect(el.shadowRoot?.textContent ?? '').to.include('No runs recorded yet');
    expect(el.shadowRoot?.querySelector('escurel-run-detail')).to.equal(null);
  });

  it('auto-discovers runs, populates tool calls, and decodes UTF-8 transcripts cleanly', async () => {
    const listEventReqs: Array<Record<string, unknown>> = [];
    const utf8Line = JSON.stringify({ kind: 'message', summary: 'SLA €420 — Prüfung bestanden' });
    const bytes = new TextEncoder().encode(utf8Line);
    const b64 = btoa(String.fromCharCode(...bytes));
    const transport = {
      ...makePhase2Transport('admin'),
      listEvents: async (req: Record<string, unknown>) => {
        listEventReqs.push(req);
        return DATAZOO_EVENTS_PAGE;
      },
      getRunToolCalls: async () => ({
        run_id: 'supplier-risk-audit',
        calls: [
          {
            seq: 1,
            tool: 'query_instance',
            status: 'ok',
            error_code: null,
            duration_ms: 118,
            request_bytes: 210,
            response_bytes: 1840,
            subject: 'agent:sla-monitor',
            at: '2026-12-20T23:40:12Z',
            args_summary: 'ref=sop-forecast',
            result_summary: '3 rows returned',
          },
        ],
        next_after: null,
        coverage: 'partial' as const,
      }),
      fetchRunTranscript: async () => ({
        blob: {
          run_id: 'supplier-risk-audit',
          content_type: 'application/x-ndjson',
          size: bytes.byteLength,
          bytes_base64: b64,
        },
      }),
    };
    const el = await fixture<EscurelRunsPanel>(html`<escurel-runs-panel></escurel-runs-panel>`);
    el.transport = transport;
    await new Promise((r) => setTimeout(r, 80));
    await el.updateComplete;

    const detail = el.shadowRoot?.querySelector('escurel-run-detail') as (HTMLElement & {
      updateComplete?: Promise<boolean>;
      view?: { calls: Array<{ tool: string }> };
      transcript?: { status: string; records?: Array<{ summary: string }> };
    }) | null;
    expect(detail).to.not.equal(null);
    expect(detail?.view?.calls).to.have.length(1);
    expect(detail?.view?.calls[0]?.tool).to.equal('query_instance');
    expect(detail?.transcript?.status).to.equal('ready');
    expect(detail?.transcript?.records?.[0]?.summary).to.equal('SLA €420 — Prüfung bestanden');
    expect(el.shadowRoot?.textContent ?? '').to.include('supplier-risk-audit');
    expect(listEventReqs[0]).to.deep.equal({
      label_skill: 'escurel:run',
      newest_first: true,
      limit: 25,
    });

    // Click the inner Transcript tab and verify it renders records instead of hanging on "Loading the transcript…"
    const transcriptTab = Array.from(
      detail?.shadowRoot?.querySelectorAll('button[role="tab"]') ?? [],
    ).find((b) => b.textContent?.includes('Transcript')) as HTMLButtonElement | undefined;
    expect(transcriptTab).to.not.equal(undefined);
    transcriptTab!.click();
    await new Promise((r) => setTimeout(r, 60));
    await detail?.updateComplete;
    const txText =
      detail?.shadowRoot?.querySelector('escurel-run-transcript')?.shadowRoot?.textContent ?? '';
    expect(txText).to.include('SLA €420 — Prüfung bestanden');
    expect(detail?.shadowRoot?.textContent ?? '').to.not.include('Loading the transcript');

    // Click Thread Graph tab and verify nodes render instead of hanging on "Loading thread…"
    const threadBtn = el.shadowRoot?.querySelector('[data-subtab="thread"]') as HTMLButtonElement | null;
    expect(threadBtn).to.not.equal(null);
    threadBtn!.click();
    await new Promise((r) => setTimeout(r, 60));
    await el.updateComplete;
    const canvas = el.shadowRoot?.querySelector('escurel-thread-canvas');
    expect(canvas).to.not.equal(null);
    expect(canvas?.shadowRoot?.textContent ?? '').to.not.include('Loading thread');
    const treeItems = canvas?.shadowRoot?.querySelectorAll('[role="treeitem"]') ?? [];
    expect(treeItems.length).to.equal(2);
  });
});

describe('<escurel-chat-panel>', () => {
  it('reuses single <escurel-chat> chrome, submits messages, and bubbles show-run events', async () => {
    const transport = makePhase2Transport('admin');
    const el = await fixture<EscurelChatPanel>(html`<escurel-chat-panel></escurel-chat-panel>`);
    const openedRuns: string[] = [];
    el.addEventListener('escurel-open-run', (e) => {
      openedRuns.push((e as CustomEvent<{ runId: string }>).detail.runId);
    });
    el.transport = transport;
    el.channel = '#supply-chain';
    await new Promise((r) => setTimeout(r, 60));
    await el.updateComplete;

    // No duplicate outer composer or header
    expect(el.shadowRoot?.querySelector('header.chat-header')).to.equal(null);
    expect(el.shadowRoot?.querySelector('footer.composer')).to.equal(null);

    const chatEl = el.shadowRoot?.querySelector('escurel-chat');
    expect(chatEl).to.not.equal(null);
    expect(chatEl?.shadowRoot?.textContent ?? '').to.include('Nordic Freight');

    // Submit via inner <escurel-chat> form
    const input = chatEl?.shadowRoot?.querySelector('textarea') as HTMLTextAreaElement | null;
    const form = chatEl?.shadowRoot?.querySelector('form') as HTMLFormElement | null;
    expect(input).to.not.equal(null);
    expect(form).to.not.equal(null);
    input!.value = 'Check backup supplier capacity.';
    form!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    await new Promise((r) => setTimeout(r, 60));
    expect(transport.probes.messages).to.include('Check backup supplier capacity.');

    // "Show how I got this" bubbles escurel-open-run
    const showRunBtn = chatEl?.shadowRoot?.querySelector('button.show-run') as HTMLButtonElement | null;
    expect(showRunBtn).to.not.equal(null);
    showRunBtn!.click();
    expect(openedRuns).to.deep.equal(['supplier-risk-audit']);

    // "New chat" switches to a clean channel
    const newBtn = chatEl?.shadowRoot?.querySelector('button.new') as HTMLButtonElement | null;
    newBtn?.click();
    await el.updateComplete;
    expect(el.channel).to.equal('#chat-1');
  });
});
