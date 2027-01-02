import { LitElement, css, html, nothing, type PropertyValues } from 'lit';
import { property, state } from 'lit/decorators.js';
import '../run/run-detail';
import '../run/run-transcript';
import '../thread/thread-canvas';
import '../shared/trigger-dialog';
import { theme } from '../../theme/theme.css';
import {
  buildApprovalEvent,
  sendRunControlViaTransport,
  summarizeOnlineRuntimes,
  type EscurelTransport,
  type RunControlInput,
} from '../../transport/types';
import type { Event as EscurelEvent, LineageNode, Runtime, Skill } from '../../shared/types';
import {
  buildRunView,
  collectRecentRuns,
  mergeToolCallPage,
  pickRunTitle,
  type RecentRunEntry,
} from '../../shared/runModel';
import { runtimeDisplayName, userLabels } from '../../shared/routing';
export { collectRecentRuns };
import { runHeading } from '../../shared/runTitle';
import { statusWord } from '../../shared/runWording';
import { formatDateTime, formatShortDate, toIsoUtc } from '../../shared/time';
import {
  decodeBase64Utf8,
  formatTranscriptBytes,
  parseTranscriptJsonl,
} from '../../shared/transcript';
import { pageSkill, pageSlug } from '../../shared/pageId';
import { emphasisOf, needsYouOf } from '../../shared/nodeStyle';
import { chipWords } from '../../shared/chipWords';
import { EscurelRpcError, errorText } from '../../transport/errors';
import { describeOutcome } from '../../shared/controlResult';
import { steerOffer, steerReply, type SteerReply } from '../../shared/steer';
import type {
  FocusGraph,
  FocusStep,
  LaidOutNode,
  NodeTarget,
  NodeTone,
  RunControl,
  RunView,
  RunWebviewToHost,
  ThreadLayout,
  ThreadNode,
  ThreadNodeKind,
  ThreadView,
  ThreadWebviewToHost,
  TranscriptState,
  Wire,
} from '../../shared/protocol';

function shortRunId(runId: string): string {
  return runId.length > 6 ? runId.slice(-6) : runId;
}

function toneForStatus(kind: ThreadNodeKind, state: string | null): NodeTone {
  if (state === 'failed' || state === 'dead_letter' || state === 'error') return 'failed';
  if (kind === 'run') return 'run';
  if (kind === 'event') return 'event';
  return 'neutral';
}

function controlsForStatus(status: string): RunControl[] {
  switch (status.trim().toLowerCase()) {
    case 'running':
      return [{ action: 'cancel', label: 'Cancel run', hint: 'Stops the run. Work already done is kept.', enabled: true }];
    case 'planned':
      return [{ action: 'approve', label: 'Approve plan', hint: 'Runs the plan the agent wrote.', enabled: true }];
    case 'failed':
      return [{ action: 'retry', label: 'Retry', hint: 'Starts a new run. This attempt stays in history.', enabled: true }];
    case 'dead_letter':
      return [
        { action: 'retry', label: 'Retry', hint: 'Starts a new run. This attempt stays in history.', enabled: true },
        { action: 'requeue', label: 'Requeue', hint: 'Puts the original event back in the queue.', enabled: true },
      ];
    case 'cancelled':
      return [{ action: 'retry', label: 'Retry', hint: 'Starts a new run. This attempt stays in history.', enabled: true }];
    default:
      return [];
  }
}

function manualHarness(events: readonly EscurelEvent[]): string | undefined {
  for (const e of events) {
    const manual = e.provenance?.manual as { harness?: unknown } | undefined;
    if (typeof manual?.harness === 'string' && manual.harness.trim()) return manual.harness.trim();
  }
  return undefined;
}

function skillFromEventsAndNode(
  node: LineageNode | undefined,
  events: readonly EscurelEvent[],
): string | undefined {
  if (typeof node?.skill === 'string' && node.skill.trim() && !node.skill.startsWith('escurel:')) {
    return node.skill.trim();
  }
  for (const e of events) {
    const runner = e.provenance?.runner as { skill?: unknown } | undefined;
    if (typeof runner?.skill === 'string' && runner.skill.trim() && !runner.skill.startsWith('escurel:')) {
      return runner.skill.trim();
    }
  }
  for (const e of events) {
    if (e.label_skill && !e.label_skill.startsWith('escurel:')) {
      return e.label_skill;
    }
  }
  return undefined;
}

function findApprovedPlans(
  rawNodes: readonly LineageNode[],
): Map<string, { approvalEventId: string; executingRunId?: string }> {
  const byId = new Map<string, LineageNode>();
  for (const n of rawNodes) byId.set(n.id, n);
  const out = new Map<string, { approvalEventId: string; executingRunId?: string }>();
  for (const n of rawNodes) {
    if (n.type !== 'event') continue;
    const planId =
      typeof n.approved_plan_run_id === 'string' && n.approved_plan_run_id.trim()
        ? n.approved_plan_run_id.trim()
        : undefined;
    if (!planId) continue;
    const execRun = rawNodes.find(
      (r) => r.type === 'run' && (r.parent === n.id || r.approved_plan_run_id === planId),
    );
    out.set(planId, {
      approvalEventId: n.id,
      ...(execRun ? { executingRunId: execRun.id } : {}),
    });
  }
  for (const n of rawNodes) {
    if (n.type !== 'run') continue;
    const planId =
      typeof n.approved_plan_run_id === 'string' && n.approved_plan_run_id.trim()
        ? n.approved_plan_run_id.trim()
        : undefined;
    if (!planId) continue;
    const existing = out.get(planId);
    if (!existing) {
      out.set(planId, { approvalEventId: n.parent ?? '', executingRunId: n.id });
    } else if (!existing.executingRunId) {
      existing.executingRunId = n.id;
    }
  }
  return out;
}

