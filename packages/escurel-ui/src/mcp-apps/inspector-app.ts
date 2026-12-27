import '../components/inspector/inspector-shell';
import type { EscurelInspectorShell, InspectorTab } from '../components/inspector/inspector-shell';
import { McpAppTransport } from '../transport/mcp-app';

const root = document.getElementById('app') ?? document.body;
const transport = new McpAppTransport();
let mounted: EscurelInspectorShell | undefined;
let pendingToolInput: Record<string, unknown> | undefined;

const VALID_TABS = new Set<InspectorTab>([
  'markdown',
  'tools',
  'agents',
  'runtimes',
  'backends',
  'webhooks',
]);

function applyToolInput(el: EscurelInspectorShell, params: Record<string, unknown>): void {
  const args = (params.arguments ?? params) as Record<string, unknown>;
  if (typeof args.tab === 'string' && VALID_TABS.has(args.tab as InspectorTab)) {
    el.activeTab = args.tab as InspectorTab;
  }
  if (typeof args.markdown === 'string') el.markdownSource = args.markdown;
  if (typeof args.ref === 'string') el.initialQueryRef = args.ref;
}

transport.onToolInput((params) => {
  if (mounted) applyToolInput(mounted, params);
  else pendingToolInput = params;
});

const ro = new ResizeObserver(() => {
  transport.notifySizeChange(root.scrollWidth, root.scrollHeight);
});
ro.observe(root);

void (async () => {
  // SEP-1865: initialize host handshake BEFORE mounting the component.
  await transport
    .initialize({ name: 'escurel-inspector', version: '0.1.0' })
    .catch(() => undefined);
  const el = document.createElement('escurel-inspector-shell') as EscurelInspectorShell;
  el.transport = transport;
  mounted = el;
  root.replaceChildren(el);
  if (pendingToolInput) {
    applyToolInput(el, pendingToolInput);
    pendingToolInput = undefined;
  }
})();
