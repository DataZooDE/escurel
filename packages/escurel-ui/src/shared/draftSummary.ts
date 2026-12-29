import { formatDraftDiff, type FormattedBlockChange, type FormattedFrontmatterChange } from './draftDiff';
import type { DiffDraftResponse, Draft } from './types';

export type ApprovalVerdict = 'create' | 'update' | 'conflict';
export type ApprovalDefaultTab = 'changes' | 'preview';

export interface ApprovalKeyField {
  key: string;
  label: string;
  kind: 'added' | 'removed' | 'changed' | 'value';
  fromText?: string;
  toText?: string;
}

export interface ApprovalBlockChange {
  kind: 'insert' | 'delete' | 'replace' | string;
  kindLabel: string;
  anchor: string;
  preview: string;
  truncated: boolean;
}

export interface ApprovalBrief {
  verdict: ApprovalVerdict;
  verdictLabel: string;
  approveLabel: string;
  headline: string;
  skillLabel: string;
  targetTitle?: string;
  effectSummary: string;
  reason: string;
  isNewPage: boolean;
  baseMoved: boolean;
  truncated: boolean;
  keyFields: ApprovalKeyField[];
  boilerplateFields: FormattedFrontmatterChange[];
  renderedBody: string;
  blockChanges: ApprovalBlockChange[];
  defaultTab: ApprovalDefaultTab;
}

/** Internal plumbing keys hidden from the main approval card (shown only in technical details). */
export const PLUMBING_METADATA_KEYS = new Set([
  'kind',
  'skill',
  'id',
  'backend_ref',
  'page_kind',
  'base_version',
]);

/** Split optional leading YAML frontmatter from Markdown body (strips UTF-8 BOM if present). */
export function splitFrontmatter(raw: string): { frontmatter: string; body: string } {
  const clean = String(raw ?? '').replace(/^\uFEFF/, '');
  const match = /^---\r?\n([\s\S]*?)\r?\n---(?:\r?\n|$)/.exec(clean);
  if (!match) return { frontmatter: '', body: clean };
  return { frontmatter: match[1] ?? '', body: clean.slice(match[0].length) };
}

