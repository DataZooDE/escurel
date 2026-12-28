/**
 * A small markdown parser for page bodies: headings, paragraphs, lists, fenced code, block quotes,
 * rules and pipe tables, with strong, emphasis, code, links and wikilinks inline.
 *
 * It produces a TREE, and the webview builds elements from it. There is no HTML string anywhere,
 * so there is nothing to sanitise: raw HTML in the source is literal text, an image is its alt
 * text (the one exception is a reference to a stored Evolve chart, see `CHART_REF`, which the host
 * resolves itself), and a link survives only with an http(s) or mailto target. No `vscode` import, so it is
 * tested without one.
 *
 * Not CommonMark. Deliberately a subset (SPEC §9: render plain markdown tables, defer rich
 * blocks), and every construct it does not recognise stays as the text it was.
 */

export type Inline =
  | { t: 'text'; v: string }
  | { t: 'strong'; c: Inline[] }
  | { t: 'em'; c: Inline[] }
  | { t: 'del'; c: Inline[] }
  | { t: 'code'; v: string }
  | { t: 'link'; href: string; c: Inline[] }
  | { t: 'wikilink'; target: string; label?: string }
  | { t: 'chart'; comparison: string; chart: string; alt: string };

export type Align = 'left' | 'right' | 'center' | null;

export type AlertVariant = 'note' | 'tip' | 'important' | 'warning' | 'caution';

export type Block =
  | { t: 'h'; level: 1 | 2 | 3 | 4 | 5 | 6; c: Inline[] }
  | { t: 'p'; c: Inline[] }
  | {
      t: 'ul' | 'ol';
      items: Inline[][];
      /** Per-item task-list checkbox state (`true` checked, `false` unchecked, `undefined` normal item). */
      checked?: (boolean | undefined)[];
      /** Per-item nested blocks (indented sub-lists). */
      sub?: (Block[] | undefined)[];
    }
  | { t: 'code'; lang?: string; v: string }
  | { t: 'quote'; c: Block[] }
  | { t: 'alert'; variant: AlertVariant; c: Block[] }
  | { t: 'hr' }
  | { t: 'table'; align: Align[]; head: Inline[][]; rows: Inline[][][] };

const MAX_QUOTE_DEPTH = 6;
const MAX_LIST_DEPTH = 6;

/**
 * The only image target the parser keeps: `evolve-chart:<comparison>/<chart>`. It names a chart
 * stored in Evolve; it is not a URL and nothing is loaded from it. Whether and how it is drawn is
 * the host's decision (it fetches the chart itself and checks it), so a page cannot make the
 * viewer load anything. Any other image stays its alt text.
 */
export const CHART_REF = /^evolve-chart:([A-Za-z0-9_.-]{1,128})\/([a-z0-9_]{1,64})$/;

/** The key a resolved chart is filed under. */
export function chartKey(comparison: string, chart: string): string {
  return `${comparison}/${chart}`;
}

/** Every chart reference in a body, in order and without repeats. */
export function chartRefs(src: string): { comparison: string; chart: string }[] {
  const seen = new Set<string>();
  const found: { comparison: string; chart: string }[] = [];
  const walkInline = (nodes: Inline[]): void => {
    for (const n of nodes) {
      if (n.t === 'chart') {
        const key = chartKey(n.comparison, n.chart);
        if (!seen.has(key)) {
          seen.add(key);
          found.push({ comparison: n.comparison, chart: n.chart });
        }
      } else if ('c' in n) walkInline(n.c);
    }
  };
  const walk = (blocks: Block[]): void => {
    for (const b of blocks) {
      switch (b.t) {
        case 'h':
        case 'p':
          walkInline(b.c);
          break;
        case 'ul':
        case 'ol':
          b.items.forEach(walkInline);
          b.sub?.forEach((children) => {
            if (children) walk(children);
          });
          break;
        case 'quote':
        case 'alert':
          walk(b.c);
          break;
        case 'table':
          b.head.forEach(walkInline);
          b.rows.forEach((row) => row.forEach(walkInline));
          break;
        default:
          break;
      }
    }
  };
  walk(parseMarkdown(src));
  return found;
}

/**
 * Whether a fenced code block info string selects an embedded `anofox-visualization` chunk
 * (`{sql}`, `{sql ...}`, `anofox-viz`, `anofox`, `viz`). Plain `sql` fences stay code blocks.
 */
