import { existsSync } from 'node:fs';
import * as vscode from 'vscode';
import type { TokenSource } from '../auth/tokenSource';
import type { EscurelClient, SearchHit } from '../client';
import { openPage } from '../commands/search';
import { fetchGatewayReadyz } from '../workspace/switcher';
import {
  collectSyncConflicts,
  conflictLabel,
  isConflictPageName,
  parseReadyzConflicts,
  type SyncConflict,
} from './syncConflictsModel';

export {
  collectSyncConflicts,
  isConflictPageName,
  parseReadyzConflicts,
  type SyncConflict,
} from './syncConflictsModel';

function hitToConflict(hit: SearchHit): SyncConflict | undefined {
  const match =
    isConflictPageName(hit.page_id) || (hit.slug ? isConflictPageName(hit.slug) : false);
  if (!match) return undefined;
  return {
    id: hit.page_id,
    label: conflictLabel(hit.slug || hit.page_id),
    pageId: hit.page_id,
    source: 'page',
  };
}

/** Query `/readyz` (`watch.conflicts`) and indexed `.conflict-` pages cleanly, degrading to `[]` on error. */
export async function loadGatewayConflicts(
  client: EscurelClient,
  gatewayUrl: string,
  tokens: TokenSource,
  workspace?: string,
): Promise<SyncConflict[]> {
  const [readyzRes, searchRes] = await Promise.allSettled([
    gatewayUrl ? fetchGatewayReadyz(gatewayUrl, tokens, workspace) : Promise.resolve(undefined),
    client.search({ q: 'conflict', k: 50, granularity: 'page' }),
  ]);

  const watchConflicts =
    readyzRes.status === 'fulfilled' && readyzRes.value
      ? parseReadyzConflicts(readyzRes.value)
      : [];
  const pageConflicts =
    searchRes.status === 'fulfilled'
      ? searchRes.value.hits.map(hitToConflict).filter((c): c is SyncConflict => c !== undefined)
      : [];

  return collectSyncConflicts(watchConflicts, pageConflicts);
}

/** Open a surfaced sync conflict file (local synced path on disk if present, otherwise its gateway page). */
export async function openConflictCommand(arg?: unknown): Promise<void> {
  const conflict = extractConflictArg(arg);
  if (!conflict) return;

  if (conflict.localPath && existsSync(conflict.localPath)) {
    const doc = await vscode.workspace.openTextDocument(vscode.Uri.file(conflict.localPath));
    await vscode.window.showTextDocument(doc, { preview: true });
    return;
  }
  if (conflict.pageId) {
    await openPage(conflict.pageId, true);
    return;
  }
  void vscode.window.showInformationMessage(
    `Sync conflict: ${conflict.label}${conflict.reason ? ` (${conflict.reason})` : ''}`,
  );
}

function extractConflictArg(arg: unknown): SyncConflict | undefined {
  if (!arg || typeof arg !== 'object') return undefined;
  const rec = arg as Record<string, unknown>;
  if (rec.conflict && typeof rec.conflict === 'object') {
    return rec.conflict as SyncConflict;
  }
  if (typeof rec.label === 'string' && typeof rec.id === 'string') {
    return rec as unknown as SyncConflict;
  }
  return undefined;
}
