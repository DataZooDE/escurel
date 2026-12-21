import { LitElement, css, html, nothing, type PropertyValues } from 'lit';
import { property, state } from 'lit/decorators.js';
import '../run/run-detail';
import '../thread/thread-canvas';
import { theme } from '../../theme/theme.css';
import type { EscurelTransport } from '../../transport/types';
import type { Event as EscurelEvent, LineageNode, RunToolCall } from '../../shared/types';
import type {
  FocusGraph,
  FocusStep,
  LaidOutNode,
  NodeTarget,
  NodeTone,
  RunView,
  RunWebviewToHost,
  ThreadLayout,
  ThreadNode,
  ThreadNodeKind,
  ThreadView,
  ToolCallRow,
  TranscriptKind,
  TranscriptRecord,
  TranscriptState,
  Wire,
} from '../../shared/protocol';

interface RecentRunEntry {
  runId: string;
  title: string;
  status: string;
  at?: string;
}

const VALID_TRANSCRIPT_KINDS = new Set<TranscriptKind>([
  'tool_call',
  'tool_result',
  'message',
  'error',
  'command',
]);

function normalizeTranscriptKind(raw: unknown): TranscriptKind {
  if (typeof raw === 'string' && VALID_TRANSCRIPT_KINDS.has(raw as TranscriptKind)) {
    return raw as TranscriptKind;
  }
  return 'message';
}

function decodeBase64Utf8(b64: string): string {
  const binary = atob(b64);
  const bytes = Uint8Array.from(binary, (c) => c.charCodeAt(0));
  return new TextDecoder('utf-8').decode(bytes);
}

function parseTranscriptJsonl(raw: string): TranscriptRecord[] {
  const lines = raw.split(/\r?\n/).filter((l) => l.trim().length > 0);
  let firstAtMs: number | undefined;
  return lines.map((line, i): TranscriptRecord => {
    let parsed: Record<string, unknown> = {};
    try {
      const val = JSON.parse(line) as unknown;
      if (val && typeof val === 'object' && !Array.isArray(val)) {
        parsed = val as Record<string, unknown>;
      }
    } catch {
      return { i, kind: 'message', attempt: 1, summary: line.slice(0, 200) };
    }
    const atMs = typeof parsed.at_ms === 'number' ? parsed.at_ms : undefined;
    if (atMs !== undefined && firstAtMs === undefined) firstAtMs = atMs;
    const offsetMs =
      atMs !== undefined && firstAtMs !== undefined ? Math.max(0, atMs - firstAtMs) : undefined;
    const name =
      typeof parsed.name === 'string'
        ? parsed.name
        : typeof parsed.tool === 'string'
          ? parsed.tool
          : undefined;
    const summary =
      typeof parsed.summary === 'string'
        ? parsed.summary
        : typeof parsed.text === 'string'
          ? parsed.text
          : line.slice(0, 200);
    return {
      i,
      kind: normalizeTranscriptKind(parsed.kind),
      attempt: typeof parsed.attempt === 'number' && parsed.attempt >= 1 ? parsed.attempt : 1,
      ...(name ? { name } : {}),
      ...(typeof parsed.digest === 'string' ? { digest: parsed.digest } : {}),
      summary,
      ...(offsetMs !== undefined ? { offsetMs } : {}),
    };
  });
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

function toneForStatus(kind: ThreadNodeKind, state: string | null): NodeTone {
  if (state === 'failed' || state === 'dead_letter' || state === 'error') return 'failed';
  if (kind === 'run') return 'run';
  if (kind === 'event') return 'event';
  return 'neutral';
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
    ...(skill ? { skill } : {}),
    status,
    tone: toneForStatus('run', status),
    ...(started?.at ?? nodeAt ? { startedAt: started?.at ?? nodeAt } : {}),
    ...(finished?.at ? { finishedAt: finished.at } : {}),
    attempts: [],
    plan: [],
    calls,
    nextAfter,
    controls: [],
    injections: [],
  };
}

function nodeKindOf(type: string): ThreadNodeKind {
  if (type === 'run') return 'run';
  if (type === 'changeset') return 'changeset';
  if (type === 'draft') return 'draft';
  return 'event';
}

function nodeTargetOf(kind: ThreadNodeKind, n: LineageNode, rootEventId: string): NodeTarget {
  if (kind === 'run') return { open: 'run', runId: n.id };
  if (kind === 'draft') return { open: 'review', draftId: n.id };
  if (kind === 'changeset') return { open: 'review', changesetId: n.id };
  return { open: 'thread', rootEventId };
}

