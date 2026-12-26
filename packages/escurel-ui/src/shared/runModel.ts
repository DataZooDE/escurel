import type { Event, GetRunToolCallsResponse, LineageNode } from './types';
import type {
  PlanStep,
  RunAttempt,
  RunInjection,
  RunUsage,
  RunView,
  ToolCallRow,
} from './protocol';
import { parseGatewayTime, toIsoUtc } from './time';
import { cleanBlock, cleanText, stripUnsafe } from './untrustedText';
import { statusWord } from './runWording';

type Body = Record<string, unknown>;

export interface RecentRunEntry {
  runId: string;
  shortId: string;
  title: string;
  status: string;
  rawStatus?: string;
  harness?: string;
  model?: string;
  thinking?: string;
  runnerId?: string;
  at?: string;
}

const BOOKKEEPING_EVENT_TITLES = new Set([
  'run-started',
  'run-finished',
  'run-planned',
  'run-failed',
  'run-cancelled',
  'run-dead-letter',
  'run-progress',
  'run-heartbeat',
  'run-attempt',
  'run-inject',
]);

function shortRunId(runId: string): string {
  return runId.length > 6 ? runId.slice(-6) : runId;
}

function isRunEvent(e: Event): boolean {
  return e.label_skill === 'escurel:run';
}

export function pickRunTitle(events: readonly Event[], runId: string): string {
  // The runner's own events name a lifecycle step, never the work: a title comes from anything else.
  for (const e of events) {
    if (isRunEvent(e)) continue;
    const t = (e.title ?? '').trim();
    if (t && !BOOKKEEPING_EVENT_TITLES.has(t.toLowerCase()) && t !== runId) {
      return t;
    }
  }
  for (const e of events) {
    const runner = e.provenance?.runner as { skill?: unknown } | undefined;
    if (typeof runner?.skill === 'string' && runner.skill.trim() && !runner.skill.startsWith('escurel:')) {
      return runner.skill.trim();
    }
    const manual = e.provenance?.manual as { skill?: unknown } | undefined;
    if (typeof manual?.skill === 'string' && manual.skill.trim() && !manual.skill.startsWith('escurel:')) {
      return manual.skill.trim();
    }
  }
  for (const e of events) {
    if (e.label_skill && !e.label_skill.startsWith('escurel:')) {
      return e.label_skill;
    }
  }
  return 'Run';
}

/**
 * Fold `escurel:run` system events (newest-first) into deduplicated per-run summaries.
 * Shared across Runs Panel and Explore's right rail (`RECENT RUNS`).
 */
export function collectRecentRuns(events: readonly Event[]): RecentRunEntry[] {
  const byRun = new Map<string, Event[]>();
  const order: string[] = [];
  for (const e of events) {
    const rid = typeof e.run_id === 'string' && e.run_id.trim() ? e.run_id.trim() : undefined;
    if (!rid) continue;
    const list = byRun.get(rid);
    if (list) {
      list.push(e);
    } else {
      byRun.set(rid, [e]);
      order.push(rid);
    }
  }
  return order.map((rid) => {
    const group = byRun.get(rid)!;
    const latest = group[0]!;
    const finished = group.find((e) => e.label_skill === 'escurel:run' && e.title === 'run-finished');
    const finishedBody = finished ? bodyOf(finished) : {};
    const rawStatus = runStatusOf(group);
    const harness = stringValue(finishedBody.harness) ?? runnerField(group, 'harness') ?? manualField(group, 'harness');
    const model = stringValue(finishedBody.model) ?? runnerField(group, 'model') ?? manualField(group, 'model');
    const thinking = stringValue(finishedBody.thinking) ?? runnerField(group, 'thinking') ?? manualField(group, 'thinking');
    const runnerId = stringValue(finishedBody.runner_id) ?? runnerField(group, 'runner_id');
    return {
      runId: rid,
      shortId: shortRunId(rid),
      title: pickRunTitle(group, rid),
      status: statusWord(rawStatus),
      rawStatus,
      ...(harness ? { harness } : {}),
      ...(model ? { model } : {}),
      ...(thinking ? { thinking } : {}),
      ...(runnerId ? { runnerId } : {}),
      ...(latest.at ? { at: latest.at } : {}),
    };
  });
}

export function bodyOf(event: Event): Body {
  try {
    const parsed: unknown = JSON.parse(event.body ?? '{}');
    return parsed !== null && typeof parsed === 'object' && !Array.isArray(parsed)
      ? (parsed as Body)
      : {};
  } catch {
    return {};
  }
}

