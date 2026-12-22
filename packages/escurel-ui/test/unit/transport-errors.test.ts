import { describe, expect, it, vi } from 'vitest';
import { EscurelRpcError, McpAppTransport, TauriTransport, VsCodeTransport } from '../../src/transport';

function mcpHost() {
  const listeners = new Set<(event: MessageEvent) => void>();
  const sent: Array<Record<string, unknown>> = [];
  const parent = { postMessage: (m: unknown) => void sent.push(m as Record<string, unknown>) };
  const win = {
    parent,
    addEventListener: (_: string, cb: (event: MessageEvent) => void) => void listeners.add(cb),
    removeEventListener: (_: string, cb: (event: MessageEvent) => void) => void listeners.delete(cb),
  };
  const post = (data: unknown, source: unknown = parent) => {
    for (const cb of listeners) cb({ data, source } as unknown as MessageEvent);
  };
  return { transport: new McpAppTransport({ targetWindow: win }), sent, post };
}

const absent = { code: -32000, message: 'no transcript', data: { code: 'transcript_absent' } };

describe('structured RPC errors (UI-11)', () => {
  it('MCP App transport keeps data.code', async () => {
    const { transport, post } = mcpHost();
    const call = transport.fetchRunTranscript('r1');
    post({ jsonrpc: '2.0', id: 1, error: absent });
    await expect(call).rejects.toMatchObject({ code: 'transcript_absent', message: 'no transcript' });
    await expect(call).rejects.toBeInstanceOf(EscurelRpcError);
  });

  it('VS Code transport keeps data.code', async () => {
    let listener: ((e: MessageEvent) => void) | undefined;
    const sent: Array<{ requestId: string }> = [];
    const t = new VsCodeTransport(
      { postMessage: (m) => void sent.push(m as { requestId: string }) },
      { addEventListener: (_, cb) => void (listener = cb), removeEventListener: () => undefined },
    );
    const call = t.fetchRunTranscript!('r1');
    listener!({ data: { type: 'escurel-transport-response', requestId: sent[0]!.requestId, error: absent } } as MessageEvent);
    await expect(call).rejects.toMatchObject({ code: 'transcript_absent' });
  });

  it('Desktop transport keeps the code Rust returns and still reads plain strings', async () => {
    const structured = new TauriTransport({
      workspace: 'w',
      invoke: () => Promise.reject({ message: 'no transcript', code: 'transcript_absent' }),
    });
    await expect(structured.fetchRunTranscript!('r1')).rejects.toMatchObject({ code: 'transcript_absent', message: 'no transcript' });
    const plain = new TauriTransport({ workspace: 'w', invoke: () => Promise.reject('daemon is down') });
    await expect(plain.whoami()).rejects.toThrow('daemon is down');
  });
});

describe('MCP Apps bridge (UI-18)', () => {
  it('unwraps a tool result once and reports isError instead of throwing', () => {
    const { transport, post } = mcpHost();
    const seen = vi.fn();
    transport.onToolResult(seen);
    const result = (params: unknown) => post({ jsonrpc: '2.0', method: 'ui/notifications/tool-result', params });
    result({ content: [], structuredContent: { run_id: 'r1' } });
    result({ content: [{ type: 'text', text: '{"page_id":"p1"}' }] });
    result({ isError: true, content: [{ type: 'text', text: 'page not found' }] });
    expect(seen.mock.calls.map((c) => c[0])).toEqual([
      { data: { run_id: 'r1' } },
      { data: { page_id: 'p1' } },
      { error: expect.objectContaining({ message: 'page not found' }) },
    ]);
  });

  it('answers ui/resource-teardown even when its id equals one of our pending calls', () => {
    const { transport, sent, post } = mcpHost();
    void transport.whoami();
    post({ jsonrpc: '2.0', id: 1, method: 'ui/resource-teardown', params: {} });
    expect(sent.at(-1)).toEqual({ jsonrpc: '2.0', id: 1, result: {} });
  });

  it('accepts messages only from the parent window', () => {
    const { transport, post } = mcpHost();
    const seen = vi.fn();
    transport.onToolInput(seen);
    const msg = { jsonrpc: '2.0', method: 'ui/notifications/tool-input', params: { arguments: {} } };
    post(msg, null);
    post(msg, {});
    expect(seen).not.toHaveBeenCalled();
    post(msg);
    expect(seen).toHaveBeenCalledOnce();
  });
});
