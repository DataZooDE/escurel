import '../components/knowledge-explorer/knowledge-explorer';
import type { EscurelKnowledgeExplorer } from '../components/knowledge-explorer/knowledge-explorer';
import { McpAppTransport } from '../transport/mcp-app';

const root = document.getElementById('app') ?? document.body;
const transport = new McpAppTransport();
const el = document.createElement('escurel-knowledge-explorer') as EscurelKnowledgeExplorer;
root.replaceChildren(el);

let initialized = false;
let pendingToolInput: Record<string, unknown> | undefined;

function applyToolInput(params: Record<string, unknown>): void {
  const args = (params.arguments ?? params) as Record<string, unknown>;
  if (typeof args.page_id === 'string') void el.openPage(args.page_id);
  else if (typeof args.skill_id === 'string') el.openSkill(args.skill_id);
  else if (typeof args.draft_id === 'string') void el.openDraft(args.draft_id);
}

transport.onToolInput((params) => {
  if (initialized) applyToolInput(params);
  else pendingToolInput = params;
});

transport.onToolResult((params) => {
  if (initialized && typeof params.page_id === 'string') {
    void el.openPage(params.page_id);
  }
});

const ro = new ResizeObserver(() => {
  transport.notifySizeChange(root.scrollWidth, root.scrollHeight);
});
ro.observe(root);

void (async () => {
  await transport
    .initialize({ name: 'escurel-explorer', version: '0.1.0' })
    .catch(() => undefined);
  initialized = true;
  el.transport = transport;
  if (pendingToolInput) {
    applyToolInput(pendingToolInput);
    pendingToolInput = undefined;
  }
})();
