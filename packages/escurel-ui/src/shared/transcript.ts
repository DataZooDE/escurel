import type { TranscriptKind, TranscriptRecord } from './protocol';
import { parseGatewayTime } from './time';
import { cleanBlock, cleanText } from './untrustedText';

const MAX_RECORDS = 4000;
const SUMMARY_MAX_CHARS = 16_000;
const DETAIL_MAX_CHARS = 24_000;

// Matches CSI and simple ANSI escape codes so terminal colouring never leaks into log output.
// eslint-disable-next-line no-control-regex
const ANSI_ESCAPE = /\x1B(?:[@-Z\\-_]|\[[0-?]*[ -/]*[@-~])/g;

export type TranscriptCategory = 'output' | 'tools' | 'errors';

const CANONICAL_KINDS = new Set<TranscriptKind>([
  'tool_call',
  'tool_result',
  'message',
  'error',
  'command',
  'thinking',
  'progress',
  'system',
  'result',
  'stderr',
]);

/** Remove residual terminal ANSI escape codes defensively. */
export function stripAnsi(text: string): string {
  return text.replace(ANSI_ESCAPE, '');
}

/** Decode a base64 UTF-8 payload safely in both browser and Node environments. */
export function decodeBase64Utf8(b64: string): string {
  const binary = atob(b64);
  const bytes = Uint8Array.from(binary, (c) => c.charCodeAt(0));
  return new TextDecoder('utf-8').decode(bytes);
}

/** Normalize runner & Claude Code stream-json record kinds onto the canonical union. */
export function normalizeTranscriptKind(raw: unknown): TranscriptKind {
  if (typeof raw !== 'string') return 'message';
  const k = raw.trim().toLowerCase();
  if (CANONICAL_KINDS.has(k as TranscriptKind)) return k as TranscriptKind;
  switch (k) {
    case 'assistant':
    case 'text':
    case 'stdout':
      return 'message';
    case 'tool_use':
    case 'tool':
      return 'tool_call';
    case 'tool_output':
      return 'tool_result';
    case 'thought':
    case 'reasoning':
      return 'thinking';
    case 'status':
    case 'step':
      return 'progress';
    case 'info':
    case 'warn':
    case 'warning':
    case 'init':
      return 'system';
    case 'final':
    case 'outcome':
      return 'result';
    default:
      return 'message';
  }
}

/** Group every transcript kind into the 3 high-level toolbar categories. */
export function transcriptCategory(kind: TranscriptKind): TranscriptCategory {
  switch (kind) {
    case 'tool_call':
    case 'tool_result':
    case 'command':
      return 'tools';
    case 'error':
    case 'stderr':
      return 'errors';
    default:
      return 'output';
  }
}

/** Compact byte formatter (`850 B`, `3.8 KB`, `1.5 MB`). */
export function formatTranscriptBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return '0 B';
  if (bytes < 1024) return `${Math.round(bytes)} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1).replace(/\.0$/, '')} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1).replace(/\.0$/, '')} MB`;
}

function compactValuePreview(val: unknown): string {
  if (val === null) return 'null';
  if (typeof val === 'string') {
    const clean = cleanText(stripAnsi(val), 48);
    return JSON.stringify(clean);
  }
  if (typeof val === 'number' || typeof val === 'boolean') return String(val);
  if (Array.isArray(val)) return `[${val.length} item${val.length === 1 ? '' : 's'}]`;
  if (typeof val === 'object') {
    const keys = Object.keys(val as Record<string, unknown>);
    if (keys.length === 0) return '{}';
    const preview = keys
      .slice(0, 2)
      .map((k) => `${k}: ${compactScalar((val as Record<string, unknown>)[k])}`)
      .join(', ');
    return `{${preview}${keys.length > 2 ? ', …' : ''}}`;
  }
  return String(val);
}

function compactScalar(val: unknown): string {
  if (val === null) return 'null';
  if (typeof val === 'string') return JSON.stringify(cleanText(stripAnsi(val), 28));
  if (typeof val === 'number' || typeof val === 'boolean') return String(val);
  if (Array.isArray(val)) return `[${val.length}]`;
  return '{…}';
}

function summarizeStructuredValue(val: unknown): string {
  if (Array.isArray(val)) {
    if (val.length === 0) return '[]';
    const first = compactValuePreview(val[0]);
    return val.length === 1 ? `[${first}]` : `[${first}, … (${val.length} items)]`;
  }
  if (val && typeof val === 'object') {
    const entries = Object.entries(val as Record<string, unknown>);
    if (entries.length === 0) return '{}';
    const parts = entries.slice(0, 4).map(([k, v]) => `${k}: ${compactValuePreview(v)}`);
    const suffix = entries.length > 4 ? `, +${entries.length - 4} more` : '';
    return cleanText(`${parts.join(', ')}${suffix}`, 140);
  }
  return compactValuePreview(val);
}

/**
 * If `text` is a JSON object or array, returns a concise single-line preview (`compact`) and
 * formatted pretty-printed JSON (`pretty`). Returns `null` for plain text or invalid JSON.
 */
export function tryParseJsonPayload(text: string): { compact: string; pretty: string } | null {
  const trimmed = text.trim();
  if (!trimmed || (trimmed[0] !== '{' && trimmed[0] !== '[')) return null;
  try {
    const parsed = JSON.parse(trimmed) as unknown;
    if (parsed === null || typeof parsed !== 'object') return null;
    return {
      compact: summarizeStructuredValue(parsed),
      pretty: JSON.stringify(parsed, null, 2),
    };
  } catch {
    return null;
  }
}

function extractStructuredField(parsed: Record<string, unknown>): unknown {
  for (const key of ['input', 'args', 'arguments', 'output', 'payload', 'detail', 'data']) {
    if (parsed[key] !== undefined && parsed[key] !== null) return parsed[key];
  }
  return undefined;
}

