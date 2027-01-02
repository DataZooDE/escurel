import { LitElement, css, html, nothing, type PropertyValues } from 'lit';
import { property, state } from 'lit/decorators.js';
import { theme } from '../../theme/theme.css';
import { markdownStyles, renderMarkdown } from './markdown-view';
import { hasVizBlocks } from '../../shared/markdown';
import { buildApprovalBrief, formatApprovalFieldValue } from '../../shared/draftSummary';
import { formatDraftDiff } from '../../shared/draftDiff';
import {
  applyFrontmatterFieldEdits,
  extractEditableFrontmatterFields,
} from '../../shared/draftEdit';
import { formatDateTime } from '../../shared/time';
import type { DiffDraftResponse, Draft } from '../../shared/types';

export interface DraftApproveEventDetail {
  draft: Draft;
  editedContent?: string;
}

export interface DraftDiscardEventDetail {
  draft: Draft;
}

function countPreviewLines(previews: readonly string[]): number {
  let total = 0;
  for (const p of previews) {
    if (!p) continue;
    total += p.split(/\r?\n/).length;
  }
  return total;
}

/**
 * Reusable 5-second Draft Review card with collapsible diff (`N fields · M lines`),
 * inline YAML-safe "Correct a field" editing, and typed `draft-approve` / `draft-discard` events.
 */
export class EscurelDraftReview extends LitElement {
  @property({ attribute: false }) draft?: Draft;
  @property({ attribute: false }) diff?: DiffDraftResponse;
  @property({ type: String }) targetTitle?: string;
  @property({ type: String }) diffError = '';
  @property({ type: Boolean }) busy = false;
  @property({ type: String }) busyAction?: 'approve' | 'discard';
  @property({ type: Boolean, attribute: 'compact-mobile', reflect: true }) compactMobile = false;

  @state() private editOpen = false;
  @state() private fieldOrder: string[] = [];
  @state() private originalFields: Record<string, string> = {};
  @state() private fieldDrafts: Record<string, string> = {};
  @state() private activeTab: 'changes' | 'preview' = 'changes';
  @state() private confirmingDiscard = false;

  private lastDraftKey = '';
  private cachedEditedKey = '';
  private cachedEditedContent?: string;

