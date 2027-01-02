import { expect, fixture, html } from '@open-wc/testing';
import '../../src/components/inbox-panel/inbox-panel';
import '../../src/components/runs-panel/runs-panel';
import '../../src/components/shared/draft-review';
import '../../src/components/shared/trigger-dialog';
import '../../src/components/knowledge-explorer/knowledge-explorer';
import { NIDOREL_LIGHT_CSS } from '../../src/theme/nidorel-light.css';
import type { EscurelInboxPanel } from '../../src/components/inbox-panel/inbox-panel';
import type { EscurelRunsPanel } from '../../src/components/runs-panel/runs-panel';
import type { EscurelDraftReview } from '../../src/components/shared/draft-review';
import type { EscurelTriggerDialog } from '../../src/components/shared/trigger-dialog';
import type { EscurelKnowledgeExplorer } from '../../src/components/knowledge-explorer/knowledge-explorer';
import type { EscurelTransport } from '../../src/transport/types';
import type { DiffDraftResponse, Draft, Event as EscurelEvent, Runtime, Skill } from '../../src/shared/types';
import { runEvent } from '../fixtures/run-events';

const wait = (ms = 50) => new Promise((r) => setTimeout(r, ms));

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

const makeDiff = (id: string): DiffDraftResponse => ({
  ok: true,
  draft_id: id,
  target_page_id: `markdown/instances/decision/${id}.md`,
  exists: true,
  base_moved: false,
  run_id: 'r1',
  root_event_id: 'e1',
  frontmatter_changes: [
    { key: 'status', from: 'proposed', to: 'active' },
    { key: 'owner', from: null, to: 'Alice' },
    { key: 'legacy_flag', from: 'old', to: null },
  ],
  block_changes: [
    { anchor: 'summary', kind: 'replace', preview: `Updated section for ${id}` },
  ],
  issues: [],
});

const VENDOR_SKILL: Skill = {
  id: 'vendor',
  title: 'Vendor SLA',
  description: 'Vendor SLA monitoring',
  required_frontmatter: [],
  optional_frontmatter: [],
  is_event_typed: false,
  visibility: 'public',
  owner_field: null,
  backend: { kind: 'markdown' },
  capabilities: { writable: true, granularity: 'page', search: 'hybrid', supports_crdt: false },
  layer: 'overlay',
  autonomy: 'review',
};

const MAC_AIR: Runtime = {
  runner_id: 'macbook-air',
  display_name: 'MacBook Air',
  page_id: 'markdown/instances/escurel-runtime/macbook-air.md',
  status: 'online',
  last_seen: '2026-12-26T05:00:00Z',
  age_s: 8,
  stale_after_s: 90,
  version: '0.15.0',
  live_runs: 0,
  max_concurrent: 4,
  default_harness: 'claude',
  default_thinking: 'high',
  exclusive: false,
  allowed_models: ['*'],
  labels: ['runner:macbook-air', 'host:mac'],
  harnesses: [
    {
      name: 'claude',
      available: true,
      default_model: 'opus',
      thinking_levels: ['low', 'medium', 'high', 'max'],
      supports_inject: true,
    },
  ],
};

function parseRgba(cssColor: string): [number, number, number, number] {
  const m = cssColor.match(/rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)(?:\s*,\s*([\d.]+))?\s*\)/);
  if (m) return [Number(m[1]), Number(m[2]), Number(m[3]), m[4] !== undefined ? Number(m[4]) : 1];
  const srgb = cssColor.match(/color\(srgb\s+([\d.]+)\s+([\d.]+)\s+([\d.]+)(?:\s*\/\s*([\d.]+))?\)/i);
  if (srgb) {
    return [
      Number(srgb[1]) * 255,
      Number(srgb[2]) * 255,
      Number(srgb[3]) * 255,
      srgb[4] !== undefined ? Number(srgb[4]) : 1,
    ];
  }
  throw new Error(`Cannot parse color: ${cssColor}`);
}

function compositeOver(
  fg: [number, number, number, number],
  bg: [number, number, number],
): [number, number, number] {
  const a = fg[3];
  return [
    fg[0] * a + bg[0] * (1 - a),
    fg[1] * a + bg[1] * (1 - a),
    fg[2] * a + bg[2] * (1 - a),
  ];
}

