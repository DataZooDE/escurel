import * as vscode from 'vscode';
import type { Services } from '../services';
import { safePost } from '../shared/safePost';
import { webviewHtml, webviewOptions } from '../shared/webviewHtml';
import { dispatchInspectorRequest } from '../inspector/dispatch';

/**
 * WebviewPanel host for `Escurel: Open inbox` (`escurel.openInbox`).
 * Mounts `<escurel-inbox-panel>` from `@escurel/ui` via `VsCodeTransport` with zero tokens in JS.
 */
export class InboxPanelController implements vscode.Disposable {
  private panel: vscode.WebviewPanel | undefined;

  constructor(
    private readonly context: vscode.ExtensionContext,
    private readonly services: Services,
  ) {}

  static register(context: vscode.ExtensionContext, services: Services): InboxPanelController {
    const controller = new InboxPanelController(context, services);
    context.subscriptions.push(
      controller,
      vscode.commands.registerCommand('escurel.openInbox', () => controller.open()),
    );
    return controller;
  }

  open(): void {
    if (this.panel) {
      this.panel.reveal();
      return;
    }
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
      const response = await dispatchInspectorRequest(this.services.client, msg);
      if (response) safePost(panel, response);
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
