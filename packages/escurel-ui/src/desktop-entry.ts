// Self-contained desktop entry bundled to dist/desktop/escurel-explorer.js.
// Zero tokens ever enter JS: TauriTransport delegates every call to Rust's `mcp_call_cmd`.
export * from './shared/toolProfiles';
export * from './shared/pairingLink';
export { groupInboxEvents, type InboxGroup } from './shared/inboxGrouping';
export { extractTriageParentId } from './shared/inboxCandidates';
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
export * from './components/run/run-transcript';
export * from './components/run/run-detail';
export * from './components/thread/node-icons';
export * from './components/thread/viewport';
export * from './components/thread/thread-canvas';
export * from './components/chat/chat';
export * from './components/inspector/inspector-shell';
export * from './components/runs-panel/runs-panel';
export * from './components/chat-panel/chat-panel';
export * from './components/inbox-panel/inbox-panel';
export * from './components/shared/run-target';
export * from './components/shared/run-rail';
export * from './components/shared/trigger-dialog';
export type {
  EditorMode,
  EditorPageSummary,
  EscurelMarkdownEditor,
} from './components/shared/markdown-editor';

import {
  ensureMarkdownEditor,
  registerMarkdownEditorLoader,
} from './components/shared/markdown-editor-loader';
import { TauriTransport } from './transport/tauri';
import type { EscurelKnowledgeExplorer } from './components/knowledge-explorer/knowledge-explorer';
import type { ToolProfileFilter } from './shared/toolProfiles';
import type { EscurelInspectorShell, InspectorTab } from './components/inspector/inspector-shell';
import type { EscurelRunsPanel } from './components/runs-panel/runs-panel';
import type { EscurelChatPanel } from './components/chat-panel/chat-panel';
import type { EscurelInboxPanel } from './components/inbox-panel/inbox-panel';

export { clearTauriReadCache, clearTauriToolsCache } from './transport/tauri';
export { ensureMarkdownEditor };

/**
 * Lazily loads the CodeMirror 6 `<escurel-markdown-editor>` chunk on demand.
 * Kept out of the initial `escurel-explorer.js` entry so startup stays lean.
 */
export async function loadMarkdownEditor(): Promise<typeof import('./components/shared/markdown-editor')> {
  return import('./components/shared/markdown-editor');
}

registerMarkdownEditorLoader(async () => {
  await loadMarkdownEditor();
});

export function createTauriTransport(workspace: string, targetId?: string): TauriTransport {
  return new TauriTransport({ workspace, ...(targetId ? { targetId } : {}) });
}

export function mountEscurelExplorer(
  container: HTMLElement,
  options: { workspace: string; targetId?: string; initialPageId?: string; compactMobile?: boolean },
): EscurelKnowledgeExplorer {
  const el = document.createElement('escurel-knowledge-explorer') as EscurelKnowledgeExplorer;
  if (options.initialPageId) el.initialPageId = options.initialPageId;
  if (options.compactMobile !== undefined) el.compactMobile = Boolean(options.compactMobile);
  el.hostCapabilities = ['show-runs', 'open-run', 'open-thread'];
  el.transport = new TauriTransport({
    workspace: options.workspace,
    ...(options.targetId ? { targetId: options.targetId } : {}),
  });
  container.replaceChildren(el);
  return el;
}

export function mountEscurelInspector(
  container: HTMLElement,
  options: {
    workspace: string;
    targetId?: string;
    activeTab?: InspectorTab;
    initialQueryRef?: string;
    defaultToolProfile?: ToolProfileFilter;
  },
): EscurelInspectorShell {
  const el = document.createElement('escurel-inspector-shell') as EscurelInspectorShell;
  if (options.activeTab) el.activeTab = options.activeTab;
  if (options.initialQueryRef) el.initialQueryRef = options.initialQueryRef;
  if (options.defaultToolProfile) el.defaultToolProfile = options.defaultToolProfile;
  el.transport = new TauriTransport({
    workspace: options.workspace,
    ...(options.targetId ? { targetId: options.targetId } : {}),
  });
  container.replaceChildren(el);
  return el;
}

export function mountEscurelRuns(
  container: HTMLElement,
  options: { workspace: string; targetId?: string; initialRunId?: string; pushActive?: boolean },
): EscurelRunsPanel {
  const el = document.createElement('escurel-runs-panel') as EscurelRunsPanel;
  if (options.initialRunId) el.initialRunId = options.initialRunId;
  if (options.pushActive !== undefined) el.pushActive = options.pushActive;
  el.transport = new TauriTransport({
    workspace: options.workspace,
    ...(options.targetId ? { targetId: options.targetId } : {}),
  });
  container.replaceChildren(el);
  return el;
}

export function mountEscurelChat(
  container: HTMLElement,
  options: { workspace: string; targetId?: string; channel?: string; channels?: string[] },
): EscurelChatPanel {
  const el = document.createElement('escurel-chat-panel') as EscurelChatPanel;
  if (options.channel) el.channel = options.channel;
  if (options.channels) el.channels = options.channels;
  el.transport = new TauriTransport({
    workspace: options.workspace,
    ...(options.targetId ? { targetId: options.targetId } : {}),
  });
  container.replaceChildren(el);
  return el;
}

export function mountEscurelInbox(
  container: HTMLElement,
  options: {
    workspace: string;
    targetId?: string;
    onOfflineStale?: (stale: boolean, cachedAtMs?: number) => void;
    pushActive?: boolean;
    compactMobile?: boolean;
  },
): EscurelInboxPanel {
  const el = document.createElement('escurel-inbox-panel') as EscurelInboxPanel;
  if (options.pushActive !== undefined) el.pushActive = options.pushActive;
  if (options.compactMobile !== undefined) el.compactMobile = Boolean(options.compactMobile);
  el.transport = new TauriTransport({
    workspace: options.workspace,
    targetId: options.targetId,
    onOfflineStale: options.onOfflineStale,
  });
  container.replaceChildren(el);
  return el;
}
