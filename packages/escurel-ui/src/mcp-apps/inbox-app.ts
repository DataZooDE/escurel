import '../components/inbox-panel/inbox-panel';
import type { EscurelInboxPanel } from '../components/inbox-panel/inbox-panel';
import { McpAppTransport, type McpAppToolResult } from '../transport/mcp-app';

const root = document.getElementById('app') ?? document.body;
const transport = new McpAppTransport();
let mounted: EscurelInboxPanel | undefined;
let pendingEventId: string | undefined;
let pendingError: string | undefined;

function applyToolInput(params: Record<string, unknown>): void {
  const args = (params.arguments ?? params) as Record<string, unknown>;
  if (typeof args.event_id === 'string' && args.event_id.trim()) {
    const id = args.event_id.trim();
    if (mounted) mounted.selectEventById(id);
    else pendingEventId = id;
  }
}

function applyToolResult(result: McpAppToolResult): void {
  if (result.error) {
    if (mounted) mounted.reportError(result.error.message);
    else pendingError = result.error.message;
    return;
  }
  const data = result.data as { event_id?: unknown } | null;
  if (typeof data?.event_id === 'string' && data.event_id.trim()) {
    const id = data.event_id.trim();
    if (mounted) mounted.selectEventById(id);
    else pendingEventId = id;
  }
  if (mounted) void mounted.refresh();
}

transport.onToolInput(applyToolInput);
transport.onToolResult(applyToolResult);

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
  el.inlinePreview = true;
  if (pendingEventId) {
    el.initialEventId = pendingEventId;
    pendingEventId = undefined;
  }
  el.transport = transport;
  mounted = el;
  root.replaceChildren(el);
  if (pendingError) {
    el.reportError(pendingError);
    pendingError = undefined;
  }
})();
