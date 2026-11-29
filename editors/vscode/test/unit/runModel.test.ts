import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import type { Event, GetRunToolCallsResponse, LineageNode } from '../../src/client';
import { buildRunView, mergeToolCallPage } from '../../src/runs/runModel';

const recorded = <T>(name: string): T =>
  JSON.parse(readFileSync(join(__dirname, 'fixtures/lineage', name), 'utf8')) as T;

const lineage = recorded<{ nodes: LineageNode[] }>('lineage-cascade.json');
const runNode = lineage.nodes.find((node) => node.type === 'run');
const runEvents = recorded<{ events: Event[] }>('run-events.json').events;
const page1 = recorded<GetRunToolCallsResponse>('run-tool-calls-page1.json');
const page2 = recorded<GetRunToolCallsResponse>('run-tool-calls-page2.json');

describe('run model against recorded gateway and runner responses', () => {
  it('builds the run from its own rows without review transitions leaking in', () => {
    const view = buildRunView(runNode, runEvents);
    const ownRows = runEvents.filter((event) => event.label_skill === 'escurel:run');

    expect(runEvents.length).toBeGreaterThan(ownRows.length);
    expect(view.status).toBe('processed');
    expect(view.tone).toBe('run');
    expect(view.attempts).toHaveLength(1);
    expect(view.attempts[0]).toMatchObject({ n: 1, outcome: 'ok' });
    expect(view.plan).toEqual([
      { step: 'read the target page', status: 'completed' },
      { step: 'draft the fold for review', status: 'in_progress' },
    ]);
    expect(view.toolCallCount).toBe(runNode?.tool_calls);
    expect(view.calls).toEqual([]);
    expect(JSON.stringify(view)).not.toContain('draft-created');
    expect(view).toEqual(buildRunView(runNode, ownRows));
  });

  it('normalizes the recorded zone-less run-attempt timestamps to UTC', () => {
    const attempt = buildRunView(runNode, runEvents).attempts[0];
    expect(attempt?.startedAt).toBe('2026-09-29T02:59:08.035Z');
    expect(attempt?.endedAt).toBe('2026-09-29T02:59:08.210Z');
  });

  it('merges tool-call pages by seq without mutating the original view', () => {
    const initial = buildRunView(runNode, runEvents);
    const first = mergeToolCallPage(initial, page1);
    const repeated = mergeToolCallPage(first, page1);
    const complete = mergeToolCallPage(repeated, page2);

    expect(initial.calls).toEqual([]);
    expect(first.nextAfter).toBe(2);
    expect(repeated.calls).toHaveLength(2);
    expect(complete.calls.map((call) => call.seq)).toEqual([1, 2, 3, 4]);
    expect(complete.nextAfter).toBeNull();
    expect(complete.calls[0]).toMatchObject({
      tool: 'list_inbox',
      bytes: { request: 2, response: 1058 },
    });
  });
});