function formatDetail(val: unknown): string | undefined {
  if (val === undefined || val === null) return undefined;
  if (typeof val === 'string') {
    const cleaned = cleanBlock(stripAnsi(val), DETAIL_MAX_CHARS).trim();
    return cleaned || undefined;
  }
  try {
    const json = JSON.stringify(val, null, 2);
    return cleanBlock(stripAnsi(json), DETAIL_MAX_CHARS);
  } catch {
    return undefined;
  }
}

function extractSummaryText(parsed: Record<string, unknown>): string {
  for (const key of ['summary', 'message', 'content', 'error', 'result']) {
    if (typeof parsed[key] === 'string' && parsed[key] !== '') {
      return parsed[key] as string;
    }
  }
  return '';
}

function extractFullText(parsed: Record<string, unknown>): string | undefined {
  if (typeof parsed.text === 'string' && parsed.text.trim() !== '') {
    const cleaned = cleanBlock(stripAnsi(parsed.text), SUMMARY_MAX_CHARS).trim();
    return cleaned || undefined;
  }
  return undefined;
}

function parseTimestampMs(parsed: Record<string, unknown>): { ms?: number; ts?: string } {
  if (typeof parsed.ts === 'string' && parsed.ts.trim()) {
    const d = parseGatewayTime(parsed.ts);
    return { ...(d ? { ms: d.getTime() } : {}), ts: cleanText(parsed.ts, 64) };
  }
  if (typeof parsed.timestamp === 'string' && parsed.timestamp.trim()) {
    const d = parseGatewayTime(parsed.timestamp);
    return { ...(d ? { ms: d.getTime() } : {}), ts: cleanText(parsed.timestamp, 64) };
  }
  if (typeof parsed.at_ms === 'number' && Number.isFinite(parsed.at_ms)) {
    return { ms: parsed.at_ms };
  }
  if (typeof parsed.at === 'string' && parsed.at.trim()) {
    const d = parseGatewayTime(parsed.at);
    return { ...(d ? { ms: d.getTime() } : {}), ts: cleanText(parsed.at, 64) };
  }
  return {};
}

/**
 * Parse a JSONL transcript (`fetch_blob{run_id}`) into cleaned, structured `TranscriptRecord[]`.
 * Handles both `escurel-runner-core` (`ts`, `attempt`, `kind`, `name`, `args_digest`, `summary`)
 * and richer structured entries (`input`/`args`/`output`/`detail`, `thinking`/`progress`/`system`/`result`/`stderr`).
 */
export function parseTranscriptJsonl(raw: string): TranscriptRecord[] {
  const lines = raw.split(/\r?\n/).filter((l) => l.trim().length > 0);
  const rows: Array<TranscriptRecord & { at?: number; line: number }> = [];

  for (const [lineIdx, line] of lines.entries()) {
    if (rows.length >= MAX_RECORDS) break;
    let parsed: Record<string, unknown> | undefined;
    try {
      const val = JSON.parse(line) as unknown;
      if (val && typeof val === 'object' && !Array.isArray(val)) {
        parsed = val as Record<string, unknown>;
      }
    } catch {
      // Fall through to plain-text line preservation.
    }

    if (!parsed) {
      rows.push({
        i: 0,
        kind: 'message',
        attempt: 1,
        summary: cleanBlock(stripAnsi(line), SUMMARY_MAX_CHARS).trim(),
        rawLine: line,
        line: lineIdx,
      });
      continue;
    }

    const kind = normalizeTranscriptKind(parsed.kind ?? parsed.type);
    const attempt =
      typeof parsed.attempt === 'number' && Number.isFinite(parsed.attempt) && parsed.attempt >= 1
        ? Math.floor(parsed.attempt)
        : 1;
    const rawName =
      typeof parsed.name === 'string'
        ? parsed.name
        : typeof parsed.tool === 'string'
          ? parsed.tool
          : undefined;
    const name = rawName ? cleanText(stripAnsi(rawName), 160) : undefined;
    const rawDigest =
      typeof parsed.args_digest === 'string'
        ? parsed.args_digest
        : typeof parsed.digest === 'string'
          ? parsed.digest
          : undefined;
    const digest = rawDigest ? cleanText(stripAnsi(rawDigest), 120) : undefined;

    const structured = extractStructuredField(parsed);
    const detail = formatDetail(structured);
    const fullText = extractFullText(parsed);
    const rawSummary = extractSummaryText(parsed);
    let summary = rawSummary
      ? cleanBlock(stripAnsi(rawSummary), SUMMARY_MAX_CHARS).trim()
      : fullText ?? '';
    if (!summary && structured !== undefined) {
      summary = summarizeStructuredValue(structured);
    }

    const { ms, ts } = parseTimestampMs(parsed);

    rows.push({
      i: 0,
      kind,
      attempt,
      ...(name ? { name } : {}),
      ...(digest ? { digest } : {}),
      summary,
      ...(fullText && fullText !== summary ? { text: fullText } : {}),
      ...(detail ? { detail } : {}),
      ...(ts ? { ts } : {}),
      rawLine: line,
      ...(ms !== undefined ? { at: ms } : {}),
      line: lineIdx,
    });
  }

  const firstAt = rows.reduce<number | undefined>(
    (min, r) => (r.at === undefined ? min : min === undefined ? r.at : Math.min(min, r.at)),
    undefined,
  );

  return rows.map(({ at, line: _line, ...rec }, i) => ({
    ...rec,
    i,
    ...(at !== undefined && firstAt !== undefined ? { offsetMs: Math.max(0, at - firstAt) } : {}),
  }));
}
