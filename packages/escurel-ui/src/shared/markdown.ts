/**
 * A small markdown parser for page bodies: headings (ATX and setext), paragraphs, hard line
 * breaks, lists (with task items, ordered list start numbers, and nested blocks), fenced code,
 * block quotes, alerts, rules and pipe tables, with strong, emphasis, strikethrough, code, links,
 * wikilinks and chart references inline.
 *
 * It produces a TREE, and the webview builds elements from it. There is no HTML string anywhere,
 * so there is nothing to sanitise: raw HTML in the source is literal text, an image is its alt
 * text (the one exception is a reference to a stored Evolve chart, see `CHART_REF`, which the host
 * resolves itself), and a link survives only with an http(s) or mailto target. No `vscode` import,
 * so it is tested without one.
 *
 * Runs in linear time O(n) on hostile/pathological inputs (precomputed backtick, wikilink, and
 * balanced-paren indices plus a CommonMark-style delimiter stack with `openersBottom`), with
 * bounded quote, list, and inline nesting depths. Unrecognised constructs and content past depth
 * limits stay as literal text — never silently dropped.
 */

export type Inline =
  | { t: 'text'; v: string }
  | { t: 'strong'; c: Inline[] }
  | { t: 'em'; c: Inline[] }
  | { t: 'del'; c: Inline[] }
  | { t: 'code'; v: string }
  | { t: 'br' }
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
      /** Starting ordinal for ordered lists when not 1. */
      start?: number;
      items: Inline[][];
      /** Per-item task-list checkbox state (`true` checked, `false` unchecked, `undefined` normal item). */
      checked?: (boolean | undefined)[];
      /** Per-item nested blocks (indented sub-lists, blockquotes, code fences, paragraphs). */
      sub?: (Block[] | undefined)[];
    }
  | { t: 'code'; lang?: string; v: string }
  | { t: 'quote'; c: Block[] }
  | { t: 'alert'; variant: AlertVariant; c: Block[] }
  | { t: 'hr' }
  | { t: 'table'; align: Align[]; head: Inline[][]; rows: Inline[][][] };

const MAX_QUOTE_DEPTH = 6;
const MAX_LIST_DEPTH = 6;
const MAX_INLINE_DEPTH = 16;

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
  theme?: 'light' | 'dark';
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

function parseClampedInt(raw: string | undefined, min: number, max: number): number | undefined {
  if (!raw) return undefined;
  const t = raw.trim();
  if (!/^\d+$/.test(t)) return undefined;
  const n = Number(t);
  if (!Number.isSafeInteger(n)) return undefined;
  return Math.max(min, Math.min(max, n));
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
  const label = opts.get('label') || undefined;
  const caption = opts.get('fig-cap') || opts.get('tbl-cap') || opts.get('caption') || undefined;
  const alt = opts.get('fig-alt') || opts.get('alt') || undefined;
  const width = parseClampedInt(opts.get('width'), 240, 1600);
  const height = parseClampedInt(opts.get('height'), 120, 1200);
  const rawTheme = opts.get('theme');
  const theme: 'light' | 'dark' | undefined =
    rawTheme !== undefined
      ? rawTheme.trim().toLowerCase() === 'dark'
        ? 'dark'
        : 'light'
      : undefined;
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
  return parseBlocks(String(src ?? '').replace(/\r\n?/g, '\n').split('\n'), 0);
}

// ── blocks ───────────────────────────────────────────────────────────────

const SETEXT_UNDERLINE = /^ {0,3}(=+|-+)[ \t]*$/;
const HR = /^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/;
const LIST_ITEM = /^( {0,3})([-*+]|\d{1,9}[.)])([ \t]+)(.*)$/;
const ANY_LIST_ITEM = /^([ \t]*)([-*+]|\d{1,9}[.)])([ \t]+)(.*)$/;
const TASK_MARKER = /^\[([ xX])\][ \t]+(.*)$/;
const ALERT_MARKER = /^\[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\][ \t]*(.*)$/i;
const QUOTE = /^ {0,3}>[ \t]?(.*)$/;

/** Linear-time fence opener parser (avoids overlapping whitespace regex backtracking). */
function parseFenceOpen(line: string): { marker: string; info: string } | null {
  let i = 0;
  let spaces = 0;
  while (i < line.length && line[i] === ' ' && spaces < 3) {
    i += 1;
    spaces += 1;
  }
  const ch = line[i];
  if (ch !== '`' && ch !== '~') return null;
  const start = i;
  while (i < line.length && line[i] === ch) i += 1;
  const len = i - start;
  if (len < 3) return null;
  const marker = line.slice(start, i);
  const info = line.slice(i).trim();
  return { marker, info };
}

