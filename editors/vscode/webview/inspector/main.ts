import { VsCodeTransport } from '@escurel/ui/transport';
import { vscodeApi } from '../shared/vscode-api';
import './inspector';
import type { EscurelInspectorShell } from './inspector';

export { EscurelInspectorShell } from './inspector';

// Inside VS Code: bind <escurel-inspector-shell> to the host extension via VsCodeTransport.
// Zero bearer tokens or API keys ever enter webview JS.
const api = vscodeApi();
if (api) {
  const el = (document.querySelector('escurel-inspector-shell') ??
    document.body.appendChild(
      document.createElement('escurel-inspector-shell'),
    )) as EscurelInspectorShell;
  el.transport = new VsCodeTransport(api);
}
