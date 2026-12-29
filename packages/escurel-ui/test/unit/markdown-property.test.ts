import * as fc from 'fast-check';
import { describe, expect, it } from 'vitest';
import { findWikilinks } from '../../src/components/shared/markdown-dialect';
import {
  CHART_REF,
  parseMarkdown,
  type Block,
  type Inline,
} from '../../src/shared/markdown';

const SEED = 20261229;
const DEFAULT_RUNS = 400;
const RUNS = Math.max(1, Number.parseInt(process.env['MD_FUZZ_RUNS'] ?? '', 10) || DEFAULT_RUNS);
const LARGE_RUNS = Math.max(100, Math.min(RUNS, 1000));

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

function assertTreeSafetyAndDepth(blocks: Block[]): void {
  const walkInline = (nodes: Inline[], depth: number): void => {
    expect(depth, `inline nesting exceeded cap: ${depth}`).toBeLessThanOrEqual(17);
    for (const n of nodes) {
      if (n.t === 'link') {
        expect(n.href).toMatch(/^(?:https?:\/\/|mailto:)\S+$/i);
        for (let i = 0; i < n.href.length; i += 1) {
          expect(n.href.charCodeAt(i)).toBeGreaterThanOrEqual(0x20);
        }
        walkInline(n.c, depth + 1);
      } else if (n.t === 'chart') {
        const ref = `evolve-chart:${n.comparison}/${n.chart}`;
        expect(CHART_REF.test(ref), `invalid chart ref: ${ref}`).toBe(true);
      } else if (n.t === 'strong' || n.t === 'em' || n.t === 'del') {
        walkInline(n.c, depth + 1);
      }
    }
  };

  const walkBlock = (list: Block[], quoteDepth: number, listDepth: number): void => {
    expect(quoteDepth, `quote nesting exceeded cap: ${quoteDepth}`).toBeLessThanOrEqual(7);
    expect(listDepth, `list nesting exceeded cap: ${listDepth}`).toBeLessThanOrEqual(7);
    for (const b of list) {
      switch (b.t) {
        case 'h':
        case 'p':
          walkInline(b.c, 0);
          break;
        case 'ul':
        case 'ol':
          for (const item of b.items) walkInline(item, 0);
          for (const sub of b.sub ?? []) {
            if (sub) walkBlock(sub, quoteDepth, listDepth + 1);
          }
          break;
        case 'quote':
        case 'alert':
          walkBlock(b.c, quoteDepth + 1, listDepth);
          break;
        case 'table':
          for (const c of b.head) walkInline(c, 0);
          for (const r of b.rows) {
            expect(r.length).toBe(b.head.length);
            for (const c of r) walkInline(c, 0);
          }
          break;
        case 'code':
        case 'hr':
          break;
      }
    }
  };

  walkBlock(blocks, 0, 0);
}

// ── generators ───────────────────────────────────────────────────────────

const adversarialAtoms = [
  'a',
  'word ',
  'ÄÖÜß😀',
  '日本語',
  'مرحبا',
  '\u202eRTL\u202c',
  '*',
  '**',
  '***',
  '_',
  '__',
  '___',
  '~~',
  '~~~',
  '`',
  '``',
  '```\n',
  '~~~\n',
  '[[',
  ']]',
  '[',
  '![',
  '](',
  'https://x.y/a_(b)',
  'https://x.y/a_(b_(c))',
  ')',
  '<script>alert(1)</script>',
  '<img src=x onerror=alert(1)>',
  '<b>',
  '&amp;',
  '\\',
  '\\\n',
  '  \n',
  '|',
  '|---|:-:|\n',
  '| `x|y` | [[p::q|z]] |\n',
  '\n',
  '\n\n',
  '- ',
  '  - ',
  '    - ',
  '1. ',
  '2. ',
  '10) ',
  '- [ ] ',
  '- [x] ',
  '> ',
  '>> ',
  '# ',
  '###### ',
  '---\n',
  '===\n',
  'javascript:alert(1)',
  'data:text/html,<script>',
  'mailto:a@b',
  '[^1]',
  '[^1]: note\n',
  '```{sql}\n#| label: fig-1\nSELECT 1;\n```\n',
  '> [!NOTE]\n',
  '> [!WARNING]\n',
  '\t',
  '\r\n',
  '\u0000',
  '\u200f',
  '$x_1$',
];

