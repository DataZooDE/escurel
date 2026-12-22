import { LitElement, css, html, nothing, type PropertyValues } from 'lit';
import { property, state } from 'lit/decorators.js';
import { theme } from '../../theme/theme.css';
import type { Event as EscurelEvent, InboxDiagnostics, Runtime } from '../../shared/types';
import {
  buildManualTriggerEvent,
  summarizeOnlineRuntimes,
  type EscurelTransport,
} from '../../transport/types';
import { formatDateTime } from '../../shared/time';
import type { OpenRunEventDetail } from '../shared/trigger-dialog';

/**
 * Shared host-agnostic Inbox & Events panel.
 * Displays `list_inbox({ include_diagnostics: true })`, a `label_skill`-filtered Event Log,
 * inline `assign_event` controls, and a Capture Event / Quick Trigger drawer using `provenance.manual`.
 */
export class EscurelInboxPanel extends LitElement {
  @property({ attribute: false }) transport?: EscurelTransport;

  @state() private tab: 'inbox' | 'log' = 'inbox';
  @state() private inboxEvents: EscurelEvent[] = [];
  @state() private diagnostics?: InboxDiagnostics;
  @state() private inboxCursor?: string;
  @state() private inboxHasMore = false;

  @state() private logEvents: EscurelEvent[] = [];
  @state() private logLabelFilter = 'escurel:run';
  @state() private logCursor?: string;
  @state() private logHasMore = false;

  @state() private runtimes: Runtime[] = [];
  @state() private loading = false;
  @state() private errorMessage = '';
  @state() private statusMessage = '';

  @state() private assignDrafts: Record<string, string> = {};
  @state() private assigningId?: string;

  @state() private captureOpen = false;
  @state() private captureSkill = '';
  @state() private capturePageId = '';
  @state() private captureTitle = '';
  @state() private captureBody = '';
  @state() private captureMode: 'run' | 'plan' = 'run';
  @state() private captureHarness = '';
  @state() private capturing = false;
  @state() private lastCaptured?: { eventId: string; runId?: string };

  static override styles = [
    theme,
    css`
      :host {
        display: flex;
        flex-direction: column;
        height: 100%;
        min-height: 0;
        container-type: inline-size;
        background: var(--vscode-editor-background, #ffffff);
        color: var(--vscode-foreground, #0f172a);
        font-family: var(--vscode-font-family);
      }

      header.panel-header {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        padding: 10px 14px;
        background: var(--vscode-sideBar-background, #f8fafc);
        border-bottom: 1px solid var(--escurel-border);
      }

      .title {
        font-weight: 600;
        margin-right: auto;
      }

      .tabs {
        display: flex;
        align-items: center;
        gap: 4px;
        padding: 6px 14px;
        border-bottom: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
      }

      .tab-btn {
        background: transparent;
        border: 1px solid transparent;
        border-radius: 6px;
        padding: 4px 10px;
        color: var(--escurel-muted);
      }

      .tab-btn[aria-selected='true'] {
        color: var(--vscode-foreground, #0f172a);
        background: var(--vscode-editor-background, #ffffff);
        border-color: var(--escurel-border);
        font-weight: 600;
      }

      .runner-pill {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        padding: 3px 9px;
        border-radius: 999px;
        font-size: 0.84em;
        border: 1px solid var(--escurel-border);
      }

      .runner-pill.online {
        color: var(--vscode-charts-green);
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
      }

      .runner-pill.offline {
        color: var(--vscode-charts-orange, var(--vscode-editorWarning-foreground));
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
      }

      .badge {
        display: inline-flex;
        align-items: center;
        padding: 2px 7px;
        border-radius: 999px;
        font-size: 0.78em;
        font-weight: 600;
        border: 1px solid var(--escurel-border);
      }

      .badge.ok,
      .badge.warn,
      .badge.bad,
      .badge.accent {
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
      }

      .badge.ok {
        color: var(--vscode-charts-green);
      }
      .badge.warn {
        color: var(--vscode-charts-orange, var(--vscode-editorWarning-foreground));
      }
      .badge.bad {
        color: var(--vscode-errorForeground);
      }
      .badge.accent {
        color: var(--vscode-textLink-foreground);
      }

      .capture-drawer {
        padding: 12px 14px;
        border-bottom: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
        display: grid;
        grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
        gap: 10px;
      }

      .capture-drawer .full-row {
        grid-column: 1 / -1;
      }

      .field {
        display: flex;
        flex-direction: column;
        gap: 4px;
      }

      .field label {
        font-size: 0.8em;
        font-weight: 600;
        color: var(--escurel-muted);
      }

      input[type='text'],
      select,
      textarea {
        font: inherit;
        padding: 5px 8px;
        border-radius: 6px;
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        background: var(--vscode-input-background, #ffffff);
        color: var(--vscode-input-foreground, #0f172a);
        box-sizing: border-box;
      }

      textarea {
        min-height: 54px;
        resize: vertical;
      }

      .drawer-actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
      }

      main.body {
        flex: 1;
        min-height: 0;
        overflow: auto;
        padding: 12px 14px;
        display: flex;
        flex-direction: column;
        gap: 10px;
      }

      .filter-bar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
      }

      .event-card {
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        padding: 10px 12px;
        display: flex;
        flex-direction: column;
        gap: 6px;
        background: var(--vscode-editor-background, #ffffff);
      }

      .event-top {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
      }

      .event-title {
        font-weight: 600;
      }

      .event-meta {
        font-size: 0.84em;
        color: var(--escurel-muted);
        display: flex;
        flex-wrap: wrap;
        gap: 8px;
      }

      .event-body {
        margin: 0;
        font-size: 0.9em;
        white-space: pre-wrap;
        overflow-wrap: anywhere;
      }

      .diag-line {
        font-size: 0.84em;
        color: var(--escurel-muted);
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
      }

      .event-actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        margin-top: 2px;
      }

      .assign-input {
        min-width: 220px;
        flex: 1;
        max-width: 340px;
      }

      .banner {
        padding: 8px 10px;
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

      .empty-state {
        padding: 28px 16px;
        text-align: center;
        color: var(--escurel-muted);
        border: 1px dashed var(--escurel-border);
        border-radius: 8px;
      }

      button {
        font: inherit;
        padding: 4px 10px;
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

      @container (max-width: 720px) {
        header.panel-header,
        .tabs,
        .capture-drawer,
        main.body {
          padding-left: 10px;
          padding-right: 10px;
        }
        .assign-input {
          min-width: 140px;
        }
      }
    `,
  ];

