import { expect, fixture, html } from '@open-wc/testing';
import '../../src/components/page-as-ui/page-as-ui';
import type { EscurelPageAsUi } from '../../src/components/page-as-ui/page-as-ui';
import { markdownStyles } from '../../src/components/shared/markdown-view';
import { buildPageModel } from '../../src/shared/page';
import { parseVizFence } from '../../src/shared/markdown';
import type { ExpandResponse, RenderedVizBlock, Skill } from '../../src/shared/types';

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

const safeSvg =
  'data:image/svg+xml;base64,' +
  btoa('<svg xmlns="http://www.w3.org/2000/svg"><text>OK</text></svg>');

describe('markdown visualization accessibility, safety, and responsive CSS', () => {
  it('parses extended viz directives (fig-alt, alt, width, height, theme, include, label, captions)', () => {
    const meta = parseVizFence([
      '#| label: fig-wide',
      '#| fig-cap: "Quarterly revenue"',
      '#| fig-alt: "Bar chart showing revenue growth in Q3"',
      '#| width: 360',
      '#| height: 280',
      '#| theme: dark',
      'SELECT 1::BARCHART;',
    ].join('\n'));
    expect(meta.include).to.equal(true);
    expect(meta.label).to.equal('fig-wide');
    expect(meta.caption).to.equal('Quarterly revenue');
    expect(meta.alt).to.equal('Bar chart showing revenue growth in Q3');
    expect(meta.width).to.equal(360);
    expect(meta.height).to.equal(280);
    expect(meta.theme).to.equal('dark');

    const alias = parseVizFence('#| alt: "Alias alt"\n#| tbl-cap: "Table cap"\nSELECT 1;');
    expect(alias.alt).to.equal('Alias alt');
    expect(alias.caption).to.equal('Table cap');
  });

  it('renders rich alt fallback chain, accessible summary disclosure, truncated badge, and static active_filters pills', async () => {
    const body = [
      '```{sql}',
      '#| label: fig-directive-alt',
      '#| fig-alt: "Directive alt text wins"',
      '#| fig-cap: "Directive caption"',
      'SELECT 1::BARCHART;',
      '```',
      '',
      '```{sql}',
      '#| label: viz-0',
      'SELECT 2::KPI;',
      '```',
      '',
      '```{sql}',
      '#| label: viz-1',
      '#| fig-cap: "Units sold"',
      'SELECT 3::BARCHART;',
      '```',
      '',
      '| Supplier | Lead Time |',
      '| --- | --- |',
      '| Acme | 14 days |',
    ].join('\n');

    const renderedViz: RenderedVizBlock[] = [
      {
        index: 0,
        label: 'fig-directive-alt',
        caption: 'Directive caption',
        kind: 'chart',
        src: safeSvg,
        alt: 'Server alt text',
        text_summary: 'Peak value was 94% in Q3.',
        truncated: true,
        active_filters: [
          { name: 'region', value: 'EMEA' },
          { name: 'window', value: '90d' },
        ],
      },
      {
        index: 1,
        label: 'viz-0',
        kind: 'kpi',
        src: safeSvg,
        alt: 'KPI: On-time delivery 98.2%',
      },
      {
        index: 2,
        label: 'viz-1',
        kind: 'chart',
        src: safeSvg,
        text_summary: '2 rows, max 42 units',
      },
    ];

    const expanded: ExpandResponse = {
      page: { page_id: 'markdown/instances/dashboard/a11y.md', slug: 'a11y', skill: 'dashboard', page_kind: 'instance' },
      frontmatter: { title: 'A11y Dashboard' },
      body,
      blocks: [],
      wikilinks_out: [],
      rendered_viz: renderedViz,
    };

    const el = await fixture<EscurelPageAsUi>(html`<escurel-page-as-ui></escurel-page-as-ui>`);
    el.model = buildPageModel(expanded, skill);
    await el.updateComplete;

    const root = el.shadowRoot!;
    const fig0 = root.querySelector('figure.anofox-viz[data-viz-label="fig-directive-alt"]')!;
    expect(fig0.querySelector('img')?.getAttribute('alt')).to.equal('Directive alt text wins');
    const summaryDisclosure = fig0.querySelector('details.viz-a11y-summary');
    expect(summaryDisclosure).to.exist;
    expect(summaryDisclosure!.querySelector('summary')?.textContent?.trim()).to.include('Data & description');
    expect(summaryDisclosure!.textContent).to.include('Peak value was 94% in Q3.');
    expect(fig0.querySelector('.viz-truncated-badge')?.textContent?.trim()).to.equal('Data truncated');
    const filters = fig0.querySelector('.viz-active-filters');
    expect(filters).to.exist;
    expect(filters!.textContent).to.include('region');
    expect(filters!.textContent).to.include('EMEA');
    expect(filters!.textContent).to.include('window');
    expect(filters!.textContent).to.include('90d');

    const fig1 = root.querySelector('figure.anofox-viz[data-viz-label="viz-0"]')!;
    expect(fig1.querySelector('img')?.getAttribute('alt')).to.equal('KPI: On-time delivery 98.2%');

    const fig2 = root.querySelector('figure.anofox-viz[data-viz-label="viz-1"]')!;
    const alt2 = fig2.querySelector('img')?.getAttribute('alt') ?? '';
    expect(alt2).to.not.equal('viz-1');
    expect(alt2).to.include('Units sold');
    expect(alt2).to.include('2 rows, max 42 units');

    // Ordinary Markdown pipe tables stay native semantic <table>, never SVG <img>.
    const tableWrap = root.querySelector('.md-table-wrap');
    expect(tableWrap).to.exist;
    expect(tableWrap!.querySelector('table thead th')).to.exist;
    expect(tableWrap!.querySelector('img')).to.not.exist;
  });

  it('renders role=alert, categorized error badges, and Retry button emitting refresh when host allows', async () => {
    const body = [
      '```{sql}',
      '#| label: err-timeout',
      'SELECT 1;',
      '```',
      '',
      '```{sql}',
      '#| label: err-sandbox',
      "SELECT * FROM read_csv('/etc/passwd');",
      '```',
      '',
      '```{sql}',
      '#| label: err-safety',
      'SELECT 2;',
      '```',
      '',
      '```{sql}',
      '#| label: err-setup',
      'SELECT 3;',
      '```',
      '',
      '```{sql}',
      '#| label: err-sql',
      'SELECT bad_col;',
      '```',
    ].join('\n');

    const expanded: ExpandResponse = {
      page: { page_id: 'markdown/instances/dashboard/errs.md', slug: 'errs', skill: 'dashboard', page_kind: 'instance' },
      frontmatter: { title: 'Errors' },
      body,
      blocks: [],
      wikilinks_out: [],
      rendered_viz: [
        { index: 0, label: 'err-timeout', kind: 'chart', error: 'Query exceeded 5s', error_code: 'timeout' },
        { index: 1, label: 'err-sandbox', kind: 'chart', error: 'External access disabled', error_code: 'sandbox_blocked' },
        { index: 2, label: 'err-safety', kind: 'chart', error: 'Disallowed XML element', error_code: 'safety_rejected' },
        { index: 3, label: 'err-setup', kind: 'chart', error: 'Setup chunk failed', error_code: 'setup_failed' },
        { index: 4, label: 'err-sql', kind: 'chart', error: 'Column not found', error_code: 'sql_error' },
      ],
    };

    const el = await fixture<EscurelPageAsUi>(html`<escurel-page-as-ui></escurel-page-as-ui>`);
    el.hostCapabilities = ['refresh'];
    el.model = buildPageModel(expanded, skill);
    await el.updateComplete;

    let refreshCount = 0;
    el.addEventListener('escurel-message', (e) => {
      if ((e as CustomEvent<{ type: string }>).detail.type === 'refresh') refreshCount += 1;
    });

    const root = el.shadowRoot!;
    const expectedBadges = [
      ['err-timeout', 'Timed out'],
      ['err-sandbox', 'Blocked by sandbox'],
      ['err-safety', 'Safety check failed'],
      ['err-setup', 'Setup failed'],
      ['err-sql', 'SQL error'],
    ] as const;

    for (const [label, badge] of expectedBadges) {
      const fig = root.querySelector(`figure.anofox-viz-error[data-viz-label="${label}"]`)!;
      expect(fig).to.exist;
      expect(fig.getAttribute('role')).to.equal('alert');
      expect(fig.querySelector('.viz-error-badge')?.textContent?.trim()).to.equal(badge);
    }

    const retryBtn = root.querySelector<HTMLButtonElement>(
      'figure.anofox-viz-error[data-viz-label="err-timeout"] button.viz-retry-btn',
    );
    expect(retryBtn).to.exist;
    retryBtn!.click();
    expect(refreshCount).to.equal(1);

    // When host does not allow refresh, Retry button is hidden.
    el.hostCapabilities = [];
    await el.updateComplete;
    expect(root.querySelector('button.viz-retry-btn')).to.not.exist;
  });

  it('marks pending viz blocks with role=status and aria-busy=true, and strictly rejects unsafe src URIs', async () => {
    const body = [
      '```{sql}',
      '#| label: pending-one',
      'SELECT 1::BARCHART;',
      '```',
      '',
      '```{sql}',
      '#| label: unsafe-html',
      'SELECT 2::BARCHART;',
      '```',
      '',
      '```{sql}',
      '#| label: xss-caption',
      '#| fig-cap: "<img src=x onerror=alert(1)>"',
      'SELECT 3::BARCHART;',
      '```',
    ].join('\n');

    const expanded: ExpandResponse = {
      page: { page_id: 'markdown/instances/dashboard/sec.md', slug: 'sec', skill: 'dashboard', page_kind: 'instance' },
      frontmatter: { title: 'Security' },
      body,
      blocks: [],
      wikilinks_out: [],
      rendered_viz: [
        {
          index: 1,
          label: 'unsafe-html',
          kind: 'chart',
          src: 'data:text/html;base64,' + btoa('<script>alert(1)</script>'),
        },
        {
          index: 2,
          label: 'xss-caption',
          kind: 'chart',
          src: safeSvg,
          alt: '<script>alert(2)</script>',
        },
      ],
    };

    const el = await fixture<EscurelPageAsUi>(html`<escurel-page-as-ui></escurel-page-as-ui>`);
    el.model = buildPageModel(expanded, skill);
    await el.updateComplete;

    const root = el.shadowRoot!;
    const pending = root.querySelector('figure.anofox-viz-pending');
    expect(pending).to.exist;
    expect(pending!.getAttribute('role')).to.equal('status');
    expect(pending!.getAttribute('aria-busy')).to.equal('true');

    // Only the safe SVG data URI becomes an <img>; data:text/html is rejected.
    const imgs = [...root.querySelectorAll('figure.anofox-viz img')];
    expect(imgs).to.have.length(1);
    expect(imgs[0]!.getAttribute('src')).to.equal(safeSvg);
    // Malicious caption stays literal escaped text (zero injected <img> or <script>).
    expect(root.querySelector('script')).to.not.exist;
    expect(root.querySelector('img[src="x"]')).to.not.exist;
    expect(root.querySelector('figure[data-viz-label="xss-caption"] figcaption')?.textContent).to.include('<img src=x onerror=alert(1)>');
  });

  it('includes focus-visible styles, print CSS, and removes max-height: 460px shrinking on stacked phone dashboards', () => {
    const css = markdownStyles.cssText;
    expect(css).to.not.include('max-height: 460px');
    expect(css).to.include('details.viz-sql summary:focus-visible');
    expect(css).to.include('details.viz-a11y-summary summary:focus-visible');
    expect(css).to.include('.viz-retry-btn:focus-visible');
    expect(css).to.include('@media print');
    expect(css).to.include('break-inside: avoid');
    expect(css).to.include('break-inside: auto');
  });
});
