import { afterEach, describe, expect, it, vi } from 'vitest';
import { createServer, type IncomingMessage, type Server } from 'node:http';
import { WebSocketServer, type WebSocket } from 'ws';
import * as vscode from 'vscode';
import { EscurelClient } from '../../src/client';
import {
  mcpUrl,
  readyzUrl,
  validateWorkspaceName,
  wsUrl,
} from '../../src/client/transport';
import { EventSocket } from '../../src/client/ws';
import {
  WorkspaceSwitcher,
  fetchGatewayReadyz,
  formatWorkspaceStatusText,
  parseGatewayWorkspaces,
  switchWorkspaceCommand,
} from '../../src/workspace/switcher';

const servers: Server[] = [];
afterEach(async () => {
  for (const s of servers.splice(0)) {
    await new Promise<void>((r) => s.close(() => r()));
  }
});

describe('workspace URL routing', () => {
  it('uses default root paths when workspace is empty or whitespace', () => {
    expect(mcpUrl('http://127.0.0.1:8080').toString()).toBe('http://127.0.0.1:8080/mcp');
    expect(mcpUrl('http://127.0.0.1:8080/', '').toString()).toBe('http://127.0.0.1:8080/mcp');
    expect(wsUrl('http://127.0.0.1:8080', '   ').toString()).toBe('ws://127.0.0.1:8080/ws');
    expect(wsUrl('https://gw.example', '').toString()).toBe('wss://gw.example/ws');
    expect(readyzUrl('http://127.0.0.1:8080', '').toString()).toBe('http://127.0.0.1:8080/readyz');
  });

  it('routes to /w/<workspace>/{mcp,ws,readyz} when workspace is set', () => {
    expect(mcpUrl('http://127.0.0.1:8080', 'acme-team').toString()).toBe(
      'http://127.0.0.1:8080/w/acme-team/mcp',
    );
    expect(wsUrl('http://127.0.0.1:8080', 'acme-team').toString()).toBe(
      'ws://127.0.0.1:8080/w/acme-team/ws',
    );
    expect(readyzUrl('http://127.0.0.1:8080', 'acme-team').toString()).toBe(
      'http://127.0.0.1:8080/w/acme-team/readyz',
    );
  });

  it('safely encodes workspace names and blocks path traversal', () => {
    expect(() => mcpUrl('http://127.0.0.1:8080', '../admin')).toThrow(/workspace/i);
    expect(() => wsUrl('http://127.0.0.1:8080', 'a/b')).toThrow(/workspace/i);
  });

  it('routes EscurelClient MCP requests and EventSocket WS upgrades through /w/<workspace>/', async () => {
    const httpPaths: string[] = [];
    const wsPaths: string[] = [];
    const wss = new WebSocketServer({ noServer: true });
    const srv: Server = createServer((req, res) => {
      httpPaths.push(req.url ?? '');
      let raw = '';
      req.on('data', (c) => (raw += c));
      req.on('end', () => {
        if (req.method === 'GET') return void res.writeHead(405).end();
        const msg = JSON.parse(raw) as { id?: unknown; method: string };
        if (msg.method === 'initialize') {
          return void res.writeHead(200, { 'content-type': 'application/json' }).end(
            JSON.stringify({
              jsonrpc: '2.0',
              id: msg.id,
              result: {
                protocolVersion: '2025-03-26',
                capabilities: { tools: { listChanged: false } },
                serverInfo: { name: 'escurel', version: 'test' },
              },
            }),
          );
        }
        if (msg.method.startsWith('notifications/')) return void res.writeHead(202).end();
        if (msg.method === 'tools/call') {
          return void res.writeHead(200, { 'content-type': 'application/json' }).end(
            JSON.stringify({
              jsonrpc: '2.0',
              id: msg.id,
              result: { structuredContent: { skills: [] } },
            }),
          );
        }
        res.writeHead(404).end();
      });
    });
    srv.on('upgrade', (req: IncomingMessage, socket, head) => {
      wsPaths.push(req.url ?? '');
      wss.handleUpgrade(req, socket, head, (ws: WebSocket) => {
        ws.on('message', () => undefined);
      });
    });
    servers.push(srv);
    await new Promise<void>((r) => srv.listen(0, '127.0.0.1', r));
    const { port } = srv.address() as { port: number };
    const url = `http://127.0.0.1:${port}`;

    const client = new EscurelClient({
      gatewayUrl: url,
      workspace: 'acme-team',
      tokens: { get: async () => 'tok' },
    });
    await client.listSkills();
    expect(httpPaths.every((p) => p === '/w/acme-team/mcp')).toBe(true);
    await client.close();

    const sock = new EventSocket({
      gatewayUrl: url,
      workspace: 'acme-team',
      tokens: { get: async () => 'tok' },
      onEvent: () => undefined,
      onWarning: () => undefined,
      onError: () => undefined,
    });
    sock.connect();
    const deadline = Date.now() + 3000;
    while (wsPaths.length === 0 && Date.now() < deadline) {
      await new Promise((r) => setTimeout(r, 10));
    }
    sock.close();
    wss.close();
    expect(wsPaths).toEqual(['/w/acme-team/ws']);
  });
});

