import { describe, expect, it } from 'vitest';
import { hasVizBlocks, isVizLang, parseMarkdown, parseVizFence } from '../../src/shared/markdown';

describe('anofox-visualization markdown fences', () => {
  it('recognises explicit viz info strings and leaves plain sql untouched', () => {
    expect(isVizLang('{sql}')).toBe(true);
    expect(isVizLang('{sql label=fig-1}')).toBe(true);
    expect(isVizLang('{sql, echo=false}')).toBe(true);
    expect(isVizLang('anofox-viz')).toBe(true);
    expect(isVizLang('anofox')).toBe(true);
    expect(isVizLang('viz')).toBe(true);
    expect(isVizLang('VIZ')).toBe(true);

    expect(isVizLang('sql')).toBe(false);
    expect(isVizLang('SQL')).toBe(false);
    expect(isVizLang('typescript')).toBe(false);
    expect(isVizLang(undefined)).toBe(false);
  });

  it('parses fenced {sql} blocks with Quarto directives', () => {
    const md = [
      '```sql',
      'SELECT * FROM plain_only;',
      '```',
      '',
      '```{sql}',
      '#| include: false',
      'CREATE TEMP TABLE t AS SELECT 1 AS x;',
      '```',
      '',
      '```{sql}',
      '#| label: fig-lead',
      '#| fig-cap: "Lead time distribution"',
      'SELECT s::XAXIS, d::BOXPLOT FROM t;',
      '```',
    ].join('\n');

    const blocks = parseMarkdown(md);
    const codes = blocks.filter((b) => b.t === 'code');
    expect(codes).toHaveLength(3);
    expect(codes[0]?.lang).toBe('sql');
    expect(codes[1]?.lang).toBe('{sql}');
    expect(codes[2]?.lang).toBe('{sql}');

    const setup = parseVizFence(codes[1]!.v);
    expect(setup.include).toBe(false);
    expect(setup.sql).toContain('CREATE TEMP TABLE t');

    const fig = parseVizFence(codes[2]!.v);
    expect(fig.include).toBe(true);
    expect(fig.label).toBe('fig-lead');
    expect(fig.caption).toBe('Lead time distribution');
    expect(fig.sql).toContain('BOXPLOT');

    expect(hasVizBlocks(md)).toBe(true);
    expect(hasVizBlocks('```sql\nSELECT 1;\n```')).toBe(false);
    expect(hasVizBlocks('```{sql}\n#| include: false\nSELECT 1;\n```')).toBe(false);
  });
});
