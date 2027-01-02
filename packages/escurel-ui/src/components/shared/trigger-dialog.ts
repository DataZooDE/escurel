import { LitElement, css, html, nothing, type PropertyValues } from 'lit';
import { property, state } from 'lit/decorators.js';
import { theme } from '../../theme/theme.css';
import type { Runtime, Skill } from '../../shared/types';
import {
  evaluateRunRoute,
  type RunTargetSelection,
} from '../../shared/routing';
import {
  buildManualTriggerEvent,
  type EscurelTransport,
} from '../../transport/types';
import { pageSlug } from '../../shared/pageId';
import './run-target';
import type { RunTargetChangeDetail } from './run-target';

export interface OpenRunEventDetail {
  eventId?: string;
  runId?: string;
  skill?: string;
  pageId?: string;
}

/**
 * Streamlined Run Skill modal dialog (Inbox & Runs `+ Run Skill` ONLY — never used in Explore).
 * Embeds `<escurel-run-target>` for calm 1-click Auto routing with inline override tray,
 * uses a crisp `[ Run | Plan ]` segmented toggle, and collapses note/custom title by default.
 */
export class EscurelTriggerDialog extends LitElement {
  @property({ type: Boolean, reflect: true }) open = false;
  @property({ attribute: false }) transport?: EscurelTransport;
  @property({ type: String }) skill = '';
  @property({ type: String }) pageId = '';
  @property({ type: String }) mode: 'run' | 'plan' = 'run';
  @property({ attribute: false }) skills: Skill[] = [];
  @property({ attribute: false }) runtimes?: Runtime[];
  @property({ type: Boolean, attribute: 'compact-mobile', reflect: true }) compactMobile = false;

  @state() private loadedRuntimes?: Runtime[];
  @state() private selectedSkill = '';
  @state() private selectedPageId = '';
  @state() private selectedMode: 'run' | 'plan' = 'run';
  @state() private targetSelection: RunTargetSelection = {};
  @state() private titleInput = '';
  @state() private bodyInput = '';
  @state() private pageSuggestions: Array<{ pageId: string; label: string }> = [];
  private loadedSuggestionsSkill = '';
  @state() private submitting = false;
  @state() private errorMessage = '';
  @state() private confirmation?: {
    eventId: string;
    runId?: string;
    skill: string;
    pageId: string;
    label: string;
  };

