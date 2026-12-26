import { traceAxis, traceNote, traceSameTimeNote, traceTimeline } from '../../shared/trace';
import {
  emptyAttempts,
  emptyPlan,
  runByline,
  statusIconName,
  statusWord,
} from '../../shared/runWording';
import { pageSlug } from '../../shared/pageId';
import { checkIcon, crossIcon, syncIcon, warnIcon } from '../shared/icons';
import { cspStyle } from '../shared/csp-style';
import { displayStepStatus, runHeading } from '../../shared/runTitle';
import { LitElement, css, html, nothing } from 'lit';
import type { PropertyValues, TemplateResult } from 'lit';
import { property, state } from 'lit/decorators.js';
import type {
  RunControl,
  RunView,
  RunWebviewToHost,
  ToolCallRow,
  TranscriptState,
} from '../../shared/protocol';
import { usageChip } from '../../shared/usageWords';
import { INJECT_MAX_BYTES, injectTextProblem } from '../../shared/steer';
import './run-transcript';
import { formatClock, formatDateTime, formatDuration } from '../../shared/time';
import { theme } from '../../theme/theme.css';
import { confirmRow, confirmStyles } from '../shared/confirm';
import { confirmationFor } from '../../shared/controlWording';
import { markdownStyles, renderMarkdown } from '../shared/markdown-view';

const glyphs = { completed: '✓', in_progress: '◐', pending: '○', blocked: '!', unfinished: '◌' };

const statusIcon = (status: string) => {
  switch (statusIconName(status)) {
    case 'check':
      return checkIcon();
    case 'sync':
      return syncIcon();
    case 'cross':
      return crossIcon();
    default:
      return warnIcon();
  }
};

/** What to say about an output that has no page or draft to open: only `unconfirmed` is unconfirmed. */
function outputWithoutTarget(output: NonNullable<ToolCallRow['output']>): string {
  if (output.disposition === 'unconfirmed') return 'Unconfirmed tool outcome';
  if (output.currentUnavailable) return 'Recorded outcome; current page or draft unavailable';
  if (output.branch) return 'Current base page unavailable';
  return 'Recorded outcome; the page was not named';
}

