import { LitElement, css, html, nothing, type PropertyValues } from 'lit';
import { isMarkdownDocument, stitchDocumentChunks } from '../../shared/chunkStitch';
import type { PreviewModel } from '../../shared/preview';
import { markdownStyles, renderMarkdown } from '../shared/markdown-view';
import { theme } from '../../theme/theme.css';

const isNumeric = (v: string): boolean => /^-?\d+([.,]\d+)?$/.test(v);
const isHttp = (s: string | undefined): s is string => !!s && /^https?:\/\/\S+$/i.test(s);

/**
 * What the source system holds for a page whose data is not markdown: SQL rows, live API fields or
 * document chunks, always read-only. Every value is plain text (no markup); a source that failed is an
 * alert, not an empty table. The `open-original` event asks the host for a document's original file.
 */
export class EscurelSourcePreview extends LitElement {
  static properties = {
    preview: { attribute: false },
    resource: {},
    contentType: { attribute: false },
    title: { attribute: false },
    docView: { state: true },
  };
  static styles = [
    theme,
    markdownStyles,
    css`
      :host {
        display: block;
      }
      header {
        display: flex;
        align-items: baseline;
        gap: 8px;
        flex-wrap: wrap;
        margin-bottom: 6px;
      }
      .badge {
        border: 1px solid var(--escurel-border);
        border-radius: 9px;
        padding: 0 8px;
        font-size: 0.85em;
        color: var(--escurel-muted);
      }
      .source,
      .resource {
        color: var(--escurel-muted);
        font-size: 0.9em;
      }
      .scroll {
        overflow-x: auto;
      }
      table {
        border-collapse: collapse;
        min-width: 40%;
      }
      th,
      td {
        border: 1px solid var(--escurel-border);
        padding: 3px 8px;
        text-align: left;
        white-space: nowrap;
      }
      td.num {
        text-align: right;
        font-variant-numeric: tabular-nums;
      }
      th {
        background: var(--vscode-editor-inactiveSelectionBackground, transparent);
        font-weight: 600;
      }
      /* The first column (the row's key) stays in view while the rest scrolls sideways. */
      th:first-child,
      td:first-child {
        position: sticky;
        left: 0;
        background: var(--vscode-editor-background);
        box-shadow: 1px 0 0 var(--escurel-border);
      }
      th:first-child {
        background: var(
          --vscode-editor-inactiveSelectionBackground,
          var(--vscode-editor-background)
        );
      }
      .badge .lock {
        vertical-align: -1px;
        margin-right: 3px;
      }
      dl {
        display: grid;
        grid-template-columns: minmax(120px, 200px) 1fr;
        gap: 4px 12px;
        margin: 0;
      }
      dt {
        color: var(--escurel-muted);
      }
      dd {
        margin: 0;
        white-space: pre-wrap;
        overflow-wrap: anywhere;
      }
      .doc-toolbar {
        display: flex;
        align-items: center;
        justify-content: flex-end;
        margin-bottom: 8px;
      }
      .doc-toggle {
        display: inline-flex;
        border: 1px solid var(--escurel-border);
        border-radius: 4px;
        overflow: hidden;
      }
      .doc-toggle button {
        border: 0;
        border-radius: 0;
        padding: 2px 10px;
        font-size: 0.85em;
        color: var(--escurel-muted);
        background: transparent;
      }
      .doc-toggle button + button {
        border-left: 1px solid var(--escurel-border);
      }
      .doc-toggle button[aria-pressed='true'] {
        background: var(--vscode-button-secondaryBackground, var(--vscode-editorWidget-background, #F1F5F9));
        color: var(--vscode-foreground, #0F172A);
        font-weight: 600;
      }
      .doc-rendered {
        border: 1px solid var(--escurel-border);
        border-radius: 4px;
        padding: 12px 14px;
      }
      .chunk {
        border-left: 2px solid var(--escurel-border);
        padding: 2px 10px;
        margin: 6px 0;
        white-space: pre-wrap;
      }
      .note,
      .empty {
        color: var(--escurel-muted);
        margin: 6px 0 0;
      }
      [role='alert'] {
        border: 1px solid var(--vscode-editorWarning-foreground);
        padding: 6px 10px;
      }
    `,
  ];

