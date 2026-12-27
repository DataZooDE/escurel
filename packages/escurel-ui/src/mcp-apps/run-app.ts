import '../components/runs-panel/runs-panel';
import type { EscurelRunsPanel } from '../components/runs-panel/runs-panel';
import { McpAppTransport, type McpAppToolResult } from '../transport/mcp-app';

const root = document.getElementById('app') ?? document.body;
const transport = new McpAppTransport();
let mounted: EscurelRunsPanel | undefined;
let pendingToolInput: Record<string, unknown> | undefined;
let pendingToolResult: McpAppToolResult | undefined;

function applyToolInput(el: EscurelRunsPanel, params: Record<string, unknown>): void {
  const args = (params.arguments ?? params) as Record<string, unknown>;
  if (typeof args.run_id === 'string' && args.run_id.trim()) {
    // The panel loads the run itself when this changes.
    el.initialRunId = args.run_id;
  }
}

transport.onToolInput((params) => {
  if (mounted) applyToolInput(mounted, params);
  else pendingToolInput = params;
});

function applyToolResult(el: EscurelRunsPanel, result: McpAppToolResult): void {
  if (result.error) {
    el.reportError(result.error.message);
    return;
  }
  const runId = (result.data as { run_id?: unknown } | null)?.run_id;
  if (typeof runId !== 'string' || !runId.trim() || runId === el.initialRunId) return;
  el.initialRunId = runId;
}

transport.onToolResult((result) => {
  if (mounted) applyToolResult(mounted, result);
  else pendingToolResult = result;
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
  if (pendingToolResult) {
    applyToolResult(el, pendingToolResult);
    pendingToolResult = undefined;
  }
})();
