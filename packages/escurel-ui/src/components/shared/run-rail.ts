import { LitElement, css, html, nothing, type PropertyValues } from 'lit';
import { property, state } from 'lit/decorators.js';
import { theme } from '../../theme/theme.css';
import type { ActionView } from '../../shared/protocol';
import type { Runtime, Skill } from '../../shared/types';
import type { RecentRunEntry } from '../../shared/runModel';
import { isSystemSkillId } from '../../shared/skillPage';
import { evaluateRunRoute, type RunTargetSelection } from '../../shared/routing';
import { buildManualTriggerEvent, type EscurelTransport, type NeighbourEdge } from '../../transport/types';
import { parseGatewayTime } from '../../shared/time';
import './run-target';
import type { RunTargetChangeDetail } from './run-target';

export interface RailLinkItem {
  direction: 'inbound' | 'outbound';
  title: string;
  edge: NeighbourEdge;
}

export interface RailFactRow {
  label: string;
  value: string;
}

function compactAge(raw?: string): string {
  if (!raw) return '';
  const d = parseGatewayTime(raw);
  if (!d) return '';
  const mins = Math.max(0, Math.floor((Date.now() - d.getTime()) / 60_000));
  if (mins < 1) return 'now';
  if (mins < 60) return `${mins}m`;
  const hrs = Math.floor(mins / 60);
  if (hrs < 24) return `${hrs}h`;
  return `${Math.floor(hrs / 24)}d`;
}

function compactRunStatus(entry: RecentRunEntry): { label: string; tone: 'ok' | 'warn' | 'bad' | 'accent' } {
  const raw = (entry.rawStatus ?? entry.status).toLowerCase();
  if (raw === 'processed' || raw === 'done') return { label: 'Done', tone: 'ok' };
  if (raw === 'planned' || raw === 'plan ready') return { label: 'Plan', tone: 'accent' };
  if (raw === 'running') return { label: 'Running', tone: 'accent' };
  if (raw === 'failed' || raw === 'dead_letter' || raw === 'gave up' || raw === 'cancelled') {
    return { label: raw === 'cancelled' ? 'Cancelled' : 'Failed', tone: 'bad' };
  }
  return { label: entry.status, tone: 'warn' };
}

/**
 * Unified hairline-divided right rail for Knowledge Explorer (`<escurel-run-rail>`).
 * Zero tabs, zero white card boxes, zero empty link cards.
 * Sections (top to bottom, separated by 1px hairlines):
 *   1. RUN (on `page` & `skill` views): Skill (`<optgroup label="Follow-ups">` + Skills),
 *      `[ Run | Plan ]`, `<escurel-run-target>`, collapsible `+ Add note…`, CTA button.
 *   2. RECENT RUNS (omitted when 0)
 *   3. LINKS (omitted when 0)
 *   4. ABOUT + collapsed `▸ Technical`
 */
export class EscurelRunRail extends LitElement {
  @property({ attribute: false }) transport?: EscurelTransport;
  @property({ type: String }) viewKind: 'home' | 'page' | 'skill' | 'draft' = 'home';
  @property({ type: String }) pageId = '';
  @property({ type: String }) skillId = '';
  @property({ attribute: false }) skills: Skill[] = [];
  @property({ attribute: false }) runtimes: Runtime[] = [];
  @property({ attribute: false }) followUpActions: ActionView[] = [];
  @property({ attribute: false }) recentRuns: RecentRunEntry[] = [];
  @property({ attribute: false }) links: RailLinkItem[] = [];
  @property({ attribute: false }) aboutRows: RailFactRow[] = [];
  @property({ attribute: false }) technicalRows: RailFactRow[] = [];
  @property({ type: Boolean }) canShowRuns = false;
  @property({ type: Boolean }) canOpenRun = false;
  @property({ type: Boolean, attribute: 'compact-mobile', reflect: true }) compactMobile = false;

  @state() private selectedSkill = '';
  @state() private selectedMode: 'run' | 'plan' = 'run';
  @state() private targetSelection: RunTargetSelection = {};
  @state() private noteOpen = false;
  @state() private noteText = '';
  @state() private submitting = false;
  @state() private errorMessage = '';
  @state() private confirmation?: { eventId: string; runId?: string };

