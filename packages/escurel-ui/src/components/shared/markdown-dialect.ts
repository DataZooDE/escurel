import {
  autocompletion,
  type Completion,
  type CompletionContext,
  type CompletionResult,
} from '@codemirror/autocomplete';
import { json } from '@codemirror/lang-json';
import { markdown, markdownLanguage } from '@codemirror/lang-markdown';
import { sql } from '@codemirror/lang-sql';
import { yaml, yamlFrontmatter } from '@codemirror/lang-yaml';
import {
  HighlightStyle,
  LanguageDescription,
  syntaxHighlighting,
} from '@codemirror/language';
import { linter, type Diagnostic } from '@codemirror/lint';
import { RangeSetBuilder, type Extension } from '@codemirror/state';
import {
  Decoration,
  EditorView,
  hoverTooltip,
  ViewPlugin,
  type DecorationSet,
  type ViewUpdate,
} from '@codemirror/view';
import { tags as t } from '@lezer/highlight';
import { isVizLang } from '../../shared/markdown';
import type { Skill, SkillField } from '../../shared/types';

export interface EditorPageSummary {
  pageId: string;
  skill: string;
  id: string;
  title?: string;
}

export interface FrontmatterField {
  key: string;
  value: string;
  lineFrom: number;
  lineTo: number;
  keyFrom: number;
  keyTo: number;
  valueFrom: number;
  valueTo: number;
}

export interface FrontmatterRange {
  from: number;
  to: number;
  contentFrom: number;
  contentTo: number;
  closed: boolean;
  keys: FrontmatterField[];
}

export interface CodeFenceRange {
  from: number;
  to: number;
  infoFrom: number;
  infoTo: number;
  bodyFrom: number;
  bodyTo: number;
  lang: string;
  isViz: boolean;
  closed: boolean;
}

export interface WikilinkMatch {
  from: number;
  to: number;
  innerFrom: number;
  innerTo: number;
  raw: string;
  target: string;
  skill?: string;
  id?: string;
  label?: string;
  valid: boolean;
}

export interface ChartRefMatch {
  from: number;
  to: number;
  alt: string;
  comparison: string;
  chart: string;
  ref: string;
}

export interface VizDirectiveMatch {
  from: number;
  to: number;
  keyFrom: number;
  keyTo: number;
  valFrom: number;
  valTo: number;
  key: string;
  value: string;
  known: boolean;
  validValue: boolean;
}

export interface DialectContext {
  skillSchema?: Skill;
  skills?: readonly Skill[];
  pages?: readonly EditorPageSummary[];
}

export interface DialectDiagnostic {
  from: number;
  to: number;
  severity: 'error' | 'warning' | 'info';
  message: string;
  source: 'escurel-dialect';
}

export interface DialectCompletionItem {
  label: string;
  type?: 'keyword' | 'property' | 'class' | 'variable' | 'text' | 'enum' | 'type';
  detail?: string;
  info?: string;
  apply?: string;
  boost?: number;
}

export interface DialectCompletionResult {
  from: number;
  options: DialectCompletionItem[];
  validFor?: RegExp;
}

const KNOWN_VIZ_DIRECTIVES = new Set([
  'label',
  'fig-cap',
  'tbl-cap',
  'caption',
  'fig-alt',
  'alt',
  'width',
  'height',
  'theme',
  'include',
]);

const STANDARD_FRONTMATTER_KEYS: ReadonlyArray<{
  key: string;
  detail: string;
  info: string;
  apply: string;
}> = [
  { key: 'kind', detail: 'escurel · string', info: 'Page kind (`skill` or `instance`).', apply: 'kind: instance' },
  { key: 'skill', detail: 'escurel · string', info: 'Owning skill identifier.', apply: 'skill: ' },
  { key: 'id', detail: 'escurel · string', info: 'Stable instance slug.', apply: 'id: ' },
  { key: 'title', detail: 'escurel · string', info: 'Human-readable display title.', apply: 'title: ' },
  { key: 'review', detail: 'escurel · enum', info: 'Review gate (`auto`, `review`, `confirm`).', apply: 'review: review' },
  { key: 'backend_ref', detail: 'escurel · string', info: 'Optional external backend record reference.', apply: 'backend_ref: ' },
];

const FENCE_LANG_OPTIONS: ReadonlyArray<{ label: string; detail: string }> = [
  { label: '{sql}', detail: 'Anofox visualization (DuckDB SQL)' },
  { label: 'anofox-viz', detail: 'Anofox visualization chunk' },
  { label: 'sql', detail: 'Plain SQL code block' },
  { label: 'yaml', detail: 'YAML data block' },
  { label: 'json', detail: 'JSON data block' },
  { label: 'abap', detail: 'ABAP code block' },
];

const DUCKDB_VIZ_KEYWORDS: readonly string[] = [
  'SELECT',
  'FROM',
  'WHERE',
  'GROUP BY',
  'ORDER BY',
  'HAVING',
  'LIMIT',
  'WITH',
  'AS',
  'JOIN',
  'LEFT JOIN',
  'INNER JOIN',
  'UNION ALL',
  'CASE WHEN',
  'THEN',
  'ELSE',
  'END',
  'CREATE TEMP TABLE',
  'DISTINCT',
  'COALESCE',
  'COUNT',
  'SUM',
  'AVG',
  'MIN',
  'MAX',
  'DATE_TRUNC',
  'STRFTIME',
  'CAST',
  'XAXIS',
  'YAXIS',
  'SERIES',
  'LABEL',
  'BARCHART',
  'LINECHART',
  'PIECHART',
  'SCATTER',
  'AREA',
  'KPI',
  'TABLE',
  'DASHBOARD',
];

