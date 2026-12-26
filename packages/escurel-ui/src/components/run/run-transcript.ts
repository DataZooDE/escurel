import { LitElement, css, html, nothing, type PropertyValues, type TemplateResult } from 'lit';
import { property, state } from 'lit/decorators.js';
import type { TranscriptKind, TranscriptRecord, TranscriptState } from '../../shared/protocol';
import { formatElapsed } from '../../shared/time';
import {
  transcriptCategory,
  tryParseJsonPayload,
  type TranscriptCategory,
} from '../../shared/transcript';
import { theme } from '../../theme/theme.css';
import { markdownStyles, renderMarkdown } from '../shared/markdown-view';

interface KindMeta {
  kind: TranscriptKind;
  glyph: string;
  word: string;
  plural: string;
}

/** Each kind has a glyph AND a word: a kind is never told by its colour or shape alone. */
const KINDS: KindMeta[] = [
  { kind: 'tool_call', glyph: '→', word: 'Tool call', plural: 'Tool calls' },
  { kind: 'tool_result', glyph: '←', word: 'Result', plural: 'Results' },
  { kind: 'message', glyph: '¶', word: 'Message', plural: 'Messages' },
  { kind: 'thinking', glyph: '◦', word: 'Thinking', plural: 'Thinking' },
  { kind: 'progress', glyph: '·', word: 'Progress', plural: 'Progress' },
  { kind: 'system', glyph: 'i', word: 'System', plural: 'System' },
  { kind: 'result', glyph: '✓', word: 'Result', plural: 'Final results' },
  { kind: 'error', glyph: '!', word: 'Error', plural: 'Errors' },
  { kind: 'stderr', glyph: '!', word: 'Stderr', plural: 'Stderr' },
  { kind: 'command', glyph: '$', word: 'Command', plural: 'Commands' },
];
const META = new Map<TranscriptKind, KindMeta>(KINDS.map((k) => [k.kind, k]));
const FALLBACK_META: KindMeta = { kind: 'message', glyph: '¶', word: 'Message', plural: 'Messages' };

type FilterCategory = 'all' | TranscriptCategory;
type ViewMode = 'pretty' | 'raw';