  static override styles = [
    theme,
    css`
      :host {
        display: flex;
        flex-direction: column;
        min-width: 0;
        color: var(--vscode-foreground, #0f172a);
        background: var(--vscode-sideBar-background, #f8fafc);
        font-size: 12.5px;
      }
      .rail-header {
        display: flex;
        align-items: center;
        justify-content: space-between;
        height: 38px;
        padding: 0 10px 0 14px;
        border-bottom: 1px solid var(--escurel-border);
        box-sizing: border-box;
        flex: none;
      }
      .section-title {
        font-size: 11px;
        font-weight: 600;
        text-transform: uppercase;
        letter-spacing: 0.05em;
        color: var(--escurel-muted);
        margin: 0;
      }
      .close-btn {
        width: 24px;
        height: 24px;
        padding: 0;
        border: none;
        border-radius: 5px;
        background: transparent;
        color: var(--escurel-muted);
        font-size: 15px;
        line-height: 1;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        cursor: pointer;
      }
      .close-btn:hover {
        background: var(--vscode-list-hoverBackground, #e2e8f0);
        color: var(--vscode-foreground, #0f172a);
      }
      .rail-section {
        padding: 12px 14px;
        border-bottom: 1px solid var(--escurel-border);
        display: flex;
        flex-direction: column;
        gap: 9px;
      }
      .rail-section:last-child {
        border-bottom: none;
      }
      .section-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 6px;
      }
      .run-grid {
        display: grid;
        grid-template-columns: 44px minmax(0, 1fr);
        gap: 7px 8px;
        align-items: center;
      }
      .run-grid label {
        font-size: 12px;
        font-weight: 500;
        color: var(--escurel-muted);
        white-space: nowrap;
      }
      .run-grid select {
        width: 100%;
        min-width: 0;
        height: 28px;
        padding: 2px 7px;
        font: inherit;
        font-size: 12px;
        border-radius: 6px;
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        background: var(--vscode-input-background, #ffffff);
        color: var(--vscode-input-foreground, #0f172a);
        box-sizing: border-box;
      }
      .run-grid select:focus-visible,
      .note-input:focus-visible {
        outline: 2px solid color-mix(in srgb, var(--vscode-focusBorder, #0b4f4a) 35%, transparent);
        outline-offset: 0;
        border-color: var(--vscode-focusBorder, #0b4f4a);
      }
      .segmented {
        display: grid;
        grid-template-columns: 1fr 1fr;
        padding: 2px;
        border-radius: 7px;
        background: color-mix(in srgb, var(--vscode-foreground, #0f172a) 5%, transparent);
        border: 1px solid var(--escurel-border);
        box-sizing: border-box;
      }
      .segmented button {
        border: 1px solid transparent;
        background: transparent;
        color: var(--escurel-muted);
        font-size: 12px;
        font-weight: 500;
        padding: 3px 8px;
        border-radius: 5px;
        cursor: pointer;
      }
      .segmented button[aria-pressed='true'] {
        background: var(--vscode-editor-background, #ffffff);
        border-color: var(--escurel-border);
        color: var(--vscode-foreground, #0f172a);
        font-weight: 600;
        box-shadow: 0 1px 2px color-mix(in srgb, #0f172a 7%, transparent);
      }
      .note-toggle {
        align-self: flex-start;
        background: none;
        border: none;
        padding: 0;
        font-size: 12px;
        color: var(--escurel-muted);
        cursor: pointer;
      }
      .note-toggle:hover {
        color: var(--vscode-foreground, #0f172a);
      }
      .note-input {
        width: 100%;
        min-height: 58px;
        box-sizing: border-box;
        font: inherit;
        font-size: 12px;
        padding: 6px 8px;
        border-radius: 6px;
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        background: var(--vscode-input-background, #ffffff);
        color: var(--vscode-input-foreground, #0f172a);
        resize: vertical;
      }
      .run-cta {
        width: 100%;
        height: 30px;
        border-radius: 7px;
        font-size: 12.5px;
        font-weight: 600;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        gap: 6px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-button-secondaryBackground, #f1f5f9);
        color: var(--vscode-button-secondaryForeground, #0f172a);
        cursor: pointer;
      }
      .run-cta.primary {
        background: var(--vscode-button-background, #0b4f4a);
        color: var(--vscode-button-foreground, #ffffff);
        border-color: transparent;
      }
      .run-cta.primary:hover:not(:disabled) {
        background: var(--vscode-button-hoverBackground, #093e3a);
      }
      .run-cta:disabled {
        opacity: 0.5;
        cursor: not-allowed;
      }
      .rail-banner {
        font-size: 11.5px;
        padding: 6px 8px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border);
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 6px;
      }
      .rail-banner.ok {
        color: var(--escurel-run, #047857);
        background: color-mix(in srgb, currentColor 8%, transparent);
        border-color: color-mix(in srgb, currentColor 28%, transparent);
      }
      .rail-banner.error {
        color: var(--escurel-run-failed, #b91c1c);
        background: color-mix(in srgb, currentColor 8%, transparent);
        border-color: color-mix(in srgb, currentColor 28%, transparent);
      }
      .link-btn {
        background: none;
        border: none;
        padding: 0;
        font-size: 11.5px;
        font-weight: 500;
        color: var(--vscode-textLink-foreground, #0b4f4a);
        cursor: pointer;
        text-decoration: underline;
      }
      .flat-list {
        list-style: none;
        margin: 0;
        padding: 0;
        display: flex;
        flex-direction: column;
        gap: 2px;
      }
      .run-row {
        width: 100%;
        display: flex;
        align-items: center;
        gap: 6px;
        padding: 4px 6px;
        margin: 0 -6px;
        width: calc(100% + 12px);
        border: none;
        border-radius: 6px;
        background: transparent;
        color: inherit;
        text-align: left;
        font-size: 12px;
        cursor: pointer;
        box-sizing: border-box;
      }
      .run-row:hover {
        background: var(--vscode-list-hoverBackground, #e2e8f0);
      }
      .run-dot {
        flex: none;
        font-size: 9px;
      }
      .run-dot.ok {
        color: var(--escurel-run, #047857);
      }
      .run-dot.accent {
        color: var(--vscode-textLink-foreground, #0b4f4a);
      }
      .run-dot.warn {
        color: var(--escurel-event, #b45309);
      }
      .run-dot.bad {
        color: var(--escurel-run-failed, #b91c1c);
      }
      .run-status {
        font-weight: 500;
        white-space: nowrap;
      }
      .run-harness {
        flex: 1 1 auto;
        min-width: 0;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        color: var(--escurel-muted);
      }
      .run-age {
        flex: none;
        color: var(--escurel-muted);
        font-variant-numeric: tabular-nums;
        font-size: 11.5px;
      }
      .run-arrow {
        flex: none;
        color: var(--escurel-muted);
      }
      .edge-link {
        width: calc(100% + 12px);
        margin: 0 -6px;
        padding: 4px 6px;
        border: none;
        border-radius: 6px;
        background: transparent;
        color: inherit;
        text-align: left;
        display: flex;
        align-items: center;
        gap: 6px;
        font-size: 12px;
        cursor: pointer;
        box-sizing: border-box;
      }
      .edge-link:hover {
        background: var(--vscode-list-hoverBackground, #e2e8f0);
      }
      .edge-dir {
        flex: none;
        color: var(--escurel-muted);
      }
      .edge-title {
        flex: 1 1 auto;
        min-width: 0;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }
      .about-dl {
        display: grid;
        grid-template-columns: max-content minmax(0, 1fr);
        gap: 4px 12px;
        margin: 0;
        font-size: 12px;
      }
      .about-dl dt {
        color: var(--escurel-muted);
      }
      .about-dl dd {
        margin: 0;
        min-width: 0;
        overflow-wrap: anywhere;
      }
      details.tech-meta {
        margin-top: 2px;
        font-size: 11.5px;
        color: var(--escurel-muted);
      }
      details.tech-meta > summary {
        cursor: pointer;
        user-select: none;
      }
      details.tech-meta .about-dl {
        margin-top: 6px;
        font-size: 11px;
        font-family: var(--vscode-editor-font-family, ui-monospace, monospace);
      }
    `,
  ];

