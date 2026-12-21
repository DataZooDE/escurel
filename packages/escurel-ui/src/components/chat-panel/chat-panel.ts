import { LitElement, css, html, nothing, type PropertyValues } from 'lit';
import { property, state } from 'lit/decorators.js';
import '../chat/chat';
import { theme } from '../../theme/theme.css';
import type { EscurelTransport } from '../../transport/types';
import type { ChatMessage } from '../../shared/types';
import type { ChatRow, ChatViewState, ChatWebviewToHost } from '../../shared/protocol';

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

/**
 * Host wrapper around `<escurel-chat>` wired to `EscurelTransport`.
 * Reuses `<escurel-chat>`'s single header, Recent drawer, and composer (no duplicate chrome)
 * while overriding its `:host { height: 100vh }` locally so it fits any desktop/iframe container.
 */
export class EscurelChatPanel extends LitElement {
  @property({ attribute: false })
  transport?: EscurelTransport;

  @property({ type: String })
  channel = '#supply-chain';

  @property({ type: Array })
  channels: string[] = ['#supply-chain', '#ops', '#general'];

  @state() private messages: ChatMessage[] = [];
  @state() private sending = false;
  @state() private error?: string;
  private newChatCounter = 1;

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

      .error-box {
        margin: 8px 12px 0;
        padding: 6px 10px;
        border: 1px solid var(--vscode-errorForeground);
        color: var(--vscode-errorForeground);
        border-radius: 6px;
      }

      .chat-host {
        flex: 1;
        min-height: 0;
        display: flex;
        flex-direction: column;
      }

      escurel-chat {
        flex: 1;
        height: 100%;
        min-height: 0;
      }

      @container (max-width: 680px) {
        .error-box {
          margin: 6px 8px 0;
        }
      }
    `,
  ];

  protected override updated(changed: PropertyValues): void {
    if ((changed.has('transport') || changed.has('channel')) && this.transport) {
      queueMicrotask(() => void this.loadMessages());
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

  async sendMessage(text: string): Promise<void> {
    const content = text.trim();
    if (!content || !this.transport?.appendMessage || this.sending) return;
    this.sending = true;
    this.error = undefined;
    try {
      await this.transport.appendMessage({
        chat_group_id: this.channel,
        role: 'user',
        content,
      });
      await this.loadMessages();
    } catch (e) {
      this.error = e instanceof Error ? e.message : String(e);
    } finally {
      this.sending = false;
    }
  }

  private async handleChatMessage(msg: ChatWebviewToHost): Promise<void> {
    if (!msg || typeof msg !== 'object') return;
    switch (msg.type) {
      case 'send':
        await this.sendMessage(msg.text);
        return;
      case 'open-conversation':
        if (this.channels.includes(msg.key)) {
          this.channel = msg.key;
        }
        return;
      case 'new-chat': {
        const nextChannel = `#chat-${this.newChatCounter++}`;
        this.channels = [...this.channels, nextChannel];
        this.messages = [];
        this.channel = nextChannel;
        return;
      }
      case 'show-run': {
        const row = this.buildChatState().rows.find((r) => r.key === msg.key);
        if (row?.kind === 'assistant' && row.runId) {
          this.dispatchEvent(
            new CustomEvent('escurel-open-run', {
              detail: { runId: row.runId },
              bubbles: true,
              composed: true,
            }),
          );
        }
        return;
      }
      case 'open-wikilink':
        this.dispatchEvent(
          new CustomEvent('escurel-wikilink', {
            detail: msg.wikilink,
            bubbles: true,
            composed: true,
          }),
        );
        return;
      case 'review-draft':
        this.dispatchEvent(
          new CustomEvent('escurel-review-draft', {
            detail: { key: msg.key, index: msg.index },
            bubbles: true,
            composed: true,
          }),
        );
        return;
      default:
        return;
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
    };
  }

  override render() {
    return html`
      ${this.error ? html`<div class="error-box">${this.error}</div>` : nothing}
      <div class="chat-host">
        <escurel-chat
          .state=${this.buildChatState()}
          @escurel-message=${(e: CustomEvent<ChatWebviewToHost>) =>
            void this.handleChatMessage(e.detail)}
        ></escurel-chat>
      </div>
    `;
  }
}

if (!customElements.get('escurel-chat-panel')) {
  customElements.define('escurel-chat-panel', EscurelChatPanel);
}
