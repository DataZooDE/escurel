import { describe, expect, it } from 'vitest';
import {
  findChartRefs,
  findVizDirectives,
  findWikilinks,
  getDialectCompletions,
  lintMarkdownDialect,
  parseCodeFences,
  parseFrontmatterRange,
  type DialectContext,
  type EditorPageSummary,
} from '../../src/components/shared/markdown-dialect';
import type { Skill } from '../../src/shared/types';

const sampleSkill: Skill = {
  id: 'supplier',
  description: 'Supplier master record',
  required_frontmatter: ['title', 'status'],
  optional_frontmatter: ['owner', 'lead_time_days'],
  is_event_typed: false,
  visibility: 'public',
  owner_field: null,
  backend: { kind: 'git' },
  capabilities: { writable: true, granularity: 'page', search: 'hybrid', supports_crdt: false },
  layer: 'overlay',
  autonomy: 'review',
  fields: [
    { name: 'title', kind: 'string', required: true, label: 'Title' },
    { name: 'status', kind: 'enum', required: true, values: ['active', 'watchlist', 'blocked'] },
    { name: 'owner', kind: 'link', required: false, target_skill: 'person' },
    { name: 'lead_time_days', kind: 'int', required: false },
  ],
};

const personSkill: Skill = {
  id: 'person',
  title: 'People',
  description: 'Team directory',
  required_frontmatter: ['title'],
  optional_frontmatter: [],
  is_event_typed: false,
  visibility: 'public',
  owner_field: null,
  backend: { kind: 'git' },
  capabilities: { writable: true, granularity: 'page', search: 'hybrid', supports_crdt: false },
  layer: 'overlay',
  autonomy: 'review',
};

const pages: EditorPageSummary[] = [
  { pageId: 'markdown/instances/supplier/acme.md', skill: 'supplier', id: 'acme', title: 'Acme Castings' },
  { pageId: 'markdown/instances/person/alice.md', skill: 'person', id: 'alice', title: 'Alice Meyer' },
  { pageId: 'markdown/instances/risk/delay-q3.md', skill: 'risk', id: 'delay-q3', title: 'Q3 Delay Risk' },
];

const ctx: DialectContext = {
  skillSchema: sampleSkill,
  skills: [sampleSkill, personSkill],
  pages,
};

describe('parseFrontmatterRange', () => {
  it('returns null when document does not start with ---', () => {
    expect(parseFrontmatterRange('# Title\n\nBody')).toBeNull();
    expect(parseFrontmatterRange('\n---\ntitle: Late\n---')).toBeNull();
  });

  it('parses closed frontmatter range and top-level fields with exact offsets', () => {
    const doc = [
      '---',
      'title: Acme Castings',
      'status: active',
      'owner: "[[person::alice]]"',
      '---',
      '# Heading',
    ].join('\n');

    const fm = parseFrontmatterRange(doc);
    expect(fm).not.toBeNull();
    expect(fm!.closed).toBe(true);
    expect(fm!.from).toBe(0);
    expect(doc.slice(fm!.contentFrom, fm!.contentTo)).toBe(
      'title: Acme Castings\nstatus: active\nowner: "[[person::alice]]"',
    );
    expect(fm!.keys.map((k) => [k.key, k.value])).toEqual([
      ['title', 'Acme Castings'],
      ['status', 'active'],
      ['owner', '"[[person::alice]]"'],
    ]);
    const ownerField = fm!.keys[2]!;
    expect(doc.slice(ownerField.keyFrom, ownerField.keyTo)).toBe('owner');
    expect(doc.slice(ownerField.valueFrom, ownerField.valueTo)).toBe('"[[person::alice]]"');
  });

  it('marks unclosed frontmatter as closed: false', () => {
    const doc = '---\ntitle: Unclosed\nstatus: active\n';
    const fm = parseFrontmatterRange(doc);
    expect(fm).not.toBeNull();
    expect(fm!.closed).toBe(false);
    expect(fm!.keys.map((k) => k.key)).toEqual(['title', 'status']);
  });

  it('handles CRLF line endings cleanly', () => {
    const doc = '---\r\ntitle: CRLF\r\n---\r\nBody';
    const fm = parseFrontmatterRange(doc);
    expect(fm).not.toBeNull();
    expect(fm!.closed).toBe(true);
    expect(fm!.keys[0]!.key).toBe('title');
    expect(fm!.keys[0]!.value).toBe('CRLF');
  });
});