const adversarialArb = fc
  .array(fc.constantFrom(...adversarialAtoms), { minLength: 1, maxLength: 60 })
  .map((parts) => parts.join(''));

const tokenGen = (prefix: string) =>
  fc.integer({ min: 100, max: 999999 }).map((n) => `${prefix}${n}`);

const structuredDocArb = fc
  .array(
    fc.oneof(
      // Heading (ATX or Setext)
      fc.tuple(tokenGen('HEAD'), fc.constantFrom('# ', '## ', '### ', 'setext1', 'setext2')).map(
        ([tok, style]) => {
          if (style === 'setext1') return { md: `${tok}\n===`, expected: [tok] };
          if (style === 'setext2') return { md: `${tok}\n---`, expected: [tok] };
          return { md: `${style}${tok}`, expected: [tok] };
        },
      ),
      // Paragraph with inline formatting, hard break, balanced-paren link, Unicode/RTL
      fc
        .tuple(
          tokenGen('P'),
          tokenGen('BI'),
          tokenGen('LNK'),
          fc.constantFrom('  \n', '\\\n', '\n'),
          fc.constantFrom('ÄÖÜß', '中文', '\u202eשלום\u202c', 'plain'),
        )
        .map(([p, bi, lnk, br, uni]) => ({
          md: `${p} ***${bi}*** ~~old~~${br}[${lnk}](https://example.org/a_(b)) ${uni}`,
          expected: [p, bi, lnk, uni],
        })),
      // Table with code pipe and labeled wikilink
      fc.tuple(tokenGen('C'), tokenGen('W'), tokenGen('LBL'), tokenGen('EX')).map(
        ([c, w, lbl, ex]) => ({
          md: [
            '| Code | Wiki |',
            '| :--- | ---: |',
            `| \`${c}|pipe\` | [[skill::${w}|${lbl}]] |`,
            `| ${ex} | ok | extra |`,
          ].join('\n'),
          expected: [`${c}|pipe`, lbl, ex],
        }),
      ),
      // Alert callout
      fc
        .tuple(fc.constantFrom('NOTE', 'TIP', 'IMPORTANT', 'WARNING', 'CAUTION'), tokenGen('AL'))
        .map(([kind, tok]) => ({
          md: `> [!${kind}]\n> Alert body **${tok}**`,
          expected: [tok],
        })),
      // Ordered list with indented paragraph and unindented continuation
      fc.tuple(tokenGen('O1'), tokenGen('OP'), tokenGen('O2'), tokenGen('O3')).map(
        ([o1, op, o2, o3]) => ({
          md: `1. ${o1}\n\n   ${op}\n2. ${o2}\n\n${op}mid\n\n3. ${o3}`,
          expected: [o1, op, o2, `${op}mid`, o3],
        }),
      ),
      // Nested list with blockquote and code fence inside item
      fc.tuple(tokenGen('LI'), tokenGen('BQ'), tokenGen('CD'), tokenGen('TK')).map(
        ([li, bq, cd, tk]) => ({
          md: [
            `- ${li}`,
            `  > ${bq}`,
            '  ```sql',
            `  SELECT '${cd}';`,
            '  ```',
            `  - [x] ${tk}`,
            '    - nested',
          ].join('\n'),
          expected: [li, bq, cd, tk],
        }),
      ),
      // Viz fence (SQL body preserved, #| directives stay in code block)
      fc.tuple(tokenGen('VZ')).map(([vz]) => ({
        md: ['```{sql}', '#| label: fig-prop', `SELECT '${vz}'::BARCHART;`, '```'].join('\n'),
        expected: [vz],
      })),
      // Footnote-style text (never dropped)
      fc.tuple(tokenGen('FN')).map(([fn]) => ({
        md: `Ref[^1]\n\n[^1]: ${fn}`,
        expected: [fn],
      })),
    ),
    { minLength: 1, maxLength: 8 },
  )
  .map((sections) => ({
    md: sections.map((s) => s.md).join('\n\n'),
    expected: sections.flatMap((s) => s.expected),
  }));