describe('hand-written edge inputs absent from the recordings', () => {
  it('ignores a malformed JSON body', () => {
    const malformed = { ...runEvents[0]!, body: '{invalid', title: 'run-finished' };
    expect(() => buildRunView(undefined, [malformed])).not.toThrow();
    expect(buildRunView(undefined, [malformed]).status).toBe('running');
  });

  it('uses the failed tone for a failed run', () => {
    const failed: LineageNode = { id: 'failed-run', type: 'run', parent: null, state: 'failed' };
    expect(buildRunView(failed, []).tone).toBe('failed');
  });

  it('normalizes non-finite call metrics and timestamps while preserving unparseable times', () => {
    // The recording has finite metrics; a nullable gateway response needs a hand-written row.
    const nullable = {
      ...page1.calls[0]!,
      duration_ms: null,
      request_bytes: Number.NaN,
      response_bytes: Number.POSITIVE_INFINITY,
      at: '2026-09-29 02:59:08.035678',
    } as unknown as GetRunToolCallsResponse['calls'][number];
    const first = mergeToolCallPage(buildRunView(undefined, []), {
      ...page1,
      calls: [nullable],
    });
    expect(first.calls[0]).toMatchObject({
      durationMs: 0,
      bytes: { request: 0, response: 0 },
      at: '2026-09-29T02:59:08.035Z',
    });
    const second = mergeToolCallPage(first, {
      ...page1,
      calls: [{ ...page1.calls[1]!, at: 'unparseable' }],
    });
    expect(second.calls[1]?.at).toBe('unparseable');
  });

  it.each([
    [' DEAD_LETTER ', 'dead_letter', 'failed'],
    [' Cancelled ', 'cancelled', 'failed'],
    [' weird ', 'weird', 'neutral'],
  ] as const)('normalizes status %s to %s with %s tone', (raw, status, tone) => {
    const node: LineageNode = { id: 'run', type: 'run', parent: null, state: raw };
    expect(buildRunView(node, [])).toMatchObject({ status, tone });
  });

  it('selects the newest progress plan by timestamp in either event order', () => {
    // The recording has one progress snapshot; an earlier one exposes order dependence.
    const earlier: Event = {
      ...runEvents.find((event) => event.title === 'run-progress')!,
      event_id: 'earlier-progress',
      at: '2026-09-29T02:59:07Z',
      body: JSON.stringify({ plan: [{ step: 'old step', status: 'pending' }] }),
    };
    const events = [...runEvents.filter((event) => event.title !== 'run-finished'), earlier];
    const expected = buildRunView(runNode, runEvents).plan;
    expect(buildRunView(runNode, events).plan).toEqual(expected);
    expect(buildRunView(runNode, [...events].reverse()).plan).toEqual(expected);
    // A final plan is authoritative even when a progress snapshot has a later timestamp.
    const finished = {
      ...runEvents.find((e) => e.title === 'run-finished')!,
      body: JSON.stringify({ plan: [{ step: 'final step', status: 'completed' }] }),
    };
    expect(buildRunView(runNode, [...events, finished]).plan).toEqual([
      { step: 'final step', status: 'completed' },
    ]);
  });

  it('keeps a valid plan when later plans contain no valid steps', () => {
    // Malformed later snapshots are absent from the recording.
    const progress = runEvents.find((event) => event.title === 'run-progress')!;
    const invalid = {
      ...progress,
      event_id: 'invalid-progress',
      at: '2026-09-29T02:59:09Z',
      body: JSON.stringify({ plan: [{ step: 'bad', status: 'unknown' }] }),
    };
    const finished = {
      ...runEvents.find((event) => event.title === 'run-finished')!,
      body: JSON.stringify({ plan: [{ step: 'bad', status: 'unknown' }] }),
    };
    expect(buildRunView(undefined, [progress, invalid, finished]).plan).toEqual([
      { step: 'read the target page', status: 'completed' },
      { step: 'draft the fold for review', status: 'in_progress' },
    ]);
  });

  it('uses the first run event with a non-null run id', () => {
    // The recording has no run event with a null run id.
    const first = { ...runEvents[0]!, run_id: null };
    expect(buildRunView(undefined, [first, runEvents[1]!]).runId).toBe(runEvents[1]?.run_id);
  });

  it.each([
    [' ok ', ' ok '],
    ['', 'unknown'],
    ['   ', '   '],
  ])('preserves non-empty outcome %j as %j', (outcome, expected) => {
    // Empty outcomes are absent from the recording.
    const attempt = runEvents.find((event) => event.title === 'run-attempt')!;
    const body = { ...(JSON.parse(attempt.body!) as Record<string, unknown>), outcome };
    expect(
      buildRunView(undefined, [{ ...attempt, body: JSON.stringify(body) }]).attempts[0]?.outcome,
    ).toBe(expected);
  });

  it('uses the final row tool-call count when the node has none', () => {
    const node = { ...runNode! };
    delete node.tool_calls;
    expect(buildRunView(node, runEvents).toolCallCount).toBe(4);
  });
});

describe('a stale page arriving late', () => {
  it('ends paging when the trailing page is empty', () => {
    // The recorded pages both contain calls, so this terminal response is hand-written.
    const first = mergeToolCallPage(buildRunView(undefined, []), page1);
    expect(
      mergeToolCallPage(first, { ...page1, calls: [], next_after: null }).nextAfter,
    ).toBeNull();
  });
  it('does not bring back "load more" once the last page has been read', () => {
    // A live refresh can re-merge page 1 after page 2. Its `next_after` is stale: taking
    // it would put a "Load more" button back on a run whose calls are all on screen.
    const view = buildRunView(undefined, []);
    const done = mergeToolCallPage(mergeToolCallPage(view, page1), page2);
    const again = mergeToolCallPage(done, page1);
    expect(again.nextAfter).toBeNull();
    expect(again.calls.map((c) => c.seq)).toEqual([1, 2, 3, 4]);
  });
});

