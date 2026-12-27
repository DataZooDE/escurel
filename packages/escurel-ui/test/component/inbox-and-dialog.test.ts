import { expect, fixture, html } from '@open-wc/testing';
import '../../src/components/inbox-panel/inbox-panel';
import '../../src/components/shared/trigger-dialog';
import '../../src/components/inspector/inspector-shell';
import type { EscurelInboxPanel } from '../../src/components/inbox-panel/inbox-panel';
import type { EscurelTriggerDialog } from '../../src/components/shared/trigger-dialog';
import type { EscurelInspectorShell } from '../../src/components/inspector/inspector-shell';
import type { EscurelTransport } from '../../src/transport';
import { finishedRun, runEvent } from '../fixtures/run-events';

const wait = () => new Promise((r) => setTimeout(r, 40));

async function inbox(over: Record<string, unknown> = {}) {
  const transport = {
    listRuntimes: async () => ({ runtimes: [] }),
    listInbox: async () => ({ events: [], has_more: false }),
    listEvents: async () => ({ events: finishedRun('r1'), has_more: true, next_cursor: 'c1' }),
    ...over,
  } as unknown as EscurelTransport;
  const el = await fixture<EscurelInboxPanel>(html`<escurel-inbox-panel .transport=${transport}></escurel-inbox-panel>`);
  await wait();
  const root = el.shadowRoot!;
  const button = (label: string) =>
    [...root.querySelectorAll('button')].find((b) => b.textContent!.trim() === label)!;
  return { el, root, button };
}

describe('<escurel-inbox-panel> event log (UI-29, UI-36)', () => {
  it('reads events as sentences with the raw body folded away', async () => {
    const { root } = await inbox();
    root.querySelector<HTMLButtonElement>('[data-tab="log"]')!.click();
    await wait();
    const cards = [...root.querySelectorAll('.event-card')];
    expect(cards[0]!.querySelector('.event-body')!.textContent).to.include('Run done. Recorded one learning.');
    expect(cards[0]!.querySelector('details')!.open).to.equal(false);
    expect(cards[2]!.textContent).to.not.include('{}');
    expect(root.querySelector('.filter-bar label')!.textContent!.trim()).to.equal('Filter by skill');
  });

  it('shows an error when Load more or Apply fails', async () => {
    let fail = false;
    const { root, button } = await inbox({
      listEvents: async () => {
        if (fail) throw new Error('gateway is busy');
        return { events: finishedRun('r1'), has_more: true, next_cursor: 'c1' };
      },
    });
    root.querySelector<HTMLButtonElement>('[data-tab="log"]')!.click();
    await wait();
    fail = true;
    button('Load more').click();
    await wait();
    expect(root.querySelector('[role="alert"]')!.textContent).to.include('gateway is busy');
  });

  it('keeps rows already paged in when it refreshes', async () => {
    const { el, root, button } = await inbox({
      listInbox: async (req: { cursor?: string }) =>
        req.cursor
          ? { events: [runEvent('r2', 'older', {}, { label_skill: 'claim' })], has_more: false }
          : { events: [runEvent('r1', 'newer', {}, { label_skill: 'claim' })], has_more: true, next_cursor: 'c1' },
    });
    button('Load more').click();
    await wait();
    await el.refresh();
    await wait();
    expect(root.querySelectorAll('.inbox-row')).to.have.length(2);
  });

  it('moves between tabs with the arrow keys', async () => {
    const { root } = await inbox();
    const tab = (id: string) => root.querySelector<HTMLButtonElement>(`[data-tab="${id}"]`)!;
    tab('inbox').focus();
    tab('inbox').dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true }));
    await wait();
    expect(root.activeElement === tab('log')).to.equal(true);
    expect(tab('log').getAttribute('aria-selected')).to.equal('true');
    expect(root.querySelector(`#${tab('log').getAttribute('aria-controls')}`)!.getAttribute('role')).to.equal('tabpanel');
  });
});

describe('<escurel-trigger-dialog> focus (UI-40)', () => {
  it('takes focus, makes the page inert, and gives focus back on Escape', async () => {
    const wrap = await fixture<HTMLElement>(
      html`<div><button id="opener">Open</button><escurel-trigger-dialog></escurel-trigger-dialog></div>`,
    );
    const opener = wrap.querySelector<HTMLButtonElement>('#opener')!;
    const el = wrap.querySelector<EscurelTriggerDialog>('escurel-trigger-dialog')!;
    opener.focus();
    el.open = true;
    await wait();
    const dialog = el.shadowRoot!.querySelector<HTMLDialogElement>('dialog')!;
    expect(dialog.matches(':modal')).to.equal(true);
    expect(Boolean(el.shadowRoot!.activeElement)).to.equal(true);
    dialog.dispatchEvent(new Event('cancel', { cancelable: true }));
    await wait();
    expect(el.open).to.equal(false);
    expect(document.activeElement === opener).to.equal(true);
  });

  it('synchronously closes the modal dialog when clicking Start Local Runner', async () => {
    const wrap = await fixture<HTMLElement>(
      html`<div><button id="opener">Open</button><escurel-trigger-dialog></escurel-trigger-dialog></div>`,
    );
    const el = wrap.querySelector<EscurelTriggerDialog>('escurel-trigger-dialog')!;
    el.open = true;
    await wait();
    const dialog = el.shadowRoot!.querySelector<HTMLDialogElement>('dialog')!;
    expect(dialog.matches(':modal')).to.equal(true);

    let dialogOpenDuringStartRunner: boolean | undefined;
    let closeFired = false;
    el.addEventListener('escurel-start-runner', () => {
      dialogOpenDuringStartRunner = dialog.open;
    });
    el.addEventListener('escurel-close', () => {
      closeFired = true;
    });

    const runTarget = el.shadowRoot!.querySelector('escurel-run-target')!;
    const startBtn = runTarget.shadowRoot!.querySelector<HTMLButtonElement>('button[data-action="start-runner"]')!;
    startBtn.click();
    expect(dialogOpenDuringStartRunner).to.equal(false);
    expect(closeFired).to.equal(true);
    expect(el.open).to.equal(false);
    await wait();
    expect(dialog.open).to.equal(false);
  });

  it('closes the modal dialog when disconnected from the DOM', async () => {
    const wrap = await fixture<HTMLElement>(
      html`<div><escurel-trigger-dialog></escurel-trigger-dialog></div>`,
    );
    const el = wrap.querySelector<EscurelTriggerDialog>('escurel-trigger-dialog')!;
    el.open = true;
    await wait();
    const dialog = el.shadowRoot!.querySelector<HTMLDialogElement>('dialog')!;
    expect(dialog.open).to.equal(true);
    el.remove();
    expect(dialog.open).to.equal(false);
  });
});

describe('<escurel-inspector-shell> defaults (UI-38)', () => {
  it('starts empty instead of with demo data', async () => {
    const el = await fixture<EscurelInspectorShell>(html`<escurel-inspector-shell></escurel-inspector-shell>`);
    expect(el.markdownSource).to.equal('');
    expect(el.initialQueryRef).to.equal('');
  });
});
