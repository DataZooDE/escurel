/**
 * Helpers for recognizing Markdown source documents and reassembling overlapping
 * document chunks back into clean, contiguous Markdown before rendering.
 */

const MARKDOWN_MIME_TYPES = new Set(['text/markdown', 'text/x-markdown']);
const MARKDOWN_EXT = /\.(?:md|markdown)$/i;

const MAX_OVERLAP_WINDOW = 1200;
const MIN_EXACT_OVERLAP = 12;

export interface MarkdownDocDescriptor {
  contentType?: string;
  title?: string;
  resource?: string;
}

function stripQueryAndFragment(raw: string): string {
  return raw.split(/[?#]/, 1)[0]?.trim() ?? '';
}

function hasMarkdownExtension(raw?: string): boolean {
  if (!raw) return false;
  return MARKDOWN_EXT.test(stripQueryAndFragment(raw));
}

/** True when a document's MIME type, title, or resource URL identifies it as Markdown. */
export function isMarkdownDocument(opts: MarkdownDocDescriptor): boolean {
  if (opts.contentType) {
    const mime = opts.contentType.split(';', 1)[0]?.trim().toLowerCase() ?? '';
    if (MARKDOWN_MIME_TYPES.has(mime)) return true;
  }
  return hasMarkdownExtension(opts.title) || hasMarkdownExtension(opts.resource);
}

function findOverlap(base: string, next: string): number {
  const maxLen = Math.min(MAX_OVERLAP_WINDOW, base.length, next.length);
  if (maxLen === 0) return 0;
  const firstCode = next.charCodeAt(0);
  for (let len = maxLen; len >= 1; len -= 1) {
    const start = base.length - len;
    if (base.charCodeAt(start) !== firstCode) continue;
    if (!base.endsWith(next.slice(0, len))) continue;
    if (len >= MIN_EXACT_OVERLAP) return len;
    const startsAtLine = start === 0 || base[start - 1] === '\n';
    const endsAtLine = len === next.length || next[len] === '\n';
    if (startsAtLine && endsAtLine && next.slice(0, len).trim().length > 0) {
      return len;
    }
  }
  return 0;
}

function lastNonEmptyLine(text: string): string {
  const lines = text.split('\n');
  for (let i = lines.length - 1; i >= 0; i -= 1) {
    const line = lines[i]!;
    if (line.trim() !== '') return line;
  }
  return '';
}

function firstNonEmptyLine(text: string): string {
  const lines = text.split('\n');
  for (let i = 0; i < lines.length; i += 1) {
    const line = lines[i]!;
    if (line.trim() !== '') return line;
  }
  return '';
}

/**
 * Stitch adjacent document chunks by removing exact longest suffix-prefix overlaps
 * within a bounded search window, while preserving Markdown pipe tables and paragraphs.
 */
export function stitchDocumentChunks(
  chunks: readonly { anchor: string; text: string }[],
): string {
  let acc = '';
  for (const chunk of chunks) {
    const next = chunk.text.replace(/\r\n?/g, '\n');
    if (next.trim() === '') continue;
    if (acc === '') {
      acc = next;
      continue;
    }

    let overlap = findOverlap(acc, next);
    let base = acc;
    if (overlap === 0 && acc.endsWith('\n')) {
      const trimmedBase = acc.replace(/\n+$/, '');
      const trimmedOverlap = findOverlap(trimmedBase, next);
      if (trimmedOverlap > 0) {
        base = trimmedBase;
        overlap = trimmedOverlap;
      }
    }

    if (overlap > 0) {
      acc = base + next.slice(overlap);
      continue;
    }

    const left = acc.replace(/\n+$/, '');
    const right = next.replace(/^\n+/, '');
    const continuesTable =
      lastNonEmptyLine(left).trimStart().startsWith('|') &&
      firstNonEmptyLine(right).trimStart().startsWith('|');
    acc = left + (continuesTable ? '\n' : '\n\n') + right;
  }
  return acc;
}
