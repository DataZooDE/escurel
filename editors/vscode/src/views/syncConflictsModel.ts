import { cleanText } from '../shared/untrustedText';

export interface SyncConflict {
  id: string;
  label: string;
  pageId?: string;
  localPath?: string;
  baseLocalPath?: string;
  basePageId?: string;
  kind?: string;
  kindLabel?: string;
  detectedAt?: string;
  source: 'watch' | 'page';
}

const ONEDRIVE_VERSION_SUFFIX_RE = /^v\d+$/i;

function splitDirStemExt(pathOrId: string): { dir: string; stem: string; ext: string } {
  const normalized = pathOrId.replace(/\\/g, '/');
  const slashIdx = normalized.lastIndexOf('/');
  const dir = slashIdx >= 0 ? normalized.slice(0, slashIdx) : '';
  const file = slashIdx >= 0 ? normalized.slice(slashIdx + 1) : normalized;
  const dotIdx = file.lastIndexOf('.');
  if (dotIdx > 0) {
    return { dir, stem: file.slice(0, dotIdx), ext: file.slice(dotIdx + 1) };
  }
  return { dir, stem: file, ext: '' };
}

function joinDirFile(dir: string, stem: string, ext: string): string {
  const file = ext ? `${stem}.${ext}` : stem;
  return dir ? `${dir}/${file}` : file;
}

function isOneDriveHostnameSuffix(suffix: string): boolean {
  if (!suffix || !/[a-zA-Z]/.test(suffix)) return false;
  if (ONEDRIVE_VERSION_SUFFIX_RE.test(suffix)) return false;
  return true;
}

export interface ConflictCandidate {
  kind: 'escurel_conflict' | 'dropbox' | 'google_drive' | 'onedrive';
  baseCandidates: string[];
  requiresBaseSibling: boolean;
}

/**
 * Classify a page id, path, or slug using the same conflict grammar as `escurel-server`'s
 * `local_watch::classify_conflict`, returning any base-file sibling candidates.
 */
export function conflictBaseCandidate(pathOrId: string): ConflictCandidate | undefined {
  const { dir, stem, ext } = splitDirStemExt(pathOrId);
  const sepIdx = stem.indexOf('__');
  const hasSkillPrefix = sepIdx > 0;
  const bareStem = hasSkillPrefix ? stem.slice(sepIdx + 2) : stem;
  const skillPrefix = hasSkillPrefix ? stem.slice(0, sepIdx + 2) : '';

  const candidatesFor = (baseBareStem: string): string[] => {
    const out = [joinDirFile(dir, `${skillPrefix}${baseBareStem}`, ext)];
    if (hasSkillPrefix) {
      out.push(joinDirFile(dir, baseBareStem, ext));
    }
    return out;
  };

  // 1. Escurel explicit conflict marker: `<stem>.conflict-<device>-<ts>.<ext>`
  const conflictMarkerIdx = bareStem.toLowerCase().indexOf('.conflict-');
  if (conflictMarkerIdx > 0 && conflictMarkerIdx + '.conflict-'.length < bareStem.length) {
    const baseBareStem = bareStem.slice(0, conflictMarkerIdx);
    return {
      kind: 'escurel_conflict',
      baseCandidates: candidatesFor(baseBareStem),
      requiresBaseSibling: false,
    };
  }

  // 2. Dropbox / Google Drive suffix in parentheses
  if (bareStem.endsWith(')')) {
    const openIdx = bareStem.lastIndexOf(' (');
    if (openIdx > 0) {
      const inner = bareStem.slice(openIdx + 2, -1);
      if (inner.toLowerCase().includes('conflicted copy')) {
        const baseBareStem = bareStem.slice(0, openIdx).trimEnd();
        if (baseBareStem) {
          return {
            kind: 'dropbox',
            baseCandidates: candidatesFor(baseBareStem),
            requiresBaseSibling: false,
          };
        }
      }
      if (/^\d+$/.test(inner)) {
        const baseBareStem = bareStem.slice(0, openIdx);
        if (baseBareStem) {
          return {
            kind: 'google_drive',
            baseCandidates: candidatesFor(baseBareStem),
            requiresBaseSibling: true,
          };
        }
      }
    }
  }

  // 3. OneDrive conflict copy: `<stem>-<hostname>.<ext>` alongside `<stem>.<ext>`
  //    Collect candidates right-to-left so multi-hyphen hostnames like `-MacBook-Pro` match `stem.md`.
  const oneDriveCandidates: string[] = [];
  for (let idx = bareStem.lastIndexOf('-'); idx > 0; idx = bareStem.lastIndexOf('-', idx - 1)) {
    const baseBareStem = bareStem.slice(0, idx);
    const suffix = bareStem.slice(idx + 1);
    if (baseBareStem && isOneDriveHostnameSuffix(suffix)) {
      oneDriveCandidates.push(...candidatesFor(baseBareStem));
    }
  }
  if (oneDriveCandidates.length > 0) {
    return {
      kind: 'onedrive',
      baseCandidates: oneDriveCandidates,
      requiresBaseSibling: true,
    };
  }

  return undefined;
}