  preview?: PreviewModel;
  resource?: string;
  contentType?: string;
  override title = '';
  private docView: 'rendered' | 'chunks' = 'rendered';

  override updated(changed: PropertyValues): void {
    super.updated(changed);
    if (changed.has('preview')) {
      this.docView = 'rendered';
    }
  }

  private openOriginal(): void {
    this.dispatchEvent(new CustomEvent('open-original', { bubbles: true, composed: true }));
  }

  private head(source: string) {
    if (!source && !this.resource) return nothing;
    return html`<header>
      ${source ? html`<span class="source">${source}</span>` : nothing}
      ${
        this.resource
          ? isHttp(this.resource)
            ? html`<a class="resource" href=${this.resource} rel="noopener noreferrer"
                >${this.resource}</a
              >`
            : html`<span class="resource">${this.resource}</span>`
          : nothing
      }
    </header>`;
  }

  override render() {
    const p = this.preview;
    if (!p) return nothing;
    switch (p.kind) {
      case 'rows':
        return html`${this.head(p.source)}${
          p.columns.length === 0
            ? html`<p class="empty">The source returned no rows.</p>`
            : html`<div class="scroll">
                <table aria-label=${`Rows from ${p.source || 'the source'}`}>
                  <thead>
                    <tr>
                      ${p.columns.map((c) => html`<th scope="col">${c}</th>`)}
                    </tr>
                  </thead>
                  <tbody>
                    ${p.rows.map(
                      (r) =>
                        html`<tr>
                          ${r.map((v) => html`<td class=${isNumeric(v) ? 'num' : ''}>${v}</td>`)}
                        </tr>`,
                    )}
                  </tbody>
                </table>
              </div>`
        }${p.truncated ? html`<p class="note">Showing the first ${p.rows.length} rows; more rows exist in the source.</p>` : nothing}`;
      case 'fields':
        return html`${this.head(p.source)}
          <dl>
            ${p.fields.map(
              (f) =>
                html`<dt>${f.name}</dt>
                  <dd>${f.value}</dd>`,
            )}
          </dl>`;
      case 'document': {
        const isMd = isMarkdownDocument({
          contentType: this.contentType || p.contentType,
          title: this.title || p.title,
          resource: this.resource,
        });
        return html`${this.head('')}
          ${isMd
            ? html`<div class="doc-toolbar">
                <span class="doc-toggle" role="group" aria-label="Document view">
                  <button
                    type="button"
                    aria-pressed=${this.docView === 'rendered' ? 'true' : 'false'}
                    @click=${() => (this.docView = 'rendered')}
                  >
                    Rendered
                  </button>
                  <button
                    type="button"
                    aria-pressed=${this.docView === 'chunks' ? 'true' : 'false'}
                    @click=${() => (this.docView = 'chunks')}
                  >
                    Chunks (${p.chunks.length})
                  </button>
                </span>
              </div>`
            : nothing}
          ${isMd && this.docView === 'rendered'
            ? html`<div class="md doc-rendered">${renderMarkdown(stitchDocumentChunks(p.chunks))}</div>`
            : p.chunks.map((c) => html`<div class="chunk" data-anchor=${c.anchor}>${c.text}</div>`)}
          <p class="note">
            Showing ${p.chunks.length} of ${p.total} chunks.
            <button class="open-original" @click=${this.openOriginal}>Open original</button>
          </p>`;
      }
      case 'issue':
        return html`${this.head(p.source)}
          <div role="alert" title=${p.code}>The source could not be read: ${p.message}</div>`;
    }
  }
}

if (!customElements.get('escurel-source-preview')) {
  customElements.define('escurel-source-preview', EscurelSourcePreview);
}
