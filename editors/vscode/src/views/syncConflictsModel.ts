import { cleanText } from '../shared/untrustedText';

export interface SyncConflict {
  id: string;
  label: string;
  pageId?: string;
  localPath?: string;
  reason?: string;
  detectedAt?: string;
  source: 'watch' | 'page';
}

const EXPLICIT_CONFLICT_RE = /\.conflict-/i;
const CONFLICTED_COPY_RE = /conflicted copy/i;
const GDRIVE_COPY_RE = / \(\d+\)(?:\.[^./]+)?$/;

/**
 * Returns true if a page id, path, or slug matches Escurel's explicit `.conflict-` marker
 * or a known OS/cloud sync conflict copy naming pattern (e.g. `foo (1).md`, `conflicted copy`).
 */
export function isConflictPageName(pathOrId: string): boolean {
  const leaf = pathOrId.split(/[/\\]/).pop() ?? pathOrId;
  const stem = leaf.includes('__') ? leaf.slice(leaf.indexOf('__') + 2) : leaf;
  return (
    EXPLICIT_CONFLICT_RE.test(leaf) ||
    CONFLICTED_COPY_RE.test(leaf) ||
    GDRIVE_COPY_RE.test(stem) ||
    GDRIVE_COPY_RE.test(leaf)
  );
}

export function conflictLabel(raw: string): string {
  const leaf = raw.split(/[/\\]/).pop() || raw;
  return cleanText(leaf, 160);
}

function extractWatchObject(readyz: unknown): Record<string, unknown> | undefined {
  if (!readyz || typeof readyz !== 'object') return undefined;
  const obj = readyz as Record<string, unknown>;
  if (obj.watch && typeof obj.watch === 'object') return obj.watch as Record<string, unknown>;
  if (obj.components && typeof obj.components === 'object') {
    const comp = obj.components as Record<string, unknown>;
    if (comp.watch && typeof comp.watch === 'object') return comp.watch as Record<string, unknown>;
  }
  return undefined;
}

/** Parse `watch.conflicts` (or `components.watch.conflicts`) from a `/readyz` JSON payload. */
export function parseReadyzConflicts(readyz: unknown): SyncConflict[] {
  const watch = extractWatchObject(readyz);
  const rawList = watch?.conflicts;
  if (!Array.isArray(rawList)) return [];

  const out: SyncConflict[] = [];
  for (const entry of rawList) {
    if (typeof entry === 'string') {
      const trimmed = entry.trim();
      if (!trimmed) continue;
      const isPageId = trimmed.startsWith('markdown/');
      out.push({
        id: trimmed,
        label: conflictLabel(trimmed),
        ...(isPageId ? { pageId: trimmed } : { localPath: trimmed }),
        source: 'watch',
      });
    } else if (entry && typeof entry === 'object') {
      const rec = entry as Record<string, unknown>;
      const pathVal =
        typeof rec.path === 'string'
          ? rec.path.trim()
          : typeof rec.conflict_path === 'string'
            ? rec.conflict_path.trim()
            : '';
      const pageId = typeof rec.page_id === 'string' ? rec.page_id.trim() : '';
      const id = pageId || pathVal;
      if (!id) continue;
      const reason = typeof rec.reason === 'string' ? cleanText(rec.reason, 160) : undefined;
      const detectedAt = typeof rec.detected_at === 'string' ? rec.detected_at : undefined;
      out.push({
        id,
        label: conflictLabel(pageId || pathVal),
        ...(pageId ? { pageId } : {}),
        ...(pathVal ? { localPath: pathVal } : {}),
        ...(reason ? { reason } : {}),
        ...(detectedAt ? { detectedAt } : {}),
        source: 'watch',
      });
    }
  }
  return out;
}

function conflictKey(c: SyncConflict): string {
  if (c.pageId) return `page:${c.pageId}`;
  if (c.localPath) return `file:${c.localPath}`;
  return `id:${c.id}`;
}

/** Merge and deduplicate sync conflicts from multiple sources (preserving richest metadata). */
export function collectSyncConflicts(...lists: SyncConflict[][]): SyncConflict[] {
  const map = new Map<string, SyncConflict>();
  for (const list of lists) {
    for (const item of list) {
      const key = conflictKey(item);
      const existing = map.get(key);
      if (!existing) {
        map.set(key, item);
      } else {
        map.set(key, {
          ...existing,
          ...item,
          localPath: existing.localPath ?? item.localPath,
          pageId: existing.pageId ?? item.pageId,
          reason: existing.reason ?? item.reason,
          detectedAt: existing.detectedAt ?? item.detectedAt,
          source: existing.source === 'watch' ? 'watch' : item.source,
        });
      }
    }
  }
  return [...map.values()];
}
