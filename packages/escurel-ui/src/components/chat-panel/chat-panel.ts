import { LitElement, css, html, nothing, type PropertyValues } from 'lit';
import { property, state } from 'lit/decorators.js';
import '../chat/chat';
import { theme } from '../../theme/theme.css';
import type { EscurelTransport } from '../../transport/types';
import type { ChatMessage } from '../../shared/types';
import type { ChatRow, ChatViewState } from '../../shared/protocol';

function toChatRows(messages: ChatMessage[]): ChatRow[] {
  return messages.map((m, idx) => {
    const meta = (m.metadata ?? {}) as Record<string, unknown>;
    const runId = typeof meta.run_id === 'string' ? meta.run_id : undefined;
    if (m.role === 'assistant') {
      return {
        kind: 'assistant',
        key: m.msg_id ?? `row-${idx}`,
        text: m.content,
        ts: m.ts,
        status: 'ok',
        ...(runId ? { runId } : {}),
        drafts: [],
      };
    }
    return {
      kind: 'user',
      key: m.msg_id ?? `row-${idx}`,
      text: m.content,
      ts: m.ts,
    };
  });
}

export class EscurelChatPanel extends LitElement {
  @property({ attribute: false })
  transport?: EscurelTransport;

  @property({ type: String })
  channel = '#supply-chain';

  @property({ type: Array })
  channels: string[] = ['#supply-chain', '#ops', '#general'];

  @state() private messages: ChatMessage[] = [];
  @state() private draftText = '';
  @state() private sending = false;
  @state() private error?: string;

  static override styles = [
    theme,
    css`
      :host {
        display: flex;
        flex-direction: column;
        height: 100%;
        min-height: 0;
        container-type: inline-size;
        background: var(--vscode-editor-background);
        color: var(--vscode-foreground);
        font-family: var(--vscode-font-family);
      }

      header.chat-header {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        padding: 10px 14px;
        background: var(--vscode-sideBar-background);
        border-bottom: 1px solid var(--escurel-border);
      }

      .title {
        font-weight: 600;
        margin-right: auto;
      }

      select,
      textarea {
        font: inherit;
        color: var(--vscode-input-foreground);
        background: var(--vscode-input-background);
        border: 1px solid var(--vscode-input-border);
        border-radius: 6px;
        padding: 5px 8px;
      }

      .chat-host {
        flex: 1;
        min-height: 0;
        overflow: auto;
      }

      footer.composer {
        display: flex;
        gap: 8px;
        padding: 10px 14px;
        background: var(--vscode-sideBar-background);
        border-top: 1px solid var(--escurel-border);
      }

      footer.composer textarea {
        flex: 1;
        min-height: 44px;
        resize: vertical;
      }

      button {
        font: inherit;
        padding: 6px 12px;
        border-radius: 6px;
        border: 1px solid transparent;
        background: var(--vscode-button-background);
        color: var(--vscode-button-foreground);
        cursor: pointer;
      }

      button.secondary {
        background: var(--vscode-button-secondaryBackground);
        color: var(--vscode-button-secondaryForeground);
        border-color: var(--escurel-border);
      }

      .error-box {
        margin: 8px 14px 0;
        padding: 6px 10px;
        border: 1px solid var(--vscode-errorForeground);
        color: var(--vscode-errorForeground);
        border-radius: 6px;
      }

      @container (max-width: 680px) {
        footer.composer {
          flex-direction: column;
        }
      }
    `,
  ];

  protected override updated(changed: PropertyValues): void {
    if ((changed.has('transport') || changed.has('channel')) && this.transport) {
      void this.loadMessages();
    }
  }

  async loadMessages(): Promise<void> {
    if (!this.transport?.listMessages) return;
    this.error = undefined;
    try {
      const res = await this.transport.listMessages({
        chat_group_id: this.channel,
        limit: 100,
        direction: 'asc',
      });
      this.messages = res.messages ?? [];
    } catch (e) {
      this.error = e instanceof Error ? e.message : String(e);
    }
  }

  async sendMessage(): Promise<void> {
    const content = this.draftText.trim();
    if (!content || !this.transport?.appendMessage || this.sending) return;
    this.sending = true;
    this.error = undefined;
    try {
      await this.transport.appendMessage({
        chat_group_id: this.channel,
        role: 'user',
        content,
      });
      this.draftText = '';
      await this.loadMessages();
    } catch (e) {
      this.error = e instanceof Error ? e.message : String(e);
    } finally {
      this.sending = false;
    }
  }

  private buildChatState(): ChatViewState {
    return {
      status: 'ready',
      recent: this.channels.map((c) => ({ key: c, title: c, when: '' })),
      current: { key: this.channel, title: this.channel },
      rows: toChatRows(this.messages),
      focus: [],
      canSend: !this.sending,
    } as unknown as ChatViewState;
  }

  override render() {
    return html`
      <header class="chat-header">
        <span class="title">Governed Chat</span>
        <select
          aria-label="Channel"
          .value=${this.channel}
          @change=${(e: Event) => {
            this.channel = (e.target as HTMLSelectElement).value;
          }}
        >
          ${this.channels.map((ch) => html`<option value=${ch}>${ch}</option>`)}
        </select>
        <button
          type="button"
          class="secondary"
          @click=${() => void this.loadMessages()}
        >
          Refresh
        </button>
      </header>
      ${this.error ? html`<div class="error-box">${this.error}</div>` : nothing}
      <div class="chat-host">
        <escurel-chat .state=${this.buildChatState()}></escurel-chat>
      </div>
      <footer class="composer">
        <textarea
          aria-label="Message"
          placeholder="Ask about a supplier, forecast, or SLA…"
          .value=${this.draftText}
          @input=${(e: Event) => {
            this.draftText = (e.target as HTMLTextAreaElement).value;
          }}
        ></textarea>
        <button
          type="button"
          data-action="send-chat"
          ?disabled=${this.sending || !this.draftText.trim()}
          @click=${() => void this.sendMessage()}
        >
          ${this.sending ? 'Sending…' : 'Send'}
        </button>
      </footer>
    `;
  }
}

if (!customElements.get('escurel-chat-panel')) {
  customElements.define('escurel-chat-panel', EscurelChatPanel);
}
