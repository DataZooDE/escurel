import { describe, expect, it } from 'vitest';
import { isMarkdownDocument, stitchDocumentChunks } from '../../src/shared/chunkStitch';
import { buildPreview } from '../../src/shared/preview';
import type { ExpandResponse } from '../../src/shared/types';

describe('isMarkdownDocument', () => {
  it('detects markdown MIME types case-insensitively and ignores charset params', () => {
    expect(isMarkdownDocument({ contentType: 'text/markdown' })).toBe(true);
    expect(isMarkdownDocument({ contentType: 'TEXT/MARKDOWN; charset=utf-8' })).toBe(true);
    expect(isMarkdownDocument({ contentType: 'text/x-markdown' })).toBe(true);
    expect(isMarkdownDocument({ contentType: ' Text/X-Markdown ; charset=UTF-8 ' })).toBe(true);
    expect(isMarkdownDocument({ contentType: 'application/pdf' })).toBe(false);
    expect(isMarkdownDocument({ contentType: 'text/plain' })).toBe(false);
  });

  it('detects .md and .markdown extensions in title or resource, stripping query/fragment', () => {
    expect(isMarkdownDocument({ title: 'Runbook.md' })).toBe(true);
    expect(isMarkdownDocument({ title: 'architecture.MARKDOWN' })).toBe(true);
    expect(isMarkdownDocument({ resource: 'https://example.com/docs/guide.md?raw=1#intro' })).toBe(true);
    expect(isMarkdownDocument({ resource: 'file:///repo/README.markdown#top' })).toBe(true);
    expect(isMarkdownDocument({ title: 'guide.md.txt' })).toBe(false);
    expect(isMarkdownDocument({ title: 'markdown-notes.pdf' })).toBe(false);
    expect(isMarkdownDocument({ resource: 'https://example.com/docs/report.pdf?ext=.md' })).toBe(false);
    expect(isMarkdownDocument({})).toBe(false);
  });
});

describe('stitchDocumentChunks', () => {
  it('returns empty string for empty or whitespace-only chunks', () => {
    expect(stitchDocumentChunks([])).toBe('');
    expect(
      stitchDocumentChunks([
        { anchor: 'c0', text: '' },
        { anchor: 'c1', text: '   \n\t  ' },
      ]),
    ).toBe('');
  });

  it('skips empty chunks amidst real chunks', () => {
    const out = stitchDocumentChunks([
      { anchor: 'c0', text: '' },
      { anchor: 'c1', text: 'Hello world.' },
      { anchor: 'c2', text: '   ' },
      { anchor: 'c3', text: 'Second paragraph.' },
    ]);
    expect(out).toBe('Hello world.\n\nSecond paragraph.');
  });

  it('removes exact mid-table-row overlap across adjacent chunks', () => {
    const out = stitchDocumentChunks([
      {
        anchor: 'c0',
        text: '| Service | Owner | Status |\n| --- | --- | --- |\n| Billing API | Platform Core Team',
      },
      {
        anchor: 'c1',
        text: 'Platform Core Team | Healthy |\n| Search Index | Data Infra | Degraded |',
      },
    ]);
    expect(out).toBe(
      '| Service | Owner | Status |\n| --- | --- | --- |\n| Billing API | Platform Core Team | Healthy |\n| Search Index | Data Infra | Degraded |',
    );
  });

  it('removes exact paragraph boundary overlap', () => {
    const out = stitchDocumentChunks([
      {
        anchor: 'c0',
        text: 'First paragraph completes here.\n\nSecond paragraph begins with context',
      },
      {
        anchor: 'c1',
        text: 'Second paragraph begins with context and finishes cleanly.',
      },
    ]);
    expect(out).toBe(
      'First paragraph completes here.\n\nSecond paragraph begins with context and finishes cleanly.',
    );
  });

  it('removes short line-boundary overlap without corrupting words', () => {
    const out = stitchDocumentChunks([
      { anchor: 'c0', text: 'Alpha\n| 1 | 2 |' },
      { anchor: 'c1', text: '| 1 | 2 |\n| 3 | 4 |' },
    ]);
    expect(out).toBe('Alpha\n| 1 | 2 |\n| 3 | 4 |');
  });

  it('ignores short mid-word overlaps to avoid corrupting words', () => {
    const out = stitchDocumentChunks([
      { anchor: 'c0', text: 'The quick brown fox' },
      { anchor: 'c1', text: 'xylene is a solvent.' },
    ]);
    expect(out).toBe('The quick brown fox\n\nxylene is a solvent.');

    const pipeOut = stitchDocumentChunks([
      { anchor: 'c0', text: 'Column ends with value' },
      { anchor: 'c1', text: 'value added next.' },
    ]);
    expect(pipeOut).toBe('Column ends with value\n\nvalue added next.');
  });

  it('joins non-overlapping pipe table rows with single newline', () => {
    const out = stitchDocumentChunks([
      { anchor: 'c0', text: '| A | B |\n| --- | --- |\n| 1 | foo |' },
      { anchor: 'c1', text: '| 2 | bar |' },
    ]);
    expect(out).toBe('| A | B |\n| --- | --- |\n| 1 | foo |\n| 2 | bar |');
  });

  it('handles a trailing newline before a repeated line overlap', () => {
    const out = stitchDocumentChunks([
      { anchor: 'c0', text: 'Header\n| 1 | 2 |\n' },
      { anchor: 'c1', text: '| 1 | 2 |\n| 3 | 4 |' },
    ]);
    expect(out).toBe('Header\n| 1 | 2 |\n| 3 | 4 |');
  });

  it('drops fully duplicated chunk content within the overlap window', () => {
    const repeated = 'Repeated section with enough characters to match.';
    const out = stitchDocumentChunks([
      { anchor: 'c0', text: `Intro.\n\n${repeated}` },
      { anchor: 'c1', text: repeated },
    ]);
    expect(out).toBe(`Intro.\n\n${repeated}`);
  });
});

describe('buildPreview document metadata', () => {
  it('populates contentType and title from frontmatter and falls back to page_id', () => {
    const base: ExpandResponse = {
      page: {
        page_id: 'documents/instances/spec/api-guide.md',
        slug: 'api-guide',
        skill: 'spec',
        page_kind: 'instance',
      },
      frontmatter: {
        mime_type: 'text/markdown',
        original_filename: 'api-guide.md',
      },
      body: '',
      blocks: [{ anchor: 'c0', content: '# Guide' }],
      wikilinks_out: [],
    };
    const p1 = buildPreview(base, 'document');
    expect(p1).toMatchObject({
      kind: 'document',
      contentType: 'text/markdown',
      title: 'api-guide.md',
    });

    const p2 = buildPreview(
      {
        ...base,
        frontmatter: { content_type: 'text/x-markdown' },
      },
      'document',
    );
    expect(p2).toMatchObject({
      kind: 'document',
      contentType: 'text/x-markdown',
      title: 'documents/instances/spec/api-guide.md',
    });

    const p3 = buildPreview(
      {
        ...base,
        frontmatter: { mime: 'text/markdown', title: 'Custom Title', filename: 'ignored.md' },
      },
      'document',
    );
    expect(p3).toMatchObject({
      kind: 'document',
      contentType: 'text/markdown',
      title: 'Custom Title',
    });
  });
});
