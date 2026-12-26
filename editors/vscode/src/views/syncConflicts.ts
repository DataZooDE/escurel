import { existsSync } from 'node:fs';
import * as vscode from 'vscode';
import type { TokenSource } from '../auth/tokenSource';
import type { EscurelClient, SearchHit } from '../client';
import { openPage } from '../commands/search';
import { uriForPage } from '../fs/provider';
import { fetchGatewayReadyz, type GatewayReadyz } from '../workspace/switcher';
import {
  collectSyncConflicts,
  conflictBaseCandidate,
  conflictKindLabel,
  conflictLabel,
  isConflictPageName,
  parseReadyzConflicts,
  type SyncConflict,
} from './syncConflictsModel';

export {
  collectSyncConflicts,
  conflictBaseCandidate,
  conflictKindLabel,
  isConflictPageName,
  parseReadyzConflicts,
  resolveContainedPath,
  type SyncConflict,
} from './syncConflictsModel';

async function filterSearchHitsToConflicts(
  client: EscurelClient,
  hits: SearchHit[],
): Promise<SyncConflict[]> {
  const knownPageIds = new Set(hits.map((h) => h.page_id));
  const missingSiblings = new Set<string>();

  for (const hit of hits) {
    const candidate = conflictBaseCandidate(hit.page_id);
    if (
      candidate?.requiresBaseSibling &&
      !candidate.baseCandidates.some((base) => knownPageIds.has(base))
    ) {
      for (const base of candidate.baseCandidates) {
        missingSiblings.add(base);
      }
    }
  }

  if (missingSiblings.size > 0) {
    await Promise.all(
      [...missingSiblings].map(async (baseId) => {
        const res = await client.expand({ page_id: baseId }).catch(() => undefined);
        if (res?.page) {
          knownPageIds.add(baseId);
        }
      }),
    );
  }

  const out: SyncConflict[] = [];
  for (const hit of hits) {
    const candidate = conflictBaseCandidate(hit.page_id);
    const matchesByPageId = isConflictPageName(hit.page_id, knownPageIds);
    const matchesBySlug = hit.slug ? isConflictPageName(hit.slug, knownPageIds) : false;
    if (!matchesByPageId && !matchesBySlug) continue;
    const basePageId = candidate?.baseCandidates.find((b) => knownPageIds.has(b)) ??
      candidate?.baseCandidates[0];
    out.push({
      id: hit.page_id,
      label: conflictLabel(hit.slug || hit.page_id),
      pageId: hit.page_id,
      ...(basePageId ? { basePageId } : {}),
      ...(candidate ? { kind: candidate.kind, kindLabel: conflictKindLabel(candidate.kind) } : {}),
      source: 'page',
    });
  }
  return out;
}

export interface ConflictLoadResult {
  conflicts: SyncConflict[];
  /** `undefined` when `/readyz` or search failed so callers never mistake errors for 0 conflicts. */
  count: number | undefined;
  readyz?: GatewayReadyz;
}

/**
 * Query `/readyz` (`watch.conflicts`) and indexed conflict pages once, returning
 * both the merged conflict list and `count` (`undefined` if an upstream query failed).
 */
export async function loadGatewayConflictsDetailed(
  client: EscurelClient,
  gatewayUrl: string,
  tokens: TokenSource,
  workspace?: string,
): Promise<ConflictLoadResult> {
  const hasGateway = Boolean(gatewayUrl.trim());
  const [readyzRes, searchRes] = await Promise.allSettled([
    hasGateway ? fetchGatewayReadyz(gatewayUrl, tokens, workspace) : Promise.resolve(undefined),
    client.search({ q: 'conflict', k: 50, granularity: 'page' }),
  ]);

  const readyz = readyzRes.status === 'fulfilled' ? readyzRes.value : undefined;
  const readyzOk = !hasGateway || readyz !== undefined;
  const searchOk = searchRes.status === 'fulfilled';

  const watchConflicts = readyz ? parseReadyzConflicts(readyz) : [];
  const pageConflicts =
    searchRes.status === 'fulfilled'
      ? await filterSearchHitsToConflicts(client, searchRes.value.hits).catch(() => [])
      : [];

  const conflicts = collectSyncConflicts(watchConflicts, pageConflicts);
  return {
    conflicts,
    count: readyzOk && searchOk ? conflicts.length : undefined,
    ...(readyz ? { readyz } : {}),
  };
}

