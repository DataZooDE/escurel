import { describe, expect, it, vi } from 'vitest';
import { dispatchInspectorRequest } from '../../src/inspector/dispatch';

describe('InspectorController transport dispatcher', () => {
  it('routes allow-listed tools/list and tool calls cleanly', async () => {
    const client = {
      listTools: vi.fn(async () => [{ name: 'whoami', scope: 'agent' }]),
      callTool: vi.fn(async () => ({ runtimes: [{ runner_id: 'anofox-runner-eu1' }] })),
    };

    const toolsRes = await dispatchInspectorRequest(client, {
      type: 'escurel-transport-request',
      requestId: 'r1',
      method: 'tools/list',
      params: {},
    });
    expect(toolsRes?.result).toEqual({ tools: [{ name: 'whoami', scope: 'agent' }] });

    const rtRes = await dispatchInspectorRequest(client, {
      type: 'escurel-transport-request',
      requestId: 'r2',
      method: 'list_runtimes',
      params: {},
    });
    expect(rtRes?.result).toEqual({ runtimes: [{ runner_id: 'anofox-runner-eu1' }] });
    expect(client.callTool).toHaveBeenCalledWith('list_runtimes', {});
  });

  it('rejects methods outside the Inspector allow-list without calling the gateway', async () => {
    const client = {
      listTools: vi.fn(async () => []),
      callTool: vi.fn(async () => ({})),
    };
    const res = await dispatchInspectorRequest(client, {
      type: 'escurel-transport-request',
      requestId: 'r3',
      method: 'delete_credential',
      params: { name: 'duckdb-sop-prod' },
    });
    expect(res?.error?.code).toBe(-32601);
    expect(client.callTool).not.toHaveBeenCalled();
  });
});