  protected override willUpdate(changed: PropertyValues<this>): void {
    if (changed.has('pageId') || changed.has('skillId') || changed.has('viewKind')) {
      this.selectedSkill = this.skillId || this.userSkills[0]?.id || '';
      this.selectedMode = this.selectedSkill === 'evolve_run' ? 'plan' : 'run';
      this.errorMessage = '';
      this.confirmation = undefined;
      this.noteOpen = false;
      this.noteText = '';
    }
  }

  private get userSkills(): Skill[] {
    return this.skills.filter((s) => !isSystemSkillId(s.id));
  }

  private get activeSkillObj(): Skill | undefined {
    return this.skills.find((s) => s.id === this.selectedSkill);
  }

  /** Prefill skill & mode from an in-page trigger (e.g. `EscurelSkillPage` `start-skill`) and focus the rail. */
  prefillSkill(skillId: string, mode: 'run' | 'plan' = 'run'): void {
    this.selectedSkill = skillId.trim() || this.skillId;
    this.selectedMode = mode;
    this.errorMessage = '';
    this.confirmation = undefined;
    void this.updateComplete.then(() => {
      const btn = this.renderRoot.querySelector<HTMLElement>('button[data-action="rail-run"]');
      const sel = this.renderRoot.querySelector<HTMLElement>('select[data-field="skill"]');
      (sel ?? btn)?.focus();
    });
  }

