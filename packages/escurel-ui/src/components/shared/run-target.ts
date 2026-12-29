import { LitElement, css, html, nothing } from 'lit';
import { property } from 'lit/decorators.js';
import { theme } from '../../theme/theme.css';
import type { Runtime, Skill, ThinkingLevel } from '../../shared/types';
import {
  evaluateRunRoute,
  thinkingLabel,
  type RunRouteEvaluation,
  type RunTargetSelection,
} from '../../shared/routing';

let nextDatalistId = 1;

export interface RunTargetChangeDetail {
  selection: RunTargetSelection;
  evaluation: RunRouteEvaluation;
}

/**
 * Shared calm execution target selector (`<escurel-run-target>`).
 * 1-click default: 28px single-line summary row (`Auto → MacBook Air · claude · opus · high ▸`).
 * Clicking expands an inline 2-column inspector tray (never a modal) for Runner, Harness,
 * adaptive Model, and Thinking `<select>`.
 */
export class EscurelRunTarget extends LitElement {
  @property({ attribute: false })
  skill?: Pick<Skill, 'id' | 'harness' | 'model' | 'thinking' | 'requires'>;

  @property({ attribute: false })
  runtimes: Runtime[] = [];

  @property({ attribute: false })
  selection: RunTargetSelection = {};

  @property({ type: Boolean, reflect: true })
  compact = false;

  @property({ type: Boolean, reflect: true })
  expanded = false;

  @property({ type: Boolean, attribute: 'hide-start-runner', reflect: true })
  hideStartRunner = false;

  private readonly datalistId = `escurel-model-presets-${nextDatalistId++}`;

