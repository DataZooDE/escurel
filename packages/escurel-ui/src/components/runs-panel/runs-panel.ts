import { LitElement, css, html, nothing, type PropertyValues } from 'lit';
import { property, state } from 'lit/decorators.js';
import '../run/run-detail';
import '../thread/thread-canvas';
import { theme } from '../../theme/theme.css';
import type { EscurelTransport } from '../../transport/types';
import type { Event as EscurelEvent, LineageNode, RunToolCall } from '../../shared/types';
import type {
  RunView,
  ThreadLayout,
  ThreadNode,
  ThreadView,
  ToolCallRow,
  TranscriptState,
} from '../../shared/protocol';

interface RecentRunEntry {
  runId: string;
  title: string;
  status: string;
  at?: string;
}

function decodeBase64Utf8(b64: string): string {
  const binary = atob(b64);
  const bytes = Uint8Array.from(binary, (c) => c.charCodeAt(0));
  return new TextDecoder('utf-8').decode(bytes);
}

function mapToolCalls(calls: readonly RunToolCall[]): ToolCallRow[] {
  return calls.map((c) => ({
    seq: c.seq,
    tool: c.tool,
    status: c.status,
    errorCode: c.error_code,
    durationMs: c.duration_ms,
    bytes: { request: c.request_bytes, response: c.response_bytes },
    at: c.at,
    ...(c.args_summary ? { argsSummary: c.args_summary } : {}),
    ...(c.result_summary ? { resultSummary: c.result_summary } : {}),
    ...(c.output ? { output: c.output } : {}),
  }));
}

function collectRecentRuns(events: readonly EscurelEvent[]): RecentRunEntry[] {
  const seen = new Set<string>();
  const out: RecentRunEntry[] = [];
  for (const e of events) {
    const rid = typeof e.run_id === 'string' && e.run_id.trim() ? e.run_id.trim() : undefined;
    if (!rid || seen.has(rid)) continue;
    seen.add(rid);
    out.push({
      runId: rid,
      title: e.title || rid,
      status: e.status || 'unknown',
      ...(e.at ? { at: e.at } : {}),
    });
  }
  return out;
}

function toRunView(
  runId: string,
  events: EscurelEvent[],
  nodes: LineageNode[],
  calls: ToolCallRow[],
  nextAfter: number | null,
): RunView {
  const started = events.find((e) => e.title === 'run-started') ?? events[0];
  const finished = events.find((e) => e.title === 'run-finished');
  const node = nodes.find((n) => n.id === runId && n.type === 'run');
  const skill = typeof node?.skill === 'string' ? node.skill : started?.label_skill;
  const nodeAt = typeof node?.at === 'string' ? node.at : undefined;
  const status = node?.state ?? finished?.status ?? started?.status ?? 'unknown';
  return {
    runId,
    skill,
    status,
    tone:
      status === 'processed'
        ? 'ok'
        : status === 'failed' || status === 'dead_letter'
          ? 'error'
          : status === 'running'
            ? 'active'
            : 'muted',
    ...(started?.at ?? nodeAt ? { startedAt: started?.at ?? nodeAt } : {}),
    ...(finished?.at ? { finishedAt: finished.at } : {}),
    attempts: [],
    plan: [],
    calls,
    nextAfter,
    coverage: 'partial',
    controls: [],
    injections: [],
  } as unknown as RunView;
}

function toThreadView(
  rootEventId: string,
  nodes: LineageNode[],
): { view: ThreadView; layout: ThreadLayout } {
  const threadNodes: ThreadNode[] = nodes.map((n) => ({
    id: n.id,
    kind: (n.type === 'run' ? 'run' : n.type === 'draft' ? 'draft' : 'event') as ThreadNode['kind'],
    title: typeof n.title === 'string' ? n.title : n.id,
    state: n.state ?? null,
    skill: typeof n.skill === 'string' ? n.skill : undefined,
    at: typeof n.at === 'string' ? n.at : null,
  })) as unknown as ThreadNode[];

  const laidOut = threadNodes.map((node, i) => ({
    nodeId: node.id,
    x: 40 + i * 240,
    y: 48,
    width: 200,
    height: 92,
  }));

  const view = {
    rootEventId,
    title: rootEventId,
    nodes: threadNodes,
    edges: [],
    truncated: false,
  } as unknown as ThreadView;

  const layout = {
    nodes: laidOut,
    edges: [],
    lanes: [],
    columns: [],
    bounds: { width: Math.max(400, laidOut.length * 240 + 80), height: 220 },
  } as unknown as ThreadLayout;

  return { view, layout };
}