function unquoteYamlValue(raw: string): string {
  const trimmed = raw.trim();
  if (trimmed.length >= 2 && trimmed.startsWith('"') && trimmed.endsWith('"')) {
    return trimmed
      .slice(1, -1)
      .replace(/\\"/g, '"')
      .replace(/\\\\/g, '\\');
  }
  if (trimmed.length >= 2 && trimmed.startsWith("'") && trimmed.endsWith("'")) {
    return trimmed.slice(1, -1).replace(/''/g, "'");
  }
  return trimmed;
}

function parseSimpleFrontmatter(frontmatter: string): Array<{ key: string; value: string }> {
  if (!frontmatter) return [];
  const entries: Array<{ key: string; value: string }> = [];
  const lines = frontmatter.split(/\r?\n/);
  for (const line of lines) {
    // Skip indented nested blocks (e.g. backend_ref children) and YAML comments.
    if (!line.trim() || /^\s/.test(line) || line.trimStart().startsWith('#')) continue;
    const match = /^([A-Za-z0-9_-]+):[ \t]*(.*)$/.exec(line);
    if (!match) continue;
    const key = match[1] ?? '';
    const value = unquoteYamlValue(match[2] ?? '');
    if (key && value) entries.push({ key, value });
  }
  return entries;
}

function capitalize(word: string): string {
  const clean = word.trim().replace(/[_-]+/g, ' ');
  if (!clean) return 'Page';
  return clean.charAt(0).toUpperCase() + clean.slice(1);
}

function inferSkillId(targetPageId: string, fmEntries: Array<{ key: string; value: string }>): string {
  const fromFm = fmEntries.find((e) => e.key === 'skill')?.value;
  if (fromFm) return fromFm;
  const parts = String(targetPageId ?? '').replace(/\\/g, '/').split('/').filter(Boolean);
  const instIdx = parts.indexOf('instances');
  if (instIdx >= 0 && parts[instIdx + 1]) return parts[instIdx + 1]!;
  return 'page';
}

function humanizeFieldLabel(key: string): string {
  if (key.toLowerCase().endsWith('_eur')) {
    return `${key.slice(0, -4).replace(/[_-]+/g, ' ').replace(/\b\w/g, (c) => c.toUpperCase())} (EUR)`;
  }
  return key.replace(/[_-]+/g, ' ').replace(/\b\w/g, (c) => c.toUpperCase());
}

/** Format currency and plain numeric values nicely for 5-second approval scannability. */
export function formatApprovalFieldValue(key: string, value: string | undefined): string {
  if (!value) return '';
  if (key.toLowerCase().endsWith('_eur')) {
    const cleaned = value.trim().replace(/,/g, '');
    if (/^-?\d+(\.\d+)?$/.test(cleaned)) {
      const n = Number(cleaned);
      if (Number.isFinite(n)) {
        return `€${n.toLocaleString('en-US', { maximumFractionDigits: 2 })}`;
      }
    }
  }
  return value;
}

function friendlyBlockKind(kind: string): string {
  const k = kind.toLowerCase();
  if (k === 'insert' || k === 'add' || k === 'added') return 'Added';
  if (k === 'delete' || k === 'remove' || k === 'removed') return 'Removed';
  return 'Updated';
}

function slugOf(pageId: string): string {
  const safe = String(pageId ?? '');
  const file = safe.replace(/\\/g, '/').split('/').pop() ?? safe;
  return file.replace(/\.md$/i, '');
}

function summarizeFieldChange(f: ApprovalKeyField): string {
  if (f.kind === 'changed') return `${f.label} (${f.fromText || '—'} → ${f.toText || '—'})`;
  if (f.kind === 'added') return `${f.label}`;
  if (f.kind === 'removed') return `removes ${f.label}`;
  return f.label;
}

/**
 * Distill a Draft (+ optional DiffDraftResponse) into a 5-second scannable ApprovalBrief.
 */
export function buildApprovalBrief(
  draft: Draft,
  diff?: DiffDraftResponse,
  targetTitle?: string,
): ApprovalBrief {
  const { frontmatter, body } = splitFrontmatter(draft.content ?? '');
  const fmEntries = parseSimpleFrontmatter(frontmatter);
  const skillId = inferSkillId(draft.target_page_id, fmEntries);
  const skillLabel = capitalize(skillId);

  const fmTitle = fmEntries.find((e) => e.key === 'title' || e.key === 'name')?.value;
  const firstHeading = /^#[ \t]+(.+)$/m.exec(body)?.[1]?.trim();
  const headline = fmTitle || firstHeading || slugOf(draft.target_page_id);

  const diffView = diff ? formatDraftDiff(diff) : undefined;
  const isNewPage = diffView ? diffView.isNewPage : !draft.base_sha256;
  const baseMoved = Boolean(diffView?.baseMoved);

  const verdict: ApprovalVerdict = baseMoved ? 'conflict' : isNewPage ? 'create' : 'update';
  const verdictLabel = baseMoved
    ? 'Merge check needed'
    : isNewPage
      ? `New ${skillLabel}`
      : `Update ${skillLabel}`;
  const approveLabel = isNewPage ? 'Approve & Create' : 'Approve & Apply';

  const proposedSummary = fmEntries.find((e) => e.key === 'summary')?.value?.trim();
  const showSummaryInHeader = Boolean(isNewPage && proposedSummary);

  const boilerplateFields: FormattedFrontmatterChange[] = [];
  const keyFields: ApprovalKeyField[] = [];

  if (diffView && !isNewPage) {
    for (const c of diffView.frontmatterChanges) {
      if (PLUMBING_METADATA_KEYS.has(c.key)) {
        boilerplateFields.push(c);
      } else {
        keyFields.push({
          key: c.key,
          label: humanizeFieldLabel(c.key),
          kind: c.kind,
          fromText: c.fromText,
          toText: c.toText,
        });
      }
    }
  } else {
    // For new pages (or when diff_draft is unavailable), surface meaningful proposed fields directly.
    for (const entry of fmEntries) {
      if (entry.key === 'title' || entry.key === 'name') continue;
      if (showSummaryInHeader && entry.key === 'summary') continue;
      if (PLUMBING_METADATA_KEYS.has(entry.key)) {
        boilerplateFields.push({ key: entry.key, kind: 'added', toText: entry.value });
      } else {
        keyFields.push({
          key: entry.key,
          label: humanizeFieldLabel(entry.key),
          kind: 'value',
          toText: entry.value,
        });
      }
    }
  }

  const blockChanges: ApprovalBlockChange[] = (diffView?.blockChanges ?? []).map(
    (b: FormattedBlockChange) => ({
      kind: b.kind,
      kindLabel: friendlyBlockKind(b.kind),
      anchor: b.anchor === '(body)' ? 'Body text' : humanizeFieldLabel(b.anchor),
      preview: b.preview,
      truncated: b.truncated,
    }),
  );

  let effectSummary: string;
  if (showSummaryInHeader && proposedSummary) {
    effectSummary = proposedSummary;
  } else if (isNewPage) {
    const fieldNote =
      keyFields.length === 0
        ? ''
        : ` with ${keyFields.length} field${keyFields.length === 1 ? '' : 's'}`;
    effectSummary = `Creates a new ${skillLabel}${fieldNote}.`;
  } else if (keyFields.length === 0 && blockChanges.length === 0) {
    effectSummary = targetTitle
      ? `Updates ${targetTitle}.`
      : `Updates an existing ${skillLabel}.`;
  } else {
    const parts: string[] = [];
    const changedFields = keyFields.filter((f) => f.kind === 'changed');
    if (changedFields.length === 1) {
      parts.push(`Changes ${summarizeFieldChange(changedFields[0]!)}`);
    } else if (keyFields.length > 0) {
      parts.push(
        `Updates ${keyFields.length} field${keyFields.length === 1 ? '' : 's'}`,
      );
    }
    if (blockChanges.length > 0) {
      parts.push(
        `${parts.length ? 'and ' : 'Updates '}${blockChanges.length} section${blockChanges.length === 1 ? '' : 's'}`,
      );
    }
    effectSummary = `${parts.join(' ')}.`;
  }

  const defaultTab: ApprovalDefaultTab = isNewPage
    ? 'preview'
    : blockChanges.length > 0 || keyFields.length > 0
      ? 'changes'
      : 'preview';

  return {
    verdict,
    verdictLabel,
    approveLabel,
    headline,
    skillLabel,
    targetTitle,
    effectSummary,
    reason: (draft.reason ?? '').trim(),
    isNewPage,
    baseMoved,
    truncated: Boolean(diffView?.truncated),
    keyFields,
    boilerplateFields,
    renderedBody: body.trim(),
    blockChanges,
    defaultTab,
  };
}

/**
 * Extract human-readable error message(s) from a `{ ok: false, issues: [...] }` draft response.
 */
export function draftDecisionError(res: unknown, fallback: string): string {
  const issues = (res as { issues?: Array<{ message?: unknown }> } | undefined)?.issues;
  if (Array.isArray(issues)) {
    const msgs = issues
      .map((i) => (typeof i?.message === 'string' ? i.message.trim() : ''))
      .filter(Boolean);
    if (msgs.length > 0) return msgs.join('; ');
  }
  return fallback;
}
