import { PLUMBING_METADATA_KEYS } from './draftSummary';

const VALID_YAML_KEY = /^[A-Za-z0-9_-]+$/;

function yamlDoubleQuote(value: string): string {
  return JSON.stringify(value);
}

function unquoteYamlScalar(raw: string): string {
  const trimmed = raw.trim();
  if (trimmed.length >= 2 && trimmed.startsWith('"') && trimmed.endsWith('"')) {
    try {
      const parsed = JSON.parse(trimmed);
      if (typeof parsed === 'string') return parsed;
    } catch {
      return trimmed
        .slice(1, -1)
        .replace(/\\"/g, '"')
        .replace(/\\\\/g, '\\');
    }
  }
  if (trimmed.length >= 2 && trimmed.startsWith("'") && trimmed.endsWith("'")) {
    return trimmed.slice(1, -1).replace(/''/g, "'");
  }
  return trimmed;
}

/**
 * Extract editable top-level scalar YAML frontmatter fields (excluding plumbing keys and nested blocks).
 */
export function extractEditableFrontmatterFields(
  markdown: string,
): Array<{ key: string; value: string }> {
  const clean = String(markdown ?? '').replace(/^\uFEFF/, '');
  const match = /^---\r?\n([\s\S]*?)\r?\n---(?:\r?\n|$)/.exec(clean);
  if (!match) return [];
  const lines = (match[1] ?? '').split(/\r?\n/);
  const result: Array<{ key: string; value: string }> = [];

  for (let i = 0; i < lines.length; i++) {
    const line = lines[i] ?? '';
    if (!line.trim() || /^\s/.test(line) || line.trimStart().startsWith('#')) continue;
    const kv = /^([A-Za-z0-9_-]+):[ \t]*(.*)$/.exec(line);
    if (!kv) continue;
    const key = kv[1] ?? '';
    const rawVal = (kv[2] ?? '').trim();
    if (!key || PLUMBING_METADATA_KEYS.has(key)) continue;
    // Skip nested block mappings/sequences, block scalars, and flow collections.
    if (rawVal === '' && i + 1 < lines.length && /^[ \t]+\S/.test(lines[i + 1] ?? '')) continue;
    if (/^[|>][+-]?\d*$/.test(rawVal)) continue;
    if (/^[\[{]/.test(rawVal)) continue;
    result.push({ key, value: unquoteYamlScalar(rawVal) });
  }
  return result;
}

/**
 * Safely update or add top-level scalar YAML frontmatter keys using YAML-safe double-quoting.
 * - Preserves UTF-8 BOM, line endings (CRLF vs LF), nested YAML blocks, comments, and Markdown body.
 * - Ignores plumbing keys (`kind`, `skill`, `id`, `backend_ref`, `page_kind`, `base_version`)
 *   and refuses to overwrite nested block keys as scalars.
 */
export function applyFrontmatterFieldEdits(
  markdown: string,
  edits: Record<string, string>,
): string {
  const filteredEntries = Object.entries(edits).filter(
    ([key]) => VALID_YAML_KEY.test(key) && !PLUMBING_METADATA_KEYS.has(key),
  );
  if (filteredEntries.length === 0) return markdown;

  const raw = String(markdown ?? '');
  const hasBom = raw.startsWith('\uFEFF');
  const withoutBom = hasBom ? raw.slice(1) : raw;
  const fmMatch = /^(---\r?\n)([\s\S]*?)(\r?\n---(?:\r?\n|$))/.exec(withoutBom);

  if (!fmMatch) {
    const eol = withoutBom.includes('\r\n') ? '\r\n' : '\n';
    const newLines = filteredEntries.map(([key, value]) => `${key}: ${yamlDoubleQuote(value)}`);
    const prefix = `---${eol}${newLines.join(eol)}${eol}---${eol}`;
    return `${hasBom ? '\uFEFF' : ''}${prefix}${withoutBom}`;
  }

  const openFence = fmMatch[1]!;
  const fmContent = fmMatch[2]!;
  const closeFence = fmMatch[3]!;
  const body = withoutBom.slice(fmMatch[0].length);
  const eol = openFence.includes('\r\n') ? '\r\n' : '\n';

  const pending = new Map(filteredEntries);
  const lines = fmContent.split(/\r?\n/);
  const updatedLines: string[] = [];

  for (let i = 0; i < lines.length; i++) {
    const line = lines[i]!;
    if (!line.trim() || /^\s/.test(line) || line.trimStart().startsWith('#')) {
      updatedLines.push(line);
      continue;
    }
    const kv = /^([A-Za-z0-9_-]+):[ \t]*(.*)$/.exec(line);
    if (!kv) {
      updatedLines.push(line);
      continue;
    }
    const key = kv[1]!;
    const rawVal = (kv[2] ?? '').trim();
    if (!pending.has(key)) {
      updatedLines.push(line);
      continue;
    }

    const isNestedBlock =
      (rawVal === '' && i + 1 < lines.length && /^[ \t]+\S/.test(lines[i + 1] ?? '')) ||
      /^[|>][+-]?\d*$/.test(rawVal) ||
      /^[\[{]/.test(rawVal);

    if (isNestedBlock) {
      // Never flatten/corrupt a nested YAML block or block scalar into a single scalar line.
      pending.delete(key);
      updatedLines.push(line);
      continue;
    }

    updatedLines.push(`${key}: ${yamlDoubleQuote(pending.get(key)!)}`);
    pending.delete(key);
  }

  for (const [key, value] of pending) {
    updatedLines.push(`${key}: ${yamlDoubleQuote(value)}`);
  }

  return `${hasBom ? '\uFEFF' : ''}${openFence}${updatedLines.join(eol)}${closeFence}${body}`;
}