describe('multi-workspace discovery & switcher', () => {
  it('parses local multi-workspace /readyz response with default and conflict counts', () => {
    const parsed = parseGatewayWorkspaces({
      ready: true,
      default_workspace: 'personal',
      workspaces: {
        personal: {
          ready: true,
          notices: [],
          components: { embedding_provider: 'openai' },
          watch: { conflicts: [] },
        },
        'acme-team': {
          ready: false,
          notices: ['semantic_search_disabled'],
          components: {
            embedding_provider: 'zero',
            watch: { conflicts: ['projektplan.conflict-mac-1.md'] },
          },
        },
      },
    });
    expect(parsed.defaultWorkspace).toBe('personal');
    expect(parsed.workspaces).toEqual([
      {
        name: 'personal',
        isDefault: true,
        ready: true,
        notices: [],
        conflictCount: 0,
        embeddingProvider: 'openai',
      },
      {
        name: 'acme-team',
        isDefault: false,
        ready: false,
        notices: ['semantic_search_disabled'],
        conflictCount: 1,
        embeddingProvider: 'zero',
      },
    ]);
  });

  it('fetches /readyz even when status is 503 degraded', async () => {
    const srv = createServer((req, res) => {
      if (req.url === '/readyz') {
        res.writeHead(503, { 'content-type': 'application/json' }).end(
          JSON.stringify({
            ready: false,
            default_workspace: 'personal',
            workspaces: {
              personal: { ready: false, notices: ['semantic_search_disabled'], components: {} },
            },
          }),
        );
        return;
      }
      res.writeHead(404).end();
    });
    servers.push(srv);
    await new Promise<void>((r) => srv.listen(0, '127.0.0.1', r));
    const { port } = srv.address() as { port: number };
    const report = await fetchGatewayReadyz(`http://127.0.0.1:${port}`, {
      get: async () => undefined,
    });
    expect(report?.default_workspace).toBe('personal');
    expect(Object.keys(report?.workspaces ?? {})).toEqual(['personal']);
  });

  it('formats status bar text with active workspace and conflict count badge', () => {
    expect(
      formatWorkspaceStatusText({
        activeWorkspace: '',
        defaultWorkspace: 'personal',
        conflictCount: 0,
      }),
    ).toBe('$(layers) Escurel: personal');
    expect(
      formatWorkspaceStatusText({
        activeWorkspace: 'acme-team',
        defaultWorkspace: 'personal',
        conflictCount: 2,
      }),
    ).toBe('$(layers) Escurel: acme-team $(warning) 2');
    expect(
      formatWorkspaceStatusText({
        activeWorkspace: '',
        defaultWorkspace: undefined,
        conflictCount: 0,
      }),
    ).toBe('$(layers) Escurel: default');
  });

  it('switches workspace via QuickPick and updates global escurel.workspace setting', async () => {
    const updateWorkspace = vi.fn(async () => undefined);
    const picked = await switchWorkspaceCommand({
      gatewayUrl: () => 'http://127.0.0.1:8080',
      tokens: { get: async () => 'tok' },
      activeWorkspace: () => 'personal',
      fetchReadyz: async () => ({
        ready: true,
        default_workspace: 'personal',
        workspaces: {
          personal: { ready: true, notices: [], components: {} },
          'acme-team': { ready: true, notices: [], components: {} },
        },
      }),
      pickWorkspace: async (items) => items.find((i) => i.workspace === 'acme-team'),
      setWorkspaceSetting: updateWorkspace,
    });
    expect(picked).toBe('acme-team');
    expect(updateWorkspace).toHaveBeenCalledWith('acme-team');
  });

  it('creates a status bar item and updates its text and conflict count on refreshStatus', async () => {
    const srv = createServer((req, res) => {
      if (req.url === '/readyz') {
        res.writeHead(200, { 'content-type': 'application/json' }).end(
          JSON.stringify({
            ready: true,
            default_workspace: 'personal',
            workspaces: {
              personal: { ready: true, notices: [], components: {} },
              'acme-team': {
                ready: true,
                notices: [],
                watch: { conflicts: ['doc.conflict-bob-1.md', 'doc (1).md'] },
              },
            },
          }),
        );
        return;
      }
      res.writeHead(404).end();
    });
    servers.push(srv);
    await new Promise<void>((r) => srv.listen(0, '127.0.0.1', r));
    const { port } = srv.address() as { port: number };

    const statusItem = {
      text: '',
      tooltip: '',
      command: '',
      show: vi.fn(),
      dispose: vi.fn(),
    };
    (vscode as unknown as { StatusBarAlignment: { Left: number } }).StatusBarAlignment = {
      Left: 1,
    };
    (
      vscode.window as unknown as { createStatusBarItem: () => typeof statusItem }
    ).createStatusBarItem = () => statusItem;

    const changed = new vscode.EventEmitter<void>();
    let currentWs = '';
    const switcher = new WorkspaceSwitcher({
      gatewayUrl: () => `http://127.0.0.1:${port}`,
      workspace: () => currentWs,
      tokens: { get: async () => undefined },
      onDidChange: changed.event,
    });
    await switcher.refreshStatus();
    expect(statusItem.show).toHaveBeenCalled();
    expect(statusItem.command).toBe('escurel.switchWorkspace');
    expect(statusItem.text).toBe('$(layers) Escurel: personal');

    currentWs = 'acme-team';
    await switcher.refreshStatus();
    expect(statusItem.text).toBe('$(layers) Escurel: acme-team $(warning) 2');
    switcher.dispose();
  });

  it('aligns workspace name validation with Rust ^[a-z0-9_-]{1,64}$ and wires InputBox validateInput', async () => {
    expect(validateWorkspaceName('personal')).toBe('personal');
    expect(validateWorkspaceName('acme_team-01')).toBe('acme_team-01');
    expect(validateWorkspaceName('a'.repeat(64))).toBe('a'.repeat(64));
    expect(validateWorkspaceName('   ')).toBeUndefined();

    for (const bad of ['Acme Team', 'acme.team', 'a'.repeat(65), '../admin', 'a/b', 'ws?x=1']) {
      expect(() => validateWorkspaceName(bad)).toThrow(/workspace/i);
    }

    let capturedOptions: vscode.InputBoxOptions | undefined;
    (
      vscode.window as unknown as {
        showInputBox: (opts?: vscode.InputBoxOptions) => Promise<string | undefined>;
      }
    ).showInputBox = async (opts) => {
      capturedOptions = opts;
      return 'acme-team';
    };

    const setSetting = vi.fn(async () => undefined);
    const chosen = await switchWorkspaceCommand({
      gatewayUrl: () => 'http://127.0.0.1:8080',
      tokens: { get: async () => undefined },
      activeWorkspace: () => 'personal',
      fetchReadyz: async () => undefined,
      setWorkspaceSetting: setSetting,
    });
    expect(chosen).toBe('acme-team');
    expect(capturedOptions?.validateInput?.('Acme Team')).toMatch(/workspace|lowercase/i);
    expect(capturedOptions?.validateInput?.('acme.team')).toMatch(/workspace|lowercase/i);
    expect(capturedOptions?.validateInput?.('a'.repeat(65))).toMatch(/workspace|64/i);
    expect(capturedOptions?.validateInput?.('acme-team')).toBeUndefined();
    expect(capturedOptions?.validateInput?.('')).toBeUndefined();
  });

  it('models conflictCount as undefined on readyz transport error and discards stale-epoch updates', async () => {
    expect(
      formatWorkspaceStatusText({
        activeWorkspace: 'personal',
        defaultWorkspace: 'personal',
        conflictCount: undefined,
      }),
    ).toBe('$(layers) Escurel: personal $(warning) ?');

    const statusItem = {
      text: '',
      tooltip: '',
      command: '',
      show: vi.fn(),
      dispose: vi.fn(),
    };
    (vscode as unknown as { StatusBarAlignment: { Left: number } }).StatusBarAlignment = {
      Left: 1,
    };
    (
      vscode.window as unknown as { createStatusBarItem: () => typeof statusItem }
    ).createStatusBarItem = () => statusItem;

    const changed = new vscode.EventEmitter<void>();
    let epoch = 1;
    let resolveReadyz!: (v: unknown) => void;
    const srv = createServer((req, res) => {
      if (req.url === '/readyz') {
        resolveReadyz = (body) =>
          res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify(body));
        return;
      }
      res.writeHead(503).end();
    });
    servers.push(srv);
    await new Promise<void>((r) => srv.listen(0, '127.0.0.1', r));
    const { port } = srv.address() as { port: number };

    const switcher = new WorkspaceSwitcher({
      gatewayUrl: () => `http://127.0.0.1:${port}`,
      workspace: () => 'personal',
      tokens: { get: async () => undefined },
      onDidChange: changed.event,
      epoch: () => epoch,
      autoRefresh: false,
    });

    // Simulate slow pre-switch refreshStatus completing after epoch advances.
    const slowRefresh = switcher.refreshStatus();
    await new Promise((r) => setTimeout(r, 30));
    epoch = 2;
    switcher.setConflictCount(0, 2);
    resolveReadyz({
      ready: true,
      default_workspace: 'personal',
      workspaces: {
        personal: {
          ready: true,
          watch: { path: '/tmp/ws', conflicts: [{ path: 'stale.conflict-1.md', kind: 'escurel_conflict', detected_at: '2026-12-19T00:00:00Z' }] },
        },
      },
    });
    await slowRefresh;
    expect(statusItem.text).toBe('$(layers) Escurel: personal');

    // Stale setConflictCount for epoch 1 is also discarded.
    switcher.setConflictCount(5, 1);
    expect(statusItem.text).toBe('$(layers) Escurel: personal');

    // Transport error sets conflictCount to undefined (rendered as ?), not 0.
    const switcherErr = new WorkspaceSwitcher({
      gatewayUrl: () => 'http://127.0.0.1:1',
      workspace: () => 'personal',
      tokens: { get: async () => undefined },
      onDidChange: changed.event,
      epoch: () => epoch,
      autoRefresh: false,
    });
    await switcherErr.refreshStatus();
    expect(statusItem.text).toBe('$(layers) Escurel: personal $(warning) ?');
    switcher.dispose();
    switcherErr.dispose();
  });
});