// Run events are written by whatever the runner ran: every string is cleaned and bounded here, once,
// so no view downstream (tree, panel, thread) has to remember to.
function stringValue(value: unknown): string | undefined {
  return typeof value === 'string' ? cleanText(value, 400) : undefined;
}

/** Free text that may legitimately span lines (an error, a summary). */
function blockValue(value: unknown): string | undefined {
  return typeof value === 'string' ? cleanBlock(value, 8000) : undefined;
}

function numberValue(value: unknown): number | undefined {
  return typeof value === 'number' && Number.isFinite(value) ? value : undefined;
}

function planSteps(value: unknown): PlanStep[] | undefined {
  if (!Array.isArray(value)) return undefined;
  const allowed = new Set<PlanStep['status']>(['pending', 'in_progress', 'completed', 'blocked']);
  const steps = value.flatMap((entry: unknown): PlanStep[] => {
    if (entry === null || typeof entry !== 'object') return [];
    const row = entry as Record<string, unknown>;
    if (typeof row.step !== 'string' || !allowed.has(row.status as PlanStep['status'])) {
      return [];
    }
    return [{ step: cleanText(row.step, 300), status: row.status as PlanStep['status'] }];
  });
  return steps.length ? steps : undefined;
}

function usageOf(value: unknown): RunUsage | undefined {
  if (value === null || typeof value !== 'object') return undefined;
  const u = value as Body;
  const inputTokens = numberValue(u.input_tokens);
  const outputTokens = numberValue(u.output_tokens);
  if (inputTokens === undefined && outputTokens === undefined) return undefined;
  const costUsd = numberValue(u.cost_usd);
  const model = stringValue(u.model);
  return {
    inputTokens: inputTokens ?? 0,
    outputTokens: outputTokens ?? 0,
    ...(costUsd !== undefined ? { costUsd } : {}),
    ...(model ? { model } : {}),
  };
}

function transcriptOf(value: unknown): RunView['transcript'] {
  if (value === null || typeof value !== 'object') return undefined;
  const t = value as Body;
  if (typeof t.sha256 !== 'string' || !t.sha256) return undefined;
  return { records: numberValue(t.records) ?? 0, bytes: numberValue(t.bytes) ?? 0 };
}

/**
 * A run's status. Only the `run-finished` BODY states the outcome: an event's own `status` is its state on
 * the bus (`processed` once handled), which says nothing about whether the run succeeded.
 */
export function runStatusOf(events: readonly Event[], nodeState?: unknown): string {
  const finished = events.find(
    (e) => e.label_skill === 'escurel:run' && e.title === 'run-finished',
  );
  const status =
    stringValue(finished ? bodyOf(finished).status : undefined) ??
    stringValue(nodeState) ??
    'running';
  return status.trim().toLowerCase();
}

/** Read a string field from any event's `provenance.runner` block. */
function runnerField(events: readonly Event[], key: string): string | undefined {
  for (const event of events) {
    const runner = event.provenance?.runner;
    if (runner && typeof runner === 'object') {
      const value = stringValue((runner as Body)[key]);
      if (value) return value;
    }
  }
  return undefined;
}

/** Read a string field from any event's `provenance.manual` block. */
function manualField(events: readonly Event[], key: string): string | undefined {
  for (const event of events) {
    const manual = event.provenance?.manual;
    if (manual && typeof manual === 'object') {
      const value = stringValue((manual as Body)[key]);
      if (value) return value;
    }
  }
  return undefined;
}

/**
 * The lineage node owns summary attributes; final rows fill gaps and settle the status.
 */
