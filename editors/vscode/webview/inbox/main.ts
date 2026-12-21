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
}