describe(`markdown property tests (seed=${SEED}, runs=${RUNS})`, () => {
  it('adversarial strings: never throws, deterministic, safe, bounded depth, fast', () => {
    fc.assert(
      fc.property(adversarialArb, (input) => {
        const t0 = performance.now();
        const ast1 = parseMarkdown(input);
        const dt = performance.now() - t0;
        expect(dt).toBeLessThan(50);

        const ast2 = parseMarkdown(input);
        expect(JSON.stringify(ast2)).toBe(JSON.stringify(ast1));
        assertTreeSafetyAndDepth(ast1);
      }),
      { seed: SEED, numRuns: RUNS },
    );
  });

  it('structured markdown: zero lost text, safe, deterministic, bounded depth', () => {
    fc.assert(
      fc.property(structuredDocArb, ({ md, expected }) => {
        const ast = parseMarkdown(md);
        expect(JSON.stringify(parseMarkdown(md))).toBe(JSON.stringify(ast));
        assertTreeSafetyAndDepth(ast);

        const text = collectBlockText(ast);
        for (const tok of expected) {
          expect(text, `lost token ${tok} in:\n${md}`).toContain(tok);
        }
      }),
      { seed: SEED, numRuns: RUNS },
    );
  });

  it('random unicode/control strings: never throws, deterministic, safe', () => {
    const unicodeArb = fc.string({ unit: 'grapheme-composite', minLength: 0, maxLength: 200 });
    fc.assert(
      fc.property(unicodeArb, (s) => {
        const ast = parseMarkdown(s);
        expect(JSON.stringify(parseMarkdown(s))).toBe(JSON.stringify(ast));
        assertTreeSafetyAndDepth(ast);
      }),
      { seed: SEED, numRuns: LARGE_RUNS },
    );
  });

  it('pathological deep nesting stays strictly within depth bounds and preserves text', () => {
    fc.assert(
      fc.property(
        fc.integer({ min: 8, max: 40 }),
        fc.constantFrom('quote', 'list', 'strong', 'em'),
        (depth, kind) => {
          let input = '';
          const sentinel = 'KEEPME';
          if (kind === 'quote') {
            input = '> '.repeat(depth) + sentinel;
          } else if (kind === 'list') {
            input =
              Array.from({ length: depth }, (_, i) => '  '.repeat(i) + `- item${i}`).join('\n') +
              '\n' +
              '  '.repeat(depth) +
              `- ${sentinel}`;
          } else if (kind === 'strong') {
            input = '**'.repeat(depth) + sentinel + '**'.repeat(depth);
          } else {
            input = '*'.repeat(depth) + sentinel + '*'.repeat(depth);
          }
          const ast = parseMarkdown(input);
          assertTreeSafetyAndDepth(ast);
          expect(collectBlockText(ast)).toContain(sentinel);
        },
      ),
      { seed: SEED, numRuns: Math.min(RUNS, 200) },
    );
  });

  it('linear scaling bound across hostile repetition patterns', () => {
    const patterns = [
      (n: number) => '_a '.repeat(n),
      (n: number) => '*a '.repeat(n),
      (n: number) => '[a'.repeat(n),
      (n: number) => '[[a'.repeat(n) + ']]',
      (n: number) => '~~a ~b '.repeat(n),
      (n: number) => '``a `b '.repeat(n),
      (n: number) => '[a](b'.repeat(n) + ')',
      (n: number) => '*a **b '.repeat(n),
      (n: number) => Array.from({ length: n }, (_, i) => '  '.repeat(i % 16) + '- x').join('\n'),
    ];
    for (const make of patterns) {
      const large = make(8000);
      const t0 = performance.now();
      parseMarkdown(large);
      const elapsed = performance.now() - t0;
      expect(elapsed, `large pattern (${large.length} chars) took ${elapsed.toFixed(1)}ms`).toBeLessThan(120);
    }
  });

  it('findWikilinks in markdown-dialect stays linear on hostile [[ runs', () => {
    const hostile = '[[a'.repeat(12000) + ']]';
    const t0 = performance.now();
    const res = findWikilinks(hostile);
    const elapsed = performance.now() - t0;
    expect(elapsed).toBeLessThan(100);
    expect(Array.isArray(res)).toBe(true);
  });
});