describe('parseCodeFences', () => {
  it('detects viz and non-viz code fences with exact body offsets', () => {
    const doc = [
      'Intro',
      '```{sql}',
      '#| label: fig-lead',
      'SELECT 1::BARCHART;',
      '```',
      '',
      '```sql',
      'SELECT 2;',
      '```',
      '',
      '```anofox-viz',
      'SELECT 3;',
      '```',
      '',
      '```viz',
      'SELECT 4;',
      '```',
    ].join('\n');

    const fences = parseCodeFences(doc);
    expect(fences).toHaveLength(4);
    expect(fences.map((f) => [f.lang, f.isViz, f.closed])).toEqual([
      ['{sql}', true, true],
      ['sql', false, true],
      ['anofox-viz', true, true],
      ['viz', true, true],
    ]);
    expect(doc.slice(fences[0]!.bodyFrom, fences[0]!.bodyTo)).toBe(
      '#| label: fig-lead\nSELECT 1::BARCHART;',
    );
  });

  it('ignores --- inside frontmatter when scanning fences', () => {
    const doc = '---\ntitle: Test\n---\n```yaml\na: 1\n```';
    const fm = parseFrontmatterRange(doc)!;
    const fences = parseCodeFences(doc, fm);
    expect(fences).toHaveLength(1);
    expect(fences[0]!.lang).toBe('yaml');
  });
});

describe('findWikilinks', () => {
  it('extracts wikilinks in frontmatter and body while skipping code fences', () => {
    const doc = [
      '---',
      'owner: "[[person::alice]]"',
      '---',
      'See [[supplier::acme|Acme]] and [[risk::delay-q3]].',
      '```sql',
      "SELECT '[[ignored::in-code]]';",
      '```',
      'Bad [[missing-separator]] and [[empty::]] links.',
    ].join('\n');

    const fm = parseFrontmatterRange(doc);
    const fences = parseCodeFences(doc, fm);
    const links = findWikilinks(doc, { skipRanges: fences });

    expect(links.map((l) => [l.target, l.label, l.valid])).toEqual([
      ['person::alice', undefined, true],
      ['supplier::acme', 'Acme', true],
      ['risk::delay-q3', undefined, true],
      ['missing-separator', undefined, false],
      ['empty::', undefined, false],
    ]);
    expect(links[0]!.skill).toBe('person');
    expect(links[0]!.id).toBe('alice');
    expect(links[1]!.skill).toBe('supplier');
    expect(links[1]!.id).toBe('acme');
  });
});

describe('findChartRefs', () => {
  it('matches evolve-chart image references and ignores regular images', () => {
    const doc = [
      '![Lead time comparison](evolve-chart:q3-baseline/lead_time)',
      '![Logo](https://example.com/logo.png)',
      '```md',
      '![Ignored](evolve-chart:code/ignored)',
      '```',
    ].join('\n');

    const fences = parseCodeFences(doc);
    const refs = findChartRefs(doc, fences);
    expect(refs).toHaveLength(1);
    expect(refs[0]!.alt).toBe('Lead time comparison');
    expect(refs[0]!.comparison).toBe('q3-baseline');
    expect(refs[0]!.chart).toBe('lead_time');
    expect(refs[0]!.ref).toBe('evolve-chart:q3-baseline/lead_time');
    expect(doc.slice(refs[0]!.from, refs[0]!.to)).toBe(
      '![Lead time comparison](evolve-chart:q3-baseline/lead_time)',
    );
  });
});

