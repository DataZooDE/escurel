import { LitElement, css, html, nothing, type PropertyValues } from 'lit';
import { property, state } from 'lit/decorators.js';
import { theme } from '../../theme/theme.css';
import type { Runtime, Skill } from '../../shared/types';
import {
  buildManualTriggerEvent,
  summarizeOnlineRuntimes,
  type EscurelTransport,
} from '../../transport/types';

export interface OpenRunEventDetail {
  eventId?: string;
  runId?: string;
  skill?: string;
  pageId?: string;
}

/**
 * Reusable Harness Trigger modal/dialog for manual skill runs (`Run now` or `Plan first`).
 * Populates available harnesses live from `list_runtimes`. When no runner is online, offers
 * a `"Start Local Runner"` button that emits a bubbling composed `escurel-start-runner` event.
 */
export class EscurelTriggerDialog extends LitElement {
  @property({ type: Boolean, reflect: true }) open = false;
  @property({ attribute: false }) transport?: EscurelTransport;
  @property({ type: String }) skill = '';
  @property({ type: String }) pageId = '';
  @property({ type: String }) mode: 'run' | 'plan' = 'run';
  @property({ attribute: false }) skills: Skill[] = [];
  @property({ attribute: false }) runtimes?: Runtime[];

  @state() private loadedRuntimes?: Runtime[];
  @state() private selectedSkill = '';
  @state() private selectedPageId = '';
  @state() private selectedHarness = '';
  @state() private selectedMode: 'run' | 'plan' = 'run';
  @state() private titleInput = '';
  @state() private bodyInput = '';
  @state() private pageSuggestions: Array<{ pageId: string; label: string }> = [];
  private loadedSuggestionsSkill = '';
  @state() private loadingRuntimes = false;
  @state() private submitting = false;
  @state() private errorMessage = '';
  @state() private confirmation?: { eventId: string; runId?: string; skill: string; pageId: string };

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
        background: color-mix(in srgb, var(--vscode-foreground, #0f172a) 32%, transparent);
      }
      .dialog {
        width: min(540px, 100%);
        max-height: calc(100vh - 32px);
        overflow: auto;
        background: var(--vscode-editor-background, #ffffff);
        color: var(--vscode-foreground, #0f172a);
        border: 1px solid var(--escurel-border);
        border-radius: 10px;
        box-shadow: 0 18px 48px color-mix(in srgb, var(--vscode-foreground, #0f172a) 18%, transparent);
        padding: 18px 20px;
        box-sizing: border-box;
        display: flex;
        flex-direction: column;
        gap: 14px;
      }
      .header {
        display: flex;
        align-items: flex-start;
        justify-content: space-between;
        gap: 12px;
      }
      .header h2 {
        margin: 0;
        font-size: 1.15em;
        font-weight: 600;
      }
      .subtitle {
        margin: 2px 0 0;
        font-size: 0.88em;
        color: var(--escurel-muted);
      }
      .field {
        display: flex;
        flex-direction: column;
        gap: 5px;
      }
      .field label {
        font-size: 0.85em;
        font-weight: 600;
        color: var(--vscode-foreground, #0f172a);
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
      textarea {
        min-height: 72px;
        resize: vertical;
      }
      .mode-group {
        display: grid;
        grid-template-columns: 1fr 1fr;
        gap: 8px;
      }
      .mode-btn {
        font: inherit;
        padding: 8px 10px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
        color: var(--vscode-foreground, #0f172a);
        cursor: pointer;
        text-align: left;
      }
      .mode-btn[aria-pressed='true'] {
        border-color: var(--vscode-focusBorder);
        background: color-mix(in srgb, var(--vscode-focusBorder) 12%, transparent);
        font-weight: 600;
      }
      .mode-desc {
        display: block;
        font-size: 0.82em;
        font-weight: 400;
        color: var(--escurel-muted);
        margin-top: 2px;
      }
      .runner-status {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        padding: 8px 10px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border);
        font-size: 0.88em;
      }
      .runner-status.online {
        color: var(--vscode-charts-green);
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
      }
      .runner-status.offline {
        color: var(--vscode-charts-orange, var(--vscode-editorWarning-foreground));
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
      }
      .harness-pills {
        display: flex;
        flex-wrap: wrap;
        gap: 6px;
      }
      .harness-pill {
        font: inherit;
        font-size: 0.85em;
        padding: 4px 9px;
        border-radius: 999px;
        border: 1px solid var(--escurel-border);
        background: transparent;
        color: var(--vscode-foreground, #0f172a);
        cursor: pointer;
      }
      .harness-pill[aria-pressed='true'] {
        border-color: var(--vscode-focusBorder);
        color: var(--vscode-textLink-foreground);
        background: color-mix(in srgb, currentColor 12%, transparent);
        font-weight: 600;
      }
      .banner {
        padding: 9px 11px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border);
        font-size: 0.9em;
      }
      .banner.error {
        color: var(--vscode-errorForeground);
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
      }
      .banner.ok {
        color: var(--vscode-charts-green);
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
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
        padding-top: 12px;
      }
      button {
        font: inherit;
        padding: 6px 12px;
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

  protected override willUpdate(changed: PropertyValues<this>): void {
    if (changed.has('open') && this.open) {
      this.selectedSkill = this.skill;
      this.selectedPageId = this.pageId;
      this.selectedMode = this.mode;
      this.errorMessage = '';
      this.confirmation = undefined;
      this.titleInput = '';
      this.bodyInput = '';
      this.loadedRuntimes = undefined;
      this.syncDefaultHarness();
      if (this.transport?.listRuntimes) {
        void this.refreshRuntimes();
      }
    }
    if (changed.has('skill') && this.open) this.selectedSkill = this.skill;
    if (changed.has('pageId') && this.open) this.selectedPageId = this.pageId;
    if (changed.has('mode') && this.open) this.selectedMode = this.mode;
    if (changed.has('runtimes') && this.open) this.syncDefaultHarness();
  }

  private syncDefaultHarness(): void {
    const summary = summarizeOnlineRuntimes(this.effectiveRuntimes);
    if (
      this.selectedHarness &&
      summary.harnesses.some((h) => h.name === this.selectedHarness)
    ) {
      return;
    }
    this.selectedHarness = summary.harnesses[0]?.name ?? '';
  }

  async refreshRuntimes(): Promise<void> {
    if (!this.transport?.listRuntimes) return;
    this.loadingRuntimes = true;
    try {
      const res = await this.transport.listRuntimes();
      this.loadedRuntimes = res.runtimes ?? [];
      this.syncDefaultHarness();
    } catch {
      this.loadedRuntimes = this.runtimes ?? [];
    } finally {
      this.loadingRuntimes = false;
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
      // A modal dialog makes the page behind it inert, so Tab cannot leave it.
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
    // Release focus restoration and exit the modal top layer synchronously before
    // the host switches views (which can hide this dialog with `display: none`).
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

  private async submit(): Promise<void> {
    if (!this.transport?.captureEvent) {
      this.errorMessage = 'This transport does not support capturing trigger events.';
      return;
    }
    const skill = this.selectedSkill.trim();
    if (!skill) {
      this.errorMessage = 'Choose a skill to run.';
      return;
    }
    this.submitting = true;
    this.errorMessage = '';
    try {
      const payload = buildManualTriggerEvent({
        skill,
        ...(this.selectedPageId.trim() ? { pageId: this.selectedPageId.trim() } : {}),
        mode: this.selectedMode,
        ...(this.selectedHarness.trim() ? { harness: this.selectedHarness.trim() } : {}),
        ...(this.titleInput.trim() ? { title: this.titleInput.trim() } : {}),
        ...(this.bodyInput.trim() ? { body: this.bodyInput.trim() } : {}),
      });
      const res = await this.transport.captureEvent(payload);
      this.confirmation = {
        eventId: res.event_id,
        ...(res.run_id ? { runId: res.run_id } : {}),
        skill,
        pageId: this.selectedPageId.trim(),
      };
      this.dispatchEvent(
        new CustomEvent('escurel-triggered', {
          detail: {
            eventId: res.event_id,
            ...(res.run_id ? { runId: res.run_id } : {}),
            skill,
            mode: this.selectedMode,
            harness: this.selectedHarness || undefined,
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
    const summary = summarizeOnlineRuntimes(this.effectiveRuntimes);
    const hasOnline = summary.onlineCount > 0;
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
            <div>
              <h2 id="trigger-title">Run with Harness</h2>
              <p class="subtitle">
                Capture a manual trigger event routed to an online runner.
              </p>
            </div>
            <button type="button" data-action="close" @click=${() => this.close()}>Close</button>
          </div>

          <div class=${`runner-status ${hasOnline ? 'online' : 'offline'}`} role="status">
            <span>
              ${this.loadingRuntimes
                ? 'Checking online runners…'
                : hasOnline
                  ? `${summary.onlineCount} runner${summary.onlineCount === 1 ? '' : 's'} online (${summary.liveRuns}/${summary.maxConcurrent || '∞'} active)`
                  : 'No runner online right now.'}
            </span>
            ${hasOnline
              ? nothing
              : html`<button
                  type="button"
                  data-action="start-runner"
                  @click=${() => this.emitStartRunner()}
                >
                  Start Local Runner
                </button>`}
          </div>

          <div class="field">
            <label for="trigger-skill">Skill</label>
            ${this.skills.length
              ? html`<select
                  id="trigger-skill"
                  name="skill"
                  .value=${this.selectedSkill}
                  @change=${(e: Event) => {
                    this.selectedSkill = (e.target as HTMLSelectElement).value;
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
                  }}
                />`}
          </div>

          <div class="field">
            <label for="trigger-page">Target record (optional)</label>
            ${(() => {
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
                <input
                  id="trigger-page"
                  name="pageId"
                  type="text"
                  list="trigger-page-options"
                  placeholder="Search or choose a record…"
                  .value=${this.selectedPageId}
                  @input=${(e: Event) => {
                    this.selectedPageId = (e.target as HTMLInputElement).value;
                  }}
                />
                ${this.pageSuggestions.length
                  ? html`<datalist id="trigger-page-options">
                      ${this.pageSuggestions.map(
                        (opt) => html`<option value=${opt.pageId}>${opt.label}</option>`,
                      )}
                    </datalist>`
                  : nothing}
              `;
            })()}
          </div>

          <div class="field">
            <label>Execution mode</label>
            <div class="mode-group" role="group" aria-label="Execution mode">
              <button
                type="button"
                class="mode-btn"
                data-mode="run"
                aria-pressed=${this.selectedMode === 'run' ? 'true' : 'false'}
                @click=${() => {
                  this.selectedMode = 'run';
                }}
              >
                Run now
                <span class="mode-desc">Execute immediately and produce outputs</span>
              </button>
              <button
                type="button"
                class="mode-btn"
                data-mode="plan"
                aria-pressed=${this.selectedMode === 'plan' ? 'true' : 'false'}
                @click=${() => {
                  this.selectedMode = 'plan';
                }}
              >
                Plan first
                <span class="mode-desc">Write a plan for approval before acting</span>
              </button>
            </div>
          </div>

          <div class="field">
            <label>Harness</label>
            ${summary.harnesses.length
              ? html`<div class="harness-pills" role="group" aria-label="Available harnesses">
                  <button
                    type="button"
                    class="harness-pill"
                    data-harness=""
                    aria-pressed=${this.selectedHarness === '' ? 'true' : 'false'}
                    @click=${() => {
                      this.selectedHarness = '';
                    }}
                  >
                    Auto
                  </button>
                  ${summary.harnesses.map(
                    (h) => html`<button
                      type="button"
                      class="harness-pill"
                      data-harness=${h.name}
                      aria-pressed=${this.selectedHarness === h.name ? 'true' : 'false'}
                      @click=${() => {
                        this.selectedHarness = h.name;
                      }}
                    >
                      ${h.name}${h.supports_inject ? ' · steerable' : ''}
                    </button>`,
                  )}
                </div>`
              : html`<input
                  name="harness"
                  type="text"
                  placeholder="claude-code, codex, or echo (optional)"
                  .value=${this.selectedHarness}
                  @input=${(e: Event) => {
                    this.selectedHarness = (e.target as HTMLInputElement).value;
                  }}
                />`}
          </div>

          <div class="field">
            <label for="trigger-title-input">Event title (optional)</label>
            <input
              id="trigger-title-input"
              name="title"
              type="text"
              placeholder="Defaults to target page slug"
              .value=${this.titleInput}
              @input=${(e: Event) => {
                this.titleInput = (e.target as HTMLInputElement).value;
              }}
            />
          </div>

          <div class="field">
            <label for="trigger-body-input">Instructions / note (optional)</label>
            <textarea
              id="trigger-body-input"
              name="body"
              placeholder="Started from the workbench."
              .value=${this.bodyInput}
              @input=${(e: Event) => {
                this.bodyInput = (e.target as HTMLTextAreaElement).value;
              }}
            ></textarea>
          </div>

          ${this.errorMessage
            ? html`<div class="banner error" role="alert">${this.errorMessage}</div>`
            : nothing}

          ${this.confirmation
            ? html`<div class="banner ok" role="status">
                <span>Queued event <strong>${this.confirmation.eventId}</strong>.</span>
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
              class="primary"
              data-action="submit"
              ?disabled=${this.submitting}
              @click=${() => void this.submit()}
            >
              ${this.submitting
                ? html`<span class="escurel-spinner" aria-hidden="true"></span>Queuing…`
                : this.selectedMode === 'plan'
                  ? 'Queue Plan'
                  : 'Run Skill'}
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