/** Linear-time table separator row check (avoids overlapping whitespace regex backtracking). */
function isTableSeparator(line: string): boolean {
  const trimmed = line.trim();
  if (trimmed.length === 0) return false;
  const inner = trimmed.startsWith('|') ? trimmed.slice(1) : trimmed;
  const body = inner.endsWith('|') ? inner.slice(0, -1) : inner;
  const parts = body.split('|');
  if (parts.length === 0) return false;
  for (const raw of parts) {
    const cell = raw.trim();
    if (cell.length === 0) return false;
    let s = 0;
    let e = cell.length;
    if (cell[s] === ':') s += 1;
    if (e > s && cell[e - 1] === ':') e -= 1;
    if (e <= s) return false;
    for (let k = s; k < e; k += 1) {
      if (cell[k] !== '-') return false;
    }
  }
  return true;
}

/** Linear-time ATX heading parser (avoids lazy/overlapping whitespace regex backtracking). */
function parseAtxHeading(line: string): { level: 1 | 2 | 3 | 4 | 5 | 6; content: string } | null {
  let i = 0;
  let spaces = 0;
  while (i < line.length && line[i] === ' ' && spaces < 3) {
    i += 1;
    spaces += 1;
  }
  let level = 0;
  while (i < line.length && line[i] === '#' && level <= 6) {
    i += 1;
    level += 1;
  }
  if (level === 0 || level > 6) return null;
  if (i >= line.length || (line[i] !== ' ' && line[i] !== '\t')) return null;
  while (i < line.length && (line[i] === ' ' || line[i] === '\t')) i += 1;

  let end = line.length;
  while (end > i && (line[end - 1] === ' ' || line[end - 1] === '\t')) end -= 1;
  let hashEnd = end;
  while (hashEnd > i && line[hashEnd - 1] === '#') hashEnd -= 1;
  if (
    hashEnd < end &&
    (hashEnd === i || line[hashEnd - 1] === ' ' || line[hashEnd - 1] === '\t')
  ) {
    end = hashEnd;
    while (end > i && (line[end - 1] === ' ' || line[end - 1] === '\t')) end -= 1;
  }
  return { level: level as 1 | 2 | 3 | 4 | 5 | 6, content: line.slice(i, end) };
}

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

function isClosingFence(line: string, marker: string): boolean {
  const trimmed = line.trim();
  if (trimmed.length < marker.length) return false;
  const ch = marker[0]!;
  for (let i = 0; i < trimmed.length; i += 1) {
    if (trimmed[i] !== ch) return false;
  }
  return true;
}

function startsBlock(line: string): boolean {
  return (
    parseAtxHeading(line) !== null ||
    HR.test(line) ||
    parseFenceOpen(line) !== null ||
    QUOTE.test(line) ||
    LIST_ITEM.test(line)
  );
}

