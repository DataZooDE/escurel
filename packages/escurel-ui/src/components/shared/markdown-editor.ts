import { LitElement, css, html, nothing, type PropertyValues } from 'lit';
import { property, state } from 'lit/decorators.js';
import { defaultKeymap, history, historyKeymap, indentWithTab } from '@codemirror/commands';
import { markdownKeymap } from '@codemirror/lang-markdown';
import { searchKeymap, highlightSelectionMatches } from '@codemirror/search';
import { Compartment, EditorState } from '@codemirror/state';
import {
  drawSelection,
  dropCursor,
  EditorView,
  highlightActiveLine,
  keymap,
  lineNumbers,
  placeholder as cmPlaceholder,
} from '@codemirror/view';
import { completionKeymap, closeBrackets, closeBracketsKeymap } from '@codemirror/autocomplete';
import { lintKeymap } from '@codemirror/lint';
import type { RenderedVizBlock, Skill } from '../../shared/types';
import { theme } from '../../theme/theme.css';
import { markdownStyles, renderMarkdown } from './markdown-view';
import {
  escurelDialectExtension,
  parseFrontmatterRange,
  type DialectContext,
  type EditorPageSummary,
} from './markdown-dialect';

export type { EditorPageSummary } from './markdown-dialect';
export type EditorMode = 'source' | 'split' | 'preview';

const SPLIT_DEFAULT_MIN_WIDTH = 1100;
const PREVIEW_DEBOUNCE_MS = 120;

const editorTheme = EditorView.theme({
  '&': {
    height: '100%',
    fontSize: '13px',
    fontFamily: 'var(--vscode-editor-font-family, ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace)',
    backgroundColor: 'var(--vscode-editor-background, #FFFFFF)',
    color: 'var(--vscode-foreground, #0F172A)',
  },
  '.cm-scroller': {
    overflow: 'auto',
    fontFamily: 'inherit',
    lineHeight: '1.58',
    padding: '8px 0',
  },
  '.cm-content': {
    caretColor: 'var(--vscode-foreground, #0F172A)',
    padding: '0 14px',
  },
  '.cm-gutters': {
    backgroundColor: 'var(--vscode-editor-background, #FFFFFF)',
    color: 'var(--escurel-muted, #94A3B8)',
    borderRight: '1px solid var(--escurel-border, #E2E8F0)',
    fontSize: '11.5px',
  },
  '.cm-activeLine': {
    backgroundColor: 'color-mix(in srgb, var(--vscode-list-hoverBackground, #F1F5F9) 55%, transparent)',
  },
  '.cm-activeLineGutter': {
    backgroundColor: 'transparent',
    color: 'var(--vscode-foreground, #0F172A)',
  },
  '.cm-selectionBackground, &.cm-focused .cm-selectionBackground, ::selection': {
    backgroundColor: 'color-mix(in srgb, var(--vscode-focusBorder, #0B4F4A) 18%, transparent)',
  },
  '.cm-escurel-fm-line': {
    backgroundColor: 'color-mix(in srgb, var(--vscode-sideBar-background, #F8FAFC) 90%, transparent)',
  },
  '.cm-escurel-fm-delim': {
    color: 'var(--escurel-muted, #64748B)',
    fontWeight: '600',
  },
  '.cm-escurel-wikilink': {
    backgroundColor: 'color-mix(in srgb, var(--vscode-focusBorder, #0B4F4A) 10%, transparent)',
    color: 'var(--vscode-textLink-foreground, #0B4F4A)',
    borderRadius: '4px',
    padding: '0 2px',
    fontWeight: '500',
  },
  '.cm-escurel-wikilink-invalid': {
    backgroundColor: 'color-mix(in srgb, var(--vscode-editorWarning-foreground, #B45309) 12%, transparent)',
    color: 'var(--vscode-editorWarning-foreground, #B45309)',
    textDecoration: 'underline wavy var(--vscode-editorWarning-foreground, #B45309)',
  },
  '.cm-escurel-chart-ref': {
    backgroundColor: 'color-mix(in srgb, var(--vscode-charts-purple, #6D28D9) 8%, transparent)',
    color: 'var(--vscode-charts-purple, #6D28D9)',
    borderRadius: '4px',
    padding: '0 2px',
  },
  '.cm-escurel-viz-directive-line': {
    backgroundColor: 'color-mix(in srgb, var(--vscode-charts-orange, #B45309) 6%, transparent)',
  },
  '.cm-escurel-viz-directive-key': {
    color: 'var(--vscode-charts-orange, #B45309)',
    fontWeight: '600',
  },
  '.cm-escurel-viz-directive-bad': {
    color: 'var(--vscode-errorForeground, #B91C1C)',
    textDecoration: 'underline wavy var(--vscode-errorForeground, #B91C1C)',
  },
  '.cm-tooltip': {
    backgroundColor: 'var(--vscode-menu-background, #FFFFFF)',
    color: 'var(--vscode-menu-foreground, #0F172A)',
    border: '1px solid var(--vscode-menu-border, var(--escurel-border, #E2E8F0))',
    borderRadius: '6px',
    boxShadow: '0 4px 16px var(--vscode-widget-shadow, rgba(15, 23, 42, 0.12))',
  },
  '.cm-escurel-tooltip': {
    padding: '6px 9px',
    fontSize: '12px',
    lineHeight: '1.35',
  },
  '.cm-escurel-tooltip-title': {
    fontWeight: '600',
  },
  '.cm-escurel-tooltip-meta': {
    color: 'var(--escurel-muted, #64748B)',
    fontSize: '11px',
    marginTop: '2px',
  },
  '.cm-lintRange-warning': {
    textDecoration: 'underline wavy var(--vscode-editorWarning-foreground, #B45309)',
    backgroundImage: 'none',
  },
  '.cm-lintRange-error': {
    textDecoration: 'underline wavy var(--vscode-errorForeground, #B91C1C)',
    backgroundImage: 'none',
  },
  '.cm-panels': {
    backgroundColor: 'var(--vscode-sideBar-background, #F8FAFC)',
    color: 'var(--vscode-foreground, #0F172A)',
    borderTop: '1px solid var(--escurel-border, #E2E8F0)',
  },
  '.cm-search': {
    padding: '6px 10px',
    fontSize: '12px',
  },
  '.cm-textfield, .cm-button': {
    fontFamily: 'var(--vscode-font-family, system-ui, sans-serif)',
    borderRadius: '4px',
  },
});