export class EscurelRunsPanel extends LitElement {
  @property({ attribute: false })
  transport?: EscurelTransport;

  @property({ type: String })
  initialRunId = '';

  @state() private recentRuns: RecentRunEntry[] = [];
  @state() private runView?: RunView;
  @state() private transcript?: TranscriptState;
  @state() private threadView?: ThreadView;
  @state() private threadLayout?: ThreadLayout;
  @state() private subTab: 'detail' | 'thread' = 'detail';
  @state() private loading = false;
  @state() private discovered = false;
  @state() private error?: string;
  @state() private runIdInput = '';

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

      header.runs-header {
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

      nav.recent-runs {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
        padding: 6px 14px;
        background: var(--vscode-sideBar-background);
        border-bottom: 1px solid var(--escurel-border);
      }

      .recent-label {
        font-size: 0.85em;
        color: var(--escurel-muted);
      }

      input.run-input {
        font-family: var(--vscode-editor-font-family);
        padding: 4px 8px;
        border-radius: 6px;
        border: 1px solid var(--vscode-input-border);
        background: var(--vscode-input-background);
        color: var(--vscode-input-foreground);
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

      button[aria-pressed='true'] {
        border-color: var(--vscode-focusBorder);
        color: var(--vscode-textLink-foreground);
        font-weight: 600;
      }

      main.runs-body {
        flex: 1;
        min-height: 0;
        overflow: auto;
        padding: 10px 14px;
      }

      .error-box {
        padding: 8px 10px;
        border: 1px solid var(--vscode-errorForeground);
        color: var(--vscode-errorForeground);
        border-radius: 6px;
        margin-bottom: 10px;
      }

      .empty-state {
        padding: 28px 16px;
        text-align: center;
        color: var(--escurel-muted);
        border: 1px dashed var(--escurel-border);
        border-radius: 8px;
        margin: 12px 0;
      }

      .muted {
        color: var(--escurel-muted);
      }

      @container (max-width: 720px) {
        header.runs-header {
          padding: 8px 10px;
        }
      }
    `,
  ];

  protected override willUpdate(changed: PropertyValues): void {
    if (changed.has('initialRunId') && this.initialRunId && this.runIdInput !== this.initialRunId) {
      this.runIdInput = this.initialRunId;
    }
  }

  protected override updated(changed: PropertyValues): void {
    if (!this.transport) return;
    if (changed.has('transport') || changed.has('initialRunId')) {
      if (this.initialRunId) {
        queueMicrotask(() => void this.loadRun(this.initialRunId));
      } else if (changed.has('transport')) {
        queueMicrotask(() => void this.discoverRuns());
      }
    }
  }

  async discoverRuns(): Promise<void> {
    if (!this.transport) return;
    this.loading = true;
    this.error = undefined;
    try {
      let events: EscurelEvent[] = [];
      if (this.transport.listEvents) {
        const res = await this.transport.listEvents({ limit: 25 }).catch(() => ({
          events: [],
          has_more: false,
        }));
        events = res.events ?? [];
      }
      if (!events.length && this.transport.listInbox) {
        const inbox = await this.transport.listInbox({ limit: 25 }).catch(() => ({
          events: [],
          has_more: false,
        }));
        events = inbox.events ?? [];
      }
      this.recentRuns = collectRecentRuns(events);
      this.discovered = true;
      const newest = this.recentRuns[0]?.runId;
      if (newest) {
        this.runIdInput = newest;
        await this.loadRun(newest);
      } else {
        this.runView = undefined;
        this.threadView = undefined;
        this.threadLayout = undefined;
        this.transcript = undefined;
      }
    } catch (e) {
      this.error = e instanceof Error ? e.message : String(e);
      this.discovered = true;
    } finally {
      this.loading = false;
    }
  }

  async loadRun(runId: string): Promise<void> {
    if (!this.transport || !runId.trim()) return;
    this.loading = true;
    this.error = undefined;
    this.runIdInput = runId;
    try {
      const eventsPage = (await this.transport.listEvents?.({ run_id: runId })) ?? {
        events: [],
        has_more: false,
      };
      const rootEventId =
        eventsPage.events.find((e) => e.root_event_id)?.root_event_id ??
        eventsPage.events[0]?.event_id;
      const lineage =
        rootEventId && this.transport.listLineage
          ? await this.transport
              .listLineage({ root_event_id: rootEventId })
              .catch(() => ({ root_event_id: rootEventId, nodes: [] }))
          : { root_event_id: rootEventId ?? runId, nodes: [] };

      const callsRes = this.transport.getRunToolCalls
        ? await this.transport
            .getRunToolCalls({ run_id: runId, limit: 100 })
            .catch(() => ({ calls: [], next_after: null }))
        : { calls: [], next_after: null };
      const calls = mapToolCalls(callsRes.calls ?? []);

      this.runView = toRunView(
        runId,
        eventsPage.events,
        lineage.nodes ?? [],
        calls,
        callsRes.next_after ?? null,
      );
      if (rootEventId && (lineage.nodes ?? []).length) {
        const built = toThreadView(rootEventId, lineage.nodes);
        this.threadView = built.view;
        this.threadLayout = built.layout;
      } else {
        this.threadView = undefined;
        this.threadLayout = undefined;
      }

      if (this.transport.fetchRunTranscript) {
        try {
          const res = await this.transport.fetchRunTranscript(runId);
          if (res?.blob?.bytes_base64) {
            const decoded = decodeBase64Utf8(res.blob.bytes_base64);
            const lines = decoded.split(/\r?\n/).filter((l) => l.trim().length > 0);
            const records = lines.map((line, index) => {
              let parsed: Record<string, unknown> = {};
              try {
                parsed = JSON.parse(line) as Record<string, unknown>;
              } catch {
                parsed = { summary: line };
              }
              return {
                index,
                kind: typeof parsed.kind === 'string' ? parsed.kind : 'message',
                atMs: typeof parsed.at_ms === 'number' ? parsed.at_ms : index * 1000,
                offsetMs: index * 1000,
                summary: typeof parsed.summary === 'string' ? parsed.summary : line.slice(0, 140),
                detail: line,
              };
            });
            this.transcript = {
              status: 'ready',
              records,
              truncated: false,
              total: records.length,
            } as unknown as TranscriptState;
          } else {
            this.transcript = undefined;
          }
        } catch {
          this.transcript = undefined;
        }
      }
      this.discovered = true;
    } catch (e) {
      this.error = e instanceof Error ? e.message : String(e);
    } finally {
      this.loading = false;
    }
  }

  override render() {
    const showEmpty = !this.loading && !this.runView && this.discovered;
    return html`
      <header class="runs-header">
        <span class="title">Runs ${this.runIdInput ? `· ${this.runIdInput}` : ''}</span>
        <input
          class="run-input"
          aria-label="Run ID"
          placeholder="supplier-risk-audit"
          .value=${this.runIdInput}
          @input=${(e: Event) => {
            this.runIdInput = (e.target as HTMLInputElement).value;
          }}
        />
        <button
          type="button"
          class="primary"
          @click=${() =>
            void (this.runIdInput.trim() ? this.loadRun(this.runIdInput) : this.discoverRuns())}
        >
          Refresh
        </button>
        <button
          type="button"
          aria-pressed=${this.subTab === 'detail' ? 'true' : 'false'}
          @click=${() => {
            this.subTab = 'detail';
          }}
        >
          Detail & Transcript
        </button>
        <button
          type="button"
          aria-pressed=${this.subTab === 'thread' ? 'true' : 'false'}
          @click=${() => {
            this.subTab = 'thread';
          }}
        >
          Thread Graph
        </button>
      </header>
      ${this.recentRuns.length
        ? html`<nav class="recent-runs" aria-label="Recent runs">
            <span class="recent-label">Recent:</span>
            ${this.recentRuns.map(
              (r) => html`<button
                type="button"
                data-run-id=${r.runId}
                aria-pressed=${this.runIdInput === r.runId ? 'true' : 'false'}
                @click=${() => void this.loadRun(r.runId)}
              >
                ${r.title} (${r.status})
              </button>`,
            )}
          </nav>`
        : nothing}
      <main class="runs-body">
        ${this.error ? html`<div class="error-box">${this.error}</div>` : nothing}
        ${this.loading ? html`<div class="muted">Loading run ${this.runIdInput}…</div>` : nothing}
        ${showEmpty
          ? html`<div class="empty-state" role="status">
              No runs recorded yet. Trigger a skill or enter a run ID above.
            </div>`
          : this.subTab === 'detail'
            ? this.runView
              ? html`<escurel-run-detail
                  .view=${this.runView}
                  .transcript=${this.transcript}
                ></escurel-run-detail>`
              : nothing
            : html`<escurel-thread-canvas
                .view=${this.threadView}
                .layout=${this.threadLayout}
              ></escurel-thread-canvas>`}
      </main>
    `;
  }
}

if (!customElements.get('escurel-runs-panel')) {
  customElements.define('escurel-runs-panel', EscurelRunsPanel);
}