export class EscurelRunDetail extends LitElement {
  static styles = [
    theme,
    confirmStyles,
    markdownStyles,
    css`
      :host {
        padding: 12px 20px 40px;
      }
      h1 {
        font-size: 1.5em;
        margin: 8px 0;
      }
      h2 {
        font-size: 1em;
        margin: 0 0 8px;
      }
      section {
        margin-top: 20px;
      }
      .skill-revision {
        overflow-wrap: anywhere;
      }
      header,
      .meta,
      .trace,
      .controls {
        display: flex;
        align-items: center;
        gap: 8px;
        flex-wrap: wrap;
      }
      .meta {
        color: var(--escurel-muted);
      }
      .controls {
        margin-left: auto;
      }
      .run-control {
        color: var(--vscode-button-secondaryForeground);
        background: var(--vscode-button-secondaryBackground);
        border: 1px solid var(--vscode-button-border, var(--vscode-contrastBorder, transparent));
        padding: 4px 10px;
        cursor: pointer;
      }
      .run-control:hover:not([aria-disabled='true']) {
        background: var(--vscode-button-secondaryHoverBackground);
      }
      .run-control.primary {
        color: var(--vscode-button-foreground);
        background: var(--vscode-button-background);
      }
      .run-control.primary:hover:not([aria-disabled='true']) {
        background: var(--vscode-button-hoverBackground);
      }
      .run-control:focus-visible {
        outline: 2px solid var(--vscode-focusBorder);
        outline-offset: 2px;
      }
      .run-control[aria-disabled='true'] {
        opacity: 0.55;
        cursor: not-allowed;
      }
      .control-hint {
        flex-basis: 100%;
        margin: 0;
        text-align: right;
        font-size: 0.9em;
        color: var(--escurel-muted);
      }
      /* An outlined chip on the page's own background: the badge fill made green text about 2.5:1 in
         light themes. The colour is mixed with the foreground so it stays legible in every theme, and
         an icon (a shape per state) says it without colour. */
      .status-chip {
        display: inline-flex;
        align-items: center;
        gap: 4px;
        background: transparent;
        border: 1px solid currentColor;
        color: color-mix(in srgb, var(--escurel-run) 60%, var(--vscode-foreground));
      }
      .status-chip.failed {
        color: color-mix(in srgb, var(--escurel-run-failed) 70%, var(--vscode-foreground));
      }
      .status-chip.neutral {
        color: var(--vscode-foreground);
      }
      .copy-run {
        background: none;
        border: 0;
        padding: 0;
        font: inherit;
        cursor: pointer;
        color: var(--vscode-textLink-foreground);
        text-decoration: underline;
      }
      .copy-run:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
        outline-offset: 2px;
      }
      .link,
      .jump,
      .copy-trace {
        /* Buttons that read as the links they are, not as boxed default buttons. */
        background: none;
        border: 0;
        padding: 0;
        font: inherit;
        cursor: pointer;
        color: var(--vscode-textLink-foreground);
        text-decoration: underline;
      }
      .link:focus-visible,
      .jump:focus-visible,
      .copy-trace:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
        outline-offset: 2px;
      }
      .link:hover,
      .jump:hover,
      .copy-trace:hover {
        color: var(--vscode-textLink-activeForeground);
      }
      .attempt,
      .plan-step,
      .tool-call {
        padding: 6px 0;
        border-bottom: 1px solid var(--escurel-border);
      }
      .tool-call summary {
        display: flex;
        flex-wrap: wrap;
        gap: 6px 10px;
        align-items: baseline;
        cursor: pointer;
      }
      .tool-call summary:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
        outline-offset: 2px;
      }
      .call-seq {
        min-width: 1.5em;
        opacity: 0.7;
      }
      .call-tool {
        font-weight: 600;
      }
      .call-duration,
      .call-offset {
        opacity: 0.8;
      }
      .call-bar {
        position: relative;
        flex: 1 1 100%;
        height: 6px;
        background: var(--escurel-border);
        border-radius: 2px;
      }
      .call-bar > span {
        position: absolute;
        top: 0;
        height: 100%;
        min-width: 4px;
        background: var(--vscode-progressBar-background, currentColor);
        border-radius: 2px;
      }
      .trace-same-time {
        margin: 4px 0 6px;
        color: var(--vscode-descriptionForeground);
        font-size: 12px;
      }
      .trace-axis {
        position: relative;
        height: 1.6em;
        margin: 0 0 2px;
        border-bottom: 1px solid var(--escurel-border);
        font-size: 0.8em;
        color: var(--escurel-muted);
      }
      .trace-axis .tick,
      .trace-axis .axis-end {
        position: absolute;
        bottom: 2px;
        white-space: nowrap;
        transform: translateX(-50%);
      }
      .trace-axis .tick.first {
        transform: none;
      }
      .trace-axis .tick::after {
        content: '';
        position: absolute;
        left: 50%;
        bottom: -3px;
        height: 3px;
        border-left: 1px solid var(--escurel-border);
      }
      .trace-axis .tick.first::after {
        left: 0;
      }
      .trace-axis .axis-end {
        right: 0;
        left: auto;
        transform: none;
      }
      .tool-call.failed .call-bar > span {
        background: var(--vscode-errorForeground);
      }
      .call-sizes {
        margin: 4px 0 0 1.5em;
        opacity: 0.8;
      }
      .call-detail {
        margin: 6px 0 2px 1.5em;
      }
      .call-detail-label {
        color: var(--escurel-muted);
        font-size: 0.85em;
        margin-top: 4px;
      }
      .call-detail-text {
        margin: 2px 0 0;
        padding: 4px 8px;
        max-height: 14em;
        overflow: auto;
        white-space: pre-wrap;
        overflow-wrap: anywhere;
        font-family: var(--vscode-editor-font-family, monospace);
        font-size: 0.9em;
        background: var(--vscode-textCodeBlock-background);
        border-radius: 2px;
      }
      button.open-produced {
        margin: 4px 0;
      }
      .attempt-line {
        display: flex;
        flex-wrap: wrap;
        gap: 6px;
        align-items: baseline;
      }
      .attempt-error,
      .error,
      .call-error {
        color: var(--vscode-errorForeground);
      }
      .attempt-error {
        margin-top: 4px;
      }
      .plan-list {
        display: flex;
        flex-direction: column;
        gap: 6px;
      }
      .plan-step {
        display: flex;
        align-items: baseline;
        gap: 8px;
        padding: 7px 10px;
        border: 1px solid var(--escurel-border);
        border-radius: 6px;
        background: var(--vscode-editorWidget-background, rgba(15, 23, 42, 0.02));
      }
      .plan-step.blocked {
        color: var(--vscode-editorWarning-foreground);
        border-color: color-mix(in srgb, var(--vscode-editorWarning-foreground) 45%, var(--escurel-border));
        font-weight: 600;
      }
      .plan-step .glyph {
        width: 1.2em;
        text-align: center;
        flex-shrink: 0;
      }
      .plan-step .step-text {
        flex: 1;
        min-width: 0;
      }
      .plan-step .step-status {
        font-size: 0.8em;
        padding: 1px 7px;
        border-radius: 999px;
        border: 1px solid var(--escurel-border);
        color: var(--escurel-muted);
        white-space: nowrap;
        flex-shrink: 0;
      }
      .plan-step.blocked .step-status {
        color: inherit;
        border-color: currentColor;
      }
      .plan-step.unfinished {
        color: var(--escurel-muted);
      }
      .plan-note {
        margin-top: 10px;
        padding: 10px 14px;
        border-left: 3px solid var(--vscode-button-background, #0B4F4A);
        border-radius: 0 6px 6px 0;
        background: color-mix(in srgb, var(--vscode-button-background, #0B4F4A) 5%, transparent);
        line-height: 1.5;
      }
      .run-id {
        color: var(--escurel-muted);
        font-size: 0.8em;
        font-weight: normal;
      }
      .summary-card {
        padding: 14px 18px;
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        background: var(--vscode-editorWidget-background, #FFFFFF);
        line-height: 1.55;
      }
      .summary-card > :first-child,
      .plan-note > :first-child {
        margin-top: 0;
      }
      .summary-card > :last-child,
      .plan-note > :last-child {
        margin-bottom: 0;
      }
      .failure-banner {
        margin: 8px 0 0;
        padding: 8px 12px;
        border: 1px solid var(--vscode-errorForeground);
        border-left-width: 4px;
        border-radius: 2px;
        overflow-wrap: anywhere;
      }
      .failure-banner strong {
        color: var(--vscode-errorForeground);
      }
      .timeline-note {
        margin: 0 0 4px;
        font-size: 0.85em;
        color: var(--escurel-muted);
      }
      .status-message {
        padding: 24px 0;
      }
      .cost-chip {
        background: transparent;
        border: 1px solid var(--escurel-border);
        color: var(--vscode-foreground);
        font-variant-numeric: tabular-nums;
      }
      .tabs {
        display: flex;
        gap: 2px;
        margin-top: 20px;
        border-bottom: 1px solid var(--escurel-border);
      }
      .tabs [role='tab'] {
        font: inherit;
        background: none;
        color: var(--escurel-muted);
        border: 0;
        border-bottom: 2px solid transparent;
        padding: 4px 12px;
        cursor: pointer;
      }
      .tabs [role='tab'][aria-selected='true'] {
        color: var(--vscode-foreground);
        border-bottom-color: var(--vscode-focusBorder);
      }
      .tabs [role='tab']:focus-visible {
        outline: 2px solid var(--vscode-focusBorder);
        outline-offset: -2px;
      }
      [role='tabpanel'] {
        padding-top: 4px;
      }
      [role='tabpanel'] > section:first-child {
        margin-top: 12px;
      }
      .steer {
        margin-top: 16px;
        padding: 8px 12px;
        border: 1px solid var(--escurel-border);
        border-left: 4px solid var(--escurel-run);
        border-radius: 2px;
      }
      .steer label {
        display: block;
        font-weight: 600;
        margin-bottom: 4px;
      }
      .steer-hint,
      .steer-unknown,
      .steer-unavailable,
      .steer-count {
        margin: 2px 0;
        color: var(--escurel-muted);
        font-size: 0.9em;
      }
      .steer textarea {
        box-sizing: border-box;
        width: 100%;
        min-height: 3.5em;
        font: inherit;
        color: var(--vscode-input-foreground);
        background: var(--vscode-input-background);
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        padding: 4px 6px;
        resize: vertical;
      }
      .steer textarea:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
      }
      .steer textarea[aria-invalid='true'] {
        border-color: var(--vscode-inputValidation-errorBorder, var(--vscode-errorForeground));
      }
      .steer-row {
        display: flex;
        align-items: center;
        gap: 8px;
        flex-wrap: wrap;
        margin-top: 4px;
      }
      .steer-send {
        color: var(--vscode-button-foreground);
        background: var(--vscode-button-background);
        border: 1px solid var(--vscode-button-border, transparent);
        padding: 4px 10px;
        cursor: pointer;
      }
      .steer-send:hover:not([aria-disabled='true']) {
        background: var(--vscode-button-hoverBackground);
      }
      .steer-send:focus-visible {
        outline: 2px solid var(--vscode-focusBorder);
        outline-offset: 2px;
      }
      .steer-send[aria-disabled='true'] {
        opacity: 0.55;
        cursor: not-allowed;
      }
      .steer-problem,
      .steer-reply.failed {
        color: var(--vscode-errorForeground);
      }
      .injection {
        padding: 6px 0;
        border-bottom: 1px solid var(--escurel-border);
      }
      .injection-meta {
        color: var(--escurel-muted);
        font-size: 0.9em;
      }
      .injection-text {
        margin: 2px 0 0;
        white-space: pre-wrap;
        overflow-wrap: anywhere;
        font: inherit;
      }
      .reconnect,
      .load-more {
        color: var(--vscode-button-foreground);
        background: var(--vscode-button-background);
      }
      .reconnect:hover,
      .load-more:hover {
        background: var(--vscode-button-hoverBackground);
      }
    `,
  ];