function wrapSelection(view: EditorView, before: string, after = before, fallback = 'text'): boolean {
  const { from, to } = view.state.selection.main;
  const selected = view.state.sliceDoc(from, to);
  if (selected.startsWith(before) && selected.endsWith(after) && selected.length >= before.length + after.length) {
    const inner = selected.slice(before.length, selected.length - after.length);
    view.dispatch({
      changes: { from, to, insert: inner },
      selection: { anchor: from, head: from + inner.length },
    });
  } else {
    const body = selected || fallback;
    view.dispatch({
      changes: { from, to, insert: `${before}${body}${after}` },
      selection: { anchor: from + before.length, head: from + before.length + body.length },
    });
  }
  view.focus();
  return true;
}

function smartTableEnter(view: EditorView): boolean {
  const { from, to } = view.state.selection.main;
  if (from !== to) return false;
  const line = view.state.doc.lineAt(from);
  const text = line.text;
  if (!text.trim().startsWith('|') || !text.trim().endsWith('|')) return false;
  const cols = text.split('|').length - 2;
  if (cols <= 0) return false;
  const emptyRow = '\n|' + '  |'.repeat(cols);
  view.dispatch({
    changes: { from: line.to, insert: emptyRow },
    selection: { anchor: line.to + 3 },
  });
  return true;
}

/**
 * Escurel Markdown dialect editor built on Lit + CodeMirror 6.
 * Renders cleanly inside Shadow DOM with Nidorel Light + `--vscode-*` theme tokens.
 */
export class EscurelMarkdownEditor extends LitElement {
  @property({ type: String }) value = '';
  @property({ type: Boolean }) dirty = false;
  @property({ attribute: false }) skillSchema: Skill | undefined;
  @property({ attribute: false }) skills: readonly Skill[] = [];
  @property({ attribute: false }) pages: readonly EditorPageSummary[] = [];
  @property({ attribute: false }) renderedViz?: readonly RenderedVizBlock[];
  @property({ type: String }) placeholder = '';
  @property({ type: Boolean }) readOnly = false;
  @property({ type: Boolean }) hidePreviewToggle = false;

  @state() mode: EditorMode = 'source';
  @state() private previewValue = '';

