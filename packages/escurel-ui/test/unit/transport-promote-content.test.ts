import { describe, expect, it, vi } from 'vitest';
import { TauriTransport } from '../../src/transport/tauri';
import { VsCodeTransport } from '../../src/transport/vscode';
import { McpAppTransport } from '../../src/transport/mcp-app';

describe('transport promoteDraft content support', () => {
  it('TauriTransport sends draft_id only for 1-arg call and includes content when provided', async () => {
    const invoke = vi.fn(async () => ({ structuredContent: { ok: true, new_version: 'v2' } }));
    const transport = new TauriTransport({ workspace: 'personal', invoke });

    await transport.promoteDraft('draft-1');
    expect(invoke).toHaveBeenLastCalledWith('mcp_call_cmd', {
      workspace: 'personal',
      method: 'tools/call',
      params: { name: 'promote_draft', arguments: { draft_id: 'draft-1' } },
    });

    await transport.promoteDraft('draft-1', { content: '---\ntitle: "Fixed"\n---\nBody' });
    expect(invoke).toHaveBeenLastCalledWith('mcp_call_cmd', {
      workspace: 'personal',
      method: 'tools/call',
      params: {
        name: 'promote_draft',
        arguments: { draft_id: 'draft-1', content: '---\ntitle: "Fixed"\n---\nBody' },
      },
    });

    await transport.promoteDraft('draft-1', { content: '' });
    expect(invoke).toHaveBeenLastCalledWith('mcp_call_cmd', {
      workspace: 'personal',
      method: 'tools/call',
      params: { name: 'promote_draft', arguments: { draft_id: 'draft-1' } },
    });
  });

  it('VsCodeTransport sends draft_id only for 1-arg call and includes content when provided', async () => {
    const listeners = new Set<(event: MessageEvent) => void>();
    const posted: Array<{ requestId: string; method: string; params: Record<string, unknown> }> = [];
    const target = {
      addEventListener: (_t: string, cb: (event: MessageEvent) => void) => listeners.add(cb),
      removeEventListener: (_t: string, cb: (event: MessageEvent) => void) => listeners.delete(cb),
    };
    const api = {
      postMessage: (msg: unknown) => {
        const req = msg as { requestId: string; method: string; params: Record<string, unknown> };
        posted.push(req);
        queueMicrotask(() => {
          for (const cb of listeners) {
            cb({ data: { type: 'escurel-transport-response', requestId: req.requestId, result: { ok: true } } } as MessageEvent);
          }
        });
      },
    };
    const transport = new VsCodeTransport(api, target);

    await transport.promoteDraft('draft-2');
    expect(posted[0]?.method).toBe('promote_draft');
    expect(posted[0]?.params).toEqual({ draft_id: 'draft-2' });

    await transport.promoteDraft('draft-2', { content: '---\nstatus: "approved"\n---\n' });
    expect(posted[1]?.params).toEqual({ draft_id: 'draft-2', content: '---\nstatus: "approved"\n---\n' });

    await transport.promoteDraft('draft-2', {});
    expect(posted[2]?.params).toEqual({ draft_id: 'draft-2' });

    transport.dispose();
  });

  it('McpAppTransport sends draft_id only for 1-arg call and includes content when provided', async () => {
    const listeners = new Set<(event: MessageEvent) => void>();
    const sent: Array<{ id: number; method: string; params: { name: string; arguments: Record<string, unknown> } }> = [];
    const parentWindow = {
      postMessage: (msg: unknown) => {
        const req = msg as { id: number; method: string; params: { name: string; arguments: Record<string, unknown> } };
        sent.push(req);
        queueMicrotask(() => {
          for (const cb of listeners) {
            cb({
              source: parentWindow,
              data: { jsonrpc: '2.0', id: req.id, result: { structuredContent: { ok: true } } },
            } as unknown as MessageEvent);
          }
        });
      },
    };
    const selfWindow = {
      parent: parentWindow,
      addEventListener: (_t: string, cb: (event: MessageEvent) => void) => listeners.add(cb),
      removeEventListener: (_t: string, cb: (event: MessageEvent) => void) => listeners.delete(cb),
    };
    const transport = new McpAppTransport({ targetWindow: selfWindow });

    await transport.promoteDraft('draft-3');
    expect(sent[0]?.params).toEqual({ name: 'promote_draft', arguments: { draft_id: 'draft-3' } });

    await transport.promoteDraft('draft-3', { content: '---\ntitle: "Updated"\n---\nText' });
    expect(sent[1]?.params).toEqual({
      name: 'promote_draft',
      arguments: { draft_id: 'draft-3', content: '---\ntitle: "Updated"\n---\nText' },
    });

    await transport.promoteDraft('draft-3', { content: '' });
    expect(sent[2]?.params).toEqual({ name: 'promote_draft', arguments: { draft_id: 'draft-3' } });

    transport.dispose();
  });
});