/**
 * Returns true if a page id, path, or slug matches Escurel's `.conflict-` marker,
 * Dropbox `conflicted copy`, or (when its base sibling exists in `knownPaths`)
 * Google Drive `(<n>)` or OneDrive `-<hostname>` conflict copy patterns.
 */
export function isConflictPageName(
  pathOrId: string,
  knownPaths?: ReadonlySet<string>,
): boolean {
  const candidate = conflictBaseCandidate(pathOrId);
  if (!candidate) return false;
  if (!candidate.requiresBaseSibling) return true;
  if (!knownPaths) return false;
  return candidate.baseCandidates.some((base) => knownPaths.has(base));
}

export function conflictLabel(raw: string): string {
  const leaf = raw.split(/[/\\]/).pop() || raw;
  return cleanText(leaf, 160);
}

export function conflictKindLabel(kind?: string): string {
  switch (kind?.trim().toLowerCase()) {
    case 'onedrive':
      return 'OneDrive conflict';
    case 'google_drive':
      return 'Google Drive duplicate';
    case 'dropbox':
      return 'Dropbox conflicted copy';
    case 'escurel_conflict':
      return 'Escurel conflict copy';
    default:
      return kind?.trim() ? cleanText(kind.trim(), 80) : 'sync conflict';
  }
}

function splitNormalizedPath(raw: string): {
  isAbs: boolean;
  prefix: string;
  sep: string;
  segments: string[];
} | undefined {
  const usesBackslash = raw.includes('\\') && !raw.includes('/');
  const sep = usesBackslash ? '\\' : '/';
  const norm = raw.replace(/\\/g, '/');

  let isAbs = false;
  let prefix = '';
  let rest = norm;

  const winDrive = /^([a-zA-Z]:)(\/.*)?$/.exec(norm);
  if (winDrive) {
    isAbs = true;
    prefix = `${winDrive[1]!.toUpperCase()}/`;
    rest = winDrive[2] ?? '';
  } else if (norm.startsWith('//')) {
    // UNC path //server/share/...
    const parts = norm.slice(2).split('/').filter(Boolean);
    if (parts.length < 2) return undefined;
    isAbs = true;
    prefix = `//${parts[0]}/${parts[1]}/`;
    rest = parts.slice(2).join('/');
  } else if (norm.startsWith('/')) {
    isAbs = true;
    prefix = '/';
    rest = norm.slice(1);
  }

  const rawSegs = rest.split('/').filter((s) => s.length > 0 && s !== '.');
  const segments: string[] = [];
  for (const seg of rawSegs) {
    if (seg === '..') {
      if (segments.length === 0) {
        if (isAbs) return undefined; // Escaped root
        return undefined; // Relative path starts with ..
      }
      segments.pop();
    } else {
      segments.push(seg);
    }
  }
  return { isAbs, prefix, sep, segments };
}

