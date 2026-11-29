import { describe, expect, it } from 'vitest';
import type { RunView } from '../../src/shared/protocol';
import { runControls } from '../../src/runs/controls';
import { pageToOpen, resolveRunAction, visibleRunControls } from '../../src/runs/runActions';
import { loadRun } from '../../src/runs/loadRun';
import type { EscurelClient } from '../../src/client';
import events from './fixtures/lineage/run-detail-events.json';
import lineage from './fixtures/lineage/run-detail-lineage.json';
import calls from './fixtures/lineage/run-detail-tool-calls-page1.json';
import deadLetterStart from './fixtures/runner/run-started-deadletter.json';

const started = events.events.find((event) => event.title === 'run-started')!;
const triggerEventId = (started.provenance.runner as { event_id: string }).event_id;
const skill = lineage.nodes.find(
  (node) => node.type === 'event' && node.parent === null,
)!.label_skill;
const base = {
  runId: started.run_id,
  status: 'running',
  tone: 'run',
  targetPageId: started.instance_page_id,
  triggerEventId,
  skill,
  attempts: [],
  plan: [],
  calls: [],
  nextAfter: null,
  injections: [],
} as RunView & { triggerEventId: string };
const view = (status: string, admin: 'admin' | 'not-admin' = 'admin') => ({
  ...base,
  status,
  controls: visibleRunControls({ ...base, status, controls: runControls(status, admin) }),
});