  static override styles = [
    theme,
    markdownStyles,
    css`
      :host {
        display: block;
        color: var(--vscode-foreground, #0f172a);
        font-family: var(--vscode-font-family);
      }

      .card {
        display: flex;
        flex-direction: column;
        gap: 12px;
      }

      .hero {
        padding: 15px 16px;
        border: 1px solid var(--escurel-border);
        border-left: 4px solid var(--vscode-focusBorder, #0b5d56);
        border-radius: 10px;
        background: var(--vscode-sideBar-background, #f8fafc);
        display: flex;
        flex-direction: column;
        gap: 10px;
      }

      .hero.is-conflict {
        border-left-color: #b45309;
      }

      .hero.is-create {
        border-left-color: #15803d;
      }

      .hero-top {
        display: flex;
        align-items: flex-start;
        justify-content: space-between;
        gap: 12px;
        flex-wrap: wrap;
      }

      .hero-main {
        flex: 1 1 240px;
        min-width: 0;
        display: flex;
        flex-direction: column;
        gap: 4px;
      }

      .verdict-row {
        display: flex;
        align-items: center;
        flex-wrap: wrap;
        gap: 8px;
        font-size: 0.84em;
      }

      .verdict-pill {
        display: inline-flex;
        align-items: center;
        font-size: 0.78em;
        font-weight: 700;
        text-transform: uppercase;
        letter-spacing: 0.04em;
        padding: 2px 8px;
        border-radius: 999px;
        background: color-mix(in srgb, var(--vscode-textLink-foreground, #0b4f4a) 14%, transparent);
        color: var(--vscode-textLink-foreground, #0b4f4a);
        border: 1px solid color-mix(in srgb, var(--vscode-textLink-foreground, #0b4f4a) 38%, transparent);
      }

      .verdict-pill.is-create {
        background: color-mix(in srgb, var(--vscode-charts-green, #166534) 16%, transparent);
        color: var(--vscode-charts-green, #166534);
        border-color: color-mix(in srgb, var(--vscode-charts-green, #166534) 40%, transparent);
      }

      .verdict-pill.is-conflict {
        background: color-mix(in srgb, var(--vscode-editorWarning-foreground, #b45309) 16%, transparent);
        color: var(--vscode-editorWarning-foreground, #92400e);
        border-color: color-mix(in srgb, var(--vscode-editorWarning-foreground, #b45309) 42%, transparent);
      }

      .headline {
        margin: 0;
        font-size: 1.22em;
        line-height: 1.28;
        font-weight: 700;
        overflow-wrap: anywhere;
      }

      .impact {
        margin: 0;
        font-size: 0.93em;
      }

      .reason-callout {
        padding: 8px 11px;
        border-radius: 7px;
        background: var(--vscode-editor-background, #ffffff);
        border: 1px solid var(--escurel-border);
        font-size: 0.9em;
      }

      .reason-label {
        font-size: 0.76em;
        font-weight: 700;
        text-transform: uppercase;
        letter-spacing: 0.04em;
        color: var(--escurel-muted);
        margin-right: 6px;
      }

      .actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
        flex: none;
      }

      button {
        font: inherit;
        padding: 5px 11px;
        border-radius: 7px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-button-secondaryBackground);
        color: var(--vscode-button-secondaryForeground);
        cursor: pointer;
        white-space: nowrap;
      }

      button.primary {
        background: var(--vscode-button-background, #0b4f4a);
        color: var(--vscode-button-foreground, #ffffff);
        border-color: transparent;
        font-weight: 600;
      }

      button.ghost {
        background: transparent;
        border-color: var(--escurel-border);
        color: var(--escurel-muted);
        font-size: 0.88em;
      }

      button.ghost:hover:not(:disabled) {
        color: var(--vscode-foreground, #0f172a);
        background: var(--vscode-list-hoverBackground, #f1f5f9);
      }

      button:disabled {
        opacity: 0.55;
        cursor: not-allowed;
      }

      .banner {
        padding: 7px 11px;
        border-radius: 7px;
        border: 1px solid var(--escurel-border);
        font-size: 0.88em;
      }

      .banner.error {
        border-color: var(--vscode-errorForeground, #b91c1c);
        color: var(--vscode-errorForeground, #b91c1c);
      }

      .banner.warn {
        color: var(--vscode-editorWarning-foreground, #92400e);
        background: color-mix(in srgb, var(--vscode-editorWarning-foreground, #b45309) 14%, var(--vscode-editor-background, #ffffff));
        border-color: color-mix(in srgb, var(--vscode-editorWarning-foreground, #b45309) 42%, transparent);
        font-weight: 600;
      }

      .draft-viz-notice {
        padding: 7px 11px;
        border-radius: 7px;
        border: 1px solid var(--escurel-border);
        border-left: 3px solid var(--vscode-editorInfo-foreground, #0b4f4a);
        background: var(--vscode-editorWidget-background, #f8fafc);
        color: var(--vscode-foreground, #0f172a);
        font-size: 0.86em;
      }

      .fields-grid {
        display: grid;
        grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
        gap: 8px;
      }

      .field-card {
        padding: 8px 10px;
        border: 1px solid var(--escurel-border);
        border-radius: 7px;
        background: var(--vscode-editor-background, #ffffff);
        display: flex;
        flex-direction: column;
        gap: 3px;
        min-width: 0;
      }

      .field-card.changed {
        border-color: color-mix(in srgb, var(--vscode-editorWarning-foreground, #b45309) 45%, transparent);
        background: color-mix(in srgb, var(--vscode-editorWarning-foreground, #b45309) 12%, var(--vscode-editor-background, #ffffff));
      }

      .field-card.added {
        border-color: color-mix(in srgb, var(--vscode-charts-green, #15803d) 42%, transparent);
        background: color-mix(in srgb, var(--vscode-charts-green, #15803d) 12%, var(--vscode-editor-background, #ffffff));
      }

      .field-card.removed {
        border-color: color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 45%, transparent);
        background: color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 12%, var(--vscode-editor-background, #ffffff));
      }

      .field-label {
        font-size: 0.76em;
        font-weight: 600;
        color: var(--escurel-muted);
      }

      .field-value {
        font-size: 0.9em;
        overflow-wrap: anywhere;
      }

      .field-from {
        text-decoration: line-through;
        color: var(--vscode-errorForeground, #991b1b);
        margin-right: 6px;
      }

      .field-to {
        font-weight: 600;
        color: var(--vscode-charts-green, #166534);
      }

      .edit-panel {
        border: 1px solid var(--escurel-border);
        border-radius: 9px;
        background: var(--vscode-editor-background, #ffffff);
        padding: 12px;
        display: flex;
        flex-direction: column;
        gap: 10px;
      }

      .edit-grid {
        display: grid;
        grid-template-columns: repeat(auto-fit, minmax(210px, 1fr));
        gap: 8px 12px;
      }

      .edit-field {
        display: flex;
        flex-direction: column;
        gap: 3px;
      }

      .edit-field label {
        font-size: 0.78em;
        font-weight: 600;
        color: var(--escurel-muted);
      }

      .edit-field input {
        font: inherit;
        font-size: 0.9em;
        padding: 5px 8px;
        border-radius: 6px;
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        background: var(--vscode-input-background, #ffffff);
        color: var(--vscode-input-foreground, #0f172a);
        box-sizing: border-box;
      }

      .edit-field input.is-dirty {
        border-color: #0b6b63;
        background: color-mix(in srgb, #0b6b63 6%, var(--vscode-input-background, #ffffff));
      }

      .section-heading {
        font-size: 0.74em;
        font-weight: 700;
        text-transform: uppercase;
        letter-spacing: 0.04em;
        color: var(--escurel-muted);
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
      }

      .tabs {
        display: flex;
        gap: 6px;
        border-bottom: 1px solid var(--escurel-border);
        padding-bottom: 8px;
      }

      .tab-btn {
        padding: 4px 10px;
        border-radius: 6px;
        border: 1px solid transparent;
        background: transparent;
        color: var(--escurel-muted);
        font-size: 0.86em;
        font-weight: 600;
      }

      .tab-btn.active {
        background: color-mix(in srgb, var(--vscode-textLink-foreground, #0b4f4a) 14%, var(--vscode-editor-background, #ffffff));
        color: var(--vscode-textLink-foreground, #0b4f4a);
        border-color: color-mix(in srgb, var(--vscode-textLink-foreground, #0b4f4a) 38%, transparent);
      }

      .block-card {
        border: 1px solid var(--escurel-border);
        border-radius: 7px;
        padding: 10px 12px;
        background: var(--vscode-editor-background, #ffffff);
      }

      .block-head {
        display: flex;
        align-items: center;
        gap: 8px;
        font-size: 0.82em;
        font-weight: 600;
        color: var(--escurel-muted);
        margin-bottom: 5px;
      }

      .kind-pill {
        font-size: 0.85em;
        padding: 1px 7px;
        border-radius: 999px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
        color: var(--vscode-foreground, #0f172a);
      }

      .kind-pill.insert {
        color: var(--vscode-charts-green, #166534);
        border-color: color-mix(in srgb, var(--vscode-charts-green, #166534) 45%, transparent);
        background: color-mix(in srgb, var(--vscode-charts-green, #166534) 12%, var(--vscode-editor-background, #ffffff));
      }

      .kind-pill.delete {
        color: var(--vscode-errorForeground, #991b1b);
        border-color: color-mix(in srgb, var(--vscode-errorForeground, #991b1b) 45%, transparent);
        background: color-mix(in srgb, var(--vscode-errorForeground, #991b1b) 12%, var(--vscode-editor-background, #ffffff));
      }

      .kind-pill.replace {
        color: var(--vscode-editorWarning-foreground, #92400e);
        border-color: color-mix(in srgb, var(--vscode-editorWarning-foreground, #b45309) 45%, transparent);
        background: color-mix(in srgb, var(--vscode-editorWarning-foreground, #b45309) 14%, var(--vscode-editor-background, #ffffff));
      }

      .block-body {
        white-space: pre-wrap;
        overflow-wrap: anywhere;
        font-size: 0.9em;
        line-height: 1.45;
      }

      .block-body.md {
        white-space: normal;
      }

      .block-body.md > :first-child {
        margin-top: 0;
      }

      .block-body.md > :last-child {
        margin-bottom: 0;
      }

      .preview-card {
        padding: 12px 15px;
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        background: var(--vscode-editor-background, #ffffff);
        line-height: 1.5;
      }

      details.diff-disclosure {
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        padding: 8px 11px;
        background: var(--vscode-sideBar-background, #f8fafc);
      }

      details.diff-disclosure > summary {
        cursor: pointer;
        font-size: 0.86em;
        font-weight: 600;
        color: var(--escurel-muted);
        user-select: none;
      }

      .diff-content {
        margin-top: 10px;
        display: flex;
        flex-direction: column;
        gap: 8px;
      }

      .diff-content pre {
        margin: 0;
        padding: 10px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-textCodeBlock-background, #f1f5f9);
        overflow: auto;
        white-space: pre-wrap;
        font-size: 0.84em;
      }

      .tech-meta {
        margin: 0;
        font-size: 0.82em;
        color: var(--escurel-muted);
        display: grid;
        grid-template-columns: max-content 1fr;
        gap: 2px 10px;
      }

      .tech-meta dt {
        font-weight: 600;
      }

      .tech-meta dd {
        margin: 0;
        font-family: var(--vscode-editor-font-family, ui-monospace, SFMono-Regular, monospace);
        overflow-wrap: anywhere;
      }

      /* ── Material Design 3 mobile rules (48×48dp targets, 8dp gaps, rem scaling) ── */
      :host([compact-mobile]) {
        font-size: 1rem;
      }
      :host([compact-mobile]) .headline {
        font-family: var(--font-display, Georgia, serif);
        font-size: 1.25rem;
        line-height: 1.3;
      }
      :host([compact-mobile]) .verdict-pill,
      :host([compact-mobile]) .reason-label,
      :host([compact-mobile]) .field-label,
      :host([compact-mobile]) .block-kind,
      :host([compact-mobile]) .kind-pill,
      :host([compact-mobile]) .tech-meta,
      :host([compact-mobile]) .tech-meta dt,
      :host([compact-mobile]) .tech-meta dd,
      :host([compact-mobile]) .chip {
        font-size: 0.75rem;
        line-height: 1.3;
      }
      :host([compact-mobile]) .meta,
      :host([compact-mobile]) .reason-callout,
      :host([compact-mobile]) .block-title,
      :host([compact-mobile]) .block-preview,
      :host([compact-mobile]) .diff-content pre,
      :host([compact-mobile]) details.diff-disclosure > summary {
        font-size: 0.875rem;
        line-height: 1.45;
      }
      :host([compact-mobile]) .summary,
      :host([compact-mobile]) .field-val,
      :host([compact-mobile]) .val-from,
      :host([compact-mobile]) .val-to,
      :host([compact-mobile]) .val-arrow,
      :host([compact-mobile]) .preview-card {
        font-size: 1rem;
        line-height: 1.45;
      }
      :host([compact-mobile]) .field-label {
        color: var(--vscode-foreground, #0f172a);
        opacity: 0.85;
      }
      :host([compact-mobile]) button,
      :host([compact-mobile]) details.diff-disclosure > summary {
        min-height: 48px;
        min-width: 48px;
        padding: 10px 14px;
        font-size: 0.9375rem;
        border-radius: 12px;
      }
      :host([compact-mobile]) .hero-top {
        flex-wrap: wrap;
      }
      :host([compact-mobile]) .actions,
      :host([compact-mobile]) .tabs,
      :host([compact-mobile]) .sub-tabs,
      :host([compact-mobile]) .card-actions {
        gap: 8px;
        flex-wrap: wrap;
        max-width: 100%;
        width: 100%;
        flex: 1 1 100%;
      }
      :host([compact-mobile]) .actions {
        display: grid;
        grid-template-columns: repeat(2, minmax(0, 1fr));
        gap: 8px;
        width: 100%;
        flex: 1 1 100%;
      }
      :host([compact-mobile]) button.draft-approve {
        grid-column: 1 / -1;
        grid-row: 1;
        order: 0;
        width: 100%;
      }
      :host([compact-mobile]) button.ghost {
        color: var(--vscode-foreground, #0f172a);
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        background: var(--vscode-editor-background, #ffffff);
        width: 100%;
      }
      :host([compact-mobile]) button.draft-discard {
        margin-left: 0;
        width: 100%;
      }
      :host([compact-mobile]) .reject-confirm-row {
        grid-column: 1 / -1;
        display: grid;
        grid-template-columns: repeat(2, minmax(0, 1fr));
        gap: 8px;
        width: 100%;
      }
      :host([compact-mobile]) .sr-only {
        position: absolute;
        width: 1px;
        height: 1px;
        overflow: hidden;
        clip-path: inset(50%);
        white-space: nowrap;
      }
      .reject-confirm-row {
        display: inline-flex;
        align-items: center;
        gap: 8px;
        flex-wrap: wrap;
      }
      button.danger-solid {
        background: var(--escurel-danger-solid-bg, #b91c1c);
        color: var(--escurel-danger-solid-fg, #ffffff);
        border-color: transparent;
        font-weight: 600;
      }
      button.draft-discard {
        color: var(--vscode-errorForeground, #b91c1c);
        border-color: color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 55%, transparent);
      }
    `,
  ];