describe('the draft or page a run produced', () => {
  it('is read from run-finished so the trace can link to it', () => {
    const events = [
      {
        event_id: 'run:R1:finished',
        at: '2026-10-04T12:00:00Z',
        title: 'run-finished',
        label_skill: 'escurel:run',
        run_id: 'R1',
        body: JSON.stringify({
          status: 'processed',
          produced_instance: 'markdown/instances/order/o1.md',
        }),
      },
    ] as never;
    expect(buildRunView(undefined, events).producedPageId).toBe('markdown/instances/order/o1.md');
    expect(buildRunView(undefined, [] as never).producedPageId).toBeUndefined();
  });
});

describe('why a run failed', () => {
  const finishedEvent = (body: object): Event =>
    ({
      event_id: 'e1',
      at: '2026-10-04T10:00:00Z',
      source: 'escurel-runner',
      mime: 'application/json',
      label_skill: 'escurel:run',
      instance_page_id: null,
      status: 'processed',
      title: 'run-finished',
      body: JSON.stringify(body),
      provenance: null,
      kind: 'system',
      root_event_id: null,
      run_id: 'r1',
    }) as unknown as Event;

  it('puts the reason and the last attempt’s error together, once, for a failed run', () => {
    const v = buildRunView(undefined, [
      finishedEvent({ status: 'failed', reason: 'permanent', error: 'harness refused' }),
    ]);
    expect(v.failure).toBe('permanent — harness refused');
  });
  it('has no failure for a run that succeeded', () => {
    expect(
      buildRunView(undefined, [finishedEvent({ status: 'processed' })]).failure,
    ).toBeUndefined();
  });
});

describe('what a call asked and got back', () => {
  const base = buildRunView(runNode, runEvents);
  const page = (call: Record<string, unknown>): GetRunToolCallsResponse =>
    ({
      run_id: 'r',
      calls: [
        {
          seq: 1,
          tool: 'expand',
          status: 'ok',
          error_code: null,
          duration_ms: 1,
          request_bytes: 1,
          response_bytes: 1,
          subject: 'agent:x',
          at: '2026-10-04T12:00:00Z',
          ...call,
        },
      ],
      next_after: null,
    }) as GetRunToolCallsResponse;

  it('carries the gateway summaries onto the row', () => {
    const [row] = mergeToolCallPage(
      base,
      page({ args_summary: '{"page_id":"p"}', result_summary: '{"ok":true}' }),
    ).calls;
    expect(row).toMatchObject({ argsSummary: '{"page_id":"p"}', resultSummary: '{"ok":true}' });
  });

  it('has none when the gateway recorded none (older calls, detail off)', () => {
    const [row] = mergeToolCallPage(base, page({ args_summary: null })).calls;
    expect(row!.argsSummary).toBeUndefined();
    expect(row!.resultSummary).toBeUndefined();
  });

  it('cleans and caps what an agent wrote, like every other untrusted string', () => {
    const [row] = mergeToolCallPage(
      base,
      page({ args_summary: `{"name":"a‮exe.txt"}${'x'.repeat(10_000)}` }),
    ).calls;
    expect(row!.argsSummary).not.toContain('‮');
    expect(row!.argsSummary!.length).toBeLessThanOrEqual(2300);
  });
});

