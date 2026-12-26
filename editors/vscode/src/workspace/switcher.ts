import * as vscode from 'vscode';
import type { TokenSource } from '../auth/tokenSource';
import {
  readyzUrl,
  validateWorkspaceName,
  validateWorkspaceNameError,
} from '../client/transport';
import { cleanText } from '../shared/untrustedText';
import { parseReadyzConflicts } from '../views/syncConflictsModel';

export interface ReadyzWorkspaceEntry {
  ready?: boolean;
  notices?: string[];
  components?: Record<string, unknown>;
  watch?: Record<string, unknown>;
}

export interface GatewayReadyz {
  ready?: boolean;
  workspace?: string;
  default_workspace?: string;
  workspaces?: Record<string, ReadyzWorkspaceEntry>;
  notices?: string[];
  components?: Record<string, unknown>;
  watch?: Record<string, unknown>;
}

export interface WorkspaceSummary {
  name: string;
  isDefault: boolean;
  ready: boolean;
  notices: string[];
  conflictCount: number;
  embeddingProvider?: string;
}

export interface WorkspaceQuickPickItem extends vscode.QuickPickItem {
  workspace: string;
}

/**
 * Fetch `/readyz` (or `/w/<workspace>/readyz`) using the shared token source.
 * Parses JSON on both 200 and 503 degraded responses; returns `undefined` on network/auth failure.
 */
export async function fetchGatewayReadyz(
  gatewayUrl: string,
  tokens: TokenSource,
  workspace?: string,
): Promise<GatewayReadyz | undefined> {
  if (!gatewayUrl.trim()) return undefined;
  try {
    const headers: Record<string, string> = { accept: 'application/json' };
    const token = await tokens.get();
    if (token) headers.authorization = `Bearer ${token}`;
    const res = await fetch(readyzUrl(gatewayUrl, workspace), { method: 'GET', headers });
    if (res.status !== 200 && res.status !== 503) return undefined;
    const json = (await res.json()) as unknown;
    return json && typeof json === 'object' ? (json as GatewayReadyz) : undefined;
  } catch {
    return undefined;
  }
}

/** Parse the aggregate `/readyz` payload from a local multi-workspace daemon. */
export function parseGatewayWorkspaces(readyz: GatewayReadyz | undefined): {
  defaultWorkspace?: string;
  workspaces: WorkspaceSummary[];
} {
  if (!readyz?.workspaces || typeof readyz.workspaces !== 'object') {
    return { defaultWorkspace: readyz?.default_workspace, workspaces: [] };
  }
  const defaultWorkspace =
    typeof readyz.default_workspace === 'string' && readyz.default_workspace.trim()
      ? readyz.default_workspace.trim()
      : undefined;

  const workspaces: WorkspaceSummary[] = Object.entries(readyz.workspaces).map(([name, entry]) => {
    const comp = (entry?.components ?? {}) as Record<string, unknown>;
    const provider =
      typeof comp.embedding_provider === 'string' ? comp.embedding_provider : undefined;
    const conflicts = parseReadyzConflicts(entry);
    return {
      name,
      isDefault: name === defaultWorkspace,
      ready: entry?.ready === true,
      notices: Array.isArray(entry?.notices) ? entry.notices : [],
      conflictCount: conflicts.length,
      ...(provider ? { embeddingProvider: provider } : {}),
    };
  });

  return { defaultWorkspace, workspaces };
}

export function formatWorkspaceStatusText(input: {
  activeWorkspace: string;
  defaultWorkspace?: string;
  conflictCount: number | undefined;
}): string {
  const name =
    cleanText(input.activeWorkspace.trim() || input.defaultWorkspace?.trim() || 'default', 48) ||
    'default';
  const conflictSuffix =
    input.conflictCount === undefined
      ? ' $(warning) ?'
      : input.conflictCount > 0
        ? ` $(warning) ${input.conflictCount}`
        : '';
  return `$(layers) Escurel: ${name}${conflictSuffix}`;
}

export interface SwitchWorkspaceDeps {
  gatewayUrl: () => string;
  tokens: TokenSource;
  activeWorkspace: () => string;
  fetchReadyz?: (gatewayUrl: string, tokens: TokenSource) => Promise<GatewayReadyz | undefined>;
  pickWorkspace?: (items: WorkspaceQuickPickItem[]) => Promise<WorkspaceQuickPickItem | undefined>;
  askWorkspaceName?: (current: string) => Promise<string | undefined>;
  setWorkspaceSetting?: (workspace: string) => Promise<void>;
}

/**
 * Interactive workspace switcher (`escurel.switchWorkspace`): lists workspaces reported
 * by the local gateway's `/readyz` (with readiness, provider, and conflict counts) or lets
 * the user type a workspace name / revert to the gateway default.
 */
