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

  it('preserves description, annotations, and _meta.ui.resourceUri from tools/list', async () => {
    const client = {
      listTools: vi.fn(async () => [
        {
          name: 'expand',
          scope: 'agent',
          description: 'Read frontmatter, body, and outbound wikilinks.',
          annotations: { readOnlyHint: true, idempotentHint: true, destructiveHint: false },
          _meta: { escurel: { execution: 'deterministic' }, ui: { resourceUri: 'ui://escurel/page.html' } },
        },
      ]),
      callTool: vi.fn(async () => ({})),
    };
    const res = await dispatchInspectorRequest(client, {
      type: 'escurel-transport-request',
      requestId: 'r4',
      method: 'tools/list',
      params: {},
    });
    const tools = (res?.result as { tools: Array<Record<string, unknown>> }).tools;
    expect(tools[0]?.description).toBe('Read frontmatter, body, and outbound wikilinks.');
    expect(tools[0]?.annotations).toMatchObject({ readOnlyHint: true, idempotentHint: true });
    expect(tools[0]?._meta).toMatchObject({ ui: { resourceUri: 'ui://escurel/page.html' } });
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

  it('allows list_inbox, capture_event, and assign_event through the shared dispatcher', async () => {
    const client = {
      listTools: vi.fn(async () => []),
      callTool: vi.fn(async (tool: string) => ({ ok: true, tool })),
    };
    for (const [idx, method] of ['list_inbox', 'capture_event', 'assign_event'].entries()) {
      const res = await dispatchInspectorRequest(client, {
        type: 'escurel-transport-request',
        requestId: `p3-${idx}`,
        method,
        params: method === 'list_inbox' ? { include_diagnostics: true } : {},
      });
      expect(res?.error).toBeUndefined();
      expect(res?.result).toEqual({ ok: true, tool: method });
    }
    expect(client.callTool).toHaveBeenCalledTimes(3);
  });

  it('rejects update_page by default but allows it when passed in extraAllowed for Inbox Create & Assign', async () => {
    const client = {
      listTools: vi.fn(async () => []),
      callTool: vi.fn(async () => ({ ok: true })),
    };
    const denied = await dispatchInspectorRequest(client, {
      type: 'escurel-transport-request',
      requestId: 'u1',
      method: 'update_page',
      params: { page_id: 'markdown/instances/note/x.md', content: '# X', base_sha256: '' },
    });
    expect(denied?.error?.code).toBe(-32601);
    expect(client.callTool).not.toHaveBeenCalled();

    const allowed = await dispatchInspectorRequest(
      client,
      {
        type: 'escurel-transport-request',
        requestId: 'u2',
        method: 'update_page',
        params: { page_id: 'markdown/instances/note/x.md', content: '# X', base_sha256: '' },
      },
      new Set(['update_page']),
    );
    expect(allowed?.error).toBeUndefined();
    expect(allowed?.result).toEqual({ ok: true });
    expect(client.callTool).toHaveBeenCalledTimes(1);

    const dismissed = await dispatchInspectorRequest(
      client,
      {
        type: 'escurel-transport-request',
        requestId: 'd1',
        method: 'dismiss_event',
        params: { event_id: 'evt-1' },
      },
      new Set(['update_page', 'dismiss_event']),
    );
    expect(dismissed?.error).toBeUndefined();
    expect(client.callTool).toHaveBeenCalledWith('dismiss_event', { event_id: 'evt-1' });
  });
});
