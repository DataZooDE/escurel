import type { EscurelClient, Event, LineageNode } from '../client';
import type { RunView } from '../shared/protocol';
import { buildRunView, mergeToolCallPage } from './runModel';
import { triggerSkill } from './runFacts';
import { heldBy, type HeldBy } from '../views/runtimesModel';

export interface LoadedRun {
  /** Explicit source configuration, never inferred from usage or display fallbacks. */
  configuration?: { harness?: string; model?: string; runnerLedgerId?: string };
  view: RunView;
  /** The thread the run belongs to, for the link back; absent when no event names one. */
  rootEventId: string | undefined;
}

const EVENT_PAGE_CAP = 20;
const LINEAGE_PAGE_CAP = 100;
const CALLS_PAGE = 50;

/**
 * Everything run detail needs, read in the only order that works: there is no run-detail
 * tool, and `list_lineage` needs a ROOT, which a run id does not carry. So the run's own
 * events come first — they name the root — then the lineage for the run node, then the
 * first page of tool calls.
 */
export async function loadRun(client: EscurelClient, runId: string): Promise<LoadedRun> {
  // Oldest first (the default), which `buildRunView` relies on; `run_id` implies system rows.
  const events: Event[] = [];
  let cursor: string | undefined;
  for (let i = 0; i < EVENT_PAGE_CAP; i += 1) {
    const page = await client.listEvents({ run_id: runId, ...(cursor ? { cursor } : {}) });
    events.push(...page.events);
    // `has_more` says rows follow; `next_cursor` alone is only where this page ended.
    if (!page.has_more || !page.next_cursor) break;
    cursor = page.next_cursor;
  }
  const rootEventId = events.find((e) => e.root_event_id)?.root_event_id ?? undefined;

  // Denial is absence: the node may be missing while the run's own events are readable, and
  // run detail is still worth showing from them.
  let node: LineageNode | undefined;
  let skill: string | undefined;
  if (rootEventId) {
    try {
      const nodes = new Map<string, LineageNode>();
      let lineageCursor: string | undefined;
      for (let i = 0; i < LINEAGE_PAGE_CAP; i += 1) {
        const page = await client.listLineage({
          root_event_id: rootEventId,
          // The trigger is an event node and the run may be on a later page.
          include: ['events', 'runs', 'tool_calls'],
          ...(lineageCursor ? { cursor: lineageCursor } : {}),
        });
        for (const entry of page.nodes) nodes.set(entry.id, entry);
        node = nodes.get(runId)?.type === 'run' ? nodes.get(runId) : undefined;
        skill = triggerSkill(nodes.values(), runId);
        if (node && skill) break;
        if (!page.next_cursor || page.next_cursor === lineageCursor) break;
        lineageCursor = page.next_cursor;
      }
    } catch {
      // A denied root does not prevent showing the run's own events.
    }
  }

  const calls = await client.getRunToolCalls({ run_id: runId, limit: CALLS_PAGE });
  let view = mergeToolCallPage(buildRunView(node, events), calls);
  // Outputs can be on any call page. Bound automatic work; the existing Load more remains usable.
  for (let i = 1; i < 20 && view.nextAfter !== null; i += 1) {
    const after = view.nextAfter;
    const page = await client.getRunToolCalls({ run_id: runId, limit: CALLS_PAGE, after });
    view = mergeToolCallPage(view, page);
    if (view.nextAfter !== null && view.nextAfter <= after) break;
  }
  if (view.skillRevision) {
    view.skillRevisionUnavailable =
      'Retained instructions are held in the protected runner ledger and are unavailable here.';
    try {
      const current = await client.expand({ page_id: view.skillRevision.pageId });
      if (!current.page) {
        view.skillRevisionUnavailable =
          'Current skill unavailable or access denied. Retained instructions are unavailable here.';
      } else if (current.content_sha256 && view.skillRevision.hashKind === 'stored_markdown') {
        view.skillChanged = current.content_sha256 !== view.skillRevision.sha256;
      } else if (current.version && view.skillRevision.version) {
        view.skillChanged = current.version !== view.skillRevision.version;
      }
    } catch {
      view.skillRevisionUnavailable =
        'Current skill unavailable or access denied. Retained instructions are unavailable here.';
    }
  } else {
    view.skillRevisionUnavailable =
      'No captured skill revision is available for this run; its instructions are not known to be pinned.';
  }
  const started = events.find((e) => e.title === 'run-started');
  const runner = started?.provenance?.runner;
  const source = runner && typeof runner === 'object' ? runner as Record<string, unknown> : undefined;
  const configuration = { runnerLedgerId: typeof source?.runner_ledger_id === 'string' ? source.runner_ledger_id : undefined, harness: typeof source?.harness === 'string' ? source.harness : undefined, model: typeof source?.model === 'string' ? source.model : undefined };
  const eventId =
    runner && typeof runner === 'object' ? (runner as Record<string, unknown>).event_id : undefined;
  const trigger = typeof eventId === 'string' && eventId ? eventId : undefined;
  const held = view.status === 'running' && trigger ? await holder(client, trigger) : undefined;
  const enriched = {
    ...view,
    ...(skill ? { skill } : {}),
    ...(trigger ? { triggerEventId: trigger } : {}),
    ...(held ? { heldBy: held } : {}),
  };
  // The id is known even when neither the node nor an event carried it.
  return { view: enriched.runId ? enriched : { ...enriched, runId }, rootEventId, configuration };
}

/**
 * The runtime holding a live run's trigger event (#818). It is a nicety: a gateway without claims, a
 * denied read or a lapsed lease all show nothing rather than failing the run's detail.
 */
async function holder(client: EscurelClient, eventId: string): Promise<HeldBy | undefined> {
  try {
    const { claim } = await client.listEvents({ event_id: eventId, limit: 1 });
    if (!claim) return undefined;
    const runtimes = await client.listRuntimes().then(
      (r) => r.runtimes,
      () => [],
    );
    return heldBy(claim, runtimes);
  } catch {
    return undefined;
  }
}

/**
 * A refetch rereads page one of the tool calls. Keep the later pages the user already asked
 * for, so a live update does not snap a long call list back to its first rows while they are
 * reading down it. Rows are written once and never change, so carrying them is safe.
 */
export function carryCalls(next: RunView, previous: RunView | undefined): RunView {
  if (!previous) return next;
  const reach = (v: RunView) => v.calls.reduce((max, c) => Math.max(max, c.seq), 0);
  if (reach(previous) <= reach(next)) return next;
  const bySeq = new Map(next.calls.map((c) => [c.seq, c]));
  for (const c of previous.calls) if (!bySeq.has(c.seq)) bySeq.set(c.seq, c);
  return {
    ...next,
    calls: [...bySeq.values()].sort((a, b) => a.seq - b.seq),
    nextAfter: previous.nextAfter,
  };
}
