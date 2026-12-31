import { LitElement, css, html, nothing, type PropertyValues } from 'lit';
import { property, state } from 'lit/decorators.js';
import { theme } from '../../theme/theme.css';

export type LoadingVariant = 'list' | 'detail' | 'inline' | 'bar';

/**
 * Shared Material Design 3 loading indicator reused across Notes, Inbox, Skills,
 * History, and Settings.
 * - Anti-flicker: stays invisible for `delayMs` (default 200 ms).
 * - Slow-line recovery: after `slowMs` (default 10 000 ms), shows a plain sentence
 *   with a "Try again" button that emits `escurel-retry`.
 * - Accessible: `role="status"`, `aria-live="polite"`, `aria-busy="true"`.
 */
export class EscurelLoadingState extends LitElement {
  @property({ type: Boolean, reflect: true }) active = false;
  @property({ type: String, reflect: true }) variant: LoadingVariant = 'list';
  @property({ type: String }) label = 'Loading…';
  @property({ type: Number }) rows = 3;
  @property({ type: Number, attribute: 'delay-ms' }) delayMs = 200;
  @property({ type: Number, attribute: 'slow-ms' }) slowMs = 10_000;
  @property({ type: Boolean, attribute: 'show-retry' }) showRetry = true;

  @state() private visible = false;
  @state() private slow = false;

  private delayTimer?: number;
  private slowTimer?: number;

  static override styles = [
    theme,
    css`
      :host {
        display: block;
      }
      :host(:not([active])) {
        display: none;
      }
      :host([variant='inline']) {
        display: inline-flex;
        align-items: center;
        gap: 6px;
      }
      @keyframes escurel-shimmer {
        0% {
          background-position: -200% 0;
        }
        100% {
          background-position: 200% 0;
        }
      }
      .skeleton-list {
        display: flex;
        flex-direction: column;
        gap: 10px;
        padding: 12px 0;
      }
      .skeleton-row {
        display: flex;
        flex-direction: column;
        gap: 8px;
        padding: 14px 16px;
        border-radius: 12px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
      }
      .skeleton-bar {
        height: 12px;
        border-radius: 999px;
        background: linear-gradient(
          90deg,
          color-mix(in srgb, var(--vscode-foreground, #0f172a) 8%, transparent) 25%,
          color-mix(in srgb, var(--vscode-foreground, #0f172a) 16%, transparent) 50%,
          color-mix(in srgb, var(--vscode-foreground, #0f172a) 8%, transparent) 75%
        );
        background-size: 200% 100%;
        animation: escurel-shimmer 1.35s ease-in-out infinite;
      }
      .skeleton-bar.title {
        height: 15px;
        width: 58%;
      }
      .skeleton-bar.sub {
        height: 11px;
        width: 82%;
      }
      .skeleton-bar.short {
        width: 38%;
      }
      .skeleton-detail {
        display: flex;
        flex-direction: column;
        gap: 12px;
        padding: 16px 0;
      }
      .skeleton-detail .skeleton-bar.heading {
        height: 22px;
        width: 65%;
      }
      .inline-wrap {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        font-size: 0.875rem;
        color: var(--escurel-muted);
      }
      .slow-card {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
        padding: 12px 14px;
        margin: 8px 0;
        border-radius: 12px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
        color: var(--vscode-foreground, #0f172a);
        font-size: 0.9375rem;
      }
      .slow-btn {
        min-height: 44px;
        min-width: 48px;
        padding: 8px 14px;
        border-radius: 10px;
        border: 1px solid var(--vscode-focusBorder, #0b5d56);
        background: transparent;
        color: var(--vscode-textLink-foreground, #0b5d56);
        font-weight: 600;
      }
      .sr-only {
        position: absolute;
        width: 1px;
        height: 1px;
        overflow: hidden;
        clip-path: inset(50%);
        white-space: nowrap;
      }
      @media (prefers-reduced-motion: reduce) {
        .skeleton-bar {
          animation: none;
        }
      }
    `,
  ];

  private clearTimers(): void {
    if (this.delayTimer !== undefined) {
      window.clearTimeout(this.delayTimer);
      this.delayTimer = undefined;
    }
    if (this.slowTimer !== undefined) {
      window.clearTimeout(this.slowTimer);
      this.slowTimer = undefined;
    }
  }

  private restartTimers(): void {
    this.clearTimers();
    this.slow = false;
    if (this.delayMs <= 0) {
      this.visible = true;
    } else {
      this.visible = false;
      this.delayTimer = window.setTimeout(() => {
        this.delayTimer = undefined;
        if (this.active) this.visible = true;
      }, this.delayMs);
    }
    if (this.slowMs > 0) {
      this.slowTimer = window.setTimeout(() => {
        this.slowTimer = undefined;
        if (this.active) {
          this.visible = true;
          this.slow = true;
        }
      }, this.slowMs);
    }
  }

  override connectedCallback(): void {
    super.connectedCallback();
    if (this.active) this.restartTimers();
  }

  override disconnectedCallback(): void {
    this.clearTimers();
    super.disconnectedCallback();
  }

  protected override updated(changed: PropertyValues<this>): void {
    if (changed.has('active')) {
      if (this.active) {
        this.restartTimers();
      } else {
        this.clearTimers();
        this.visible = false;
        this.slow = false;
      }
    }
  }

  private emitRetry(): void {
    this.dispatchEvent(new CustomEvent('escurel-retry', { bubbles: true, composed: true }));
  }

  override render() {
    if (!this.active || !this.visible) return nothing;
    if (this.slow) {
      return html`
        <div class="slow-card" role="status" aria-live="polite">
          <span>This is taking longer than usual.</span>
          ${this.showRetry
            ? html`<button type="button" class="slow-btn" @click=${() => this.emitRetry()}>
                Try again
              </button>`
            : nothing}
        </div>
      `;
    }
    if (this.variant === 'bar') {
      return html`<div
        class="escurel-progress-bar"
        role="progressbar"
        aria-label=${this.label}
        aria-busy="true"
      ></div>`;
    }
    if (this.variant === 'inline') {
      return html`<span class="inline-wrap" role="status" aria-live="polite" aria-busy="true">
        <span class="escurel-spinner" aria-hidden="true"></span>
        <span>${this.label}</span>
      </span>`;
    }
    if (this.variant === 'detail') {
      return html`<div class="skeleton-detail" role="status" aria-live="polite" aria-busy="true">
        <span class="sr-only">${this.label}</span>
        <div class="skeleton-bar heading"></div>
        <div class="skeleton-bar"></div>
        <div class="skeleton-bar sub"></div>
        <div class="skeleton-bar"></div>
        <div class="skeleton-bar short"></div>
      </div>`;
    }
    const count = Math.max(1, Math.min(6, this.rows));
    return html`<div class="skeleton-list" role="status" aria-live="polite" aria-busy="true">
      <span class="sr-only">${this.label}</span>
      ${Array.from({ length: count }, () => html`
        <div class="skeleton-row" aria-hidden="true">
          <div class="skeleton-bar title"></div>
          <div class="skeleton-bar sub"></div>
        </div>
      `)}
    </div>`;
  }
}

if (!customElements.get('escurel-loading-state')) {
  customElements.define('escurel-loading-state', EscurelLoadingState);
}
