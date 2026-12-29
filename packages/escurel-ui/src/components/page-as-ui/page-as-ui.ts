import type { ReportModel } from '../../shared/report';
import { isSourceField } from '../../shared/rowSource';
import { isEvolveReviewControl } from '../../shared/evolveControls';
import { sourceBanner } from '../../shared/sourceBanner';
import { writeBackLine } from '../../shared/writeBack';
import { writeBackLead } from '../../shared/writeBackLead';
import { backendLabel } from '../../shared/backendLabel';
import { noThreadNote } from '../../shared/noThreadWording';
import { statusWord } from '../../shared/runWording';
import { checkIcon, lockIcon, syncIcon, warnIcon } from '../shared/icons';
import { markdownStyles, renderMarkdown } from '../shared/markdown-view';
import { hostCan, type HostCapabilities } from '../../shared/hostCapabilities';
import { LitElement, css, html, nothing } from 'lit';
import { property, state } from 'lit/decorators.js';
import type { PageModel, StartMode, WebviewToHost } from '../../shared/protocol';
import { fieldRows, splitButton, theme } from '../../theme/theme.css';
import '../shared/augment-view';
import './field';
import './source-preview';
import './split-button';

const START_ITEMS = [
  { id: 'background', label: 'Start in background' },
  { id: 'plan', label: 'First make a plan' },
  { id: 'terminal', label: 'Start in terminal' },
  { id: 'skill', label: 'View skill' },
];
const EVOLVE_PLAN_ITEMS = [
  { id: 'plan', label: 'Review experiment plan' },
  { id: 'skill', label: 'View skill' },
];
const EVOLVE_CONTROL_ITEMS = [
  { id: 'background', label: 'Start in background' },
  { id: 'skill', label: 'View skill' },
];

const gateWords = (gate: string): string =>
  gate === 'auto'
    ? 'Auto-updated'
    : gate === 'confirm'
      ? 'Confirm first'
      : 'Approval required';

const gateHint = (gate: string): string =>
  `Autonomy of this skill: ${gate}. ${
    gate === 'auto'
      ? 'An agent may change this page directly.'
      : 'An agent proposes a change and you decide before anything is applied.'
  }`;

function stripFrontmatterForCompare(raw: string): string {
  const clean = String(raw ?? '').replace(/^\uFEFF/, '');
  const m = /^---\r?\n[\s\S]*?\r?\n---(?:\r?\n|$)/.exec(clean);
  return (m ? clean.slice(m[0].length) : clean).trim();
}