  private lastTransport?: EscurelTransport;

  protected override updated(changed: PropertyValues<this>): void {
    if (changed.has('transport') && this.transport && this.transport !== this.lastTransport) {
      this.lastTransport = this.transport;
      queueMicrotask(() => void this.refresh());
    }
  }

  async refresh(): Promise<void> {
    if (!this.transport) return;
    this.loading = true;
    this.errorMessage = '';
    try {
      const [rtRes] = await Promise.all([
        this.transport.listRuntimes
          ? this.transport.listRuntimes().catch(() => ({ runtimes: [] }))
          : Promise.resolve({ runtimes: [] }),
        this.loadInbox(false),
        this.tab === 'log' ? this.loadEventLog(false) : Promise.resolve(),
      ]);
      this.runtimes = rtRes.runtimes ?? [];
    } catch (err) {
      this.errorMessage = err instanceof Error ? err.message : String(err);
    } finally {
      this.loading = false;
    }
  }

  private async loadInbox(append: boolean): Promise<void> {
    if (!this.transport?.listInbox) return;
    const res = await this.transport.listInbox({
      include_diagnostics: true,
      limit: 50,
      ...(append && this.inboxCursor ? { cursor: this.inboxCursor } : {}),
    });
    this.inboxEvents = append ? [...this.inboxEvents, ...(res.events ?? [])] : (res.events ?? []);
    this.diagnostics = append ? (res.diagnostics ?? this.diagnostics) : res.diagnostics;
    this.inboxCursor = res.next_cursor;
    this.inboxHasMore = Boolean(res.has_more && res.next_cursor);
  }

  private async loadEventLog(append: boolean): Promise<void> {
    if (!this.transport?.listEvents) return;
    const label = this.logLabelFilter.trim() || 'escurel:run';
    const res = await this.transport.listEvents({
      label_skill: label,
      newest_first: true,
      include_system: true,
      limit: 50,
      ...(append && this.logCursor ? { cursor: this.logCursor } : {}),
    });
    this.logEvents = append ? [...this.logEvents, ...(res.events ?? [])] : (res.events ?? []);
    this.logCursor = res.next_cursor;
    this.logHasMore = Boolean(res.has_more && res.next_cursor);
  }