  private view: EditorView | undefined;
  private readOnlyCompartment = new Compartment();
  private placeholderCompartment = new Compartment();
  private resizeObserver: ResizeObserver | undefined;
  private previewTimer: number | undefined;
  private userChoseMode = false;
  private syncFromEditor = false;

  static override styles = [
    theme,
    markdownStyles,
    css`
      :host {
        display: flex;
        flex-direction: column;
        width: 100%;
        height: 100%;
        min-height: 320px;
        border: 1px solid var(--escurel-border, #E2E8F0);
        border-radius: 8px;
        overflow: hidden;
        background: var(--vscode-editor-background, #FFFFFF);
        color: var(--vscode-foreground, #0F172A);
        box-sizing: border-box;
      }

      .toolbar {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        padding: 4px 8px;
        min-height: 34px;
        background: var(--vscode-sideBar-background, #F8FAFC);
        border-bottom: 1px solid var(--escurel-border, #E2E8F0);
        flex-shrink: 0;
        flex-wrap: wrap;
      }

      .toolbar-group {
        display: inline-flex;
        align-items: center;
        gap: 2px;
      }

      .tb-btn {
        appearance: none;
        border: 1px solid transparent;
        border-radius: 5px;
        background: transparent;
        color: var(--escurel-muted, #475569);
        font: inherit;
        font-size: 12px;
        font-weight: 500;
        height: 24px;
        min-width: 24px;
        padding: 0 6px;
        cursor: pointer;
        display: inline-flex;
        align-items: center;
        justify-content: center;
      }

      .tb-btn:hover:not(:disabled) {
        background: var(--vscode-list-hoverBackground, #E2E8F0);
        color: var(--vscode-foreground, #0F172A);
      }

      .tb-btn:disabled {
        opacity: 0.45;
        cursor: default;
      }

      .tb-sep {
        width: 1px;
        height: 14px;
        background: var(--escurel-border, #E2E8F0);
        margin: 0 4px;
      }

      .mode-segmented {
        display: inline-flex;
        padding: 2px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border, #E2E8F0);
        background: var(--vscode-editor-background, #FFFFFF);
      }

      .mode-segmented button {
        border: 1px solid transparent;
        border-radius: 4px;
        background: transparent;
        color: var(--escurel-muted, #475569);
        font-size: 11.5px;
        font-weight: 500;
        padding: 1px 8px;
        line-height: 1.4;
      }

      .mode-segmented button[aria-pressed='true'] {
        background: var(--vscode-sideBar-background, #F1F5F9);
        border-color: var(--escurel-border, #CBD5E1);
        color: var(--vscode-foreground, #0F172A);
        font-weight: 600;
      }

      .dirty-dot {
        display: inline-block;
        width: 6px;
        height: 6px;
        border-radius: 50%;
        background: var(--vscode-editorWarning-foreground, #B45309);
        margin-left: 4px;
      }

      .panes {
        flex: 1;
        min-height: 0;
        display: grid;
        grid-template-columns: minmax(0, 1fr);
        overflow: hidden;
      }

      .panes.mode-split {
        grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
      }

      .editor-host {
        min-width: 0;
        min-height: 0;
        height: 100%;
        overflow: hidden;
      }

      .panes.mode-preview .editor-host {
        display: none;
      }

      .panes.mode-split .editor-host {
        border-right: 1px solid var(--escurel-border, #E2E8F0);
      }

      .preview-pane {
        min-width: 0;
        min-height: 0;
        overflow: auto;
        padding: 14px 18px;
        background: var(--vscode-editor-background, #FFFFFF);
      }

      .preview-fm-strip {
        display: flex;
        flex-wrap: wrap;
        gap: 6px;
        margin-bottom: 12px;
        padding-bottom: 10px;
        border-bottom: 1px solid var(--escurel-border, #E2E8F0);
      }

      .fm-pill {
        display: inline-flex;
        align-items: center;
        gap: 4px;
        padding: 2px 8px;
        border-radius: 999px;
        font-size: 11.5px;
        border: 1px solid var(--escurel-border, #E2E8F0);
        background: var(--vscode-sideBar-background, #F8FAFC);
        color: var(--vscode-foreground, #0F172A);
      }

      .fm-pill-key {
        color: var(--escurel-muted, #64748B);
        font-weight: 500;
      }

      .preview-empty {
        color: var(--escurel-muted, #64748B);
        font-size: 12.5px;
      }
    `,
  ];

