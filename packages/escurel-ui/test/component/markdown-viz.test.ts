import { expect, fixture, html } from '@open-wc/testing';
import '../../src/components/page-as-ui/page-as-ui';
import type { EscurelPageAsUi } from '../../src/components/page-as-ui/page-as-ui';
import { buildPageModel } from '../../src/shared/page';
import type { ExpandResponse, Skill } from '../../src/shared/types';

const skill: Skill = {
  id: 'dashboard',
  description: 'Analytics dashboard',
  required_frontmatter: [],
  optional_frontmatter: [],
  is_event_typed: false,
  visibility: 'public',
  owner_field: null,
  backend: { kind: 'markdown' },
  capabilities: { writable: true, granularity: 'page', search: 'hybrid', supports_crdt: false },
  layer: 'overlay',
  autonomy: 'auto',
};

const safeSvg = 'data:image/svg+xml;base64,' + btoa('<svg xmlns="http://www.w3.org/2000/svg"><text>OK</text></svg>');

describe('page-as-ui anofox-visualization rendering', () => {
  it('renders SVG data URIs, hides include:false setup chunks, rejects unsafe URIs, and surfaces errors', async () => {
    const body = [
      '```{sql}',
      '#| include: false',
      'CREATE TEMP TABLE helper AS SELECT 1 AS x;',
      '```',
      '',
      '```{sql}',
      '#| label: fig-ok',
      '#| fig-cap: "Supplier reliability"',
      "SELECT 'Castings'::XAXIS, 82::BARCHART;",
      '```',
      '',
      '```{sql}',
      '#| label: fig-bad',
      'SELECT * FROM missing_tbl;',
      '```',
      '',
      '```{sql}',
      '#| label: fig-unsafe',
      'SELECT 1::BARCHART;',
      '```',
      '',
      '```sql',
      'SELECT 42 AS plain_sql;',
      '```',
    ].join('\n');

    const expanded: ExpandResponse = {
      page: { page_id: 'markdown/instances/dashboard/q3.md', slug: 'q3', skill: 'dashboard', page_kind: 'instance' },
      frontmatter: { title: 'Q3 Reliability' },
      body,
      blocks: [],
      wikilinks_out: [],
      rendered_viz: [
        { index: 0, label: 'fig-ok', caption: 'Supplier reliability', kind: 'chart', src: safeSvg },
        { index: 1, label: 'fig-bad', kind: 'chart', error: 'Table missing_tbl does not exist' },
        { index: 2, label: 'fig-unsafe', kind: 'chart', src: 'https://evil.example/x.svg' },
      ],
    };

    const el = await fixture<EscurelPageAsUi>(html`<escurel-page-as-ui></escurel-page-as-ui>`);
    el.model = buildPageModel(expanded, skill);
    await el.updateComplete;

    const root = el.shadowRoot!;
    const okFig = root.querySelector('figure.anofox-viz[data-viz-label="fig-ok"]');
    expect(okFig).to.exist;
    const img = okFig!.querySelector('img');
    expect(img).to.exist;
    expect(img!.getAttribute('src')).to.equal(safeSvg);
    expect(okFig!.querySelector('figcaption')?.textContent?.trim()).to.equal('Supplier reliability');

    const errFig = root.querySelector('figure.anofox-viz-error[data-viz-label="fig-bad"]');
    expect(errFig).to.exist;
    expect(errFig!.textContent).to.include('missing_tbl');

    // Unsafe external URL must never become an <img>.
    const allImgs = [...root.querySelectorAll('figure.anofox-viz img')];
    expect(allImgs).to.have.length(1);

    // Setup chunk with include:false must not render a visible figure or code block.
    expect(root.querySelector('.body')?.textContent).to.not.include('CREATE TEMP TABLE helper');

    // Title-only visual report omits empty metadata strip and redundant Properties drawer; no duplicate "Body" header.
    expect(root.querySelector('.report-meta')).to.not.exist;
    expect(root.querySelector('.report-props')).to.not.exist;
    expect(root.querySelector('.report-body')).to.exist;
    expect([...root.querySelectorAll('h2')].map((h) => h.textContent?.trim())).to.not.include('Body');

    // Plain ```sql block stays a normal <pre><code> block.
    expect(root.querySelector('.body > pre > code')?.textContent).to.include('SELECT 42 AS plain_sql');
  });

  it('omits redundant Properties when all fields fit in pills and only lists overflow fields', async () => {
    const compact: ExpandResponse = {
      page: { page_id: 'markdown/instances/dashboard/q3.md', slug: 'q3', skill: 'dashboard', page_kind: 'instance' },
      frontmatter: {
        title: 'Q3 2026 Supplier Reliability & Safety Stock',
        period: 'Q3 2026',
        owner: 'Purchasing Lead',
        tags: ['suppliers', 'lead-time', 'safety-stock', 'castings'],
      },
      body: 'Summary text.',
      blocks: [],
      wikilinks_out: [],
      rendered_viz: [{ index: 0, label: 'fig-ok', kind: 'chart', src: safeSvg }],
    };

    const el = await fixture<EscurelPageAsUi>(html`<escurel-page-as-ui></escurel-page-as-ui>`);
    el.model = buildPageModel(compact, skill);
    await el.updateComplete;

    const root = el.shadowRoot!;
    expect(root.querySelector('.report-meta')).to.exist;
    const pills = [...root.querySelectorAll('.report-meta-pill')].map((p) => p.textContent?.trim());
    expect(pills).to.deep.equal([
      'PeriodQ3 2026',
      'OwnerPurchasing Lead',
      '#suppliers',
      '#lead-time',
      '#safety-stock',
      '#castings',
    ]);
    expect(root.querySelector('.report-props')).to.not.exist;

    const overflow: ExpandResponse = {
      ...compact,
      frontmatter: {
        title: 'Q3 2026 Supplier Reliability & Safety Stock',
        period: 'Q3 2026',
        owner: 'Purchasing Lead',
        tags: ['t1', 't2', 't3', 't4', 't5', 't6', 't7'],
        notes: 'Extra overflow field',
      },
    };
    el.model = buildPageModel(overflow, skill);
    await el.updateComplete;

    const props = root.querySelector('.report-props');
    expect(props).to.exist;
    expect(props!.querySelector('summary')?.textContent?.trim()).to.equal('More properties (2)');
    const fields = [...props!.querySelectorAll('escurel-field')].map((f) => (f as { field?: { name?: string } }).field?.name);
    expect(fields).to.deep.equal(['tags', 'notes']);
  });

  it('scopes flex heading layout to app section headers so Markdown h2 with inline code flows normally', async () => {
    const expanded: ExpandResponse = {
      page: { page_id: 'markdown/instances/dashboard/headings.md', slug: 'headings', skill: 'dashboard', page_kind: 'instance' },
      frontmatter: {
        title: 'Heading Flow',
        summary: 'Summary section header stays flex.',
      },
      body: '## Using `inline_code` inside heading\n\nBody text.',
      blocks: [],
      wikilinks_out: [],
    };

    const el = await fixture<EscurelPageAsUi>(html`<escurel-page-as-ui></escurel-page-as-ui>`);
    el.model = buildPageModel(expanded, skill);
    await el.updateComplete;

    const root = el.shadowRoot!;
    const sectionH2 = root.querySelector('section > h2');
    expect(sectionH2).to.exist;
    expect(getComputedStyle(sectionH2!).display).to.equal('flex');

    const mdH2 = root.querySelector('.body.md h2');
    expect(mdH2).to.exist;
    expect(getComputedStyle(mdH2!).display).to.equal('block');
    expect(mdH2!.querySelector('code')?.textContent).to.equal('inline_code');
  });
});