function isTableStart(lines: string[], idx: number): boolean {
  const line = lines[idx];
  if (!line || !line.includes('|') || idx + 1 >= lines.length) return false;
  if (!isTableSeparator(lines[idx + 1]!)) return false;
  const head = splitRow(line);
  const sep = splitRow(lines[idx + 1]!);
  return head.length === sep.length && head.length > 0;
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

    const fence = parseFenceOpen(line);
    if (fence) {
      const { marker, info } = fence;
      const body: string[] = [];
      i += 1;
      while (i < lines.length && !isClosingFence(lines[i]!, marker)) {
        body.push(lines[i]!);
        i += 1;
      }
      i += 1; // the closing fence, or past the end
      out.push({ t: 'code', ...(info ? { lang: info } : {}), v: body.join('\n') });
      continue;
    }

    const heading = parseAtxHeading(line);
    if (heading) {
      out.push({
        t: 'h',
        level: heading.level,
        c: parseInline(heading.content),
      });
      i += 1;
      continue;
    }

    if (HR.test(line)) {
      out.push({ t: 'hr' });
      i += 1;
      continue;
    }

    if (isTableStart(lines, i)) {
      const head = splitRow(line);
      const sep = splitRow(lines[i + 1]!);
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
      const start = ordered ? Number.parseInt(item[2]!, 10) : 1;
      const baseIndent = indentWidth(item[1]!);
      const rawItems: { text: string; checked?: boolean; childLines: string[] }[] = [];
      let childFenceMarker: string | null = null;
      while (i < lines.length) {
        const cur = lines[i]!;
        if (cur.trim() === '') {
          if (childFenceMarker !== null && rawItems.length > 0) {
            rawItems[rawItems.length - 1]!.childLines.push('');
            i += 1;
            continue;
          }
          // Look ahead across blank lines to support loose lists and indented continuation blocks.
          let k = i + 1;
          while (k < lines.length && lines[k]!.trim() === '') k += 1;
          if (k >= lines.length || rawItems.length === 0) break;
          const next = lines[k]!;
          const nextIndent = indentWidth(next);
          if (nextIndent > baseIndent) {
            const target = rawItems[rawItems.length - 1]!;
            if (target.childLines.length > 0 || startsBlock(next.trimStart()) || nextIndent > baseIndent) {
              target.childLines.push('');
              i = k;
              continue;
            }
          }
          const nextItem = ANY_LIST_ITEM.exec(next);
          if (nextItem && nextIndent === baseIndent && /\d/.test(nextItem[2]!) === ordered) {
            i = k;
            continue;
          }
          break;
        }
        const curIndent = indentWidth(cur);
        const m = ANY_LIST_ITEM.exec(cur);
        if (m && curIndent <= baseIndent && childFenceMarker === null) {
          if (curIndent === baseIndent && /\d/.test(m[2]!) === ordered) {
            const task = TASK_MARKER.exec(m[4]!);
            if (task) {
              rawItems.push({
                text: task[2]!,
                checked: task[1]!.toLowerCase() === 'x',
                childLines: [],
              });
            } else {
              rawItems.push({ text: m[4]!, childLines: [] });
            }
            i += 1;
            continue;
          }
          break;
        }
        if (curIndent > baseIndent && rawItems.length > 0) {
          const target = rawItems[rawItems.length - 1]!;
          const trimmedStart = cur.trimStart();
          if (childFenceMarker !== null) {
            target.childLines.push(cur);
            if (isClosingFence(trimmedStart, childFenceMarker)) {
              childFenceMarker = null;
            }
            i += 1;
            continue;
          }
          const fenceStart = parseFenceOpen(trimmedStart);
          if (m || target.childLines.length > 0 || fenceStart || startsBlock(trimmedStart)) {
            target.childLines.push(cur);
            if (fenceStart) childFenceMarker = fenceStart.marker;
            i += 1;
            continue;
          }
          // Preserve trailing spaces for hard line breaks inside list items.
          target.text += '\n' + trimmedStart;
          i += 1;
          continue;
        }
        break;
      }
      const items = rawItems.map((it) => parseInline(it.text.trimEnd()));
      const hasTask = rawItems.some((it) => it.checked !== undefined);
      const hasChildren = rawItems.some((it) => it.childLines.length > 0);
      const sub = hasChildren
        ? rawItems.map((it): Block[] | undefined => {
            if (it.childLines.length === 0) return undefined;
            const dedented = dedentLines(it.childLines);
            if (depth >= MAX_LIST_DEPTH) {
              // Past MAX_LIST_DEPTH, keep all text as a flat paragraph with <br> line breaks.
              const flatLines = dedented.map((l) => l.trim()).filter((l) => l.length > 0);
              if (flatLines.length === 0) return undefined;
              const nodes: Inline[] = [];
              for (let k = 0; k < flatLines.length; k += 1) {
                if (k > 0) nodes.push({ t: 'br' });
                nodes.push({ t: 'text', v: flatLines[k]! });
              }
              return [{ t: 'p', c: nodes }];
            }
            return parseBlocks(dedented, depth + 1);
          })
        : undefined;
      out.push({
        t: ordered ? 'ol' : 'ul',
        ...(ordered && start !== 1 ? { start } : {}),
        items,
        ...(hasTask ? { checked: rawItems.map((it) => it.checked) } : {}),
        ...(sub?.some(Boolean) ? { sub } : {}),
      });
      continue;
    }

    // Collect paragraph lines, preserving trailing whitespace for hard line breaks.
    // Check for setext heading underline (`===` or `---`) immediately after the paragraph.
    const para: string[] = [line.trimStart()];
    i += 1;
    let setextLevel: 1 | 2 | null = null;
    while (i < lines.length && lines[i]!.trim() !== '') {
      const nextLine = lines[i]!;
      const setext = SETEXT_UNDERLINE.exec(nextLine);
      if (setext) {
        setextLevel = setext[1]![0] === '=' ? 1 : 2;
        i += 1;
        break;
      }
      if (startsBlock(nextLine) || isTableStart(lines, i)) break;
      para.push(nextLine.trimStart());
      i += 1;
    }
    para[para.length - 1] = para[para.length - 1]!.trimEnd();
    if (setextLevel !== null) {
      out.push({ t: 'h', level: setextLevel, c: parseInline(para.join('\n')) });
    } else {
      out.push({ t: 'p', c: parseInline(para.join('\n')) });
    }
  }
  return out;
}

// ── shared linear-time index helpers ─────────────────────────────────────

