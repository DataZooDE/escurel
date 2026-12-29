import { describe, expect, it } from 'vitest';
import { findWikilinks } from '../../src/components/shared/markdown-dialect';
import {
  parseInline,
  parseMarkdown,
  type Block,
  type Inline,
} from '../../src/shared/markdown';

function collectText(nodes: Inline[]): string {
  return nodes
    .map((n) => {
      switch (n.t) {
        case 'text':
        case 'code':
          return n.v;
        case 'wikilink':
          return n.label ?? n.target;
        case 'chart':
          return n.alt;
        case 'br':
          return '\n';
        default:
          return collectText(n.c);
      }
    })
    .join('');
}

function collectBlockText(blocks: Block[]): string {
  return blocks
    .map((b) => {
      switch (b.t) {
        case 'h':
        case 'p':
          return collectText(b.c);
        case 'ul':
        case 'ol':
          return b.items
            .map((item, i) => {
              const sub = b.sub?.[i];
              return collectText(item) + (sub ? '\n' + collectBlockText(sub) : '');
            })
            .join('\n');
        case 'code':
          return b.v;
        case 'quote':
        case 'alert':
          return collectBlockText(b.c);
        case 'table':
          return [
            ...b.head.map(collectText),
            ...b.rows.flatMap((r) => r.map(collectText)),
          ].join('\n');
        case 'hr':
          return '';
      }
    })
    .join('\n');
}

describe('markdown performance regressions (linear time)', () => {
  const MAX_MS = 500;

  it('handles many unmatched _ openers in linear time', () => {
    const cases: [string, string][] = [
      ['_a x8000', '_a '.repeat(8000)],
      ['_a x20000', '_a '.repeat(20000)],
      ['1-per-line _a x4000', '_a text\n'.repeat(4000)],
      ['SAP _FIELD x4000', 'see _VBELN and '.repeat(4000)],
    ];
    for (const [label, input] of cases) {
      const t0 = performance.now();
      parseMarkdown(input);
      const elapsed = performance.now() - t0;
      expect(elapsed, `${label} took ${elapsed.toFixed(1)}ms`).toBeLessThan(MAX_MS);
    }
  });

  it('handles many unmatched * openers in linear time', () => {
    const cases: [string, string][] = [
      ['*a x8000', '*a '.repeat(8000)],
      ['*a x20000', '*a '.repeat(20000)],
      ['*a **b x4000', '*a **b '.repeat(4000)],
      ['***a x4000', '***a '.repeat(4000)],
    ];
    for (const [label, input] of cases) {
      const t0 = performance.now();
      parseMarkdown(input);
      const elapsed = performance.now() - t0;
      expect(elapsed, `${label} took ${elapsed.toFixed(1)}ms`).toBeLessThan(MAX_MS);
    }
  });

  it('handles many unmatched ~~, backtick, [, and [[ delimiters in linear time', () => {
    const cases: [string, string][] = [
      ['~~a ~b x4000', '~~a ~b '.repeat(4000)],
      ['backtick mismatch x4000', '``a `b '.repeat(4000)],
      ['[a x8000', '[a'.repeat(8000)],
      ['[a](b x8000 + )', '[a](b'.repeat(8000) + ')'],
      ['[[a x8000 + ]]', '[[a'.repeat(8000) + ']]'],
    ];
    for (const [label, input] of cases) {
      const t0 = performance.now();
      parseMarkdown(input);
      const elapsed = performance.now() - t0;
      expect(elapsed, `${label} took ${elapsed.toFixed(1)}ms`).toBeLessThan(MAX_MS);
    }
  });

  it('handles deeply nested lists in linear time without losing text', () => {
    const lines = Array.from({ length: 2000 }, (_, i) => '  '.repeat(i % 20) + `- item${i}`);
    const input = lines.join('\n');
    const t0 = performance.now();
    const blocks = parseMarkdown(input);
    const elapsed = performance.now() - t0;
    expect(elapsed, `nested list took ${elapsed.toFixed(1)}ms`).toBeLessThan(MAX_MS);
    const text = collectBlockText(blocks);
    expect(text).toContain('item0');
    expect(text).toContain('item1999');
  });
});