describe('findVizDirectives', () => {
  it('parses leading #| directives inside viz fences and validates keys and include values', () => {
    const doc = [
      '```{sql}',
      '#| label: fig-1',
      '#| fig-cap: "Reliability"',
      '#| include: false',
      '#| bogus-opt: 123',
      'SELECT 1;',
      '#| not-a-header: late',
      '```',
      '',
      '```{sql}',
      '#| include: maybe',
      'SELECT 2;',
      '```',
    ].join('\n');

    const fences = parseCodeFences(doc);
    const dirs = findVizDirectives(doc, fences);
    expect(dirs.map((d) => [d.key, d.value, d.known, d.validValue])).toEqual([
      ['label', 'fig-1', true, true],
      ['fig-cap', '"Reliability"', true, true],
      ['include', 'false', true, true],
      ['bogus-opt', '123', false, true],
      ['include', 'maybe', true, false],
    ]);
  });
});

describe('lintMarkdownDialect', () => {
  it('reports unclosed frontmatter delimiter', () => {
    const doc = '---\ntitle: Broken\nstatus: active\n';
    const diags = lintMarkdownDialect(doc, ctx);
    expect(diags.some((d) => d.severity === 'error' && /frontmatter/i.test(d.message))).toBe(true);
  });

  it('reports missing required_frontmatter fields for active skill', () => {
    const doc = '---\ntitle: Only title\n---\nBody';
    const diags = lintMarkdownDialect(doc, ctx);
    expect(diags.some((d) => /status/.test(d.message) && /required/i.test(d.message))).toBe(true);
    expect(diags.some((d) => /title/.test(d.message))).toBe(false);
  });

  it('reports malformed wikilink syntax and unresolved wikilink targets', () => {
    const doc = [
      '---',
      'title: Acme',
      'status: active',
      '---',
      'Valid: [[person::alice]]',
      'Missing: [[person::unknown]]',
      'Malformed: [[no-colons]]',
      'Unclosed: [[supplier::acme',
    ].join('\n');

    const diags = lintMarkdownDialect(doc, ctx);
    expect(diags.some((d) => d.message.includes('person::alice'))).toBe(false);
    expect(diags.some((d) => /unresolved/i.test(d.message) && d.message.includes('person::unknown'))).toBe(true);
    expect(diags.some((d) => /malformed|syntax/i.test(d.message) && d.message.includes('no-colons'))).toBe(true);
    expect(diags.some((d) => /unclosed/i.test(d.message))).toBe(true);
  });

  it('skips unresolved target checks when page index is empty', () => {
    const doc = '---\ntitle: Acme\nstatus: active\n---\nLink: [[person::unknown]]';
    const diags = lintMarkdownDialect(doc, { skillSchema: sampleSkill, pages: [] });
    expect(diags.some((d) => /unresolved/i.test(d.message))).toBe(false);
  });

  it('reports unknown #| directives and invalid include values in viz fences', () => {
    const doc = [
      '---',
      'title: Acme',
      'status: active',
      '---',
      '```{sql}',
      '#| include: yesplease',
      '#| unknown-key: 42',
      'SELECT 1;',
      '```',
    ].join('\n');

    const diags = lintMarkdownDialect(doc, ctx);
    expect(diags.some((d) => /include/i.test(d.message))).toBe(true);
    expect(diags.some((d) => /unknown-key/.test(d.message))).toBe(true);
  });

  it('returns zero diagnostics for a valid document', () => {
    const doc = [
      '---',
      'title: Acme Castings',
      'status: active',
      'owner: "[[person::alice]]"',
      '---',
      '# Overview',
      'Linked to [[supplier::acme|Acme]] and [[risk::delay-q3]].',
      '```{sql}',
      '#| label: fig-reliability',
      '#| fig-cap: "Reliability"',
      '#| tbl-cap: "Reliability table"',
      '#| caption: "Alias caption"',
      '#| fig-alt: "Bar chart showing Q3 reliability at 94 percent"',
      '#| alt: "Fallback alt"',
      '#| width: 760',
      '#| height: 420',
      '#| theme: dark',
      '#| include: true',
      "SELECT 'Q3'::XAXIS, 94::BARCHART;",
      '```',
    ].join('\n');

    expect(lintMarkdownDialect(doc, ctx)).toEqual([]);
  });

  it('recognizes width, height, theme, fig-alt, and alt viz directives without warnings', () => {
    const doc = [
      '```{sql}',
      '#| width: 360',
      '#| height: 280',
      '#| theme: light',
      '#| fig-alt: "Phone chart description"',
      '#| alt: "Alt description"',
      '#| label: fig-phone',
      '#| fig-cap: "Phone chart"',
      '#| tbl-cap: "Table cap"',
      '#| caption: "Caption"',
      '#| include: true',
      'SELECT 1::BARCHART;',
      '```',
    ].join('\n');

    const dirs = findVizDirectives(doc);
    expect(dirs.every((d) => d.known && d.validValue)).toBe(true);
    expect(lintMarkdownDialect(doc)).toEqual([]);
  });
});