  private async switchTab(next: 'inbox' | 'log'): Promise<void> {
    this.tab = next;
    if (next === 'log') {
      try {
        await this.loadEventLog(false);
      } catch (err) {
        this.errorMessage = err instanceof Error ? err.message : String(err);
      }
    }
  }

  private async assign(eventId: string): Promise<void> {
    const target = (this.assignDrafts[eventId] ?? '').trim();
    if (!target) {
      this.errorMessage = 'Enter a target instance_page_id before assigning.';
      return;
    }
    if (!this.transport?.assignEvent) {
      this.errorMessage = 'This transport does not support assign_event.';
      return;
    }
    this.assigningId = eventId;
    this.errorMessage = '';
    try {
      await this.transport.assignEvent(eventId, target);
      this.lastCaptured = undefined;
      this.statusMessage = `Assigned ${eventId} to ${target}.`;
      this.assignDrafts = { ...this.assignDrafts, [eventId]: '' };
      await this.loadInbox(false);
    } catch (err) {
      this.errorMessage = err instanceof Error ? err.message : String(err);
    } finally {
      this.assigningId = undefined;
    }
  }

  private async submitCapture(): Promise<void> {
    if (!this.transport?.captureEvent) {
      this.errorMessage = 'This transport does not support capture_event.';
      return;
    }
    const skill = this.captureSkill.trim();
    if (!skill) {
      this.errorMessage = 'A label_skill is required to capture an event.';
      return;
    }
    this.capturing = true;
    this.errorMessage = '';
    try {
      const payload = buildManualTriggerEvent({
        skill,
        ...(this.capturePageId.trim() ? { pageId: this.capturePageId.trim() } : {}),
        mode: this.captureMode,
        ...(this.captureHarness.trim() ? { harness: this.captureHarness.trim() } : {}),
        ...(this.captureTitle.trim() ? { title: this.captureTitle.trim() } : {}),
        ...(this.captureBody.trim() ? { body: this.captureBody.trim() } : {}),
      });
      const res = await this.transport.captureEvent(payload);
      this.lastCaptured = {
        eventId: res.event_id,
        ...(res.run_id ? { runId: res.run_id } : {}),
      };
      this.statusMessage = `Captured event ${res.event_id}.`;
      this.captureTitle = '';
      this.captureBody = '';
      await this.loadInbox(false);
    } catch (err) {
      this.errorMessage = err instanceof Error ? err.message : String(err);
    } finally {
      this.capturing = false;
    }
  }

  private emitOpenPage(pageId: string): void {
    this.dispatchEvent(
      new CustomEvent<{ pageId: string }>('escurel-open-page', {
        detail: { pageId },
        bubbles: true,
        composed: true,
      }),
    );
  }

  private emitOpenRun(detail: OpenRunEventDetail): void {
    this.dispatchEvent(
      new CustomEvent<OpenRunEventDetail>('escurel-open-run', {
        detail,
        bubbles: true,
        composed: true,
      }),
    );
  }

  private emitStartRunner(): void {
    this.dispatchEvent(new CustomEvent('escurel-start-runner', { bubbles: true, composed: true }));
  }

  private diagTone(state: string): string {
    if (state === 'eligible' || state === 'ready' || state === 'processed') return 'ok';
    if (state === 'claimed') return 'accent';
    if (
      state === 'incomplete' ||
      state === 'unavailable' ||
      state === 'awaiting_assignment' ||
      state === 'queued'
    ) {
      return 'warn';
    }
    if (
      state === 'requirements_unmet' ||
      state === 'rejected' ||
      state === 'error' ||
      state === 'dead_letter'
    ) {
      return 'bad';
    }
    return 'accent';
  }