describe('what a run cost, what it kept and who steered it (#820–#822)', () => {
  const ev = (title: string, body: unknown, extra: Partial<Event> = {}): Event =>
    ({
      event_id: `run:r1:${title}`,
      at: '2026-11-13T06:00:00Z',
      source: 'escurel-runner',
      mime: 'application/json',
      label_skill: 'escurel:run',
      instance_page_id: 'markdown/instances/order/o1.md',
      status: 'processed',
      title,
      body: JSON.stringify(body),
      provenance: { runner: { run_id: 'r1', harness: 'echo' } },
      kind: 'system',
      root_event_id: 'e1',
      run_id: 'r1',
      ...extra,
    }) as Event;

  it('reads usage and the stored transcript off run-finished', () => {
    const view = buildRunView(undefined, [
      ev('run-started', {}),
      ev('run-finished', {
        status: 'processed',
        usage: {
          input_tokens: 1200,
          output_tokens: 340,
          cost_usd: 0.0123,
          model: 'claude-sonnet-4',
        },
        transcript: { sha256: 'b', records: 12, bytes: 3400 },
      }),
    ]);
    expect(view.usage).toEqual({
      inputTokens: 1200,
      outputTokens: 340,
      costUsd: 0.0123,
      model: 'claude-sonnet-4',
    });
    expect(view.transcript).toEqual({ records: 12, bytes: 3400 });
  });

  it('has no usage or transcript when the run reported none', () => {
    const view = buildRunView(undefined, [
      ev('run-finished', { status: 'processed', usage: null, transcript: null }),
    ]);
    expect(view.usage).toBeUndefined();
    expect(view.transcript).toBeUndefined();
  });

  it('knows the harness of a live run from its own run-started, without a lineage', () => {
    expect(buildRunView(undefined, [ev('run-started', {})]).harness).toBe('echo');
  });

  it('lists the messages people sent, in order, once each', () => {
    const inject = (n: number, text: string) =>
      ev(
        'run-inject',
        { n, text, bytes: text.length, requested_by: 'ops:jo' },
        { event_id: `run:r1:inject:${n}`, at: `2026-11-13T06:00:0${n}Z` },
      );
    const view = buildRunView(undefined, [
      inject(2, 'second'),
      inject(1, 'use\n2027'),
      inject(2, 'second'),
    ]);
    expect(view.injections).toEqual([
      { n: 1, text: 'use\n2027', requestedBy: 'ops:jo', at: '2026-11-13T06:00:01.000Z' },
      { n: 2, text: 'second', requestedBy: 'ops:jo', at: '2026-11-13T06:00:02.000Z' },
    ]);
  });
});

describe('captured skill revision', () => {
  it('reads only revision metadata, never the protected prompt', () => {
    const event = {
      ...runEvents.find((e) => e.label_skill === 'escurel:run')!,
      provenance: {
        runner: {
          skill_revision: {
            page_id: 'markdown/skills/order.md',
            version: 'v123',
            sha256: 'a'.repeat(64),
            body: 'PRIVATE',
          },
        },
      },
    };
    const view = buildRunView(undefined, [event]);
    expect(view).toHaveProperty('skillRevision', {
      pageId: 'markdown/skills/order.md',
      version: 'v123',
      sha256: 'a'.repeat(64),
    });
    expect(JSON.stringify(view)).not.toContain('PRIVATE');
    expect(buildRunView(undefined, runEvents)).not.toHaveProperty('skillRevision');
  });
});

it('keeps committed and proposed outputs on a cancelled run without trusting summaries', () => {
  const view = mergeToolCallPage(
    buildRunView({ id: 'r', type: 'run', parent: null, state: 'cancelled' }, []),
    {
      run_id: 'r',
      next_after: null,
      coverage: 'partial',
      calls: [
        {
          ...page1.calls[0]!,
          seq: 1,
          output: {
            disposition: 'committed',
            page_id: 'markdown/instances/note/a.md',
            version: 'v1',
          },
        },
        {
          ...page1.calls[0]!,
          seq: 2,
          output: {
            disposition: 'proposed',
            page_id: 'markdown/instances/note/b.md',
            draft_id: 'd1',
          },
        },
        { ...page1.calls[0]!, seq: 3, result_summary: '{"ok":true,"page_id":"fake"}' },
      ],
    } as GetRunToolCallsResponse,
  );
  expect(view.calls[0]).toHaveProperty('output.disposition', 'committed');
  expect(view.calls[1]).toHaveProperty('output.draftId', 'd1');
  expect(view.calls[2]).not.toHaveProperty('output');
});

describe('captured skill revision', () => {
  it('reads only revision metadata, never the protected prompt', () => {
    const event = {
      ...runEvents.find((e) => e.label_skill === 'escurel:run')!,
      provenance: {
        runner: {
          skill_revision: {
            page_id: 'markdown/skills/order.md',
            version: 'v123',
            sha256: 'a'.repeat(64),
            body: 'PRIVATE',
          },
        },
      },
    };
    const view = buildRunView(undefined, [event]);
    expect(view).toHaveProperty('skillRevision', {
      pageId: 'markdown/skills/order.md',
      version: 'v123',
      sha256: 'a'.repeat(64),
    });
    expect(JSON.stringify(view)).not.toContain('PRIVATE');
    expect(buildRunView(undefined, runEvents)).not.toHaveProperty('skillRevision');
  });
});
