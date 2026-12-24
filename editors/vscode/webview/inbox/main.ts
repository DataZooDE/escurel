import { VsCodeTransport } from '@escurel/ui/transport';
import { vscodeApi } from '../shared/vscode-api';
import './inbox';
import type { EscurelInboxPanel } from './inbox';

export { EscurelInboxPanel } from './inbox';

// Inside VS Code: bind <escurel-inbox-panel> to the host extension via VsCodeTransport.
// Zero bearer tokens or API keys ever enter webview JS.
const api = vscodeApi();
if (api) {
  const el = (document.querySelector('escurel-inbox-panel') ??
    document.body.appendChild(
      document.createElement('escurel-inbox-panel'),
    )) as EscurelInboxPanel;
  el.transport = new VsCodeTransport(api);

  el.addEventListener('escurel-open-page', (e: Event) => {
    const detail = (e as CustomEvent<{ pageId?: string }>).detail;
    if (detail?.pageId) {
      api.postMessage({ type: 'escurel-open-page', pageId: detail.pageId });
    }
  });

  el.addEventListener('escurel-open-run', (e: Event) => {
    const detail = (e as CustomEvent<{ runId?: string; eventId?: string }>).detail;
    api.postMessage({ type: 'escurel-open-run', detail });
  });

  el.addEventListener('escurel-start-runner', () => {
    api.postMessage({ type: 'escurel-start-runner' });
  });

  window.addEventListener('message', (e: MessageEvent) => {
    const msg = e.data as { type?: string; eventId?: string } | undefined;
    if (msg?.type === 'escurel-select-event' && typeof msg.eventId === 'string') {
      el.selectEventById(msg.eventId);
    }
  });

  api.postMessage({ type: 'escurel-inbox-ready' });
}