  override willUpdate(changed: PropertyValues<this>): void {
    if (changed.has('draft') || changed.has('diff')) {
      const nextKey = `${this.draft?.draft_id ?? ''}::${this.draft?.content_sha256 ?? ''}`;
      if (nextKey !== this.lastDraftKey) {
        this.lastDraftKey = nextKey;
        this.resetEditState();
        if (this.draft) {
          const brief = buildApprovalBrief(this.draft, this.diff, this.targetTitle);
          this.activeTab = brief.defaultTab;
        }
      }
    }
  }

  private resetEditState(): void {
    this.editOpen = false;
    this.confirmingDiscard = false;
    const fields = this.draft ? extractEditableFrontmatterFields(this.draft.content ?? '') : [];
    const orig: Record<string, string> = {};
    const order: string[] = [];
    for (const f of fields) {
      if (!(f.key in orig)) order.push(f.key);
      orig[f.key] = f.value;
    }
    this.fieldOrder = order;
    this.originalFields = orig;
    this.fieldDrafts = { ...orig };
    this.cachedEditedKey = '';
    this.cachedEditedContent = undefined;
  }

  private get dirtyEdits(): Record<string, string> {
    const edits: Record<string, string> = {};
    for (const key of this.fieldOrder) {
      const cur = this.fieldDrafts[key] ?? '';
      const orig = this.originalFields[key] ?? '';
      if (cur !== orig) edits[key] = cur;
    }
    return edits;
  }