interface BacktickIndex {
  runs: Map<number, number[]>;
  cursors: Map<number, number>;
}

function buildBacktickIndex(src: string): BacktickIndex {
  const runs = new Map<number, number[]>();
  const cursors = new Map<number, number>();
  let i = 0;
  while (i < src.length) {
    if (src[i] === '`') {
      const start = i;
      while (i < src.length && src[i] === '`') i += 1;
      const len = i - start;
      let list = runs.get(len);
      if (!list) {
        list = [];
        runs.set(len, list);
      }
      list.push(start);
    } else {
      i += 1;
    }
  }
  return { runs, cursors };
}

function findMatchingBacktick(idx: BacktickIndex, len: number, minPos: number): number {
  const list = idx.runs.get(len);
  if (!list) return -1;
  let cur = idx.cursors.get(len) ?? 0;
  while (cur < list.length && list[cur]! < minPos) cur += 1;
  idx.cursors.set(len, cur);
  return cur < list.length ? list[cur]! : -1;
}

interface WikilinkIndex {
  closes: number[];
  opens: number[];
  newlines: number[];
  closeCur: number;
  openCur: number;
  nlCur: number;
}

function buildWikilinkIndex(src: string): WikilinkIndex {
  const closes: number[] = [];
  const opens: number[] = [];
  const newlines: number[] = [];
  for (let i = 0; i < src.length; i += 1) {
    const ch = src[i]!;
    if (ch === '[') opens.push(i);
    else if (ch === '\n') newlines.push(i);
    else if (ch === ']' && src[i + 1] === ']') closes.push(i);
  }
  return { closes, opens, newlines, closeCur: 0, openCur: 0, nlCur: 0 };
}

/** Return closing `]]` index if `src[start..]` starts a well-formed wikilink span, else -1. */
function findWikilinkEnd(idx: WikilinkIndex, start: number, allowNewlines = false): number {
  const minPos = start + 2;
  while (idx.closeCur < idx.closes.length && idx.closes[idx.closeCur]! < minPos) {
    idx.closeCur += 1;
  }
  if (idx.closeCur >= idx.closes.length) return -1;
  const end = idx.closes[idx.closeCur]!;
  while (idx.openCur < idx.opens.length && idx.opens[idx.openCur]! < minPos) {
    idx.openCur += 1;
  }
  if (idx.openCur < idx.opens.length && idx.opens[idx.openCur]! < end) return -1;
  if (!allowNewlines) {
    while (idx.nlCur < idx.newlines.length && idx.newlines[idx.nlCur]! < minPos) {
      idx.nlCur += 1;
    }
    if (idx.nlCur < idx.newlines.length && idx.newlines[idx.nlCur]! < end) return -1;
  }
  return end;
}

/** Cells of a pipe row, without the outer pipes; `\|`, `` `a|b` ``, and `[[p::q|z]]` stay intact. */
function splitRow(line: string): string[] {
  const btIdx = line.includes('`') ? buildBacktickIndex(line) : null;
  const wlIdx = line.includes('[[') ? buildWikilinkIndex(line) : null;
  const cells: string[] = [];
  let cur = '';
  let i = 0;
  while (i < line.length) {
    const ch = line[i]!;
    if (ch === '\\' && i + 1 < line.length) {
      const next = line[i + 1]!;
      if (next === '|') {
        cur += '|';
        i += 2;
        continue;
      }
      if (next === '\\') {
        cur += '\\\\';
        i += 2;
        continue;
      }
      if (next === '`') {
        cur += '\\`';
        i += 2;
        continue;
      }
    }
    if (ch === '`' && btIdx) {
      let run = 1;
      while (line[i + run] === '`') run += 1;
      const end = findMatchingBacktick(btIdx, run, i + run);
      if (end !== -1) {
        for (let k = i; k < end + run; k += 1) {
          if (line[k] === '\\' && line[k + 1] === '|') {
            cur += '|';
            k += 1;
          } else {
            cur += line[k]!;
          }
        }
        i = end + run;
        continue;
      }
      cur += line.slice(i, i + run);
      i += run;
      continue;
    }
    if (ch === '[' && line[i + 1] === '[' && wlIdx) {
      const end = findWikilinkEnd(wlIdx, i);
      if (end !== -1) {
        const inner = line.slice(i + 2, end);
        if (inner.trim() !== '') {
          cur += line.slice(i, end + 2).replace(/\\\|/g, '|');
          i = end + 2;
          continue;
        }
      }
    }
    if (ch === '|') {
      cells.push(cur);
      cur = '';
      i += 1;
      continue;
    }
    cur += ch;
    i += 1;
  }
  cells.push(cur);
  if (cells.length > 0 && cells[0]!.trim() === '') cells.shift();
  if (cells.length > 0 && cells[cells.length - 1]!.trim() === '') cells.pop();
  return cells.map((c) => c.trim());
}

