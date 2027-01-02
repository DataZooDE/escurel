import { expect, fixture, html } from '@open-wc/testing';
import { bindInboxPanel, type EscurelInboxPanel } from '../../webview/inbox/main';

describe('VS Code Inbox webview bridge (P1-14)', () => {
  it('forwards escurel-wikilink and escurel-quick-capture events to the VS Code host', async () => {
    const el = await fixture<EscurelInboxPanel>(html`<escurel-inbox-panel></escurel-inbox-panel>`);
    const posted: unknown[] = [];
    const api = {
      postMessage(msg: unknown) {
        posted.push(msg);
      },
      getState: () => undefined,
      setState: () => undefined,
    };

    const dispose = bindInboxPanel(el, api, window);
    try {
      expect(posted).to.deep.include({ type: 'escurel-inbox-ready' });

      el.dispatchEvent(
        new CustomEvent('escurel-wikilink', {
          detail: '[[customer::alpina]]',
          bubbles: true,
          composed: true,
        }),
      );
      el.dispatchEvent(
        new CustomEvent('escurel-wikilink', {
          detail: { wikilink: 'supplier::meier' },
          bubbles: true,
          composed: true,
        }),
      );
      el.dispatchEvent(
        new CustomEvent('escurel-quick-capture', {
          bubbles: true,
          composed: true,
        }),
      );

      expect(posted).to.deep.include({
        type: 'escurel-wikilink',
        wikilink: '[[customer::alpina]]',
      });
      expect(posted).to.deep.include({
        type: 'escurel-wikilink',
        wikilink: 'supplier::meier',
      });
      expect(posted).to.deep.include({ type: 'escurel-quick-capture' });
    } finally {
      dispose();
    }
  });

  it('refreshes and selects event when receiving escurel-refresh-inbox from host', async () => {
    const el = await fixture<EscurelInboxPanel>(html`<escurel-inbox-panel></escurel-inbox-panel>`);
    let refreshed = 0;
    let selected = '';
    el.refresh = async () => {
      refreshed += 1;
    };
    el.selectEventById = (id: string) => {
      selected = id;
    };

    const dispose = bindInboxPanel(
      el,
      { postMessage: () => undefined, getState: () => undefined, setState: () => undefined },
      window,
    );
    try {
      window.dispatchEvent(
        new MessageEvent('message', {
          data: { type: 'escurel-refresh-inbox', eventId: 'evt-42' },
        }),
      );
      expect(selected).to.equal('evt-42');
      expect(refreshed).to.equal(1);
    } finally {
      dispose();
    }
  });
});