function normalizeForDupCheck(raw: string): string {
  return String(raw ?? '')
    .toLowerCase()
    .replace(/[#>*_`~|-]+/g, ' ')
    .replace(/\s+/g, ' ')
    .trim();
}

/** Returns true when a document page's markdown body merely repeats the extracted preview chunks. */
export function isDuplicateDocumentBody(
  body: string,
  preview: PageModel['preview'],
): boolean {
  if (!preview || preview.kind !== 'document') return false;
  const bodyCore = stripFrontmatterForCompare(body);
  if (!bodyCore) return true;
  const chunkText = preview.chunks.map((c) => c.text).join(' ');
  const nb = normalizeForDupCheck(bodyCore);
  const nc = normalizeForDupCheck(chunkText);
  if (!nb) return true;
  if (!nc) return false;
  if (nb === nc || nc.includes(nb)) return true;
  // Also catch the common case where frontmatter + title + text appear verbatim inside chunks or vice versa.
  const nbShort = nb.slice(0, 120);
  return nbShort.length >= 24 && nc.includes(nbShort) && nb.length <= nc.length * 1.15;
}

function formatFactLabel(name: string, label?: string): string {
  const raw = (label ?? '').trim() || name;
  return raw.replace(/[_-]+/g, ' ').replace(/\b\w/g, (c) => c.toUpperCase());
}

/**
 * Page as UI (SPEC §3.4): header with the Skill link, the typed field
 * form, summary, body, the gate state, the skill's actions as Skill split
 * buttons and the Page | Markdown toggle. Read-only until BACKEND_GAPS
 * PR-1. Talks to the host only through `escurel-message` events that
 * main.ts forwards over postMessage.
 */
export class EscurelPageAsUi extends LitElement {
  static styles = [
    theme,
    splitButton,
    fieldRows,
    markdownStyles,
    css`
      :host {
        padding: 12px 20px 40px;
      }
      header {
        display: flex;
        justify-content: space-between;
        align-items: center;
        gap: 12px;
        flex-wrap: wrap;
      }
      .toggle {
        display: inline-flex;
        border: 1px solid var(--escurel-border);
        border-radius: 2px;
      }
      .toggle button[aria-pressed='true'] {
        background: var(--vscode-button-background);
        color: var(--vscode-button-foreground);
        /* Weight and an inset ring, so the selection never depends on a fill (high contrast has none). */
        font-weight: 600;
        box-shadow: inset 0 0 0 2px var(--vscode-contrastActiveBorder, transparent);
      }
      h1 {
        font-size: 1.5em;
        margin: 8px 0 2px;
      }
      .subline,
      .skill-row {
        color: var(--escurel-muted);
        font-size: 0.9em;
      }
      .skill-facts {
        color: var(--escurel-muted);
        font-size: 0.85em;
        margin-top: 2px;
      }
      .stale-badge {
        border: 1px solid var(--vscode-editorWarning-foreground);
        color: var(--vscode-editorWarning-foreground);
        border-radius: 3px;
        padding: 0 5px;
        margin-right: 6px;
        font-weight: 600;
      }
      /* A link, not a pill: high-contrast themes draw a border on every button. */
      .skill-link {
        color: var(--escurel-skill);
        font-weight: 600;
        padding: 0 2px;
        border: 0;
        text-decoration: underline;
      }
      .runs-link {
        border: 0;
        padding: 0;
        color: var(--vscode-textLink-foreground);
        text-decoration: underline;
        margin-left: 8px;
      }
      section {
        margin-top: 18px;
      }
      section > h2 {
        font-size: 1em;
        margin: 0 0 6px;
        display: flex;
        gap: 8px;
        align-items: baseline;
      }
      .gate {
        display: inline-flex;
        gap: 4px;
        align-items: center;
        padding: 1px 7px;
        border-radius: 999px;
        font-size: 0.85em;
        border: 1px solid var(--vscode-editorWarning-foreground);
        color: color-mix(
          in srgb,
          var(--vscode-editorWarning-foreground) 55%,
          var(--vscode-foreground)
        );
      }
      .gate.auto {
        border-color: var(--escurel-border);
        color: var(--escurel-muted);
      }
      .meta-bar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px 10px;
        margin: 2px 0 6px;
        color: var(--escurel-muted);
        font-size: 0.88em;
      }
      .meta-dot {
        opacity: 0.55;
      }
      .report-meta-pill strong {
        font-weight: 600;
        color: var(--escurel-muted);
        margin-right: 4px;
      }
      .source-strip .head {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
      }
      .source-strip .head .spacer {
        flex: 1;
      }
      .source-strip .notes {
        margin-top: 4px;
        color: var(--escurel-muted);
      }
      .source-strip .chip {
        display: inline-flex;
        align-items: center;
        gap: 4px;
        border: 1px solid var(--vscode-editorInfo-foreground, var(--escurel-border));
        border-radius: 9px;
        padding: 0 8px;
        white-space: nowrap;
        font-size: 0.9em;
      }
      .source-strip svg.lock {
        flex: none;
      }
      .source-strip button.retry,
      .source-strip button.add-note {
        padding: 1px 8px;
        color: var(--vscode-button-secondaryForeground);
        background: var(--vscode-button-secondaryBackground);
        border: 1px solid var(--vscode-button-border, var(--vscode-contrastBorder, transparent));
        border-radius: 2px;
        cursor: pointer;
      }
      .write-back .lead {
        display: inline-flex;
        align-items: center;
        gap: 4px;
        flex: none;
        font-weight: 700;
      }
      .write-back .lead svg {
        align-self: center;
      }
      details.page-meta {
        margin: 2px 0 6px;
        color: var(--escurel-muted);
        font-size: 0.9em;
      }
      details.page-meta summary {
        cursor: pointer;
      }
      section > h2 .lock {
        vertical-align: -1px;
        margin-right: 4px;
      }
      .source-strip {
        margin: 8px 0;
        padding: 6px 10px;
        border: 1px solid var(--escurel-border);
        border-left: 3px solid var(--vscode-textLink-foreground);
        border-radius: 3px;
        color: var(--vscode-foreground);
        background: var(--vscode-textBlockQuote-background, transparent);
      }
      .source-strip.problem {
        border-left-color: var(--vscode-editorWarning-foreground);
      }
      /* The warning colour is a ~3:1 amber on a light page: mixed with the foreground it stays amber and
         reads at 4.5:1 in every theme. The icon and the word say it as well. */
      .source-strip .issue {
        display: block;
        color: color-mix(
          in srgb,
          var(--vscode-editorWarning-foreground) 55%,
          var(--vscode-foreground)
        );
      }
      /* Data that came from an outside system: marked, and never styled as the page's own. */
      .source-strip .external {
        border: 1px solid var(--vscode-editorInfo-foreground, var(--escurel-border));
        border-radius: 3px;
        padding: 0 5px;
        white-space: nowrap;
      }
      .source-strip button.propose {
        margin-left: 8px;
        padding: 1px 8px;
        color: var(--vscode-button-secondaryForeground);
        background: var(--vscode-button-secondaryBackground);
        border: 1px solid var(--vscode-button-border, var(--vscode-contrastBorder, transparent));
        border-radius: 2px;
        cursor: pointer;
      }
      .write-back {
        display: flex;
        align-items: baseline;
        gap: 8px;
        margin: 8px 0;
        padding: 6px 10px;
        border-left: 3px solid var(--vscode-textLink-foreground);
        color: var(--vscode-foreground);
      }
      /* Inside the source box the last change is a part of it, not a banner of its own. */
      .source-strip .write-back {
        margin: 8px 0 0;
        padding: 6px 0 0;
        border-left: 0;
        border-top: 1px solid var(--escurel-border);
      }
      .write-back.problem {
        border-left-color: var(--vscode-editorWarning-foreground);
        color: color-mix(
          in srgb,
          var(--vscode-editorWarning-foreground) 55%,
          var(--vscode-foreground)
        );
      }
      /* A column of the source row: a quiet accent on its label, and the words for a screen reader. */
      .field[data-source='true'] .name {
        border-left: 2px solid var(--vscode-textLink-foreground);
        padding-left: 6px;
      }
      .visually-hidden {
        position: absolute;
        width: 1px;
        height: 1px;
        overflow: hidden;
        clip-path: inset(50%);
        white-space: nowrap;
      }
      .viewer {
        margin: 4px 0 8px;
        color: var(--escurel-muted);
      }
      .viewer button {
        appearance: none;
        background: none;
        border: 0;
        padding: 0;
        font: inherit;
        color: var(--vscode-textLink-foreground);
        text-decoration: underline;
        cursor: pointer;
      }
      .report .kpis {
        display: flex;
        flex-wrap: wrap;
        gap: 12px;
        margin: 6px 0 12px;
      }
      .report .kpi {
        min-width: 140px;
        padding: 8px 14px;
        border: 1px solid var(--vscode-widget-border, var(--vscode-panel-border));
        border-radius: 4px;
        background: var(--vscode-editorWidget-background, transparent);
      }
      .report .kpi-value {
        font-size: 1.6em;
        font-weight: 600;
        line-height: 1.2;
      }
      .report .kpi-label {
        color: var(--escurel-muted);
      }
      .report {
        container-type: inline-size;
      }
      .report table {
        border-collapse: collapse;
        margin: 6px 0;
        width: 100%;
      }
      .report .constants {
        color: var(--escurel-muted);
        margin: 2px 0 8px;
      }
      .report th,
      .report td {
        text-align: left;
        padding: 4px 10px;
        border-bottom: 1px solid var(--vscode-widget-border, var(--vscode-panel-border));
      }
      .report th {
        color: var(--escurel-muted);
        font-weight: 600;
      }
      /* On a narrow page a row would run off the edge: each row becomes a small card, a column's name
         above its value, laid out as many to a line as fit. */
      @container (max-width: 760px) {
        .report table,
        .report tbody,
        .report tr,
        .report td {
          display: block;
        }
        .report thead {
          display: none;
        }
        .report tr {
          display: grid;
          grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
          gap: 2px 12px;
          padding: 8px 4px;
          border-bottom: 1px solid var(--vscode-widget-border, var(--vscode-panel-border));
        }
        .report td {
          border: 0;
          padding: 2px 6px;
        }
        .report td::before {
          content: attr(data-label);
          display: block;
          color: var(--escurel-muted);
          font-size: 0.85em;
        }
      }
      .thread-strip {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
        margin: 8px 0;
        padding: 4px 8px;
        border: 1px solid var(--vscode-widget-border, var(--vscode-contrastBorder, transparent));
        border-radius: 3px;
        color: var(--vscode-descriptionForeground);
      }
      .thread-strip button {
        color: var(--vscode-textLink-foreground);
        text-decoration: underline;
      }
      .run-status.failed,
      .run-status.dead_letter,
      .run-status.cancelled {
        color: var(--vscode-errorForeground);
      }

      .unset-fields {
        margin-top: 8px;
        color: var(--escurel-muted);
        font-size: 0.9em;
      }
      .unset-fields summary {
        cursor: pointer;
        user-select: none;
        padding: 2px 0;
      }
      .unset-fields-list {
        margin-top: 4px;
      }
      .report-meta {
        margin-top: 8px;
      }
      .report-meta-strip {
        display: flex;
        flex-wrap: wrap;
        gap: 6px;
        align-items: center;
      }
      .report-meta-pill {
        display: inline-flex;
        align-items: center;
        gap: 4px;
        padding: 2px 9px;
        border-radius: 999px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-editorWidget-background, var(--vscode-editor-background));
        color: var(--escurel-muted);
        font-size: 0.82em;
      }
      .report-props {
        margin-top: 6px;
        color: var(--escurel-muted);
        font-size: 0.86em;
      }
      .report-props summary {
        cursor: pointer;
        user-select: none;
      }
      .report-body-section {
        margin-top: 10px;
      }
      .report-body {
        border: 0;
        padding: 0;
      }
      .summary {
        white-space: pre-wrap;
      }
      .body {
        border: 1px solid var(--escurel-border);
        border-radius: 2px;
        padding: 8px 12px;
      }
      .actions {
        display: flex;
        flex-wrap: wrap;
        gap: 8px;
      }
      .status {
        padding: 24px;
        color: var(--escurel-muted);
      }
      .error {
        color: var(--vscode-errorForeground);
      }
      .status.error {
        display: flex;
        align-items: center;
        flex-wrap: wrap;
        gap: 10px;
      }
      .status.error .viz-retry-btn {
        font: inherit;
        font-size: 0.85em;
        font-weight: 600;
        padding: 3px 10px;
        border-radius: 5px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-button-secondaryBackground);
        color: var(--vscode-button-secondaryForeground);
        cursor: pointer;
      }
    `,
  ];
  static properties = {
    model: { attribute: false },
    error: { attribute: false },
    hostCapabilities: { attribute: false },
    view: { state: true },
  };

  @property({ attribute: false }) model?: PageModel;
  @property({ attribute: false }) error?: string;
  /** What became of the last companion form (host answer). */
  @property({ attribute: false }) augmentResult?: { id: string; ok: boolean; message: string };
  /** Hide the internal Page | Markdown toggle when the embedding shell supplies its own toolbar toggle. */
  @property({ type: Boolean }) hideViewToggle = false;
  /**
   * When embedded beside Knowledge Explorer's right rail (`true`), suppress duplicate
   * provenance (`page-meta`), `.thread-strip`, top `Runs` link, and bottom follow-up split buttons
   * (those live in the right rail). Defaults to `false` so standalone VS Code / MCP Apps stay intact.
   */
  @property({ type: Boolean }) hasSideRail = false;
  /** Message types the host acts on; anything else is not offered. Absent: the host handles all. */
  @property({ attribute: false }) hostCapabilities?: HostCapabilities;
  /** The host holds every save as a draft, whatever the skill's review gate says (VS Code). */
  @property({ type: Boolean }) savesAreDrafts = false;
  @state() private view: 'page' | 'markdown' = 'page';

  private can(action: WebviewToHost['type']): boolean {
    return hostCan(this.hostCapabilities, action);
  }

  private saveNote(gate: string): string {
    const direct = gate === 'auto' && !this.savesAreDrafts;
    if (!this.can('show-raw')) return 'This view is read-only.';
    return direct
      ? 'This form is read-only. Switch to Markdown to edit. Saving applies your change directly.'
      : 'This form is read-only. Switch to Markdown to edit; a save is held as your draft until you promote it.';
  }

  override connectedCallback(): void {
    super.connectedCallback();
    // A wikilink anywhere in the page (body, a markdown field) bubbles up to here.
    this.addEventListener('escurel-wikilink', (e) => this.onWikilink(e));
    this.addEventListener('escurel-viz-retry', this.onVizRetry);
  }

  override disconnectedCallback(): void {
    this.removeEventListener('escurel-viz-retry', this.onVizRetry);
    super.disconnectedCallback();
  }

  private readonly onVizRetry = (): void => {
    if (this.can('refresh')) this.send({ type: 'refresh' });
  };

  private onWikilink(e: Event): void {
    this.send({ type: 'open-wikilink', wikilink: (e as CustomEvent<string>).detail });
  }

  private send(message: WebviewToHost): void {
    this.dispatchEvent(
      new CustomEvent<WebviewToHost>('escurel-message', {
        detail: message,
        bubbles: true,
        composed: true,
      }),
    );
  }

  private showRaw(): void {
    this.view = 'markdown';
    this.send({ type: 'show-raw' });
  }

  private start(skill: string, id: string): void {
    if (id === 'skill') return this.send({ type: 'view-skill', skill });
    this.send({ type: 'start-skill', skill, mode: id as StartMode });
  }

  /** What a row of an `instances: rows` skill is: read-only data from a source, plus the person's notes. */
  private reportSection(r: ReportModel) {
    const kpis = r.views.filter((v) => v.kind === 'kpi');
    const tables = r.views.filter((v) => v.kind === 'table');
    return html`<section class="report">
      <h2>${r.title}</h2>
      ${
        kpis.length
          ? html`<div class="kpis">
              ${kpis.map(
                (k) =>
                  html`<div class="kpi">
                    <div class="kpi-value">${k.value}</div>
                    <div class="kpi-label">${k.label}</div>
                  </div>`,
              )}
            </div>`
          : nothing
      }
      ${tables.map(
        (t) =>
          html`${
              t.constants?.length
                ? html`<p class="muted constants">
                    Same on every row: ${t.constants.map(([k, v]) => `${k} ${v}`).join(' · ')}
                  </p>`
                : nothing
            }
            <table>
              <thead>
                <tr>
                  ${t.columns.map((c) => html`<th scope="col">${c}</th>`)}
                </tr>
              </thead>
              <tbody>
                ${t.rows.map(
                  (row) =>
                    html`<tr>
                      ${row.map((c, i) => html`<td data-label=${t.columns[i] ?? ''}>${c}</td>`)}
                    </tr>`,
                )}
              </tbody>
            </table>

            ${t.more ? html`<p class="muted more">${t.more} more not shown</p>` : nothing}`,
      )}
      ${r.chartsNote ? html`<p class="muted charts-note">The chart for this report is not drawn in this view.</p>` : nothing}
    </section>`;
  }

  private sourceStrip(
    source: NonNullable<PageModel['source']>,
    writeBack: NonNullable<PageModel['writeBack']> | undefined,
  ) {
    const b = sourceBanner(source);
    return html`<div class="source-strip ${b.problem ? 'problem' : ''}" role="note">
      <div class="head">
        <strong>${lockIcon()} ${b.headline}</strong>
        ${b.chips.map(
          (c) => html`<span class="chip external" title=${c.title}>${lockIcon()} ${c.label}</span>`,
        )}
        <span class="spacer"></span>
        ${
          b.notes.action && this.can('show-raw')
            ? html`<button
                class="add-note"
                title="Open the Markdown tab, where your notes live"
                @click=${() => this.showRaw()}
              >
                ${b.notes.action}
              </button>`
            : nothing
        }
        ${(this.can('propose-write-back') ? (source.writableColumns ?? []) : []).map(
          (field) =>
            html`<button
              class="propose"
              title="Propose a change to ${field} in the source. A reviewer approves it before the source is touched."
              @click=${() => this.send({ type: 'propose-write-back', field })}
            >
              Change ${field}…
            </button>`,
        )}
      </div>
      <div class="notes">${b.notes.text}</div>
      ${
        b.issue
          ? html`<div class="issue" title=${b.issue.detail}>
              ${b.issue.text}
              ${
                b.issue.retry && this.can('refresh')
                  ? html`<button class="retry" @click=${() => this.send({ type: 'refresh' })}>
                      Retry
                    </button>`
                  : nothing
              }
            </div>`
          : nothing
      }
      ${writeBack ? this.writeBackLine(writeBack) : nothing}
    </div>`;
  }

  /** What the last change sent to the source did (from its `escurel:write-back` events). */
  private writeBackLine(status: NonNullable<PageModel['writeBack']>) {
    const bad =
      status.outcome === 'failed' || status.outcome === 'rejected' || status.outcome === 'conflict';
    const lead = writeBackLead(status.outcome);
    const icon =
      lead.tone === 'ok' ? checkIcon() : lead.tone === 'pending' ? syncIcon() : warnIcon();
    return html`<div class="write-back ${bad ? 'problem' : ''}" role="status">
      <span class="lead">${icon}<span>${lead.word}</span></span
      >${writeBackLine(status)}
    </div>`;
  }

  override render() {
    if (this.error) {
      return html`<div class="status error" role="alert">
        <span class="error-message">${this.error}</span>
        ${this.can('refresh')
          ? html`<button
              type="button"
              class="viz-retry-btn"
              @click=${() => this.send({ type: 'refresh' })}
            >
              Retry
            </button>`
          : nothing}
      </div>`;
    }
    const m = this.model;
    if (!m) return html`<div class="status">Loading…</div>`;
    const gate = m.skill.autonomy;
    return html`
      ${this.hideViewToggle || !this.can('show-raw')
        ? nothing
        : html`<header>
            <span class="toggle" role="group" aria-label="View">
              <button
                aria-pressed=${this.view === 'page' ? 'true' : 'false'}
                @click=${() => (this.view = 'page')}
              >
                Page
              </button>
              <button
                aria-pressed=${this.view === 'markdown' ? 'true' : 'false'}
                @click=${this.showRaw}
              >
                Markdown
              </button>
            </span>
          </header>`}
      <h1>${m.title}</h1>
      <div class="meta-bar">
        <span class="skill-inline">
          ${this.can('view-skill')
            ? html`<button
                class="skill-link"
                title="View skill"
                @click=${() => this.send({ type: 'view-skill', skill: m.skill.id })}
              >
                ${m.skill.id}
              </button>`
            : m.skill.id}
        </span>
        <span class="meta-dot" aria-hidden="true">·</span>
        <span class="gate ${gate}" title=${gateHint(gate)}>${gateWords(gate)}</span>
        ${m.skill.readOnly ? html`<span class="chip">${m.skill.layer} · read-only</span>` : nothing}
        ${!this.hasSideRail && m.lastWrittenBy
          ? html`<span class="meta-dot" aria-hidden="true">·</span><span>Updated by ${m.lastWrittenBy}</span>`
          : nothing}
        ${!this.hasSideRail && this.can('show-runs')
          ? html`<button
              class="runs-link show-runs"
              title="Open Runs, showing only the runs that worked on this record"
              @click=${() => this.send({ type: 'show-runs' })}
            >
              Runs
            </button>`
          : nothing}
        ${m.chat && this.can('ask-about-record')
          ? html`<button
              class="runs-link ask-record"
              title="Open Chat about this record: it is the context of every question"
              @click=${() => this.send({ type: 'ask-about-record' })}
            >
              Ask about this record
            </button>`
          : nothing}
      </div>
      ${this.hasSideRail
        ? nothing
        : html`<details class="page-meta">
            <summary>Page details</summary>
            <div>
              page id ${m.pageId} · data from ${backendLabel(m.skill.backend)}
              ${(m.skill.summary ?? m.skill.description)?.trim()
                ? html` — ${(m.skill.summary ?? m.skill.description).trim()}`
                : nothing}
            </div>
            ${m.source && !m.thread ? html`<p class="muted no-thread-note">${noThreadNote(true, false)}</p>` : nothing}
            ${m.skill.facts?.length
              ? html`<div class="skill-facts">
                  ${m.skill.stale ? html`<span class="stale-badge">Stale</span>` : nothing}
                  ${m.skill.facts.filter((f) => f !== 'stale').join(' · ')}
                </div>`
              : nothing}
          </details>`}
      ${
        m.viewer && this.can('view-skill')
          ? html`<div class="viewer">
              ${m.report ? 'Figures from' : 'Chart:'}
              <button
                class="open-report"
                @click=${() => this.send({ type: 'view-skill', skill: m.viewer!.report })}
              >
                ${m.viewer.report}
              </button>
              ${m.report ? nothing : '(rendered by Peacock)'}
            </div>`
          : nothing
      }
      ${
        !this.hasSideRail && m.thread && this.can('open-thread') && this.can('open-run')
          ? html`<div class="thread-strip">
              <span>Thread</span>
              <button
                class="open-thread"
                aria-label="Open thread for this page's last run"
                @click=${() => this.send({ type: 'open-thread', rootEventId: m.thread!.rootEventId })}
              >
                Open thread
              </button>
              <span aria-hidden="true">→</span>
              <button
                class="open-run"
                title=${m.thread.runId}
                @click=${() => this.send({ type: 'open-run', runId: m.thread!.runId })}
              >
                Open run
              </button>
              ${
                m.thread.runStatus
                  ? html`<span class="run-status ${m.thread.runStatus}"
                      >${statusWord(m.thread.runStatus)}</span
                    >`
                  : nothing
              }
              <span aria-hidden="true">→</span>
              <span>this page</span>
            </div>`
          : nothing
      }
      ${m.source ? this.sourceStrip(m.source, m.writeBack) : m.writeBack ? this.writeBackLine(m.writeBack) : nothing}

      ${(() => {
        const isEmptyField = (f: PageModel['fields'][number]) =>
          f.value === null ||
          f.value === undefined ||
          (typeof f.value === 'string' && f.value.trim() === '') ||
          (Array.isArray(f.value) && f.value.length === 0) ||
          (!f.links?.length && (f.display ?? '').trim() === '');
        const isVisualReport = !m.editable && !!m.renderedViz?.length;
        if (isVisualReport) {
          const nonEmpty = m.fields.filter((f) => !isEmptyField(f) && f.name !== 'title' && f.name !== 'summary');
          const pills: Array<{ label: string; value: string; isTag?: boolean }> = [];
          const shownFieldNames = new Set<string>();
          for (const f of nonEmpty) {
            const isTag = f.name.toLowerCase() === 'tags';
            const label = formatFactLabel(f.name, f.label);
            if (Array.isArray(f.value)) {
              const items = f.value.map((item) => String(item ?? '').trim()).filter(Boolean);
              let shownCount = 0;
              for (const s of items) {
                if (pills.length < 8) {
                  pills.push({ label, value: s, isTag });
                  shownCount++;
                }
              }
              if (items.length > 0 && shownCount === items.length) {
                shownFieldNames.add(f.name);
              }
            } else if (f.display.trim() && pills.length < 8) {
              pills.push({ label, value: f.display.trim() });
              shownFieldNames.add(f.name);
            }
          }
          const extraFields = nonEmpty.filter((f) => !shownFieldNames.has(f.name));
          if (!pills.length && !extraFields.length) return nothing;
          return html`<section class="report-meta">
            ${pills.length
              ? html`<div class="report-meta-strip">
                  ${pills.map((pill) =>
                    pill.isTag
                      ? html`<span class="report-meta-pill" title=${`Tag: ${pill.value}`}>#${pill.value}</span>`
                      : html`<span class="report-meta-pill"><strong>${pill.label}</strong>${pill.value}</span>`,
                  )}
                </div>`
              : nothing}
            ${extraFields.length
              ? html`<details class="report-props">
                  <summary>More properties (${extraFields.length})</summary>
                  <div class="unset-fields-list">
                    ${extraFields.map(
                      (f) =>
                        html`<escurel-field
                          .field=${f}
                          ?editable=${false}
                          ?source=${isSourceField(m.source, f)}
                        ></escurel-field>`,
                    )}
                  </div>
                </details>`
              : nothing}
          </section>`;
        }
        const shouldSplit = !m.editable && !m.source;
        const hideTitleRow = !m.editable;
        const baseFields = hideTitleRow
          ? m.fields.filter((f) => f.name !== 'title' && f.name !== 'name')
          : m.fields;
        const shownFields = shouldSplit
          ? baseFields.filter((f) => f.required || !isEmptyField(f))
          : baseFields.filter((f) => m.editable || !isEmptyField(f) || f.required);
        const emptyFields = !m.editable
          ? baseFields.filter((f) => !f.required && isEmptyField(f))
          : [];
        return shownFields.length || emptyFields.length
          ? html`<section class="fields">
              ${shownFields.map(
                (f) =>
                  html`<escurel-field
                    .field=${f}
                    ?editable=${m.editable}
                    ?source=${isSourceField(m.source, f)}
                  ></escurel-field>`,
              )}
              ${emptyFields.length
                ? html`<details class="unset-fields">
                    <summary>
                      + ${emptyFields.length} unset optional field${emptyFields.length === 1 ? '' : 's'}
                    </summary>
                    <div class="unset-fields-list">
                      ${emptyFields.map(
                        (f) =>
                          html`<escurel-field
                            .field=${f}
                            ?editable=${m.editable}
                            ?source=${isSourceField(m.source, f)}
                          ></escurel-field>`,
                      )}
                    </div>
                  </details>`
                : nothing}
              ${
                m.editable
                  ? html`<p class="muted readonly-note">Editing a field updates your live draft.</p>`
                  : nothing
              }
            </section>`
          : nothing;
      })()}

      ${m.report ? this.reportSection(m.report) : nothing}
      ${
        m.augment && this.can('augment-action')
          ? html`<escurel-augment
              .view=${m.augment}
              .result=${this.augmentResult}
              @augment-action=${(e: CustomEvent<{ id: string }>) =>
                this.send({ type: 'augment-action', id: e.detail.id })}
              @augment-form=${(e: CustomEvent<{ id: string; values: Record<string, unknown> }>) =>
                this.send({ type: 'augment-form', id: e.detail.id, values: e.detail.values })}
            ></escurel-augment>`
          : nothing
      }
      ${
        m.preview
          ? html`<section>
              <h2>${lockIcon()}Source data · read-only</h2>
              <escurel-source-preview
                .preview=${m.preview}
                .resource=${m.resource}
                .contentType=${m.preview.kind === 'document' ? m.preview.contentType : undefined}
                .title=${m.preview.kind === 'document' ? (m.preview.title ?? m.title) : ''}
                @open-original=${() => this.send({ type: 'open-original' })}
              ></escurel-source-preview>
            </section>`
          : nothing
      }
      ${
        m.summary
          ? html`<section>
              <h2>Summary <span class="muted">agent-written</span></h2>
              <div class="summary">${m.summary}</div>
            </section>`
          : nothing
      }

      ${
        isDuplicateDocumentBody(m.body, m.preview)
          ? nothing
          : html`<section class=${!m.editable && m.renderedViz?.length ? 'report-body-section' : ''}>
              ${!m.editable && m.renderedViz?.length ? nothing : html`<h2>${m.preview?.kind === 'document' ? 'Notes' : 'Body'}</h2>`}
              <div class=${`body md ${!m.editable && m.renderedViz?.length ? 'report-body' : ''}`}>
                ${renderMarkdown(
                  m.body,
                  m.charts ? new Map(Object.entries(m.charts)) : undefined,
                  m.renderedViz,
                  { canRetry: this.can('refresh') },
                )}
              </div>
            </section>`
      }

      ${
        !this.hasSideRail && m.actions.length && this.can('start-skill')
          ? html`<section>
              <h2>Follow-ups <span class="muted">declared by skill ${m.skill.id}</span></h2>
              <div class="actions">
                ${m.actions.map(
                  (a) =>
                    html`<escurel-split-button
                      class="skill-button"
                      noun="skill"
                      .label=${a.label}
                      title=${
                        a.skill === 'evolve_run'
                          ? 'Review the problem revision and make an experiment plan'
                          : `Starts skill ${a.skill} with an agent on this page`
                      }
                      .header=${`skill ${a.skill}`}
                      .items=${
                        a.skill === 'evolve_run'
                          ? EVOLVE_PLAN_ITEMS
                          : isEvolveReviewControl(a.skill)
                            ? EVOLVE_CONTROL_ITEMS
                            : START_ITEMS
                      }
                      @primary=${() => this.start(a.skill, a.skill === 'evolve_run' ? 'plan' : 'background')}
                      @select=${(e: CustomEvent<string>) => this.start(a.skill, e.detail)}
                    ></escurel-split-button>`,
                )}
              </div>
            </section>`
          : nothing
      }
    `;
  }
}
customElements.define('escurel-page-as-ui', EscurelPageAsUi);