  static override styles = [
    theme,
    css`
      :host {
        display: block;
        min-width: 0;
        width: 100%;
        box-sizing: border-box;
      }
      :host([compact]:not([expanded])) {
        display: inline-block;
        width: auto;
        max-width: 100%;
      }
      .shell {
        border: 1px solid var(--escurel-border);
        border-radius: 7px;
        background: var(--vscode-editor-background, #ffffff);
        color: var(--vscode-foreground, #0f172a);
        transition: border-color 120ms ease;
        min-width: 0;
        box-sizing: border-box;
      }
      .shell.tone-warn {
        border-color: color-mix(in srgb, var(--escurel-event, #b45309) 42%, var(--escurel-border));
        background: color-mix(in srgb, var(--escurel-event, #b45309) 4%, var(--vscode-editor-background, #ffffff));
      }
      .shell.tone-error {
        border-color: color-mix(in srgb, var(--escurel-run-failed, #b91c1c) 45%, var(--escurel-border));
        background: color-mix(in srgb, var(--escurel-run-failed, #b91c1c) 4%, var(--vscode-editor-background, #ffffff));
      }
      .summary-row {
        display: flex;
        align-items: center;
        min-height: 28px;
        gap: 4px;
        padding: 0 4px 0 0;
        min-width: 0;
      }
      .summary-btn {
        flex: 1 1 auto;
        min-width: 0;
        min-height: 28px;
        display: flex;
        align-items: center;
        gap: 6px;
        padding: 4px 6px 4px 9px;
        border: none;
        border-radius: 6px;
        background: transparent;
        color: inherit;
        text-align: left;
        font-size: 12px;
        line-height: 1.3;
        cursor: pointer;
      }
      .summary-btn:hover {
        background: color-mix(in srgb, var(--vscode-foreground, #0f172a) 4%, transparent);
      }
      .summary-text {
        flex: 1 1 auto;
        min-width: 0;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        font-weight: 500;
      }
      .chevron {
        flex: none;
        font-size: 11px;
        color: var(--escurel-muted);
        margin-left: 2px;
      }
      .status-mark {
        flex: none;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        width: 10px;
        font-size: 10px;
        line-height: 1;
      }
      .status-mark.ok {
        color: var(--escurel-run, #047857);
      }
      .status-mark.warn {
        color: var(--escurel-event, #b45309);
      }
      .status-mark.error {
        color: var(--escurel-run-failed, #b91c1c);
      }
      .status-mark.offline {
        color: var(--escurel-muted);
      }
      .inline-start-btn {
        flex: none;
        font-size: 11.5px;
        font-weight: 600;
        padding: 2px 8px;
        border-radius: 5px;
        border: 1px solid color-mix(in srgb, var(--escurel-event, #b45309) 38%, var(--escurel-border));
        background: color-mix(in srgb, var(--escurel-event, #b45309) 10%, var(--vscode-editor-background, #ffffff));
        color: var(--escurel-event, #b45309);
        white-space: nowrap;
        cursor: pointer;
      }
      .inline-start-btn:hover {
        background: color-mix(in srgb, var(--escurel-event, #b45309) 16%, var(--vscode-editor-background, #ffffff));
      }
      .tray {
        border-top: 1px solid var(--escurel-border);
        padding: 9px 10px 8px;
        display: flex;
        flex-direction: column;
        gap: 8px;
      }
      .grid {
        display: grid;
        grid-template-columns: 60px minmax(0, 1fr);
        gap: 6px 8px;
        align-items: center;
      }
      .grid label {
        font-size: 11.5px;
        font-weight: 500;
        color: var(--escurel-muted);
        white-space: nowrap;
      }
      .grid select,
      .grid input[type='text'] {
        width: 100%;
        min-width: 0;
        box-sizing: border-box;
        font: inherit;
        font-size: 12px;
        height: 26px;
        padding: 2px 7px;
        border-radius: 5px;
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        background: var(--vscode-input-background, #ffffff);
        color: var(--vscode-input-foreground, #0f172a);
      }
      .grid select:focus-visible,
      .grid input[type='text']:focus-visible {
        outline: 1.5px solid var(--vscode-focusBorder, #0b4f4a);
        outline-offset: 0;
        border-color: var(--vscode-focusBorder, #0b4f4a);
      }
      .grid select:disabled,
      .grid input[type='text']:disabled {
        opacity: 0.65;
        background: var(--vscode-sideBar-background, #f8fafc);
        color: var(--escurel-muted);
        cursor: not-allowed;
      }
      .route-note {
        font-size: 11.5px;
        line-height: 1.35;
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
      }
      .route-note.warn {
        color: var(--escurel-event, #b45309);
      }
      .route-note.error {
        color: var(--escurel-run-failed, #b91c1c);
      }
      .route-note.offline {
        color: var(--escurel-muted);
      }
      .tray-footer {
        display: flex;
        justify-content: flex-end;
        align-items: center;
        gap: 8px;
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
      .link-btn:hover {
        color: var(--vscode-textLink-activeForeground, #093e3a);
      }
    `,
  ];

  get evaluation(): RunRouteEvaluation {
    return evaluateRunRoute(this.skill, this.selection, this.runtimes);
  }

  private emitChange(nextSelection: RunTargetSelection): void {
    this.selection = nextSelection;
    const evaluation = evaluateRunRoute(this.skill, nextSelection, this.runtimes);
    this.dispatchEvent(
      new CustomEvent<RunTargetChangeDetail>('escurel-target-change', {
        detail: { selection: nextSelection, evaluation },
        bubbles: true,
        composed: true,
      }),
    );
  }

  private emitStartRunner(e: Event): void {
    e.stopPropagation();
    this.dispatchEvent(new CustomEvent('escurel-start-runner', { bubbles: true, composed: true }));
  }

