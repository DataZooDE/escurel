import { expect, fixture, html } from '@open-wc/testing';
import '../../src/components/inbox-panel/inbox-panel';
import '../../src/components/runs-panel/runs-panel';
import type { EscurelInboxPanel } from '../../src/components/inbox-panel/inbox-panel';
import type { EscurelRunsPanel } from '../../src/components/runs-panel/runs-panel';
import type { EscurelRunTarget } from '../../src/components/shared/run-target';
import type { EscurelTriggerDialog } from '../../src/components/shared/trigger-dialog';
import type { EscurelTransport } from '../../src/transport/types';
import type { Event as EscurelEvent, Runtime, Skill } from '../../src/shared/types';
import { finishedRun, runEvent } from '../fixtures/run-events';

const MAC_AIR: Runtime = {
  runner_id: 'macbook-air',
  display_name: 'MacBook Air',
  page_id: 'markdown/instances/escurel-runtime/macbook-air.md',
  status: 'online',
  last_seen: '2026-12-26T05:00:00Z',
  age_s: 8,
  stale_after_s: 90,
  version: '0.15.0',
  live_runs: 1,
  max_concurrent: 4,
  default_harness: 'claude',
  default_thinking: 'high',
  exclusive: true,
  allowed_models: ['*'],
  labels: ['runner:macbook-air', 'ledger:abc123', 'escurel:internal', 'host:mac', 'tier:deep'],
  harnesses: [
    {
      name: 'claude',
      available: true,
      default_model: 'opus',
      thinking_levels: ['low', 'medium', 'high', 'max'],
      supports_inject: true,
    },
    {
      name: 'codex',
      available: true,
      default_model: 'gpt-5.4',
      thinking_levels: ['low', 'medium', 'high'],
    },
  ],
};

const BIG_FOX: Runtime = {
  runner_id: 'linux-bigfox',
  display_name: 'Linux BigFox',
  page_id: 'markdown/instances/escurel-runtime/linux-bigfox.md',
  status: 'online',
  last_seen: '2026-12-26T05:00:00Z',
  age_s: 12,
  stale_after_s: 90,
  version: '0.15.0',
  live_runs: 0,
  max_concurrent: 2,
  default_harness: 'codex',
  default_thinking: 'medium',
  exclusive: false,
  allowed_models: ['gpt-5.4', 'o3'],
  labels: ['runner:linux-bigfox', 'host:linux'],
  harnesses: [
    {
      name: 'codex',
      available: true,
      default_model: 'gpt-5.4',
      thinking_levels: ['low', 'medium', 'high'],
    },
  ],
};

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

const settle = async (el: { updateComplete: Promise<boolean> }, ms = 40) => {
  await new Promise((r) => setTimeout(r, ms));
  await el.updateComplete;
};

