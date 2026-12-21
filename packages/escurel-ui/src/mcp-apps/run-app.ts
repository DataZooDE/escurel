import '../components/runs-panel/runs-panel';
import type { EscurelRunsPanel } from '../components/runs-panel/runs-panel';
import { McpAppTransport } from '../transport/mcp-app';

const root = document.getElementById('app') ?? document.body;
const transport = new McpAppTransport();
let mounted: EscurelRunsPanel | undefined;
let pendingToolInput: Record<string, unknown> | undefined;

function applyToolInput(el: EscurelRunsPanel, params: Record<string, unknown>): void {
  const args = (params.arguments ?? params) as Record<string, unknown>;
  if (typeof args.run_id === 'string' && args.run_id.trim()) {
    el.initialRunId = args.run_id;
    void el.loadRun(args.run_id);
  }
}

transport.onToolInput((params) => {
  if (mounted) applyToolInput(mounted, params);
  else pendingToolInput = params;
});

transport.onToolResult((params) => {
  if (mounted && typeof params.run_id === 'string' && params.run_id.trim()) {
    mounted.initialRunId = params.run_id;
    void mounted.loadRun(params.run_id);
  }
});

const ro = new ResizeObserver(() => {
  transport.notifySizeChange(root.scrollWidth, root.scrollHeight);
});
ro.observe(root);

void (async () => {
  // SEP-1865: initialize host handshake BEFORE mounting the component.
  await transport
    .initialize({ name: 'escurel-run', version: '0.1.0' })
    .catch(() => undefined);
  const el = document.createElement('escurel-runs-panel') as EscurelRunsPanel;
  el.transport = transport;
  mounted = el;
  root.replaceChildren(el);
  if (pendingToolInput) {
    applyToolInput(el, pendingToolInput);
    pendingToolInput = undefined;
  }
})();