  @property({ attribute: false }) view?: RunView;
  @property({ attribute: false }) error?: { message: string; canReconnect: boolean };
  /** The Transcript tab's content, read by the host when the tab is first opened. */
  @property({ attribute: false }) transcript?: TranscriptState;
  /** The host's answer to the last steer. */
  @property({ attribute: false }) steerReply?: { sent: boolean; message: string };
  /** Show the "Open local runner.log" host action (Desktop / local workbench). */
  @property({ type: Boolean }) showLocalLogAction = false;
  @state() private tab: 'details' | 'transcript' = 'details';
  @state() private steerText = '';
  @state() private steerProblem: string | undefined;
  /** A steer was sent and the host has not answered: a second press would send it twice. */
  @state() private steerPending = false;
  private transcriptAsked = false;
  private lastRunId: string | undefined;
  private loadingMore = false;
  /**
   * A control was sent and the run has not been reported again. The host acts on the click and the
   * run updates by itself a moment later; until then a second click would send the same control
   * twice (two retries, two approvals). Released when the next run state arrives, or after a few
   * seconds in case it never does.
   */
  @state() private controlPending = false;
  /** The control waiting for a yes: cancelling asks first, inline (a webview has no modal). */
  @state() private confirming: string | undefined;
  private pendingTimer?: ReturnType<typeof setTimeout>;

