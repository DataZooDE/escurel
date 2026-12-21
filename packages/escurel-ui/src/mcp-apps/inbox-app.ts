import '../components/inbox-panel/inbox-panel';
import type { EscurelInboxPanel } from '../components/inbox-panel/inbox-panel';
import { McpAppTransport } from '../transport/mcp-app';

const root = document.getElementById('app') ?? document.body;
const transport = new McpAppTransport();
let mounted: EscurelInboxPanel | undefined;

transport.onToolResult(() => {
  if (mounted) void mounted.refresh();
});

const ro = new ResizeObserver(() => {
  transport.notifySizeChange(root.scrollWidth, root.scrollHeight);
});
ro.observe(root);

void (async () => {
  // SEP-1865: initialize host handshake BEFORE mounting the component.
  await transport
    .initialize({ name: 'escurel-inbox', version: '0.1.0' })
    .catch(() => undefined);
  const el = document.createElement('escurel-inbox-panel') as EscurelInboxPanel;
  el.transport = transport;
  mounted = el;
  root.replaceChildren(el);
})();
