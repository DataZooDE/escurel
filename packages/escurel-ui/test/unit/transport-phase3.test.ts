import { describe, expect, it, vi } from 'vitest';
import { McpAppTransport } from '../../src/transport/mcp-app';
import { TauriTransport } from '../../src/transport/tauri';
import { VsCodeTransport } from '../../src/transport/vscode';
import {
  buildApprovalEvent,
  buildManualTriggerEvent,
  buildRunControlEvent,
  deriveCapabilities,
  sendRunControlViaTransport,
} from '../../src/transport/types';
import {
  DATAZOO_INBOX_PAGE,
  DATAZOO_SOLO_TOOLS,
  DATAZOO_TEAM_TOOLS,
} from '../fixtures/datazoo';

describe('Phase 3B capability discovery', () => {
  it('derives inbox, capture, assign, and run-control flags cleanly for Solo vs Team', () => {
    const solo = deriveCapabilities({ subject: 'solo@local', is_admin: false }, DATAZOO_SOLO_TOOLS);
    expect(solo.hasInbox).toBe(false);
    expect(solo.hasCaptureEvent).toBe(false);
    expect(solo.hasAssignEvent).toBe(false);
    expect(solo.hasRunControl).toBe(false);

    const team = deriveCapabilities(
      { subject: 'joachim@datazoo.de', is_admin: true, tenant: 'datazoo' },
      DATAZOO_TEAM_TOOLS,
    );
    expect(team.hasInbox).toBe(true);
    expect(team.hasCaptureEvent).toBe(true);
    expect(team.hasAssignEvent).toBe(true);
    expect(team.hasRunControl).toBe(true);
  });
});