function buildThreadGraph(
  rootEventId: string,
  rawNodes: readonly LineageNode[],
): { view: ThreadView; layout: ThreadLayout; focus: FocusGraph } {
  const byId = new Map<string, LineageNode>();
  for (const n of rawNodes) byId.set(n.id, n);

  const childrenMap = new Map<string, string[]>();
  for (const n of rawNodes) {
    const parentId = n.parent && byId.has(n.parent) ? n.parent : null;
    if (parentId) {
      const list = childrenMap.get(parentId) ?? [];
      list.push(n.id);
      childrenMap.set(parentId, list);
    }
  }

  const depthMap = new Map<string, number>();
  const getDepth = (id: string, seen = new Set<string>()): number => {
    if (depthMap.has(id)) return depthMap.get(id)!;
    if (seen.has(id)) return 0;
    seen.add(id);
    const parentId = byId.get(id)?.parent;
    const d = parentId && byId.has(parentId) ? getDepth(parentId, seen) + 1 : 0;
    depthMap.set(id, d);
    return d;
  };

  const threadNodes: ThreadNode[] = rawNodes.map((n) => {
    const kind = nodeKindOf(n.type);
    const parent = n.parent && byId.has(n.parent) ? n.parent : null;
    const children = childrenMap.get(n.id) ?? [];
    const skill = typeof n.skill === 'string' ? n.skill : undefined;
    const at = typeof n.at === 'string' ? n.at : undefined;
    const title = typeof n.title === 'string' && n.title.trim() ? n.title : n.id;
    const meta: string[] = [];
    if (skill) meta.push(skill);
    if (at) meta.push(at);
    return {
      id: n.id,
      kind,
      parent,
      children,
      state: n.state ?? null,
      tone: toneForStatus(kind, n.state ?? null),
      title,
      meta,
      chips: n.state ? [{ text: n.state, tone: toneForStatus(kind, n.state) }] : [],
      target: nodeTargetOf(kind, n, rootEventId),
      collapsible: children.length > 0,
    };
  });

  const colBuckets = new Map<number, ThreadNode[]>();
  for (const node of threadNodes) {
    const col = getDepth(node.id);
    const list = colBuckets.get(col) ?? [];
    list.push(node);
    colBuckets.set(col, list);
  }

  const sortedCols = [...colBuckets.keys()].sort((a, b) => a - b);
  const colWidth = 220;
  const colGap = 48;
  const rowHeight = 96;
  const rowGap = 24;
  const padX = 32;
  const padY = 48;

  const laidOutNodes: LaidOutNode[] = [];
  const laidOutById = new Map<string, LaidOutNode>();
  const columnHeaders: { label: string; x: number }[] = [];
  let maxBottom = padY + rowHeight;

  for (const colIdx of sortedCols) {
    const bucket = colBuckets.get(colIdx) ?? [];
    const x = padX + colIdx * (colWidth + colGap);
    const label = colIdx === 0 ? 'Event' : colIdx === 1 ? 'Run' : `Step ${colIdx}`;
    columnHeaders.push({ label, x });
    bucket.forEach((node, rowIdx) => {
      const y = padY + rowIdx * (rowHeight + rowGap);
      const laid: LaidOutNode = {
        id: node.id,
        column: colIdx,
        x,
        y,
        width: colWidth,
        height: rowHeight,
        hidden: false,
      };
      laidOutNodes.push(laid);
      laidOutById.set(node.id, laid);
      if (y + rowHeight > maxBottom) maxBottom = y + rowHeight;
    });
  }

  const wires: Wire[] = [];
  for (const node of threadNodes) {
    if (!node.parent) continue;
    const from = laidOutById.get(node.parent);
    const to = laidOutById.get(node.id);
    if (!from || !to) continue;
    const x1 = from.x + from.width;
    const y1 = from.y + from.height / 2;
    const x2 = to.x;
    const y2 = to.y + to.height / 2;
    const mx = (x1 + x2) / 2;
    wires.push({
      from: from.id,
      to: to.id,
      path: `M ${x1} ${y1} C ${mx} ${y1}, ${mx} ${y2}, ${x2} ${y2}`,
      style: node.kind === 'draft' ? 'promoted' : 'solid',
    });
  }

  const steps: Record<string, FocusStep> = {};
  for (const node of threadNodes) {
    const col = getDepth(node.id);
    const bucket = colBuckets.get(col) ?? [];
    const idx = bucket.findIndex((n) => n.id === node.id);
    const step: FocusStep = {};
    if (node.parent) step.back = node.parent;
    if (node.children[0]) step.next = node.children[0];
    if (idx > 0 && bucket[idx - 1]) step.up = bucket[idx - 1]!.id;
    if (idx >= 0 && idx + 1 < bucket.length && bucket[idx + 1]) step.down = bucket[idx + 1]!.id;
    steps[node.id] = step;
  }

  const boundsWidth = Math.max(
    420,
    padX * 2 + sortedCols.length * colWidth + Math.max(0, sortedCols.length - 1) * colGap,
  );
  const first = laidOutNodes[0]?.id ?? rootEventId;

  const view: ThreadView = {
    rootEventId,
    nodes: threadNodes,
    columns: columnHeaders.map((c) => c.label),
    loadingMore: false,
  };

  const layout: ThreadLayout = {
    nodes: laidOutNodes,
    wires,
    bounds: { width: boundsWidth, height: Math.max(220, maxBottom + 32) },
    columnHeaders,
    lanes: [{ index: 0, y: padY, height: Math.max(rowHeight, maxBottom - padY) }],
  };

  return { view, layout, focus: { first, steps } };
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
  @state() private threadFocus?: FocusGraph;
  @state() private subTab: 'detail' | 'thread' = 'detail';
  @state() private loading = false;
  @state() private discovered = false;
  @state() private error?: string;
  @state() private runIdInput = '';

  private cachedTranscript: TranscriptState | undefined;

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
        min-width: 240px;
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
        display: flex;
        flex-direction: column;
      }

      escurel-thread-canvas {
        flex: 1;
        min-height: 360px;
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
        const res = await this.transport
          .listEvents({ label_skill: 'escurel:run', newest_first: true, limit: 25 })
          .catch(() => ({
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
        this.threadFocus = undefined;
        this.transcript = undefined;
        this.cachedTranscript = undefined;
      }
    } catch (e) {
      this.error = e instanceof Error ? e.message : String(e);
      this.discovered = true;
    } finally {
      this.loading = false;
    }
  }

  private async fetchTranscriptState(runId: string): Promise<TranscriptState> {
    if (!this.transport?.fetchRunTranscript) {
      return { status: 'absent', message: 'Transcripts are not exposed by this server.' };
    }
    try {
      const res = await this.transport.fetchRunTranscript(runId);
      if (res?.blob?.bytes_base64) {
        const decoded = decodeBase64Utf8(res.blob.bytes_base64);
        const records = parseTranscriptJsonl(decoded);
        return { status: 'ready', records };
      }
      return { status: 'absent', message: 'No transcript stored for this run.' };
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      if (msg.includes('transcript_absent')) {
        return { status: 'absent', message: 'No transcript stored for this run.' };
      }
      if (msg.includes('transcript_expired')) {
        return { status: 'expired', message: 'This run transcript is past its retention window.' };
      }
      if (msg.includes('run_not_found')) {
        return { status: 'not-found', message: 'Transcript unavailable for this run.' };
      }
      return { status: 'error', message: msg };
    }
  }

  async loadRun(runId: string): Promise<void> {
    if (!this.transport || !runId.trim()) return;
    this.loading = true;
    this.error = undefined;
    this.runIdInput = runId;
    this.cachedTranscript = undefined;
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
        const built = buildThreadGraph(rootEventId, lineage.nodes);
        this.threadView = built.view;
        this.threadLayout = built.layout;
        this.threadFocus = built.focus;
      } else {
        this.threadView = undefined;
        this.threadLayout = undefined;
        this.threadFocus = undefined;
      }

      const tx = await this.fetchTranscriptState(runId);
      this.cachedTranscript = tx;
      this.transcript = tx;
      this.discovered = true;
    } catch (e) {
      this.error = e instanceof Error ? e.message : String(e);
    } finally {
      this.loading = false;
    }
  }

  private async handleRunMessage(msg: RunWebviewToHost): Promise<void> {
    if (!msg || typeof msg !== 'object') return;
    switch (msg.type) {
      case 'load-transcript': {
        if (this.cachedTranscript && this.cachedTranscript.status !== 'error') {
          // Emit a fresh object reference so Lit re-renders even after run-detail set `loading`.
          this.transcript = { ...this.cachedTranscript };
        } else if (this.runIdInput.trim()) {
          const tx = await this.fetchTranscriptState(this.runIdInput.trim());
          this.cachedTranscript = tx;
          this.transcript = tx;
        } else {
          this.transcript = { status: 'absent', message: 'No run selected.' };
        }
        return;
      }
      case 'open-thread':
        this.subTab = 'thread';
        return;
      case 'refresh':
        if (this.runIdInput.trim()) await this.loadRun(this.runIdInput.trim());
        else await this.discoverRuns();
        return;
      case 'copy-run-id':
        if (this.runIdInput) await navigator.clipboard?.writeText(this.runIdInput).catch(() => undefined);
        return;
      case 'copy-trace-id':
        await navigator.clipboard?.writeText(msg.traceId).catch(() => undefined);
        return;
      default:
        return;
    }
  }

  override render() {
    const showEmpty = !this.loading && !this.runView && this.discovered;
    const hasThread = Boolean(this.threadView && this.threadLayout && this.threadFocus);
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
          data-subtab="detail"
          aria-pressed=${this.subTab === 'detail' ? 'true' : 'false'}
          @click=${() => {
            this.subTab = 'detail';
          }}
        >
          Detail & Transcript
        </button>
        <button
          type="button"
          data-subtab="thread"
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
                  @escurel-message=${(e: CustomEvent<RunWebviewToHost>) =>
                    void this.handleRunMessage(e.detail)}
                ></escurel-run-detail>`
              : nothing
            : hasThread
              ? html`<escurel-thread-canvas
                  .view=${this.threadView}
                  .layout=${this.threadLayout}
                  .focus=${this.threadFocus}
                ></escurel-thread-canvas>`
              : html`<div class="empty-state" role="status">
                  No lineage graph available for this run yet.
                </div>`}
      </main>
    `;
  }
}

if (!customElements.get('escurel-runs-panel')) {
  customElements.define('escurel-runs-panel', EscurelRunsPanel);
}
