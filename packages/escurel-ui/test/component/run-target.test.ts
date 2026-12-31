import { expect, fixture, html } from '@open-wc/testing';
import '../../src/components/shared/run-target';
import '../../src/components/shared/trigger-dialog';
import type { EscurelRunTarget } from '../../src/components/shared/run-target';
import type { EscurelTriggerDialog } from '../../src/components/shared/trigger-dialog';
import type { Runtime, Skill } from '../../src/shared/types';
import type { EscurelTransport } from '../../src/transport/types';

const MAC_AIR: Runtime = {
  runner_id: 'macbook-air',
  display_name: 'MacBook Air',
  page_id: 'markdown/instances/escurel-runtime/macbook-air.md',
  status: 'online',
  last_seen: '2026-12-26T05:00:00Z',
  age_s: 5,
  stale_after_s: 90,
  version: '0.15.0',
  live_runs: 0,
  max_concurrent: 4,
  default_harness: 'claude',
  default_thinking: 'high',
  allowed_models: ['*'],
  labels: ['runner:macbook-air', 'host:mac', 'tier:deep'],
  harnesses: [
    {
      name: 'claude',
      available: true,
      default_model: 'opus',
      thinking_levels: ['low', 'medium', 'high', 'max'],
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
  age_s: 8,
  stale_after_s: 90,
  version: '0.15.0',
  live_runs: 1,
  max_concurrent: 2,
  default_harness: 'codex',
  default_thinking: 'medium',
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

const LOCKED_BOX: Runtime = {
  ...BIG_FOX,
  runner_id: 'locked-box',
  display_name: 'Locked Box',
  allowed_models: [],
  labels: ['runner:locked-box'],
  harnesses: [{ name: 'echo', available: true, thinking_levels: [] }],
  default_harness: 'echo',
};

const VENDOR_SKILL: Skill = {
  id: 'vendor',
  title: 'Vendor SLA',
  description: 'Vendor SLA',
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

describe('<escurel-run-target>', () => {
  it('shows 1-click Auto summary collapsed, expands inline tray, hides Harness when 1 harness, adapts Model & Thinking, and shows Reset only when overridden', async () => {
    const el = await fixture<EscurelRunTarget>(html`
      <escurel-run-target
        .skill=${VENDOR_SKILL}
        .runtimes=${[MAC_AIR, BIG_FOX]}
      ></escurel-run-target>
    `);
    await el.updateComplete;

    const root = el.shadowRoot!;
    expect(root.querySelector('.tray')).to.not.exist;
    expect(root.querySelector('.summary-btn')?.textContent).to.include('Auto (2 eligible)');

    // Expand inline tray
    root.querySelector<HTMLButtonElement>('.summary-btn')!.click();
    await el.updateComplete;
    expect(root.querySelector('.tray')).to.exist;
    expect(root.querySelector('[data-action="reset-target"]')).to.not.exist;

    // Pin Linux BigFox (only 1 harness -> Harness row hidden, Model is <select>, Thinking filtered to 3 levels)
    const runnerSelect = root.querySelector<HTMLSelectElement>('select[data-field="runner"]')!;
    runnerSelect.value = 'linux-bigfox';
    runnerSelect.dispatchEvent(new Event('change'));
    await el.updateComplete;

    expect(root.querySelector('[data-field="harness"]')).to.not.exist;
    const modelSelect = root.querySelector<HTMLSelectElement>('select[data-field="model"]')!;
    expect(modelSelect).to.exist;
    const modelOpts = [...modelSelect.options].map((o) => o.value).filter(Boolean);
    expect(modelOpts).to.deep.equal(['gpt-5.4', 'o3']);

    const thinkingSelect = root.querySelector<HTMLSelectElement>('select[data-field="thinking"]')!;
    expect(thinkingSelect.disabled).to.equal(false);
    const thinkingVals = [...thinkingSelect.options].map((o) => o.value).filter(Boolean);
    expect(thinkingVals).to.deep.equal(['low', 'medium', 'high']);

    // Reset button now appears and clears override
    const resetBtn = root.querySelector<HTMLButtonElement>('[data-action="reset-target"]')!;
    expect(resetBtn).to.exist;
    resetBtn.click();
    await el.updateComplete;
    expect(el.selection).to.deep.equal({});
    expect(root.querySelector('[data-action="reset-target"]')).to.not.exist;
  });

  it('shows disabled Locked by runner model input and disabled Thinking for echo/locked runner', async () => {
    const el = await fixture<EscurelRunTarget>(html`
      <escurel-run-target
        .skill=${VENDOR_SKILL}
        .runtimes=${[LOCKED_BOX]}
        .expanded=${true}
      ></escurel-run-target>
    `);
    await el.updateComplete;
    const root = el.shadowRoot!;
    const modelInput = root.querySelector<HTMLInputElement>('input[data-field="model"]')!;
    expect(modelInput).to.exist;
    expect(modelInput.disabled).to.equal(true);
    expect(modelInput.placeholder).to.include('Locked by runner');

    const thinkingSelect = root.querySelector<HTMLSelectElement>('select[data-field="thinking"]')!;
    expect(thinkingSelect.disabled).to.equal(true);
  });

  it('groups incompatible runners under disabled Incompatible optgroup and keeps pinned offline runner selected', async () => {
    const deepSkill: Skill = { ...VENDOR_SKILL, requires: { labels: ['tier:deep'] } };
    const offlineMac = { ...MAC_AIR, status: 'stale', age_s: 840 };
    const el = await fixture<EscurelRunTarget>(html`
      <escurel-run-target
        .skill=${deepSkill}
        .runtimes=${[offlineMac, BIG_FOX]}
        .selection=${{ runnerId: 'macbook-air' }}
        .expanded=${true}
      ></escurel-run-target>
    `);
    await el.updateComplete;
    const root = el.shadowRoot!;
    expect(root.textContent).to.include('MacBook Air (offline)');
    const incompGroup = root.querySelector('optgroup[label="Incompatible"]');
    expect(incompGroup).to.exist;
    expect(incompGroup?.textContent).to.include('missing tier:deep');
    expect(el.selection.runnerId).to.equal('macbook-air');
  });

  it('renders offline Start Runner button and emits escurel-start-runner without expanding tray', async () => {
    const el = await fixture<EscurelRunTarget>(html`
      <escurel-run-target .skill=${VENDOR_SKILL} .runtimes=${[]}></escurel-run-target>
    `);
    await el.updateComplete;
    let started = false;
    el.addEventListener('escurel-start-runner', () => {
      started = true;
    });
    const btn = el.shadowRoot!.querySelector<HTMLButtonElement>('button[data-action="start-runner"]')!;
    expect(btn).to.exist;
    btn.click();
    expect(started).to.equal(true);
    expect(el.shadowRoot!.querySelector('.tray')).to.not.exist;
  });
});

describe('streamlined <escurel-trigger-dialog>', () => {
  it('replaces mode cards and harness pills with segmented toggle + <escurel-run-target> and emits provenance.requires', async () => {
    const captured: unknown[] = [];
    const transport = {
      listRuntimes: async () => ({ runtimes: [MAC_AIR, BIG_FOX] }),
      listInstances: async () => ({ instances: [], next_cursor: null }),
      captureEvent: async (req: unknown) => {
        captured.push(req);
        return { event_id: 'evt-streamlined-1', status: 'inbox' };
      },
    } as unknown as EscurelTransport;

    const dlg = await fixture<EscurelTriggerDialog>(html`
      <escurel-trigger-dialog
        .open=${true}
        .transport=${transport}
        .skills=${[VENDOR_SKILL]}
        skill="vendor"
      ></escurel-trigger-dialog>
    `);
    await new Promise((r) => setTimeout(r, 25));
    await dlg.updateComplete;

    const root = dlg.shadowRoot!;
    expect(root.querySelector('.mode-btn')).to.not.exist;
    expect(root.querySelector('.harness-pills')).to.not.exist;
    expect(root.querySelector('.runner-status')).to.not.exist;

    const target = root.querySelector<EscurelRunTarget>('escurel-run-target')!;
    expect(target).to.exist;
    // Pin MacBook Air + harness codex + thinking high
    target.expanded = true;
    await target.updateComplete;
    const tRoot = target.shadowRoot!;
    const rSel = tRoot.querySelector<HTMLSelectElement>('select[data-field="runner"]')!;
    rSel.value = 'macbook-air';
    rSel.dispatchEvent(new Event('change'));
    await target.updateComplete;
    const hSel = tRoot.querySelector<HTMLSelectElement>('select[data-field="harness"]')!;
    hSel.value = 'codex';
    hSel.dispatchEvent(new Event('change'));
    await target.updateComplete;
    const thSel = tRoot.querySelector<HTMLSelectElement>('select[data-field="thinking"]')!;
    thSel.value = 'high';
    thSel.dispatchEvent(new Event('change'));
    await target.updateComplete;
    await dlg.updateComplete;

    root.querySelector<HTMLButtonElement>('button[data-mode="plan"]')!.click();
    await dlg.updateComplete;
    root.querySelector<HTMLButtonElement>('button[data-action="submit"]')!.click();
    await new Promise((r) => setTimeout(r, 25));
    await dlg.updateComplete;

    expect(captured).to.have.length(1);
    const req = captured[0] as { provenance: Record<string, unknown> };
    expect(req.provenance).to.deep.equal({
      manual: { mode: 'plan', harness: 'codex', thinking: 'high' },
      requires: { harness: 'codex', labels: ['runner:macbook-air'] },
    });
  });

  it('hides the Start Runner button when hideStartRunner is true', async () => {
    const el = await fixture<HTMLElement>(html`
      <escurel-run-target .runtimes=${[]} .hideStartRunner=${true}></escurel-run-target>
    `);
    await (el as unknown as { updateComplete: Promise<boolean> }).updateComplete;
    const btn = el.shadowRoot?.querySelector('button[data-action="start-runner"]');
    expect(btn).to.not.exist;
  });
});