  protected override willUpdate(changed: PropertyValues<this>): void {
    if (changed.has('view')) {
      this.loadingMore = false;
      this.confirming = undefined;
      this.releaseControls();
      const nextRunId = this.view?.runId;
      if (nextRunId && nextRunId !== this.lastRunId) {
        this.lastRunId = nextRunId;
        this.transcriptAsked = false;
      }
      // The transcript is stored when the run finishes: one that was pending is there now.
      if (
        this.transcriptAsked &&
        this.transcript?.status === 'pending' &&
        this.view &&
        this.view.status !== 'running'
      )
        this.send({ type: 'load-transcript' });
    }
    if (changed.has('steerReply') && this.steerReply) {
      this.steerPending = false;
      if (this.steerReply.sent) this.steerText = '';
    }
  }

  private retryTranscript(): void {
    this.transcriptAsked = true;
    this.transcript = { status: 'loading' };
    this.send({ type: 'load-transcript' });
  }

  private openTab(tab: 'details' | 'transcript', focus = false): void {
    this.tab = tab;
    if (tab === 'transcript' && !this.transcriptAsked) {
      this.transcriptAsked = true;
      this.transcript = { status: 'loading' };
      this.send({ type: 'load-transcript' });
    }
    if (focus)
      void this.updateComplete.then(() =>
        this.renderRoot.querySelector<HTMLElement>(`#tab-${tab}`)?.focus(),
      );
  }

  /** The tablist keys (WAI-ARIA tabs): the arrows move between the two tabs, Home/End to the ends. */
  private onTabKey(event: KeyboardEvent): void {
    const to =
      event.key === 'ArrowRight' || event.key === 'ArrowLeft'
        ? this.tab === 'details'
          ? 'transcript'
          : 'details'
        : event.key === 'Home'
          ? 'details'
          : event.key === 'End'
            ? 'transcript'
            : undefined;
    if (!to) return;
    event.preventDefault();
    this.openTab(to, true);
  }

  private sendSteer(): void {
    if (this.steerPending) return;
    const problem = injectTextProblem(this.steerText);
    this.steerProblem = problem;
    if (problem) return;
    this.steerPending = true;
    this.steerReply = undefined;
    this.send({ type: 'steer', text: this.steerText });
  }

  /** Which runtime holds the run's event: named and linked when the caller may see it. */
  private heldBySection(run: RunView): TemplateResult | typeof nothing {
    const held = run.heldBy;
    if (!held) return nothing;
    const until = formatClock(held.until);
    return html`<div data-testid="run-held-by">
      Taken by
      ${
        held.runtime === undefined
          ? 'a runtime (an admin sees which)'
          : held.pageId
            ? html`runtime
                <button
                  class="link"
                  title=${`Open ${held.pageId}`}
                  @click=${() => this.send({ type: 'open-page', pageId: held.pageId! })}
                >
                  ${held.runtime}
                </button>`
            : html`runtime ${held.runtime}`
      }
      ${until ? html`· lease until ${until}` : nothing}
    </div>`;
  }