describe('run detail actions', () => {
  it('loads the root skill and trigger event from recorded run data', async () => {
    let requestedInclude: string[] | undefined;
    const client = {
      listEvents: async () => events,
      listLineage: async (request: { include?: string[] }) => {
        requestedInclude = request.include;
        return lineage;
      },
      getRunToolCalls: async () => calls,
    } as unknown as EscurelClient;
    const loaded = await loadRun(client, base.runId);
    expect(requestedInclude).toContain('events');
    expect(loaded.view.skill).toBe(skill);
    expect((loaded.view as typeof base).triggerEventId).toBe(triggerEventId);
  });

  it('finds a planned run after the first 500 lineage events', async () => {
    const cursors: Array<string | undefined> = [];
    const client = {
      listEvents: async () => events,
      listLineage: async (request: { cursor?: string }) => {
        cursors.push(request.cursor);
        return request.cursor
          ? { ...lineage, nodes: lineage.nodes.filter((node) => node.type === 'run') }
          : {
              ...lineage,
              nodes: [
                ...lineage.nodes.filter((node) => node.type === 'event'),
                ...Array.from({ length: 500 }, (_, i) => ({
                  id: `older-${i}`,
                  type: 'event',
                  parent: null,
                  state: 'completed',
                })),
              ],
              next_cursor: 'after-500-events',
            };
      },
      getRunToolCalls: async () => calls,
    } as unknown as EscurelClient;
    const loaded = await loadRun(client, base.runId);
    expect(cursors).toEqual([undefined, 'after-500-events']);
    expect(loaded.view.skill).toBe(skill);
  });

  it('uses the recorded dead-letter trigger rather than the run-started row id', async () => {
    const client = {
      listEvents: async () => ({ events: [deadLetterStart] }),
      listLineage: async () => ({ nodes: [] }),
      getRunToolCalls: async () => calls,
    } as unknown as EscurelClient;
    const loaded = await loadRun(client, deadLetterStart.run_id);
    expect((loaded.view as typeof base).triggerEventId).toBe(
      deadLetterStart.provenance.runner.event_id,
    );
    expect((loaded.view as typeof base).triggerEventId).not.toBe(deadLetterStart.event_id);
  });

  it('keeps a terminal-started run readable when its root lineage is unavailable', async () => {
    const client = {
      listEvents: async () => ({
        events: events.events.map((event) => ({ ...event, root_event_id: null })),
      }),
      listLineage: async () => {
        throw new Error('lineage unavailable');
      },
      getRunToolCalls: async () => calls,
    } as unknown as EscurelClient;
    const loaded = await loadRun(client, base.runId);
    expect(loaded.view.skill).toBeUndefined();
    expect(
      visibleRunControls({
        ...loaded.view,
        status: 'planned',
        controls: runControls('planned', 'admin'),
      }),
    ).toEqual([]);
    const unreadable = {
      ...client,
      listEvents: async () => events,
    } as unknown as EscurelClient;
    expect((await loadRun(unreadable, base.runId)).view.skill).toBeUndefined();
  });

  it('shows only actionable controls and deactivates Requeue for a known human', () => {
    expect(view('running').controls.map((c) => c.action)).toEqual(['cancel']);
    expect(view('planned').controls.map((c) => c.action)).toEqual(['approve']);
    expect(view('failed').controls.map((c) => c.action)).toEqual(['retry', 'fix-skill']);
    expect(view('cancelled').controls.map((c) => c.action)).toEqual(['retry']);
    const human = view('dead_letter', 'not-admin');
    expect(human.controls.map((c) => c.action)).toEqual(['retry', 'requeue', 'fix-skill']);
    expect(human.controls[1]).toMatchObject({ enabled: false, disabledReason: expect.any(String) });
    expect(view('dead_letter').controls[1]?.enabled).toBe(true);
    expect(visibleRunControls({ ...view('planned'), skill: undefined })).toEqual([]);
    expect(
      visibleRunControls({ ...view('failed'), skill: undefined }).map((c) => c.action),
    ).toEqual(['retry']);
    expect(
      visibleRunControls({ ...view('dead_letter'), triggerEventId: undefined }).map(
        (c) => c.action,
      ),
    ).toEqual(['retry', 'fix-skill']);
  });

  it('resolves only controls offered by this panel using host identifiers', () => {
    expect(
      resolveRunAction(view('running'), {
        type: 'run-control',
        action: 'cancel',
        runId: base.runId,
      }),
    ).toEqual({ command: 'escurel.cancelRun', args: { runId: base.runId } });
    expect(
      resolveRunAction(view('cancelled'), {
        type: 'run-control',
        action: 'retry',
        runId: base.runId,
      }),
    ).toEqual({ command: 'escurel.retryRun', args: { runId: base.runId } });
    expect(
      resolveRunAction(view('dead_letter'), {
        type: 'run-control',
        action: 'requeue',
        runId: base.runId,
      }),
    ).toEqual({ command: 'escurel.requeue', args: { eventId: triggerEventId } });
    expect(
      resolveRunAction(view('planned'), {
        type: 'run-control',
        action: 'approve',
        runId: base.runId,
      }),
    ).toEqual({
      command: 'escurel.approvePlan',
      args: { runId: base.runId },
    });
    expect(
      resolveRunAction(view('failed'), {
        type: 'run-control',
        action: 'fix-skill',
        runId: base.runId,
      }),
    ).toEqual({ command: 'escurel.viewSkill', args: skill });
    expect(resolveRunAction(view('failed'), { type: 'view-skill', skill })).toEqual({
      command: 'escurel.viewSkill',
      args: skill,
    });
  });

  it('rejects forged run ids, unavailable or disabled actions, event ids and skills', () => {
    const forged = [
      [view('running'), { type: 'run-control', action: 'cancel', runId: 'other' }],
      [view('running'), { type: 'run-control', action: 'retry', runId: base.runId }],
      [
        view('dead_letter', 'not-admin'),
        { type: 'run-control', action: 'requeue', runId: base.runId },
      ],
      [
        view('dead_letter'),
        { type: 'run-control', action: 'requeue', runId: base.runId, eventId: 'other' },
      ],
      [
        view('planned'),
        { type: 'run-control', action: 'approve', runId: base.runId, skill: 'other' },
      ],
      [view('failed'), { type: 'view-skill', skill: 'other' }],
      [view('failed'), { type: 'view-skill', skill, runId: 'other' }],
    ] as const;
    for (const [run, message] of forged) expect(resolveRunAction(run, message)).toBeUndefined();
  });
});

describe('pageToOpen', () => {
  const v = {
    targetPageId: 'markdown/instances/a.md',
    producedPageId: 'markdown/instances/b.md',
  } as never;
  it('opens only the run’s own target or product', () => {
    expect(pageToOpen(v, 'markdown/instances/a.md')).toBe('markdown/instances/a.md');
    expect(pageToOpen(v, 'markdown/instances/b.md')).toBe('markdown/instances/b.md');
    expect(pageToOpen(v, 'markdown/skills/secret.md')).toBeUndefined();
    expect(pageToOpen(v, 42)).toBeUndefined();
    expect(pageToOpen(undefined, 'markdown/instances/a.md')).toBeUndefined();
  });
  it('opens the runtime holding the run’s event, and only that one', () => {
    const held = {
      ...(v as object),
      heldBy: { runtime: 'box', pageId: 'markdown/instances/escurel-runtime/box.md', until: '' },
    } as never;
    expect(pageToOpen(held, 'markdown/instances/escurel-runtime/box.md')).toBe(
      'markdown/instances/escurel-runtime/box.md',
    );
    expect(pageToOpen(v, 'markdown/instances/escurel-runtime/box.md')).toBeUndefined();
  });
});