/** Keep row width equal to header width without silently dropping overflow cells. */
function fit(cells: string[], n: number): string[] {
  if (n <= 0) return [];
  if (cells.length > n) {
    const out = cells.slice(0, n - 1);
    out.push(cells.slice(n - 1).join(' | '));
    return out;
  }
  const out = cells.slice();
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
const ESCAPABLE = /[\\`*_[\]()#+\-.!|>~]/;
const ASCII_PUNCT = /[!"#$%&'()*+,\-./:;<=>?@[\\\]^_`{|}~]/;

function isPunctChar(ch: string): boolean {
  return ASCII_PUNCT.test(ch) || /\p{P}/u.test(ch);
}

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

function buildParenCloseMap(src: string): Map<number, number> {
  const map = new Map<number, number>();
  const stack: number[] = [];
  for (let i = 0; i < src.length; i += 1) {
    const ch = src[i]!;
    if (ch === '\\') {
      i += 1;
    } else if (ch === '(') {
      stack.push(i);
    } else if (ch === ')' && stack.length > 0) {
      map.set(stack.pop()!, i);
    }
  }
  return map;
}

type InlineTag = 'strong' | 'em' | 'del';

interface DelimToken {
  kind: 'delim';
  ch: '*' | '_' | '~';
  count: number;
  origCount: number;
  canOpen: boolean;
  canClose: boolean;
  seq: number;
  openTags: InlineTag[];
  closeTags: InlineTag[];
  prev: DelimToken | null;
  next: DelimToken | null;
}

type InlineToken =
  | { kind: 'node'; node: Inline }
  | { kind: 'bracket'; v: '[' | '![' }
  | DelimToken;

interface BracketEntry {
  tokenIdx: number;
  labelStart: number;
  image: boolean;
  epoch: number;
  prevDelim: DelimToken | null;
}

function hasIndexInRange(sorted: number[], minInclusive: number, maxExclusive: number): boolean {
  let lo = 0;
  let hi = sorted.length;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (sorted[mid]! < minInclusive) lo = mid + 1;
    else hi = mid;
  }
  return lo < sorted.length && sorted[lo]! < maxExclusive;
}

function skipInlineSpaces(src: string, start: number, end: number): number {
  let i = start;
  while (i < end) {
    const ch = src.charCodeAt(i);
    if (ch === 0x20 || ch === 0x09 || ch === 0x0c || ch === 0x0d || ch === 0x0b) i += 1;
    else break;
  }
  return i;
}

function hasSafeSchemePrefix(src: string, start: number, end: number): boolean {
  const head = src.slice(start, Math.min(end, start + 8)).toLowerCase();
  return head.startsWith('http://') || head.startsWith('https://') || head.startsWith('mailto:');
}

function extractFirstHrefToken(src: string, start: number, end: number): string {
  let i = start;
  while (i < end && src.charCodeAt(i) > 0x20 && !/\s/.test(src[i]!)) i += 1;
  return src.slice(start, i);
}

function delimBottomKey(ch: '*' | '_' | '~', origCount: number, canOpen: boolean): number {
  const cIdx = ch === '*' ? 0 : ch === '_' ? 1 : 2;
  return cIdx * 6 + (origCount % 3) * 2 + (canOpen ? 1 : 0);
}

function trimTrailingSpaces(tokens: InlineToken[]): number {
  let removed = 0;
  while (tokens.length > 0) {
    const last = tokens[tokens.length - 1]!;
    if (last.kind !== 'node' || last.node.t !== 'text') break;
    const v = last.node.v;
    let end = v.length;
    while (end > 0 && v[end - 1] === ' ') end -= 1;
    const diff = v.length - end;
    if (diff === 0) break;
    removed += diff;
    if (end === 0) tokens.pop();
    else {
      last.node.v = v.slice(0, end);
      break;
    }
  }
  return removed;
}

function appendTextToken(tokens: InlineToken[], v: string): void {
  if (v.length === 0) return;
  const last = tokens[tokens.length - 1];
  if (last && last.kind === 'node' && last.node.t === 'text') {
    last.node.v += v;
  } else {
    tokens.push({ kind: 'node', node: { t: 'text', v } });
  }
}

