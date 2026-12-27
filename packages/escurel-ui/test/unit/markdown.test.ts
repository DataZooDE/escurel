import { describe, expect, it } from 'vitest';
import { parseInline, parseMarkdown, type AlertVariant, type Block } from '../../src/shared/markdown';

describe('markdown parser extensions', () => {
  it('parses inline strikethrough ~~text~~ with nested inline formatting', () => {
    expect(parseInline('Keep ~~old **bold** text~~ now')).toEqual([
      { t: 'text', v: 'Keep ' },
      {
        t: 'del',
        c: [
          { t: 'text', v: 'old ' },
          { t: 'strong', c: [{ t: 'text', v: 'bold' }] },
          { t: 'text', v: ' text' },
        ],
      },
      { t: 'text', v: ' now' },
    ]);
    // Escaped tilde remains literal text.
    expect(parseInline('\\~~not struck~~')).toEqual([{ t: 'text', v: '~~not struck~~' }]);
  });

  it('parses task list items with unchecked and checked states', () => {
    const blocks = parseMarkdown(
      ['- [ ] Draft spec', '- [x] Review PR', '- [X] Ship release', '- Plain item'].join('\n'),
    );
    expect(blocks).toHaveLength(1);
    const list = blocks[0]!;
    expect(list.t).toBe('ul');
    if (list.t !== 'ul') throw new Error('expected ul');
    expect(list.checked).toEqual([false, true, true, undefined]);
    expect(list.items).toEqual([
      [{ t: 'text', v: 'Draft spec' }],
      [{ t: 'text', v: 'Review PR' }],
      [{ t: 'text', v: 'Ship release' }],
      [{ t: 'text', v: 'Plain item' }],
    ]);
  });

  it('parses nested indented lists recursively', () => {
    const md = [
      '- Parent one',
      '  - Child A',
      '  - Child B',
      '    1. Grandchild 1',
      '    2. Grandchild 2',
      '- Parent two',
    ].join('\n');
    const blocks = parseMarkdown(md);
    expect(blocks).toHaveLength(1);
    const root = blocks[0]!;
    if (root.t !== 'ul') throw new Error('expected ul');
    expect(root.items).toEqual([
      [{ t: 'text', v: 'Parent one' }],
      [{ t: 'text', v: 'Parent two' }],
    ]);
    const sub0 = root.sub?.[0];
    expect(sub0).toHaveLength(1);
    const childList = sub0?.[0]!;
    if (childList.t !== 'ul') throw new Error('expected nested ul');
    expect(childList.items).toEqual([
      [{ t: 'text', v: 'Child A' }],
      [{ t: 'text', v: 'Child B' }],
    ]);
    const grandList = childList.sub?.[1]?.[0];
    expect(grandList?.t).toBe('ol');
    if (grandList?.t === 'ol') {
      expect(grandList.items).toEqual([
        [{ t: 'text', v: 'Grandchild 1' }],
        [{ t: 'text', v: 'Grandchild 2' }],
      ]);
    }
  });

  it('preserves language tags on fenced code blocks', () => {
    const blocks = parseMarkdown('```typescript\nconst x = 1;\n```');
    expect(blocks).toEqual([{ t: 'code', lang: 'typescript', v: 'const x = 1;' }]);
  });

  it('parses all five GitHub-style alert callout variants', () => {
    const variants: AlertVariant[] = ['note', 'tip', 'important', 'warning', 'caution'];
    for (const v of variants) {
      const md = `> [!${v.toUpperCase()}]\n> Helpful **${v}** body.`;
      const blocks = parseMarkdown(md);
      expect(blocks).toHaveLength(1);
      const b = blocks[0] as Extract<Block, { t: 'alert' }>;
      expect(b.t).toBe('alert');
      expect(b.variant).toBe(v);
      expect(b.c).toEqual([
        {
          t: 'p',
          c: [
            { t: 'text', v: 'Helpful ' },
            { t: 'strong', c: [{ t: 'text', v: v }] },
            { t: 'text', v: ' body.' },
          ],
        },
      ]);
    }
  });

  it('keeps normal blockquotes as quote blocks and supports inline alert text', () => {
    const q = parseMarkdown('> Just a quote.');
    expect(q[0]?.t).toBe('quote');

    const inlineAlert = parseMarkdown('> [!WARNING] Watch out!');
    expect(inlineAlert[0]).toEqual({
      t: 'alert',
      variant: 'warning',
      c: [{ t: 'p', c: [{ t: 'text', v: 'Watch out!' }] }],
    });
  });

  it('parses pipe tables with alignment and bold cell content', () => {
    const md = [
      '| Name | Count |',
      '| :--- | ---: |',
      '| **Widget** | 42 |',
    ].join('\n');
    const blocks = parseMarkdown(md);
    expect(blocks).toEqual([
      {
        t: 'table',
        align: ['left', 'right'],
        head: [[{ t: 'text', v: 'Name' }], [{ t: 'text', v: 'Count' }]],
        rows: [[[{ t: 'strong', c: [{ t: 'text', v: 'Widget' }] }], [{ t: 'text', v: '42' }]]],
      },
    ]);
  });

  it('keeps raw HTML escaped as literal text', () => {
    const blocks = parseMarkdown('<script>alert(1)</script> and <img src=x onerror=alert(1)>');
    expect(blocks).toEqual([
      {
        t: 'p',
        c: [{ t: 'text', v: '<script>alert(1)</script> and <img src=x onerror=alert(1)>' }],
      },
    ]);
  });
});