export async function switchWorkspaceCommand(
  deps: SwitchWorkspaceDeps,
): Promise<string | undefined> {
  const gatewayUrl = deps.gatewayUrl();
  const current = deps.activeWorkspace().trim();
  const report = await (deps.fetchReadyz ?? fetchGatewayReadyz)(gatewayUrl, deps.tokens);
  const { defaultWorkspace, workspaces } = parseGatewayWorkspaces(report);

  if (workspaces.length === 0) {
    const entered = await (
      deps.askWorkspaceName ??
      ((val: string) =>
        vscode.window.showInputBox({
          prompt: 'Escurel workspace name (leave empty to use the gateway default /mcp endpoint)',
          placeHolder: 'e.g. personal or acme-team',
          value: val,
          validateInput: (input) => validateWorkspaceNameError(input),
        }))
    )(current);
    if (entered === undefined) return undefined;
    const next = validateWorkspaceName(entered) ?? '';
    await (deps.setWorkspaceSetting ?? updateGlobalWorkspaceSetting)(next);
    return next;
  }

  const items: WorkspaceQuickPickItem[] = workspaces.map((ws) => {
    const isCurrent = ws.name === current || (current === '' && ws.isDefault);
    const details = [
      ws.isDefault ? 'default' : undefined,
      ws.ready ? 'ready' : 'degraded',
      ws.embeddingProvider ? `embed: ${ws.embeddingProvider}` : undefined,
      ws.conflictCount > 0 ? `${ws.conflictCount} sync conflict(s)` : undefined,
    ]
      .filter(Boolean)
      .join(' · ');
    return {
      label: `${isCurrent ? '$(check) ' : ''}${ws.name}`,
      description: details,
      workspace: ws.name,
    };
  });

  if (current !== '') {
    items.push({
      label: '$(home) Gateway default (/mcp)',
      description: defaultWorkspace ? `currently ${defaultWorkspace}` : 'clear escurel.workspace',
      workspace: '',
    });
  }

  const picked = await (
    deps.pickWorkspace ??
    ((list: WorkspaceQuickPickItem[]) =>
      vscode.window.showQuickPick(list, {
        placeHolder: 'Select an Escurel workspace',
        matchOnDescription: true,
      }))
  )(items);

  if (!picked) return undefined;
  const validated = validateWorkspaceName(picked.workspace) ?? '';
  await (deps.setWorkspaceSetting ?? updateGlobalWorkspaceSetting)(validated);
  return validated;
}

async function updateGlobalWorkspaceSetting(workspace: string): Promise<void> {
  await vscode.workspace
    .getConfiguration('escurel')
    .update('workspace', workspace, vscode.ConfigurationTarget.Global);
}

/** Manages the status-bar workspace indicator and refreshes it when gateway/conflicts change. */
export class WorkspaceSwitcher implements vscode.Disposable {
  private readonly item: vscode.StatusBarItem;
  private conflictCount: number | undefined = undefined;
  private defaultWorkspace: string | undefined;
  private readonly disposables: vscode.Disposable[] = [];

  constructor(
    private readonly deps: {
      gatewayUrl: () => string;
      workspace: () => string;
      tokens: TokenSource;
      onDidChange: vscode.Event<void>;
      epoch?: () => number;
      autoRefresh?: boolean;
    },
  ) {
    this.item = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 50);
    this.item.command = 'escurel.switchWorkspace';
    this.render();
    this.item.show();
    if (deps.autoRefresh !== false) {
      this.disposables.push(
        deps.onDidChange(() => {
          void this.refreshStatus();
        }),
      );
      void this.refreshStatus();
    }
    this.disposables.push(this.item);
  }

  static register(
    context: vscode.ExtensionContext,
    deps: {
      gatewayUrl: () => string;
      workspace: () => string;
      tokens: TokenSource;
      onDidChange: vscode.Event<void>;
      epoch?: () => number;
      autoRefresh?: boolean;
    },
  ): WorkspaceSwitcher {
    const switcher = new WorkspaceSwitcher(deps);
    context.subscriptions.push(
      switcher,
      vscode.commands.registerCommand('escurel.switchWorkspace', () =>
        switchWorkspaceCommand({
          gatewayUrl: deps.gatewayUrl,
          tokens: deps.tokens,
          activeWorkspace: deps.workspace,
        }),
      ),
    );
    return switcher;
  }

  private currentEpoch(): number {
    return this.deps.epoch?.() ?? 0;
  }

  setConflictCount(count: number | undefined, epoch?: number, defaultWorkspace?: string): void {
    if (epoch !== undefined && epoch !== this.currentEpoch()) return;
    this.conflictCount = count;
    if (defaultWorkspace !== undefined) this.defaultWorkspace = defaultWorkspace;
    this.render();
  }

  async refreshStatus(): Promise<void> {
    const opEpoch = this.currentEpoch();
    const report = await fetchGatewayReadyz(this.deps.gatewayUrl(), this.deps.tokens);
    if (opEpoch !== this.currentEpoch()) return;
    if (!report) {
      this.conflictCount = undefined;
      this.render();
      return;
    }
    const parsed = parseGatewayWorkspaces(report);
    this.defaultWorkspace = parsed.defaultWorkspace;
    const active = this.deps.workspace().trim() || parsed.defaultWorkspace;
    const activeSummary = parsed.workspaces.find((w) => w.name === active);
    if (activeSummary) {
      this.conflictCount = activeSummary.conflictCount;
    } else {
      this.conflictCount = parseReadyzConflicts(report).length;
    }
    this.render();
  }

  private render(): void {
    const active = this.deps.workspace().trim();
    this.item.text = formatWorkspaceStatusText({
      activeWorkspace: active,
      defaultWorkspace: this.defaultWorkspace,
      conflictCount: this.conflictCount,
    });
    const label = active || this.defaultWorkspace || 'default';
    this.item.tooltip =
      this.conflictCount === undefined
        ? `Escurel workspace: ${label} (sync conflict status unknown) — click to switch`
        : this.conflictCount > 0
          ? `Escurel workspace: ${label} (${this.conflictCount} sync conflict(s)) — click to switch`
          : `Escurel workspace: ${label} — click to switch`;
  }

  dispose(): void {
    for (const d of this.disposables) d.dispose();
  }
}