describe('Wave 3 Inbox anti-slop & <escurel-run-target>', () => {
  it('hides passive green runner-online pill when online, shows quiet amber Runner offline · Start when 0 online, and opens streamlined <escurel-trigger-dialog> for + Run Skill', async () => {
    const captured: unknown[] = [];
    const assignedEv: EscurelEvent = {
      event_id: 'evt-assigned-1',
      at: '2026-12-26T05:00:00Z',
      source: 'webhook',
      mime: 'text/plain',
      label_skill: 'vendor',
      instance_page_id: 'markdown/instances/vendor/acme.md',
      status: 'inbox',
      title: 'Acme SLA warning',
      body: 'On-time delivery dipped below 99%.',
      provenance: null,
      kind: 'user',
      root_event_id: null,
      run_id: null,
    };
    const unassignedEv: EscurelEvent = {
      ...assignedEv,
      event_id: 'evt-unassigned-1',
      title: 'Unmatched invoice PDF',
      instance_page_id: null,
    };

    const makeTransport = (runtimes: Runtime[]) =>
      ({
        listTools: async () => ['list_inbox', 'capture_event', 'assign_event'],
        listSkills: async () => [VENDOR_SKILL],
        listRuntimes: async () => ({ runtimes }),
        listInbox: async () => ({ events: [assignedEv, unassignedEv], has_more: false }),
        listInstances: async () => ({ instances: [], next_cursor: null }),
        expand: async (pageId: string) => ({
          page: { page_id: pageId, slug: 'acme', skill: 'vendor', page_kind: 'instance' },
          frontmatter: { title: 'Acme Corp' },
          body: '',
          blocks: [],
          wikilinks_out: [],
        }),
        search: async () => ({ hits: [], granularity: 'block' }),
        captureEvent: async (req: unknown) => {
          captured.push(req);
          return { event_id: 'evt-new-1', status: 'inbox', label_skill: 'vendor' };
        },
      }) as unknown as EscurelTransport;

    // 1. Online: NO passive green "runner online" pill
    const elOn = await fixture<EscurelInboxPanel>(
      html`<escurel-inbox-panel .transport=${makeTransport([MAC_AIR, BIG_FOX])}></escurel-inbox-panel>`,
    );
    await settle(elOn, 60);

    const rootOn = elOn.shadowRoot!;
    expect(rootOn.querySelector('.runner-pill.online')).to.not.exist;
    expect(rootOn.querySelector('.capture-drawer')).to.not.exist;

    // + Run Skill opens streamlined <escurel-trigger-dialog> (never .capture-drawer)
    rootOn.querySelector<HTMLButtonElement>('button[data-action="toggle-capture"]')!.click();
    await elOn.updateComplete;
    expect(rootOn.querySelector('.capture-drawer')).to.not.exist;
    const dlg = rootOn.querySelector<EscurelTriggerDialog>('escurel-trigger-dialog')!;
    expect(dlg).to.exist;
    expect(dlg.open).to.equal(true);
    dlg.close();
    await elOn.updateComplete;

    // Select assigned item -> Assigned Card embeds <escurel-run-target compact> beside Plan / Run Vendor
    rootOn.querySelector<HTMLButtonElement>('.inbox-row[data-event-id="evt-assigned-1"]')!.click();
    await settle(elOn);
    const assignedTarget = rootOn.querySelector<EscurelRunTarget>('.assigned-card escurel-run-target[compact]')!;
    expect(assignedTarget).to.exist;
    assignedTarget.expanded = true;
    await assignedTarget.updateComplete;
    const rSel = assignedTarget.shadowRoot!.querySelector<HTMLSelectElement>('select[data-field="runner"]')!;
    rSel.value = 'macbook-air';
    rSel.dispatchEvent(new Event('change'));
    await assignedTarget.updateComplete;
    const thSel = assignedTarget.shadowRoot!.querySelector<HTMLSelectElement>('select[data-field="thinking"]')!;
    thSel.value = 'max';
    thSel.dispatchEvent(new Event('change'));
    await assignedTarget.updateComplete;

    rootOn.querySelector<HTMLButtonElement>('button[data-run-assigned="evt-assigned-1"]')!.click();
    await settle(elOn);
    expect(captured).to.have.length(1);
    const assignedPayload = captured[0] as { provenance: Record<string, unknown> };
    expect(assignedPayload.provenance).to.deep.equal({
      manual: { mode: 'run', thinking: 'max' },
      requires: { labels: ['runner:macbook-air'] },
      triggered_from_event_id: 'evt-assigned-1',
    });

    // Select unassigned item -> Ask Harness uses [ Suggest first | Auto-assign ] + <escurel-run-target>, zero pill farms
    rootOn.querySelector<HTMLButtonElement>('.inbox-row[data-event-id="evt-unassigned-1"]')!.click();
    await settle(elOn);
    rootOn.querySelector<HTMLButtonElement>('button[data-assist-mode="harness"]')!.click();
    await elOn.updateComplete;
    const assistBox = rootOn.querySelector('[data-assist-panel="evt-unassigned-1"]')!;
    expect(assistBox.querySelectorAll('.filter-chip')).to.have.length(0);
    expect(assistBox.querySelector('button[data-triage-mode="plan"]')).to.exist;
    expect(assistBox.querySelector('button[data-triage-mode="run"]')).to.exist;
    expect(assistBox.querySelector('escurel-run-target')).to.exist;

    // 2. Offline: quiet amber "Runner offline · Start" button in header/tab bar
    const elOff = await fixture<EscurelInboxPanel>(
      html`<escurel-inbox-panel .transport=${makeTransport([])}></escurel-inbox-panel>`,
    );
    await settle(elOff, 60);
    let started = false;
    elOff.addEventListener('escurel-start-runner', () => {
      started = true;
    });
    const offlineBtn = elOff.shadowRoot!.querySelector<HTMLButtonElement>('.runner-offline-btn[data-action="start-runner"]')!;
    expect(offlineBtn).to.exist;
    expect(offlineBtn.textContent).to.include('Runner offline');
    offlineBtn.click();
    expect(started).to.equal(true);
  });
});