  private renderCaptureDrawer() {
    if (!this.captureOpen) return nothing;
    const summary = summarizeOnlineRuntimes(this.runtimes);
    return html`
      <section class="capture-drawer" aria-label="Capture event or quick trigger">
        <div class="field">
          <label for="capture-skill">Skill (label_skill)</label>
          <input
            id="capture-skill"
            name="capture-skill"
            type="text"
            placeholder="vendor"
            .value=${this.captureSkill}
            @input=${(e: Event) => {
              this.captureSkill = (e.target as HTMLInputElement).value;
            }}
          />
        </div>
        <div class="field">
          <label for="capture-page">Target page (optional)</label>
          <input
            id="capture-page"
            name="capture-page"
            type="text"
            placeholder="instances/vendor/nordic-freight"
            .value=${this.capturePageId}
            @input=${(e: Event) => {
              this.capturePageId = (e.target as HTMLInputElement).value;
            }}
          />
        </div>
        <div class="field">
          <label for="capture-mode">Mode</label>
          <select
            id="capture-mode"
            name="capture-mode"
            .value=${this.captureMode}
            @change=${(e: Event) => {
              this.captureMode = (e.target as HTMLSelectElement).value as 'run' | 'plan';
            }}
          >
            <option value="run">Run now</option>
            <option value="plan">Plan first</option>
          </select>
        </div>
        <div class="field">
          <label for="capture-harness">Harness</label>
          <select
            id="capture-harness"
            name="capture-harness"
            .value=${this.captureHarness}
            @change=${(e: Event) => {
              this.captureHarness = (e.target as HTMLSelectElement).value;
            }}
          >
            <option value="">Auto</option>
            ${summary.harnesses.map(
              (h) => html`<option value=${h.name}>${h.name}</option>`,
            )}
          </select>
        </div>
        <div class="field full-row">
          <label for="capture-title">Title (optional)</label>
          <input
            id="capture-title"
            name="capture-title"
            type="text"
            placeholder="Manual SLA check"
            .value=${this.captureTitle}
            @input=${(e: Event) => {
              this.captureTitle = (e.target as HTMLInputElement).value;
            }}
          />
        </div>
        <div class="field full-row">
          <label for="capture-body">Body (optional)</label>
          <textarea
            id="capture-body"
            name="capture-body"
            placeholder="Started from the workbench."
            .value=${this.captureBody}
            @input=${(e: Event) => {
              this.captureBody = (e.target as HTMLTextAreaElement).value;
            }}
          ></textarea>
        </div>
        <div class="drawer-actions full-row">
          <button
            type="button"
            class="primary"
            data-action="submit-capture"
            ?disabled=${this.capturing}
            @click=${() => void this.submitCapture()}
          >
            ${this.capturing ? 'Capturing…' : 'Capture & Trigger'}
          </button>
          <button
            type="button"
            @click=${() => {
              this.captureOpen = false;
            }}
          >
            Cancel
          </button>
        </div>
      </section>
    `;
  }

  private renderEventCard(ev: EscurelEvent, isInbox: boolean) {
    const diag = isInbox ? this.diagnostics?.events?.[ev.event_id] : undefined;
    const draftValue = this.assignDrafts[ev.event_id] ?? '';
    return html`
      <article class="event-card" data-event-id=${ev.event_id}>
        <div class="event-top">
          <span class="event-title">${ev.title || ev.event_id}</span>
          <span class="badge accent">${ev.label_skill}</span>
          <span class=${`badge ${ev.status === 'processed' ? 'ok' : 'warn'}`}>${ev.status}</span>
          ${diag ? html`<span class=${`badge ${this.diagTone(diag.state)}`}>${diag.state}</span>` : nothing}
        </div>
        <div class="event-meta">
          <span>${ev.event_id}</span>
          ${ev.source ? html`<span>source: ${ev.source}</span>` : nothing}
          ${ev.at ? html`<span>${formatDateTime(ev.at)}</span>` : nothing}
          ${ev.instance_page_id
            ? html`<span>target: ${ev.instance_page_id}</span>`
            : html`<span>unassigned</span>`}
        </div>
        ${ev.body ? html`<p class="event-body">${ev.body}</p>` : nothing}
        ${diag?.reason ? html`<div class="diag-line">Diagnostic: ${diag.reason}</div>` : nothing}
        <div class="event-actions">
          ${ev.instance_page_id
            ? html`<button
                type="button"
                data-open-page=${ev.instance_page_id}
                @click=${() => this.emitOpenPage(ev.instance_page_id!)}
              >
                Open page
              </button>`
            : isInbox
              ? html`
                  <input
                    type="text"
                    class="assign-input"
                    placeholder="markdown/instances/<skill>/<slug>.md"
                    data-assign-input=${ev.event_id}
                    .value=${draftValue}
                    @input=${(e: Event) => {
                      this.assignDrafts = {
                        ...this.assignDrafts,
                        [ev.event_id]: (e.target as HTMLInputElement).value,
                      };
                    }}
                  />
                  <button
                    type="button"
                    class="primary"
                    data-assign-btn=${ev.event_id}
                    ?disabled=${this.assigningId === ev.event_id}
                    @click=${() => void this.assign(ev.event_id)}
                  >
                    ${this.assigningId === ev.event_id ? 'Assigning…' : 'Assign'}
                  </button>
                `
              : nothing}
          ${ev.run_id
            ? html`<button
                type="button"
                data-open-run=${ev.run_id}
                @click=${() =>
                  this.emitOpenRun({
                    runId: ev.run_id!,
                    eventId: ev.event_id,
                    skill: ev.label_skill,
                    ...(ev.instance_page_id ? { pageId: ev.instance_page_id } : {}),
                  })}
              >
                Open run
              </button>`
            : nothing}
        </div>
      </article>
    `;
  }

