import * as vscode from 'vscode';
import { AdminStateProvider } from './auth/adminProvider';
import { createLocalAwareTokenSource } from './auth/localToken';
import { EscurelAuthProvider } from './auth/provider';
import type { TokenSource } from './auth/tokenSource';
import { EscurelClient } from './client';
import { onConfigChange, readConfig } from './config';
import { log } from './log';

/**
 * The per-window wiring: one auth provider, one refresher, one typed client
 * against the configured gateway. Rebuilt when `escurel.*` changes.
 */
export class Services implements vscode.Disposable {
  readonly auth: EscurelAuthProvider;
  /** The shared token source: OIDC session, static test token, or local bearer token file. */
  readonly tokens: TokenSource;
  /** Whether the signed-in token is an admin's; forgotten whenever the token or gateway changes. */
  readonly admin = new AdminStateProvider(() => this.client.listTools());
  private _client: EscurelClient;
  private _epoch = 0;
  private readonly changed = new vscode.EventEmitter<void>();
  /** Fires when the client was rebuilt (gateway, workspace, or auth settings changed): views refetch. */
  readonly onDidChange = this.changed.event;
  private readonly disposables: vscode.Disposable[] = [];

  constructor(context: vscode.ExtensionContext) {
    this.auth = new EscurelAuthProvider(context.secrets);
    this.tokens = createLocalAwareTokenSource({
      refresher: this.auth.refresher,
      hasIssuer: () => readConfig().auth.issuer.trim() !== '',
      localTokenFile: () => readConfig().auth.localTokenFile,
      gatewayUrl: () => readConfig().gatewayUrl,
      onErrorNotice: (message) => {
        log().warn(`escurel: ${message}`);
        void vscode.window.showErrorMessage(message, 'Open Settings').then((pick) => {
          if (pick === 'Open Settings') {
            void vscode.commands.executeCommand(
              'workbench.action.openSettings',
              'escurel.auth.localTokenFile',
            );
          }
        });
      },
      onPermissionWarning: (message) => {
        log().warn(`escurel: ${message}`);
        void vscode.window.showWarningMessage(message);
      },
    });
    this._client = this.build();
    this.disposables.push(
      this.auth,
      this.changed,
      onConfigChange(() => {
        this._epoch += 1;
        void this._client.close();
        this._client = this.build();
        this.admin.invalidate();
        this.changed.fire();
      }),
      this.auth.refresher.onDidRefresh(() => this.admin.invalidate()),
      vscode.authentication.onDidChangeSessions((e) => {
        if (e.provider.id === 'escurel') {
          this._epoch += 1;
          void this._client.close();
          this.admin.invalidate();
          this.changed.fire();
        }
      }),
    );
  }

  /** Monotonically increasing connection/workspace generation; incremented on gateway, workspace, or session change. */
  get epoch(): number {
    return this._epoch;
  }

  get client(): EscurelClient {
    return this._client;
  }

  get gatewayUrl(): string {
    return readConfig().gatewayUrl;
  }

  get workspace(): string {
    return readConfig().workspace;
  }

  /** The signed-in subject, or `undefined` with no verifier configured. */
  subject(): Promise<string | undefined> {
    return this.tokens.subject?.() ?? this.auth.refresher.subject();
  }

  /** `escurel.refresh`: every view refetches. */
  onDidChangeEmit(): void {
    this.changed.fire();
  }

  private build(): EscurelClient {
    const cfg = readConfig();
    const wsNote = cfg.workspace ? ` workspace=${cfg.workspace}` : '';
    const authNote = cfg.auth.issuer
      ? ` (issuer ${cfg.auth.issuer})`
      : cfg.auth.localTokenFile
        ? ` (local token file: ${cfg.auth.localTokenFile})`
        : ' (no issuer configured: no token is sent)';
    log().info(`escurel: gateway ${cfg.gatewayUrl}${wsNote}${authNote}`);
    return new EscurelClient({
      gatewayUrl: cfg.gatewayUrl,
      workspace: cfg.workspace,
      tokens: this.tokens,
    });
  }

  dispose(): void {
    void this._client.close();
    for (const d of this.disposables) d.dispose();
  }
}