  private async submit(): Promise<void> {
    if (!this.transport?.captureEvent) {
      this.errorMessage = 'This transport does not support triggering runs.';
      return;
    }
    const skill = this.selectedSkill.trim();
    if (!skill) {
      this.errorMessage = 'Choose a skill to run.';
      return;
    }
    const route = evaluateRunRoute(this.activeSkillObj, this.targetSelection, this.runtimes);
    if (route.ctaMode === 'disabled') {
      this.errorMessage = route.detail || route.summary;
      return;
    }
    this.submitting = true;
    this.errorMessage = '';
    this.confirmation = undefined;
    try {
      const payload = buildManualTriggerEvent({
        skill,
        ...(this.viewKind === 'page' && this.pageId ? { pageId: this.pageId } : {}),
        mode: this.selectedMode,
        ...(this.targetSelection.harness ? { harness: this.targetSelection.harness } : {}),
        ...(this.targetSelection.model ? { model: this.targetSelection.model } : {}),
        ...(this.targetSelection.thinking ? { thinking: this.targetSelection.thinking } : {}),
        ...(this.targetSelection.runnerId ? { runnerId: this.targetSelection.runnerId } : {}),
        ...(route.pinnedRunnerLabel ? { runnerLabel: route.pinnedRunnerLabel } : {}),
        ...(this.noteText.trim() ? { body: this.noteText.trim() } : {}),
      });
      const res = await this.transport.captureEvent(payload);
      this.confirmation = {
        eventId: res.event_id,
        ...(res.run_id ? { runId: res.run_id } : {}),
      };
      this.noteText = '';
      this.noteOpen = false;
      this.dispatchEvent(
        new CustomEvent('escurel-rail-triggered', {
          detail: {
            eventId: res.event_id,
            ...(res.run_id ? { runId: res.run_id } : {}),
            skill,
            mode: this.selectedMode,
          },
          bubbles: true,
          composed: true,
        }),
      );
    } catch (err) {
      this.errorMessage = err instanceof Error ? err.message : String(err);
    } finally {
      this.submitting = false;
    }
  }

