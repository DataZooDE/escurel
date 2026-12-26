import { afterEach, describe, expect, it, vi } from 'vitest';
import { createServer, type IncomingMessage, type Server } from 'node:http';
import * as vscode from 'vscode';
import { WebSocketServer, type WebSocket } from 'ws';
import { LiveViewSocket } from '../../src/liveView';
import type { Services } from '../../src/services';

/**
 * A stand-in for the per-window wiring. Only the three things the socket reads.
 */
function servicesStub(): Services {
  return {
    gatewayUrl: 'http://127.0.0.1:1',
    auth: { refresher: { get: async () => undefined } },
    onDidChange: () => ({ dispose: () => undefined }),
  } as unknown as Services;
}

const cleanup: Array<() => Promise<void> | void> = [];
afterEach(async () => {
  for (const fn of cleanup.splice(0)) await fn();
});

describe('LiveViewSocket', () => {
  it('refuses a filter that is not lineage-scoped', () => {
    // Only `root_event_id` and `run_id` make a subscription lineage-scoped, and
    // only a lineage-scoped one resumes by log position and replays every status.
    // Anything else resumes inbox-only, so a thread built on it would silently
    // miss the run events it exists to show. Refusing beats degrading.
    expect(
      () =>
        new LiveViewSocket(
          servicesStub(),
          { label_skill: 'escurel:run' } as unknown as { run_id: string },
          () => undefined,
          () => undefined,
        ),
    ).toThrow(/root_event_id or run_id/);
  });

  it('accepts a thread scope and a run scope', () => {
    const made: LiveViewSocket[] = [];
    for (const filters of [{ root_event_id: 'ev-1' }, { run_id: 'run-1' }] as const) {
      const s = new LiveViewSocket(servicesStub(), filters, vi.fn(), vi.fn());
      made.push(s);
    }
    expect(made).toHaveLength(2);
    for (const s of made) s.dispose();
  });

  it('resets lastEventId when Services.epoch changes (workspace switch)', async () => {
    const subscribes: Array<{ url: string; since?: string }> = [];
    const wss = new WebSocketServer({ noServer: true });
    let activeWs: WebSocket | undefined;
    const srv: Server = createServer((_req, res) => res.writeHead(404).end());
    srv.on('upgrade', (req: IncomingMessage, socket, head) => {
      const url = req.url ?? '';
      wss.handleUpgrade(req, socket, head, (ws) => {
        activeWs = ws;
        ws.on('message', (data) => {
          const frame = JSON.parse(String(data)) as {
            type: string;
            subscription_id?: number;
            since_event_id?: string;
          };
          if (frame.type === 'event_subscribe') {
            subscribes.push({ url, since: frame.since_event_id });
            ws.send(
              JSON.stringify({
                type: 'event_subscribe_ack',
                subscription_id: frame.subscription_id,
              }),
            );
          }
        });
      });
    });
    await new Promise<void>((r) => srv.listen(0, '127.0.0.1', r));
    const { port } = srv.address() as { port: number };

    const emitter = new vscode.EventEmitter<void>();
    let epoch = 1;
    let workspace = 'ws-a';
    const services = {
      get epoch() {
        return epoch;
      },
      get gatewayUrl() {
        return `http://127.0.0.1:${port}`;
      },
      get workspace() {
        return workspace;
      },
      tokens: { get: async () => undefined },
      auth: { refresher: { get: async () => undefined } },
      onDidChange: emitter.event,
    } as unknown as Services;

    const live = new LiveViewSocket(services, { root_event_id: 'root-1' }, vi.fn(), vi.fn());
    cleanup.push(async () => {
      live.dispose();
      activeWs?.close();
      wss.close();
      await new Promise<void>((r) => srv.close(() => r()));
    });

    const waitUntil = async (pred: () => boolean) => {
      const end = Date.now() + 3000;
      while (!pred()) {
        if (Date.now() > end) throw new Error('timed out');
        await new Promise((r) => setTimeout(r, 10));
      }
    };

    await waitUntil(() => subscribes.length === 1);
    activeWs!.send(
      JSON.stringify({
        type: 'event',
        subscription_id: 1,
        event: { event_id: 'ev-from-ws-a' },
      }),
    );
    await new Promise((r) => setTimeout(r, 20));

    // Switch workspace (epoch increments): lastEventId MUST be reset so ws-b does NOT get since_event_id!
    workspace = 'ws-b';
    epoch = 2;
    emitter.fire();
    await waitUntil(() => subscribes.length === 2);

    expect(subscribes[0]).toEqual({ url: '/w/ws-a/ws', since: undefined });
    expect(subscribes[1]).toEqual({ url: '/w/ws-b/ws', since: undefined });
  });
});