export function buildRunView(runNode: LineageNode | undefined, runEvents: Event[]): RunView {
  let progressPlan: PlanStep[] | undefined;
  let progressNote: string | undefined;
  let progressTime = Number.NEGATIVE_INFINITY;
  let progressPosition = -1;
  let finished: Body = {};
  const attempts: RunAttempt[] = [];
  const injections = new Map<number, RunInjection>();

  for (const [position, event] of runEvents.entries()) {
    if (event.label_skill !== 'escurel:run') continue;
    const body = bodyOf(event);
    if (event.title === 'run-inject') {
      const n = numberValue(body.n);
      // The person's own message, kept as they wrote it (line breaks too), only made safe to show.
      if (n !== undefined && typeof body.text === 'string' && !injections.has(n)) {
        const requestedBy = stringValue(body.requested_by);
        const at = toIsoUtc(event.at);
        injections.set(n, {
          n,
          text: cleanBlock(body.text, 8192),
          ...(requestedBy ? { requestedBy } : {}),
          ...(at ? { at } : {}),
        });
      }
    } else if (event.title === 'run-attempt') {
      const n = numberValue(body.attempt);
      if (n !== undefined) {
        attempts.push({
          n,
          startedAt: toIsoUtc(body.started_at),
          endedAt: toIsoUtc(body.ended_at),
          outcome:
            typeof body.outcome === 'string' && body.outcome.length > 0
              ? stripUnsafe(body.outcome, 80)
              : 'unknown',
          error: blockValue(body.error),
        });
      }
    } else if (event.title === 'run-progress') {
      const plan = planSteps(body.plan);
      const note = blockValue(body.note);
      const time = parseGatewayTime(event.at)?.getTime() ?? Number.NEGATIVE_INFINITY;
      if ((plan || note) && (time > progressTime || (time === progressTime && position > progressPosition))) {
        if (plan) progressPlan = plan;
        if (note !== undefined) progressNote = note;
        progressTime = time;
        progressPosition = position;
      }
    } else if (event.title === 'run-finished') {
      finished = body;
    }
  }

  attempts.sort((a, b) => a.n - b.n);
  const usage = usageOf(finished.usage);
  const transcript = transcriptOf(finished.transcript);
  const status = runStatusOf(runEvents, runNode?.state);
  const failure = ['failed', 'dead_letter'].includes(status)
    ? [
        ...new Set(
          [stringValue(finished.reason), stringValue(finished.error), attempts.at(-1)?.error]
            .map((x) => x?.trim() ?? '')
            .filter(Boolean),
        ),
      ].join(' — ') || undefined
    : undefined;
  const revision = runEvents
    .filter((event) => event.label_skill === 'escurel:run')
    .map((event) => (event.provenance?.runner as Body | undefined)?.skill_revision)
    .find((value) => value && typeof value === 'object') as Body | undefined;
  const pageId = stringValue(revision?.page_id);
  const sha256 = stringValue(revision?.sha256);
  const skillRevision =
    pageId && sha256 && /^[a-f0-9]{64}$/.test(sha256)
      ? {
          pageId,
          sha256,
          ...(revision?.hash_kind === 'stored_markdown' || revision?.hash_kind === 'effective_skill'
            ? { hashKind: revision.hash_kind as 'stored_markdown' | 'effective_skill' }
            : {}),
          ...(stringValue(revision?.version) ? { version: stringValue(revision?.version) } : {}),
        }
      : undefined;
  return {
    ...(skillRevision ? { skillRevision } : {}),
    runId:
      runNode?.id ??
      runEvents.find((event) => event.label_skill === 'escurel:run' && event.run_id !== null)
        ?.run_id ??
      '',
    status,
    tone: ['failed', 'dead_letter', 'cancelled'].includes(status)
      ? 'failed'
      : ['running', 'processed', 'planned'].includes(status)
        ? 'run'
        : 'neutral',
    harness:
      stringValue(runNode?.harness) ?? stringValue(finished.harness) ?? runnerField(runEvents, 'harness'),
    model:
      stringValue(runNode?.model) ?? stringValue(finished.model) ?? runnerField(runEvents, 'model'),
    ...((): { thinking?: string } => {
      const thinking =
        stringValue(runNode?.thinking) ??
        stringValue(finished.thinking) ??
        runnerField(runEvents, 'thinking') ??
        manualField(runEvents, 'thinking');
      return thinking ? { thinking } : {};
    })(),
    ...((): { runnerId?: string } => {
      const runnerId =
        stringValue(runNode?.runner_id) ??
        stringValue(finished.runner_id) ??
        runnerField(runEvents, 'runner_id');
      return runnerId ? { runnerId } : {};
    })(),
    autonomy: stringValue(runNode?.autonomy) ?? stringValue(finished.autonomy),
    targetPageId: stringValue(runNode?.target_page_id) ?? stringValue(finished.target_page_id),
    traceId: stringValue(runNode?.trace_id) ?? stringValue(finished.trace_id),
    producedPageId: stringValue(finished.produced_instance),
    startedAt: toIsoUtc(runNode?.started_at) ?? toIsoUtc(finished.started_at),
    finishedAt: toIsoUtc(runNode?.finished_at) ?? toIsoUtc(finished.finished_at),
    depth: numberValue(runNode?.depth) ?? numberValue(finished.depth),
    attempts,
    maxAttempts: numberValue(runNode?.max_attempts) ?? numberValue(finished.max_attempts),
    plan: planSteps(finished.plan) ?? progressPlan ?? planSteps(runNode?.plan) ?? [],
    ...(progressNote ? { planNote: progressNote } : {}),
    summary: blockValue(runNode?.summary) ?? blockValue(finished.summary),
    ...(failure ? { failure } : {}),
    toolCallCount: numberValue(runNode?.tool_calls) ?? numberValue(finished.tool_calls),
    calls: [],
    nextAfter: null,
    ...(usage ? { usage } : {}),
    ...(transcript ? { transcript } : {}),
    injections: [...injections.values()].sort((a, b) => a.n - b.n),
  };
}