  static override styles = [
    theme,
    css`
      :host {
        display: none;
      }
      :host([open]) {
        display: contents;
      }
      dialog::backdrop {
        background: rgba(15, 23, 42, 0.48);
        backdrop-filter: blur(2px);
      }
      :host([compact-mobile]) .close-btn {
        width: 48px;
        height: 48px;
        font-size: 22px;
        border-radius: 999px;
        border: 1px solid var(--escurel-border);
      }
      :host([compact-mobile]) button,
      :host([compact-mobile]) input,
      :host([compact-mobile]) select {
        min-height: 48px;
      }
      .dialog {
        width: min(460px, calc(100vw - 32px));
        max-height: calc(100vh - 32px);
        overflow: auto;
        background: var(--vscode-editor-background, #ffffff);
        color: var(--vscode-foreground, #0f172a);
        border: 1px solid var(--escurel-border);
        border-radius: 11px;
        box-shadow: 0 18px 48px color-mix(in srgb, var(--vscode-foreground, #0f172a) 18%, transparent);
        padding: 16px 18px;
        box-sizing: border-box;
        display: flex;
        flex-direction: column;
        gap: 12px;
      }
      .header {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
      }
      .header h2 {
        margin: 0;
        font-size: 1.05em;
        font-weight: 600;
      }
      .close-btn {
        width: 26px;
        height: 26px;
        padding: 0;
        border: none;
        border-radius: 6px;
        background: transparent;
        color: var(--escurel-muted);
        font-size: 16px;
        line-height: 1;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        cursor: pointer;
      }
      .close-btn:hover {
        background: var(--vscode-list-hoverBackground, #f1f5f9);
        color: var(--vscode-foreground, #0f172a);
      }
      .form-grid {
        display: grid;
        grid-template-columns: 64px minmax(0, 1fr);
        gap: 10px 10px;
        align-items: center;
      }
      .form-grid > label {
        font-size: 0.86em;
        font-weight: 500;
        color: var(--escurel-muted);
        white-space: nowrap;
      }
      .form-grid .target-label {
        align-self: start;
        padding-top: 6px;
      }
      input[type='text'],
      select,
      textarea {
        font: inherit;
        padding: 6px 8px;
        border-radius: 6px;
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        background: var(--vscode-input-background, #ffffff);
        color: var(--vscode-input-foreground, #0f172a);
        box-sizing: border-box;
        width: 100%;
      }
      input[type='text']:focus-visible,
      select:focus-visible,
      textarea:focus-visible {
        outline: 2px solid color-mix(in srgb, var(--vscode-focusBorder, #0b4f4a) 35%, transparent);
        outline-offset: 0;
        border-color: var(--vscode-focusBorder, #0b4f4a);
      }
      textarea {
        min-height: 64px;
        resize: vertical;
      }
      .segmented {
        display: inline-grid;
        grid-template-columns: 1fr 1fr;
        padding: 2px;
        border-radius: 7px;
        background: var(--vscode-sideBar-background, #f8fafc);
        border: 1px solid var(--escurel-border);
        width: 100%;
        box-sizing: border-box;
      }
      .segmented button {
        border: 1px solid transparent;
        background: transparent;
        color: var(--escurel-muted);
        font-size: 0.9em;
        font-weight: 500;
        padding: 4px 10px;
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
      details.note-disclosure {
        border-top: 1px solid var(--escurel-border);
        padding-top: 8px;
      }
      details.note-disclosure > summary {
        cursor: pointer;
        font-size: 0.86em;
        color: var(--escurel-muted);
        user-select: none;
      }
      .note-fields {
        margin-top: 8px;
        display: flex;
        flex-direction: column;
        gap: 8px;
      }
      .note-field {
        display: flex;
        flex-direction: column;
        gap: 4px;
      }
      .note-field label {
        font-size: 0.8em;
        font-weight: 500;
        color: var(--escurel-muted);
      }
      .banner {
        padding: 8px 10px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border);
        font-size: 0.88em;
      }
      .banner.error {
        color: var(--vscode-errorForeground);
        background: color-mix(in srgb, currentColor 10%, transparent);
        border-color: color-mix(in srgb, currentColor 32%, transparent);
      }
      .banner.ok {
        color: var(--vscode-charts-green);
        background: color-mix(in srgb, currentColor 10%, transparent);
        border-color: color-mix(in srgb, currentColor 32%, transparent);
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
      }
      .footer {
        display: flex;
        justify-content: flex-end;
        gap: 8px;
        border-top: 1px solid var(--escurel-border);
        padding-top: 10px;
      }
      button {
        font: inherit;
        padding: 5px 12px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-button-secondaryBackground);
        color: var(--vscode-button-secondaryForeground);
        cursor: pointer;
      }
      button.primary {
        background: var(--vscode-button-background);
        color: var(--vscode-button-foreground);
        border-color: transparent;
        font-weight: 500;
      }
      button.link {
        background: none;
        border: none;
        padding: 0;
        color: var(--vscode-textLink-foreground);
        text-decoration: underline;
      }
      button:disabled {
        opacity: 0.55;
        cursor: not-allowed;
      }
    `,
  ];

  private get effectiveRuntimes(): Runtime[] {
    return this.loadedRuntimes ?? this.runtimes ?? [];
  }

  private get activeSkillObj(): Skill | undefined {
    return this.skills.find((s) => s.id === this.selectedSkill);
  }

  protected override willUpdate(changed: PropertyValues<this>): void {
    if (changed.has('open') && this.open) {
      this.pendingEventId = undefined;
      this.selectedSkill = this.skill;
      this.selectedPageId = this.pageId;
      this.selectedMode = this.mode;
      this.targetSelection = {};
      this.errorMessage = '';
      this.confirmation = undefined;
      this.titleInput = '';
      this.bodyInput = '';
      this.loadedRuntimes = undefined;
      if (this.transport?.listRuntimes) {
        void this.refreshRuntimes();
      }
    }
    if (changed.has('open') && !this.open) {
      this.pendingEventId = undefined;
    }
    if (changed.has('skill') && this.open) {
      this.selectedSkill = this.skill;
      this.pendingEventId = undefined;
    }
    if (changed.has('pageId') && this.open) {
      this.selectedPageId = this.pageId;
      this.pendingEventId = undefined;
    }
    if (changed.has('mode') && this.open) {
      this.selectedMode = this.mode;
      this.pendingEventId = undefined;
    }
  }