/** Query `/readyz` (`watch.conflicts`) and indexed conflict pages, returning the conflict rows. */
export async function loadGatewayConflicts(
  client: EscurelClient,
  gatewayUrl: string,
  tokens: TokenSource,
  workspace?: string,
): Promise<SyncConflict[]> {
  const res = await loadGatewayConflictsDetailed(client, gatewayUrl, tokens, workspace);
  return res.conflicts;
}

export interface ConflictLoader {
  load(): Promise<SyncConflict[]>;
  refresh(): Promise<SyncConflict[]>;
}

/**
 * Single owner for `/readyz` + search conflict fetching across KnowledgeTree,
 * AwaitingTree, and WorkspaceSwitcher. Coalesces concurrent loads in the same
 * epoch and discards stale responses if `epoch()` advances mid-flight.
 */
export function createConflictLoader(deps: {
  client: () => EscurelClient;
  gatewayUrl: () => string;
  tokens: TokenSource;
  workspace: () => string;
  epoch: () => number;
  onCountChange?: (
    count: number | undefined,
    readyz: GatewayReadyz | undefined,
    epoch: number,
  ) => void;
}): ConflictLoader {
  let inFlight: { epoch: number; promise: Promise<SyncConflict[]> } | undefined;

  const run = (forceNew: boolean): Promise<SyncConflict[]> => {
    const opEpoch = deps.epoch();
    if (!forceNew && inFlight && inFlight.epoch === opEpoch) {
      return inFlight.promise;
    }
    const promise = (async () => {
      const res = await loadGatewayConflictsDetailed(
        deps.client(),
        deps.gatewayUrl(),
        deps.tokens,
        deps.workspace(),
      );
      if (opEpoch !== deps.epoch()) {
        return [];
      }
      deps.onCountChange?.(res.count, res.readyz, opEpoch);
      return res.conflicts;
    })().finally(() => {
      if (inFlight?.promise === promise) {
        inFlight = undefined;
      }
    });
    inFlight = { epoch: opEpoch, promise };
    return promise;
  };

  return {
    load: () => run(false),
    refresh: () => run(true),
  };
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
    `Sync conflict: ${conflict.label}${conflict.kindLabel ? ` (${conflict.kindLabel})` : ''}`,
  );
}

/** Open the base file corresponding to a sync conflict (local base file if present, else gateway base page). */
export async function openBaseFileCommand(arg?: unknown): Promise<void> {
  const conflict = extractConflictArg(arg);
  if (!conflict) return;

  if (conflict.baseLocalPath && existsSync(conflict.baseLocalPath)) {
    const doc = await vscode.workspace.openTextDocument(vscode.Uri.file(conflict.baseLocalPath));
    await vscode.window.showTextDocument(doc, { preview: true });
    return;
  }
  if (conflict.basePageId) {
    await openPage(conflict.basePageId, true);
    return;
  }
  void vscode.window.showInformationMessage(
    `No base file recorded for sync conflict "${conflict.label}".`,
  );
}

/** Open a side-by-side diff comparing the base file with the sync conflict copy. */
export async function compareConflictWithBaseCommand(arg?: unknown): Promise<void> {
  const conflict = extractConflictArg(arg);
  if (!conflict) return;

  const conflictUri =
    conflict.localPath && existsSync(conflict.localPath)
      ? vscode.Uri.file(conflict.localPath)
      : conflict.pageId
        ? uriForPage(conflict.pageId)
        : undefined;
  const baseUri =
    conflict.baseLocalPath && existsSync(conflict.baseLocalPath)
      ? vscode.Uri.file(conflict.baseLocalPath)
      : conflict.basePageId
        ? uriForPage(conflict.basePageId)
        : undefined;

  if (baseUri && conflictUri) {
    await vscode.commands.executeCommand(
      'vscode.diff',
      baseUri,
      conflictUri,
      `${conflict.label} ↔ Base`,
    );
    return;
  }
  if (conflictUri) {
    await openConflictCommand(conflict);
    return;
  }
  void vscode.window.showInformationMessage(
    `Cannot compare sync conflict "${conflict.label}": neither conflict file nor base file is available.`,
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