/** The shared run projection, plus what only this panel knows: its controls and who can be steered. */
function toRunView(
  runId: string,
  events: EscurelEvent[],
  nodes: LineageNode[],
  runtimes: readonly Runtime[] = [],
): RunView {
  const node = nodes.find((n) => n.id === runId && n.type === 'run');
  const base = buildRunView(node, events);
  const approvedPlans = findApprovedPlans(nodes);
  const isApproved = base.status.trim().toLowerCase() === 'planned' && approvedPlans.has(runId);
  const skill = skillFromEventsAndNode(node, events);
  const harness = base.harness ?? manualHarness(events);
  const matchedRuntime = base.runnerId
    ? runtimes.find((r) => r.runner_id === base.runnerId)
    : undefined;
  const runnerDisplayName = matchedRuntime ? runtimeDisplayName(matchedRuntime) : undefined;
  const online = summarizeOnlineRuntimes(runtimes);
  const steer = steerOffer({
    status: base.status,
    harness,
    heldBy: online.harnesses.length ? { harnesses: online.harnesses } : undefined,
  });
  const startedAt =
    base.startedAt ??
    toIsoUtc(events.find((e) => e.title === 'run-started')?.at) ??
    toIsoUtc(node?.at) ??
    base.attempts[0]?.startedAt;
  const finishedAt =
    base.finishedAt ?? toIsoUtc(events.find((e) => e.title === 'run-finished')?.at);
  return {
    ...base,
    runId,
    ...(skill ? { skill } : {}),
    ...(harness ? { harness } : {}),
    ...(runnerDisplayName ? { runnerDisplayName } : {}),
    ...(startedAt ? { startedAt } : {}),
    ...(finishedAt ? { finishedAt } : {}),
    controls: isApproved ? [] : controlsForStatus(base.status),
    ...(steer ? { steer } : {}),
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

const KIND_WORDS: Record<ThreadNodeKind, string> = {
  event: 'Event',
  run: 'Run',
  changeset: 'Changeset',
  draft: 'Draft',
};

function nodeTitle(
  kind: ThreadNodeKind,
  n: LineageNode,
  skill: string | undefined,
  pageId: string | undefined,
): string {
  if (typeof n.title === 'string' && n.title.trim()) return n.title;
  if (kind === 'run') return `${skill ?? 'Run'} · ${shortRunId(n.id)}`;
  if (pageId) return pageSlug(pageId);
  return kind === 'event' ? n.id : `${KIND_WORDS[kind]} · ${shortRunId(n.id)}`;
}

export function buildThreadGraph(
  rootEventId: string,
  rawNodes: readonly LineageNode[],
  collapsed: ReadonlySet<string> = new Set(),
): { view: ThreadView; layout: ThreadLayout; focus: FocusGraph } {
  const approvedPlans = findApprovedPlans(rawNodes);
  const baseById = new Map<string, LineageNode>();
  for (const n of rawNodes) baseById.set(n.id, n);

  // Collect draft target_page_ids per owning run (direct or via changeset) so we only synthesize
  // a direct-applied page node when the run produced a page with no draft node representing it.
  const draftTargetsByRun = new Map<string, Set<string>>();
  for (const n of rawNodes) {
    if (n.type !== 'draft') continue;
    const target = [n.target_page_id, n.produced_instance].find(
      (p): p is string => typeof p === 'string' && p.trim() !== '',
    );
    if (!target) continue;
    let ownerRun: string | undefined;
    if (typeof n.run_id === 'string' && n.run_id.trim()) {
      ownerRun = n.run_id.trim();
    } else if (n.parent) {
      const p = baseById.get(n.parent);
      if (p?.type === 'run') ownerRun = p.id;
      else if (p?.type === 'changeset') {
        if (typeof p.run_id === 'string' && p.run_id.trim()) ownerRun = p.run_id.trim();
        else if (p.parent && baseById.get(p.parent)?.type === 'run') ownerRun = p.parent;
      }
    }
    if (ownerRun) {
      const set = draftTargetsByRun.get(ownerRun) ?? new Set<string>();
      set.add(target);
      draftTargetsByRun.set(ownerRun, set);
    }
  }

  const allNodes: LineageNode[] = [...rawNodes];
  for (const n of rawNodes) {
    if (n.type !== 'run') continue;
    if ((n.state ?? '').toLowerCase() !== 'processed') continue;
    const produced =
      typeof n.produced_instance === 'string' && n.produced_instance.trim()
        ? n.produced_instance.trim()
        : undefined;
    if (!produced) continue;
    if (draftTargetsByRun.get(n.id)?.has(produced)) continue;
    allNodes.push({
      id: `page:${n.id}:${produced}`,
      type: 'draft',
      parent: n.id,
      state: 'promoted',
      title: pageSlug(produced),
      skill: pageSkill(produced),
      target_page_id: produced,
      produced_instance: produced,
      _synthetic_page: true,
    });
  }

  const byId = new Map<string, LineageNode>();
  for (const n of allNodes) byId.set(n.id, n);

  const childrenMap = new Map<string, string[]>();
  for (const n of allNodes) {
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

  const isHidden = (id: string): boolean => {
    const seen = new Set<string>([id]);
    let parent = byId.get(id)?.parent;
    while (parent && byId.has(parent) && !seen.has(parent)) {
      if (collapsed.has(parent)) return true;
      seen.add(parent);
      parent = byId.get(parent)?.parent;
    }
    return false;
  };

  const isActiveOrTerminalRun = (id: string): string | undefined => {
    const child = byId.get(id);
    if (!child) return undefined;
    if (nodeKindOf(child.type) === 'run') {
      const st = (child.state ?? '').toLowerCase();
      if (st === 'running') return 'claimed';
      if (
        approvedPlans.has(id) ||
        ['processed', 'done', 'succeeded', 'failed', 'dead_letter', 'cancelled', 'approved'].includes(st)
      ) {
        return 'processed';
      }
      return undefined;
    }
    return undefined;
  };
  const descendantRunState = (eventId: string, seen = new Set<string>()): string | undefined => {
    if (seen.has(eventId)) return undefined;
    seen.add(eventId);
    const kids = childrenMap.get(eventId) ?? [];
    for (const kid of kids) {
      const direct = isActiveOrTerminalRun(kid);
      if (direct === 'processed') return 'processed';
      const nested = descendantRunState(kid, seen);
      if (nested === 'processed') return 'processed';
      if (direct === 'claimed' || nested === 'claimed') return 'claimed';
    }
    return undefined;
  };

  const threadNodes: ThreadNode[] = allNodes.map((n) => {
    const kind = nodeKindOf(n.type);
    const parent = n.parent && byId.has(n.parent) ? n.parent : null;
    const children = childrenMap.get(n.id) ?? [];
    const syntheticPage = n._synthetic_page === true;
    const pageId = [n.produced_instance, n.instance_page_id, n.target_page_id].find(
      (p): p is string => typeof p === 'string' && p.trim() !== '',
    );
    const skill =
      typeof n.skill === 'string' && n.skill.trim()
        ? n.skill.trim()
        : typeof n.label_skill === 'string' && n.label_skill.trim()
          ? n.label_skill.trim()
          : pageId && kind === 'draft'
            ? pageSkill(pageId)
            : undefined;
    const title = nodeTitle(kind, n, skill, pageId);
    const meta: string[] = [];
    if (syntheticPage) {
      meta.push('Applied directly');
    } else {
      if (skill && !title.startsWith(skill)) meta.push(skill);
      const at = formatDateTime(n.at ?? n.started_at ?? n.created_at);
      if (at) meta.push(at);
    }
    let effectiveState = n.state ?? null;
    if (kind === 'run' && (effectiveState ?? '').toLowerCase() === 'planned' && approvedPlans.has(n.id)) {
      effectiveState = 'approved';
    } else if (
      kind === 'event' &&
      (!effectiveState || ['inbox', 'waiting', 'queued'].includes(effectiveState.toLowerCase()))
    ) {
      const settled = descendantRunState(n.id);
      if (settled === 'processed') effectiveState = 'processed';
      else if (settled === 'claimed') effectiveState = 'claimed';
    }
    const inChangeset = parent !== null && byId.get(parent)?.type === 'changeset';
    const needs = needsYouOf(kind, effectiveState, inChangeset);
    const emphasis = needs
      ? 'needs-you'
      : syntheticPage
        ? 'normal'
        : emphasisOf(kind, effectiveState);

    const draftChildren = children
      .map((id) => byId.get(id))
      .filter((c): c is LineageNode => c?.type === 'draft');
    const changesetDraftCount =
      typeof n.drafts === 'number' ? n.drafts : draftChildren.length;
    const changeset =
      kind === 'changeset'
        ? {
            ...(typeof n.author === 'string' && n.author.trim() ? { author: n.author.trim() } : {}),
            ...(draftChildren[0]?.created_at && typeof draftChildren[0].created_at === 'string'
              ? { at: draftChildren[0].created_at }
              : {}),
            drafts: draftChildren.map((d) => ({
              id: d.id,
              title:
                pageSlug(typeof d.target_page_id === 'string' ? d.target_page_id : '') ||
                shortRunId(d.id),
            })),
          }
        : undefined;
    const gate =
      kind === 'changeset' && effectiveState === 'open'
        ? { drafts: changesetDraftCount, changesetId: n.id }
        : kind === 'draft' && effectiveState === 'open' && !inChangeset && !n.changeset_id
          ? { drafts: 1, draftId: n.id }
          : undefined;
    const target: NodeTarget =
      kind === 'draft' && effectiveState === 'promoted' && pageId
        ? { open: 'page', pageId }
        : nodeTargetOf(kind, n, rootEventId);
    const subtitle = syntheticPage
      ? 'applied'
      : kind === 'run'
        ? n.manual_mode === 'plan'
          ? 'plan run'
          : 'run'
        : kind === 'event' && n.approved_plan_run_id
          ? 'approval'
          : undefined;

    return {
      id: n.id,
      kind,
      parent,
      children,
      state: effectiveState,
      tone: toneForStatus(kind, effectiveState),
      title,
      ...(subtitle ? { subtitle } : {}),
      meta,
      ...(skill ? { skill } : {}),
      ...(pageId ? { pageId } : {}),
      ...(kind === 'run' ? { runId: n.id } : {}),
      ...(needs ? { needsYou: needs } : {}),
      emphasis,
      ...(changeset ? { changeset } : {}),
      ...(gate ? { gate } : {}),
      chips: effectiveState
        ? [{ text: effectiveState, tone: toneForStatus(kind, effectiveState) }]
        : [],
      target,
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
  const colWidth = 240;
  const colGap = 48;
  const rowGap = 22;
  const padX = 32;
  const padY = 48;
  const heightFor = (node: ThreadNode): number => {
    if (node.needsYou) return 172;
    if (node.emphasis === 'compact') return 64;
    return 132;
  };

  const laidOutNodes: LaidOutNode[] = [];
  const laidOutById = new Map<string, LaidOutNode>();
  const columnHeaders: { label: string; x: number }[] = [];
  let maxBottom = padY + 132;

  for (const colIdx of sortedCols) {
    const bucket = colBuckets.get(colIdx) ?? [];
    const x = padX + colIdx * (colWidth + colGap);
    const label = [
      ...new Set(
        bucket.map((n) => {
          if (n.kind !== 'draft') return KIND_WORDS[n.kind];
          return byId.get(n.id)?._synthetic_page === true ? 'Page' : 'Draft';
        }),
      ),
    ].join(' / ');
    if (bucket.some((n) => !isHidden(n.id))) columnHeaders.push({ label, x });
    let cursorY = padY;
    bucket.forEach((node) => {
      const hidden = isHidden(node.id);
      const height = heightFor(node);
      const y = cursorY;
      if (!hidden) cursorY += height + rowGap;
      const laid: LaidOutNode = {
        id: node.id,
        column: colIdx,
        x,
        y,
        width: colWidth,
        height,
        hidden,
      };
      laidOutNodes.push(laid);
      laidOutById.set(node.id, laid);
      if (!hidden && y + height > maxBottom) maxBottom = y + height;
    });
  }

  const wires: Wire[] = [];
  for (const node of threadNodes) {
    if (!node.parent) continue;
    const from = laidOutById.get(node.parent);
    const to = laidOutById.get(node.id);
    if (!from || !to || to.hidden) continue;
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
    if (node.children[0] && !collapsed.has(node.id)) step.next = node.children[0];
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
    bounds: { width: boundsWidth, height: Math.max(240, maxBottom + 32) },
    columnHeaders,
    lanes: [{ index: 0, y: padY, height: Math.max(96, maxBottom - padY) }],
  };

  return { view, layout, focus: { first, steps } };
}

export class EscurelRunsPanel extends LitElement {
  @property({ attribute: false })
  transport?: EscurelTransport;

  @property({ type: String })
  initialRunId = '';

  @property({ type: Boolean })
  hideHeader = false;

  @property({ type: Boolean })
  pushActive = false;

  @state() private recentRuns: RecentRunEntry[] = [];
  @state() private runFilter = '';
  @state() private runnerPaused = false;
  @state() private runView?: RunView;
  @state() private transcript?: TranscriptState;
  @state() private threadView?: ThreadView;
  @state() private threadLayout?: ThreadLayout;
  @state() private threadFocus?: FocusGraph;
  @state() private subTab: 'detail' | 'log' | 'thread' = 'detail';
  @state() private loading = false;
  @state() private discovered = false;
  @state() private error?: string;
  @state() private runIdInput = '';
  @state() private rootEventId?: string;
  @state() private runPageId?: string;
  @state() private runtimes: Runtime[] = [];
  @state() private skills: Skill[] = [];
  @state() private controlBanner?: { tone: 'ok' | 'warn' | 'error'; text: string; newRunId?: string };
  @state() private steerReplyState?: SteerReply;
  @state() private triggerOpen = false;
  @state() private runnerActionPending = false;
  @state() private selectedThreadNodeId = '';
  @state() private approving = false;
  @state() private approvedPlanInfo?: { approvalEventId: string; executingRunId?: string };

  private cachedTranscript: TranscriptState | undefined;
  private loadGeneration = 0;
  private refreshing = false;
  private pendingPushRefresh = false;
  private lineage?: { rootEventId: string; nodes: LineageNode[] };
  private collapsed = new Set<string>();
  private livePollTimer?: ReturnType<typeof setInterval>;
  private livePollStartedAt = 0;
  private lastLiveSignature = '';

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
        padding: 12px 20px;
        display: flex;
        flex-direction: column;
      }

      .runs-detail-measure {
        width: 100%;
        max-width: 980px;
        margin-inline: auto;
        box-sizing: border-box;
        display: flex;
        flex-direction: column;
      }

      .runs-detail-measure escurel-run-detail {
        padding: 12px 0 40px;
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

      .runner-bar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        padding: 7px 14px;
        background: var(--vscode-editor-background);
        border-bottom: 1px solid var(--escurel-border);
        font-size: 0.88em;
      }

      .runner-bar .spacer {
        margin-right: auto;
      }

      .toolbar-segmented {
        display: inline-flex;
        border: 1px solid var(--escurel-border);
        border-radius: 6px;
        overflow: hidden;
      }

      .toolbar-segmented button {
        border: none;
        border-radius: 0;
        padding: 4px 10px;
        background: transparent;
        color: var(--escurel-muted);
      }

      .toolbar-segmented button + button {
        border-left: 1px solid var(--escurel-border);
      }

      .toolbar-segmented button[aria-pressed='true'] {
        background: var(--vscode-editor-background);
        color: var(--vscode-foreground);
        font-weight: 600;
      }

      .subtab-count {
        margin-left: 5px;
        font-size: 0.85em;
        color: var(--escurel-muted);
        font-variant-numeric: tabular-nums;
      }

      .run-log-strip {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px 12px;
        padding: 9px 12px;
        margin-bottom: 10px;
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        background: var(--vscode-sideBar-background);
        font-size: 0.9em;
      }

      .run-log-strip-info {
        display: flex;
        flex-wrap: wrap;
        align-items: baseline;
        gap: 6px 10px;
        margin-right: auto;
      }

      .run-log-strip-title {
        font-weight: 600;
      }

      .run-log-strip-meta {
        color: var(--escurel-muted);
        font-size: 0.92em;
        font-variant-numeric: tabular-nums;
      }

      .run-log-strip-actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
      }

      .log-pane-header {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px 12px;
        padding: 10px 14px;
        margin-bottom: 12px;
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        background: var(--vscode-sideBar-background);
      }

      .log-pane-heading {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        margin-right: auto;
      }

      .log-pane-heading h2 {
        margin: 0;
        font-size: 1.05em;
        font-weight: 600;
      }

      .log-pane-actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
      }

      details.runner-info {
        position: relative;
      }

      details.runner-info > summary {
        list-style: none;
        cursor: pointer;
      }

      details.runner-info > summary::-webkit-details-marker {
        display: none;
      }

      .runner-popover {
        position: absolute;
        top: calc(100% + 6px);
        left: 0;
        z-index: 30;
        min-width: 280px;
        max-width: 360px;
        padding: 10px 12px;
        border-radius: 8px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-editor-background);
        box-shadow: 0 8px 24px rgba(15, 23, 42, 0.14);
        display: flex;
        flex-direction: column;
        gap: 10px;
      }

      .runner-popover-entry {
        display: flex;
        flex-direction: column;
        gap: 4px;
        padding-top: 8px;
        border-top: 1px solid var(--escurel-border);
      }

      .runner-popover-entry:first-child {
        padding-top: 0;
        border-top: none;
      }

      .runner-popover-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 6px;
      }

      .runner-popover-name {
        font-weight: 600;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }

      .runner-popover-slots {
        font-size: 0.85em;
        color: var(--escurel-muted);
        font-variant-numeric: tabular-nums;
        white-space: nowrap;
      }

      .runner-popover-defaults {
        font-size: 0.85em;
        color: var(--escurel-muted);
      }

      .runner-popover-harnesses {
        display: flex;
        flex-wrap: wrap;
        gap: 4px;
      }

      .runner-tag {
        display: inline-flex;
        align-items: center;
        padding: 1px 6px;
        border-radius: 999px;
        font-size: 0.78em;
        border: 1px solid var(--escurel-border);
        color: var(--escurel-muted);
        background: var(--vscode-sideBar-background);
      }

      .runner-tag.exclusive {
        color: var(--vscode-charts-orange, var(--vscode-editorWarning-foreground));
        border-color: color-mix(in srgb, currentColor 35%, transparent);
        background: color-mix(in srgb, currentColor 10%, transparent);
        font-weight: 600;
      }

      .run-list-empty {
        padding: 6px 4px;
        font-size: 0.86em;
      }

      .runs-layout {
        flex: 1;
        min-height: 0;
        display: grid;
        grid-template-columns: 270px minmax(0, 1fr);
      }

      .runs-sidebar {
        border-right: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background);
        padding: 10px;
        display: flex;
        flex-direction: column;
        gap: 8px;
        overflow: auto;
        min-width: 0;
      }

      .runs-sidebar .run-input {
        width: 100%;
        min-width: 0;
        box-sizing: border-box;
        font-family: var(--vscode-font-family);
      }

      .run-list {
        display: flex;
        flex-direction: column;
        gap: 4px;
      }

      .run-list-item {
        width: 100%;
        text-align: left;
        display: flex;
        flex-direction: column;
        gap: 2px;
        padding: 7px 9px;
        border-radius: 6px;
        border: 1px solid transparent;
        background: transparent;
      }

      .run-list-item:hover {
        background: var(--vscode-list-hoverBackground, #F1F5F9);
      }

      .run-list-item[aria-pressed='true'] {
        background: var(--vscode-editor-inactiveSelectionBackground, #E2E8F0);
        border-color: var(--escurel-border);
        color: var(--vscode-foreground);
      }

      .run-list-item-top {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 6px;
        width: 100%;
      }

      .run-list-title {
        font-weight: 600;
        font-size: 0.9em;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }

      .run-list-meta {
        font-size: 0.78em;
        color: var(--escurel-muted);
      }

      .lineage-strip {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
        padding: 8px 12px;
        margin-bottom: 10px;
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        background: var(--vscode-sideBar-background);
        font-size: 0.86em;
      }

      .lineage-strip-label {
        font-weight: 600;
        color: var(--escurel-muted);
        margin-right: 4px;
      }

      .lineage-node {
        display: inline-flex;
        align-items: center;
        gap: 5px;
        padding: 2px 8px;
        border-radius: 999px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-editor-background);
        color: inherit;
        font: inherit;
        font-size: 0.94em;
        cursor: pointer;
      }

      .lineage-node:hover {
        border-color: var(--vscode-focusBorder);
      }

      .lineage-node strong {
        font-weight: 600;
      }

      .lineage-node.done,
      .lineage-node.processed,
      .lineage-node.approved,
      .lineage-node.promoted {
        border-color: color-mix(in srgb, var(--vscode-charts-green) 45%, transparent);
      }

      .lineage-node.failed,
      .lineage-node.dead_letter {
        border-color: color-mix(in srgb, var(--vscode-errorForeground) 45%, transparent);
      }

      .thread-pane {
        flex: 1;
        min-height: 0;
        display: flex;
        flex-direction: column;
      }

      .thread-action-bar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        padding: 8px 12px;
        margin-top: 8px;
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        background: var(--vscode-sideBar-background);
        font-size: 0.88em;
      }

      .thread-action-bar .spacer {
        margin-right: auto;
      }

      .thread-action-kind {
        text-transform: uppercase;
        letter-spacing: 0.05em;
        font-size: 0.78em;
        font-weight: 600;
        color: var(--escurel-muted);
      }

      @container (max-width: 760px) {
        .runs-layout {
          grid-template-columns: 1fr;
        }
        .runs-sidebar {
          border-right: none;
          border-bottom: 1px solid var(--escurel-border);
          max-height: 180px;
        }
      }

      .badge {
        display: inline-flex;
        align-items: center;
        padding: 2px 8px;
        border-radius: 999px;
        font-size: 0.84em;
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

      .control-banner {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        padding: 8px 10px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border);
        margin-bottom: 10px;
        font-size: 0.9em;
      }

      .control-banner.ok {
        color: var(--vscode-charts-green);
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
      }

      .control-banner.warn {
        color: var(--vscode-charts-orange, var(--vscode-editorWarning-foreground));
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
      }

      .control-banner.error {
        color: var(--vscode-errorForeground);
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
      }

      .link-btn {
        background: none;
        border: none;
        padding: 0;
        color: var(--vscode-textLink-foreground);
        text-decoration: underline;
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

  override disconnectedCallback(): void {
    this.stopLivePolling();
    super.disconnectedCallback();
  }

  private stopLivePolling(): void {
    if (this.livePollTimer !== undefined) {
      clearInterval(this.livePollTimer);
      this.livePollTimer = undefined;
    }
    this.livePollStartedAt = 0;
  }

  private shouldPollLive(): boolean {
    const nodes = this.lineage?.nodes ?? [];
    const hasInFlight =
      this.runView?.status === 'running' ||
      nodes.some((n) => n.type === 'run' && n.state === 'running');
    if (hasInFlight) return true;
    return Boolean(
      this.approvedPlanInfo &&
        (!this.approvedPlanInfo.executingRunId ||
          nodes.some(
            (n) => n.id === this.approvedPlanInfo?.executingRunId && n.state === 'running',
          )),
    );
  }

  private ensureLivePolling(shouldPoll: boolean): void {
    if (!shouldPoll || this.pushActive) {
      this.stopLivePolling();
      return;
    }
    if (this.livePollTimer !== undefined) return;
    this.livePollStartedAt = Date.now();
    this.livePollTimer = setInterval(() => {
      if (this.pushActive || Date.now() - this.livePollStartedAt > 120_000) {
        this.stopLivePolling();
        return;
      }
      void this.refreshLive();
    }, 2500);
  }

  private async fetchFullLineage(
    rootEventId: string,
  ): Promise<{ root_event_id: string; nodes: LineageNode[] }> {
    if (!this.transport?.listLineage) {
      return { root_event_id: rootEventId, nodes: [] };
    }
    const merged = new Map<string, LineageNode>();
    let cursor: string | undefined;
    for (let pageIdx = 0; pageIdx < 20; pageIdx += 1) {
      const page = await this.transport
        .listLineage({ root_event_id: rootEventId, ...(cursor ? { cursor } : {}) })
        .catch(() => null);
      if (!page) break;
      for (const node of page.nodes ?? []) {
        const prev = merged.get(node.id);
        if (!prev) {
          merged.set(node.id, { ...node });
        } else {
          const defined = Object.fromEntries(
            Object.entries(node).filter(([, v]) => v !== null && v !== undefined),
          );
          merged.set(node.id, { ...prev, ...defined });
        }
      }
      if (!page.next_cursor || page.next_cursor === cursor) break;
      cursor = page.next_cursor;
    }
    return { root_event_id: rootEventId, nodes: [...merged.values()] };
  }

  private emitCountsChangedIfSettled(nodes: readonly LineageNode[]): void {
    const sig = nodes
      .map((n) => `${n.id}:${n.state ?? ''}`)
      .sort()
      .join('|');
    if (this.lastLiveSignature && sig !== this.lastLiveSignature) {
      this.dispatchEvent(
        new CustomEvent('escurel-counts-changed', {
          detail: {},
          bubbles: true,
          composed: true,
        }),
      );
    }
    this.lastLiveSignature = sig;
  }

  protected override willUpdate(changed: PropertyValues): void {
    if (changed.has('initialRunId') && this.initialRunId && this.runIdInput !== this.initialRunId) {
      this.runIdInput = this.initialRunId;
    }
  }

  protected override updated(changed: PropertyValues): void {
    if (changed.has('pushActive')) {
      if (this.pushActive) {
        this.stopLivePolling();
      } else {
        this.ensureLivePolling(this.shouldPollLive());
      }
    }
    if (!this.transport) return;
    if (changed.has('transport') || changed.has('initialRunId')) {
      if (this.initialRunId) {
        queueMicrotask(() => void this.loadRun(this.initialRunId));
      } else if (changed.has('transport')) {
        queueMicrotask(() => void this.discoverRuns());
      }
    }
  }

  /** Host push hook: refresh immediately when the server pushes a run/lineage event. */
  notifyPushEvent(_event?: {
    kind?: string;
    event_id?: string;
    label_skill?: string;
    instance_page_id?: string | null;
    run_id?: string | null;
    workspace?: string | null;
  }): void {
    if (!this.transport) return;
    if (this.loading || this.refreshing) {
      this.pendingPushRefresh = true;
      return;
    }
    void this.refreshLive();
  }

  /** Shows an error the host reported (an MCP tool result with `isError`). */
  reportError(message: string): void {
    this.error = message;
  }

  private async fetchRecentEvents(): Promise<EscurelEvent[]> {
    const empty = { events: [] as EscurelEvent[], has_more: false };
    const runs = this.transport?.listEvents
      ? await this.transport
          .listEvents({ label_skill: 'escurel:run', newest_first: true, limit: 25 })
          .catch(() => empty)
      : empty;
    if (runs.events?.length || !this.transport?.listInbox) return runs.events ?? [];
    const inbox = await this.transport.listInbox({ limit: 25 }).catch(() => empty);
    return inbox.events ?? [];
  }

  /**
   * A live change on the server: updates the recent runs and the run being read, in place. It never
   * selects another run, so the reader keeps their run, scroll position, tab and unsent message.
   */
  async refreshLive(): Promise<void> {
    if (!this.transport || this.loading || this.refreshing) return;
    const current = this.runView?.runId;
    if (!current) {
      if (this.recentRuns.length === 0 && !this.runIdInput.trim()) await this.discoverRuns();
      return;
    }
    this.refreshing = true;
    try {
      const events = await this.fetchRecentEvents();
      if (events.length) this.recentRuns = collectRecentRuns(events);
      await this.loadRun(current, { inPlace: true });
    } finally {
      this.refreshing = false;
      if (this.pendingPushRefresh) {
        this.pendingPushRefresh = false;
        queueMicrotask(() => void this.refreshLive());
      }
    }
  }

  async discoverRuns(): Promise<void> {
    if (!this.transport) return;
    this.loading = true;
    this.error = undefined;
    try {
      const [rtRes, skillsRes] = await Promise.all([
        this.transport.listRuntimes
          ? this.transport.listRuntimes().catch(() => ({ runtimes: [] }))
          : Promise.resolve({ runtimes: [] }),
        this.transport.listSkills().catch(() => [] as Skill[]),
      ]);
      this.runtimes = rtRes.runtimes ?? [];
      this.skills = skillsRes;
      this.recentRuns = collectRecentRuns(await this.fetchRecentEvents());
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
      if (this.pendingPushRefresh && !this.refreshing) {
        this.pendingPushRefresh = false;
        queueMicrotask(() => void this.refreshLive());
      }
    }
  }

  private async fetchTranscriptState(runId: string, runStatus?: string): Promise<TranscriptState> {
    if (!this.transport?.fetchRunTranscript) {
      return { status: 'absent', message: 'Transcripts are not exposed by this server.' };
    }
    const isRunning = runStatus?.trim().toLowerCase() === 'running';
    try {
      const res = await this.transport.fetchRunTranscript(runId);
      if (res?.blob?.bytes_base64) {
        const decoded = decodeBase64Utf8(res.blob.bytes_base64);
        const records = parseTranscriptJsonl(decoded);
        return {
          status: 'ready',
          records,
          raw: decoded,
          ...(typeof res.blob.size === 'number' ? { bytes: res.blob.size } : {}),
        };
      }
      if (isRunning) {
        return { status: 'pending', message: 'The transcript is stored when the run finishes.' };
      }
      return { status: 'absent', message: 'No transcript stored for this run.' };
    } catch (e) {
      const msg = errorText(e);
      const code = (e instanceof EscurelRpcError ? e.code : undefined) ?? msg;
      if (code.includes('transcript_absent')) {
        return isRunning
          ? { status: 'pending', message: 'The transcript is stored when the run finishes.' }
          : { status: 'absent', message: 'No transcript stored for this run.' };
      }
      if (code.includes('transcript_expired')) {
        return { status: 'expired', message: 'This run transcript is past its retention window.' };
      }
      if (code.includes('run_not_found')) {
        return isRunning
          ? { status: 'pending', message: 'The transcript is stored when the run finishes.' }
          : { status: 'not-found', message: 'Transcript unavailable for this run.' };
      }
      return { status: 'error', message: msg };
    }
  }

  private async retryTranscript(): Promise<void> {
    const runId = this.runView?.runId || this.runIdInput.trim();
    if (!runId) return;
    const gen = this.loadGeneration;
    this.cachedTranscript = undefined;
    this.transcript = { status: 'loading' };
    const tx = await this.fetchTranscriptState(runId, this.runView?.status);
    if (gen !== this.loadGeneration) return;
    this.cachedTranscript = tx;
    this.transcript = tx;
  }

  async loadRun(runId: string, options: { inPlace?: boolean } = {}): Promise<void> {
    const trimmed = runId.trim();
    if (!this.transport || !trimmed) return;
    const inPlace = options.inPlace === true;
    // An update in place never cancels a load the reader asked for; a new load cancels both.
    const gen = inPlace ? this.loadGeneration : ++this.loadGeneration;
    if (!inPlace) {
      this.loading = true;
      this.error = undefined;
      this.runIdInput = trimmed;
      this.cachedTranscript = undefined;
      // Immediately clear prior run state so Thread Graph and Detail never display a stale run while fetching.
      this.runView = undefined;
      this.threadView = undefined;
      this.threadLayout = undefined;
      this.threadFocus = undefined;
      this.transcript = undefined;
      this.rootEventId = undefined;
      this.runPageId = undefined;
      this.lineage = undefined;
      this.collapsed = new Set();
      this.steerReplyState = undefined;
      this.selectedThreadNodeId = '';
      this.approvedPlanInfo = undefined;
    }
    try {
      const [eventsPage, rtRes] = await Promise.all([
        this.transport.listEvents?.({ run_id: trimmed }) ??
          Promise.resolve({ events: [], has_more: false }),
        this.transport.listRuntimes
          ? this.transport.listRuntimes().catch(() => ({ runtimes: this.runtimes }))
          : Promise.resolve({ runtimes: this.runtimes }),
      ]);
      if (gen !== this.loadGeneration) return;
      this.runtimes = rtRes.runtimes ?? this.runtimes;
      const rootEventId =
        eventsPage.events.find((e) => e.root_event_id)?.root_event_id ??
        eventsPage.events[0]?.event_id;
      this.rootEventId = rootEventId;
      const startedEv = eventsPage.events.find((e) => e.title === 'run-started') ?? eventsPage.events[0];
      this.runPageId =
        startedEv?.instance_page_id ??
        eventsPage.events.find((e) => e.instance_page_id)?.instance_page_id ??
        undefined;
      const lineage = rootEventId
        ? await this.fetchFullLineage(rootEventId)
        : { root_event_id: trimmed, nodes: [] };
      if (gen !== this.loadGeneration) return;

      const callsRes = this.transport.getRunToolCalls
        ? await this.transport
            .getRunToolCalls({ run_id: trimmed, limit: 100 })
            .catch(() => ({ run_id: trimmed, calls: [], next_after: null }))
        : { run_id: trimmed, calls: [], next_after: null };
      if (gen !== this.loadGeneration) return;

      const projected = toRunView(trimmed, eventsPage.events, lineage.nodes ?? [], this.runtimes);
      const shown = inPlace ? this.runView : undefined;
      const nextRunView = mergeToolCallPage(
        shown ? { ...projected, calls: shown.calls, nextAfter: shown.nextAfter } : projected,
        callsRes,
      );
      this.runView = nextRunView;
      const lineageNodes = lineage.nodes ?? [];
      this.approvedPlanInfo = findApprovedPlans(lineageNodes).get(trimmed);
      this.lineage =
        rootEventId && lineageNodes.length ? { rootEventId, nodes: lineageNodes } : undefined;
      this.layoutThread();
      this.emitCountsChangedIfSettled(lineageNodes);
      const hasInFlight =
        nextRunView.status === 'running' ||
        lineageNodes.some((n) => n.type === 'run' && n.state === 'running');
      if (hasInFlight) {
        this.ensureLivePolling(true);
      } else if (
        this.approvedPlanInfo &&
        (!this.approvedPlanInfo.executingRunId ||
          lineageNodes.some((n) => n.id === this.approvedPlanInfo?.executingRunId && n.state === 'running'))
      ) {
        this.ensureLivePolling(true);
      } else if (inPlace) {
        this.ensureLivePolling(false);
      }

      // Enrich matching Recent pill with resolved skill/root title and real run status.
      const resolvedTitle = pickRunTitle(eventsPage.events, trimmed);
      const pillTitle =
        resolvedTitle !== 'Run' ? resolvedTitle : (nextRunView.skill ?? resolvedTitle);
      const pillStatus =
        this.approvedPlanInfo && nextRunView.status.trim().toLowerCase() === 'planned'
          ? 'approved'
          : statusWord(nextRunView.status);
      this.recentRuns = this.recentRuns.map((r) =>
        r.runId === trimmed
          ? { ...r, title: pillTitle, status: pillStatus }
          : r,
      );

      if (inPlace && this.cachedTranscript?.status === 'ready' && nextRunView.status !== 'running') return;
      const tx = await this.fetchTranscriptState(trimmed, nextRunView.status);
      if (gen !== this.loadGeneration) return;
      this.cachedTranscript = tx;
      this.transcript = tx;
      this.discovered = true;
    } catch (e) {
      // A failed update in place leaves what the reader has on screen; the next one tries again.
      if (gen !== this.loadGeneration || inPlace) return;
      this.error = errorText(e);
    } finally {
      if (gen === this.loadGeneration) {
        this.loading = false;
        if (!inPlace && this.pendingPushRefresh && !this.refreshing) {
          this.pendingPushRefresh = false;
          queueMicrotask(() => void this.refreshLive());
        }
      }
    }
  }

  private layoutThread(): void {
    const built = this.lineage
      ? buildThreadGraph(this.lineage.rootEventId, this.lineage.nodes, this.collapsed)
      : undefined;
    this.threadView = built?.view;
    this.threadLayout = built?.layout;
    this.threadFocus = built?.focus;
  }

  /**
   * Asks the host to open something. A host that can do it calls `preventDefault()`; when none does,
   * the panel names the thing instead of leaving a dead button.
   */
  private askHost(name: string, detail: Record<string, string>, what: string): void {
    const unhandled = this.dispatchEvent(
      new CustomEvent(name, { detail, bubbles: true, composed: true, cancelable: true }),
    );
    if (unhandled)
      this.controlBanner = { tone: 'warn', text: `This view cannot open it here. ${what}` };
  }

  private openPage(pageId: string | undefined): void {
    if (pageId) this.askHost('escurel-open-page', { pageId }, `Page: ${pageId}`);
  }

  private openDraft(draftId: string): void {
    this.askHost('escurel-review-draft', { draftId }, `Draft: ${draftId}`);
  }

  private viewSkill(skill: string | undefined): void {
    if (skill) this.askHost('escurel-view-skill', { skill }, `Skill: ${skill}`);
  }

  private openRunnerLog(runId?: string): void {
    const id = (runId ?? this.runView?.runId ?? this.runIdInput).trim();
    if (!id) return;
    this.askHost('escurel-open-runner-log', { runId: id }, `Local runner.log for run ${id}`);
  }

  private async loadMoreCalls(after: number): Promise<void> {
    const run = this.runView;
    if (!run || !this.transport?.getRunToolCalls) return;
    const gen = this.loadGeneration;
    try {
      const page = await this.transport.getRunToolCalls({ run_id: run.runId, limit: 100, after });
      if (gen === this.loadGeneration && this.runView) this.runView = mergeToolCallPage(this.runView, page);
    } catch (err) {
      if (gen !== this.loadGeneration || !this.runView) return;
      this.controlBanner = { tone: 'error', text: `Could not load more steps: ${errorText(err)}` };
      // A new reference is what re-enables the button.
      this.runView = { ...this.runView };
    }
  }

  private async handleThreadMessage(msg: ThreadWebviewToHost): Promise<void> {
    const node = 'nodeId' in msg ? this.threadView?.nodes.find((n) => n.id === msg.nodeId) : undefined;
    switch (msg.type) {
      case 'toggle-collapse':
        if (!this.collapsed.delete(msg.nodeId)) this.collapsed.add(msg.nodeId);
        this.layoutThread();
        return;
      case 'expand-all':
        this.collapsed.clear();
        this.layoutThread();
        return;
      case 'open-node':
        if (!node) return;
        if (node.target.open === 'run') await this.showRun(node.target.runId);
        else if (node.target.open === 'page' && node.target.pageId) this.openPage(node.target.pageId);
        else if (node.target.open === 'review' && node.target.draftId) this.openDraft(node.target.draftId);
        else this.openPage(node.pageId);
        return;
      case 'select-node':
        this.selectedThreadNodeId = msg.nodeId;
        return;
      case 'open-link':
        if (msg.link === 'skill') this.viewSkill(node?.skill);
        else if (msg.link === 'page') this.openPage(node?.pageId);
        else if (msg.link === 'run' && node?.runId) await this.showRun(node.runId);
        else if (msg.link === 'review' && node?.kind === 'draft') this.openDraft(node.id);
        return;
      case 'view-skill':
        this.viewSkill(msg.skill);
        return;
      case 'open-wikilink':
        this.askHost('escurel-wikilink', { wikilink: msg.wikilink }, `Link: ${msg.wikilink}`);
        return;
      case 'start-skill':
        this.triggerOpen = true;
        return;
      case 'promote':
      case 'discard':
        // Deciding a change belongs to the review view, where its content can be read first.
        if (msg.draftId) this.openDraft(msg.draftId);
        return;
      case 'run-control':
        if (msg.runId)
          await this.handleRunMessage({ type: 'run-control', action: msg.action, runId: msg.runId });
        return;
      case 'refresh':
        await this.refreshLive();
        return;
      case 'ready':
        return;
      default:
        msg satisfies never;
    }
  }

  private async showRun(runId: string): Promise<void> {
    this.subTab = 'detail';
    if (this.runView?.runId !== runId) await this.loadRun(runId);
  }

  private async dispatchControl(req: RunControlInput) {
    if (!this.transport) return { kind: 'refused' as const, message: 'No transport connected.' };
    if (this.transport.sendRunControl) {
      return this.transport.sendRunControl(req);
    }
    return sendRunControlViaTransport(this.transport, req);
  }

  private async runTenantControl(action: 'pause' | 'resume'): Promise<void> {
    if (this.runnerActionPending) return;
    this.runnerActionPending = true;
    this.controlBanner = undefined;
    try {
      const outcome = await this.dispatchControl({ action });
      if (outcome.kind === 'refused') {
        this.controlBanner = { tone: 'error', text: outcome.message };
      } else if (outcome.kind === 'result') {
        this.runnerPaused = action === 'pause';
        this.controlBanner = { tone: 'ok', text: describeOutcome(outcome.result) };
      } else if (outcome.kind === 'timeout') {
        this.runnerPaused = action === 'pause';
        this.controlBanner = {
          tone: 'warn',
          text: outcome.lookupFailed
            ? 'Control sent, but the answer could not be read.'
            : 'Control sent. Waiting for runner to act.',
        };
      }
    } finally {
      this.runnerActionPending = false;
    }
  }

  private async handleRunMessage(msg: RunWebviewToHost): Promise<void> {
    if (!msg || typeof msg !== 'object') return;
    switch (msg.type) {
      case 'load-transcript': {
        if (this.cachedTranscript?.status === 'ready') {
          // Emit a fresh object reference so Lit re-renders even after run-detail set `loading`.
          this.transcript = { ...this.cachedTranscript };
        } else if (this.runIdInput.trim()) {
          const tx = await this.fetchTranscriptState(this.runIdInput.trim(), this.runView?.status);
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
      case 'open-page':
        this.openPage(msg.pageId);
        return;
      case 'open-produced':
        this.openPage(this.runView?.producedPageId);
        return;
      case 'open-output': {
        const output = this.runView?.calls.find((c) => c.seq === msg.seq)?.output;
        if (output?.draftId) this.openDraft(output.draftId);
        else this.openPage(output?.branch ? output.basePageId : output?.pageId);
        return;
      }
      case 'view-skill':
        this.viewSkill(msg.skill);
        return;
      case 'propose-skill-improvement': {
        const skill = this.runView?.skill;
        if (skill)
          this.askHost('escurel-propose-skill-improvement', { skill, runId: this.runView!.runId }, `Skill: ${skill}`);
        return;
      }
      case 'load-more-calls':
        await this.loadMoreCalls(msg.after);
        return;
      case 'ready':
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
      case 'steer': {
        const runId = this.runView?.runId ?? this.runIdInput.trim();
        if (!runId) return;
        const outcome = await this.dispatchControl({ action: 'inject', runId, text: msg.text });
        const reply = steerReply(outcome);
        this.steerReplyState = reply;
        this.controlBanner = {
          tone: reply.sent ? 'ok' : 'error',
          text: reply.message,
        };
        return;
      }
      case 'run-control': {
        const runId = msg.runId || this.runView?.runId || this.runIdInput.trim();
        if (msg.action === 'approve') {
          if (this.approving) return;
          if (!this.transport?.captureEvent) {
            this.controlBanner = {
              tone: 'error',
              text: 'This transport does not support approving plans.',
            };
            return;
          }
          const skill = this.runView?.skill;
          if (!skill || skill.startsWith('escurel:')) {
            this.controlBanner = {
              tone: 'error',
              text: 'Cannot approve plan: skill name is unavailable for this run.',
            };
            return;
          }
          if (!runId) {
            this.controlBanner = {
              tone: 'error',
              text: 'Cannot approve plan: run id is unavailable.',
            };
            return;
          }
          this.approving = true;
          try {
            const rootNode = this.lineage?.nodes.find((n) => n.id === this.rootEventId);
            const planRunNode = this.lineage?.nodes.find((n) => n.id === runId);
            const triggerEventId =
              (typeof planRunNode?.parent === 'string' && planRunNode.parent.trim()
                ? planRunNode.parent.trim()
                : undefined) ?? this.rootEventId;
            let origTitle =
              typeof rootNode?.title === 'string' && rootNode.title.trim()
                ? rootNode.title.trim()
                : '';
            let origBody = '';
            let origPageId: string | undefined;
            let origHarness: string | undefined;
            let origModel: string | undefined;
            let origThinking: 'low' | 'medium' | 'high' | 'max' | undefined;
            let origRunnerId: string | undefined;
            let origRequiresHarness: string | undefined;
            let origRequiresLabels: string[] | undefined;
            if (triggerEventId && this.transport.listEvents) {
              const origRes = await this.transport
                .listEvents({ event_id: triggerEventId })
                .catch(() => ({ events: [] as EscurelEvent[], has_more: false }));
              const origEv = origRes.events[0];
              if (origEv) {
                if (origEv.title?.trim()) origTitle = origEv.title.trim();
                if (origEv.body?.trim()) origBody = origEv.body.trim();
                if (origEv.instance_page_id?.trim()) origPageId = origEv.instance_page_id.trim();
                const origManual =
                  origEv.provenance?.manual && typeof origEv.provenance.manual === 'object'
                    ? (origEv.provenance.manual as Record<string, unknown>)
                    : undefined;
                const origRequires =
                  origEv.provenance?.requires && typeof origEv.provenance.requires === 'object'
                    ? (origEv.provenance.requires as Record<string, unknown>)
                    : undefined;
                const trimStr = (v: unknown): string | undefined =>
                  typeof v === 'string' && v.trim() ? v.trim() : undefined;
                origHarness = trimStr(origManual?.harness);
                origModel = trimStr(origManual?.model);
                const rawThinking = trimStr(origManual?.thinking)?.toLowerCase();
                if (
                  rawThinking === 'low' ||
                  rawThinking === 'medium' ||
                  rawThinking === 'high' ||
                  rawThinking === 'max'
                ) {
                  origThinking = rawThinking;
                }
                origRequiresHarness = trimStr(origRequires?.harness);
                if (Array.isArray(origRequires?.labels)) {
                  const labels = origRequires.labels
                    .map((item) => trimStr(item))
                    .filter((item): item is string => Boolean(item));
                  if (labels.length > 0) origRequiresLabels = labels;
                }
                if (!origRequiresLabels?.some((l) => l.startsWith('runner:'))) {
                  origRunnerId = trimStr(origManual?.runner_id) ?? trimStr(origManual?.runner);
                }
              }
            }
            const targetPageId =
              this.runView?.targetPageId ||
              this.runPageId ||
              origPageId ||
              (typeof rootNode?.instance_page_id === 'string' ? rootNode.instance_page_id : undefined);
            const approvalTitle = origTitle
              ? origTitle.startsWith('Approve:')
                ? origTitle
                : `Approve: ${origTitle}`
              : undefined;
            const resolvedHarness = origHarness || origRequiresHarness || this.runView?.harness;
            const payload = buildApprovalEvent({
              skill,
              ...(targetPageId ? { pageId: targetPageId } : {}),
              planRunId: runId,
              ...(resolvedHarness ? { harness: resolvedHarness } : {}),
              ...(origModel ? { model: origModel } : {}),
              ...(origThinking ? { thinking: origThinking } : {}),
              ...(origRunnerId ? { runnerId: origRunnerId } : {}),
              ...(origRequiresLabels ? { requiresLabels: origRequiresLabels } : {}),
              ...(origRequiresHarness ? { requiresHarness: origRequiresHarness } : {}),
              ...(approvalTitle ? { title: approvalTitle } : {}),
              ...(origBody ? { body: origBody } : {}),
            });
            const res = await this.transport.captureEvent(payload);
            this.controlBanner = {
              tone: 'ok',
              text: `Plan approved; queued event ${res.event_id}.`,
              ...(res.run_id ? { newRunId: res.run_id } : {}),
            };
            const recentEvents = await this.fetchRecentEvents();
            if (recentEvents.length) this.recentRuns = collectRecentRuns(recentEvents);
            if (this.runIdInput.trim()) await this.loadRun(this.runIdInput.trim(), { inPlace: true });
            this.ensureLivePolling(true);
            this.dispatchEvent(
              new CustomEvent('escurel-run-triggered', {
                bubbles: true,
                composed: true,
                detail: { source: 'runs-approve', eventId: res.event_id, runId: res.run_id },
              }),
            );
            this.dispatchEvent(
              new CustomEvent('escurel-counts-changed', {
                detail: {},
                bubbles: true,
                composed: true,
              }),
            );
          } catch (err) {
            this.controlBanner = {
              tone: 'error',
              text: err instanceof Error ? err.message : String(err),
            };
          } finally {
            this.approving = false;
          }
          return;
        }
        let req: RunControlInput | undefined;
        if (msg.action === 'cancel' && runId) {
          req = { action: 'cancel', runId };
        } else if (msg.action === 'retry' && runId) {
          req = { action: 'retry', runId };
        } else if (msg.action === 'requeue') {
          const eventId = this.rootEventId;
          if (!eventId) {
            this.controlBanner = {
              tone: 'error',
              text: 'Cannot requeue: root event ID is unavailable for this run.',
            };
            return;
          }
          req = { action: 'requeue', eventId };
        }
        if (!req) return;
        const outcome = await this.dispatchControl(req);
        if (outcome.kind === 'refused') {
          this.controlBanner = { tone: 'error', text: outcome.message };
        } else if (outcome.kind === 'result') {
          this.controlBanner = {
            tone: outcome.result.outcome === 'refused' ? 'error' : 'ok',
            text: describeOutcome(outcome.result),
            ...(outcome.result.newRunId ? { newRunId: outcome.result.newRunId } : {}),
          };
          if (outcome.result.outcome !== 'refused' && (req.action === 'retry' || req.action === 'requeue')) {
            this.dispatchEvent(
              new CustomEvent('escurel-run-triggered', {
                bubbles: true,
                composed: true,
                detail: { source: `runs-${req.action}`, runId: outcome.result.newRunId },
              }),
            );
          }
          if (this.runIdInput.trim()) await this.loadRun(this.runIdInput.trim());
        } else if (outcome.kind === 'timeout') {
          this.controlBanner = {
            tone: 'warn',
            text: outcome.lookupFailed
              ? 'Request sent, but the answer could not be read.'
              : 'Request sent. The runner acts on it as it polls.',
          };
        }
        return;
      }
      default:
        msg satisfies never;
    }
  }

  private renderThreadSelectionBar() {
    const node = this.threadView?.nodes.find((n) => n.id === this.selectedThreadNodeId);
    if (!node) return nothing;
    const chip = node.chips[0] ? chipWords(node.chips[0].text).text : '';
    return html`<div class="thread-action-bar" role="region" aria-label="Selected node actions">
      <span class="thread-action-kind">${node.subtitle || node.kind}</span>
      <strong>${node.title}</strong>
      ${chip ? html`<span class="badge">${chip}</span>` : nothing}
      <span class="spacer"></span>
      ${node.target.open === 'run'
        ? html`<button
            type="button"
            class="primary"
            @click=${() => void this.showRun(node.target.open === 'run' ? node.target.runId : node.id)}
          >
            Open Run
          </button>`
        : nothing}
      ${node.pageId
        ? html`<button
            type="button"
            class=${node.target.open === 'page' ? 'primary' : ''}
            @click=${() => this.openPage(node.pageId)}
          >
            Open Document
          </button>`
        : nothing}
      ${node.target.open === 'review' && node.target.draftId
        ? html`<button
            type="button"
            class="primary"
            @click=${() =>
              node.target.open === 'review' && node.target.draftId
                ? this.openDraft(node.target.draftId)
                : undefined}
          >
            Review Draft
          </button>`
        : nothing}
      ${node.needsYou?.reason === 'approve-plan'
        ? html`<button
            type="button"
            class="primary"
            @click=${() =>
              void this.handleRunMessage({ type: 'run-control', action: 'approve', runId: node.id })}
          >
            Approve Plan
          </button>`
        : nothing}
      ${node.skill
        ? html`<button type="button" @click=${() => this.viewSkill(node.skill)}>View Skill</button>`
        : nothing}
    </div>`;
  }

  private transcriptMetaSummary(): { count?: number; text: string } {
    const ready = this.transcript?.status === 'ready' ? this.transcript : undefined;
    const meta = this.runView?.transcript;
    const count = ready ? ready.records.length : meta?.records;
    const bytes = ready?.bytes ?? meta?.bytes;
    if (count !== undefined && count > 0) {
      const parts = [`${count} ${count === 1 ? 'record' : 'records'}`];
      if (bytes !== undefined && bytes > 0) parts.push(formatTranscriptBytes(bytes));
      return { count, text: parts.join(' · ') };
    }
    if (!this.transcript || this.transcript.status === 'loading') {
      return { text: 'Loading transcript…' };
    }
    if (this.transcript.status === 'pending') {
      return { text: 'Stored when run finishes' };
    }
    if (this.transcript.status === 'ready') {
      return { count: 0, text: '0 records' };
    }
    return { text: 'No stored transcript' };
  }

  private renderRunLogStrip() {
    const run = this.runView;
    if (!run) return nothing;
    const summary = this.transcriptMetaSummary();
    return html`<div class="run-log-strip" role="region" aria-label="Run log and transcript">
      <div class="run-log-strip-info">
        <span class="run-log-strip-title">Log &amp; Transcript</span>
        <span class="run-log-strip-meta">${summary.text}</span>
      </div>
      <div class="run-log-strip-actions">
        <button
          type="button"
          data-action="open-transcript"
          @click=${() => {
            this.subTab = 'log';
          }}
        >
          View Log &amp; Transcript
        </button>
        <button
          type="button"
          data-action="open-runner-log"
          @click=${() => this.openRunnerLog(run.runId)}
        >
          Open local runner.log
        </button>
      </div>
    </div>`;
  }

  private renderLogPane() {
    const run = this.runView;
    if (!run) return nothing;
    const summary = this.transcriptMetaSummary();
    const statusTone =
      run.status === 'failed' || run.status === 'dead_letter'
        ? 'bad'
        : run.status === 'processed' || run.status === 'planned'
          ? 'ok'
          : 'accent';
    return html`<div class="runs-detail-measure">
      <div class="log-pane-header">
        <div class="log-pane-heading">
          <h2>${runHeading(run).title}</h2>
          <span class=${`badge ${statusTone}`}>${statusWord(run.status)}</span>
          <span class="run-log-strip-meta">${summary.text}</span>
        </div>
        <div class="log-pane-actions">
          <button
            type="button"
            data-action="refresh-transcript"
            @click=${() => void this.retryTranscript()}
          >
            Refresh
          </button>
          <button
            type="button"
            data-action="open-runner-log"
            @click=${() => this.openRunnerLog(run.runId)}
          >
            Open local runner.log
          </button>
        </div>
      </div>
      <escurel-run-transcript
        .state=${this.transcript}
        .runId=${run.runId}
        .showLocalLogAction=${true}
        @escurel-transcript-retry=${() => void this.retryTranscript()}
        @escurel-open-runner-log=${(e: CustomEvent<{ runId?: string }>) => {
          e.stopPropagation();
          this.openRunnerLog(e.detail?.runId ?? run.runId);
        }}
      ></escurel-run-transcript>
    </div>`;
  }

  private renderInlineLineageStrip() {
    const all = this.threadView?.nodes ?? [];
    if (!all.length) return nothing;
    const tooMany = all.length > 5;
    const shown = tooMany
      ? [all[0]!, ...all.filter((n) => n.id === this.runView?.runId && n.id !== all[0]!.id && n.id !== all.at(-1)!.id), all.at(-1)!]
      : all;
    return html`<div class="lineage-strip" aria-label="Lineage">
      <span class="lineage-strip-label">Lineage:</span>
      ${shown.map(
        (n, idx) => html`
          ${idx > 0 ? html`<span class="muted" aria-hidden="true">→</span>` : nothing}
          <button
            type="button"
            class=${`lineage-node ${n.state ?? ''}`}
            @click=${() => void this.handleThreadMessage({ type: 'open-node', nodeId: n.id })}
          >
            <strong>${n.title}</strong>
            ${n.chips[0] ? html`<span class="muted">${chipWords(n.chips[0].text).text}</span>` : nothing}
          </button>
        `,
      )}
      ${tooMany
        ? html`<button
            type="button"
            class="link-btn"
            @click=${() => {
              this.subTab = 'thread';
            }}
          >
            View full graph (${all.length} nodes) →
          </button>`
        : nothing}
    </div>`;
  }

  override render() {
    const showEmpty = !this.loading && !this.runView && this.discovered;
    const hasThread = Boolean(this.threadView && this.threadLayout && this.threadFocus);
    const summary = summarizeOnlineRuntimes(this.runtimes);
    const hasOnline = summary.onlineCount > 0;
    const q = this.runFilter.trim().toLowerCase();
    const filteredRuns = q
      ? this.recentRuns.filter(
          (r) =>
            r.title.toLowerCase().includes(q) ||
            r.runId.toLowerCase().includes(q) ||
            r.status.toLowerCase().includes(q),
        )
      : this.recentRuns;
    const runsBusy = this.loading || this.runnerActionPending || this.approving;
    const runsBusyLabel = this.approving
      ? 'Approving plan…'
      : this.runnerActionPending
        ? this.runnerPaused
          ? 'Resuming runner…'
          : 'Pausing runner…'
        : `Loading run ${this.runIdInput || ''}…`.trim();
    return html`
      ${runsBusy
        ? html`<div class="escurel-progress-bar" role="progressbar" aria-label=${runsBusyLabel}></div>`
        : nothing}
      ${this.hideHeader
        ? nothing
        : html`<header class="runs-header">
            <span class="title">Runs &amp; Harnesses</span>
            <button
              type="button"
              @click=${() =>
                void (this.runIdInput.trim() ? this.loadRun(this.runIdInput) : this.discoverRuns())}
            >
              Refresh
            </button>
          </header>`}
      <section class="runner-bar" aria-label="Runner toolbar">
        <details class="runner-info">
          <summary class=${`badge ${hasOnline ? 'ok' : 'warn'}`}>
            ${hasOnline
              ? `${summary.onlineCount} runner${summary.onlineCount === 1 ? '' : 's'} online (${summary.liveRuns}/${summary.maxConcurrent || '∞'}) ▾`
              : 'No runner online ▾'}
          </summary>
          <div class="runner-popover">
            ${summary.onlineRunners.length
              ? summary.onlineRunners.map((r) => {
                  const name = runtimeDisplayName(r);
                  const defHarness = r.default_harness ?? r.harnesses.find((h) => h.available !== false)?.name;
                  const defModel = defHarness
                    ? r.harnesses.find((h) => h.name === defHarness)?.default_model
                    : undefined;
                  const defaultsLine = [defHarness, defModel, r.default_thinking]
                    .map((x) => x?.trim())
                    .filter(Boolean)
                    .join(' · ');
                  const labels = userLabels(r.labels);
                  const availHarnesses = (r.harnesses ?? []).filter((h) => h.available !== false);
                  return html`<div class="runner-popover-entry">
                    <div class="runner-popover-head">
                      <span class="runner-popover-name" title=${r.runner_id}>${name}</span>
                      <span class="runner-popover-slots"
                        >${r.live_runs}/${r.max_concurrent || '∞'}</span
                      >
                    </div>
                    ${defaultsLine
                      ? html`<div class="runner-popover-defaults">${defaultsLine}</div>`
                      : nothing}
                    <div class="runner-popover-harnesses">
                      ${r.exclusive
                        ? html`<span class="runner-tag exclusive">exclusive</span>`
                        : nothing}
                      ${availHarnesses.map((h) => html`<span class="badge accent">${h.name}</span>`)}
                      ${labels.map((lbl) => html`<span class="runner-tag">${lbl}</span>`)}
                    </div>
                  </div>`;
                })
              : html`<span class="muted">No active local or external runner connected.</span>`}
          </div>
        </details>
        ${hasOnline
          ? html`<button
              type="button"
              data-action=${this.runnerPaused ? 'resume-runner' : 'pause-runner'}
              ?disabled=${this.runnerActionPending}
              @click=${() => void this.runTenantControl(this.runnerPaused ? 'resume' : 'pause')}
            >
              ${this.runnerActionPending
                ? html`<span class="escurel-spinner" aria-hidden="true"></span>${this.runnerPaused ? 'Resuming…' : 'Pausing…'}`
                : this.runnerPaused
                  ? 'Resume Runner'
                  : 'Pause Runner'}
            </button>`
          : html`<button
              type="button"
              data-action="start-runner"
              @click=${() =>
                this.dispatchEvent(
                  new CustomEvent('escurel-start-runner', { bubbles: true, composed: true }),
                )}
            >
              Start Local Runner
            </button>`}
        <span class="spacer"></span>
        <div class="toolbar-segmented" role="group" aria-label="Run view mode">
          <button
            type="button"
            data-subtab="detail"
            aria-pressed=${this.subTab === 'detail' ? 'true' : 'false'}
            @click=${() => {
              this.subTab = 'detail';
            }}
          >
            Detail
          </button>
          <button
            type="button"
            data-subtab="log"
            aria-pressed=${this.subTab === 'log' ? 'true' : 'false'}
            @click=${() => {
              this.subTab = 'log';
              const target = this.runIdInput.trim();
              if (target && target !== this.runView?.runId && !this.loading) {
                void this.loadRun(target);
              }
            }}
          >
            Log &amp; Transcript${(() => {
              const count = this.transcriptMetaSummary().count;
              return count && count > 0
                ? html`<span class="subtab-count">${count}</span>`
                : nothing;
            })()}
          </button>
          <button
            type="button"
            data-subtab="thread"
            aria-pressed=${this.subTab === 'thread' ? 'true' : 'false'}
            @click=${() => {
              this.subTab = 'thread';
              const target = this.runIdInput.trim();
              if (target && target !== this.runView?.runId && !this.loading) {
                void this.loadRun(target);
              }
            }}
          >
            Thread Graph
          </button>
        </div>
        <button
          type="button"
          class="primary"
          data-action="trigger-run"
          @click=${() => {
            this.triggerOpen = true;
          }}
        >
          + Run Skill
        </button>
      </section>
      <div class="runs-layout">
        <aside class="runs-sidebar" aria-label="Runs list">
          <input
            class="run-input"
            aria-label="Filter runs or paste Run ID"
            placeholder="Filter runs or paste ID…"
            .value=${this.runFilter}
            @input=${(e: Event) => {
              this.runFilter = (e.target as HTMLInputElement).value;
            }}
            @keydown=${(e: KeyboardEvent) => {
              if (e.key === 'Enter' && this.runFilter.trim()) {
                void this.loadRun(this.runFilter.trim());
              }
            }}
          />
          <div class="run-list">
            ${filteredRuns.map(
              (r) => html`<button
                type="button"
                class="run-list-item"
                data-run-id=${r.runId}
                title=${r.runId}
                aria-pressed=${this.runIdInput === r.runId ? 'true' : 'false'}
                @click=${() => void this.loadRun(r.runId)}
              >
                <span class="run-list-item-top">
                  <span class="run-list-title">${r.title}</span>
                  <span class="badge">${r.status}</span>
                </span>
                <span class="run-list-meta" title=${r.at ? formatDateTime(r.at) : r.runId}>${r.at ? formatShortDate(r.at) : r.shortId}</span>
              </button>`,
            )}
            ${!filteredRuns.length && !this.loading
              ? html`<span class="muted run-list-empty">
                  ${this.runFilter.trim()
                    ? 'Press Enter to load this Run ID.'
                    : 'No runs recorded yet.'}
                </span>`
              : nothing}
          </div>
        </aside>
        <main class="runs-body">
          ${this.controlBanner || this.error || this.loading
            ? html`<div class="runs-detail-measure">
                ${this.controlBanner
                  ? html`<div class=${`control-banner ${this.controlBanner.tone}`} role="status">
                      <span>${this.controlBanner.text}</span>
                      ${this.controlBanner.newRunId
                        ? html`<button
                            type="button"
                            class="link-btn"
                            @click=${() => void this.loadRun(this.controlBanner!.newRunId!)}
                          >
                            Open ${this.controlBanner.newRunId} →
                          </button>`
                        : nothing}
                      <button
                        type="button"
                        class="link-btn"
                        aria-label="Dismiss message"
                        @click=${() => {
                          this.controlBanner = undefined;
                        }}
                      >
                        ×
                      </button>
                    </div>`
                  : nothing}
                ${this.error ? html`<div class="error-box">${this.error}</div>` : nothing}
                ${this.loading ? html`<div class="muted">Loading run ${this.runIdInput}…</div>` : nothing}
              </div>`
            : nothing}
          ${showEmpty
            ? html`<div class="runs-detail-measure">
                <div class="empty-state" role="status">
                  No runs recorded yet. Click + Run Skill or paste a Run ID on the left.
                </div>
              </div>`
            : this.subTab === 'detail'
              ? this.runView
                ? html`<div class="runs-detail-measure">
                    ${this.approvedPlanInfo && this.runView.status.trim().toLowerCase() === 'planned'
                      ? html`<div class="control-banner ok" role="status">
                          <span>This plan was approved.</span>
                          ${this.approvedPlanInfo.executingRunId
                            ? html`<button
                                type="button"
                                class="link-btn"
                                @click=${() => void this.showRun(this.approvedPlanInfo!.executingRunId!)}
                              >
                                Open executing run →
                              </button>`
                            : html`<button
                                type="button"
                                class="link-btn"
                                @click=${() => {
                                  this.subTab = 'thread';
                                }}
                              >
                                View thread graph →
                              </button>`}
                        </div>`
                      : nothing}
                    ${this.renderInlineLineageStrip()}
                    ${this.renderRunLogStrip()}
                    <escurel-run-detail
                      .view=${this.runView}
                      .transcript=${this.transcript}
                      .steerReply=${this.steerReplyState}
                      .showLocalLogAction=${true}
                      @escurel-message=${(e: CustomEvent<RunWebviewToHost>) =>
                        void this.handleRunMessage(e.detail)}
                      @escurel-open-runner-log=${(e: CustomEvent<{ runId?: string }>) => {
                        e.stopPropagation();
                        this.openRunnerLog(e.detail?.runId ?? this.runView?.runId);
                      }}
                    ></escurel-run-detail>
                  </div>`
                : nothing
              : this.subTab === 'log'
                ? this.runView
                  ? this.renderLogPane()
                  : nothing
                : hasThread
                ? html`<div class="thread-pane">
                    <escurel-thread-canvas
                      .view=${this.threadView}
                      .layout=${this.threadLayout}
                      .focus=${this.threadFocus}
                      @escurel-message=${(e: CustomEvent<ThreadWebviewToHost>) =>
                        void this.handleThreadMessage(e.detail)}
                    ></escurel-thread-canvas>
                    ${this.renderThreadSelectionBar()}
                  </div>`
                : html`<div class="runs-detail-measure">
                    <div class="empty-state" role="status">
                      No lineage graph available for this run yet.
                    </div>
                  </div>`}
        </main>
      </div>
      <escurel-trigger-dialog
        .open=${this.triggerOpen}
        .transport=${this.transport}
        .skill=${this.runView?.skill ?? this.skills[0]?.id ?? ''}
        .skills=${this.skills}
        .runtimes=${this.runtimes}
        @escurel-close=${() => {
          this.triggerOpen = false;
        }}
        @escurel-triggered=${(e: CustomEvent<{ eventId: string; runId?: string }>) => {
          this.controlBanner = {
            tone: 'ok',
            text: `Queued event ${e.detail.eventId}.`,
            ...(e.detail.runId ? { newRunId: e.detail.runId } : {}),
          };
          this.dispatchEvent(
            new CustomEvent('escurel-run-triggered', {
              bubbles: true,
              composed: true,
              detail: { source: 'runs-dialog', eventId: e.detail.eventId, runId: e.detail.runId },
            }),
          );
        }}
      ></escurel-trigger-dialog>
    `;
  }
}

if (!customElements.get('escurel-runs-panel')) {
  customElements.define('escurel-runs-panel', EscurelRunsPanel);
}
