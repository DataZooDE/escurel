import { VsCodeTransport } from '@escurel/ui/transport';
import { vscodeApi, type VsCodeApi } from '../shared/vscode-api';
import './inbox';
import type { EscurelInboxPanel } from './inbox';

export { EscurelInboxPanel } from './inbox';

function extractWikilink(detail: unknown): string {
  if (typeof detail === 'string') return detail.trim();
  if (detail && typeof detail === 'object' && 'wikilink' in detail) {
    const raw = (detail as { wikilink?: unknown }).wikilink;
    return typeof raw === 'string' ? raw.trim() : '';
  }
  return '';
}

/**
 * Bind `<escurel-inbox-panel>` to the VS Code extension host via `VsCodeTransport`.
 * Zero bearer tokens or API keys ever enter webview JS.
 */
export function bindInboxPanel(
  el: EscurelInboxPanel,
  api: VsCodeApi,
  win: Window = window,
): () => void {
  const transport = new VsCodeTransport(api, win);
  el.transport = transport;

  const onOpenPage = (e: Event) => {
    const detail = (e as CustomEvent<{ pageId?: string }>).detail;
    if (detail?.pageId) {
      api.postMessage({ type: 'escurel-open-page', pageId: detail.pageId });
    }
  };

  const onOpenRun = (e: Event) => {
    const detail = (e as CustomEvent<{ runId?: string; eventId?: string }>).detail;
    api.postMessage({ type: 'escurel-open-run', detail });
  };

  const onStartRunner = () => {
    api.postMessage({ type: 'escurel-start-runner' });
  };

  const onWikilink = (e: Event) => {
    const wikilink = extractWikilink((e as CustomEvent<unknown>).detail);
    if (wikilink) {
      api.postMessage({ type: 'escurel-wikilink', wikilink });
    }
  };

  const onQuickCapture = () => {
    api.postMessage({ type: 'escurel-quick-capture' });
  };

  const onMessage = (e: MessageEvent) => {
    const msg = e.data as { type?: string; eventId?: string } | undefined;
    if (msg?.type === 'escurel-select-event' && typeof msg.eventId === 'string') {
      el.selectEventById(msg.eventId);
    } else if (msg?.type === 'escurel-refresh-inbox') {
      if (typeof msg.eventId === 'string' && msg.eventId) {
        el.selectEventById(msg.eventId);
      }
      void el.refresh();
    }
  };

  el.addEventListener('escurel-open-page', onOpenPage);
  el.addEventListener('escurel-open-run', onOpenRun);
  el.addEventListener('escurel-start-runner', onStartRunner);
  el.addEventListener('escurel-wikilink', onWikilink);
  el.addEventListener('escurel-quick-capture', onQuickCapture);
  win.addEventListener('message', onMessage);

  api.postMessage({ type: 'escurel-inbox-ready' });

  return () => {
    el.removeEventListener('escurel-open-page', onOpenPage);
    el.removeEventListener('escurel-open-run', onOpenRun);
    el.removeEventListener('escurel-start-runner', onStartRunner);
    el.removeEventListener('escurel-wikilink', onWikilink);
    el.removeEventListener('escurel-quick-capture', onQuickCapture);
    win.removeEventListener('message', onMessage);
    transport.dispose();
  };
}

const api = vscodeApi();
if (api) {
  const el = (document.querySelector('escurel-inbox-panel') ??
    document.body.appendChild(
      document.createElement('escurel-inbox-panel'),
    )) as EscurelInboxPanel;
  bindInboxPanel(el, api, window);
}
