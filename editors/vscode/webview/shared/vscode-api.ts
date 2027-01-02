import type {
  OverviewWebviewToHost,
  ReviewPreviewWebviewToHost,
  WebviewToHost,
} from '../../src/shared/protocol';
import type { SkillPageToHost } from '../../src/shared/skillPage';

export type InboxWebviewToHost =
  | { type: 'escurel-open-page'; pageId: string }
  | { type: 'escurel-open-run'; detail?: { runId?: string; eventId?: string } }
  | { type: 'escurel-start-runner' }
  | { type: 'escurel-wikilink'; wikilink: string }
  | { type: 'escurel-quick-capture' }
  | { type: 'escurel-inbox-ready' };

export interface VsCodeApi {
  postMessage(
    message:
      | WebviewToHost
      | SkillPageToHost
      | OverviewWebviewToHost
      | ReviewPreviewWebviewToHost
      | InboxWebviewToHost,
  ): void;
  getState(): unknown;
  setState(state: unknown): void;
}
declare function acquireVsCodeApi(): VsCodeApi;

let api: VsCodeApi | undefined;
/** The webview's one channel to the host; absent outside VS Code (tests, the visual harness). */
export function vscodeApi(): VsCodeApi | undefined {
  if (api) return api;
  try {
    api = acquireVsCodeApi();
  } catch {
    api = undefined;
  }
  return api;
}