  /** The steer box: only on a live run; when its agent cannot read a message, one line says so. */
  private steerSection(run: RunView): TemplateResult | typeof nothing {
    const offer = run.steer;
    if (!offer || run.status !== 'running') return nothing;
    if (!offer.available)
      return html`<section class="steer" aria-label="Steer this run">
        <p class="steer-unavailable">${offer.reason}</p>
      </section>`;
    const bytes = new TextEncoder().encode(this.steerText).length;
    return html`<section class="steer" aria-label="Steer this run">
      <label for="steer-text">Steer this run</label>
      <p class="steer-hint" id="steer-hint">
        The agent reads your message as its next turn, without starting over. Ctrl+Enter sends.
      </p>
      ${offer.hint ? html`<p class="steer-unknown">${offer.hint}</p>` : nothing}
      <textarea
        id="steer-text"
        class="steer-text"
        aria-label="Message for the running agent"
        aria-describedby="steer-hint${this.steerProblem ? ' steer-problem' : ''}"
        aria-invalid=${this.steerProblem ? 'true' : nothing}
        .value=${this.steerText}
        @input=${(e: Event) => {
          this.steerText = (e.target as HTMLTextAreaElement).value;
          if (this.steerProblem) this.steerProblem = injectTextProblem(this.steerText);
        }}
        @keydown=${(e: KeyboardEvent) => {
          if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
            e.preventDefault();
            this.sendSteer();
          }
        }}
      ></textarea>
      <div class="steer-row">
        <button
          class="steer-send"
          aria-disabled=${this.steerPending ? 'true' : nothing}
          @click=${() => this.sendSteer()}
        >
          ${this.steerPending ? 'Sending…' : 'Send to the agent'}
        </button>
        <span class="steer-count"
          >${bytes.toLocaleString('en-US')} / ${INJECT_MAX_BYTES.toLocaleString('en-US')}
          bytes</span
        >
        ${
          this.steerProblem
            ? html`<span class="steer-problem" id="steer-problem" role="alert"
                >${this.steerProblem}</span
              >`
            : this.steerReply
              ? html`<span
                  class="steer-reply ${this.steerReply.sent ? '' : 'failed'}"
                  role=${this.steerReply.sent ? 'status' : 'alert'}
                  >${this.steerReply.message}</span
                >`
              : nothing
        }
      </div>
    </section>`;
  }