function materializeTokens(tokens: InlineToken[], startIdx: number): Inline[] {
  const root: Inline[] = [];
  const stack: { tag: InlineTag; children: Inline[] }[] = [];
  let skippedDepth = 0;

  const target = (): Inline[] =>
    stack.length > 0 ? stack[stack.length - 1]!.children : root;

  const emitNode = (node: Inline): void => {
    push(target(), node);
  };

  for (let i = startIdx; i < tokens.length; i += 1) {
    const tok = tokens[i]!;
    if (tok.kind === 'node') {
      emitNode(tok.node);
      continue;
    }
    if (tok.kind === 'bracket') {
      emitNode({ t: 'text', v: tok.v });
      continue;
    }
    // Emit closing tags (inner -> outer).
    for (let c = 0; c < tok.closeTags.length; c += 1) {
      if (skippedDepth > 0) {
        skippedDepth -= 1;
        continue;
      }
      const frame = stack.pop();
      if (!frame) break;
      push(target(), { t: frame.tag, c: frame.children });
    }
    // Emit any remaining unmatched delimiter characters as literal text.
    if (tok.count > 0) {
      emitNode({ t: 'text', v: tok.ch.repeat(tok.count) });
    }
    // Emit opening tags (outer -> inner; pushed inner-first so iterate backwards).
    for (let o = tok.openTags.length - 1; o >= 0; o -= 1) {
      const tag = tok.openTags[o]!;
      if (stack.length >= MAX_INLINE_DEPTH) {
        // Bound AST nesting depth in O(1) without repeatedly copying child arrays.
        skippedDepth += 1;
      } else {
        stack.push({ tag, children: [] });
      }
    }
  }

  // Defensive drain (every matched open tag has a matching close tag).
  while (stack.length > 0) {
    const frame = stack.pop()!;
    for (const child of frame.children) push(target(), child);
  }

  return root;
}