  /** Returns the modified markdown when the user edited any field, or undefined if untouched. */
  getEditedContent(): string | undefined {
    if (!this.draft) return undefined;
    const edits = this.dirtyEdits;
    if (Object.keys(edits).length === 0) return undefined;
    const cacheKey = `${this.lastDraftKey}::${JSON.stringify(edits)}`;
    if (cacheKey === this.cachedEditedKey) return this.cachedEditedContent;
    const computed = applyFrontmatterFieldEdits(this.draft.content ?? '', edits);
    this.cachedEditedKey = cacheKey;
    this.cachedEditedContent = computed;
    return computed;
  }

  private emitApprove(): void {
    if (!this.draft || this.busy) return;
    const editedContent = this.getEditedContent();
    this.dispatchEvent(
      new CustomEvent<DraftApproveEventDetail>('draft-approve', {
        detail: {
          draft: this.draft,
          ...(editedContent !== undefined ? { editedContent } : {}),
        },
        bubbles: true,
        composed: true,
      }),
    );
  }

  private emitDiscard(): void {
    if (!this.draft || this.busy) return;
    this.dispatchEvent(
      new CustomEvent<DraftDiscardEventDetail>('draft-discard', {
        detail: { draft: this.draft },
        bubbles: true,
        composed: true,
      }),
    );
  }