  async refreshRuntimes(): Promise<void> {
    if (!this.transport?.listRuntimes) return;
    try {
      const res = await this.transport.listRuntimes();
      this.loadedRuntimes = res.runtimes ?? [];
    } catch {
      this.loadedRuntimes = this.runtimes ?? [];
    }
  }

  private opener: HTMLElement | undefined;

  override disconnectedCallback(): void {
    const dialog = this.renderRoot.querySelector('dialog');
    if (dialog?.open) dialog.close();
    super.disconnectedCallback();
  }

  protected override updated(changed: PropertyValues<this>): void {
    if (!changed.has('open')) return;
    if (this.open) {
      this.opener = focusedElement();
      const dialog = this.renderRoot.querySelector('dialog');
      if (dialog && !dialog.open) dialog.showModal();
      this.renderRoot.querySelector<HTMLElement>('#trigger-skill')?.focus();
    } else if (this.opener) {
      const opener = this.opener;
      this.opener = undefined;
      if (opener.isConnected && opener.getClientRects().length > 0) opener.focus();
    }
  }

  close(): void {
    const dialog = this.renderRoot.querySelector('dialog');
    if (dialog?.open) dialog.close();
    this.pendingEventId = undefined;
    if (!this.open) return;
    this.open = false;
    this.dispatchEvent(new CustomEvent('escurel-close', { bubbles: true, composed: true }));
  }

  private onDialogClick(e: MouseEvent): void {
    const dialog = e.currentTarget as HTMLElement;
    if (e.target !== dialog) return;
    const r = dialog.getBoundingClientRect();
    const inside =
      e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom;
    if (!inside) this.close();
  }

  private emitStartRunner(): void {
    this.opener = undefined;
    this.close();
    this.dispatchEvent(new CustomEvent('escurel-start-runner', { bubbles: true, composed: true }));
  }

  private emitJumpToRun(): void {
    const confirmation = this.confirmation;
    if (!confirmation) return;
    this.opener = undefined;
    this.close();
    this.dispatchEvent(
      new CustomEvent<OpenRunEventDetail>('escurel-open-run', {
        detail: {
          eventId: confirmation.eventId,
          ...(confirmation.runId ? { runId: confirmation.runId } : {}),
          skill: confirmation.skill,
          ...(confirmation.pageId ? { pageId: confirmation.pageId } : {}),
        },
        bubbles: true,
        composed: true,
      }),
    );
  }

  private pendingEventId?: string;