  /** What people told the run while it worked: kept as they wrote it. */
  private injectionsSection(run: RunView): TemplateResult | typeof nothing {
    if (!run.injections?.length) return nothing;
    return html`<section aria-label="Messages sent to the run">
      <h2>Messages sent to the run</h2>
      ${run.injections.map(
        (m) =>
          html`<div class="injection">
            <div class="injection-meta">
              #${m.n}${m.requestedBy ? html` · from ${m.requestedBy}` : nothing}${
                m.at ? html` · ${formatDateTime(m.at)}` : nothing
              }
            </div>
            <pre class="injection-text">${m.text}</pre>
          </div>`,
      )}
    </section>`;
  }

  override disconnectedCallback(): void {
    clearTimeout(this.pendingTimer);
    super.disconnectedCallback();
  }

  private releaseControls(): void {
    clearTimeout(this.pendingTimer);
    this.controlPending = false;
  }

  /** The time scale the bars below sit on: round marks along the run, and how long it took. */
  private axis(run: RunView): TemplateResult | typeof nothing {
    const axis = traceAxis(run.calls, run.startedAt);
    if (!axis) {
      const note = traceSameTimeNote(run.calls);
      return note ? html`<p class="trace-same-time">${note}</p>` : nothing;
    }
    return html`<div class="trace-axis" aria-hidden="true">
      ${axis.ticks.map(
        (t, i) =>
          html`<span class="tick ${i === 0 ? 'first' : ''}" ${cspStyle({ left: `${t.percent}%` })}
            >${t.label}</span
          >`,
      )}
      <span class="axis-end">${axis.endLabel}</span>
    </div>`;
  }

  private onControl(run: RunView, control: RunControl): void {
    // aria-disabled keeps a deactivated control reachable and announced, so the click is what is
    // refused here, not the focus.
    if (!control.enabled || this.controlPending) return;
    if (confirmationFor(control.action) && this.confirming !== control.action) {
      this.confirming = control.action;
      return;
    }
    this.confirming = undefined;
    this.controlPending = true;
    clearTimeout(this.pendingTimer);
    this.pendingTimer = setTimeout(() => this.releaseControls(), 5_000);
    if (control.action === 'fix-skill' && run.skill)
      this.send({ type: 'view-skill', skill: run.skill });
    else this.send({ type: 'run-control', action: control.action, runId: run.runId });
  }

  private loadMore(after: number): void {
    if (this.loadingMore) return;
    this.loadingMore = true;
    this.requestUpdate();
    this.send({ type: 'load-more-calls', after });
  }

  private send(message: RunWebviewToHost): void {
    this.dispatchEvent(
      new CustomEvent<RunWebviewToHost>('escurel-message', {
        detail: message,
        bubbles: true,
        composed: true,
      }),
    );
  }

  /** The reason a control is deactivated, as text: a tooltip reaches neither keyboard nor touch. */
  private controlHint(run: RunView) {
    const reason = (run.controls ?? []).find((c) => !c.enabled && c.disabledReason)?.disabledReason;
    return reason ? html`<p class="control-hint" id="control-hint">${reason}</p>` : nothing;
  }

  override render() {
    if (this.error)
      return html`
        <div class="status-message error" role="alert">
          ${this.error.message}
          ${
            this.error.canReconnect
              ? html`<button class="reconnect" @click=${() => this.send({ type: 'refresh' })}>
                  Reconnect
                </button>`
              : html`<span>Close this panel and open the run again.</span>`
          }
        </div>
      `;
    const run = this.view;
    if (!run) return html`<div class="status-message" role="status">Loading run…</div>`;
    return html`
      <header>
        <h1>${runHeading(run).title}</h1>
        <span class="chip status-chip ${run.tone}"
          >${statusIcon(run.status)}${statusWord(run.status)}</span
        >
        ${
          run.usage
            ? (() => {
                const chip = usageChip(run.usage);
                return html`<span
                  class="chip cost-chip"
                  aria-label=${chip.label}
                  title=${chip.title}
                  >${chip.text}</span
                >`;
              })()
            : nothing
        }
        ${
          (run.controls ?? []).length > 0
            ? html`<div class="controls" role="group" aria-label="Run controls">
                ${(run.controls ?? []).map(
                  (control) => html`
                    <button
                      class="run-control ${control.action === 'approve' ? 'primary' : ''}"
                      aria-disabled=${!control.enabled || this.controlPending ? 'true' : nothing}
                      title=${control.disabledReason ?? control.hint ?? ''}
                      aria-describedby=${
                        !control.enabled && control.disabledReason ? 'control-hint' : nothing
                      }
                      @click=${() => this.onControl(run, control)}
                    >
                      ${control.label}
                    </button>
                  `,
                )}
              </div>`
            : nothing
        }
        ${this.controlHint(run)}
        ${
          this.confirming && confirmationFor(this.confirming)
            ? confirmRow(
                confirmationFor(this.confirming)!,
                () => {
                  const c = (run.controls ?? []).find((x) => x.action === this.confirming);
                  if (c) this.onControl(run, c);
                },
                () => (this.confirming = undefined),
              )
            : nothing
        }
      </header>
      ${
        run.failure
          ? html`<div class="failure-banner" role="alert">
              <strong>${run.status === 'dead_letter' ? 'Gave up:' : 'Failed:'}</strong>
              ${run.failure}
            </div>`
          : nothing
      }
      <div class="meta">
        <span data-testid="run-runner-meta" title=${run.runnerId ?? ''}>${runByline(run)}</span>
        ${
          run.skill
            ? html`<button
                class="jump view-skill"
                @click=${() => this.send({ type: 'view-skill', skill: run.skill! })}
              >
                View skill: ${run.skill}
              </button>`
            : nothing
        }
        <button
          class="jump open-thread"
          @click=${() => this.send({ type: 'open-thread', rootEventId: '' })}
        >
          Open thread
        </button>
        <button
          class="copy-run"
          title=${run.runId}
          @click=${() => this.send({ type: 'copy-run-id' })}
        >
          Copy run id
        </button>
      </div>
      <section class="skill-revision" aria-label="Skill used">
        <strong>Skill used</strong>
        ${
          run.skillRevision
            ? html`<p>
                ${run.skillRevision.pageId} ·
                ${run.skillRevision.version ?? 'Version unavailable'}<br />SHA-256:
                ${run.skillRevision.sha256}
              </p>`
            : nothing
        }
        ${run.skillChanged ? html`<p>Skill has changed since this run.</p>` : nothing}
        ${run.skillRevisionUnavailable
          ? html`<p>${run.skillRevisionUnavailable}</p>`
          : run.skillRevision
            ? nothing
            : html`<p class="muted">Skill version was not recorded for this run.</p>`}
        ${run.skillImprovement?.available
          ? html`<button class="jump propose-improvement" @click=${() => this.send({ type: 'propose-skill-improvement' })}>Propose skill improvement</button>`
          : run.skillImprovement ? html`<p>${run.skillImprovement.reason}</p>` : nothing}
      </section>
      ${
        run.traceId
          ? html`<div class="trace">
              Trace id ${run.traceId}
              <button
                class="copy-trace"
                title=${run.traceId}
                @click=${() => this.send({ type: 'copy-trace-id', traceId: run.traceId! })}
              >
                Copy trace id
              </button>
            </div>`
          : nothing
      }
      ${
        run.targetPageId
          ? html`<div>
              Worked on
              <button
                class="link"
                title=${`Open ${run.targetPageId}`}
                @click=${() => this.send({ type: 'open-page', pageId: run.targetPageId! })}
              >
                ${pageSlug(run.targetPageId)}
              </button>
            </div>`
          : nothing
      }
      ${this.heldBySection(run)}
      ${
        run.producedPageId
          ? html`<div>
              <button
                class="link open-produced"
                @click=${() => this.send({ type: 'open-produced' })}
              >
                Open what this run produced
              </button>
            </div>`
          : nothing
      }
      ${this.outputsSection(run)} ${this.steerSection(run)}
      <div
        class="tabs"
        role="tablist"
        aria-label="Run"
        @keydown=${(e: KeyboardEvent) => this.onTabKey(e)}
      >
        ${(['details', 'transcript'] as const).map(
          (t) =>
            html`<button
              role="tab"
              id="tab-${t}"
              aria-controls="panel-${t}"
              aria-selected=${this.tab === t ? 'true' : 'false'}
              tabindex=${this.tab === t ? '0' : '-1'}
              @click=${() => this.openTab(t)}
            >
              ${t === 'details' ? 'Details' : 'Transcript'}
            </button>`,
        )}
      </div>
      ${
        this.tab === 'transcript'
          ? html`<div role="tabpanel" id="panel-transcript" aria-labelledby="tab-transcript">
              <escurel-run-transcript
                .state=${this.transcript}
                .runId=${run.runId}
                .showLocalLogAction=${this.showLocalLogAction}
                @escurel-transcript-retry=${() => this.retryTranscript()}
              ></escurel-run-transcript>
            </div>`
          : this.detailsPanel(run)
      }
    `;
  }

  private outputsSection(run: RunView): TemplateResult | typeof nothing {
    const drafts = new Set<string>();
    // A later decision supersedes the proposal for the same draft. Keep each
    // unconfirmed call independently: it does not establish a final state.
    const outputs = [...run.calls].reverse().filter((call) => {
      const o = call.output;
      if (!o) return false;
      if (!o.draftId || o.disposition === 'unconfirmed') return true;
      if (drafts.has(o.draftId)) return false;
      drafts.add(o.draftId);
      return true;
    }).reverse();
    const committed = outputs.filter((call) => call.output?.disposition === 'committed').length;
    const proposed = outputs.filter(
      (call) => call.output?.disposition === 'proposed' && !call.output.currentUnavailable,
    ).length;
    const discarded = outputs.filter((call) => call.output?.disposition === 'discarded').length;
    const unconfirmed = outputs.filter((call) => call.output?.disposition === 'unconfirmed').length;
    if (run.status.trim().toLowerCase() === 'planned' && outputs.length === 0) {
      return nothing;
    }
    return html`<section class="outputs" aria-label="Outputs">
      <h2>Outputs</h2>
      <p>
        ${
          outputs.length
            ? html`Recorded: ${committed} committed ${committed === 1 ? 'change' : 'changes'};
              ${proposed} ${proposed === 1 ? 'draft' : 'drafts'} awaiting review; ${discarded}
              discarded; ${unconfirmed} unconfirmed`
            : 'No recorded outputs — outcome unknown'
        }
      </p>
      ${outputs.map(
        (call) =>
          html`<div>
            ${call.output!.disposition} ·
            ${
              call.output!.draftId ||
              (call.output!.branch ? call.output!.basePageId : call.output!.pageId)
                ? html`<button
                    class="link output-link"
                    @click=${() => this.send({ type: 'open-output', seq: call.seq })}
                  >
                    ${call.output!.draftId ? 'Review' : call.output!.branch ? 'Open current base page' : 'Open current page'}
                    ${pageSlug((call.output!.branch ? call.output!.basePageId : call.output!.pageId) ?? call.output!.draftId!)}
                  </button>`
                : outputWithoutTarget(call.output!)
            }
            ${call.output!.branch ? html`<span>Overlay: ${call.output!.pageId} (${call.output!.branch})</span>` : nothing}
            ${call.output!.version ? html`<span> @ ${call.output!.version}</span>` : nothing}
          </div>`,
      )}
      <p>
        Coverage is partial: missing or expired records mean unknown, never no changes.
        ${run.nextAfter !== null ? 'More call pages remain; load more in Details.' : ''}
        Cancellation does not undo committed changes.
      </p>
      <p>
        Use Review for drafts or open the page to prepare a correction. An automatic correction is
        unavailable without the original base and exact proposed content.
      </p>
    </section>`;
  }

  private detailsPanel(run: RunView): TemplateResult {
    return html`<div role="tabpanel" id="panel-details" aria-labelledby="tab-details">
      ${
        run.summary
          ? html`<section aria-label="Summary">
              <h2>${run.status === 'planned' ? 'Plan Summary' : 'Summary'}</h2>
              <div class="md summary-card">${renderMarkdown(run.summary)}</div>
            </section>`
          : nothing
      }
      <section aria-label="Plan">
        <h2>Plan</h2>
        ${
          run.plan.length
            ? html`<div class="plan-list">
                ${run.plan.map((step) => {
                  // A finished run is not still doing a step.
                  const shown = displayStepStatus(step.status, run.status);
                  return html`
                    <div class="plan-step ${shown}">
                      <span class="glyph" aria-hidden="true">${glyphs[shown]}</span
                      ><span class="step-text">${step.step}</span
                      ><span class="step-status"
                        >${shown === 'unfinished' ? 'not finished' : shown.replace('_', ' ')}</span
                      >
                    </div>
                  `;
                })}
              </div>`
            : html`<p class="muted">${emptyPlan(run.status)}</p>`
        }
        ${
          run.planNote
            ? html`<div class="md plan-note">${renderMarkdown(run.planNote)}</div>`
            : nothing
        }
      </section>
      <section aria-label="What the agent did">
        <h2>What the agent did</h2>
        ${
          run.calls.length
            ? html`<p class="timeline-note">
                Each bar shows when a step ran and how long it took. ${traceNote(run.calls)}
              </p>`
            : nothing
        }
        ${this.axis(run)}
        ${
          run.calls.length
            ? traceTimeline(run.calls, run.startedAt).map(
                (row) => html`
                  <details class="tool-call ${row.failed ? 'failed' : ''}">
                    <summary>
                      <span class="call-seq" title=${`Gateway record #${row.seq}`}>${row.ordinal}</span>
                      <span class="call-tool" title=${row.tool}>${row.label}</span>
                      <span class="call-outcome ${row.failed ? 'call-error' : ''}"
                        >${row.failed ? '✕ ' : '✓ '}${row.outcome}${row.detail ? html` · ${row.detail}` : nothing}</span
                      >
                      <span class="call-duration">${row.duration}</span>
                      ${row.offset ? html`<span class="call-offset">${row.offset}</span>` : nothing}
                      <span class="call-bar" aria-hidden="true"
                        ><span ${cspStyle({ left: `${row.leftPercent}%`, width: `${row.widthPercent}%` })}></span
                      ></span>
                    </summary>
                    <div class="call-sizes">${row.sizes}</div>
                    ${
                      row.args || row.result
                        ? html`<div class="call-detail">
                            ${
                              row.args
                                ? html`<div class="call-detail-label">Asked</div>
                                    <pre class="call-detail-text">${row.args}</pre>`
                                : nothing
                            }
                            ${
                              row.result
                                ? html`<div class="call-detail-label">
                                      ${row.failed ? 'Failed with' : 'Got back'}
                                    </div>
                                    <pre class="call-detail-text">${row.result}</pre>`
                                : nothing
                            }
                          </div>`
                        : nothing
                    }
                  </details>
                `,
              )
            : run.toolCallCount && run.toolCallCount > 0
              ? html`<p class="calls-unavailable">
                  The agent made ${run.toolCallCount} calls; the details are not available for this
                  run
                </p>`
              : html`<p class="muted">The agent has not reported any steps.</p>`
        }
        ${typeof run.nextAfter === 'number' ? html`<button class="load-more" ?disabled=${this.loadingMore} @click=${() => this.loadMore(run.nextAfter!)}>Load more</button>` : nothing}
      </section>
      ${this.injectionsSection(run)}
      <section aria-label="Attempts">
        <h2>Attempts</h2>
        ${
          run.attempts.length
            ? run.attempts.map(
                (attempt) => html`
                  <div class="attempt">
                    <div class="attempt-line">
                      <strong>#${attempt.n}</strong
                      ><span
                        >${formatDateTime(attempt.startedAt) || '—'} →
                        ${formatDateTime(attempt.endedAt) || '—'}</span
                      ><span>· ${formatDuration(attempt.startedAt, attempt.endedAt) || '—'}</span
                      ><span>· ${attempt.outcome}</span>
                    </div>
                    ${attempt.error ? html`<div class="attempt-error">${attempt.error}</div>` : nothing}
                  </div>
                `,
              )
            : html`<p class="muted">${emptyAttempts(run.status)}</p>`
        }
      </section>
    </div>`;
  }
}
customElements.define('escurel-run-detail', EscurelRunDetail);