  private getDialectContext = (): DialectContext => ({
    skillSchema: this.skillSchema,
    skills: this.skills,
    pages: this.pages,
  });

  override connectedCallback(): void {
    super.connectedCallback();
    this.previewValue = this.value;
    if (!this.hidePreviewToggle) {
      this.applyResponsiveDefaultMode(this.getContainerWidth());
    } else {
      this.mode = 'source';
    }
    if (typeof ResizeObserver !== 'undefined') {
      this.resizeObserver = new ResizeObserver((entries) => {
        const w = entries[0]?.contentRect?.width ?? this.getContainerWidth();
        this.applyResponsiveDefaultMode(w);
      });
      this.resizeObserver.observe(this);
    }
  }

  override disconnectedCallback(): void {
    if (this.previewTimer !== undefined) {
      window.clearTimeout(this.previewTimer);
      this.previewTimer = undefined;
    }
    this.resizeObserver?.disconnect();
    this.resizeObserver = undefined;
    this.view?.destroy();
    this.view = undefined;
    super.disconnectedCallback();
  }

  private getContainerWidth(): number {
    if (this.clientWidth > 0) return this.clientWidth;
    if (this.parentElement && this.parentElement.clientWidth > 0) return this.parentElement.clientWidth;
    return 0;
  }

  private applyResponsiveDefaultMode(width: number): void {
    if (this.hidePreviewToggle || this.userChoseMode || width <= 0) return;
    const next: EditorMode = width >= SPLIT_DEFAULT_MIN_WIDTH ? 'split' : 'source';
    if (this.mode !== next) {
      this.mode = next;
      if (next !== 'source') this.previewValue = this.value;
    }
  }

  protected override firstUpdated(): void {
    this.mountEditor();
    if (!this.hidePreviewToggle) {
      this.applyResponsiveDefaultMode(this.getContainerWidth());
    }
  }

  protected override updated(changed: PropertyValues): void {
    if (changed.has('hidePreviewToggle') && this.hidePreviewToggle) {
      this.mode = 'source';
    }
    if (changed.has('value') && !this.syncFromEditor) {
      if (this.view) {
        const current = this.view.state.doc.toString();
        if (current !== this.value) {
          this.view.dispatch({
            changes: { from: 0, to: current.length, insert: this.value },
          });
        }
      }
      this.schedulePreviewUpdate(true);
    }
    if (changed.has('readOnly') && this.view) {
      this.view.dispatch({
        effects: this.readOnlyCompartment.reconfigure(EditorState.readOnly.of(this.readOnly)),
      });
    }
    if (changed.has('placeholder') && this.view) {
      this.view.dispatch({
        effects: this.placeholderCompartment.reconfigure(
          this.placeholder ? cmPlaceholder(this.placeholder) : [],
        ),
      });
    }
  }

  private mountEditor(): void {
    const hostEl = this.shadowRoot?.querySelector<HTMLElement>('.editor-host');
    if (!hostEl || this.view) return;

    const state = EditorState.create({
      doc: this.value,
      extensions: [
        lineNumbers(),
        highlightActiveLine(),
        drawSelection(),
        dropCursor(),
        highlightSelectionMatches(),
        history(),
        closeBrackets(),
        EditorView.lineWrapping,
        editorTheme,
        ...escurelDialectExtension(this.getDialectContext),
        this.readOnlyCompartment.of(EditorState.readOnly.of(this.readOnly)),
        this.placeholderCompartment.of(this.placeholder ? cmPlaceholder(this.placeholder) : []),
        keymap.of([
          {
            key: 'Mod-s',
            preventDefault: true,
            run: () => {
              this.emitSave();
              return true;
            },
          },
          {
            key: 'Mod-b',
            run: (view) => wrapSelection(view, '**', '**', 'bold'),
          },
          {
            key: 'Mod-i',
            run: (view) => wrapSelection(view, '*', '*', 'italic'),
          },
          {
            key: 'Mod-k',
            run: (view) => {
              const { from, to } = view.state.selection.main;
              const selected = view.state.sliceDoc(from, to);
              if (selected) {
                return wrapSelection(view, '[', '](https://)', selected);
              }
              return wrapSelection(view, '[[', ']]', 'skill::id');
            },
          },
          {
            key: 'Enter',
            run: smartTableEnter,
          },
          ...closeBracketsKeymap,
          ...completionKeymap,
          ...lintKeymap,
          ...searchKeymap,
          ...markdownKeymap,
          ...historyKeymap,
          ...defaultKeymap,
          indentWithTab,
        ]),
        EditorView.updateListener.of((update) => {
          if (update.docChanged) {
            const next = update.state.doc.toString();
            if (next !== this.value) {
              this.syncFromEditor = true;
              this.value = next;
              this.emitChange(next);
              this.schedulePreviewUpdate(false);
              queueMicrotask(() => {
                this.syncFromEditor = false;
              });
            }
          }
        }),
      ],
    });

    this.view = new EditorView({
      state,
      parent: hostEl,
      root: this.shadowRoot ?? undefined,
    });
  }