  private renderRunSection() {
    if (this.viewKind !== 'page' && this.viewKind !== 'skill') return nothing;
    const route = evaluateRunRoute(this.activeSkillObj, this.targetSelection, this.runtimes);
    const followUps = this.followUpActions;
    const skillList = this.userSkills;
    const hasSelectedInList =
      followUps.some((a) => a.skill === this.selectedSkill) ||
      skillList.some((s) => s.id === this.selectedSkill);
    const ctaLabel = this.submitting
      ? html`<span class="escurel-spinner" aria-hidden="true"></span>Queuing…`
      : route.ctaMode === 'queue'
        ? this.selectedMode === 'plan'
          ? 'Queue Plan'
          : 'Queue'
        : this.selectedMode === 'plan'
          ? 'Make Plan'
          : 'Run';

    return html`
      <section class="rail-section" aria-label="Run skill">
        <div class="run-grid">
          <label for="rail-skill">Skill</label>
          <select
            id="rail-skill"
            data-field="skill"
            aria-label="Skill"
            .value=${this.selectedSkill}
            @change=${(e: Event) => {
              const val = (e.target as HTMLSelectElement).value;
              this.selectedSkill = val;
              if (val === 'evolve_run') this.selectedMode = 'plan';
            }}
          >
            ${!hasSelectedInList && this.selectedSkill
              ? html`<option value=${this.selectedSkill} ?selected=${true}>
                  ${this.selectedSkill}
                </option>`
              : nothing}
            ${followUps.length
              ? html`<optgroup label="Follow-ups">
                  ${followUps.map(
                    (a) => html`<option
                      value=${a.skill}
                      ?selected=${a.skill === this.selectedSkill}
                    >
                      ${a.label}
                    </option>`,
                  )}
                </optgroup>`
              : nothing}
            ${followUps.length
              ? html`<optgroup label="Skills">
                  ${skillList.map(
                    (s) => html`<option value=${s.id} ?selected=${s.id === this.selectedSkill}>
                      ${s.title ?? s.id}
                    </option>`,
                  )}
                </optgroup>`
              : skillList.map(
                  (s) => html`<option value=${s.id} ?selected=${s.id === this.selectedSkill}>
                    ${s.title ?? s.id}
                  </option>`,
                )}
          </select>

          <label>Mode</label>
          <div class="segmented" role="group" aria-label="Run mode">
            <button
              type="button"
              data-mode="run"
              aria-pressed=${this.selectedMode === 'run' ? 'true' : 'false'}
              @click=${() => {
                this.selectedMode = 'run';
              }}
            >
              Run
            </button>
            <button
              type="button"
              data-mode="plan"
              aria-pressed=${this.selectedMode === 'plan' ? 'true' : 'false'}
              @click=${() => {
                this.selectedMode = 'plan';
              }}
            >
              Plan
            </button>
          </div>
        </div>

        <escurel-run-target
          .skill=${this.activeSkillObj}
          .runtimes=${this.runtimes}
          .selection=${this.targetSelection}
          .hideStartRunner=${this.compactMobile}
          @escurel-target-change=${(e: CustomEvent<RunTargetChangeDetail>) => {
            this.targetSelection = e.detail.selection;
          }}
        ></escurel-run-target>

        ${this.noteOpen
          ? html`<textarea
              class="note-input"
              data-field="note"
              aria-label="Run instructions or note"
              placeholder="Add instructions or context…"
              .value=${this.noteText}
              @input=${(e: Event) => {
                this.noteText = (e.target as HTMLTextAreaElement).value;
              }}
            ></textarea>`
          : html`<button
              type="button"
              class="note-toggle"
              data-action="toggle-note"
              @click=${() => {
                this.noteOpen = true;
              }}
            >
              + Add note…
            </button>`}

        <button
          type="button"
          class=${`run-cta${route.ctaMode === 'queue' ? '' : ' primary'}`}
          data-action="rail-run"
          ?disabled=${this.submitting || !this.selectedSkill || route.ctaMode === 'disabled'}
          @click=${() => void this.submit()}
        >
          ${ctaLabel}
        </button>

        ${this.errorMessage
          ? html`<div class="rail-banner error" role="alert">${this.errorMessage}</div>`
          : nothing}

        ${this.confirmation
          ? html`<div class="rail-banner ok" role="status">
              <span>Queued</span>
              <button
                type="button"
                class="link-btn"
                data-action="open-queued-run"
                @click=${() =>
                  this.dispatchEvent(
                    new CustomEvent('escurel-open-run', {
                      detail: {
                        eventId: this.confirmation!.eventId,
                        ...(this.confirmation!.runId ? { runId: this.confirmation!.runId } : {}),
                        skill: this.selectedSkill,
                        ...(this.pageId ? { pageId: this.pageId } : {}),
                      },
                      bubbles: true,
                      composed: true,
                    }),
                  )}
              >
                Open run →
              </button>
            </div>`
          : nothing}
      </section>
    `;
  }