const MARKDOWN_HINT = /(?:^|\n)(?:#{1,6} |[-*+] |\d+[.)] |> |```|---)|\*\*|`|\[[^\]]+\]\([^)]+\)|\[\[[^\]]+\]\]|\n\n/;

function kindMeta(kind: TranscriptKind): KindMeta {
  return META.get(kind) ?? FALLBACK_META;
}

function recordRole(r: TranscriptRecord): string {
  if (r.kind === 'message') {
    const n = r.name?.trim().toLowerCase();
    if (n === 'thinking' || n === 'result' || n === 'progress') return n;
  }
  if (r.kind === 'error' && r.name?.trim().toLowerCase() === 'stderr') return 'stderr';
  return r.kind;
}

function isErrorRecord(r: TranscriptRecord): boolean {
  return r.kind === 'error' || r.kind === 'stderr';
}

function isToolRecord(r: TranscriptRecord): boolean {
  return r.kind === 'tool_call' || r.kind === 'tool_result' || r.kind === 'command';
}

function displayBadgeWord(r: TranscriptRecord): { glyph: string; word: string } {
  const role = recordRole(r);
  switch (role) {
    case 'thinking':
      return { glyph: '◦', word: 'Thinking' };
    case 'progress':
      return { glyph: '·', word: 'Progress' };
    case 'result':
      return { glyph: '✓', word: 'Final result' };
    case 'stderr':
      return { glyph: '!', word: 'Stderr' };
    default: {
      const m = kindMeta(r.kind);
      return { glyph: m.glyph, word: m.word };
    }
  }
}

function firstLinePreview(text: string, max = 120): string {
  const first = text.replace(/\r\n?/g, '\n').split('\n').find((l) => l.trim().length > 0)?.trim() ?? '';
  if (first.length <= max) return first;
  return `${first.slice(0, max - 1)}…`;
}

function renderToolName(name: string, title: string): TemplateResult {
  const match = /^(mcp__[^_]+__)(.+)$/.exec(name);
  if (match) {
    return html`<span class="name" title=${title}
      ><span class="name-ns">${match[1]}</span>${match[2]}</span
    >`;
  }
  return html`<span class="name" title=${title}>${name}</span>`;
}

function renderRichText(text: string): TemplateResult {
  if (!text) return html``;
  if (MARKDOWN_HINT.test(text)) {
    return html`<div class="summary md">${renderMarkdown(text)}</div>`;
  }
  return html`<div class="summary plain-text">${text}</div>`;
}

function serializeRawJsonl(state: Extract<TranscriptState, { status: 'ready' }>): string {
  if (state.raw !== undefined) return state.raw;
  return state.records
    .map((r) => {
      if (r.rawLine) return r.rawLine;
      const obj: Record<string, unknown> = {
        ...(r.ts ? { ts: r.ts } : {}),
        attempt: r.attempt,
        kind: r.kind,
        ...(r.name ? { name: r.name } : {}),
        ...(r.digest ? { args_digest: r.digest } : {}),
        summary: r.summary,
        ...(r.text ? { text: r.text } : {}),
      };
      return JSON.stringify(obj);
    })
    .join('\n');
}

function serializePrettyText(records: readonly TranscriptRecord[]): string {
  return records
    .map((r) => {
      const offset = r.offsetMs !== undefined ? `+${formatElapsed(r.offsetMs, { tenths: true })} ` : '';
      const badge = displayBadgeWord(r).word;
      const name = r.name && !['thinking', 'result', 'progress', 'stderr'].includes(r.name) ? ` ${r.name}` : '';
      const body = r.detail ?? r.text ?? r.summary;
      return `[attempt ${r.attempt}] ${offset}${badge}${name}: ${body}`.trim();
    })
    .join('\n');
}

/**
 * Structured, calm activity log for a run transcript: grouped by attempt, rendered with Markdown
 * for assistant output, collapsible formatted JSON disclosures for tool calls/results, filterable
 * by category/kind/search, switchable between Pretty & Raw JSONL, and steppable for replay.
 */
export class EscurelRunTranscript extends LitElement {
  static styles = [
    theme,
    markdownStyles,
    css`
      :host {
        display: block;
      }

      .toolbar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        padding: 8px 10px;
        margin: 0 0 8px;
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        background: var(--vscode-sideBar-background, var(--vscode-editorWidget-background, #f8fafc));
      }

      .segmented {
        display: inline-flex;
        border: 1px solid var(--escurel-border);
        border-radius: 6px;
        overflow: hidden;
        background: var(--vscode-editor-background, #ffffff);
      }

      .segmented button {
        font: inherit;
        font-size: 0.88em;
        border: 0;
        border-radius: 0;
        padding: 4px 9px;
        background: transparent;
        color: var(--escurel-muted);
        cursor: pointer;
        display: inline-flex;
        align-items: center;
        gap: 4px;
        white-space: nowrap;
      }

      .segmented button + button {
        border-left: 1px solid var(--escurel-border);
      }

      .segmented button:hover {
        background: var(--vscode-list-hoverBackground, rgba(15, 23, 42, 0.04));
        color: var(--vscode-foreground);
      }

      .segmented button[aria-pressed='true'] {
        background: var(--vscode-list-inactiveSelectionBackground, rgba(11, 79, 74, 0.09));
        color: var(--vscode-foreground);
        font-weight: 600;
      }

      .pill-count {
        font-size: 0.85em;
        color: var(--escurel-muted);
        font-variant-numeric: tabular-nums;
      }

      .tx-search {
        flex: 1 1 160px;
        min-width: 120px;
        max-width: 280px;
        font: inherit;
        font-size: 0.9em;
        padding: 4px 8px;
        border-radius: 6px;
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        background: var(--vscode-input-background, var(--vscode-editor-background, #ffffff));
        color: var(--vscode-input-foreground, var(--vscode-foreground));
      }

      .tx-search:focus-visible {
        outline: 2px solid var(--vscode-focusBorder);
        outline-offset: -1px;
      }

      .toolbar-right {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        margin-left: auto;
      }

      .tx-btn {
        font: inherit;
        font-size: 0.88em;
        color: var(--vscode-button-secondaryForeground, var(--vscode-foreground));
        background: var(--vscode-button-secondaryBackground, var(--vscode-editor-background));
        border: 1px solid var(--vscode-button-border, var(--escurel-border));
        border-radius: 6px;
        padding: 4px 10px;
        cursor: pointer;
        white-space: nowrap;
      }

      .tx-btn:hover:not([aria-disabled='true']) {
        background: var(--vscode-button-secondaryHoverBackground, var(--vscode-list-hoverBackground));
      }

      button:focus-visible,
      summary:focus-visible,
      .records:focus-visible {
        outline: 2px solid var(--vscode-focusBorder);
        outline-offset: 2px;
      }

      button[aria-disabled='true'] {
        opacity: 0.55;
        cursor: not-allowed;
      }

      .subtoolbar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
        margin: 0 0 10px;
        font-size: 0.85em;
      }

      .kinds {
        display: flex;
        flex-wrap: wrap;
        gap: 4px;
      }

      .kind-filter {
        font: inherit;
        color: var(--vscode-foreground);
        background: transparent;
        border: 1px solid var(--escurel-border);
        border-radius: 999px;
        padding: 1px 8px;
        cursor: pointer;
      }

      .kind-filter:hover {
        background: var(--vscode-list-hoverBackground, rgba(15, 23, 42, 0.04));
      }

      .kind-filter[aria-pressed='false'] {
        background: transparent;
        color: var(--escurel-muted);
        text-decoration: line-through;
        opacity: 0.72;
      }

      .stepper {
        display: flex;
        align-items: center;
        gap: 6px;
        margin-left: auto;
      }

      .stepper button {
        font: inherit;
        color: var(--vscode-button-secondaryForeground, var(--vscode-foreground));
        background: var(--vscode-button-secondaryBackground, transparent);
        border: 1px solid var(--vscode-button-border, var(--escurel-border));
        border-radius: 6px;
        padding: 2px 8px;
        cursor: pointer;
      }

      .step-status,
      .match-count {
        color: var(--escurel-muted);
        font-variant-numeric: tabular-nums;
      }

      .records {
        list-style: none;
        margin: 0;
        padding: 0;
        display: flex;
        flex-direction: column;
        gap: 6px;
      }

      .attempt-divider {
        display: flex;
        align-items: center;
        gap: 10px;
        margin: 8px 0 2px;
        color: var(--escurel-muted);
        font-size: 0.8em;
        font-weight: 600;
        text-transform: uppercase;
        letter-spacing: 0.04em;
      }

      .attempt-divider:first-child {
        margin-top: 0;
      }

      .attempt-divider::after {
        content: '';
        flex: 1;
        height: 1px;
        background: var(--escurel-border);
      }

      .record {
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        padding: 8px 12px;
        background: var(--vscode-editor-background, #ffffff);
      }

      .record[aria-current='step'] {
        background: var(--vscode-list-inactiveSelectionBackground);
        outline: 1px solid var(--vscode-focusBorder);
      }

      .record[data-role='thinking'],
      .record[data-role='progress'],
      .record[data-role='system'] {
        background: var(--vscode-sideBar-background, rgba(15, 23, 42, 0.02));
      }

      .record[data-role='result'] {
        border-left: 3px solid color-mix(in srgb, var(--escurel-run, #047857) 58%, transparent);
      }

      .record.error {
        border-color: color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 30%, var(--escurel-border));
        border-left: 3px solid color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 68%, transparent);
        background: color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 4%, var(--vscode-editor-background, #ffffff));
      }

      .record-head {
        display: flex;
        flex-wrap: wrap;
        align-items: baseline;
        gap: 6px 10px;
        margin-bottom: 4px;
      }

      .kind {
        font-weight: 600;
        font-size: 0.88em;
        white-space: nowrap;
        color: var(--vscode-foreground);
      }

      .record[data-role='thinking'] .kind,
      .record[data-role='progress'] .kind,
      .record[data-role='system'] .kind {
        color: var(--escurel-muted);
      }

      .record.error .kind {
        color: var(--vscode-errorForeground);
      }

      .glyph {
        display: inline-block;
        width: 1.1em;
        margin-right: 3px;
        text-align: center;
        opacity: 0.8;
      }

      .name {
        font-family: var(--vscode-editor-font-family, ui-monospace, SFMono-Regular, monospace);
        font-size: 0.9em;
        font-weight: 600;
        padding: 1px 6px;
        border-radius: 5px;
        background: var(--vscode-textCodeBlock-background, rgba(15, 23, 42, 0.05));
        overflow-wrap: anywhere;
      }

      .name-ns {
        font-weight: 400;
        color: var(--escurel-muted);
      }

      .record-meta-right {
        margin-left: auto;
        display: inline-flex;
        align-items: baseline;
        gap: 8px;
        white-space: nowrap;
        color: var(--escurel-muted);
        font-size: 0.84em;
        font-variant-numeric: tabular-nums;
      }

      .offset,
      .when {
        color: var(--escurel-muted);
        font-variant-numeric: tabular-nums;
      }

      .summary {
        line-height: 1.55;
        overflow-wrap: anywhere;
      }

      .summary.plain-text {
        white-space: pre-wrap;
      }

      .record.error .summary {
        color: var(--vscode-foreground);
      }

      .tool-disclosure,
      .thinking-disclosure {
        margin: 0;
      }

      .tool-disclosure > summary,
      .thinking-disclosure > summary {
        list-style: none;
        display: flex;
        flex-wrap: wrap;
        align-items: baseline;
        gap: 6px 8px;
        cursor: pointer;
        user-select: none;
      }

      .tool-disclosure > summary::-webkit-details-marker,
      .thinking-disclosure > summary::-webkit-details-marker {
        display: none;
      }

      .chevron {
        display: inline-block;
        font-size: 0.78em;
        color: var(--escurel-muted);
        transition: transform 0.14s ease;
      }

      details[open] > summary .chevron {
        transform: rotate(90deg);
      }

      .tool-preview {
        flex: 1 1 180px;
        min-width: 0;
        color: var(--escurel-muted);
        font-family: var(--vscode-editor-font-family, ui-monospace, SFMono-Regular, monospace);
        font-size: 0.88em;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }

      .tool-body,
      .thinking-body {
        margin-top: 8px;
        padding-top: 8px;
        border-top: 1px solid var(--escurel-border);
      }

      .tx-json,
      .tx-body-text,
      .tx-raw {
        margin: 0;
        padding: 10px 12px;
        border-radius: 6px;
        background: var(--vscode-textCodeBlock-background, rgba(15, 23, 42, 0.04));
        font-family: var(--vscode-editor-font-family, ui-monospace, SFMono-Regular, monospace);
        font-size: 0.88em;
        line-height: 1.48;
        white-space: pre-wrap;
        overflow-wrap: anywhere;
        overflow: auto;
        max-height: 24em;
      }

      .tx-raw {
        border: 1px solid var(--escurel-border);
        max-height: 44em;
      }

      .tx-digest {
        margin-top: 6px;
        font-size: 0.8em;
        color: var(--escurel-muted);
        font-family: var(--vscode-editor-font-family, ui-monospace, SFMono-Regular, monospace);
      }

      .note {
        color: var(--escurel-muted);
      }

      .empty-card {
        padding: 20px 16px;
        border: 1px dashed var(--escurel-border);
        border-radius: 8px;
        background: var(--vscode-sideBar-background, transparent);
        display: flex;
        flex-direction: column;
        align-items: flex-start;
        gap: 10px;
      }

      .transcript-empty {
        margin: 0;
        color: var(--escurel-muted);
      }

      .transcript-empty.failed {
        color: var(--vscode-errorForeground);
      }

      .empty-actions {
        display: flex;
        flex-wrap: wrap;
        gap: 8px;
      }
    `,
  ];

  @property({ attribute: false }) state?: TranscriptState;
  @property({ type: String }) runId = '';
  @property({ type: Boolean }) showLocalLogAction = false;

  @state() private category: FilterCategory = 'all';
  @state() private hiddenKinds = new Set<TranscriptKind>();
  @state() private searchQuery = '';
  @state() private viewMode: ViewMode = 'pretty';
  @state() private copied = false;
  /** The record the replay stands on, or `undefined` while every record is shown. */
  @state() private cursor: number | undefined;

  private copyTimer?: ReturnType<typeof setTimeout>;

  override disconnectedCallback(): void {
    clearTimeout(this.copyTimer);
    super.disconnectedCallback();
  }

  protected override willUpdate(changed: PropertyValues<this>): void {
    if (changed.has('state') && this.state?.status !== 'ready') {
      this.cursor = undefined;
    }
  }

  private matchesSearch(r: TranscriptRecord, q: string): boolean {
    if (!q) return true;
    const hay = [r.name, r.summary, r.text, r.detail, r.kind, r.ts, r.digest]
      .filter(Boolean)
      .join('\n')
      .toLowerCase();
    return hay.includes(q);
  }

  private shown(records: TranscriptRecord[]): TranscriptRecord[] {
    const q = this.searchQuery.trim().toLowerCase();
    return records.filter((r) => {
      if (this.category !== 'all' && transcriptCategory(r.kind) !== this.category) return false;
      if (this.hiddenKinds.has(r.kind)) return false;
      return this.matchesSearch(r, q);
    });
  }

  private selectCategory(cat: FilterCategory): void {
    this.category = cat;
    if (cat === 'all') {
      this.hiddenKinds = new Set();
    }
    this.cursor = undefined;
  }

  private toggleKind(kind: TranscriptKind): void {
    const next = new Set(this.hiddenKinds);
    if (next.has(kind)) next.delete(kind);
    else next.add(kind);
    this.hiddenKinds = next;
    this.cursor = undefined;
  }

  private step(to: number, count: number): void {
    if (count === 0) return;
    this.cursor = Math.min(Math.max(0, to), count - 1);
  }

  /** Start the replay at the first record; the button pressed is replaced, so the focus moves to Next. */
  private async begin(count: number): Promise<void> {
    this.step(0, count);
    await this.updateComplete;
    this.renderRoot.querySelector<HTMLButtonElement>('.step-next')?.focus();
  }

  private onKey(event: KeyboardEvent, count: number): void {
    if (this.cursor === undefined) return;
    const moves: Record<string, number> = {
      ArrowRight: this.cursor + 1,
      ArrowDown: this.cursor + 1,
      ArrowLeft: this.cursor - 1,
      ArrowUp: this.cursor - 1,
      Home: 0,
      End: count - 1,
    };
    const to = moves[event.key];
    if (to === undefined) return;
    event.preventDefault();
    this.step(to, count);
  }

  private emitRetry(): void {
    this.dispatchEvent(
      new CustomEvent('escurel-transcript-retry', {
        detail: { runId: this.runId },
        bubbles: true,
        composed: true,
      }),
    );
  }

  private emitOpenRunnerLog(): void {
    this.dispatchEvent(
      new CustomEvent('escurel-open-runner-log', {
        detail: { runId: this.runId },
        bubbles: true,
        composed: true,
        cancelable: true,
      }),
    );
  }

  private async copyLog(
    ready: Extract<TranscriptState, { status: 'ready' }>,
    visible: readonly TranscriptRecord[],
  ): Promise<void> {
    const text =
      this.viewMode === 'raw' ? serializeRawJsonl(ready) : serializePrettyText(visible);
    try {
      await navigator.clipboard?.writeText(text);
    } catch {
      // Clipboard may be unavailable in headless tests; still confirm cleanly.
    }
    this.copied = true;
    clearTimeout(this.copyTimer);
    this.copyTimer = setTimeout(() => {
      this.copied = false;
    }, 1500);
  }

  private renderEmptyState(message: string, failed: boolean): TemplateResult {
    return html`<div class="empty-card">
      <p class="transcript-empty ${failed ? 'failed' : ''}" role=${failed ? 'alert' : 'status'}>
        ${message}
      </p>
      <div class="empty-actions">
        <button type="button" class="tx-btn tx-retry" @click=${() => this.emitRetry()}>
          Retry
        </button>
        ${this.showLocalLogAction
          ? html`<button
              type="button"
              class="tx-btn tx-open-runner-log"
              @click=${() => this.emitOpenRunnerLog()}
            >
              Open local runner.log
            </button>`
          : nothing}
      </div>
    </div>`;
  }

  private renderToolRecord(
    r: TranscriptRecord,
    showAttempt: boolean,
    isCurrentStep: boolean,
  ): TemplateResult {
    const badge = displayBadgeWord(r);
    const fullText = r.detail ?? r.text ?? r.summary;
    const jsonPayload = tryParseJsonPayload(fullText) ?? tryParseJsonPayload(r.summary);
    const preview = jsonPayload
      ? jsonPayload.compact
      : firstLinePreview(r.summary || fullText);
    const expandedBody = jsonPayload ? jsonPayload.pretty : fullText;
    const offset =
      r.offsetMs !== undefined ? `+${formatElapsed(r.offsetMs, { tenths: true })}` : '';

    return html`<li
      class="record ${isErrorRecord(r) ? 'error' : ''}"
      data-kind=${r.kind}
      data-role=${recordRole(r)}
      aria-current=${isCurrentStep ? 'step' : nothing}
    >
      <details class="tool-disclosure">
        <summary>
          <span class="chevron" aria-hidden="true">▸</span>
          <span class="kind"
            ><span class="glyph" aria-hidden="true">${badge.glyph}</span>${badge.word}</span
          >
          ${r.name ? renderToolName(r.name, r.digest ?? r.name) : nothing}
          ${preview ? html`<span class="tool-preview">${preview}</span>` : nothing}
          <span class="record-meta-right">
            ${showAttempt ? html`<span class="when">attempt ${r.attempt}</span>` : nothing}
            ${offset ? html`<span class="offset" title=${r.ts ?? ''}>${offset}</span>` : nothing}
          </span>
        </summary>
        <div class="tool-body">
          ${expandedBody
            ? html`<pre class=${jsonPayload ? 'tx-json' : 'tx-body-text'}>${expandedBody}</pre>`
            : r.digest
              ? html`<p class="note">
                  Arguments are digested for security; inspect the corresponding gateway call in
                  Detail for redacted summaries.
                </p>`
              : html`<p class="note">No payload recorded for this call.</p>`}
          ${r.digest ? html`<div class="tx-digest">Args digest: ${r.digest}</div>` : nothing}
        </div>
      </details>
    </li>`;
  }

  private renderThinkingRecord(
    r: TranscriptRecord,
    showAttempt: boolean,
    isCurrentStep: boolean,
  ): TemplateResult {
    const badge = displayBadgeWord(r);
    const fullText = r.text ?? r.summary;
    const preview = firstLinePreview(r.summary || fullText, 110);
    const shortInline = fullText.length <= 160 && !fullText.includes('\n');
    const offset =
      r.offsetMs !== undefined ? `+${formatElapsed(r.offsetMs, { tenths: true })}` : '';

    return html`<li
      class="record"
      data-kind=${r.kind}
      data-role=${recordRole(r)}
      aria-current=${isCurrentStep ? 'step' : nothing}
    >
      <details class="thinking-disclosure" ?open=${shortInline}>
        <summary>
          <span class="chevron" aria-hidden="true">▸</span>
          <span class="kind"
            ><span class="glyph" aria-hidden="true">${badge.glyph}</span>${badge.word}</span
          >
          ${!shortInline && preview ? html`<span class="tool-preview">${preview}</span>` : nothing}
          <span class="record-meta-right">
            ${showAttempt ? html`<span class="when">attempt ${r.attempt}</span>` : nothing}
            ${offset ? html`<span class="offset" title=${r.ts ?? ''}>${offset}</span>` : nothing}
          </span>
        </summary>
        <div class="thinking-body">${renderRichText(fullText)}</div>
      </details>
    </li>`;
  }

  private renderStandardRecord(
    r: TranscriptRecord,
    showAttempt: boolean,
    isCurrentStep: boolean,
  ): TemplateResult {
    const badge = displayBadgeWord(r);
    const role = recordRole(r);
    const fullText = r.text ?? r.summary;
    const hideSemanticName =
      r.name && ['thinking', 'result', 'progress', 'stderr'].includes(r.name.trim().toLowerCase());
    const offset =
      r.offsetMs !== undefined ? `+${formatElapsed(r.offsetMs, { tenths: true })}` : '';

    return html`<li
      class="record ${isErrorRecord(r) ? 'error' : ''}"
      data-kind=${r.kind}
      data-role=${role}
      aria-current=${isCurrentStep ? 'step' : nothing}
    >
      <div class="record-head">
        <span class="kind"
          ><span class="glyph" aria-hidden="true">${badge.glyph}</span>${badge.word}</span
        >
        ${r.name && !hideSemanticName ? renderToolName(r.name, r.digest ?? r.name) : nothing}
        <span class="record-meta-right">
          ${showAttempt ? html`<span class="when">attempt ${r.attempt}</span>` : nothing}
          ${offset ? html`<span class="offset" title=${r.ts ?? ''}>${offset}</span>` : nothing}
        </span>
      </div>
      ${isErrorRecord(r)
        ? html`<div class="summary plain-text">${fullText}</div>`
        : renderRichText(fullText)}
    </li>`;
  }

  override render() {
    const s = this.state;
    if (!s || s.status === 'loading')
      return html`<p class="note" role="status">Loading the transcript…</p>`;
    if (s.status !== 'ready') return this.renderEmptyState(s.message, s.status === 'error');
    if (s.records.length === 0) return this.renderEmptyState('The transcript is empty.', false);

    const all = this.shown(s.records);
    const stepping = this.viewMode === 'pretty' && this.cursor !== undefined;
    const visible = stepping ? all.slice(0, this.cursor! + 1) : all;
    const current = stepping ? all[this.cursor!] : undefined;
    const attempts = new Set(s.records.map((r) => r.attempt)).size;

    const counts = {
      all: s.records.length,
      output: s.records.filter((r) => transcriptCategory(r.kind) === 'output').length,
      tools: s.records.filter((r) => transcriptCategory(r.kind) === 'tools').length,
      errors: s.records.filter((r) => transcriptCategory(r.kind) === 'errors').length,
    };

    const rawText = this.viewMode === 'raw' ? serializeRawJsonl(s) : '';
    let lastAttempt: number | undefined;

    return html`
      <div class="toolbar">
        <div class="segmented" role="group" aria-label="Filter transcript">
          ${(
            [
              ['all', 'All', counts.all],
              ['output', 'Output', counts.output],
              ['tools', 'Tools', counts.tools],
              ['errors', 'Errors', counts.errors],
            ] as const
          ).map(
            ([cat, label, count]) => html`<button
              type="button"
              data-filter=${cat}
              aria-pressed=${this.category === cat ? 'true' : 'false'}
              @click=${() => this.selectCategory(cat)}
            >
              ${label}<span class="pill-count">${count}</span>
            </button>`,
          )}
        </div>
        <input
          type="search"
          class="tx-search"
          aria-label="Search transcript"
          placeholder="Search log…"
          .value=${this.searchQuery}
          @input=${(e: Event) => {
            this.searchQuery = (e.target as HTMLInputElement).value;
            this.cursor = undefined;
          }}
        />
        <div class="toolbar-right">
          ${this.searchQuery.trim()
            ? html`<span class="match-count">${all.length} of ${s.records.length}</span>`
            : nothing}
          <div class="segmented" role="group" aria-label="Transcript format">
            <button
              type="button"
              data-view="pretty"
              aria-pressed=${this.viewMode === 'pretty' ? 'true' : 'false'}
              @click=${() => {
                this.viewMode = 'pretty';
              }}
            >
              Pretty
            </button>
            <button
              type="button"
              data-view="raw"
              aria-pressed=${this.viewMode === 'raw' ? 'true' : 'false'}
              @click=${() => {
                this.viewMode = 'raw';
                this.cursor = undefined;
              }}
            >
              Raw
            </button>
          </div>
          <button
            type="button"
            class="tx-btn tx-copy"
            @click=${() => void this.copyLog(s, visible)}
          >
            ${this.copied ? 'Copied' : 'Copy'}
          </button>
        </div>
      </div>

      ${this.viewMode === 'raw'
        ? html`<pre class="tx-raw" aria-label="Raw JSONL transcript">${rawText}</pre>`
        : html`
            <div class="subtoolbar">
              <div class="kinds" role="group" aria-label="Show kinds">
                ${KINDS.map(({ kind, plural }) => {
                  const count = s.records.filter((r) => r.kind === kind).length;
                  return count
                    ? html`<button
                        type="button"
                        class="kind-filter"
                        aria-pressed=${this.hiddenKinds.has(kind) ? 'false' : 'true'}
                        @click=${() => this.toggleKind(kind)}
                      >
                        ${plural} (${count})
                      </button>`
                    : nothing;
                })}
              </div>
              <div class="stepper" role="group" aria-label="Replay">
                ${stepping
                  ? html`
                      <button
                        type="button"
                        aria-disabled=${this.cursor === 0 ? 'true' : nothing}
                        @click=${() => this.step(this.cursor! - 1, all.length)}
                      >
                        Previous
                      </button>
                      <button
                        type="button"
                        class="step-next"
                        aria-disabled=${this.cursor === all.length - 1 ? 'true' : nothing}
                        @click=${() => this.step(this.cursor! + 1, all.length)}
                      >
                        Next
                      </button>
                      <button type="button" @click=${() => (this.cursor = undefined)}>
                        Show all
                      </button>
                      <span class="step-status" role="status" aria-live="polite"
                        >Step ${this.cursor! + 1} of ${all.length}:
                        ${kindMeta(current!.kind).word}</span
                      >
                    `
                  : html`<button
                      type="button"
                      aria-disabled=${all.length === 0 ? 'true' : nothing}
                      @click=${() => void this.begin(all.length)}
                    >
                      Step through
                    </button>`}
              </div>
            </div>
            ${all.length === 0
              ? html`<p class="transcript-empty">
                  ${this.searchQuery.trim()
                    ? `No records matching "${this.searchQuery.trim()}".`
                    : 'No records match the active filter.'}
                </p>`
              : html`<ol
                  class="records"
                  aria-label="Transcript"
                  tabindex=${stepping ? '0' : nothing}
                  @keydown=${(e: KeyboardEvent) => this.onKey(e, all.length)}
                >
                  ${visible.map((r) => {
                    const showDivider = attempts > 1 && r.attempt !== lastAttempt;
                    lastAttempt = r.attempt;
                    const showAttempt = attempts > 1 || r.attempt > 1;
                    const isCurrentStep = Boolean(current && current.i === r.i);
                    const row = isToolRecord(r)
                      ? this.renderToolRecord(r, showAttempt, isCurrentStep)
                      : recordRole(r) === 'thinking'
                        ? this.renderThinkingRecord(r, showAttempt, isCurrentStep)
                        : this.renderStandardRecord(r, showAttempt, isCurrentStep);
                    return showDivider
                      ? html`<li class="attempt-divider" role="presentation">
                            <span>Attempt ${r.attempt}</span>
                          </li>
                          ${row}`
                      : row;
                  })}
                </ol>`}
          `}
    `;
  }
}

if (!customElements.get('escurel-run-transcript')) {
  customElements.define('escurel-run-transcript', EscurelRunTranscript);
}
