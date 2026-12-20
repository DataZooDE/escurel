import '../components/knowledge-explorer/knowledge-explorer';
import type { EscurelKnowledgeExplorer } from '../components/knowledge-explorer/knowledge-explorer';
import { McpAppTransport } from '../transport/mcp-app';

const root = document.getElementById('app') ?? document.body;
const transport = new McpAppTransport();
const el = document.createElement('escurel-knowledge-explorer') as EscurelKnowledgeExplorer;
el.transport = transport;
root.replaceChildren(el);

transport.onToolInput((params) => {
  const args = (params.arguments ?? params) as Record<string, unknown>;
  if (typeof args.page_id === 'string') void el.openPage(args.page_id);
  else if (typeof args.skill_id === 'string') el.openSkill(args.skill_id);
  else if (typeof args.draft_id === 'string') void el.openDraft(args.draft_id);
});

const ro = new ResizeObserver(() => {
  transport.notifySizeChange(root.scrollWidth, root.scrollHeight);
});
ro.observe(root);

void transport.initialize({ name: 'escurel-explorer', version: '0.1.0' }).catch(() => undefined);