  override render() {
    const summary = summarizeOnlineRuntimes(this.runtimes);
    const hasOnline = summary.onlineCount > 0;
    return html`
      <header class="panel-header">
        <span class="title">Inbox &amp; Events</span>
        <span class=${`runner-pill ${hasOnline ? 'online' : 'offline'}`}>
          ${hasOnline
            ? `${summary.onlineCount} runner${summary.onlineCount === 1 ? '' : 's'} online`
            : 'No runner online'}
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
        <button
          type="button"
          class="primary"
          data-action="toggle-capture"
          @click=${() => {
            this.captureOpen = !this.captureOpen;
          }}
        >
          ${this.captureOpen ? 'Close Drawer' : '+ Capture Event'}
        </button>
        <button type="button" @click=${() => void this.refresh()}>Refresh</button>
      </header>

      <nav class="tabs" role="tablist" aria-label="Inbox and Event Log tabs">
        <button
          type="button"
          role="tab"
          class="tab-btn"
          data-tab="inbox"
          aria-selected=${this.tab === 'inbox' ? 'true' : 'false'}
          @click=${() => void this.switchTab('inbox')}
        >
          Inbox (${this.inboxEvents.length})
        </button>
        <button
          type="button"
          role="tab"
          class="tab-btn"
          data-tab="log"
          aria-selected=${this.tab === 'log' ? 'true' : 'false'}
          @click=${() => void this.switchTab('log')}
        >
          Event Log
        </button>
      </nav>

      ${this.renderCaptureDrawer()}

      <main class="body">
        ${this.errorMessage
          ? html`<div class="banner error" role="alert">${this.errorMessage}</div>`
          : nothing}
        ${this.statusMessage
          ? html`<div class="banner ok" role="status">
              <span>${this.statusMessage}</span>
              ${this.lastCaptured
                ? html`<button
                    type="button"
                    class="link"
                    @click=${() =>
                      this.emitOpenRun({
                        eventId: this.lastCaptured!.eventId,
                        ...(this.lastCaptured!.runId ? { runId: this.lastCaptured!.runId } : {}),
                      })}
                  >
                    Open run →
                  </button>`
                : nothing}
            </div>`
          : nothing}

        ${this.tab === 'inbox'
          ? this.inboxEvents.length
            ? html`
                ${this.inboxEvents.map((ev) => this.renderEventCard(ev, true))}
                ${this.inboxHasMore
                  ? html`<button type="button" @click=${() => void this.loadInbox(true)}>
                      Load more
                    </button>`
                  : nothing}
              `
            : html`<div class="empty-state" role="status">
                ${this.loading ? 'Loading inbox…' : 'Inbox is clear. Capture an event to trigger a run.'}
              </div>`
          : html`
              <div class="filter-bar">
                <label for="log-label-filter">Filter by label_skill</label>
                <input
                  id="log-label-filter"
                  type="text"
                  name="log-label-filter"
                  placeholder="escurel:run"
                  .value=${this.logLabelFilter}
                  @input=${(e: Event) => {
                    this.logLabelFilter = (e.target as HTMLInputElement).value;
                  }}
                />
                <button
                  type="button"
                  data-action="apply-log-filter"
                  @click=${() => void this.loadEventLog(false)}
                >
                  Apply
                </button>
              </div>
              ${this.logEvents.length
                ? html`
                    ${this.logEvents.map((ev) => this.renderEventCard(ev, false))}
                    ${this.logHasMore
                      ? html`<button type="button" @click=${() => void this.loadEventLog(true)}>
                          Load more
                        </button>`
                      : nothing}
                  `
                : html`<div class="empty-state" role="status">
                    No events found for <code>${this.logLabelFilter || 'escurel:run'}</code>.
                  </div>`}
            `}
      </main>
    `;
  }
}

if (!customElements.get('escurel-inbox-panel')) {
  customElements.define('escurel-inbox-panel', EscurelInboxPanel);
}