export function parseInline(src: string): Inline[] {
  if (src.length === 0) return [];

  const btIdx = src.includes('`') ? buildBacktickIndex(src) : null;
  const wlIdx = src.includes('[[') ? buildWikilinkIndex(src) : null;
  const parenClose = src.includes('(') ? buildParenCloseMap(src) : null;
  const nlPositions = parenClose && src.includes('\n') ? [] as number[] : null;
  if (nlPositions) {
    for (let k = 0; k < src.length; k += 1) {
      if (src[k] === '\n') nlPositions.push(k);
    }
  }

  const tokens: InlineToken[] = [];
  const bracketStack: BracketEntry[] = [];
  let linkEpoch = 0;
  let activeLinks = 0;
  let delimHead: DelimToken | null = null;
  let delimTail: DelimToken | null = null;
  let delimSeq = 0;

  const pushDelim = (d: DelimToken): void => {
    d.prev = delimTail;
    d.next = null;
    if (delimTail) delimTail.next = d;
    else delimHead = d;
    delimTail = d;
    tokens.push(d);
  };

  const unlinkDelim = (d: DelimToken): void => {
    if (d.prev) d.prev.next = d.next;
    else delimHead = d.next;
    if (d.next) d.next.prev = d.prev;
    else delimTail = d.prev;
    d.prev = null;
    d.next = null;
  };

  const truncateDelimsAfter = (bottom: DelimToken | null): void => {
    if (bottom === null) {
      delimHead = null;
      delimTail = null;
    } else {
      bottom.next = null;
      delimTail = bottom;
    }
  };

  const processEmphasis = (stackBottom: DelimToken | null): void => {
    const bottomSeq = stackBottom ? stackBottom.seq : 0;
    const openersBottom = new Array<number>(18).fill(bottomSeq);
    let closer: DelimToken | null = stackBottom ? stackBottom.next : delimHead;

    while (closer !== null) {
      if (!closer.canClose || closer.count === 0) {
        closer = closer.next;
        continue;
      }

      const key = delimBottomKey(closer.ch, closer.origCount, closer.canOpen);
      const minSeq = openersBottom[key]!;
      let opener: DelimToken | null = closer.prev;
      let matched: DelimToken | null = null;

      while (opener !== null && opener.seq > minSeq) {
        if (opener.ch === closer.ch && opener.canOpen && opener.count > 0) {
          const isStrikethrough = opener.ch === '~';
          const mod3Conflict =
            !isStrikethrough &&
            (opener.canClose || closer.canOpen) &&
            (opener.origCount + closer.origCount) % 3 === 0 &&
            (opener.origCount % 3 !== 0 || closer.origCount % 3 !== 0);
          if (!mod3Conflict && (!isStrikethrough || (opener.count >= 2 && closer.count >= 2))) {
            matched = opener;
            break;
          }
        }
        opener = opener.prev;
      }

      if (!matched) {
        openersBottom[key] = closer.prev ? closer.prev.seq : bottomSeq;
        const nextCloser = closer.next;
        if (!closer.canOpen) {
          unlinkDelim(closer);
        }
        closer = nextCloser;
        continue;
      }

      const use = matched.ch === '~' ? 2 : matched.count >= 2 && closer.count >= 2 ? 2 : 1;
      const tag: InlineTag = matched.ch === '~' ? 'del' : use === 2 ? 'strong' : 'em';
      matched.openTags.push(tag);
      closer.closeTags.push(tag);
      matched.count -= use;
      closer.count -= use;

      // Remove all delimiters strictly between opener and closer (O(1) pointer splice).
      matched.next = closer;
      closer.prev = matched;

      if (matched.count === 0) {
        unlinkDelim(matched);
      }
      if (closer.count === 0) {
        const nextCloser = closer.next;
        unlinkDelim(closer);
        closer = nextCloser;
      }
      // If closer still has remaining delimiters, re-process it on the next loop step.
    }

    truncateDelimsAfter(stackBottom);
  };

  let i = 0;
  while (i < src.length) {
    const ch = src[i]!;

    // Hard line break via trailing backslash before newline.
    if (ch === '\\' && src[i + 1] === '\n') {
      tokens.push({ kind: 'node', node: { t: 'br' } });
      i += 2;
      continue;
    }

    // Backslash escape.
    if (ch === '\\' && i + 1 < src.length && ESCAPABLE.test(src[i + 1]!)) {
      appendTextToken(tokens, src[i + 1]!);
      i += 2;
      continue;
    }

    // Soft or hard line break on newline (2+ trailing spaces -> <br>).
    // Check `src[i - 1]` in O(1) so long paragraphs without trailing spaces never flatten text ropes.
    if (ch === '\n') {
      const spaces = i > 0 && src[i - 1] === ' ' ? trimTrailingSpaces(tokens) : 0;
      if (spaces >= 2) {
        tokens.push({ kind: 'node', node: { t: 'br' } });
      } else {
        appendTextToken(tokens, ' ');
      }
      i += 1;
      continue;
    }

    // Inline code span (exact backtick run length, linear-time index).
    if (ch === '`' && btIdx) {
      let run = 1;
      while (src[i + run] === '`') run += 1;
      const end = findMatchingBacktick(btIdx, run, i + run);
      if (end !== -1) {
        tokens.push({ kind: 'node', node: { t: 'code', v: src.slice(i + run, end).trim() } });
        i = end + run;
        continue;
      }
      appendTextToken(tokens, src.slice(i, i + run));
      i += run;
      continue;
    }

    // Wikilink [[target]] or [[target|label]] (linear-time index; allow soft line wraps inside paragraphs).
    if (ch === '[' && src[i + 1] === '[' && wlIdx) {
      const end = findWikilinkEnd(wlIdx, i, true);
      if (end !== -1) {
        const inner = src.slice(i + 2, end);
        if (inner.trim() !== '') {
          const bar = inner.indexOf('|');
          const norm = (s: string) => (s.includes('\n') ? s.replace(/\s*\n\s*/g, ' ') : s).trim();
          const target = norm(bar === -1 ? inner : inner.slice(0, bar));
          const label = bar === -1 ? undefined : norm(inner.slice(bar + 1));
          if (target) {
            tokens.push({
              kind: 'node',
              node: { t: 'wikilink', target, ...(label ? { label } : {}) },
            });
            i = end + 2;
            continue;
          }
        }
      }
      appendTextToken(tokens, '[');
      i += 1;
      continue;
    }

    // Image opener ![ (skip when followed by `[[` so `![[target]]` parses `!` + wikilink).
    if (ch === '!' && src[i + 1] === '[' && src[i + 2] !== '[') {
      bracketStack.push({
        tokenIdx: tokens.length,
        labelStart: i + 2,
        image: true,
        epoch: linkEpoch,
        prevDelim: delimTail,
      });
      tokens.push({ kind: 'bracket', v: '![' });
      i += 2;
      continue;
    }

    // Link opener [
    if (ch === '[') {
      bracketStack.push({
        tokenIdx: tokens.length,
        labelStart: i + 1,
        image: false,
        epoch: linkEpoch,
        prevDelim: delimTail,
      });
      activeLinks += 1;
      tokens.push({ kind: 'bracket', v: '[' });
      i += 1;
      continue;
    }

    // Link/image closer ]
    if (ch === ']') {
      const opener = bracketStack.pop();
      const openerActive = opener !== undefined && (opener.image || opener.epoch === linkEpoch);
      if (opener && !opener.image && openerActive && activeLinks > 0) {
        activeLinks -= 1;
      }
      if (opener && openerActive && src[i + 1] === '(' && parenClose) {
        const paren = parenClose.get(i + 1);
        if (
          paren !== undefined &&
          (!nlPositions || !hasIndexInRange(nlPositions, i + 2, paren))
        ) {
          const hrefStart = skipInlineSpaces(src, i + 2, paren);
          if (opener.image) {
            const href = extractFirstHrefToken(src, hrefStart, paren);
            const rawLabel = src.slice(opener.labelStart, i);
            tokens.length = opener.tokenIdx;
            truncateDelimsAfter(opener.prevDelim);
            const ref = CHART_REF.exec(href);
            if (ref) {
              tokens.push({
                kind: 'node',
                node: { t: 'chart', comparison: ref[1]!, chart: ref[2]!, alt: rawLabel },
              });
            } else if (rawLabel.trim() !== '') {
              // An image would load a URL on its own; show what it says instead.
              appendTextToken(tokens, rawLabel);
            } else if (href === '') {
              appendTextToken(tokens, '[image]');
            } else if (hasSafeSchemePrefix(src, hrefStart, paren) && safeHref(href)) {
              // Safe empty-alt remote image: expose a clickable link hint instead of dropping it
              // silently or auto-loading a remote <img>. Inside an enclosing link opener (badge
              // pattern `[![](img)](url)`), emit inert text so links never nest.
              if (activeLinks > 0) {
                appendTextToken(tokens, `[image: ${href}]`);
              } else {
                tokens.push({
                  kind: 'node',
                  node: { t: 'link', href, c: [{ t: 'text', v: `[image: ${href}]` }] },
                });
              }
            } else if (!/^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(href)) {
              // Relative non-URL path with empty alt: inert visible hint.
              appendTextToken(tokens, `[image: ${href}]`);
            } else {
              // Unsafe scheme (javascript:, data:, vbscript:, etc.) with empty alt: keep literal inert text.
              appendTextToken(tokens, src.slice(opener.labelStart - 2, paren + 1));
            }
            i = paren + 1;
            continue;
          }
          // Reject non-http(s)/mailto destinations in O(1) without slicing the whole span.
          if (hasSafeSchemePrefix(src, hrefStart, paren)) {
            const href = extractFirstHrefToken(src, hrefStart, paren);
            if (safeHref(href)) {
              processEmphasis(opener.prevDelim);
              const labelNodes = materializeTokens(tokens, opener.tokenIdx + 1);
              tokens.length = opener.tokenIdx;
              truncateDelimsAfter(opener.prevDelim);
              // O(1) invalidation of all outer link openers (forbids nested links).
              linkEpoch += 1;
              activeLinks = 0;
              tokens.push({ kind: 'node', node: { t: 'link', href, c: labelNodes } });
              i = paren + 1;
              continue;
            }
          }
        }
      }
      appendTextToken(tokens, ']');
      i += 1;
      continue;
    }

    // Delimiter runs for *, _, and ~~.
    if (ch === '*' || ch === '_' || ch === '~') {
      let run = 1;
      while (src[i + run] === ch) run += 1;
      if (ch === '~' && run !== 2) {
        appendTextToken(tokens, src.slice(i, i + run));
        i += run;
        continue;
      }
      const before = i === 0 ? ' ' : src[i - 1]!;
      const after = i + run >= src.length ? ' ' : src[i + run]!;
      const beforeWs = /\s/.test(before);
      const afterWs = /\s/.test(after);
      const beforePunct = isPunctChar(before);
      const afterPunct = isPunctChar(after);
      const leftFlanking = !afterWs && (!afterPunct || beforeWs || beforePunct);
      const rightFlanking = !beforeWs && (!beforePunct || afterWs || afterPunct);
      const canOpen =
        ch === '_' ? leftFlanking && (!rightFlanking || beforePunct) : leftFlanking;
      const canClose =
        ch === '_' ? rightFlanking && (!leftFlanking || afterPunct) : rightFlanking;
      if (!canOpen && !canClose) {
        appendTextToken(tokens, src.slice(i, i + run));
      } else {
        delimSeq += 1;
        pushDelim({
          kind: 'delim',
          ch,
          count: run,
          origCount: run,
          canOpen,
          canClose,
          seq: delimSeq,
          openTags: [],
          closeTags: [],
          prev: null,
          next: null,
        });
      }
      i += run;
      continue;
    }

    // Fast path: batch consecutive plain text characters.
    let end = i + 1;
    while (end < src.length) {
      const c = src[end]!;
      if (
        c === '\\' ||
        c === '\n' ||
        c === '`' ||
        c === '[' ||
        c === ']' ||
        c === '!' ||
        c === '*' ||
        c === '_' ||
        c === '~'
      ) {
        break;
      }
      end += 1;
    }
    appendTextToken(tokens, src.slice(i, end));
    i = end;
  }

  processEmphasis(null);
  return materializeTokens(tokens, 0);
}
