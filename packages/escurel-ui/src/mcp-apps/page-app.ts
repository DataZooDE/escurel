import '../components/page-as-ui/page-as-ui';
import type { EscurelPageAsUi } from '../components/page-as-ui/page-as-ui';
import { buildPageModel } from '../shared/page';
import type { ExpandResponse, Skill } from '../shared/types';
import { McpAppTransport } from '../transport/mcp-app';
import { unwrapMcpToolResult } from '../transport/types';

const root = document.getElementById('app') ?? document.body;
const transport = new McpAppTransport();
const el = document.createElement('escurel-page-as-ui') as EscurelPageAsUi;
root.replaceChildren(el);

function fallbackSkill(id: string): Skill {
  return {
    id: id || 'page',
    description: '',
    required_frontmatter: [],
    optional_frontmatter: [],
    is_event_typed: false,
    visibility: 'public',
    owner_field: null,
    backend: { kind: 'git' },
    capabilities: { writable: true, granularity: 'page', search: 'hybrid', supports_crdt: false },
    layer: 'overlay',
    autonomy: 'review',
  };
}

function hydratePage(raw: unknown): void {
  const expanded = unwrapMcpToolResult<ExpandResponse>(raw);
  if (!expanded?.page) return;
  const skillId = expanded.page.skill ?? 'page';
  el.model = buildPageModel(expanded, fallbackSkill(skillId));
  transport.notifySizeChange(root.scrollWidth, root.scrollHeight);
}

transport.onToolResult((params) => hydratePage(params));
transport.onToolInput((params) => {
  const args = (params.arguments ?? params) as Record<string, unknown>;
  if (typeof args.page_id === 'string') {
    void transport.expand(args.page_id, true).then(hydratePage).catch((err) => {
      el.error = err instanceof Error ? err.message : String(err);
    });
  }
});

void transport.initialize({ name: 'escurel-page', version: '0.1.0' }).catch(() => undefined);
