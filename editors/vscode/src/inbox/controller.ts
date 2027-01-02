import * as vscode from 'vscode';
import { describeError } from '../errors';
import type { Services } from '../services';
import { quietly } from '../shared/quiet';
import { safePost } from '../shared/safePost';
import { webviewHtml, webviewOptions } from '../shared/webviewHtml';
import { dispatchInspectorRequest } from '../inspector/dispatch';

export const INBOX_EXTRA_ALLOWED_METHODS: ReadonlySet<string> = new Set([
  'update_page',
  'dismiss_event',
  'list_drafts',
  'diff_draft',
  'promote_draft',
  'discard_draft',
]);

export const INBOX_REFRESH_METHODS: ReadonlySet<string> = new Set([
  'assign_event',
  'update_page',
  'dismiss_event',
  'promote_draft',
  'discard_draft',
]);

type OpenInboxTarget = string | { event?: { event_id?: string } } | undefined;

interface QuickCaptureSkillItem extends vscode.QuickPickItem {
  skillId: string;
}

function extractEventId(target: OpenInboxTarget): string | undefined {
  if (typeof target === 'string' && target.trim()) return target.trim();
  const id = target && typeof target === 'object' ? target.event?.event_id : undefined;
  return typeof id === 'string' && id.trim() ? id.trim() : undefined;
}

function deriveCaptureTitle(body: string): string {
  const firstLine =
    body
      .split(/\r?\n/)
      .map((line) => line.trim())
      .find((line) => line.length > 0) ?? body.trim();
  return firstLine.length > 80 ? `${firstLine.slice(0, 79)}…` : firstLine;
}

function buildQuickCaptureSkillItems(
  skills: ReadonlyArray<{ id: string; summary?: string; description?: string }>,
): QuickCaptureSkillItem[] {
  const userSkills = skills.filter((s) => s.id && !s.id.startsWith('escurel:'));
  const preferredOrder = (id: string) => (id === 'note' ? 0 : id === 'notes' ? 1 : 2);
  const sorted = [...userSkills].sort((a, b) => preferredOrder(a.id) - preferredOrder(b.id));
  if (sorted.length === 0) {
    return [{ label: 'note', description: 'General inbox note', skillId: 'note' }];
  }
  return sorted.map((s) => ({
    label: s.id,
    description: s.summary ?? s.description ?? '',
    skillId: s.id,
  }));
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
    private readonly createPanel?: () => vscode.WebviewPanel,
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
    const panel =
      this.createPanel?.() ??
      vscode.window.createWebviewPanel(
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
          wikilink?: string;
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
        if (ev.type === 'escurel-wikilink' && typeof ev.wikilink === 'string') {
          const raw = ev.wikilink.trim();
          if (!raw) return;
          if (raw.startsWith('markdown/')) {
            await vscode.commands.executeCommand('escurel.openPage', raw);
          } else {
            const link = /^\[\[.*\]\]$/.test(raw) ? raw : `[[${raw}]]`;
            await vscode.commands.executeCommand('escurel.resolve', link);
          }
          return;
        }
        if (ev.type === 'escurel-quick-capture') {
          await this.quickCapture(panel);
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
        if (!response.error && method && INBOX_REFRESH_METHODS.has(method)) {
          await vscode.commands.executeCommand('escurel.refresh');
        }
      }
    });
    panel.onDidDispose(() => {
      sub.dispose();
      if (this.panel === panel) this.panel = undefined;
    });
  }

  private async quickCapture(panel: vscode.WebviewPanel): Promise<void> {
    const rawBody = await vscode.window.showInputBox({
      title: 'Quick capture',
      prompt: 'Capture a note or update into the inbox',
      placeHolder: 'Write a note…',
      ignoreFocusOut: true,
    });
    const body = rawBody?.trim();
    if (!body) return;

    const skills = await this.services.client.listSkills().catch(() => []);
    const items = buildQuickCaptureSkillItems(skills);
    const picked = await vscode.window.showQuickPick<QuickCaptureSkillItem>(items, {
      title: 'Quick capture — Skill',
      placeHolder: 'Choose a skill label',
      matchOnDescription: true,
    });
    if (!picked) return;

    try {
      const captured = await this.services.client.captureEvent({
        label_skill: picked.skillId,
        source: 'vscode',
        mime: 'text/plain',
        title: deriveCaptureTitle(body),
        body,
      });
      safePost(panel, {
        type: 'escurel-refresh-inbox',
        ...(captured.event_id ? { eventId: captured.event_id } : {}),
      });
      await vscode.commands.executeCommand('escurel.refresh');
      quietly('Captured to inbox');
    } catch (err) {
      void vscode.window.showErrorMessage(`Could not capture note: ${describeError(err)}`);
    }
  }

  dispose(): void {
    this.panel?.dispose();
    this.panel = undefined;
  }
}
