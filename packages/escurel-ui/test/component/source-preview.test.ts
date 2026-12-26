import { expect, fixture, html } from '@open-wc/testing';
import '../../src/components/page-as-ui/source-preview';
import '../../src/components/page-as-ui/page-as-ui';
import type { EscurelSourcePreview } from '../../src/components/page-as-ui/source-preview';
import type { EscurelPageAsUi } from '../../src/components/page-as-ui/page-as-ui';
import { renderMarkdown } from '../../src/components/shared/markdown-view';
import { buildPageModel } from '../../src/shared/page';
import type { PreviewModel as PM } from '../../src/shared/preview';
import type { ExpandResponse as ER, Skill as SK } from '../../src/shared/types';

const docSkill: SK = {
  id: 'runbook',
  description: 'Runbook document',
  required_frontmatter: [],
  optional_frontmatter: [],
  is_event_typed: false,
  visibility: 'public',
  owner_field: null,
  backend: { kind: 'document' },
  capabilities: { writable: false, granularity: 'block', search: 'hybrid', supports_crdt: false },
  layer: 'overlay',
  autonomy: 'review',
};

describe('escurel-source-preview markdown stitching and toggle', () => {
  it('defaults markdown documents to Rendered stitched markdown and toggles to raw Chunks (N)', async () => {
    const preview: PM = {
      kind: 'document',
      readOnly: true,
      contentType: 'text/markdown',
      title: 'sla-matrix.md',
      chunks: [
        {
          anchor: 'chunk-0',
          text: '# SLA Matrix\n\n| Tier | Target Response Time |\n| --- | --- |\n| **Gold** | 15 minutes during',
        },
        {
          anchor: 'chunk-1',
          text: '15 minutes during business hours |\n| **Silver** | 4 hours |',
        },
      ],
      total: 2,
      truncated: false,
    };

    const el = await fixture<EscurelSourcePreview>(
      html`<escurel-source-preview .preview=${preview}></escurel-source-preview>`,
    );
    await el.updateComplete;

    const root = el.shadowRoot!;
    // Toggle shows Rendered (pressed) | Chunks (2)
    const buttons = [...root.querySelectorAll('.doc-toggle button')] as HTMLButtonElement[];
    expect(buttons.map((b) => b.textContent?.trim())).to.deep.equal(['Rendered', 'Chunks (2)']);
    expect(buttons[0]?.getAttribute('aria-pressed')).to.equal('true');
    expect(buttons[1]?.getAttribute('aria-pressed')).to.equal('false');

    // Rendered view stitches split pipe table into a single clean table with no mid-row fragment.
    const table = root.querySelector('.md .md-table-wrap table');
    expect(table).to.exist;
    const rows = [...table!.querySelectorAll('tbody tr')];
    expect(rows).to.have.length(2);
    expect(rows[0]?.querySelector('td strong')?.textContent).to.equal('Gold');
    expect(rows[0]?.querySelectorAll('td')[1]?.textContent?.trim()).to.equal(
      '15 minutes during business hours',
    );
    expect(rows[1]?.querySelector('td strong')?.textContent).to.equal('Silver');
    expect(root.querySelectorAll('.chunk')).to.have.length(0);

    // Clicking Chunks (2) reveals raw chunk elements with preserved data-anchor attributes.
    buttons[1]!.click();
    await el.updateComplete;
    expect(buttons[1]?.getAttribute('aria-pressed')).to.equal('true');
    const chunks = [...root.querySelectorAll('.chunk')];
    expect(chunks).to.have.length(2);
    expect(chunks[0]?.getAttribute('data-anchor')).to.equal('chunk-0');
    expect(chunks[1]?.getAttribute('data-anchor')).to.equal('chunk-1');
    expect(root.querySelector('.md-table-wrap')).to.not.exist;
  });

  it('keeps raw chunk rendering with no toggle for non-markdown documents', async () => {
    const preview: PM = {
      kind: 'document',
      readOnly: true,
      contentType: 'application/pdf',
      title: 'contract.pdf',
      chunks: [
        { anchor: 'p1', text: '| not | a table |' },
        { anchor: 'p2', text: 'Second PDF chunk.' },
      ],
      total: 2,
      truncated: false,
    };

    const el = await fixture<EscurelSourcePreview>(
      html`<escurel-source-preview .preview=${preview}></escurel-source-preview>`,
    );
    await el.updateComplete;

    const root = el.shadowRoot!;
    expect(root.querySelector('.doc-toggle')).to.not.exist;
    const chunks = [...root.querySelectorAll('.chunk')];
    expect(chunks).to.have.length(2);
    expect(chunks[0]?.getAttribute('data-anchor')).to.equal('p1');
    expect(chunks[1]?.getAttribute('data-anchor')).to.equal('p2');
  });

  it('passes contentType and title from page-as-ui to escurel-source-preview', async () => {
    const expanded: ER = {
      page: {
        page_id: 'documents/instances/runbook/deploy.md',
        slug: 'deploy',
        skill: 'runbook',
        page_kind: 'instance',
      },
      frontmatter: {
        content_type: 'text/markdown',
        title: 'deploy.md',
      },
      body: '',
      blocks: [
        { anchor: 'b0', content: '~~deprecated~~ **active**\n\n- [x] Verify staging\n- [ ] Deploy prod' },
      ],
      wikilinks_out: [],
    };
    const el = await fixture<EscurelPageAsUi>(html`<escurel-page-as-ui></escurel-page-as-ui>`);
    el.model = buildPageModel(expanded, docSkill);
    await el.updateComplete;

    const sp = el.shadowRoot!.querySelector('escurel-source-preview') as EscurelSourcePreview;
    expect(sp).to.exist;
    expect(sp.contentType).to.equal('text/markdown');
    expect(sp.title).to.equal('deploy.md');
    await sp.updateComplete;

    const spRoot = sp.shadowRoot!;
    expect(spRoot.querySelector('.md del')?.textContent).to.equal('deprecated');
    const checks = [...spRoot.querySelectorAll('.md input[type="checkbox"]')] as HTMLInputElement[];
    expect(checks).to.have.length(2);
    expect(checks[0]?.disabled).to.equal(true);
    expect(checks[0]?.checked).to.equal(true);
    expect(checks[1]?.checked).to.equal(false);
  });

  it('renders alerts, code language pills, nested lists, and escapes raw HTML safely', async () => {
    const md = [
      '> [!NOTE]',
      '> Read carefully.',
      '',
      '> [!CAUTION]',
      '> Danger zone.',
      '',
      '```sql',
      'SELECT 1;',
      '```',
      '',
      '- Top',
      '  - Nested',
      '',
      '<script>window.__xss = true;</script>',
    ].join('\n');

    const el = await fixture<HTMLElement>(html`<div class="md">${renderMarkdown(md)}</div>`);
    expect(el.querySelector('.md-alert-note')?.textContent).to.include('Read carefully.');
    expect(el.querySelector('.md-alert-caution')?.textContent).to.include('Danger zone.');
    expect(el.querySelector('pre.has-lang .code-lang')?.textContent?.trim()).to.equal('sql');
    expect(el.querySelector('pre.has-lang > code')?.textContent).to.equal('SELECT 1;');
    expect(el.querySelector('ul > li > ul > li')?.textContent?.trim()).to.equal('Nested');
    expect(el.querySelector('script')).to.not.exist;
    expect(el.textContent).to.include('<script>window.__xss = true;</script>');
  });
});
