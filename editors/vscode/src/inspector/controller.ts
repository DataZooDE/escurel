import * as vscode from 'vscode';
import type { Services } from '../services';
import { safePost } from '../shared/safePost';
import { webviewHtml, webviewOptions } from '../shared/webviewHtml';
import { dispatchInspectorRequest } from './dispatch';

export { ALLOWED_INSPECTOR_METHODS, dispatchInspectorRequest } from './dispatch';

/**
 * WebviewPanel host for `Escurel: Open Inspector` (`escurel.openInspector`).
 * Mounts `<escurel-inspector-shell>` from `@escurel/ui` via `VsCodeTransport` with zero tokens in JS.
 */
export class InspectorController implements vscode.Disposable {
  private panel: vscode.WebviewPanel | undefined;

  constructor(
    private readonly context: vscode.ExtensionContext,
    private readonly services: Services,
  ) {}

  static register(context: vscode.ExtensionContext, services: Services): InspectorController {
    const controller = new InspectorController(context, services);
    context.subscriptions.push(
      controller,
      vscode.commands.registerCommand('escurel.openInspector', () => controller.open()),
    );
    return controller;
  }

  open(): void {
    if (this.panel) {
      this.panel.reveal();
      return;
    }
    const panel = vscode.window.createWebviewPanel(
      'escurel.inspector',
      'Escurel Inspector',
      vscode.ViewColumn.Active,
      { ...webviewOptions(this.context.extensionUri), retainContextWhenHidden: true },
    );
    panel.webview.html = webviewHtml(
      panel.webview,
      this.context.extensionUri,
      'inspector',
      'escurel-inspector-shell',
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