const CHART_REF_INLINE = /!\[([^\]]*)\]\((evolve-chart:([A-Za-z0-9_.-]{1,128})\/([a-z0-9_]{1,64}))\)/g;
const WIKILINK_TARGET_RE = /^([a-zA-Z0-9][a-zA-Z0-9._-]*)::([a-zA-Z0-9][a-zA-Z0-9._-]*)(?:#[a-zA-Z0-9._-]+)?(?:@[a-zA-Z0-9._-]+)?$/;
const FENCE_OPEN_RE = /^ {0,3}(`{3,}|~{3,})[ \t]*([^\n\r]*?)[ \t]*$/;
const TOP_LEVEL_YAML_KEY_RE = /^([A-Za-z_][A-Za-z0-9_-]*):(.*)$/;

interface TextRange {
  from: number;
  to: number;
}

interface LineSpan {
  from: number;
  to: number;
  text: string;
}

function splitLines(doc: string): LineSpan[] {
  const lines: LineSpan[] = [];
  let pos = 0;
  while (pos <= doc.length) {
    const lf = doc.indexOf('\n', pos);
    if (lf === -1) {
      const raw = doc.slice(pos);
      const text = raw.endsWith('\r') ? raw.slice(0, -1) : raw;
      lines.push({ from: pos, to: pos + text.length, text });
      break;
    }
    const rawEnd = lf > pos && doc[lf - 1] === '\r' ? lf - 1 : lf;
    lines.push({ from: pos, to: rawEnd, text: doc.slice(pos, rawEnd) });
    pos = lf + 1;
  }
  return lines;
}

function isInRanges(pos: number, ranges: readonly TextRange[]): boolean {
  for (const r of ranges) {
    if (pos >= r.from && pos < r.to) return true;
  }
  return false;
}

function unquote(raw: string): string {
  const t = raw.trim();
  if (
    t.length >= 2 &&
    ((t.startsWith('"') && t.endsWith('"')) || (t.startsWith("'") && t.endsWith("'")))
  ) {
    return t.slice(1, -1);
  }
  return t;
}

/** Parse leading YAML frontmatter (`--- ... ---`) at position 0 with exact character offsets. */
export function parseFrontmatterRange(doc: string): FrontmatterRange | null {
  const lines = splitLines(doc);
  const first = lines[0];
  if (!first || !/^---[ \t]*$/.test(first.text)) return null;

  let closeIdx = -1;
  for (let i = 1; i < lines.length; i += 1) {
    if (/^(?:---|\.\.\.)[ \t]*$/.test(lines[i]!.text)) {
      closeIdx = i;
      break;
    }
  }

  const closed = closeIdx !== -1;
  const lastContentIdx = closed ? closeIdx - 1 : lines.length - 1;
  const contentFrom = Math.min(doc.length, first.to + (doc[first.to] === '\r' ? 2 : doc[first.to] === '\n' ? 1 : 0));
  const contentTo =
    lastContentIdx >= 1 ? lines[lastContentIdx]!.to : contentFrom;
  const to = closed ? lines[closeIdx]!.to : doc.length;

  const keys: FrontmatterField[] = [];
  for (let i = 1; i <= lastContentIdx; i += 1) {
    const line = lines[i]!;
    const trimmed = line.text.trim();
    if (!trimmed || trimmed.startsWith('#')) continue;
    if (/^\s/.test(line.text) || trimmed.startsWith('-')) continue;
    const m = TOP_LEVEL_YAML_KEY_RE.exec(line.text);
    if (!m) continue;
    const key = m[1]!;
    const rawRest = m[2] ?? '';
    const leadingWs = rawRest.length - rawRest.trimStart().length;
    const value = rawRest.trim();
    const keyFrom = line.from;
    const keyTo = line.from + key.length;
    const valueFrom = keyTo + 1 + leadingWs;
    const valueTo = valueFrom + value.length;
    keys.push({
      key,
      value,
      lineFrom: line.from,
      lineTo: line.to,
      keyFrom,
      keyTo,
      valueFrom,
      valueTo,
    });
  }

  return { from: 0, to, contentFrom, contentTo, closed, keys };
}

/** Parse fenced code blocks outside frontmatter, tagging `anofox-visualization` blocks via `isVizLang`. */
export function parseCodeFences(doc: string, frontmatter?: FrontmatterRange | null): CodeFenceRange[] {
  const fm = frontmatter === undefined ? parseFrontmatterRange(doc) : frontmatter;
  const lines = splitLines(doc);
  const fences: CodeFenceRange[] = [];

  let i = 0;
  if (fm && fm.closed) {
    while (i < lines.length && lines[i]!.from <= fm.to) i += 1;
  }

  while (i < lines.length) {
    const line = lines[i]!;
    const open = FENCE_OPEN_RE.exec(line.text);
    if (!open) {
      i += 1;
      continue;
    }
    const marker = open[1]!;
    const markerChar = marker[0]!;
    const lang = (open[2] ?? '').trim();
    const infoFrom = line.from + line.text.indexOf(marker) + marker.length;
    const infoTo = line.to;
    const bodyStartLine = i + 1;
    const bodyFrom =
      bodyStartLine < lines.length ? lines[bodyStartLine]!.from : doc.length;

    let closeIdx = -1;
    let j = bodyStartLine;
    while (j < lines.length) {
      const candidate = lines[j]!.text.trim();
      if (
        candidate.length >= marker.length &&
        candidate.startsWith(markerChar.repeat(marker.length)) &&
        new RegExp(`^${markerChar}{${marker.length},}[ \\t]*$`).test(candidate)
      ) {
        closeIdx = j;
        break;
      }
      j += 1;
    }

    const closed = closeIdx !== -1;
    const bodyEndLine = closed ? closeIdx - 1 : lines.length - 1;
    const bodyTo = bodyEndLine >= bodyStartLine ? lines[bodyEndLine]!.to : bodyFrom;
    const to = closed ? lines[closeIdx]!.to : doc.length;

    fences.push({
      from: line.from,
      to,
      infoFrom,
      infoTo,
      bodyFrom,
      bodyTo,
      lang,
      isViz: isVizLang(lang),
      closed,
    });

    i = closed ? closeIdx + 1 : lines.length;
  }

  return fences;
}

/** Extract all `[[target]]` / `[[target|label]]` wikilinks outside skipped ranges (e.g. code fences). */
export function findWikilinks(
  doc: string,
  opts?: { skipRanges?: readonly TextRange[] },
): WikilinkMatch[] {
  const skip = opts?.skipRanges ?? [];
  const matches: WikilinkMatch[] = [];
  if (!doc.includes('[[')) return matches;

  // Pre-index `]]`, `[`, and `\n` positions so hostile runs of unclosed `[[` stay O(n).
  const sortedSkip =
    skip.length > 1 ? [...skip].sort((a, b) => a.from - b.from || a.to - b.to) : skip;
  let skipCur = 0;
  const inSortedSkip = (p: number): boolean => {
    while (skipCur < sortedSkip.length && sortedSkip[skipCur]!.to <= p) skipCur += 1;
    const r = sortedSkip[skipCur];
    return r !== undefined && p >= r.from && p < r.to;
  };
  const closes: number[] = [];
  const opens: number[] = [];
  const newlines: number[] = [];
  for (let i = 0; i < doc.length; i += 1) {
    const ch = doc[i]!;
    if (ch === '[') opens.push(i);
    else if (ch === '\n') newlines.push(i);
    else if (ch === ']' && doc[i + 1] === ']') closes.push(i);
  }
  let closeCur = 0;
  let openCur = 0;
  let nlCur = 0;
  let pos = 0;

  while (pos < doc.length - 1) {
    const start = doc.indexOf('[[', pos);
    if (start === -1) break;
    if (inSortedSkip(start)) {
      pos = start + 2;
      continue;
    }
    const minPos = start + 2;
    while (closeCur < closes.length && closes[closeCur]! < minPos) closeCur += 1;
    if (closeCur >= closes.length) break;
    const end = closes[closeCur]!;
    while (openCur < opens.length && opens[openCur]! < minPos) openCur += 1;
    if (openCur < opens.length && opens[openCur]! < end) {
      pos = start + 2;
      continue;
    }
    while (nlCur < newlines.length && newlines[nlCur]! < minPos) nlCur += 1;
    if (nlCur < newlines.length && newlines[nlCur]! < end) {
      pos = start + 2;
      continue;
    }
    const inner = doc.slice(start + 2, end);
    const bar = inner.indexOf('|');
    const target = (bar === -1 ? inner : inner.slice(0, bar)).trim();
    const label = bar === -1 ? undefined : inner.slice(bar + 1).trim();
    const m = WIKILINK_TARGET_RE.exec(target);
    const valid = Boolean(m) && (bar === -1 || Boolean(label));

    matches.push({
      from: start,
      to: end + 2,
      innerFrom: start + 2,
      innerTo: end,
      raw: doc.slice(start, end + 2),
      target,
      ...(m ? { skill: m[1]!, id: m[2]! } : {}),
      ...(label ? { label } : {}),
      valid,
    });
    pos = end + 2;
  }

  return matches;
}

/** Match Evolve chart references (`![alt](evolve-chart:<comparison>/<chart>)`) outside skipped ranges. */
export function findChartRefs(
  doc: string,
  skipRanges: readonly TextRange[] = [],
): ChartRefMatch[] {
  const out: ChartRefMatch[] = [];
  CHART_REF_INLINE.lastIndex = 0;
  let m: RegExpExecArray | null;
  while ((m = CHART_REF_INLINE.exec(doc)) !== null) {
    if (isInRanges(m.index, skipRanges)) continue;
    out.push({
      from: m.index,
      to: m.index + m[0].length,
      alt: m[1] ?? '',
      ref: m[2] ?? '',
      comparison: m[3] ?? '',
      chart: m[4] ?? '',
    });
  }
  return out;
}

/** Parse leading `#| key: value` directives inside `anofox-visualization` code fences. */
export function findVizDirectives(
  doc: string,
  fences?: readonly CodeFenceRange[],
): VizDirectiveMatch[] {
  const allFences = fences ?? parseCodeFences(doc);
  const out: VizDirectiveMatch[] = [];

  for (const fence of allFences) {
    if (!fence.isViz || fence.bodyTo <= fence.bodyFrom) continue;
    const body = doc.slice(fence.bodyFrom, fence.bodyTo);
    const lines = splitLines(body);
    let seenAny = false;
    for (const line of lines) {
      const lead = line.text.length - line.text.trimStart().length;
      const trimmed = line.text.trimStart();
      if (trimmed.startsWith('#|')) {
        seenAny = true;
        const afterPipe = trimmed.slice(2);
        const colon = afterPipe.indexOf(':');
        const absFrom = fence.bodyFrom + line.from + lead;
        const absTo = fence.bodyFrom + line.to;
        if (colon === -1) {
          out.push({
            from: absFrom,
            to: absTo,
            keyFrom: absFrom + 2,
            keyTo: absTo,
            valFrom: absTo,
            valTo: absTo,
            key: afterPipe.trim().toLowerCase(),
            value: '',
            known: false,
            validValue: false,
          });
          continue;
        }
        const rawKey = afterPipe.slice(0, colon);
        const keyLead = rawKey.length - rawKey.trimStart().length;
        const key = rawKey.trim().toLowerCase();
        const rawVal = afterPipe.slice(colon + 1);
        const valLead = rawVal.length - rawVal.trimStart().length;
        const value = rawVal.trim();
        const keyFrom = absFrom + 2 + keyLead;
        const keyTo = keyFrom + key.length;
        const valFrom = absFrom + 2 + colon + 1 + valLead;
        const valTo = valFrom + value.length;
        const known = KNOWN_VIZ_DIRECTIVES.has(key);
        let validValue = true;
        if (key === 'include') {
          const norm = unquote(value).toLowerCase();
          validValue = norm === 'true' || norm === 'false';
        }
        out.push({
          from: absFrom,
          to: absTo,
          keyFrom,
          keyTo,
          valFrom,
          valTo,
          key,
          value,
          known,
          validValue,
        });
        continue;
      }
      if (trimmed === '' && !seenAny) continue;
      break;
    }
  }

  return out;
}

/** Run non-blocking Escurel Markdown dialect diagnostics on raw source text. */
export function lintMarkdownDialect(
  doc: string,
  ctx: DialectContext = {},
): DialectDiagnostic[] {
  const diags: DialectDiagnostic[] = [];
  const fm = parseFrontmatterRange(doc);
  const fences = parseCodeFences(doc, fm);

  // 1. Frontmatter delimiters, syntax & required fields
  if (fm) {
    if (!fm.closed) {
      diags.push({
        from: 0,
        to: Math.min(3, doc.length),
        severity: 'error',
        message: 'Unclosed YAML frontmatter: add a closing `---` line.',
        source: 'escurel-dialect',
      });
    }

    // Detect malformed non-empty top-level lines inside frontmatter
    const fmLines = splitLines(doc.slice(fm.contentFrom, fm.contentTo));
    for (const line of fmLines) {
      const trimmed = line.text.trim();
      if (!trimmed || trimmed.startsWith('#')) continue;
      if (/^\s/.test(line.text) || trimmed.startsWith('-')) continue;
      if (!TOP_LEVEL_YAML_KEY_RE.test(line.text)) {
        const absFrom = fm.contentFrom + line.from;
        diags.push({
          from: absFrom,
          to: fm.contentFrom + line.to,
          severity: 'warning',
          message: `Malformed YAML frontmatter line: expected \`key: value\`.`,
          source: 'escurel-dialect',
        });
      }
    }

    if (ctx.skillSchema?.required_frontmatter?.length) {
      const present = new Set(fm.keys.map((k) => k.key));
      for (const reqKey of ctx.skillSchema.required_frontmatter) {
        if (!present.has(reqKey)) {
          diags.push({
            from: 0,
            to: Math.min(3, doc.length),
            severity: 'warning',
            message: `Missing required frontmatter field \`${reqKey}\` for skill \`${ctx.skillSchema.id}\`.`,
            source: 'escurel-dialect',
          });
        }
      }
    }
  } else if (ctx.skillSchema?.required_frontmatter?.length && doc.trim().length > 0) {
    diags.push({
      from: 0,
      to: Math.min(doc.length, 1),
      severity: 'warning',
      message: `Missing YAML frontmatter with required fields (${ctx.skillSchema.required_frontmatter.join(', ')}) for skill \`${ctx.skillSchema.id}\`.`,
      source: 'escurel-dialect',
    });
  }

  // 2. Wikilinks syntax & resolution
  const links = findWikilinks(doc, { skipRanges: fences });
  const pageKeys = new Set(
    (ctx.pages ?? []).map((p) => `${p.skill}::${p.id}`.toLowerCase()),
  );
  const pageIds = new Set(
    (ctx.pages ?? []).map((p) => p.pageId.toLowerCase()),
  );

  for (const link of links) {
    if (!link.valid) {
      diags.push({
        from: link.from,
        to: link.to,
        severity: 'warning',
        message: `Malformed wikilink syntax \`${link.raw}\`: expected \`[[skill::id]]\` or \`[[skill::id|label]]\`.`,
        source: 'escurel-dialect',
      });
      continue;
    }
    if (pageKeys.size > 0 && link.skill && link.id) {
      const key = `${link.skill}::${link.id}`.toLowerCase();
      if (!pageKeys.has(key) && !pageIds.has(key)) {
        diags.push({
          from: link.from,
          to: link.to,
          severity: 'warning',
          message: `Unresolved wikilink target \`${link.skill}::${link.id}\`.`,
          source: 'escurel-dialect',
        });
      }
    }
  }

  // Detect unclosed `[[` outside code fences
  const allLines = splitLines(doc);
  for (const line of allLines) {
    if (isInRanges(line.from, fences)) continue;
    let searchFrom = 0;
    while (searchFrom < line.text.length - 1) {
      const open = line.text.indexOf('[[', searchFrom);
      if (open === -1) break;
      const absOpen = line.from + open;
      if (isInRanges(absOpen, fences)) {
        searchFrom = open + 2;
        continue;
      }
      const close = line.text.indexOf(']]', open + 2);
      if (close === -1) {
        diags.push({
          from: absOpen,
          to: line.to,
          severity: 'warning',
          message: 'Unclosed wikilink: expected closing `]]`.',
          source: 'escurel-dialect',
        });
        break;
      }
      searchFrom = close + 2;
    }
  }

  // 3. Viz fence `#|` directives
  const directives = findVizDirectives(doc, fences);
  for (const d of directives) {
    if (!d.known) {
      diags.push({
        from: d.keyFrom,
        to: Math.max(d.keyFrom + 1, d.keyTo),
        severity: 'warning',
        message: `Unknown visualization directive \`#| ${d.key}:\`. Known directives: label, fig-cap, tbl-cap, caption, fig-alt, alt, width, height, theme, include.`,
        source: 'escurel-dialect',
      });
    } else if (d.key === 'include' && !d.validValue) {
      diags.push({
        from: d.valFrom,
        to: Math.max(d.valFrom + 1, d.valTo),
        severity: 'warning',
        message: `Invalid \`#| include:\` value \`${d.value}\`: expected \`true\` or \`false\`.`,
        source: 'escurel-dialect',
      });
    }
  }

  return diags;
}

function fieldDetail(field: SkillField | undefined, required: boolean): string {
  const badge = required ? 'required' : 'optional';
  if (!field) return badge;
  if (field.kind === 'enum' && field.values?.length) {
    return `${badge} · enum(${field.values.join('|')})`;
  }
  if (field.kind === 'link' && field.target_skill) {
    return `${badge} · link([[${field.target_skill}::...]])`;
  }
  return `${badge} · ${field.kind}`;
}

function fieldSnippet(name: string, field: SkillField | undefined): string {
  if (!field) return `${name}: `;
  if (field.kind === 'bool') return `${name}: false`;
  if (field.kind === 'enum' && field.values?.[0]) return `${name}: ${field.values[0]}`;
  if (field.kind === 'link' && field.target_skill) return `${name}: "[[${field.target_skill}::]]"`;
  return `${name}: `;
}

function lineAt(doc: string, pos: number): { from: number; to: number; text: string; beforeCursor: string } {
  const lfBefore = doc.lastIndexOf('\n', Math.max(0, pos - 1));
  const from = lfBefore === -1 ? 0 : lfBefore + 1;
  const lfAfter = doc.indexOf('\n', pos);
  const to = lfAfter === -1 ? doc.length : lfAfter;
  return {
    from,
    to,
    text: doc.slice(from, to),
    beforeCursor: doc.slice(from, pos),
  };
}

/** Pure completion engine shared by CM6 autocomplete and Node unit tests. */
export function getDialectCompletions(
  doc: string,
  pos: number,
  ctx: DialectContext = {},
): DialectCompletionResult | null {
  const fm = parseFrontmatterRange(doc);
  const fences = parseCodeFences(doc, fm);
  const line = lineAt(doc, pos);

  // 1. Inside a fenced code block (strictly past the opening fence info line)
  const activeFence = fences.find((f) => pos > f.infoTo && pos >= f.bodyFrom && pos <= f.bodyTo);
  if (activeFence) {
    if (activeFence.isViz) {
      const pipeMatch = /^([ \t]*)(#\|[^\n]*)$/.exec(line.beforeCursor);
      if (pipeMatch) {
        const from = line.from + pipeMatch[1]!.length;
        return {
          from,
          validFor: /^#\|[A-Za-z0-9_ :"-]*$/,
          options: [
            { label: '#| label: ', type: 'keyword', detail: 'viz chunk label', apply: '#| label: ' },
            { label: '#| fig-cap: ', type: 'keyword', detail: 'figure caption', apply: '#| fig-cap: ""' },
            { label: '#| tbl-cap: ', type: 'keyword', detail: 'table caption', apply: '#| tbl-cap: ""' },
            { label: '#| caption: ', type: 'keyword', detail: 'caption alias', apply: '#| caption: ""' },
            { label: '#| fig-alt: ', type: 'keyword', detail: 'accessible alt text', apply: '#| fig-alt: ""' },
            { label: '#| alt: ', type: 'keyword', detail: 'accessible alt text alias', apply: '#| alt: ""' },
            { label: '#| width: ', type: 'keyword', detail: 'chart width in px', apply: '#| width: ' },
            { label: '#| height: ', type: 'keyword', detail: 'chart height in px', apply: '#| height: ' },
            { label: '#| theme: ', type: 'keyword', detail: 'theme override (light|dark)', apply: '#| theme: ' },
            { label: '#| include: false', type: 'keyword', detail: 'hide setup chunk', apply: '#| include: false' },
            { label: '#| include: true', type: 'keyword', detail: 'show chunk output', apply: '#| include: true' },
          ],
        };
      }
      const wordMatch = /([A-Za-z_][A-Za-z0-9_]*)$/.exec(line.beforeCursor);
      if (wordMatch) {
        const prefix = wordMatch[1]!.toUpperCase();
        const filtered = DUCKDB_VIZ_KEYWORDS.filter((kw) => kw.startsWith(prefix));
        if (filtered.length > 0) {
          return {
            from: pos - wordMatch[1]!.length,
            validFor: /^[A-Za-z_][A-Za-z0-9_]*$/,
            options: filtered.map((kw) => ({
              label: kw,
              type: 'keyword',
              detail: 'DuckDB / viz',
            })),
          };
        }
      }
    }
    return null;
  }

  // 2. Wikilink completion on `[[` (works in both YAML frontmatter values and Markdown body!)
  const wikiMatch = /\[\[([A-Za-z0-9._:-]*)$/.exec(line.beforeCursor);
  if (wikiMatch) {
    const query = wikiMatch[1] ?? '';
    const from = pos - query.length;
    const sep = query.indexOf('::');
    const options: DialectCompletionItem[] = [];

    if (sep !== -1) {
      const skillPrefix = query.slice(0, sep).toLowerCase();
      const idPrefix = query.slice(sep + 2).toLowerCase();
      for (const page of ctx.pages ?? []) {
        if (page.skill.toLowerCase() !== skillPrefix) continue;
        if (idPrefix && !page.id.toLowerCase().startsWith(idPrefix)) continue;
        options.push({
          label: `${page.skill}::${page.id}`,
          type: 'class',
          detail: page.title || page.pageId,
          apply: `${page.skill}::${page.id}`,
          boost: 2,
        });
      }
    } else {
      const qLower = query.toLowerCase();
      const skillSeen = new Set<string>();
      for (const sk of ctx.skills ?? []) {
        if (qLower && !sk.id.toLowerCase().startsWith(qLower)) continue;
        skillSeen.add(sk.id.toLowerCase());
        options.push({
          label: `${sk.id}::`,
          type: 'type',
          detail: sk.title || sk.description || 'skill',
          apply: `${sk.id}::`,
          boost: 3,
        });
      }
      for (const page of ctx.pages ?? []) {
        const full = `${page.skill}::${page.id}`;
        if (!skillSeen.has(page.skill.toLowerCase()) && (!qLower || page.skill.toLowerCase().startsWith(qLower))) {
          skillSeen.add(page.skill.toLowerCase());
          options.push({
            label: `${page.skill}::`,
            type: 'type',
            detail: 'skill',
            apply: `${page.skill}::`,
            boost: 2,
          });
        }
        if (!qLower || full.toLowerCase().includes(qLower) || (page.title ?? '').toLowerCase().includes(qLower)) {
          options.push({
            label: full,
            type: 'class',
            detail: page.title || page.pageId,
            apply: full,
            boost: 1,
          });
        }
      }
    }

    if (options.length > 0) {
      return {
        from,
        validFor: /^[A-Za-z0-9._:-]*$/,
        options,
      };
    }
  }

  // 3. Inside YAML frontmatter: key completions
  if (fm && pos >= fm.contentFrom && pos <= fm.contentTo) {
    if (!line.beforeCursor.includes(':') && !/^\s/.test(line.beforeCursor) && !line.beforeCursor.startsWith('-')) {
      const prefix = line.beforeCursor.trimStart().toLowerCase();
      const from = line.from + (line.beforeCursor.length - line.beforeCursor.trimStart().length);
      const options: DialectCompletionItem[] = [];
      const seen = new Set<string>();
      const fieldMap = new Map<string, SkillField>();
      for (const f of ctx.skillSchema?.fields ?? []) fieldMap.set(f.name, f);

      for (const key of ctx.skillSchema?.required_frontmatter ?? []) {
        if (seen.has(key)) continue;
        seen.add(key);
        if (prefix && !key.toLowerCase().startsWith(prefix)) continue;
        const field = fieldMap.get(key);
        options.push({
          label: key,
          type: 'property',
          detail: fieldDetail(field, true),
          ...(field?.description ? { info: field.description } : {}),
          apply: fieldSnippet(key, field),
          boost: 4,
        });
      }

      for (const key of ctx.skillSchema?.optional_frontmatter ?? []) {
        if (seen.has(key)) continue;
        seen.add(key);
        if (prefix && !key.toLowerCase().startsWith(prefix)) continue;
        const field = fieldMap.get(key);
        options.push({
          label: key,
          type: 'property',
          detail: fieldDetail(field, false),
          ...(field?.description ? { info: field.description } : {}),
          apply: fieldSnippet(key, field),
          boost: 2,
        });
      }

      for (const std of STANDARD_FRONTMATTER_KEYS) {
        if (seen.has(std.key)) continue;
        seen.add(std.key);
        if (prefix && !std.key.toLowerCase().startsWith(prefix)) continue;
        options.push({
          label: std.key,
          type: 'property',
          detail: std.detail,
          info: std.info,
          apply: std.apply,
          boost: 1,
        });
      }

      if (options.length > 0) {
        return {
          from,
          validFor: /^[A-Za-z0-9_-]*$/,
          options,
        };
      }
    }
    return null;
  }

  // 4. Opening fence language suggestion on ```
  const fenceMatch = /^ {0,3}`{3,}([A-Za-z0-9_{}-]*)$/.exec(line.beforeCursor);
  if (fenceMatch) {
    const query = fenceMatch[1] ?? '';
    const qLower = query.toLowerCase();
    const matches = FENCE_LANG_OPTIONS.filter((opt) => !qLower || opt.label.toLowerCase().startsWith(qLower));
    if (matches.length > 0) {
      return {
        from: pos - query.length,
        validFor: /^[A-Za-z0-9_{}-]*$/,
        options: matches.map((opt) => ({
          label: opt.label,
          type: 'keyword',
          detail: opt.detail,
          apply: opt.label,
        })),
      };
    }
  }

  return null;
}

// ── CodeMirror 6 Extensions ────────────────────────────────────────────────

const sqlLang = sql();
const yamlLang = yaml();
const jsonLang = json();

function resolveFenceLanguage(info: string): LanguageDescription | null {
  const norm = info.trim().toLowerCase();
  if (!norm) return null;
  if (isVizLang(norm) || norm === 'sql' || norm === 'duckdb') {
    return LanguageDescription.of({ name: norm, support: sqlLang });
  }
  if (norm === 'yaml' || norm === 'yml') {
    return LanguageDescription.of({ name: norm, support: yamlLang });
  }
  if (norm === 'json' || norm === 'jsonc') {
    return LanguageDescription.of({ name: norm, support: jsonLang });
  }
  return null;
}

const escurelHighlightStyle = HighlightStyle.define([
  { tag: t.heading1, fontWeight: '700', fontSize: '1.25em', color: 'var(--vscode-foreground, #0F172A)' },
  { tag: t.heading2, fontWeight: '650', fontSize: '1.12em', color: 'var(--vscode-foreground, #0F172A)' },
  { tag: [t.heading3, t.heading4, t.heading5, t.heading6], fontWeight: '600', color: 'var(--vscode-foreground, #0F172A)' },
  { tag: t.strong, fontWeight: '650' },
  { tag: t.emphasis, fontStyle: 'italic' },
  { tag: t.monospace, fontFamily: 'var(--vscode-editor-font-family, ui-monospace, SFMono-Regular, monospace)', color: 'var(--escurel-instance, #0B4F4A)' },
  { tag: t.link, color: 'var(--vscode-textLink-foreground, #0B4F4A)', textDecoration: 'underline' },
  { tag: t.url, color: 'var(--vscode-textLink-foreground, #0B4F4A)' },
  { tag: t.quote, color: 'var(--escurel-muted, #475569)', fontStyle: 'italic' },
  { tag: [t.meta, t.processingInstruction], color: 'var(--escurel-muted, #64748B)' },
  { tag: t.propertyName, color: 'var(--vscode-charts-purple, #6D28D9)', fontWeight: '550' },
  { tag: [t.keyword, t.operatorKeyword], color: 'var(--vscode-charts-purple, #6D28D9)', fontWeight: '600' },
  { tag: [t.string, t.special(t.string)], color: 'var(--vscode-charts-green, #047857)' },
  { tag: [t.number, t.integer, t.float, t.bool], color: 'var(--vscode-charts-orange, #B45309)' },
  { tag: t.comment, color: 'var(--escurel-muted, #64748B)', fontStyle: 'italic' },
]);

const fmLineDeco = Decoration.line({ class: 'cm-escurel-fm-line' });
const fmDelimDeco = Decoration.mark({ class: 'cm-escurel-fm-delim' });
const wikilinkDeco = Decoration.mark({ class: 'cm-escurel-wikilink' });
const wikilinkInvalidDeco = Decoration.mark({ class: 'cm-escurel-wikilink cm-escurel-wikilink-invalid' });
const chartRefDeco = Decoration.mark({ class: 'cm-escurel-chart-ref' });
const vizDirLineDeco = Decoration.line({ class: 'cm-escurel-viz-directive-line' });
const vizDirKeyDeco = Decoration.mark({ class: 'cm-escurel-viz-directive-key' });
const vizDirBadDeco = Decoration.mark({ class: 'cm-escurel-viz-directive-bad' });

function buildDialectDecorations(view: EditorView): DecorationSet {
  const doc = view.state.doc.toString();
  const builder = new RangeSetBuilder<Decoration>();
  const marks: Array<{ from: number; to: number; deco: Decoration }> = [];
  const lineDecos: Array<{ pos: number; deco: Decoration }> = [];

  const fm = parseFrontmatterRange(doc);
  if (fm) {
    const startLine = view.state.doc.lineAt(fm.from);
    const endLine = view.state.doc.lineAt(Math.min(fm.to, view.state.doc.length));
    for (let ln = startLine.number; ln <= endLine.number; ln += 1) {
      const l = view.state.doc.line(ln);
      lineDecos.push({ pos: l.from, deco: fmLineDeco });
    }
    marks.push({ from: 0, to: Math.min(3, doc.length), deco: fmDelimDeco });
    if (fm.closed && fm.to >= 3) {
      const closeLine = view.state.doc.lineAt(fm.to);
      marks.push({ from: closeLine.from, to: Math.min(closeLine.from + 3, closeLine.to), deco: fmDelimDeco });
    }
  }

  const fences = parseCodeFences(doc, fm);

  // Wikilinks across frontmatter + Markdown body (skipped inside code fences)
  for (const wl of findWikilinks(doc, { skipRanges: fences })) {
    marks.push({
      from: wl.from,
      to: wl.to,
      deco: wl.valid ? wikilinkDeco : wikilinkInvalidDeco,
    });
  }

  // Evolve chart references
  for (const ref of findChartRefs(doc, fences)) {
    marks.push({ from: ref.from, to: ref.to, deco: chartRefDeco });
  }

  // Anofox viz `#|` directives
  for (const dir of findVizDirectives(doc, fences)) {
    lineDecos.push({ pos: dir.from, deco: vizDirLineDeco });
    marks.push({
      from: dir.from,
      to: Math.max(dir.from + 2, dir.keyTo),
      deco: dir.known ? vizDirKeyDeco : vizDirBadDeco,
    });
    if (dir.key === 'include' && !dir.validValue && dir.valTo > dir.valFrom) {
      marks.push({ from: dir.valFrom, to: dir.valTo, deco: vizDirBadDeco });
    }
  }

  // CM6 RangeSetBuilder requires entries sorted strictly by (from, side/to).
  type Entry = { from: number; to: number; isLine: boolean; deco: Decoration };
  const all: Entry[] = [
    ...lineDecos.map((l) => ({ from: l.pos, to: l.pos, isLine: true, deco: l.deco })),
    ...marks.map((m) => ({ from: m.from, to: m.to, isLine: false, deco: m.deco })),
  ].filter((e) => e.from >= 0 && e.from <= doc.length && e.to <= doc.length);

  all.sort((a, b) => {
    if (a.from !== b.from) return a.from - b.from;
    if (a.isLine !== b.isLine) return a.isLine ? -1 : 1;
    return a.to - b.to;
  });

  const seenLines = new Set<number>();
  for (const e of all) {
    if (e.isLine) {
      if (seenLines.has(e.from)) continue;
      seenLines.add(e.from);
      builder.add(e.from, e.from, e.deco);
    } else if (e.to > e.from) {
      builder.add(e.from, e.to, e.deco);
    }
  }

  return builder.finish();
}

const dialectDecorationsPlugin = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    constructor(view: EditorView) {
      this.decorations = buildDialectDecorations(view);
    }
    update(update: ViewUpdate): void {
      if (update.docChanged) {
        this.decorations = buildDialectDecorations(update.view);
      }
    }
  },
  { decorations: (v) => v.decorations },
);

function createWikilinkTooltip(getContext: () => DialectContext): Extension {
  return hoverTooltip((view, pos) => {
    const doc = view.state.doc.toString();
    const fm = parseFrontmatterRange(doc);
    const fences = parseCodeFences(doc, fm);
    const hit = findWikilinks(doc, { skipRanges: fences }).find(
      (wl) => pos >= wl.from && pos <= wl.to,
    );
    if (!hit) return null;

    const ctx = getContext();
    const page = hit.skill && hit.id
      ? ctx.pages?.find(
          (p) =>
            p.skill.toLowerCase() === hit.skill!.toLowerCase() &&
            p.id.toLowerCase() === hit.id!.toLowerCase(),
        )
      : undefined;

    return {
      pos: hit.from,
      end: hit.to,
      above: true,
      create() {
        const dom = document.createElement('div');
        dom.className = 'cm-escurel-tooltip';
        const title = document.createElement('div');
        title.className = 'cm-escurel-tooltip-title';
        title.textContent = hit.valid
          ? page?.title || `${hit.skill}::${hit.id}`
          : 'Malformed wikilink';
        const meta = document.createElement('div');
        meta.className = 'cm-escurel-tooltip-meta';
        meta.textContent = hit.valid
          ? `skill: ${hit.skill} · id: ${hit.id}${page ? '' : ctx.pages?.length ? ' · unresolved' : ''}`
          : 'Expected [[skill::id]] or [[skill::id|label]]';
        dom.appendChild(title);
        dom.appendChild(meta);
        return { dom };
      },
    };
  });
}

function createDialectAutocomplete(getContext: () => DialectContext): Extension {
  const source = (context: CompletionContext): CompletionResult | null => {
    const doc = context.state.doc.toString();
    const res = getDialectCompletions(doc, context.pos, getContext());
    if (!res) return null;
    const options: Completion[] = res.options.map((o) => ({
      label: o.label,
      ...(o.type ? { type: o.type } : {}),
      ...(o.detail ? { detail: o.detail } : {}),
      ...(o.info ? { info: o.info } : {}),
      ...(o.apply ? { apply: o.apply } : {}),
      ...(o.boost !== undefined ? { boost: o.boost } : {}),
    }));
    return {
      from: res.from,
      options,
      ...(res.validFor ? { validFor: res.validFor } : {}),
    };
  };
  return autocompletion({
    override: [source],
    activateOnTyping: true,
  });
}

function createDialectLinter(getContext: () => DialectContext): Extension {
  return linter(
    (view): Diagnostic[] => {
      const doc = view.state.doc.toString();
      return lintMarkdownDialect(doc, getContext()).map((d) => ({
        from: Math.max(0, Math.min(d.from, view.state.doc.length)),
        to: Math.max(0, Math.min(Math.max(d.to, d.from), view.state.doc.length)),
        severity: d.severity,
        message: d.message,
        source: d.source,
      }));
    },
    { delay: 250 },
  );
}

/**
 * Full Escurel Markdown dialect bundle for CodeMirror 6:
 * nested YAML frontmatter + GFM Markdown + embedded SQL/viz/YAML/JSON + wikilinks +
 * `#|` directives + evolve-chart refs + dialect-aware autocomplete + non-blocking lint.
 */
export function escurelDialectExtension(getContext: () => DialectContext): Extension[] {
  return [
    yamlFrontmatter({
      content: markdown({
        base: markdownLanguage,
        codeLanguages: (info) => resolveFenceLanguage(info),
      }),
    }),
    syntaxHighlighting(escurelHighlightStyle),
    dialectDecorationsPlugin,
    createWikilinkTooltip(getContext),
    createDialectAutocomplete(getContext),
    createDialectLinter(getContext),
  ];
}