/** The gateway caps a summary at 2 KB; allow for the characters cleaning may add or keep. */
const SUMMARY_MAX = 2200;

function summaryFields(
  call: GetRunToolCallsResponse['calls'][number],
): Pick<ToolCallRow, 'argsSummary' | 'resultSummary'> {
  const clean = (v: unknown): string | undefined =>
    typeof v === 'string' && v !== '' ? cleanBlock(v, SUMMARY_MAX) : undefined;
  const argsSummary = clean(call.args_summary);
  const resultSummary = clean(call.result_summary);
  return {
    ...(argsSummary !== undefined ? { argsSummary } : {}),
    ...(resultSummary !== undefined ? { resultSummary } : {}),
  };
}

function callRow(call: GetRunToolCallsResponse['calls'][number]): ToolCallRow {
  return {
    seq: call.seq,
    tool: cleanText(String(call.tool ?? ''), 120),
    status: cleanText(String(call.status ?? ''), 60),
    errorCode: call.error_code == null ? call.error_code : cleanText(String(call.error_code), 80),
    durationMs: numberValue(call.duration_ms) ?? 0,
    bytes: {
      request: numberValue(call.request_bytes) ?? 0,
      response: numberValue(call.response_bytes) ?? 0,
    },
    at: toIsoUtc(call.at) ?? call.at,
    ...summaryFields(call),
    ...outputField(call),
  };
}

/**
 * Replayed pages can overlap, so seq identifies a row across every page.
 *
 * Pages are fetched from the start in order. An empty final page ends paging. For
 * non-empty pages, only the one that reaches furthest decides `nextAfter`: a late
 * page 1 refresh must not restore its stale cursor after the last page.
 */
export function mergeToolCallPage(view: RunView, page: GetRunToolCallsResponse): RunView {
  const furthest = view.calls.reduce((max, call) => Math.max(max, call.seq), 0);
  const calls = new Map(view.calls.map((call) => [call.seq, call]));
  for (const call of page.calls) {
    calls.set(call.seq, callRow(call));
  }
  const pageReach = page.calls.reduce((max, call) => Math.max(max, call.seq), 0);
  return {
    ...view,
    calls: [...calls.values()].sort((a, b) => a.seq - b.seq),
    nextAfter:
      page.calls.length === 0 && page.next_after === null
        ? null
        : pageReach >= furthest
          ? page.next_after
          : view.nextAfter,
  };
}

/** Structured gateway evidence only; summaries and transcripts never establish an output. */
export function outputField(call: GetRunToolCallsResponse['calls'][number]): Pick<ToolCallRow, 'output'> {
  const o = call.output;
  if (!o || !['committed', 'proposed', 'discarded', 'unconfirmed'].includes(o.disposition))
    return {};
  return {
    output: {
      disposition: o.disposition,
      ...(typeof o.branch === 'string' ? { branch: cleanText(o.branch, 400) } : {}),
      ...(typeof o.base_page_id === 'string'
        ? { basePageId: cleanText(o.base_page_id, 2048) }
        : {}),
      ...(o.current_unavailable === true ? { currentUnavailable: true } : {}),
      ...(typeof o.page_id === 'string' ? { pageId: cleanText(o.page_id, 2048) } : {}),
      ...(typeof o.version === 'string' ? { version: cleanText(o.version, 400) } : {}),
      ...(typeof o.draft_id === 'string' ? { draftId: cleanText(o.draft_id, 400) } : {}),
    },
  };
}