  private onDraftTabKey(e: KeyboardEvent): void {
    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
    e.preventDefault();
    const next = this.activeTab === 'changes' ? 'preview' : 'changes';
    this.activeTab = next;
    void this.updateComplete.then(() => {
      this.renderRoot.querySelector<HTMLElement>(`#draft-tab-${next}`)?.focus();
    });
  }

  private formatAuthor(author: string | undefined): string {
    const raw = (author ?? '').trim();
    if (!raw || raw === 'anonymous') return 'Local agent';
    if (raw === 'agent:assistant') return 'Assistant';
    if (raw.startsWith('agent:')) {
      const name = raw.slice('agent:'.length).replace(/[_-]+/g, ' ').trim();
      return name ? name.charAt(0).toUpperCase() + name.slice(1) : 'Assistant';
    }
    return raw;
  }

  private formatDraftTime(iso: string | undefined): string {
    if (!iso) return '';
    if (this.compactMobile) {
      const d = new Date(iso);
      if (!Number.isNaN(d.getTime())) {
        return d.toLocaleString(undefined, {
          month: 'short',
          day: 'numeric',
          hour: '2-digit',
          minute: '2-digit',
          hour12: false,
        });
      }
    }
    return formatDateTime(iso);
  }

  override render() {
    const draft = this.draft;
    if (!draft) return nothing;

    const brief = buildApprovalBrief(draft, this.diff, this.targetTitle);
    const diffView = this.diff ? formatDraftDiff(this.diff) : undefined;
    const displayAuthor = this.formatAuthor(draft.author);
    const dirty = this.dirtyEdits;
    const hasEdits = Object.keys(dirty).length > 0;
    const approveCta = hasEdits ? 'Approve with edit' : brief.approveLabel;

    const fieldCount = diffView ? diffView.frontmatterChanges.length : brief.keyFields.length;
    const lineCount = diffView
      ? countPreviewLines(diffView.blockChanges.map((b) => b.preview))
      : brief.renderedBody
        ? brief.renderedBody.split(/\r?\n/).length
        : 0;
    const diffSummaryLabel = `Diff (${fieldCount} field${fieldCount === 1 ? '' : 's'} · ${lineCount} line${lineCount === 1 ? '' : 's'})`;

    const hasBodyPreview = Boolean(brief.renderedBody);
    const hasDraftViz = hasBodyPreview && hasVizBlocks(brief.renderedBody);
    const showBlockChanges = !brief.isNewPage && brief.blockChanges.length > 0;
    const resolvedTab =
      this.activeTab === 'changes' && !showBlockChanges && hasBodyPreview
        ? 'preview'
        : this.activeTab;

    return html`
      <div class="card" data-draft-review=${draft.draft_id}>
        <section class=${`hero is-${brief.verdict}`} aria-label="Approval brief">
          <div class="hero-top">
            <div class="hero-main">
              <div class="verdict-row">
                <span class=${`verdict-pill is-${brief.verdict}`}>${brief.verdictLabel}</span>
                <span class="muted">
                  Proposed by ${displayAuthor}${draft.created_at ? ` · ${this.formatDraftTime(draft.created_at)}` : ''}
                </span>
              </div>
              <h2 class="headline">${brief.headline}</h2>
              <p class="impact">${brief.effectSummary}</p>
            </div>
            <div class="actions">
              ${this.fieldOrder.length > 0
                ? html`<button
                    type="button"
                    class="ghost"
                    data-action="toggle-edit"
                    aria-expanded=${this.editOpen ? 'true' : 'false'}
                    ?disabled=${this.busy}
                    @click=${() => {
                      this.editOpen = !this.editOpen;
                    }}
                  >
                    ${this.editOpen ? 'Done editing' : 'Correct a field'}
                  </button>`
                : nothing}
              <button
                type="button"
                class="primary draft-approve"
                ?disabled=${this.busy}
                @click=${() => this.emitApprove()}
              >
                ${this.busy && this.busyAction === 'approve'
                  ? html`<span class="escurel-spinner" aria-hidden="true"></span>Approving…`
                  : approveCta}
              </button>
              ${this.confirmingDiscard
                ? html`<span class="reject-confirm-row" role="group" aria-label="Confirm reject">
                    <button
                      type="button"
                      class="ghost"
                      ?disabled=${this.busy}
                      @click=${() => {
                        this.confirmingDiscard = false;
                      }}
                    >
                      Cancel
                    </button>
                    <button
                      type="button"
                      class="danger-solid"
                      ?disabled=${this.busy}
                      @click=${() => {
                        this.confirmingDiscard = false;
                        this.emitDiscard();
                      }}
                    >
                      Confirm reject
                    </button>
                  </span>`
                : html`<button
                    type="button"
                    class="draft-discard"
                    ?disabled=${this.busy}
                    @click=${() => {
                      if (this.compactMobile) {
                        this.confirmingDiscard = true;
                      } else {
                        this.emitDiscard();
                      }
                    }}
                  >
                    ${this.busy && this.busyAction === 'discard'
                      ? html`<span class="escurel-spinner" aria-hidden="true"></span>Rejecting…`
                      : 'Reject'}
                  </button>`}
            </div>
          </div>
          ${brief.reason
            ? html`<div class="reason-callout">
                <span class="reason-label">Why</span>
                <span>${brief.reason}</span>
              </div>`
            : nothing}
        </section>

        ${this.diffError
          ? html`<div class="banner error" role="alert">
              Could not load diff: ${this.diffError} Review the proposed Markdown below.
            </div>`
          : nothing}
        ${brief.baseMoved
          ? html`<div class="banner warn">Target changed since draft — promotion may need a merge.</div>`
          : nothing}
        ${hasDraftViz
          ? html`<div class="draft-viz-notice" role="note">
              Live visualization preview is disabled for unapproved drafts.
            </div>`
          : nothing}

        ${this.editOpen && this.fieldOrder.length > 0
          ? html`<section class="edit-panel" aria-label="Correct draft fields">
              <div class="section-heading">
                <span>Correct a field</span>
                ${hasEdits
                  ? html`<button
                      type="button"
                      class="ghost"
                      @click=${() => {
                        this.fieldDrafts = { ...this.originalFields };
                      }}
                    >
                      Reset edits
                    </button>`
                  : nothing}
              </div>
              <div class="edit-grid">
                ${this.fieldOrder.map(
                  (key) => html`
                    <div class="edit-field">
                      <label for=${`draft-edit-${draft.draft_id}-${key}`}>${key}</label>
                      <input
                        id=${`draft-edit-${draft.draft_id}-${key}`}
                        type="text"
                        class=${dirty[key] !== undefined ? 'is-dirty' : ''}
                        data-edit-field=${key}
                        .value=${this.fieldDrafts[key] ?? ''}
                        @input=${(e: Event) => {
                          this.fieldDrafts = {
                            ...this.fieldDrafts,
                            [key]: (e.target as HTMLInputElement).value,
                          };
                        }}
                      />
                    </div>
                  `,
                )}
              </div>
            </section>`
          : nothing}

        ${brief.keyFields.length
          ? html`<div class="fields-grid">
              ${brief.keyFields.map(
                (f) => html`
                  <div class=${`field-card ${f.kind}`}>
                    <span class="field-label" title=${f.key}>${f.label}</span>
                    <span class="field-value">
                      ${f.kind === 'changed'
                        ? html`<span class="sr-only">changed from </span><del class="field-from">${formatApprovalFieldValue(f.key, f.fromText) || '—'}</del><span class="sr-only"> to </span><ins class="field-to" style="text-decoration: none;">→ ${formatApprovalFieldValue(f.key, f.toText) || '—'}</ins>`
                        : f.kind === 'removed'
                          ? html`<span class="sr-only">removed </span><del class="field-from">${formatApprovalFieldValue(f.key, f.fromText) || '—'}</del>`
                          : f.kind === 'added'
                            ? html`<span class="sr-only">added </span><ins class="field-to" style="text-decoration: none;">+ ${formatApprovalFieldValue(f.key, f.toText) || '—'}</ins>`
                            : html`${formatApprovalFieldValue(f.key, f.toText) || '—'}`}
                    </span>
                  </div>
                `,
              )}
            </div>`
          : nothing}

        ${showBlockChanges || hasBodyPreview
          ? html`
              ${showBlockChanges && hasBodyPreview
                ? html`<div class="tabs" role="tablist" aria-label="Draft content view" @keydown=${this.onDraftTabKey}>
                    <button
                      type="button"
                      id="draft-tab-changes"
                      role="tab"
                      aria-controls="draft-panel-changes"
                      tabindex=${resolvedTab === 'changes' ? '0' : '-1'}
                      aria-selected=${resolvedTab === 'changes' ? 'true' : 'false'}
                      class=${`tab-btn${resolvedTab === 'changes' ? ' active' : ''}`}
                      @click=${() => {
                        this.activeTab = 'changes';
                      }}
                    >
                      Changes (${brief.blockChanges.length})
                    </button>
                    <button
                      type="button"
                      id="draft-tab-preview"
                      role="tab"
                      aria-controls="draft-panel-preview"
                      tabindex=${resolvedTab === 'preview' ? '0' : '-1'}
                      aria-selected=${resolvedTab === 'preview' ? 'true' : 'false'}
                      class=${`tab-btn${resolvedTab === 'preview' ? ' active' : ''}`}
                      @click=${() => {
                        this.activeTab = 'preview';
                      }}
                    >
                      Preview
                    </button>
                  </div>`
                : nothing}
              ${resolvedTab === 'changes' && showBlockChanges
                ? html`<div id="draft-panel-changes" role="tabpanel" aria-labelledby="draft-tab-changes">${brief.blockChanges.map(
                    (blk) => html`
                      <div class="block-card">
                        <div class="block-head">
                          <span class=${`kind-pill ${blk.kind}`}>${blk.kindLabel}</span>
                          <span>${blk.anchor}</span>
                        </div>
                        <div class="block-body md">${renderMarkdown(blk.preview)}</div>
                      </div>
                    `,
                  )}</div>`
                : hasBodyPreview
                  ? html`<div id="draft-panel-preview" role="tabpanel" aria-labelledby="draft-tab-preview" class="preview-card md">${renderMarkdown(brief.renderedBody)}</div>`
                  : nothing}
            `
          : nothing}

        <details class="diff-disclosure">
          <summary>${diffSummaryLabel}</summary>
          <div class="diff-content">
            ${diffView && diffView.frontmatterChanges.length
              ? html`<div class="fields-grid">
                  ${diffView.frontmatterChanges.map(
                    (c) => html`
                      <div class=${`field-card ${c.kind}`}>
                        <span class="field-label">${c.key}</span>
                        <span class="field-value">
                          ${c.kind === 'changed'
                            ? html`<span class="field-from">${c.fromText || '—'}</span><span class="field-to">→ ${c.toText || '—'}</span>`
                            : c.kind === 'removed'
                              ? html`<span class="field-from">${c.fromText || '—'}</span>`
                              : html`<span class="field-to">+ ${c.toText || '—'}</span>`}
                        </span>
                      </div>
                    `,
                  )}
                </div>`
              : nothing}
            <dl class="tech-meta">
              <dt>Target</dt>
              <dd>${draft.target_page_id}</dd>
              <dt>Draft ID</dt>
              <dd>${draft.draft_id}</dd>
              ${draft.base_sha256
                ? html`<dt>Base SHA</dt><dd>${draft.base_sha256.slice(0, 16)}</dd>`
                : nothing}
            </dl>
            <pre>${hasEdits ? this.getEditedContent() : draft.content}</pre>
          </div>
        </details>
      </div>
    `;
  }
}

if (!customElements.get('escurel-draft-review')) {
  customElements.define('escurel-draft-review', EscurelDraftReview);
}