  private renderRecentRunsSection() {
    if (!this.recentRuns.length) return nothing;
    const shown = this.recentRuns.slice(0, 5);
    return html`
      <section class="rail-section" aria-label="Recent runs">
        <div class="section-head">
          <h3 class="section-title">RECENT RUNS</h3>
          ${this.canShowRuns && this.pageId
            ? html`<button
                type="button"
                class="link-btn"
                data-action="show-all-runs"
                @click=${() =>
                  this.dispatchEvent(
                    new CustomEvent('escurel-rail-show-runs', {
                      detail: { pageId: this.pageId },
                      bubbles: true,
                      composed: true,
                    }),
                  )}
              >
                All →
              </button>`
            : nothing}
        </div>
        <ul class="flat-list">
          ${shown.map((entry) => {
            const st = compactRunStatus(entry);
            const age = compactAge(entry.at);
            return html`<li>
              <button
                type="button"
                class="run-row"
                data-run-id=${entry.runId}
                title=${`${entry.title} (${entry.runId})`}
                @click=${() =>
                  this.dispatchEvent(
                    new CustomEvent('escurel-rail-open-run', {
                      detail: { runId: entry.runId },
                      bubbles: true,
                      composed: true,
                    }),
                  )}
              >
                <span class=${`run-dot ${st.tone}`} aria-hidden="true">●</span>
                <span class="run-status">${st.label}</span>
                <span class="run-harness">${entry.harness ?? entry.shortId}</span>
                ${age ? html`<span class="run-age">${age}</span>` : nothing}
                <span class="run-arrow" aria-hidden="true">→</span>
              </button>
            </li>`;
          })}
        </ul>
      </section>
    `;
  }

  private renderLinksSection() {
    if (!this.links.length) return nothing;
    return html`
      <section class="rail-section" aria-label="Links">
        <h3 class="section-title">LINKS</h3>
        <ul class="flat-list">
          ${this.links.map(
            (item) => html`<li>
              <button
                type="button"
                class="edge-link"
                title=${item.edge.page_id}
                @click=${() =>
                  this.dispatchEvent(
                    new CustomEvent('escurel-rail-open-edge', {
                      detail: { edge: item.edge },
                      bubbles: true,
                      composed: true,
                    }),
                  )}
              >
                <span class="edge-dir" aria-hidden="true"
                  >${item.direction === 'inbound' ? '←' : '→'}</span
                >
                <span class="edge-title">${item.title}</span>
              </button>
            </li>`,
          )}
        </ul>
      </section>
    `;
  }

  private renderAboutSection() {
    if (!this.aboutRows.length && !this.technicalRows.length) return nothing;
    return html`
      <section class="rail-section" aria-label="About">
        <div class="section-head">
          <h3 class="section-title">ABOUT</h3>
          ${!this.recentRuns.length && this.canShowRuns && this.pageId
            ? html`<button
                type="button"
                class="link-btn"
                data-action="show-all-runs"
                @click=${() =>
                  this.dispatchEvent(
                    new CustomEvent('escurel-rail-show-runs', {
                      detail: { pageId: this.pageId },
                      bubbles: true,
                      composed: true,
                    }),
                  )}
              >
                Runs →
              </button>`
            : nothing}
        </div>
        ${this.aboutRows.length
          ? html`<dl class="about-dl">
              ${this.aboutRows.map(
                (r) => html`<dt>${r.label}</dt><dd>${r.value}</dd>`,
              )}
            </dl>`
          : nothing}
        ${this.technicalRows.length
          ? html`<details class="tech-meta">
              <summary>Technical</summary>
              <dl class="about-dl">
                ${this.technicalRows.map(
                  (r) => html`<dt>${r.label}</dt><dd>${r.value}</dd>`,
                )}
              </dl>
            </details>`
          : nothing}
      </section>
    `;
  }

  override render() {
    const isRunnable = this.viewKind === 'page' || this.viewKind === 'skill';
    return html`
      <div class="rail-header">
        <span class="section-title">${isRunnable ? 'RUN' : 'INFO'}</span>
        <button
          type="button"
          class="close-btn"
          data-action="close-context"
          aria-label="Close rail"
          title="Close rail"
          @click=${() =>
            this.dispatchEvent(new CustomEvent('escurel-rail-close', { bubbles: true, composed: true }))}
        >
          ×
        </button>
      </div>
      ${this.renderRunSection()}
      ${this.renderRecentRunsSection()}
      ${this.renderLinksSection()}
      ${this.renderAboutSection()}
    `;
  }
}

if (!customElements.get('escurel-run-rail')) {
  customElements.define('escurel-run-rail', EscurelRunRail);
}