describe('markdown rendering and text-loss regressions (B1–B6)', () => {
  it('B1: preserves balanced parentheses inside link URLs', () => {
    const nodes = parseInline('[x](https://x.y/a_(b))');
    expect(nodes).toEqual([
      { t: 'link', href: 'https://x.y/a_(b)', c: [{ t: 'text', v: 'x' }] },
    ]);

    const nested = parseInline('(see [doc](https://x.y/a_(b_(c))))');
    expect(nested).toEqual([
      { t: 'text', v: '(see ' },
      { t: 'link', href: 'https://x.y/a_(b_(c))', c: [{ t: 'text', v: 'doc' }] },
      { t: 'text', v: ')' },
    ]);
  });

  it('B2: parses ***bold it*** as nested emphasis and strong', () => {
    expect(parseInline('***bold it***')).toEqual([
      {
        t: 'em',
        c: [{ t: 'strong', c: [{ t: 'text', v: 'bold it' }] }],
      },
    ]);
    expect(parseInline('___bold it___')).toEqual([
      {
        t: 'em',
        c: [{ t: 'strong', c: [{ t: 'text', v: 'bold it' }] }],
      },
    ]);
    expect(parseInline('**bold *and italic***')).toEqual([
      {
        t: 'strong',
        c: [
          { t: 'text', v: 'bold ' },
          { t: 'em', c: [{ t: 'text', v: 'and italic' }] },
        ],
      },
    ]);
  });

  it('B3: preserves | inside inline code and wikilink labels in table cells', () => {
    const md = ['| Code | Link |', '|---|---|', '| `x|y` | [[p::q|z]] |'].join('\n');
    const blocks = parseMarkdown(md);
    expect(blocks).toEqual([
      {
        t: 'table',
        align: [null, null],
        head: [[{ t: 'text', v: 'Code' }], [{ t: 'text', v: 'Link' }]],
        rows: [
          [
            [{ t: 'code', v: 'x|y' }],
            [{ t: 'wikilink', target: 'p::q', label: 'z' }],
          ],
        ],
      },
    ]);
  });

  it('B3b: does not silently drop overflow table cells', () => {
    const md = ['| A | B |', '|---|---|', '| 1 | 2 | 3 |'].join('\n');
    const blocks = parseMarkdown(md);
    expect(blocks).toHaveLength(1);
    const table = blocks[0]!;
    if (table.t !== 'table') throw new Error('expected table');
    expect(table.rows[0]).toHaveLength(2);
    expect(collectBlockText(blocks)).toContain('3');
  });

  it('B4: preserves ordered list continuation across indented and unindented paragraphs', () => {
    const loose = parseMarkdown('1. a\n\n   para\n2. b');
    expect(loose).toHaveLength(1);
    const ol = loose[0]!;
    if (ol.t !== 'ol') throw new Error('expected single ol');
    expect(ol.items).toHaveLength(2);
    expect(ol.sub?.[0]).toEqual([{ t: 'p', c: [{ t: 'text', v: 'para' }] }]);

    const split = parseMarkdown('1. a\n\npara\n\n2. b');
    expect(split).toHaveLength(3);
    expect(split[0]).toMatchObject({ t: 'ol', items: [[{ t: 'text', v: 'a' }]] });
    expect(split[1]).toEqual({ t: 'p', c: [{ t: 'text', v: 'para' }] });
    expect(split[2]).toMatchObject({ t: 'ol', start: 2, items: [[{ t: 'text', v: 'b' }]] });
  });

  it('B5: parses blockquotes and fenced code blocks inside list items', () => {
    const md = ['- a', '  > q', '  ```', '  c', '  ```'].join('\n');
    const blocks = parseMarkdown(md);
    expect(blocks).toHaveLength(1);
    const ul = blocks[0]!;
    if (ul.t !== 'ul') throw new Error('expected ul');
    expect(ul.items).toEqual([[{ t: 'text', v: 'a' }]]);
    expect(ul.sub?.[0]).toEqual([
      { t: 'quote', c: [{ t: 'p', c: [{ t: 'text', v: 'q' }] }] },
      { t: 'code', v: 'c' },
    ]);
  });

  it('B6: parses hard line breaks and setext headings', () => {
    expect(parseMarkdown('line one  \nline two')).toEqual([
      {
        t: 'p',
        c: [
          { t: 'text', v: 'line one' },
          { t: 'br' },
          { t: 'text', v: 'line two' },
        ],
      },
    ]);

    expect(parseMarkdown('line one\\\nline two')).toEqual([
      {
        t: 'p',
        c: [
          { t: 'text', v: 'line one' },
          { t: 'br' },
          { t: 'text', v: 'line two' },
        ],
      },
    ]);

    expect(parseMarkdown('Titel\n===\n')).toEqual([
      { t: 'h', level: 1, c: [{ t: 'text', v: 'Titel' }] },
    ]);

    expect(parseMarkdown('Subtitle\n---\n')).toEqual([
      { t: 'h', level: 2, c: [{ t: 'text', v: 'Subtitle' }] },
    ]);

    // Standalone --- remains a horizontal rule.
    expect(parseMarkdown('---')).toEqual([{ t: 'hr' }]);
    expect(parseMarkdown('para\n\n---')).toEqual([
      { t: 'p', c: [{ t: 'text', v: 'para' }] },
      { t: 'hr' },
    ]);
  });

  it('preserves text past MAX_LIST_DEPTH with <br> line breaks instead of collapsing to one line', () => {
    const md = Array.from({ length: 12 }, (_, i) => '  '.repeat(i) + `- depth${i}`).join('\n');
    const blocks = parseMarkdown(md);
    const text = collectBlockText(blocks);
    for (let i = 0; i < 12; i += 1) {
      expect(text, `missing depth${i}`).toContain(`depth${i}`);
    }
    const json = JSON.stringify(blocks);
    expect(json).toContain('"t":"br"');
    // Verify flattened lines are separated by br nodes, not a single newline-joined text node.
    expect(json).not.toContain('depth7\\n- depth8');
  });

  it('never drops empty-alt non-chart images silently and keeps unsafe schemes inert', () => {
    // Safe http/https empty-alt image becomes a safe clickable link hint (never loads remote <img>).
    expect(parseInline('![](https://example.org/pic.png)')).toEqual([
      {
        t: 'link',
        href: 'https://example.org/pic.png',
        c: [{ t: 'text', v: '[image: https://example.org/pic.png]' }],
      },
    ]);
    // Whitespace-only alt is treated the same as empty alt.
    expect(parseInline('![   ](https://example.org/a_(b).png)')).toEqual([
      {
        t: 'link',
        href: 'https://example.org/a_(b).png',
        c: [{ t: 'text', v: '[image: https://example.org/a_(b).png]' }],
      },
    ]);
    // Non-URL relative path becomes an inert visible hint.
    expect(parseInline('![](assets/diagram.png)')).toEqual([
      { t: 'text', v: '[image: assets/diagram.png]' },
    ]);
    // Empty target becomes an inert [image] hint.
    expect(parseInline('![]()')).toEqual([{ t: 'text', v: '[image]' }]);
    // Unsafe schemes remain inert literal text, never links or images.
    for (const bad of ['javascript:alert(1)', 'data:text/html,<script>x</script>', 'vbscript:msg']) {
      const nodes = parseInline(`![](${bad})`);
      expect(nodes).toEqual([{ t: 'text', v: `![](${bad})` }]);
      expect(JSON.stringify(nodes)).not.toContain('"t":"link"');
      expect(JSON.stringify(nodes)).not.toContain('"t":"chart"');
    }
    // Non-empty alt text still shows the alt text verbatim.
    expect(parseInline('![logo](https://example.org/logo.png)')).toEqual([
      { t: 'text', v: 'logo' },
    ]);
    // Linked badge pattern [![](img)](url) must not emit nested links.
    expect(parseInline('[![](https://img.example/badge.svg)](https://ci.example/run)')).toEqual([
      {
        t: 'link',
        href: 'https://ci.example/run',
        c: [{ t: 'text', v: '[image: https://img.example/badge.svg]' }],
      },
    ]);
  });

  it('handles review findings: escaped backtick in table, start:0, HEADING, rejected link dest, bracket stack, deep inline', () => {
    // 6. Escaped backtick before pipe must not suppress the table cell separator.
    const escTable = parseMarkdown('| A | B |\n|---|---|\n| \\`x | y `z` |');
    const tbl = escTable[0]!;
    expect(tbl.t).toBe('table');
    if (tbl.t === 'table') {
      expect(collectText(tbl.rows[0]![0]!)).toBe('`x');
      expect(collectText(tbl.rows[0]![1]!)).toBe('y z');
    }

    // 7. Ordered list starting at 0 keeps start: 0.
    const zeroOl = parseMarkdown('0. zero\n1. one');
    expect(zeroOl[0]).toMatchObject({ t: 'ol', start: 0 });

    // 4. HEADING with long whitespace + hashes stays linear.
    const tHead = performance.now();
    const h = parseMarkdown('# ' + 'a '.repeat(2000) + ' '.repeat(2000) + '#'.repeat(2000));
    expect(h[0]?.t).toBe('h');
    expect(performance.now() - tHead).toBeLessThan(100);

    // 1. Repeated links inside many unmatched brackets stay linear.
    const tBrack = performance.now();
    parseInline('['.repeat(4000) + '[a](https://x.y) '.repeat(2000));
    expect(performance.now() - tBrack).toBeLessThan(250);

    // 2. Overlapping rejected link destinations stay linear.
    const tDest = performance.now();
    parseInline('[a](x'.repeat(2000) + ')'.repeat(2000));
    expect(performance.now() - tDest).toBeLessThan(250);

    // 3. Deeply nested inline emphasis stays linear.
    const tDeep = performance.now();
    const deep = parseInline('*'.repeat(4000) + 'word' + '*'.repeat(4000));
    expect(collectText(deep)).toContain('word');
    expect(performance.now() - tDeep).toBeLessThan(250);

    // Also test findWikilinks with many sorted skipRanges.
    const manySkip = Array.from({ length: 2000 }, (_, i) => ({ from: i * 10, to: i * 10 + 4 }));
    const wikiDoc = '[[a::b]] '.repeat(2500);
    const tWiki = performance.now();
    findWikilinks(wikiDoc, { skipRanges: manySkip });
    expect(performance.now() - tWiki).toBeLessThan(250);

    // Claude review findings:
    // 1. ![[target]] preserves literal ! + wikilink.
    expect(parseInline('![[skill::id]]')).toEqual([
      { t: 'text', v: '!' },
      { t: 'wikilink', target: 'skill::id' },
    ]);

    // 2. [[target\|label]] in table cell unescapes \| cleanly.
    const escWiki = parseMarkdown('| A | B |\n|---|---|\n| [[s::i\\|l]] | ok |');
    expect(escWiki[0]).toEqual({
      t: 'table',
      align: [null, null],
      head: [[{ t: 'text', v: 'A' }], [{ t: 'text', v: 'B' }]],
      rows: [[[{ t: 'wikilink', target: 's::i', label: 'l' }], [{ t: 'text', v: 'ok' }]]],
    });

    // 3. Soft-wrapped wikilink inside a paragraph stays a wikilink.
    const wrapped = parseMarkdown('See [[a::b|Long\nlabel]] here.');
    expect(wrapped).toEqual([
      {
        t: 'p',
        c: [
          { t: 'text', v: 'See ' },
          { t: 'wikilink', target: 'a::b', label: 'Long label' },
          { t: 'text', v: ' here.' },
        ],
      },
    ]);

    // 5. Long multi-line paragraph with no trailing spaces stays linear.
    const tLines = performance.now();
    parseMarkdown('short line\n'.repeat(20000));
    expect(performance.now() - tLines).toBeLessThan(250);

    // 6. TABLE_SEPARATOR and FENCE with long space runs stay linear.
    const tSep = performance.now();
    parseMarkdown('| a |\n' + ' '.repeat(20000) + 'x');
    parseMarkdown('```a' + ' '.repeat(20000) + 'b');
    expect(performance.now() - tSep).toBeLessThan(150);

    // 7. Nested links with U+00A0 in destination stay linear.
    const tNbsp = performance.now();
    parseInline('[a](http://x\u00a0'.repeat(2000) + ')'.repeat(2000));
    expect(performance.now() - tNbsp).toBeLessThan(150);
  });
});
