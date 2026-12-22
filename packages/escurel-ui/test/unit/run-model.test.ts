import { describe, expect, it } from 'vitest';
import { buildRunView, mergeToolCallPage, runStatusOf } from '../../src/shared/runModel';
import { traceTimeline } from '../../src/shared/trace';
import { collectRecentRuns, buildThreadGraph } from '../../src/components/runs-panel/runs-panel';
import { describeRunEvent } from '../../src/shared/runEventText';
import { formatDraftDiff } from '../../src/shared/draftDiff';
import type { DiffDraftResponse } from '../../src/shared/types';
import { finishedRun, runEvent, toolCall } from '../fixtures/run-events';

const pill = (events: Parameters<typeof collectRecentRuns>[0]) => collectRecentRuns(events)[0]!;

describe('recent-run pills (UI-02, UI-07)', () => {
  it('reads the outcome from the run-finished body, never from the event-bus state', () => {
    expect(pill([runEvent('01RUN000NY35GW', 'run-started', {})]).status).toBe('running');
    expect(pill(finishedRun('01RUN000NY35GW')).status).toBe('done');
    expect(pill(finishedRun('01RUN000NY35GW', 'failed')).status).toBe('failed');
    expect(pill(finishedRun('01RUN000NY35GW', 'dead_letter')).status).toBe('gave up');
    expect(pill(finishedRun('01RUN000NY35GW', 'planned')).status).toBe('plan ready');
    expect(pill(finishedRun('01RUN000NY35GW', 'cancelled')).status).toBe('cancelled');
  });

  it('does not claim an outcome that a finished event does not state', () => {
    expect(runStatusOf([runEvent('r', 'run-finished', {})])).toBe('running');
    expect(runStatusOf([runEvent('r', 'run-finished', {})], 'failed')).toBe('failed');
  });

  it('never titles a pill after a lifecycle event, known or future', () => {
    const [, attempt] = finishedRun('01RUN000NY35GW');
    expect(pill([attempt!]).title).toBe('intervention');
    expect(pill([runEvent('01RUN000NY35GW', 'run-something-new', {})]).title).toBe('intervention');
    expect(pill([runEvent('r', 'run-inject', {}, { label_skill: 'claim' })]).title).not.toBe('run-inject');
  });
});

describe('shared run model (UI-06, UI-08, UI-09)', () => {
  it('projects attempts, tool count, summary and the produced page', () => {
    const view = buildRunView(undefined, finishedRun('r1'));
    expect(view.attempts).toHaveLength(1);
    expect(view.attempts[0]).toMatchObject({ n: 1, outcome: 'ok' });
    expect(Date.parse(view.attempts[0]!.endedAt!) - Date.parse(view.attempts[0]!.startedAt!)).toBe(287);
    expect(view.toolCallCount).toBe(4);
    expect(view.summary).toBe('Recorded one learning.');
    expect(view.producedPageId).toBe('markdown/instances/learning/normal-line-speed.md');
  });

  it('explains a failed run', () => {
    expect(buildRunView(undefined, finishedRun('r1', 'failed')).failure).toContain('harness exited 1');
  });

  it('maps the wire output to the view shape', () => {
    const view = mergeToolCallPage(buildRunView(undefined, finishedRun('r1')), {
      run_id: 'r1',
      next_after: null,
      calls: [
        toolCall(8, {
          output: { disposition: 'committed', page_id: 'a/b.md', base_page_id: 'a/c.md', current_unavailable: true },
        }),
      ],
    });
    expect(view.calls[0]!.output).toEqual({
      disposition: 'committed',
      pageId: 'a/b.md',
      basePageId: 'a/c.md',
      currentUnavailable: true,
    });
  });
});

describe('trace steps (UI-30)', () => {
  it('numbers steps from 1 and tells close offsets apart in a short run', () => {
    const calls = mergeToolCallPage(buildRunView(undefined, finishedRun('r1')), {
      run_id: 'r1',
      next_after: null,
      calls: [
        toolCall(8, { at: '2026-12-22T08:29:39.003Z' }),
        toolCall(9, { at: '2026-12-22T08:29:39.016Z' }),
      ],
    }).calls;
    const rows = traceTimeline(calls, '2026-12-22T08:29:38.000Z');
    expect(rows.map((r) => r.ordinal)).toEqual([1, 2]);
    expect(rows.map((r) => r.seq)).toEqual([8, 9]);
    expect(rows.map((r) => r.offset)).toEqual(['+1003 ms', '+1016 ms']);
  });
});

describe('thread graph cards (UI-31)', () => {
  it('titles a run by skill and short id, formats its time and names columns by kind', () => {
    const { view, layout } = buildThreadGraph('e1', [
      { id: 'e1', type: 'event', parent: null, state: 'processed', title: 'Line stopped' },
      { id: '01RUN000NY35GW', type: 'run', parent: 'e1', state: 'processed', skill: 'intervention', at: '2026-12-22T08:29:38.923Z' },
      { id: 'd1', type: 'draft', parent: '01RUN000NY35GW', state: 'open' },
    ]);
    const run = view.nodes.find((n) => n.kind === 'run')!;
    expect(run.title).toBe('intervention · NY35GW');
    expect(run.meta).toContain('2026-12-22 08:29:38 UTC');
    expect(layout.columnHeaders.map((c) => c.label)).toEqual(['Event', 'Run', 'Draft']);
  });

  it('hides the children of a collapsed node', () => {
    const nodes = [
      { id: 'e1', type: 'event', parent: null, state: 'processed' },
      { id: 'r1', type: 'run', parent: 'e1', state: 'processed' },
    ];
    const { layout } = buildThreadGraph('e1', nodes, new Set(['e1']));
    expect(layout.nodes.find((n) => n.id === 'r1')!.hidden).toBe(true);
    expect(layout.wires).toHaveLength(0);
  });
});

describe('event log sentences (UI-29)', () => {
  it('says what a run event means and nothing for an empty body', () => {
    expect(describeRunEvent(finishedRun('r1')[0]!)).toBe('Run done. Recorded one learning.');
    expect(describeRunEvent(finishedRun('r1', 'failed')[1]!)).toBe('Attempt 1 failed after 287 ms: harness exited 1');
    expect(describeRunEvent(runEvent('r1', 'run-started', {}))).toBe('Run started.');
    expect(describeRunEvent(runEvent('r1', 'note', {}, { label_skill: 'claim' }))).toBe('');
    expect(describeRunEvent(runEvent('r1', 'note', {}, { label_skill: 'claim', body: 'Hail damage' }))).toBe('Hail damage');
  });
});

describe('draft previews (UI-15)', () => {
  it('marks a block preview the server cut', () => {
    const diff = (preview: string) =>
      formatDraftDiff({
        exists: true,
        base_moved: false,
        frontmatter_changes: [],
        block_changes: [{ anchor: 'b', kind: 'insert', preview }],
      } as unknown as DiffDraftResponse);
    expect(diff('x'.repeat(280)).truncated).toBe(true);
    expect(diff('é'.repeat(279)).truncated).toBe(false);
  });
});