  private onRunnerChange(runnerId: string): void {
    const clean = runnerId.trim() || undefined;
    const next: RunTargetSelection = { ...this.selection };
    if (clean) next.runnerId = clean;
    else delete next.runnerId;

    // When switching to a specific runner, drop overrides that would be invalid on it unless kept explicitly.
    const nextEval = evaluateRunRoute(this.skill, next, this.runtimes);
    if (clean && next.harness && !nextEval.harnessChoices.some((h) => h.name === next.harness)) {
      delete next.harness;
    }
    const postHarnessEval = evaluateRunRoute(this.skill, next, this.runtimes);
    if (postHarnessEval.modelPolicy.mode === 'locked' && next.model) {
      delete next.model;
    }
    if (
      postHarnessEval.modelPolicy.mode === 'select' &&
      next.model &&
      !postHarnessEval.modelPolicy.options.includes(next.model)
    ) {
      delete next.model;
    }
    if (
      next.thinking &&
      (!postHarnessEval.thinkingPolicy.supported ||
        !postHarnessEval.thinkingPolicy.levels.includes(next.thinking))
    ) {
      delete next.thinking;
    }
    this.emitChange(next);
  }

  private onHarnessChange(harness: string): void {
    const clean = harness.trim() || undefined;
    const next: RunTargetSelection = { ...this.selection };
    if (clean) next.harness = clean;
    else delete next.harness;
    const nextEval = evaluateRunRoute(this.skill, next, this.runtimes);
    if (
      next.thinking &&
      (!nextEval.thinkingPolicy.supported ||
        !nextEval.thinkingPolicy.levels.includes(next.thinking))
    ) {
      delete next.thinking;
    }
    this.emitChange(next);
  }

  private onModelChange(model: string): void {
    const clean = model.trim() || undefined;
    const next: RunTargetSelection = { ...this.selection };
    if (clean) next.model = clean;
    else delete next.model;
    this.emitChange(next);
  }

  private onThinkingChange(thinking: string): void {
    const clean = (thinking.trim() || undefined) as ThinkingLevel | undefined;
    const next: RunTargetSelection = { ...this.selection };
    if (clean) next.thinking = clean;
    else delete next.thinking;
    this.emitChange(next);
  }

  private onReset(): void {
    this.emitChange({});
  }

  private statusGlyph(tone: RunRouteEvaluation['tone']): string {
    switch (tone) {
      case 'ok':
        return '●';
      case 'warn':
        return '▲';
      case 'error':
        return '!';
      case 'offline':
        return '○';
    }
  }