export function isVizLang(lang?: string): boolean {
  if (!lang) return false;
  const t = lang.trim().toLowerCase();
  if (t === '{sql}') return true;
  if (t.startsWith('{sql') && t.endsWith('}')) {
    const rest = t.slice(4, -1);
    return rest === '' || rest.startsWith(' ') || rest.startsWith('\t') || rest.startsWith(',');
  }
  return t === 'anofox-viz' || t === 'anofox' || t === 'viz';
}

export interface VizFenceMeta {
  include: boolean;
  label?: string;
  caption?: string;
  alt?: string;
  width?: number;
  height?: number;
  theme?: string;
  sql: string;
}

function unquoteVizDirective(raw: string): string {
  const t = raw.trim();
  if (
    t.length >= 2 &&
    ((t.startsWith('"') && t.endsWith('"')) || (t.startsWith("'") && t.endsWith("'")))
  ) {
    return t.slice(1, -1);
  }
  return t;
}

function parsePositiveInt(raw: string | undefined): number | undefined {
  if (!raw) return undefined;
  const n = Number(raw.trim());
  return Number.isFinite(n) && n > 0 ? Math.round(n) : undefined;
}

/** Parse leading `#| key: value` directives from an `anofox-visualization` fence body. */
export function parseVizFence(code: string): VizFenceMeta {
  const opts = new Map<string, string>();
  const body: string[] = [];
  let inHead = true;
  for (const line of code.replace(/\r\n?/g, '\n').split('\n')) {
    if (inHead) {
      const t = line.trimStart();
      if (t.startsWith('#|')) {
        const rest = t.slice(2);
        const colon = rest.indexOf(':');
        if (colon !== -1) {
          const key = rest.slice(0, colon).trim().toLowerCase();
          const val = unquoteVizDirective(rest.slice(colon + 1));
          opts.set(key, val);
        }
        continue;
      }
      if (t === '' && opts.size === 0) continue;
      inHead = false;
    }
    body.push(line);
  }
  const include = opts.get('include')?.toLowerCase() !== 'false';
  const label = opts.get('label');
  const caption = opts.get('fig-cap') ?? opts.get('tbl-cap') ?? opts.get('caption');
  const alt = opts.get('fig-alt') ?? opts.get('alt');
  const width = parsePositiveInt(opts.get('width'));
  const height = parsePositiveInt(opts.get('height'));
  const theme = opts.get('theme')?.trim() || undefined;
  return {
    include,
    ...(label ? { label } : {}),
    ...(caption ? { caption } : {}),
    ...(alt ? { alt } : {}),
    ...(width !== undefined ? { width } : {}),
    ...(height !== undefined ? { height } : {}),
    ...(theme ? { theme } : {}),
    sql: body.join('\n'),
  };
}

/** Bucket a measured container width into discrete server cache keys (360 / 600 / 760 / 920). */
export function bucketVizWidth(width: number, compactMobile = false): number {
  if (!Number.isFinite(width) || width <= 0) {
    return compactMobile ? 360 : 760;
  }
  if (width <= 520) return 360;
  if (width <= 700) return 600;
  if (width <= 860) return 760;
  return 920;
}

/** Resolve the effective light/dark theme from explicit `data-theme` attributes or OS preference. */
export function detectVizTheme(host?: Element | null): 'light' | 'dark' {
  const explicit =
    host?.getAttribute('data-theme') ??
    host?.closest?.('[data-theme]')?.getAttribute('data-theme') ??
    (typeof document !== 'undefined'
      ? document.documentElement?.getAttribute('data-theme') ??
        document.body?.getAttribute('data-theme')
      : null);
  if (explicit === 'dark') return 'dark';
  if (explicit === 'light') return 'light';
  if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
    return window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
  }
  return 'light';
}

/** True when a Markdown body contains at least one visible `anofox-visualization` fence. */
export function hasVizBlocks(src: string): boolean {
  for (const b of parseMarkdown(src)) {
    if (b.t === 'code' && isVizLang(b.lang) && parseVizFence(b.v).include) {
      return true;
    }
  }
  return false;
}

export function parseMarkdown(src: string): Block[] {
  return parseBlocks(src.replace(/\r\n?/g, '\n').split('\n'), 0);
}

// ── blocks ───────────────────────────────────────────────────────────────