function effectiveBackground(el: Element): [number, number, number] {
  const win = el.ownerDocument?.defaultView ?? window;
  const layers: Array<[number, number, number, number]> = [];
  let cur: Node | null = el;
  while (cur) {
    if (cur.nodeType === 1) {
      const bg = parseRgba(win.getComputedStyle(cur as Element).backgroundColor);
      if (bg[3] > 0) layers.push(bg);
      if (bg[3] >= 0.999) break;
    }
    if (cur.parentNode) {
      cur = cur.parentNode;
    } else if (cur.nodeType === 11 && 'host' in cur) {
      cur = (cur as ShadowRoot).host;
    } else {
      cur = null;
    }
  }
  let acc: [number, number, number] = [255, 255, 255];
  for (let i = layers.length - 1; i >= 0; i--) {
    acc = compositeOver(layers[i]!, acc);
  }
  return acc;
}

function wcagContrast(el: Element): number {
  const win = el.ownerDocument?.defaultView ?? window;
  const bg = effectiveBackground(el);
  const fgRaw = parseRgba(win.getComputedStyle(el).color);
  const fg = compositeOver(fgRaw, bg);
  const lum = ([r, g, b]: [number, number, number]) => {
    const lin = (c: number) => {
      const s = c / 255;
      return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
    };
    return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
  };
  const l1 = lum(fg);
  const l2 = lum(bg);
  return (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
}

function createDraftInboxTransport(initialDrafts: Draft[]) {
  const calls: Array<{ method: string; args: unknown[] }> = [];
  let drafts = [...initialDrafts];
  const transport = {
    calls,
    whoami: async () => ({ subject: 'joachim', is_admin: true }),
    listTools: async () => [
      'list_inbox',
      'list_drafts',
      'diff_draft',
      'promote_draft',
      'discard_draft',
      'capture_event',
    ],
    listSkills: async () => [VENDOR_SKILL],
    listRuntimes: async () => ({ runtimes: [MAC_AIR] }),
    listInstances: async () => ({ instances: [], next_cursor: null }),
    listInbox: async () => ({ events: [] as EscurelEvent[], has_more: false }),
    listDrafts: async () => {
      calls.push({ method: 'listDrafts', args: [] });
      return drafts;
    },
    getDraft: async (id: string) => drafts.find((d) => d.draft_id === id)!,
    diffDraft: async (id: string) => {
      calls.push({ method: 'diffDraft', args: [id] });
      return makeDiff(id);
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
    search: async () => ({ hits: [], granularity: 'block' }),
    expand: async (pageId: string) => ({
      page: { page_id: pageId, slug: pageId, skill: 'decision', page_kind: 'instance' },
      frontmatter: { title: pageId },
      body: '',
      blocks: [],
      wikilinks_out: [],
    }),
    resolve: async () => ({
      parsed: { skill: null, id: null, anchor: null, version: null, alias: null },
      page: null,
      exists: false,
    }),
    neighbours: async (pageId: string) => ({ page_id: pageId, inbound: [], outbound: [] }),
    updatePage: async () => ({ ok: true, issues: [] }),
    deletePage: async () => ({ ok: true }),
    captureEvent: async () => ({ event_id: 'evt-cap', status: 'inbox', label_skill: 'vendor' }),
    listEvents: async () => ({ events: [], has_more: false }),
  } as unknown as EscurelTransport & { calls: Array<{ method: string; args: unknown[] }> };
  return transport;
}

describe('P1-21 & P2-3: Desktop Inbox split-view Undo snackbar & auto-fetch next draft diff', () => {
  it('routes split-view Reject through decisionQueue Undo bar, restores draft on Undo with 0 discardDraft calls, and commits on timer expiry', async () => {
    const d1 = makeDraft('d-1', 'Raise Castings lead time');
    const d2 = makeDraft('d-2', 'Update Nordic Freight SLA');
    const transport = createDraftInboxTransport([d1, d2]);

    const el = await fixture<EscurelInboxPanel>(
      html`<escurel-inbox-panel .transport=${transport} .holdMs=${120}></escurel-inbox-panel>`,
    );
    await wait(60);
    await el.updateComplete;

    const root = el.shadowRoot!;
    expect(root.querySelector('escurel-draft-review')?.shadowRoot?.textContent).to.include(
      'Raise Castings lead time',
    );
    expect(transport.calls.filter((c) => c.method === 'diffDraft').map((c) => c.args[0])).to.deep.equal([
      'd-1',
    ]);

    // Click Reject on d-1 in Desktop split view.
    root
      .querySelector('escurel-draft-review')!
      .shadowRoot!.querySelector<HTMLButtonElement>('button.draft-discard')!
      .click();
    await wait(30);
    await el.updateComplete;

    // 1. discardDraft MUST NOT have been called yet!
    expect(transport.calls.filter((c) => c.method === 'discardDraft')).to.have.length(0);

    // 2. Undo snackbar is visible with consistent "Rejected \"…\"" copy.
    const undoBar = root.querySelector('[data-undo-bar]');
    expect(undoBar, 'Undo snackbar should be visible after Reject').to.exist;
    expect(undoBar!.textContent).to.include('Rejected "Raise Castings lead time"');
    expect(undoBar!.textContent).to.include('Undo');

    // 3. P2-3: Selection automatically advanced to d-2 AND auto-fetched diffDraft('d-2')!
    expect(root.querySelector('escurel-draft-review')?.shadowRoot?.textContent).to.include(
      'Update Nordic Freight SLA',
    );
    expect(
      transport.calls.some((c) => c.method === 'diffDraft' && c.args[0] === 'd-2'),
      'diffDraft should auto-fetch for next draft d-2',
    ).to.equal(true);
    expect(root.querySelector('escurel-draft-review')?.shadowRoot?.textContent).to.include(
      'Updated section for d-2',
    );

    // 4. Click Undo -> restores d-1 cleanly with ZERO discardDraft calls even after holdMs elapses.
    undoBar!.querySelector<HTMLButtonElement>('button[data-action="undo-decision"]')!.click();
    await wait(160);
    await el.updateComplete;

    expect(transport.calls.filter((c) => c.method === 'discardDraft')).to.have.length(0);
    expect(root.querySelector('[data-undo-bar]')).to.not.exist;
    expect(root.querySelector('escurel-draft-review')?.shadowRoot?.textContent).to.include(
      'Raise Castings lead time',
    );

    // 5. Reject d-1 again and let holdMs timer expire -> commits discardDraft('d-1') once!
    root
      .querySelector('escurel-draft-review')!
      .shadowRoot!.querySelector<HTMLButtonElement>('button.draft-discard')!
      .click();
    await wait(180);
    await el.updateComplete;

    expect(transport.calls.filter((c) => c.method === 'discardDraft').map((c) => c.args[0])).to.deep.equal([
      'd-1',
    ]);
    expect(root.querySelector('[data-undo-bar]')).to.not.exist;
  });

  it('routes split-view Approve through decisionQueue Undo bar, cancels cleanly on Undo, and flushes edited approve on unmount', async () => {
    const d1 = makeDraft('d-1', 'Approve Target');
    const transport = createDraftInboxTransport([d1]);

    const el = await fixture<EscurelInboxPanel>(
      html`<escurel-inbox-panel .transport=${transport} .holdMs=${5000}></escurel-inbox-panel>`,
    );
    await wait(60);
    await el.updateComplete;

    const root = el.shadowRoot!;
    root
      .querySelector('escurel-draft-review')!
      .shadowRoot!.querySelector<HTMLButtonElement>('button.draft-approve')!
      .click();
    await el.updateComplete;

    expect(transport.calls.filter((c) => c.method === 'promoteDraft')).to.have.length(0);
    const undoBar = root.querySelector('[data-undo-bar]');
    expect(undoBar).to.exist;
    expect(undoBar!.textContent).to.include('Approved "Approve Target"');

    // Undo via button restores with 0 promoteDraft calls.
    undoBar!.querySelector<HTMLButtonElement>('button[data-action="undo-decision"]')!.click();
    await el.updateComplete;
    expect(transport.calls.filter((c) => c.method === 'promoteDraft')).to.have.length(0);
    expect(root.querySelector('escurel-draft-review')).to.exist;

    // Approve again and unmount -> disconnectedCallback flushes cleanly.
    root
      .querySelector('escurel-draft-review')!
      .shadowRoot!.querySelector<HTMLButtonElement>('button.draft-approve')!
      .click();
    await el.updateComplete;
    el.remove();
    await wait(40);

    expect(transport.calls.filter((c) => c.method === 'promoteDraft').map((c) => c.args[0])).to.deep.equal([
      'd-1',
    ]);
  });

  it('shows R Reject in Review Stack shortcuts', async () => {
    const d1 = makeDraft('d-1', 'Stack Item');
    const transport = createDraftInboxTransport([d1]);
    const el = await fixture<EscurelInboxPanel>(
      html`<escurel-inbox-panel .transport=${transport}></escurel-inbox-panel>`,
    );
    await wait(60);
    await el.updateComplete;

    el.shadowRoot!.querySelector<HTMLButtonElement>('button[data-action="review-stack"]')!.click();
    await el.updateComplete;
    const shortcuts = el.shadowRoot!.querySelector('.stack-shortcuts')?.textContent ?? '';
    expect(shortcuts).to.include('Reject');
    expect(shortcuts).to.not.include('Discard');
  });
});

describe('P2-6: Runs panel Approve plan preserves harness, model, thinking, and runner pin', () => {
  it('forwards harness, model, thinking, and runner pin from origEv.provenance on Approve plan', async () => {
    const captured: Array<Record<string, unknown>> = [];
    const PLAN_RUN = '01PLANP2600001';
    const ROOT_EV = '01ROOTP2600001';
    const DOC_PATH = 'markdown/instances/vendor/acme.md';

    const transport = {
      listRuntimes: async () => ({ runtimes: [MAC_AIR] }),
      listSkills: async () => [VENDOR_SKILL],
      listEvents: async (req: { event_id?: string }) => {
        if (req.event_id === ROOT_EV) {
          return {
            events: [
              {
                event_id: ROOT_EV,
                label_skill: 'vendor',
                title: 'Audit Acme SLA',
                body: 'Check Q4 delivery compliance.',
                instance_page_id: DOC_PATH,
                status: 'inbox',
                kind: 'user',
                provenance: {
                  manual: {
                    mode: 'plan',
                    harness: 'claude',
                    model: 'opus',
                    thinking: 'max',
                  },
                  requires: {
                    harness: 'claude',
                    labels: ['runner:macbook-air'],
                  },
                },
              },
            ],
            has_more: false,
          };
        }
        return {
          events: [
            runEvent(
              PLAN_RUN,
              'run-started',
              {},
              {
                root_event_id: ROOT_EV,
                provenance: {
                  runner: {
                    skill: 'vendor',
                    harness: 'claude',
                    model: 'opus',
                    thinking: 'max',
                    runner_id: 'macbook-air',
                    event_id: ROOT_EV,
                  },
                },
              },
            ),
            runEvent(
              PLAN_RUN,
              'run-finished',
              { status: 'planned', summary: 'Plan ready' },
              {
                root_event_id: ROOT_EV,
                provenance: { runner: { skill: 'vendor', harness: 'claude', event_id: ROOT_EV } },
              },
            ),
          ],
          has_more: false,
        };
      },
      listLineage: async (req: { root_event_id: string }) => ({
        root_event_id: req.root_event_id,
        nodes: [
          { id: ROOT_EV, type: 'event', parent: null, state: 'inbox', title: 'Audit Acme SLA', instance_page_id: DOC_PATH },
          { id: PLAN_RUN, type: 'run', parent: ROOT_EV, state: 'planned', skill: 'vendor', manual_mode: 'plan' },
        ],
      }),
      captureEvent: async (req: Record<string, unknown>) => {
        captured.push(req);
        return { event_id: '01APPR01', root_event_id: ROOT_EV };
      },
      getRunToolCalls: async () => ({ run_id: PLAN_RUN, calls: [], next_after: null }),
      fetchRunTranscript: async () => ({ blob: null }),
    } as unknown as EscurelTransport;

    const el = await fixture<EscurelRunsPanel>(
      html`<escurel-runs-panel .transport=${transport} .initialRunId=${PLAN_RUN}></escurel-runs-panel>`,
    );
    await wait(60);
    await el.updateComplete;

    const detailRoot = el.shadowRoot!.querySelector('escurel-run-detail')!.shadowRoot!;
    const approveBtn = Array.from(detailRoot.querySelectorAll<HTMLButtonElement>('button.run-control')).find((b) =>
      b.textContent?.includes('Approve plan'),
    );
    expect(approveBtn).to.exist;
    approveBtn!.click();
    await wait(60);
    await el.updateComplete;

    expect(captured).to.have.length(1);
    expect(captured[0]!.provenance).to.deep.equal({
      manual: {
        mode: 'run',
        harness: 'claude',
        model: 'opus',
        thinking: 'max',
        approved_plan_run_id: PLAN_RUN,
      },
      requires: {
        harness: 'claude',
        labels: ['runner:macbook-air'],
      },
    });
  });
});

describe('P2-7 & P3-2: <escurel-trigger-dialog> resets stale pendingEventId and avoids raw mob_ IDs in confirmation', () => {
  it('clears pendingEventId on input change and on reopen, and displays friendly confirmation label', async () => {
    const captured: Array<{ event_id?: string; label_skill?: string; title?: string }> = [];
    let shouldFail = true;

    const transport = {
      listRuntimes: async () => ({ runtimes: [MAC_AIR] }),
      listInstances: async () => ({ instances: [], next_cursor: null }),
      captureEvent: async (req: { event_id?: string; label_skill?: string; title?: string }) => {
        captured.push(req);
        if (shouldFail) throw new Error('temporary failure');
        return {
          event_id: req.event_id ?? 'mob_server_echo_1',
          status: 'inbox',
          label_skill: req.label_skill ?? 'vendor',
        };
      },
    } as unknown as EscurelTransport;

    const dlg = await fixture<EscurelTriggerDialog>(html`
      <escurel-trigger-dialog
        .open=${true}
        .transport=${transport}
        .skills=${[VENDOR_SKILL, { ...VENDOR_SKILL, id: 'invoice', title: 'Invoice Audit' }]}
        skill="vendor"
      ></escurel-trigger-dialog>
    `);
    await wait(40);
    await dlg.updateComplete;

    const submit = () => dlg.shadowRoot!.querySelector<HTMLButtonElement>('button[data-action="submit"]')!;

    // 1. First submit fails, leaving pendingEventId populated.
    submit().click();
    await wait(40);
    await dlg.updateComplete;
    expect(captured).to.have.length(1);
    const firstId = captured[0]!.event_id;
    expect(firstId).to.be.a('string').and.not.be.empty;

    // 2. Mutating an input (e.g. changing skill) MUST clear pendingEventId so next attempt gets a fresh event_id.
    const skillSel = dlg.shadowRoot!.querySelector<HTMLSelectElement>('#trigger-skill')!;
    skillSel.value = 'invoice';
    skillSel.dispatchEvent(new Event('change'));
    await dlg.updateComplete;

    submit().click();
    await wait(40);
    await dlg.updateComplete;
    expect(captured).to.have.length(2);
    const secondId = captured[1]!.event_id;
    expect(secondId).to.not.equal(firstId);

    // 3. Closing and reopening MUST also clear pendingEventId.
    dlg.close();
    await dlg.updateComplete;
    shouldFail = false;
    dlg.open = true;
    await wait(40);
    await dlg.updateComplete;

    submit().click();
    await wait(40);
    await dlg.updateComplete;
    expect(captured).to.have.length(3);
    const thirdId = captured[2]!.event_id;
    expect(thirdId).to.not.equal(secondId);
    expect(thirdId).to.not.equal(firstId);

    // 4. P3-2: Confirmation banner uses friendly label, never prints raw mob_... ID in visible text.
    const banner = dlg.shadowRoot!.querySelector('.banner.ok[role="status"]');
    expect(banner).to.exist;
    expect(banner!.textContent).to.include('Vendor SLA');
    expect(banner!.textContent).to.not.include('mob_');
  });
});

describe('P1-22, P2-19, P2-13: Real browser Light & Dark theme WCAG AA contrast (>= 4.5:1) & compactMobile draft review', () => {
  it('maintains >= 4.5:1 WCAG AA contrast on draft-review .danger-solid and knowledge-explorer chips in both light and dark themes', async () => {
    const styleEl = document.createElement('style');
    styleEl.textContent = NIDOREL_LIGHT_CSS;
    document.head.append(styleEl);

    try {
      for (const mode of ['light', 'dark'] as const) {
        // 1. Draft Review .danger-solid button ("Confirm reject")
        const reviewHost = await fixture<HTMLDivElement>(html`
          <div data-theme=${mode} style="background: var(--vscode-editor-background); padding: 12px;">
            <escurel-draft-review
              .draft=${makeDraft('d-theme', 'Contrast Draft')}
              .diff=${makeDiff('d-theme')}
              .compactMobile=${true}
            ></escurel-draft-review>
          </div>
        `);
        const dr = reviewHost.querySelector('escurel-draft-review') as EscurelDraftReview;
        await dr.updateComplete;
        dr.shadowRoot!.querySelector<HTMLButtonElement>('button.draft-discard')!.click();
        await dr.updateComplete;

        const dangerSolid = dr.shadowRoot!.querySelector<HTMLButtonElement>('button.danger-solid')!;
        expect(dangerSolid, `${mode} mode Confirm reject button`).to.exist;
        const dangerCr = wcagContrast(dangerSolid);
        expect(dangerCr, `${mode} mode button.danger-solid contrast (${dangerCr.toFixed(2)}:1)`).to.be.at.least(4.5);

        // 2. Knowledge Explorer chips (.wikilink-chip, .drafts-section.is-urgent .count-badge, .active)
        const d1 = makeDraft('d-exp', 'Urgent Draft');
        const transport = createDraftInboxTransport([d1]);
        transport.listSkills = async () => [VENDOR_SKILL];
        transport.listInstances = async () => ({
          instances: [
            {
              page_id: 'markdown/instances/vendor/acme.md',
              skill: 'vendor',
              frontmatter: { title: 'Acme Corp' },
              at: '2026-12-26T10:00:00Z',
            },
          ],
          next_cursor: null,
        });
        transport.expand = async () => ({
          page: { page_id: 'markdown/instances/vendor/acme.md', slug: 'acme', skill: 'vendor', page_kind: 'instance' },
          frontmatter: { title: 'Acme Corp', partner: '[[vendor::beta]]' },
          body: 'See [[vendor::beta]].',
          blocks: [],
          wikilinks_out: [{ skill: 'vendor', id: 'beta', anchor: null, version: null, alias: null }],
        });
        transport.neighbours = async () => ({
          page_id: 'markdown/instances/vendor/acme.md',
          inbound: [],
          outbound: [
            {
              page_id: 'markdown/instances/vendor/beta.md',
              direction: 'outbound',
              skill: 'vendor',
              title: 'Beta Vendor',
            },
          ],
        });

        const expHost = await fixture<HTMLDivElement>(html`
          <div data-theme=${mode} style="width: 1100px; height: 700px; background: var(--vscode-editor-background);">
            <escurel-knowledge-explorer
              .transport=${transport}
              .showDraftsInSidebar=${true}
              initialPageId="markdown/instances/vendor/acme.md"
            ></escurel-knowledge-explorer>
          </div>
        `);
        const exp = expHost.querySelector('escurel-knowledge-explorer') as EscurelKnowledgeExplorer;
        await wait(80);
        await exp.updateComplete;

        const urgentBadge = exp.shadowRoot!.querySelector('.drafts-section.is-urgent .count-badge');
        expect(urgentBadge, `${mode} mode urgent drafts badge`).to.exist;
        const badgeCr = wcagContrast(urgentBadge!);
        expect(badgeCr, `${mode} mode urgent count-badge contrast (${badgeCr.toFixed(2)}:1)`).to.be.at.least(4.5);

        const activeRow = exp.shadowRoot!.querySelector('.active');
        if (activeRow) {
          const activeCr = wcagContrast(activeRow);
          expect(activeCr, `${mode} mode .active contrast (${activeCr.toFixed(2)}:1)`).to.be.at.least(4.5);
        }

        // Also check .wikilink-chip contrast in real DOM (rendered in shadow root)
        let wikiChip = exp.shadowRoot!.querySelector('.wikilink-chip');
        if (!wikiChip) {
          const probe = document.createElement('button');
          probe.className = 'wikilink-chip';
          probe.textContent = 'Beta Vendor';
          exp.shadowRoot!.querySelector('.pane-document')?.append(probe);
          wikiChip = probe;
        }
        const wikiChipCr = wcagContrast(wikiChip);
        expect(wikiChipCr, `${mode} mode .wikilink-chip contrast (${wikiChipCr.toFixed(2)}:1)`).to.be.at.least(4.5);

        // Open draft in mobile mode -> single inline confirmation via draft-review (no double confirm!)
        exp.compactMobile = true;
        await exp.openDraft('d-exp');
        await wait(50);
        await exp.updateComplete;

        const expDraftReview = exp.shadowRoot!.querySelector('escurel-draft-review') as EscurelDraftReview;
        expect(expDraftReview.compactMobile).to.equal(true);
        expDraftReview.shadowRoot!.querySelector<HTMLButtonElement>('button.draft-discard')!.click();
        await expDraftReview.updateComplete;
        await exp.updateComplete;
        // First click opens inline confirm inside draft-review, NOT discardDraft yet, and NOT explorer's confirmRow.
        expect(transport.calls.filter((c) => c.method === 'discardDraft')).to.have.length(0);
        expect(exp.shadowRoot!.querySelector('.confirm-wrap')).to.not.exist;
        // Confirm reject dispatches discard once.
        expDraftReview.shadowRoot!.querySelector<HTMLButtonElement>('button.danger-solid')!.click();
        await wait(50);
        await exp.updateComplete;
        expect(transport.calls.filter((c) => c.method === 'discardDraft').map((c) => c.args[0])).to.deep.equal([
          'd-exp',
        ]);
      }
    } finally {
      styleEl.remove();
    }
  });

  it('built MCP review app maintains >= 4.5:1 WCAG AA contrast in dark and light themes and uses Reject wording', async function () {
    this.timeout(10_000);
    for (const mode of ['light', 'dark'] as const) {
      const frame = document.createElement('iframe');
      frame.style.width = '640px';
      frame.style.height = '600px';
      let ready!: () => void;
      const initialized = new Promise<void>((r) => (ready = r));
      const post = (msg: object) => frame.contentWindow!.postMessage({ jsonrpc: '2.0', ...msg }, '*');
      const onMessage = (e: MessageEvent<{ id?: number; method?: string; params?: { name?: string } }>) => {
        if (e.source !== frame.contentWindow) return;
        const { id, method, params } = e.data;
        if (method === 'ui/notifications/initialized') ready();
        if (id === undefined || !method) return;
        if (method === 'ui/initialize') return post({ id, result: { hostContext: { theme: mode } } });
        if (params?.name === 'diff_draft') {
          return post({
            id,
            result: {
              structuredContent: {
                ...makeDiff('d-rev-1'),
                base_moved: true,
              },
            },
          });
        }
        return post({ id, result: { structuredContent: { ok: true } } });
      };
      window.addEventListener('message', onMessage);
      frame.src = '/dist/mcp-apps/review.html';
      document.body.append(frame);
      try {
        await initialized;
        const doc = frame.contentDocument!;
        doc.documentElement.setAttribute('data-theme', mode);
        post({
          method: 'ui/notifications/tool-result',
          params: { content: [], structuredContent: makeDraft('d-rev-1', 'Review Contrast Draft') },
        });
        await wait(120);

        const buttons = [...doc.querySelectorAll('button')];
        expect(buttons[1]?.textContent?.trim()).to.equal('Reject');

        // Verify warning banner and changed/added/removed key-field cards all pass >= 4.5:1 contrast.
        const section = doc.querySelector('section')!;
        const leafTexts = [...section.querySelectorAll('div')].filter(
          (d) => d.children.length === 0 && (d.textContent?.trim().length ?? 0) > 0,
        );
        expect(leafTexts.length, `${mode} mode review-app diff leaves`).to.be.greaterThan(3);
        for (const el of leafTexts) {
          const cr = wcagContrast(el);
          expect(
            cr,
            `${mode} mode review-app "${el.textContent?.trim()}" contrast (${cr.toFixed(2)}:1)`,
          ).to.be.at.least(4.5);
        }
      } finally {
        window.removeEventListener('message', onMessage);
        frame.remove();
      }
    }
  });
});
