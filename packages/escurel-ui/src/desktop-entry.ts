// Self-contained desktop entry bundled to dist/desktop/escurel-explorer.js.
// Zero tokens ever enter JS: TauriTransport delegates every call to Rust's `mcp_call_cmd`.
export * from './theme/theme.css';
export * from './theme/nidorel-light.css';
export * from './transport/tauri';
export * from './transport/types';
export * from './components/knowledge-explorer/knowledge-explorer';
export * from './components/page-as-ui/page-as-ui';
export * from './components/skill-page/skill-page';
export * from './components/overview/overview';
export * from './components/details/details';
export * from './components/review-preview/review-preview';
import { TauriTransport } from './transport/tauri';
import type { EscurelKnowledgeExplorer } from './components/knowledge-explorer/knowledge-explorer';

export function mountEscurelExplorer(
  container: HTMLElement,
  options: { workspace: string; initialPageId?: string },
): EscurelKnowledgeExplorer {
  const el = document.createElement('escurel-knowledge-explorer') as EscurelKnowledgeExplorer;
  if (options.initialPageId) el.initialPageId = options.initialPageId;
  el.transport = new TauriTransport({ workspace: options.workspace });
  container.replaceChildren(el);
  return el;
}