  override render() {
    const ev = this.evaluation;
    const onlineCompatible = ev.runners.filter((r) => r.online && r.compatible);
    const offlineCompatible = ev.runners.filter((r) => !r.online && r.compatible);
    const incompatible = ev.runners.filter((r) => !r.compatible);
    const pinnedId = this.selection.runnerId?.trim() || '';
    const pinnedIsOfflineInList = Boolean(
      pinnedId && offlineCompatible.some((r) => r.runnerId === pinnedId),
    );
    const pinnedMissing = Boolean(
      pinnedId && !ev.runners.some((r) => r.runnerId === pinnedId),
    );
    const otherOffline = offlineCompatible.filter((r) => r.runnerId !== pinnedId);
    const showHarnessRow =
      ev.harnessChoices.length > 1 || Boolean(this.selection.harness) || ev.status === 'invalid';
    const currentHarness = this.selection.harness?.trim() || '';
    const currentModel = this.selection.model?.trim() || '';
    const currentThinking = this.selection.thinking ?? '';
    const defaultHarnessHint =
      ev.resolvedRunner?.default_harness ?? ev.harnessChoices[0]?.name;
    const defaultModelHint = ev.resolvedRunner
      ? (ev.resolvedRunner.harnesses ?? []).find(
          (h) => h.name === (currentHarness || ev.effectiveHarness),
        )?.default_model ?? undefined
      : undefined;
    const defaultThinkingHint = ev.resolvedRunner?.default_thinking ?? undefined;

    return html`
      <div class=${`shell tone-${ev.tone}`} data-route-status=${ev.status}>
        <div class="summary-row">
          <button
            type="button"
            class="summary-btn"
            aria-expanded=${this.expanded ? 'true' : 'false'}
            title=${ev.detail ? `${ev.summary} — ${ev.detail}` : ev.summary}
            @click=${() => {
              this.expanded = !this.expanded;
            }}
          >
            <span class=${`status-mark ${ev.tone}`} aria-hidden="true"
              >${this.statusGlyph(ev.tone)}</span
            >
            <span class="summary-text">${ev.summary}</span>
            <span class="chevron" aria-hidden="true">${this.expanded ? '▾' : '▸'}</span>
          </button>
          ${ev.canStartRunner && !this.hideStartRunner
            ? html`<button
                type="button"
                class="inline-start-btn"
                data-action="start-runner"
                @click=${(e: Event) => this.emitStartRunner(e)}
              >
                Start Runner
              </button>`
            : nothing}
        </div>

        ${this.expanded
          ? html`
              <div class="tray">
                <div class="grid">
                  <label for="rt-runner">Runner</label>
                  <select
                    id="rt-runner"
                    data-field="runner"
                    aria-label="Runner"
                    .value=${pinnedId}
                    @change=${(e: Event) =>
                      this.onRunnerChange((e.target as HTMLSelectElement).value)}
                  >
                    <option value="" ?selected=${pinnedId === ''}>
                      ${ev.eligibleRunners.length > 1 && !pinnedId
                        ? `Auto (${ev.eligibleRunners.length} eligible)`
                        : 'Auto'}
                    </option>
                    ${onlineCompatible.map((r) => {
                      const bits = [r.defaultHarness, r.defaultModel].filter(Boolean).join(' · ');
                      const suffix = [
                        r.runtime.exclusive ? 'exclusive' : '',
                        bits,
                      ]
                        .filter(Boolean)
                        .join(' · ');
                      return html`<option
                        value=${r.runnerId}
                        ?selected=${pinnedId === r.runnerId}
                      >
                        ${r.displayName}${suffix ? ` (${suffix})` : ''}
                      </option>`;
                    })}
                    ${pinnedIsOfflineInList
                      ? (() => {
                          const p = offlineCompatible.find((r) => r.runnerId === pinnedId)!;
                          return html`<option value=${p.runnerId} ?selected=${true}>
                            ${p.displayName} (offline${p.offlineAge ? `, ${p.offlineAge}` : ''})
                          </option>`;
                        })()
                      : nothing}
                    ${pinnedMissing
                      ? html`<option value=${pinnedId} ?selected=${true}>
                          ${pinnedId} (offline)
                        </option>`
                      : nothing}
                    ${otherOffline.length
                      ? html`<optgroup label="Offline">
                          ${otherOffline.map(
                            (r) => html`<option value=${r.runnerId} disabled>
                              ${r.displayName} (offline${r.offlineAge ? `, ${r.offlineAge}` : ''})
                            </option>`,
                          )}
                        </optgroup>`
                      : nothing}
                    ${incompatible.length
                      ? html`<optgroup label="Incompatible">
                          ${incompatible.map(
                            (r) => html`<option
                              value=${r.runnerId}
                              ?disabled=${pinnedId !== r.runnerId}
                              ?selected=${pinnedId === r.runnerId}
                            >
                              ${r.displayName}${r.incompatibleReason ? ` — ${r.incompatibleReason}` : ''}
                            </option>`,
                          )}
                        </optgroup>`
                      : nothing}
                  </select>

                  ${showHarnessRow
                    ? html`
                        <label for="rt-harness">Harness</label>
                        <select
                          id="rt-harness"
                          data-field="harness"
                          aria-label="Harness"
                          .value=${currentHarness}
                          @change=${(e: Event) =>
                            this.onHarnessChange((e.target as HTMLSelectElement).value)}
                        >
                          <option value="" ?selected=${currentHarness === ''}>
                            ${defaultHarnessHint ? `${defaultHarnessHint} (default)` : 'Default'}
                          </option>
                          ${currentHarness &&
                          !ev.harnessChoices.some((h) => h.name === currentHarness)
                            ? html`<option value=${currentHarness} ?selected=${true}>
                                ${currentHarness}
                              </option>`
                            : nothing}
                          ${ev.harnessChoices.map(
                            (h) => html`<option
                              value=${h.name}
                              ?selected=${currentHarness === h.name}
                            >
                              ${h.name}
                            </option>`,
                          )}
                        </select>
                      `
                    : nothing}

                  <label for="rt-model">Model</label>
                  ${ev.modelPolicy.mode === 'locked'
                    ? html`<input
                        id="rt-model"
                        type="text"
                        data-field="model"
                        aria-label="Model"
                        disabled
                        value=""
                        placeholder="Locked by runner"
                      />`
                    : ev.modelPolicy.mode === 'select'
                      ? html`<select
                          id="rt-model"
                          data-field="model"
                          aria-label="Model"
                          .value=${currentModel}
                          @change=${(e: Event) =>
                            this.onModelChange((e.target as HTMLSelectElement).value)}
                        >
                          <option value="" ?selected=${currentModel === ''}>
                            ${defaultModelHint ? `${defaultModelHint} (default)` : 'Default'}
                          </option>
                          ${currentModel && !ev.modelPolicy.options.includes(currentModel)
                            ? html`<option value=${currentModel} ?selected=${true}>
                                ${currentModel}
                              </option>`
                            : nothing}
                          ${ev.modelPolicy.options.map(
                            (m) => html`<option value=${m} ?selected=${currentModel === m}>
                              ${m}
                            </option>`,
                          )}
                        </select>`
                      : html`
                          <input
                            id="rt-model"
                            type="text"
                            data-field="model"
                            aria-label="Model"
                            list=${this.datalistId}
                            placeholder=${defaultModelHint || 'Harness default'}
                            .value=${currentModel}
                            @input=${(e: Event) =>
                              this.onModelChange((e.target as HTMLInputElement).value)}
                          />
                          ${ev.modelPolicy.options.length
                            ? html`<datalist id=${this.datalistId}>
                                ${ev.modelPolicy.options.map(
                                  (m) => html`<option value=${m}></option>`,
                                )}
                              </datalist>`
                            : nothing}
                        `}

                  <label for="rt-thinking">Thinking</label>
                  <select
                    id="rt-thinking"
                    data-field="thinking"
                    aria-label="Thinking"
                    ?disabled=${!ev.thinkingPolicy.supported}
                    .value=${ev.thinkingPolicy.supported ? currentThinking : ''}
                    @change=${(e: Event) =>
                      this.onThinkingChange((e.target as HTMLSelectElement).value)}
                  >
                    ${!ev.thinkingPolicy.supported
                      ? html`<option value="">Not supported</option>`
                      : html`
                          <option value="" ?selected=${currentThinking === ''}>
                            ${defaultThinkingHint
                              ? `${thinkingLabel(defaultThinkingHint)} (default)`
                              : 'Default'}
                          </option>
                          ${ev.thinkingPolicy.levels.map(
                            (lvl) => html`<option
                              value=${lvl}
                              ?selected=${currentThinking === lvl}
                            >
                              ${thinkingLabel(lvl)}
                            </option>`,
                          )}
                        `}
                  </select>
                </div>

                ${ev.detail && ev.tone !== 'ok'
                  ? html`<div class=${`route-note ${ev.tone}`} role="status">
                      <span>${ev.detail}</span>
                      ${ev.status === 'pinned_offline'
                        ? html`<button
                            type="button"
                            class="link-btn"
                            data-action="use-auto"
                            @click=${() => this.onRunnerChange('')}
                          >
                            Use Auto
                          </button>`
                        : nothing}
                    </div>`
                  : nothing}

                ${ev.hasOverrides
                  ? html`<div class="tray-footer">
                      <button
                        type="button"
                        class="link-btn"
                        data-action="reset-target"
                        @click=${() => this.onReset()}
                      >
                        Reset
                      </button>
                    </div>`
                  : nothing}
              </div>
            `
          : nothing}
      </div>
    `;
  }
}

if (!customElements.get('escurel-run-target')) {
  customElements.define('escurel-run-target', EscurelRunTarget);
}