describe('Phase 3B wire contracts', () => {
  it('builds manual trigger event matching editors/vscode/src/start/startEvent.ts verbatim', () => {
    const ev = buildManualTriggerEvent({
      skill: 'vendor',
      pageId: 'instances/vendor/nordic-freight',
      mode: 'plan',
      harness: 'claude-code',
    });
    expect(ev).toEqual({
      label_skill: 'vendor',
      instance_page_id: 'instances/vendor/nordic-freight',
      source: 'workbench',
      mime: 'text/plain',
      title: 'nordic-freight',
      body: 'Started from the workbench.',
      provenance: {
        manual: { mode: 'plan', harness: 'claude-code' },
        requires: { harness: 'claude-code' },
      },
    });

    const unassigned = buildManualTriggerEvent({
      skill: 'workshop',
      mode: 'run',
    });
    expect(unassigned.instance_page_id).toBeUndefined();
    expect(unassigned.title).toBe('Started from the workbench');
    expect(unassigned.provenance).toEqual({ manual: { mode: 'run' } });

    const approved = buildApprovalEvent({
      skill: 'vendor',
      pageId: 'instances/vendor/nordic-freight',
      planRunId: 'run-plan-7',
      harness: 'claude-code',
    });
    expect(approved).toEqual({
      label_skill: 'vendor',
      instance_page_id: 'instances/vendor/nordic-freight',
      source: 'workbench',
      mime: 'text/plain',
      title: 'nordic-freight',
      body: 'Started from the workbench.',
      provenance: {
        manual: {
          mode: 'run',
          harness: 'claude-code',
          approved_plan_run_id: 'run-plan-7',
        },
      },
    });
    expect(() => buildApprovalEvent({ skill: 'vendor', planRunId: '' })).toThrow();
  });

  it('builds escurel:run-control events matching tools_control.rs verbatim and validates inputs', () => {
    const cancel = buildRunControlEvent({ action: 'cancel', runId: 'run-42', reason: 'stop' });
    expect(cancel).toEqual({
      label_skill: 'escurel:run-control',
      kind: 'system',
      source: 'workbench',
      mime: 'application/json',
      body: JSON.stringify({ action: 'cancel', run_id: 'run-42', reason: 'stop' }),
    });

    const inject = buildRunControlEvent({ action: 'inject', runId: 'run-42', text: 'Check SLA!' });
    expect(JSON.parse(inject.body ?? '{}')).toEqual({
      action: 'inject',
      run_id: 'run-42',
      text: 'Check SLA!',
    });

    const requeue = buildRunControlEvent({ action: 'requeue', eventId: 'evt-dead-1' });
    expect(JSON.parse(requeue.body ?? '{}')).toEqual({
      action: 'requeue',
      event_id: 'evt-dead-1',
    });

    const pause = buildRunControlEvent({ action: 'pause' });
    expect(JSON.parse(pause.body ?? '{}')).toEqual({ action: 'pause' });

    expect(() => buildRunControlEvent({ action: 'inject', runId: 'run-42', text: '   ' })).toThrow();
    expect(() => buildRunControlEvent({ action: 'cancel', runId: '' })).toThrow();
    expect(() => buildRunControlEvent({ action: 'requeue', eventId: '' })).toThrow();
  });

  it('sends run control and polls escurel:run-control-result until matching outcome arrives', async () => {
    let polls = 0;
    const listEvents = vi.fn(async (req: Record<string, unknown>) => {
      polls += 1;
      expect(req.label_skill).toBe('escurel:run-control-result');
      expect(req.newest_first).toBe(true);
      expect(req.include_system).toBe(true);
      expect(req.limit).toBe(50);
      if (polls === 1) return { events: [], has_more: false };
      return {
        events: [
          {
            event_id: 'evt-res-1',
            at: '2026-12-21T09:00:01Z',
            source: 'runner',
            mime: 'application/json',
            label_skill: 'escurel:run-control-result',
            instance_page_id: null,
            status: 'processed',
            title: 'run-control-result',
            body: JSON.stringify({
              action: 'retry',
              outcome: 'requeued',
              run_id: 'run-42',
              new_run_id: 'run-43',
            }),
            provenance: { control: { request_event_id: 'evt-ctrl-99' } },
            kind: 'system',
            root_event_id: null,
            run_id: 'run-42',
          },
        ],
        has_more: false,
      };
    });
    const captureEvent = vi.fn(async () => ({ event_id: 'evt-ctrl-99', status: 'inbox' }));

    const outcome = await sendRunControlViaTransport(
      {
        captureEvent,
        listEvents,
      } as never,
      { action: 'retry', runId: 'run-42' },
      { timeoutMs: 2_000, intervalMs: 1, sleep: async () => undefined },
    );

    expect(captureEvent).toHaveBeenCalledTimes(1);
    expect(outcome).toEqual({
      kind: 'result',
      result: {
        action: 'retry',
        outcome: 'requeued',
        runId: 'run-42',
        detail: null,
        newRunId: 'run-43',
        requestEventId: 'evt-ctrl-99',
      },
    });
  });

  it('TauriTransport forwards listInbox(include_diagnostics), captureEvent, and assignEvent', async () => {
    const seen: Array<{ name: string; args: Record<string, unknown> }> = [];
    const invoke = vi.fn(async (_cmd: string, payload: Record<string, unknown> = {}) => {
      const params = (payload.params ?? {}) as { name: string; arguments: Record<string, unknown> };
      seen.push({ name: params.name, args: params.arguments });
      if (params.name === 'list_inbox') return { structuredContent: DATAZOO_INBOX_PAGE };
      if (params.name === 'capture_event') return { structuredContent: { event_id: 'evt-new-1', status: 'inbox' } };
      if (params.name === 'assign_event') {
        return { structuredContent: { event_id: 'evt-1', instance_page_id: 'instances/workshop/anofox-kickoff', status: 'processed' } };
      }
      return { structuredContent: { events: [], has_more: false } };
    });

    const t = new TauriTransport({ workspace: 'personal', invoke });
    const inbox = await t.listInbox({ include_diagnostics: true, limit: 25 });
    expect(inbox.events.length).toBeGreaterThanOrEqual(3);
    expect(inbox.diagnostics).toBeDefined();

    const cap = await t.captureEvent(buildManualTriggerEvent({ skill: 'vendor', mode: 'run' }));
    expect(cap.event_id).toBe('evt-new-1');

    const asg = await t.assignEvent('evt-1', 'instances/workshop/anofox-kickoff');
    expect(asg.status).toBe('processed');

    expect(seen).toEqual([
      { name: 'list_inbox', args: { include_diagnostics: true, limit: 25 } },
      {
        name: 'capture_event',
        args: buildManualTriggerEvent({ skill: 'vendor', mode: 'run' }) as unknown as Record<string, unknown>,
      },
      {
        name: 'assign_event',
        args: { event_id: 'evt-1', instance_page_id: 'instances/workshop/anofox-kickoff' },
      },
    ]);
  });

  it('VsCodeTransport and McpAppTransport expose captureEvent, assignEvent, and sendRunControl', async () => {
    const listeners: Array<(e: MessageEvent) => void> = [];
    const messenger = {
      postMessage: vi.fn((msg: { requestId: string; method: string }) => {
        const result =
          msg.method === 'capture_event'
            ? { event_id: 'evt-vsc-1' }
            : msg.method === 'assign_event'
              ? { event_id: 'evt-vsc-1', instance_page_id: 'instances/vendor/nordic-freight', status: 'processed' }
              : { events: [], has_more: false };
        queueMicrotask(() => {
          for (const l of listeners) {
            l({ data: { type: 'escurel-transport-response', requestId: msg.requestId, result } } as MessageEvent);
          }
        });
      }),
    };
    const vsc = new VsCodeTransport(messenger, {
      addEventListener: (_t, fn) => listeners.push(fn),
      removeEventListener: () => undefined,
    });
    expect((await vsc.captureEvent({ label_skill: 'vendor' })).event_id).toBe('evt-vsc-1');
    expect((await vsc.assignEvent('evt-vsc-1', 'instances/vendor/nordic-freight')).status).toBe('processed');
    expect(typeof vsc.sendRunControl).toBe('function');

    const mcpListeners: Array<(e: MessageEvent) => void> = [];
    const parent = {
      postMessage: vi.fn((msg: { id: number; params?: { name?: string } }) => {
        const name = msg.params?.name;
        const result =
          name === 'capture_event'
            ? { structuredContent: { event_id: 'evt-mcp-1' } }
            : name === 'assign_event'
              ? { structuredContent: { event_id: 'evt-mcp-1', instance_page_id: 'instances/vendor/nordic-freight', status: 'processed' } }
              : { structuredContent: { events: [], has_more: false } };
        queueMicrotask(() => {
          for (const l of mcpListeners) {
            l({ source: parent, data: { jsonrpc: '2.0', id: msg.id, result } } as unknown as MessageEvent);
          }
        });
      }),
    };
    const mcp = new McpAppTransport({
      targetWindow: {
        parent,
        addEventListener: (_t, fn) => mcpListeners.push(fn),
        removeEventListener: () => undefined,
      },
    });
    expect((await mcp.captureEvent({ label_skill: 'vendor' })).event_id).toBe('evt-mcp-1');
    expect((await mcp.assignEvent('evt-mcp-1', 'instances/vendor/nordic-freight')).status).toBe('processed');
    expect(typeof mcp.sendRunControl).toBe('function');
  });
});
