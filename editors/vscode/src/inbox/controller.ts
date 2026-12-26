import * as vscode from 'vscode';
import type { Services } from '../services';
import { safePost } from '../shared/safePost';
import { webviewHtml, webviewOptions } from '../shared/webviewHtml';
import { dispatchInspectorRequest } from '../inspector/dispatch';

const INBOX_EXTRA_ALLOWED_METHODS: ReadonlySet<string> = new Set(['update_page', 'dismiss_event']);

type OpenInboxTarget = string | { event?: { event_id?: string } } | undefined;

function extractEventId(target: OpenInboxTarget): string | undefined {
  if (typeof target === 'string' && target.trim()) return target.trim();
  const id = target && typeof target === 'object' ? target.event?.event_id : undefined;
  return typeof id === 'string' && id.trim() ? id.trim() : undefined;
}

/**
 * WebviewPanel host for `Escurel: Open inbox` (`escurel.openInbox`).
 * Mounts `<escurel-inbox-panel>` from `@escurel/ui` via `VsCodeTransport` with zero tokens in JS.
 */
export class InboxPanelController implements vscode.Disposable {
  private panel: vscode.WebviewPanel | undefined;
  private pendingEventId: string | undefined;

  constructor(
    private readonly context: vscode.ExtensionContext,
    private readonly services: Services,
  ) {}

  static register(context: vscode.ExtensionContext, services: Services): InboxPanelController {
    const controller = new InboxPanelController(context, services);
    context.subscriptions.push(
      controller,
      vscode.commands.registerCommand('escurel.openInbox', (target?: OpenInboxTarget) =>
        controller.open(target),
      ),
    );
    return controller;
  }

  open(target?: OpenInboxTarget): void {
    const eventId = extractEventId(target);
    if (this.panel) {
      this.panel.reveal();
      if (eventId) safePost(this.panel, { type: 'escurel-select-event', eventId });
      return;
    }
    this.pendingEventId = eventId;
    const panel = vscode.window.createWebviewPanel(
      'escurel.inboxPanel',
      'Escurel Inbox',
      vscode.ViewColumn.Active,
      { ...webviewOptions(this.context.extensionUri), retainContextWhenHidden: true },
    );
    panel.webview.html = webviewHtml(
      panel.webview,
      this.context.extensionUri,
      'inbox',
      'escurel-inbox-panel',
    );
    this.panel = panel;
    const sub = panel.webview.onDidReceiveMessage(async (msg: unknown) => {
      if (msg && typeof msg === 'object') {
        const ev = msg as {
          type?: string;
          pageId?: string;
          method?: string;
          detail?: { runId?: string; eventId?: string };
        };
        if (ev.type === 'escurel-inbox-ready') {
          if (this.pendingEventId) {
            safePost(panel, { type: 'escurel-select-event', eventId: this.pendingEventId });
            this.pendingEventId = undefined;
          }
          return;
        }
        if (ev.type === 'escurel-open-page' && typeof ev.pageId === 'string' && ev.pageId) {
          await vscode.commands.executeCommand('escurel.openPage', ev.pageId);
          return;
        }
        if (ev.type === 'escurel-open-run') {
          if (ev.detail?.runId) {
            await vscode.commands.executeCommand('escurel.openRun', ev.detail.runId);
          } else if (ev.detail?.eventId) {
            await vscode.commands.executeCommand('escurel.openThread', ev.detail.eventId);
          }
          return;
        }
        if (ev.type === 'escurel-start-runner') {
          await vscode.commands.executeCommand('escurel.runtimes.focus');
          return;
        }
      }
      const response = await dispatchInspectorRequest(
        this.services.client,
        msg,
        INBOX_EXTRA_ALLOWED_METHODS,
      );
      if (response) {
        safePost(panel, response);
        const method = (msg as { method?: string } | undefined)?.method;
        if (
          !response.error &&
          (method === 'assign_event' || method === 'update_page' || method === 'dismiss_event')
        ) {
          await vscode.commands.executeCommand('escurel.refresh');
        }
      }
    });
    panel.onDidDispose(() => {
      sub.dispose();
      if (this.panel === panel) this.panel = undefined;
    });
  }

  dispose(): void {
    this.panel?.dispose();
    this.panel = undefined;
  }
}
