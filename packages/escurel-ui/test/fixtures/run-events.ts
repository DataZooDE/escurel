import type { Event as EscurelEvent, RunToolCall } from '../../src/shared/types';

/** One runner lifecycle event exactly as the gateway stores it: `status` is the BUS state, never the run's. */
export function runEvent(
  runId: string,
  title: string,
  body: Record<string, unknown>,
  over: Partial<EscurelEvent> = {},
): EscurelEvent {
  return {
    event_id: `${runId}-${title}`,
    at: '2026-12-22T08:29:39Z',
    source: 'escurel-runner',
    mime: 'application/json',
    label_skill: 'escurel:run',
    instance_page_id: null,
    kind: 'system',
    status: 'processed',
    title,
    body: JSON.stringify(body),
    provenance: { runner: { skill: 'intervention', harness: 'echo' } },
    run_id: runId,
    root_event_id: `evt-${runId}`,
    ...over,
  };
}

/** The three events of one finished run, newest first, with the runner's zone-less attempt times. */
export function finishedRun(runId: string, status = 'processed', extra: Record<string, unknown> = {}) {
  return [
    runEvent(runId, 'run-finished', {
      status,
      tool_calls: 4,
      produced_instance: 'markdown/instances/learning/normal-line-speed.md',
      summary: 'Recorded one learning.',
      ...extra,
    }),
    runEvent(runId, 'run-attempt', {
      attempt: 1,
      started_at: '2026-12-22 08:29:38.923796',
      ended_at: '2026-12-22 08:29:39.210796',
      outcome: status === 'processed' ? 'ok' : 'failed',
      ...(status === 'processed' ? {} : { error: 'harness exited 1' }),
    }),
    runEvent(runId, 'run-started', {}, { at: '2026-12-22T08:29:38Z' }),
  ];
}

export function toolCall(seq: number, over: Partial<RunToolCall> = {}): RunToolCall {
  return {
    seq,
    tool: 'expand',
    status: 'ok',
    error_code: null,
    duration_ms: 5,
    request_bytes: 10,
    response_bytes: 20,
    at: '2026-12-22T08:29:39.003Z',
    ...over,
  } as RunToolCall;
}