  private schedulePreviewUpdate(immediate: boolean): void {
    if (this.previewTimer !== undefined) {
      window.clearTimeout(this.previewTimer);
      this.previewTimer = undefined;
    }
    if (immediate) {
      this.previewValue = this.value;
      return;
    }
    this.previewTimer = window.setTimeout(() => {
      this.previewTimer = undefined;
      this.previewValue = this.value;
    }, PREVIEW_DEBOUNCE_MS);
  }

  private emitChange(value: string): void {
    this.dispatchEvent(new Event('input', { bubbles: true, composed: true }));
    this.dispatchEvent(
      new CustomEvent<{ value: string }>('escurel-change', {
        detail: { value },
        bubbles: true,
        composed: true,
      }),
    );
  }

  private emitSave(): void {
    this.dispatchEvent(
      new CustomEvent<{ value: string }>('escurel-save', {
        detail: { value: this.value },
        bubbles: true,
        composed: true,
      }),
    );
  }

  /** Programmatic read helper for hosts & tests. */
  getEditorText(): string {
    return this.view ? this.view.state.doc.toString() : this.value;
  }

  /** Programmatic edit helper that updates CodeMirror and fires `escurel-change`. */
  setEditorText(text: string): void {
    if (this.view) {
      const current = this.view.state.doc.toString();
      this.view.dispatch({
        changes: { from: 0, to: current.length, insert: text },
      });
    } else if (text !== this.value) {
      this.value = text;
      this.emitChange(text);
      this.schedulePreviewUpdate(false);
    }
  }

  focusEditor(): void {
    this.view?.focus();
  }

  private setMode(next: EditorMode): void {
    this.userChoseMode = true;
    this.mode = next;
    if (next !== 'source') {
      this.previewValue = this.value;
    }
    if (next !== 'preview') {
      queueMicrotask(() => this.view?.focus());
    }
  }

  private applyToolbarAction(action: string): void {
    const view = this.view;
    if (!view || this.readOnly) return;

    switch (action) {
      case 'heading': {
        const line = view.state.doc.lineAt(view.state.selection.main.from);
        const prefix = line.text.startsWith('## ') ? '' : '## ';
        view.dispatch({
          changes: prefix
            ? { from: line.from, insert: prefix }
            : { from: line.from, to: line.from + 3, insert: '' },
        });
        view.focus();
        break;
      }
      case 'bold':
        wrapSelection(view, '**', '**', 'bold');
        break;
      case 'italic':
        wrapSelection(view, '*', '*', 'italic');
        break;
      case 'code':
        wrapSelection(view, '`', '`', 'code');
        break;
      case 'table': {
        const snippet = '\n| Column A | Column B |\n| --- | --- |\n| Value 1 | Value 2 |\n';
        const { to } = view.state.selection.main;
        view.dispatch({
          changes: { from: to, insert: snippet },
          selection: { anchor: to + 3, head: to + 11 },
        });
        view.focus();
        break;
      }
      case 'wikilink':
        wrapSelection(view, '[[', ']]', 'skill::id');
        break;
      case 'viz': {
        const snippet = [
          '',
          '```{sql}',
          '#| label: fig-new',
          '#| fig-cap: "Chart title"',
          "SELECT 'A'::XAXIS, 10::BARCHART;",
          '```',
          '',
        ].join('\n');
        const { to } = view.state.selection.main;
        view.dispatch({
          changes: { from: to, insert: snippet },
          selection: { anchor: to + snippet.indexOf('fig-new'), head: to + snippet.indexOf('fig-new') + 7 },
        });
        view.focus();
        break;
      }
    }
  }

