import { expect } from '@open-wc/testing';
import { render } from 'lit';
import * as fc from 'fast-check';
import { renderMarkdown } from '../../src/components/shared/markdown-view';

const SAFE_SVG_DATA_URI = /^data:image\/svg\+xml;base64,[A-Za-z0-9+/=]+$/;
const SAFE_HREF = /^(?:https?:\/\/|mailto:)\S+$/i;

function mount(src: string): HTMLElement {
  const host = document.createElement('div');
  document.body.appendChild(host);
  render(renderMarkdown(src), host);
  return host;
}

function assertDomSafe(root: HTMLElement): void {
  expect(root.querySelector('script')).to.equal(null);
  expect(root.querySelector('iframe')).to.equal(null);
  expect(root.querySelector('object')).to.equal(null);
  expect(root.querySelector('embed')).to.equal(null);

  for (const el of Array.from(root.querySelectorAll('*'))) {
    for (const attr of Array.from(el.attributes)) {
      expect(attr.name.toLowerCase().startsWith('on'), `event attr ${attr.name}`).to.equal(false);
    }
  }
  for (const a of Array.from(root.querySelectorAll('a'))) {
    const href = a.getAttribute('href') ?? '';
    expect(SAFE_HREF.test(href), `unsafe href: ${href}`).to.equal(true);
  }
  for (const img of Array.from(root.querySelectorAll('img'))) {
    const src = img.getAttribute('src') ?? '';
    expect(SAFE_SVG_DATA_URI.test(src), `unsafe img src: ${src}`).to.equal(true);
  }
}

describe('renderMarkdown DOM invariants & property checks', () => {
  const hostPool: HTMLElement[] = [];

  afterEach(() => {
    while (hostPool.length > 0) hostPool.pop()?.remove();
  });

  it('renders B1–B6 fixes into semantic, safe DOM elements', () => {
    const md = [
      'Title One',
      '===',
      '',
      'Subtitle Two',
      '---',
      '',
      'Line one  ',
      'line two and ***bold it*** with [doc](https://example.org/a_(b)).',
      '',
      '| Code | Link |',
      '|---|---|',
      '| `x|y` | [[supplier::acme|Acme]] |',
      '',
      '1. First',
      '',
      '   Indented paragraph',
      '2. Second',
      '',
      'Unindented break',
      '',
      '3. Third',
      '',
      '- Parent',
      '  > Nested quote',
      '  ```sql',
      '  SELECT 1;',
      '  ```',
    ].join('\n');

    const host = mount(md);
    hostPool.push(host);
    assertDomSafe(host);

    expect(host.querySelector('h1')?.textContent).to.equal('Title One');
    expect(host.querySelector('h2')?.textContent).to.equal('Subtitle Two');
    expect(host.querySelector('br')).to.not.equal(null);
    expect(host.querySelector('em strong')?.textContent).to.equal('bold it');
    expect(host.querySelector('a')?.getAttribute('href')).to.equal('https://example.org/a_(b)');
    expect(host.querySelector('td code')?.textContent).to.equal('x|y');
    expect(host.querySelector('td button.wikilink')?.textContent?.trim()).to.equal('Acme');
    const ols = Array.from(host.querySelectorAll('ol'));
    expect(ols).to.have.length(2);
    expect(ols[1]!.getAttribute('start')).to.equal('3');
    expect(host.querySelector('li blockquote')?.textContent?.trim()).to.equal('Nested quote');
    expect(host.querySelector('li pre code')?.textContent).to.equal('SELECT 1;');

    const zeroHost = mount('0. Zero item\n1. One item');
    hostPool.push(zeroHost);
    expect(zeroHost.querySelector('ol')?.getAttribute('start')).to.equal('0');

    const deepHost = mount(
      Array.from({ length: 10 }, (_, i) => '  '.repeat(i) + `- Level ${i}`).join('\n'),
    );
    hostPool.push(deepHost);
    assertDomSafe(deepHost);
    const deepBrs = deepHost.querySelectorAll('br');
    expect(deepBrs.length).to.be.greaterThanOrEqual(2);
    expect(deepHost.textContent).to.contain('Level 7');
    expect(deepHost.textContent).to.contain('Level 9');

    const imgHost = mount(
      '![](https://example.org/pic.png) ![](assets/fig.png) ![](javascript:alert(1)) ![]()',
    );
    hostPool.push(imgHost);
    assertDomSafe(imgHost);
    expect(imgHost.querySelectorAll('img')).to.have.length(0);
    const links = Array.from(imgHost.querySelectorAll('a'));
    expect(links).to.have.length(1);
    expect(links[0]!.getAttribute('href')).to.equal('https://example.org/pic.png');
    expect(imgHost.textContent).to.contain('[image: assets/fig.png]');
    expect(imgHost.textContent).to.contain('![](javascript:alert(1))');
    expect(imgHost.textContent).to.contain('[image]');
  });

  it('satisfies safety and determinism across fast-check fuzz inputs', () => {
    const atoms = [
      'word ',
      'ÄÖÜß😀',
      '\u202eRTL',
      '*',
      '**',
      '***',
      '_',
      '~~',
      '`',
      '[[p::q|lbl]]',
      '[x](https://example.org/a_(b))',
      '[bad](javascript:alert(1))',
      '<script>window.__xss=1</script>',
      '<img src="https://evil.example/p.png" onerror="window.__xss=2">',
      '| `a|b` | [[s::i|t]] |\n',
      '|---|---|\n',
      '  \n',
      '\n\n',
      '- ',
      '1. ',
      '> [!NOTE]\n',
      '===\n',
    ];
    const arb = fc
      .array(fc.constantFrom(...atoms), { minLength: 1, maxLength: 30 })
      .map((p) => p.join(''));

    fc.assert(
      fc.property(arb, (s) => {
        const h1 = mount(s);
        const h2 = mount(s);
        hostPool.push(h1, h2);
        assertDomSafe(h1);
        expect(h1.innerHTML).to.equal(h2.innerHTML);
        expect((window as unknown as { __xss?: number }).__xss).to.equal(undefined);
        h1.remove();
        h2.remove();
      }),
      { seed: 20261229, numRuns: 150 },
    );
  });
});