describe('Wave 3 Runs Panel popover & Run Detail runner metadata', () => {
  it('upgrades details.runner-info popover with display_name, slots, defaults, filtered user labels, and exclusive tag; displays runner + thinking in Run Detail while keeping .run-log-strip intact', async () => {
    const RUN_ID = '01RUNWAVE30001';
    const events = [
      runEvent(
        RUN_ID,
        'run-finished',
        {
          status: 'processed',
          harness: 'claude',
          model: 'opus',
          thinking: 'high',
          runner_id: 'macbook-air',
          summary: 'Checked vendor SLA.',
        },
        {
          provenance: {
            runner: {
              skill: 'vendor',
              harness: 'claude',
              model: 'opus',
              thinking: 'high',
              runner_id: 'macbook-air',
            },
          },
        },
      ),
      ...finishedRun(RUN_ID).slice(1),
    ];

    const transport = {
      listRuntimes: async () => ({ runtimes: [MAC_AIR, BIG_FOX] }),
      listSkills: async () => [VENDOR_SKILL],
      listEvents: async () => ({ events, has_more: false }),
      listLineage: async (req: { root_event_id: string }) => ({
        root_event_id: req.root_event_id,
        nodes: [
          { id: req.root_event_id, type: 'event', parent: null, state: 'processed', title: 'SLA audit' },
          { id: RUN_ID, type: 'run', parent: req.root_event_id, state: 'processed', skill: 'vendor' },
        ],
      }),
      getRunToolCalls: async () => ({ run_id: RUN_ID, calls: [], next_after: null }),
      fetchRunTranscript: async () => ({ blob: null }),
    } as unknown as EscurelTransport;

    const el = await fixture<EscurelRunsPanel>(
      html`<escurel-runs-panel .transport=${transport} initialRunId=${RUN_ID}></escurel-runs-panel>`,
    );
    await settle(el, 60);

    // .run-log-strip MUST stay intact
    expect(el.shadowRoot!.querySelector('.run-log-strip')).to.exist;

    // Popover shows display_name, slots, default harness · model · thinking, user labels (NOT runner:*/ledger:*/escurel:*), exclusive tag
    const popover = el.shadowRoot!.querySelector('.runner-popover')!;
    const popText = popover.textContent ?? '';
    expect(popText).to.include('MacBook Air');
    expect(popText).to.include('1/4');
    expect(popText).to.include('claude');
    expect(popText).to.include('opus');
    expect(popText).to.include('high');
    expect(popText).to.include('host:mac');
    expect(popText).to.include('tier:deep');
    expect(popText).to.include('exclusive');
    expect(popText).to.not.include('runner:macbook-air');
    expect(popText).to.not.include('ledger:abc123');
    expect(popText).to.not.include('escurel:internal');

    // Run Detail displays resolved runner display_name, harness, model, thinking
    const detailRoot = el.shadowRoot!.querySelector('escurel-run-detail')!.shadowRoot!;
    const metaText = detailRoot.querySelector('.meta')?.textContent ?? '';
    expect(metaText).to.include('claude');
    expect(metaText).to.include('opus');
    expect(metaText).to.include('high');
    expect(metaText).to.include('MacBook Air');
  });
});