it('only host-authorized improvement actions may name this panel source run', () => {
  const ready = { ...view('failed'), skillImprovement: { available: true as const } };
  expect(resolveRunAction(ready, { type: 'propose-skill-improvement' })).toEqual({ command: 'escurel.proposeSkillImprovement', args: ready.runId });
  expect(resolveRunAction(ready, { type: 'propose-skill-improvement', runId: 'forged' })).toBeUndefined();
  expect(resolveRunAction(view('failed'), { type: 'propose-skill-improvement' })).toBeUndefined();
});

it('does not use a displayed or usage model as the source evaluation configuration', async () => {
  const source = structuredClone(events);
  const start = source.events.find((event) => event.title === 'run-started')!;
  (start.provenance.runner as Record<string, unknown>).harness = 'explicit-harness';
  (start.provenance.runner as Record<string, unknown>).model = 'explicit-model';
  (start.provenance.runner as Record<string, unknown>).runner_ledger_id = 'ledger-1';
  const client = {
    listEvents: async () => source,
    listLineage: async () => lineage,
    getRunToolCalls: async () => calls,
    listRuntimes: async () => ({ runtimes: [] }),
  } as unknown as EscurelClient;
  const loaded = await loadRun(client, started.run_id);
  expect(loaded.configuration).toEqual({ harness: 'explicit-harness', model: 'explicit-model', runnerLedgerId: 'ledger-1' });
  delete (start.provenance.runner as Record<string, unknown>).model;
  expect((await loadRun(client, started.run_id)).configuration?.model).toBeUndefined();
});

it('opens only output references in the host view, using existing review for drafts', () => {
  const v = {
    ...base,
    calls: [
      {
        seq: 8,
        tool: 'create_draft',
        status: 'ok',
        at: '',
        durationMs: 0,
        bytes: { request: 0, response: 0 },
        output: { disposition: 'proposed', pageId: 'markdown/instances/note/b.md', draftId: 'd1' },
      },
    ],
  } as RunView;
  expect(resolveRunAction(v, { type: 'open-output', seq: 8 })).toEqual({
    command: 'escurel.openReview',
    args: { draftId: 'd1' },
  });
  expect(resolveRunAction(v, { type: 'open-output', seq: 9 })).toBeUndefined();
  expect(resolveRunAction(v, { type: 'open-output', seq: 8, draftId: 'forged' })).toBeUndefined();
});

it('loads every bounded call page so later outputs are not hidden by the first page', async () => {
  const afters: unknown[] = [];
  const client = {
    listEvents: async () => ({ events: [], has_more: false }),
    getRunToolCalls: async (req: { after?: number }) => {
      afters.push(req.after);
      return {
        run_id: 'r',
        calls: [{ ...calls.calls[0], seq: req.after ? 2 : 1 }],
        next_after: req.after ? null : 1,
      };
    },
  } as unknown as EscurelClient;
  const loaded = await loadRun(client, 'r');
  expect(afters).toEqual([undefined, 1]);
  expect(loaded.view.calls).toHaveLength(2);
});

it('a branch output opens only its separately authorized current base page', () => {
  const output = {
    disposition: 'committed',
    pageId: 'markdown/instances/note/a@trial.md',
    branch: 'trial',
    basePageId: 'markdown/instances/note/a.md',
  };
  const v = { ...base, calls: [{ seq: 1, output }] } as unknown as RunView;
  expect(resolveRunAction(v, { type: 'open-output', seq: 1 })).toEqual({
    command: 'escurel.openPage',
    args: 'markdown/instances/note/a.md',
  });
  delete (output as { basePageId?: string }).basePageId;
  expect(resolveRunAction(v, { type: 'open-output', seq: 1 })).toBeUndefined();
});
