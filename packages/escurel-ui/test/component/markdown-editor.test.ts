import { expect, fixture, html } from '@open-wc/testing';
import '../../src/components/shared/markdown-editor';
import type { EscurelMarkdownEditor } from '../../src/components/shared/markdown-editor';

describe('escurel-markdown-editor', () => {
  it('mounts CodeMirror inside Shadow DOM, syncs value, and emits escurel-change on edit', async () => {
    const el = await fixture<EscurelMarkdownEditor>(html`
      <escurel-markdown-editor
        .value=${'---\ntitle: Hello\n---\nBody text'}
      ></escurel-markdown-editor>
    `);
    await el.updateComplete;

    const cmEditor = el.shadowRoot!.querySelector('.cm-editor');
    expect(cmEditor).to.exist;
    expect(el.getEditorText()).to.equal('---\ntitle: Hello\n---\nBody text');

    let latestChange = '';
    el.addEventListener('escurel-change', (e) => {
      latestChange = (e as CustomEvent<{ value: string }>).detail.value;
    });

    el.setEditorText('# Updated\n\nNew content');
    await el.updateComplete;

    expect(latestChange).to.equal('# Updated\n\nNew content');
    expect(el.value).to.equal('# Updated\n\nNew content');
  });

  it('emits escurel-save on Cmd/Ctrl+S inside CodeMirror', async () => {
    const el = await fixture<EscurelMarkdownEditor>(html`
      <escurel-markdown-editor .value=${'Save me'}></escurel-markdown-editor>
    `);
    await el.updateComplete;

    let saved = 0;
    el.addEventListener('escurel-save', () => {
      saved += 1;
    });

    const content = el.shadowRoot!.querySelector<HTMLElement>('.cm-content')!;
    content.dispatchEvent(
      new KeyboardEvent('keydown', { key: 's', ctrlKey: true, bubbles: true, cancelable: true }),
    );
    await el.updateComplete;

    expect(saved).to.equal(1);
  });

  it('applies toolbar formatting actions to the document', async () => {
    const el = await fixture<EscurelMarkdownEditor>(html`
      <escurel-markdown-editor .value=${'hello'}></escurel-markdown-editor>
    `);
    await el.updateComplete;

    const boldBtn = el.shadowRoot!.querySelector<HTMLButtonElement>('button[data-action="bold"]')!;
    boldBtn.click();
    await el.updateComplete;
    expect(el.value).to.include('**');

    const vizBtn = el.shadowRoot!.querySelector<HTMLButtonElement>('button[data-action="viz"]')!;
    vizBtn.click();
    await el.updateComplete;
    expect(el.value).to.include('```{sql}');
    expect(el.value).to.include('#| label:');

    const wikiBtn = el.shadowRoot!.querySelector<HTMLButtonElement>('button[data-action="wikilink"]')!;
    wikiBtn.click();
    await el.updateComplete;
    expect(el.value).to.include('[[');
    expect(el.value).to.include(']]');

    const tableBtn = el.shadowRoot!.querySelector<HTMLButtonElement>('button[data-action="table"]')!;
    tableBtn.click();
    await el.updateComplete;
    expect(el.value).to.include('| --- |');
  });

  it('switches between Source, Split, and Preview modes and defaults based on container width', async () => {
    const narrowWrap = await fixture<HTMLDivElement>(html`
      <div style="width: 640px; height: 480px;">
        <escurel-markdown-editor
          .value=${'---\ntitle: Spec\nstatus: draft\n---\n# Heading\n\nParagraph'}
        ></escurel-markdown-editor>
      </div>
    `);
    const narrowEl = narrowWrap.querySelector<EscurelMarkdownEditor>('escurel-markdown-editor')!;
    await narrowEl.updateComplete;
    await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
    expect(narrowEl.mode).to.equal('source');

    // Toggle to Preview
    const previewBtn = narrowEl.shadowRoot!.querySelector<HTMLButtonElement>('button[data-view="preview"]')!;
    previewBtn.click();
    await narrowEl.updateComplete;
    expect(narrowEl.mode).to.equal('preview');
    expect(narrowEl.shadowRoot!.querySelector('.preview-fm-strip')?.textContent).to.include('title');
    expect(narrowEl.shadowRoot!.querySelector('.preview-body h1')?.textContent).to.equal('Heading');

    // Toggle to Split
    const splitBtn = narrowEl.shadowRoot!.querySelector<HTMLButtonElement>('button[data-view="split"]')!;
    splitBtn.click();
    await narrowEl.updateComplete;
    expect(narrowEl.mode).to.equal('split');
    expect(narrowEl.shadowRoot!.querySelector('.cm-editor')).to.exist;
    expect(narrowEl.shadowRoot!.querySelector('.preview-pane')).to.exist;

    const wideWrap = await fixture<HTMLDivElement>(html`
      <div style="width: 1200px; height: 480px;">
        <escurel-markdown-editor .value=${'# Wide'}></escurel-markdown-editor>
      </div>
    `);
    const wideEl = wideWrap.querySelector<EscurelMarkdownEditor>('escurel-markdown-editor')!;
    await wideEl.updateComplete;
    await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
    expect(wideEl.mode).to.equal('split');
  });

  it('hides mode segmented control when hidePreviewToggle is true', async () => {
    const el = await fixture<EscurelMarkdownEditor>(html`
      <escurel-markdown-editor .value=${'# Inline'} .hidePreviewToggle=${true}></escurel-markdown-editor>
    `);
    await el.updateComplete;
    expect(el.mode).to.equal('source');
    expect(el.shadowRoot!.querySelector('.mode-segmented')).to.not.exist;
  });

  it('renders supplied renderedViz blocks inside split/preview panes instead of pending placeholder', async () => {
    const safeSvg =
      'data:image/svg+xml;base64,' +
      btoa('<svg xmlns="http://www.w3.org/2000/svg"><text>Chart</text></svg>');
    const doc = [
      '---',
      'title: Sales',
      '---',
      '```{sql}',
      '#| label: fig-sales',
      '#| fig-cap: "Monthly sales"',
      "SELECT 'Jan'::XAXIS, 10::BARCHART;",
      '```',
    ].join('\n');

    const el = await fixture<EscurelMarkdownEditor>(html`
      <escurel-markdown-editor
        .value=${doc}
        .renderedViz=${[
          {
            index: 0,
            label: 'fig-sales',
            caption: 'Monthly sales',
            kind: 'chart',
            src: safeSvg,
            alt: 'Bar chart of monthly sales',
          },
        ]}
      ></escurel-markdown-editor>
    `);
    await el.updateComplete;
    el.shadowRoot!.querySelector<HTMLButtonElement>('button[data-view="preview"]')!.click();
    await el.updateComplete;

    const img = el.shadowRoot!.querySelector('figure.anofox-viz[data-viz-label="fig-sales"] img');
    expect(img).to.exist;
    expect(img!.getAttribute('src')).to.equal(safeSvg);
    expect(el.shadowRoot!.querySelector('figure.anofox-viz-pending')).to.not.exist;
  });
});