  private async submit(): Promise<void> {
    if (this.submitting) return;
    if (!this.transport?.captureEvent) {
      this.errorMessage = 'This transport does not support capturing trigger events.';
      return;
    }
    const skill = this.selectedSkill.trim();
    if (!skill) {
      this.errorMessage = 'Choose a skill to run.';
      return;
    }
    const route = evaluateRunRoute(this.activeSkillObj, this.targetSelection, this.effectiveRuntimes);
    if (route.ctaMode === 'disabled') {
      this.errorMessage = route.detail || route.summary;
      return;
    }
    if (!this.pendingEventId) {
      this.pendingEventId = `mob_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 10)}`;
    }
    this.submitting = true;
    this.errorMessage = '';
    try {
      const payload = buildManualTriggerEvent({
        skill,
        eventId: this.pendingEventId,
        ...(this.selectedPageId.trim() ? { pageId: this.selectedPageId.trim() } : {}),
        mode: this.selectedMode,
        ...(this.targetSelection.harness ? { harness: this.targetSelection.harness } : {}),
        ...(this.targetSelection.model ? { model: this.targetSelection.model } : {}),
        ...(this.targetSelection.thinking ? { thinking: this.targetSelection.thinking } : {}),
        ...(this.targetSelection.runnerId ? { runnerId: this.targetSelection.runnerId } : {}),
        ...(route.pinnedRunnerLabel ? { runnerLabel: route.pinnedRunnerLabel } : {}),
        ...(this.titleInput.trim() ? { title: this.titleInput.trim() } : {}),
        ...(this.bodyInput.trim() ? { body: this.bodyInput.trim() } : {}),
      });
      const res = await this.transport.captureEvent(payload);
      this.pendingEventId = undefined;
      const trimmedPageId = this.selectedPageId.trim();
      const skillLabel = this.activeSkillObj?.title?.trim() || skill;
      const pageLabel =
        this.titleInput.trim() ||
        this.pageSuggestions.find((p) => p.pageId === trimmedPageId)?.label ||
        (trimmedPageId ? pageSlug(trimmedPageId) : '');
      const label = pageLabel ? `${skillLabel} — ${pageLabel}` : skillLabel;
      this.confirmation = {
        eventId: res.event_id,
        ...(res.run_id ? { runId: res.run_id } : {}),
        skill,
        pageId: trimmedPageId,
        label,
      };
      this.dispatchEvent(
        new CustomEvent('escurel-triggered', {
          detail: {
            eventId: res.event_id,
            ...(res.run_id ? { runId: res.run_id } : {}),
            skill,
            mode: this.selectedMode,
            harness: this.targetSelection.harness || undefined,
            model: this.targetSelection.model || undefined,
            thinking: this.targetSelection.thinking || undefined,
            runnerId: this.targetSelection.runnerId || undefined,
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

  override render() {
    if (!this.open) return nothing;
    const route = evaluateRunRoute(this.activeSkillObj, this.targetSelection, this.effectiveRuntimes);
    const submitLabel = this.submitting
      ? html`<span class="escurel-spinner" aria-hidden="true"></span>Queuing…`
      : route.ctaMode === 'queue'
        ? this.selectedMode === 'plan'
          ? 'Queue Plan'
          : 'Queue'
        : this.selectedMode === 'plan'
          ? 'Make Plan'
          : this.compactMobile
            ? 'Start'
            : 'Run';

    if (this.selectedSkill && this.loadedSuggestionsSkill !== this.selectedSkill) {
      queueMicrotask(() => {
        const sk = this.selectedSkill;
        if (!this.transport?.listInstances || !sk || this.loadedSuggestionsSkill === sk) return;
        this.loadedSuggestionsSkill = sk;
        void this.transport
          .listInstances(sk)
          .then((res) => {
            if (this.loadedSuggestionsSkill !== sk) return;
            this.pageSuggestions = (res.instances ?? []).slice(0, 50).map((inst) => ({
              pageId: inst.page_id,
              label:
                (typeof inst.frontmatter?.title === 'string' && inst.frontmatter.title.trim()) ||
                (typeof inst.frontmatter?.name === 'string' && inst.frontmatter.name.trim()) ||
                inst.page_id.replace(/\\/g, '/').split('/').pop()?.replace(/\.md$/i, '') ||
                inst.page_id,
            }));
          })
          .catch(() => {
            if (this.loadedSuggestionsSkill === sk) this.pageSuggestions = [];
          });
      });
    }

    return html`
      <dialog
        class="dialog"
        aria-labelledby="trigger-title"
        @click=${this.onDialogClick}
        @cancel=${(e: Event) => {
          e.preventDefault();
          this.close();
        }}
      >
        <div class="header">
          <h2 id="trigger-title">${this.compactMobile ? 'Start task' : 'Run Skill'}</h2>
          <button
            type="button"
            class="close-btn"
            data-action="close"
            aria-label="Close"
            @click=${() => this.close()}
          >
            ×
          </button>
        </div>

        <div class="form-grid">
          <label for="trigger-skill">Skill</label>
          ${this.skills.length
            ? html`<select
                id="trigger-skill"
                name="skill"
                .value=${this.selectedSkill}
                @change=${(e: Event) => {
                  this.selectedSkill = (e.target as HTMLSelectElement).value;
                  this.pendingEventId = undefined;
                }}
              >
                <option value="" ?selected=${this.selectedSkill === ''}>Select a skill…</option>
                ${this.selectedSkill && !this.skills.some((s) => s.id === this.selectedSkill)
                  ? html`<option value=${this.selectedSkill} ?selected=${true}>
                      ${this.selectedSkill}
                    </option>`
                  : nothing}
                ${this.skills.map(
                  (s) =>
                    html`<option value=${s.id} ?selected=${s.id === this.selectedSkill}>
                      ${s.title ?? s.id}
                    </option>`,
                )}
              </select>`
            : html`<input
                id="trigger-skill"
                name="skill"
                type="text"
                placeholder="vendor"
                .value=${this.selectedSkill}
                @input=${(e: Event) => {
                  this.selectedSkill = (e.target as HTMLInputElement).value;
                  this.pendingEventId = undefined;
                }}
              />`}

          <label for="trigger-page">Record</label>
          <div>
            <input
              id="trigger-page"
              name="pageId"
              type="text"
              list="trigger-page-options"
              placeholder="Choose a record (optional)"
              .value=${this.selectedPageId}
              @input=${(e: Event) => {
                this.selectedPageId = (e.target as HTMLInputElement).value;
                this.pendingEventId = undefined;
              }}
            />
            ${this.pageSuggestions.length
              ? html`<datalist id="trigger-page-options">
                  ${this.pageSuggestions.map(
                    (opt) => html`<option value=${opt.pageId}>${opt.label}</option>`,
                  )}
                </datalist>`
              : nothing}
          </div>

          <label>Mode</label>
          <div class="segmented" role="group" aria-label="Execution mode">
            <button
              type="button"
              data-mode="run"
              aria-pressed=${this.selectedMode === 'run' ? 'true' : 'false'}
              @click=${() => {
                if (this.selectedMode !== 'run') this.pendingEventId = undefined;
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
                if (this.selectedMode !== 'plan') this.pendingEventId = undefined;
                this.selectedMode = 'plan';
              }}
            >
              Plan
            </button>
          </div>

          <label class="target-label">Target</label>
          <escurel-run-target
            .skill=${this.activeSkillObj}
            .runtimes=${this.effectiveRuntimes}
            .selection=${this.targetSelection}
            .hideStartRunner=${this.compactMobile}
            @escurel-target-change=${(e: CustomEvent<RunTargetChangeDetail>) => {
              this.targetSelection = e.detail.selection;
              this.pendingEventId = undefined;
            }}
            @escurel-start-runner=${(e: Event) => {
              e.stopPropagation();
              this.emitStartRunner();
            }}
          ></escurel-run-target>
        </div>

        <details class="note-disclosure">
          <summary>Add note or custom title</summary>
          <div class="note-fields">
            <div class="note-field">
              <label for="trigger-title-input">Event title (optional)</label>
              <input
                id="trigger-title-input"
                name="title"
                type="text"
                placeholder="Defaults to target record"
                .value=${this.titleInput}
                @input=${(e: Event) => {
                  this.titleInput = (e.target as HTMLInputElement).value;
                  this.pendingEventId = undefined;
                }}
              />
            </div>
            <div class="note-field">
              <label for="trigger-body-input">Note / instructions (optional)</label>
              <textarea
                id="trigger-body-input"
                name="body"
                placeholder="Optional context for the agent…"
                .value=${this.bodyInput}
                @input=${(e: Event) => {
                  this.bodyInput = (e.target as HTMLTextAreaElement).value;
                  this.pendingEventId = undefined;
                }}
              ></textarea>
            </div>
          </div>
        </details>

        ${this.errorMessage
          ? html`<div class="banner error" role="alert">${this.errorMessage}</div>`
          : nothing}

        ${this.confirmation
          ? html`<div class="banner ok" role="status" data-event-id=${this.confirmation.eventId}>
              <span title=${this.confirmation.eventId}>Queued <strong>${this.confirmation.label}</strong>.</span>
              <button
                type="button"
                class="link"
                data-action="jump-run"
                @click=${() => this.emitJumpToRun()}
              >
                Jump to run →
              </button>
            </div>`
          : nothing}

        <div class="footer">
          <button type="button" @click=${() => this.close()}>Cancel</button>
          <button
            type="button"
            class=${route.ctaMode === 'queue' ? '' : 'primary'}
            data-action="submit"
            ?disabled=${this.submitting || route.ctaMode === 'disabled'}
            @click=${() => void this.submit()}
          >
            ${submitLabel}
          </button>
        </div>
      </dialog>
    `;
  }
}

/** The element that really has the focus, through every open shadow root. */
function focusedElement(): HTMLElement | undefined {
  let el = document.activeElement;
  while (el?.shadowRoot?.activeElement) el = el.shadowRoot.activeElement;
  return el instanceof HTMLElement && el !== document.body ? el : undefined;
}

if (!customElements.get('escurel-trigger-dialog')) {
  customElements.define('escurel-trigger-dialog', EscurelTriggerDialog);
}