function formatNormalizedPath(prefix: string, sep: string, segments: string[]): string {
  const joined = `${prefix}${segments.join('/')}`;
  return sep === '\\' ? joined.replace(/\//g, '\\') : joined;
}

/**
 * Resolve `targetPath` beneath `rootDir`, verifying strict containment inside `rootDir`
 * so `../` traversal or arbitrary relative paths without a `watch.path` are never returned.
 */
export function resolveContainedPath(
  rootDir: string | undefined,
  targetPath: string | undefined,
): string | undefined {
  const trimmedTarget = targetPath?.trim();
  if (!trimmedTarget) return undefined;
  const trimmedRoot = rootDir?.trim();

  if (!trimmedRoot) {
    const parsed = splitNormalizedPath(trimmedTarget);
    if (!parsed || !parsed.isAbs) return undefined;
    return formatNormalizedPath(parsed.prefix, parsed.sep, parsed.segments);
  }

  const rootParsed = splitNormalizedPath(trimmedRoot);
  if (!rootParsed) return undefined;

  const normTarget = trimmedTarget.replace(/\\/g, '/');
  const targetIsAbs =
    normTarget.startsWith('/') ||
    /^[a-zA-Z]:\//.test(normTarget) ||
    normTarget.startsWith('//');

  if (targetIsAbs) {
    const targetParsed = splitNormalizedPath(trimmedTarget);
    if (!targetParsed || targetParsed.prefix !== rootParsed.prefix) return undefined;
    if (targetParsed.segments.length <= rootParsed.segments.length) return undefined;
    for (let i = 0; i < rootParsed.segments.length; i += 1) {
      if (targetParsed.segments[i] !== rootParsed.segments[i]) return undefined;
    }
    return formatNormalizedPath(rootParsed.prefix, rootParsed.sep, targetParsed.segments);
  }

  const combined = [...rootParsed.segments];
  const minLen = rootParsed.segments.length;
  for (const seg of normTarget.split('/')) {
    if (!seg || seg === '.') continue;
    if (seg === '..') {
      if (combined.length <= minLen) return undefined;
      combined.pop();
    } else {
      combined.push(seg);
    }
  }
  if (combined.length <= minLen) return undefined;
  return formatNormalizedPath(rootParsed.prefix, rootParsed.sep, combined);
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
  const watchPath = typeof watch?.path === 'string' && watch.path.trim() ? watch.path.trim() : undefined;

  const out: SyncConflict[] = [];
  for (const entry of rawList) {
    if (typeof entry === 'string') {
      const trimmed = entry.trim();
      if (!trimmed) continue;
      const isPageId = trimmed.startsWith('markdown/');
      const localPath = isPageId ? undefined : resolveContainedPath(watchPath, trimmed);
      out.push({
        id: trimmed,
        label: conflictLabel(trimmed),
        ...(isPageId ? { pageId: trimmed } : {}),
        ...(localPath ? { localPath } : {}),
        kindLabel: conflictKindLabel(undefined),
        source: 'watch',
      });
    } else if (entry && typeof entry === 'object') {
      const rec = entry as Record<string, unknown>;
      const pathVal = typeof rec.path === 'string' ? rec.path.trim() : '';
      const pageId = typeof rec.page_id === 'string' ? rec.page_id.trim() : '';
      const basePathRaw = typeof rec.base_path === 'string' ? rec.base_path.trim() : '';
      const kind = typeof rec.kind === 'string' && rec.kind.trim() ? rec.kind.trim() : undefined;
      const detectedAt = typeof rec.detected_at === 'string' ? rec.detected_at : undefined;

      const localPath = resolveContainedPath(watchPath, pathVal);
      // Reject path-traversal entries that escape watch.path when no valid page_id exists.
      if (pathVal && !localPath && !pageId) continue;

      const baseLocalPath = resolveContainedPath(watchPath, basePathRaw);
      const basePageId = pageId ? conflictBaseCandidate(pageId)?.baseCandidates[0] : undefined;
      const id = pageId || localPath || pathVal;
      if (!id) continue;

      out.push({
        id,
        label: conflictLabel(pathVal || pageId),
        ...(pageId ? { pageId } : {}),
        ...(localPath ? { localPath } : {}),
        ...(baseLocalPath ? { baseLocalPath } : {}),
        ...(basePageId ? { basePageId } : {}),
        ...(kind ? { kind } : {}),
        kindLabel: conflictKindLabel(kind),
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
          baseLocalPath: existing.baseLocalPath ?? item.baseLocalPath,
          basePageId: existing.basePageId ?? item.basePageId,
          pageId: existing.pageId ?? item.pageId,
          kind: existing.kind ?? item.kind,
          kindLabel: existing.kindLabel ?? item.kindLabel,
          detectedAt: existing.detectedAt ?? item.detectedAt,
          source: existing.source === 'watch' ? 'watch' : item.source,
        });
      }
    }
  }
  return [...map.values()];
}
