import type { DiffDraftResponse } from './types';

export type FrontmatterChangeKind = 'added' | 'removed' | 'changed';

export interface FormattedFrontmatterChange {
  key: string;
  kind: FrontmatterChangeKind;
  fromText?: string;
  toText?: string;
}

export interface FormattedBlockChange {
  anchor: string;
  kind: 'insert' | 'delete' | 'replace' | string;
  preview: string;
}

export interface DraftDiffView {
  isNewPage: boolean;
  baseMoved: boolean;
  frontmatterChanges: FormattedFrontmatterChange[];
  blockChanges: FormattedBlockChange[];
  hasChanges: boolean;
}

function formatDiffValue(val: unknown): string {
  if (val === undefined || val === null) return '';
  if (typeof val === 'string') return val;
  if (typeof val === 'number' || typeof val === 'boolean') return String(val);
  try {
    return JSON.stringify(val);
  } catch {
    return String(val);
  }
}

function isAbsent(val: unknown): boolean {
  return val === undefined || val === null;
}

export function formatDraftDiff(diff: DiffDraftResponse): DraftDiffView {
  const frontmatterChanges: FormattedFrontmatterChange[] = (diff.frontmatter_changes ?? []).map((c) => {
    const fromAbsent = isAbsent(c.from);
    const toAbsent = isAbsent(c.to);
    if (fromAbsent && !toAbsent) {
      return { key: c.key, kind: 'added', toText: formatDiffValue(c.to) };
    }
    if (!fromAbsent && toAbsent) {
      return { key: c.key, kind: 'removed', fromText: formatDiffValue(c.from) };
    }
    return {
      key: c.key,
      kind: 'changed',
      fromText: formatDiffValue(c.from),
      toText: formatDiffValue(c.to),
    };
  });

  const blockChanges: FormattedBlockChange[] = (diff.block_changes ?? []).map((b) => ({
    anchor: b.anchor || '(body)',
    kind: b.kind || 'replace',
    preview: b.preview ?? '',
  }));

  return {
    isNewPage: !diff.exists,
    baseMoved: Boolean(diff.base_moved),
    frontmatterChanges,
    blockChanges,
    hasChanges: frontmatterChanges.length > 0 || blockChanges.length > 0,
  };
}
