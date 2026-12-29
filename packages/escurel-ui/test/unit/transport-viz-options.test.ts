import { describe, expect, it, vi } from 'vitest';
import { TauriTransport } from '../../src/transport/tauri';
import { McpAppTransport } from '../../src/transport/mcp-app';
import { VsCodeTransport } from '../../src/transport/vscode';
import type { ExpandVizOptions } from '../../src/transport/types';

function createMockParentWindow() {
  const listeners = new Set<(event: MessageEvent) => void>();
  const sent: Array<{ jsonrpc: string; id?: number; method?: string; params?: Record<string, unknown> }> = [];
  const parentWindow = {
    postMessage: vi.fn((msg: unknown) => {
      const m = msg as (typeof sent)[number];
      sent.push(m);
      if (m.id !== undefined) {
        queueMicrotask(() => {
          for (const cb of listeners) {
            cb({
              data: { jsonrpc: '2.0', id: m.id, result: { structuredContent: { page: null, frontmatter: {}, body: '', blocks: [], wikilinks_out: [] } } },
              source: parentWindow,
            } as unknown as MessageEvent);
          }
        });
      }
    }),
  };
  const selfWindow = {
    parent: parentWindow,
    addEventListener: (type: string, cb: (event: MessageEvent) => void) => {
      if (type === 'message') listeners.add(cb);
    },
    removeEventListener: (type: string, cb: (event: MessageEvent) => void) => {
      if (type === 'message') listeners.delete(cb);
    },
    emit: (data: unknown) => {
      for (const cb of listeners) {
        cb({ data, source: parentWindow } as unknown as MessageEvent);
      }
    },
  };
  return { selfWindow, sent };
}

function createMockVsCodeHost() {
  const listeners = new Set<(event: MessageEvent) => void>();
  const posted: Array<{ type: string; requestId: string; method: string; params: Record<string, unknown> }> = [];
  const api = {
    postMessage: vi.fn((msg: unknown) => {
      const m = msg as (typeof posted)[number];
      posted.push(m);
      queueMicrotask(() => {
        for (const cb of listeners) {
          cb({
            data: {
              type: 'escurel-transport-response',
              requestId: m.requestId,
              result: { page: null, frontmatter: {}, body: '', blocks: [], wikilinks_out: [] },
            },
          } as MessageEvent);
        }
      });
    }),
  };
  const target = {
    addEventListener: (type: string, cb: (event: MessageEvent) => void) => {
      if (type === 'message') listeners.add(cb);
    },
    removeEventListener: (type: string, cb: (event: MessageEvent) => void) => {
      if (type === 'message') listeners.delete(cb);
    },
  };
  return { api, target, posted };
}

describe('transport ExpandVizOptions forwarding and backward compatibility', () => {
  const opts: ExpandVizOptions = {
    renderViz: true,
    vizTheme: 'dark',
    vizWidth: 360,
  };

  it('TauriTransport forwards ExpandVizOptions and preserves boolean renderViz', async () => {
    const invoke = vi.fn(async () => ({
      structuredContent: { page: null, frontmatter: {}, body: '', blocks: [], wikilinks_out: [] },
    }));
    const transport = new TauriTransport({ workspace: 'personal', invoke });

    await transport.expand('p1', true, false, opts);
    expect(invoke).toHaveBeenLastCalledWith('mcp_call_cmd', {
      workspace: 'personal',
      method: 'tools/call',
      params: {
        name: 'expand',
        arguments: {
          page_id: 'p1',
          full: true,
          raw: false,
          render_viz: true,
          viz_theme: 'dark',
          viz_width: 360,
        },
      },
    });

    await transport.expand('p2', true, true, true);
    expect(invoke).toHaveBeenLastCalledWith('mcp_call_cmd', {
      workspace: 'personal',
      method: 'tools/call',
      params: {
        name: 'expand',
        arguments: {
          page_id: 'p2',
          full: true,
          raw: true,
          render_viz: true,
        },
      },
    });

    await transport.expand('p3', true, false, { renderViz: false, vizTheme: 'light', vizWidth: 2000 });
    expect(invoke).toHaveBeenLastCalledWith('mcp_call_cmd', {
      workspace: 'personal',
      method: 'tools/call',
      params: {
        name: 'expand',
        arguments: {
          page_id: 'p3',
          full: true,
          raw: false,
          viz_theme: 'light',
          viz_width: 1600,
        },
      },
    });
  });

  it('McpAppTransport forwards ExpandVizOptions, boolean renderViz, and host context changes', async () => {
    const { selfWindow, sent } = createMockParentWindow();
    const transport = new McpAppTransport({ targetWindow: selfWindow });

    await transport.expand('p1', true, false, opts);
    expect(sent.at(-1)?.params).toEqual({
      name: 'expand',
      arguments: {
        page_id: 'p1',
        full: true,
        raw: false,
        render_viz: true,
        viz_theme: 'dark',
        viz_width: 360,
      },
    });

    await transport.expand('p2', true, false, true);
    expect(sent.at(-1)?.params).toEqual({
      name: 'expand',
      arguments: {
        page_id: 'p2',
        full: true,
        raw: false,
        render_viz: true,
      },
    });

    const seen: Record<string, unknown>[] = [];
    const off = transport.onHostContextChange((ctx) => seen.push(ctx));
    selfWindow.emit({
      jsonrpc: '2.0',
      method: 'ui/notifications/host-context-changed',
      params: { theme: 'dark' },
    });
    expect(seen).toEqual([{ theme: 'dark' }]);
    off();
    selfWindow.emit({
      jsonrpc: '2.0',
      method: 'ui/notifications/host-context-changed',
      params: { theme: 'light' },
    });
    expect(seen).toHaveLength(1);
    transport.dispose();
  });

  it('VsCodeTransport forwards ExpandVizOptions and preserves boolean renderViz', async () => {
    const { api, target, posted } = createMockVsCodeHost();
    const transport = new VsCodeTransport(api, target);

    await transport.expand('p1', true, true, opts);
    expect(posted.at(-1)?.params).toEqual({
      page_id: 'p1',
      full: true,
      raw: true,
      render_viz: true,
      viz_theme: 'dark',
      viz_width: 360,
    });

    await transport.expand('p2', true, false, true);
    expect(posted.at(-1)?.params).toEqual({
      page_id: 'p2',
      full: true,
      raw: false,
      render_viz: true,
    });

    await transport.expand('p3', true, false, false);
    expect(posted.at(-1)?.params).toEqual({
      page_id: 'p3',
      full: true,
      raw: false,
    });

    transport.dispose();
  });
});