const HEADING = /^ {0,3}(#{1,6})[ \t]+(.*?)[ \t]*#*[ \t]*$/;
const HR = /^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/;
const FENCE = /^ {0,3}(`{3,}|~{3,})[ \t]*([^\n]*?)[ \t]*$/;
const LIST_ITEM = /^( {0,3})([-*+]|\d{1,9}[.)])[ \t]+(.*)$/;
const ANY_LIST_ITEM = /^([ \t]*)([-*+]|\d{1,9}[.)])[ \t]+(.*)$/;
const TASK_MARKER = /^\[([ xX])\][ \t]+(.*)$/;
const ALERT_MARKER = /^\[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\][ \t]*(.*)$/i;
const QUOTE = /^ {0,3}>[ \t]?(.*)$/;
const TABLE_SEPARATOR = /^[ \t]*\|?[ \t]*:?-+:?[ \t]*(?:\|[ \t]*:?-+:?[ \t]*)*\|?[ \t]*$/;

function indentWidth(line: string): number {
  let width = 0;
  for (let i = 0; i < line.length; i += 1) {
    const ch = line[i];
    if (ch === ' ') width += 1;
    else if (ch === '\t') width += 4 - (width % 4);
    else break;
  }
  return width;
}

function dedentLines(lines: string[]): string[] {
  let min = Infinity;
  for (const line of lines) {
    if (line.trim() === '') continue;
    const w = indentWidth(line);
    if (w < min) min = w;
  }
  if (!Number.isFinite(min) || min === 0) return lines;
  return lines.map((line) => {
    let removed = 0;
    let idx = 0;
    while (idx < line.length && removed < min) {
      const ch = line[idx];
      if (ch === ' ') {
        removed += 1;
        idx += 1;
      } else if (ch === '\t') {
        const step = 4 - (removed % 4);
        removed += step;
        idx += 1;
      } else {
        break;
      }
    }
    return line.slice(idx);
  });
}

function startsBlock(line: string): boolean {
  return (
    HEADING.test(line) ||
    HR.test(line) ||
    FENCE.test(line) ||
    QUOTE.test(line) ||
    LIST_ITEM.test(line)
  );
}

function parseBlocks(lines: string[], depth: number): Block[] {
  const out: Block[] = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i]!;
    if (line.trim() === '') {
      i += 1;
      continue;
    }

    const fence = FENCE.exec(line);
    if (fence) {
      const marker = fence[1]!;
      const body: string[] = [];
      i += 1;
      while (i < lines.length && !lines[i]!.trim().startsWith(marker)) {
        body.push(lines[i]!);
        i += 1;
      }
      i += 1; // the closing fence, or past the end
      out.push({ t: 'code', ...(fence[2] ? { lang: fence[2] } : {}), v: body.join('\n') });
      continue;
    }

    const heading = HEADING.exec(line);
    if (heading) {
      out.push({
        t: 'h',
        level: heading[1]!.length as 1 | 2 | 3 | 4 | 5 | 6,
        c: parseInline(heading[2]!),
      });
      i += 1;
      continue;
    }

    if (HR.test(line)) {
      out.push({ t: 'hr' });
      i += 1;
      continue;
    }

    if (line.includes('|') && i + 1 < lines.length && TABLE_SEPARATOR.test(lines[i + 1]!)) {
      const head = splitRow(line);
      const sep = splitRow(lines[i + 1]!);
      if (head.length === sep.length && head.length > 0) {
        const rows: Inline[][][] = [];
        i += 2;
        while (i < lines.length && lines[i]!.includes('|') && lines[i]!.trim() !== '') {
          rows.push(fit(splitRow(lines[i]!), head.length).map(parseInline));
          i += 1;
        }
        out.push({
          t: 'table',
          align: sep.map(alignOf),
          head: head.map(parseInline),
          rows,
        });
        continue;
      }
    }

    if (QUOTE.test(line)) {
      const inner: string[] = [];
      while (i < lines.length && QUOTE.test(lines[i]!)) {
        inner.push(QUOTE.exec(lines[i]!)![1]!);
        i += 1;
      }
      // Hostile nesting ("> > > > ...") is read as text past a depth, not recursed into for ever.
      if (depth >= MAX_QUOTE_DEPTH) {
        out.push({ t: 'p', c: [{ t: 'text', v: inner.join(' ') }] });
        continue;
      }
      const alertMatch = inner.length > 0 ? ALERT_MARKER.exec(inner[0]!.trim()) : null;
      if (alertMatch) {
        const variant = alertMatch[1]!.toLowerCase() as AlertVariant;
        const tail = alertMatch[2]!.trim();
        const rest = tail ? [tail, ...inner.slice(1)] : inner.slice(1);
        out.push({ t: 'alert', variant, c: parseBlocks(rest, depth + 1) });
        continue;
      }
      out.push({ t: 'quote', c: parseBlocks(inner, depth + 1) });
      continue;
    }

    const item = LIST_ITEM.exec(line);
    if (item) {
      const ordered = /\d/.test(item[2]!);
      const baseIndent = indentWidth(item[1]!);
      const rawItems: { text: string; checked?: boolean; childLines: string[] }[] = [];
      while (i < lines.length) {
        const cur = lines[i]!;
        if (cur.trim() === '') break;
        const curIndent = indentWidth(cur);
        const m = ANY_LIST_ITEM.exec(cur);
        if (m && curIndent <= baseIndent) {
          if (curIndent === baseIndent && /\d/.test(m[2]!) === ordered) {
            const task = TASK_MARKER.exec(m[3]!);
            if (task) {
              rawItems.push({
                text: task[2]!,
                checked: task[1]!.toLowerCase() === 'x',
                childLines: [],
              });
            } else {
              rawItems.push({ text: m[3]!, childLines: [] });
            }
            i += 1;
            continue;
          }
          break;
        }
        if (curIndent > baseIndent && rawItems.length > 0) {
          const target = rawItems[rawItems.length - 1]!;
          if (m || target.childLines.length > 0) {
            target.childLines.push(cur);
            i += 1;
            continue;
          }
          target.text += ' ' + cur.trim(); // an indented continuation line
          i += 1;
          continue;
        }
        break;
      }
      const items = rawItems.map((it) => parseInline(it.text));
      const hasTask = rawItems.some((it) => it.checked !== undefined);
      const hasSub = depth < MAX_LIST_DEPTH && rawItems.some((it) => it.childLines.length > 0);
      out.push({
        t: ordered ? 'ol' : 'ul',
        items,
        ...(hasTask ? { checked: rawItems.map((it) => it.checked) } : {}),
        ...(hasSub
          ? {
              sub: rawItems.map((it) =>
                it.childLines.length > 0
                  ? parseBlocks(dedentLines(it.childLines), depth + 1)
                  : undefined,
              ),
            }
          : {}),
      });
      continue;
    }

    const para: string[] = [line.trim()];
    i += 1;
    while (i < lines.length && lines[i]!.trim() !== '' && !startsBlock(lines[i]!)) {
      para.push(lines[i]!.trim());
      i += 1;
    }
    out.push({ t: 'p', c: parseInline(para.join(' ')) });
  }
  return out;
}

/** Cells of a pipe row, without the outer pipes; `\|` is a literal pipe. */
function splitRow(line: string): string[] {
  const cells: string[] = [];
  let cur = '';
  for (let i = 0; i < line.length; i += 1) {
    const ch = line[i]!;
    if (ch === '\\' && line[i + 1] === '|') {
      cur += '|';
      i += 1;
    } else if (ch === '|') {
      cells.push(cur);
      cur = '';
    } else {
      cur += ch;
    }
  }
  cells.push(cur);
  if (cells.length > 0 && cells[0]!.trim() === '') cells.shift();
  if (cells.length > 0 && cells[cells.length - 1]!.trim() === '') cells.pop();
  return cells.map((c) => c.trim());
}

function fit(cells: string[], n: number): string[] {
  const out = cells.slice(0, n);
  while (out.length < n) out.push('');
  return out;
}

function alignOf(sep: string): Align {
  const left = sep.startsWith(':');
  const right = sep.endsWith(':');
  if (left && right) return 'center';
  if (right) return 'right';
  if (left) return 'left';
  return null;
}

// ── inline ───────────────────────────────────────────────────────────────

const SAFE_SCHEME = /^(?:https?:\/\/|mailto:)\S+$/i;

/** A link survives only with an http(s) or mailto target and no control characters in it. */
function safeHref(href: string): boolean {
  if (!SAFE_SCHEME.test(href)) return false;
  for (let i = 0; i < href.length; i += 1) if (href.charCodeAt(i) < 0x20) return false;
  return true;
}

function push(out: Inline[], node: Inline): void {
  const last = out[out.length - 1];
  if (node.t === 'text' && last?.t === 'text') last.v += node.v;
  else out.push(node);
}

export function parseInline(src: string): Inline[] {
  const out: Inline[] = [];
  let i = 0;
  const text = (v: string) => push(out, { t: 'text', v });

  while (i < src.length) {
    const ch = src[i]!;

    if (ch === '\\' && i + 1 < src.length && /[\\`*_[\]()#+\-.!|>~]/.test(src[i + 1]!)) {
      text(src[i + 1]!);
      i += 2;
      continue;
    }

    if (ch === '`') {
      let run = 1;
      while (src[i + run] === '`') run += 1;
      const ticks = '`'.repeat(run);
      const end = src.indexOf(ticks, i + run);
      if (end !== -1) {
        push(out, { t: 'code', v: src.slice(i + run, end).trim() });
        i = end + run;
        continue;
      }
      text(ticks);
      i += run;
      continue;
    }

    if (ch === '[' && src[i + 1] === '[') {
      const end = src.indexOf(']]', i + 2);
      if (end !== -1) {
        const inner = src.slice(i + 2, end);
        if (inner.trim() !== '' && !inner.includes('\n') && !inner.includes('[')) {
          const bar = inner.indexOf('|');
          const target = (bar === -1 ? inner : inner.slice(0, bar)).trim();
          const label = bar === -1 ? undefined : inner.slice(bar + 1).trim();
          if (target) {
            push(out, { t: 'wikilink', target, ...(label ? { label } : {}) });
            i = end + 2;
            continue;
          }
        }
      }
    }

    if ((ch === '[' || (ch === '!' && src[i + 1] === '[')) && !(ch === '[' && src[i + 1] === '[')) {
      const image = ch === '!';
      const open = image ? i + 1 : i;
      const close = matchBracket(src, open);
      if (close !== -1 && src[close + 1] === '(') {
        const paren = src.indexOf(')', close + 2);
        if (paren !== -1) {
          const label = src.slice(open + 1, close);
          const href =
            src
              .slice(close + 2, paren)
              .trim()
              .split(/\s+/)[0] ?? '';
          if (image) {
            const ref = CHART_REF.exec(href);
            if (ref) {
              push(out, { t: 'chart', comparison: ref[1]!, chart: ref[2]!, alt: label });
            } else {
              // An image would load a URL on its own; show what it says instead.
              text(label);
            }
            i = paren + 1;
            continue;
          }
          if (safeHref(href)) {
            push(out, { t: 'link', href, c: parseInline(label) });
            i = paren + 1;
            continue;
          }
        }
      }
    }

    if (ch === '~' && src[i + 1] === '~') {
      const end = src.indexOf('~~', i + 2);
      if (end > i + 2) {
        push(out, { t: 'del', c: parseInline(src.slice(i + 2, end)) });
        i = end + 2;
        continue;
      }
    }

    if ((ch === '*' || ch === '_') && src[i + 1] === ch) {
      const end = src.indexOf(ch + ch, i + 2);
      if (end > i + 2) {
        push(out, { t: 'strong', c: parseInline(src.slice(i + 2, end)) });
        i = end + 2;
        continue;
      }
    }

    if (ch === '*' || ch === '_') {
      const prev = src[i - 1];
      const boundary = ch === '*' || prev === undefined || /[\s([{>,.;:!?"'-]/.test(prev);
      if (boundary && src[i + 1] !== undefined && !/\s/.test(src[i + 1]!)) {
        let end = src.indexOf(ch, i + 1);
        while (end !== -1 && (src[end + 1] === ch || /\s/.test(src[end - 1]!))) {
          end = src[end + 1] === ch ? src.indexOf(ch, end + 2) : src.indexOf(ch, end + 1);
        }
        if (end > i + 1) {
          const next = src[end + 1];
          if (ch === '*' || next === undefined || /[\s)\]}<,.;:!?"'-]/.test(next)) {
            push(out, { t: 'em', c: parseInline(src.slice(i + 1, end)) });
            i = end + 1;
            continue;
          }
        }
      }
    }

    text(ch);
    i += 1;
  }
  return out;
}

/** The `]` closing the `[` at `open`, counting nesting; -1 if there is none. */
function matchBracket(src: string, open: number): number {
  let depth = 0;
  for (let i = open; i < src.length; i += 1) {
    const ch = src[i];
    if (ch === '\\') i += 1;
    else if (ch === '[') depth += 1;
    else if (ch === ']') {
      depth -= 1;
      if (depth === 0) return i;
    }
  }
  return -1;
}