describe('getDialectCompletions', () => {
  it('completes standard and skill frontmatter keys inside YAML frontmatter', () => {
    const doc = '---\n\n---\nBody';
    const pos = '---\n'.length;
    const res = getDialectCompletions(doc, pos, ctx);
    expect(res).not.toBeNull();
    const labels = res!.options.map((o) => o.label);
    expect(labels).toContain('status');
    expect(labels).toContain('title');
    expect(labels).toContain('owner');
    expect(labels).toContain('kind');
    expect(labels).toContain('backend_ref');
    const statusOpt = res!.options.find((o) => o.label === 'status')!;
    expect(statusOpt.detail).toMatch(/required/i);
    const ownerOpt = res!.options.find((o) => o.label === 'owner')!;
    expect(ownerOpt.detail).toMatch(/optional/i);

    const prefixed = getDialectCompletions('---\nsta\n---\nBody', '---\nsta'.length, ctx);
    expect(prefixed).not.toBeNull();
    expect(prefixed!.options.map((o) => o.label)).toEqual(['status']);
  });

  it('completes skills on [[ and page IDs on [[skill::', () => {
    const doc1 = 'See [[pe';
    const res1 = getDialectCompletions(doc1, doc1.length, ctx);
    expect(res1).not.toBeNull();
    expect(res1!.options.map((o) => o.label)).toContain('person::');

    const doc2 = 'See [[person::a';
    const res2 = getDialectCompletions(doc2, doc2.length, ctx);
    expect(res2).not.toBeNull();
    const aliceOpt = res2!.options.find((o) => o.label === 'person::alice');
    expect(aliceOpt).toBeDefined();
    expect(aliceOpt!.detail).toContain('Alice Meyer');
  });

  it('completes #| directives and DuckDB SQL keywords inside viz fences', () => {
    const doc1 = '```{sql}\n#|\n```';
    const pos1 = '```{sql}\n#|'.length;
    const res1 = getDialectCompletions(doc1, pos1, ctx);
    expect(res1).not.toBeNull();
    const labels1 = res1!.options.map((o) => o.label);
    expect(labels1).toContain('#| label: ');
    expect(labels1).toContain('#| fig-cap: ');
    expect(labels1).toContain('#| tbl-cap: ');
    expect(labels1).toContain('#| fig-alt: ');
    expect(labels1).toContain('#| alt: ');
    expect(labels1).toContain('#| width: ');
    expect(labels1).toContain('#| height: ');
    expect(labels1).toContain('#| theme: ');
    expect(labels1).toContain('#| include: false');

    const doc2 = '```{sql}\n#| label: fig-1\nSEL\n```';
    const pos2 = '```{sql}\n#| label: fig-1\nSEL'.length;
    const res2 = getDialectCompletions(doc2, pos2, ctx);
    expect(res2).not.toBeNull();
    expect(res2!.options.map((o) => o.label)).toContain('SELECT');
  });

  it('completes fence languages on opening triple backticks', () => {
    const doc = '```';
    const res = getDialectCompletions(doc, doc.length, ctx);
    expect(res).not.toBeNull();
    const labels = res!.options.map((o) => o.label);
    expect(labels).toEqual(expect.arrayContaining(['{sql}', 'anofox-viz', 'sql', 'yaml', 'json', 'abap']));
  });
});