  private renderPreview() {
    const fm = parseFrontmatterRange(this.previewValue);
    const body = fm && fm.closed ? this.previewValue.slice(fm.to).replace(/^\r?\n+/, '') : this.previewValue;

    return html`
      <div class="preview-pane" aria-label="Markdown preview">
        ${fm && fm.keys.length > 0
          ? html`<div class="preview-fm-strip">
              ${fm.keys.map(
                (field) => html`<span class="fm-pill">
                  <span class="fm-pill-key">${field.key}</span>
                  <span>${field.value.replace(/^["']|["']$/g, '')}</span>
                </span>`,
              )}
            </div>`
          : nothing}
        ${body.trim()
          ? html`<div class="preview-body md">${renderMarkdown(body, undefined, this.renderedViz)}</div>`
          : html`<div class="preview-empty">Nothing to preview yet.</div>`}
      </div>
    `;
  }

  override render() {
    const showPreview = !this.hidePreviewToggle && (this.mode === 'split' || this.mode === 'preview');
    return html`
      <div class="toolbar" role="toolbar" aria-label="Markdown formatting">
        <div class="toolbar-group">
          <button
            type="button"
            class="tb-btn"
            data-action="heading"
            title="Heading"
            aria-label="Insert heading"
            ?disabled=${this.readOnly}
            @click=${() => this.applyToolbarAction('heading')}
          >
            H
          </button>
          <button
            type="button"
            class="tb-btn"
            data-action="bold"
            title="Bold (Cmd/Ctrl+B)"
            aria-label="Bold"
            ?disabled=${this.readOnly}
            @click=${() => this.applyToolbarAction('bold')}
          >
            <strong>B</strong>
          </button>
          <button
            type="button"
            class="tb-btn"
            data-action="italic"
            title="Italic (Cmd/Ctrl+I)"
            aria-label="Italic"
            ?disabled=${this.readOnly}
            @click=${() => this.applyToolbarAction('italic')}
          >
            <em>I</em>
          </button>
          <button
            type="button"
            class="tb-btn"
            data-action="code"
            title="Inline code"
            aria-label="Inline code"
            ?disabled=${this.readOnly}
            @click=${() => this.applyToolbarAction('code')}
          >
            &lt;/&gt;
          </button>
          <span class="tb-sep" aria-hidden="true"></span>
          <button
            type="button"
            class="tb-btn"
            data-action="table"
            title="Insert table"
            aria-label="Insert table"
            ?disabled=${this.readOnly}
            @click=${() => this.applyToolbarAction('table')}
          >
            Table
          </button>
          <button
            type="button"
            class="tb-btn"
            data-action="wikilink"
            title="Insert wikilink (Cmd/Ctrl+K)"
            aria-label="Insert wikilink"
            ?disabled=${this.readOnly}
            @click=${() => this.applyToolbarAction('wikilink')}
          >
            [[ ]]
          </button>
          <button
            type="button"
            class="tb-btn"
            data-action="viz"
            title="Insert Anofox visualization block"
            aria-label="Insert visualization block"
            ?disabled=${this.readOnly}
            @click=${() => this.applyToolbarAction('viz')}
          >
            Viz
          </button>
          ${this.dirty ? html`<span class="dirty-dot" title="Unsaved changes" aria-label="Unsaved changes"></span>` : nothing}
        </div>
        ${!this.hidePreviewToggle
          ? html`<div class="mode-segmented" role="group" aria-label="Editor layout">
              <button
                type="button"
                data-view="source"
                aria-pressed=${this.mode === 'source' ? 'true' : 'false'}
                @click=${() => this.setMode('source')}
              >
                Source
              </button>
              <button
                type="button"
                data-view="split"
                aria-pressed=${this.mode === 'split' ? 'true' : 'false'}
                @click=${() => this.setMode('split')}
              >
                Split
              </button>
              <button
                type="button"
                data-view="preview"
                aria-pressed=${this.mode === 'preview' ? 'true' : 'false'}
                @click=${() => this.setMode('preview')}
              >
                Preview
              </button>
            </div>`
          : nothing}
      </div>
      <div class=${`panes mode-${this.mode}`}>
        <div class="editor-host"></div>
        ${showPreview ? this.renderPreview() : nothing}
      </div>
    `;
  }
}

if (!customElements.get('escurel-markdown-editor')) {
  customElements.define('escurel-markdown-editor', EscurelMarkdownEditor);
}
