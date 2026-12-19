import { afterEach, describe, expect, it, vi } from 'vitest';
import { createServer, type Server } from 'node:http';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import * as vscode from 'vscode';
import { EscurelClient } from '../../src/client';
import {
  collectSyncConflicts,
  isConflictPageName,
  loadGatewayConflicts,
  openConflictCommand,
  parseReadyzConflicts,
  type SyncConflict,
} from '../../src/views/syncConflicts';
import { AwaitingTree } from '../../src/views/awaiting';
import { KnowledgeTree } from '../../src/views/knowledge';
import { buildAwaitingRows } from '../../src/views/awaitingModel';
import { awaitingDisplay } from '../../src/views/awaitingDisplay';

const servers: Server[] = [];
const tempDirs: string[] = [];
afterEach(async () => {
  vi.restoreAllMocks();
  for (const s of servers.splice(0)) {
    await new Promise<void>((r) => s.close(() => r()));
  }
  for (const d of tempDirs.splice(0)) {
    rmSync(d, { recursive: true, force: true });
  }
});

describe('isConflictPageName', () => {
  it('detects explicit .conflict- and OS sync conflict patterns', () => {
    expect(
      isConflictPageName('markdown/instances/note/projektplan.conflict-macbook-20261219.md'),
    ).toBe(true);
    expect(isConflictPageName('markdown/instances/note__budget.conflict-win11-1.md')).toBe(true);
    expect(isConflictPageName('markdown/instances/document/quarterly-report (1).md')).toBe(true);
    expect(isConflictPageName("notes (Alice's conflicted copy 2026-12-19).md")).toBe(true);
  });

  it('does not flag ordinary hyphenated pages or titles', () => {
    expect(isConflictPageName('markdown/instances/customer-order/order-4500123.md')).toBe(false);
    expect(isConflictPageName('markdown/instances/note/q4-2026-roadmap.md')).toBe(false);
    expect(isConflictPageName('markdown/instances/supplier-risk-analysis.md')).toBe(false);
  });
});

describe('parseReadyzConflicts', () => {
  it('extracts string and object conflict entries from watch.conflicts or components.watch.conflicts', () => {
    const fromTop = parseReadyzConflicts({
      ready: true,
      watch: {
        path: '/Users/alice/OneDrive/KB',
        conflicts: [
          'projektplan-MacBook-Pro.md',
          {
            path: '/Users/alice/OneDrive/KB/budget.conflict-win-1.md',
            page_id: 'markdown/instances/note/budget.conflict-win-1.md',
            reason: 'Concurrent edit on 2 devices',
          },
        ],
      },
    });
    expect(fromTop).toHaveLength(2);
    expect(fromTop[0]).toMatchObject({
      label: 'projektplan-MacBook-Pro.md',
      source: 'watch',
    });
    expect(fromTop[1]).toMatchObject({
      label: 'budget.conflict-win-1.md',
      localPath: '/Users/alice/OneDrive/KB/budget.conflict-win-1.md',
      pageId: 'markdown/instances/note/budget.conflict-win-1.md',
      reason: 'Concurrent edit on 2 devices',
      source: 'watch',
    });

    const fromComponents = parseReadyzConflicts({
      ready: true,
      components: {
        watch: {
          conflicts: ['roadmap (1).md'],
        },
      },
    });
    expect(fromComponents.map((c) => c.label)).toEqual(['roadmap (1).md']);
  });
});

describe('collectSyncConflicts & Awaiting surfacing', () => {
  it('merges and deduplicates /readyz watch conflicts and gateway conflict pages', () => {
    const readyz: SyncConflict[] = [
      {
        id: 'markdown/instances/note/plan.conflict-mac-1.md',
        label: 'plan.conflict-mac-1.md',
        pageId: 'markdown/instances/note/plan.conflict-mac-1.md',
        localPath: '/sync/note/plan.conflict-mac-1.md',
        source: 'watch',
      },
    ];
    const fromSearch: SyncConflict[] = [
      {
        id: 'markdown/instances/note/plan.conflict-mac-1.md',
        label: 'plan.conflict-mac-1.md',
        pageId: 'markdown/instances/note/plan.conflict-mac-1.md',
        source: 'page',
      },
      {
        id: 'markdown/instances/note/notes (1).md',
        label: 'notes (1).md',
        pageId: 'markdown/instances/note/notes (1).md',
        source: 'page',
      },
    ];
    const merged = collectSyncConflicts(readyz, fromSearch);
    expect(merged).toHaveLength(2);
    expect(merged[0]?.localPath).toBe('/sync/note/plan.conflict-mac-1.md');
    expect(merged[1]?.pageId).toBe('markdown/instances/note/notes (1).md');
  });

  it('surfaces sync conflicts inside buildAwaitingRows and awaitingDisplay', () => {
    const conflicts: SyncConflict[] = [
      {
        id: 'conflict-1',
        label: 'projektplan.conflict-macbook-1.md',
        pageId: 'markdown/instances/note/projektplan.conflict-macbook-1.md',
        reason: 'Concurrent edit',
        source: 'watch',
      },
    ];
    const rows = buildAwaitingRows({
      changesets: [],
      drafts: [],
      events: [],
      skills: [],
      conflicts,
    });
    expect(rows).toHaveLength(1);
    expect(rows[0]?.kind).toBe('sync_conflict');
    const disp = awaitingDisplay(rows[0]!, Date.now());
    expect(disp.label).toContain('projektplan.conflict-macbook-1.md');
    expect(disp.label).toContain('Sync conflict');
    expect(disp.description).toContain('Concurrent edit');
  });
});

describe('loadGatewayConflicts, tree views, and openConflictCommand', () => {
  it('loads conflicts from /w/<workspace>/readyz watch.conflicts and search hits cleanly', async () => {
    const srv = createServer((req, res) => {
      if (req.url === '/w/acme-team/readyz') {
        res.writeHead(200, { 'content-type': 'application/json' }).end(
          JSON.stringify({
            ready: true,
            workspace: 'acme-team',
            watch: {
              conflicts: [
                {
                  path: '/sync/acme/budget.conflict-mac-1.md',
                  page_id: 'markdown/instances/note/budget.conflict-mac-1.md',
                  reason: 'Concurrent edit on 2 devices',
                },
              ],
            },
          }),
        );
        return;
      }
      if (req.url === '/w/acme-team/mcp') {
        let raw = '';
        req.on('data', (c) => (raw += c));
        req.on('end', () => {
          if (req.method === 'GET') return void res.writeHead(405).end();
          const msg = JSON.parse(raw) as {
            id?: unknown;
            method: string;
            params?: { name?: string };
          };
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
          if (msg.method === 'tools/call' && msg.params?.name === 'search') {
            return void res.writeHead(200, { 'content-type': 'application/json' }).end(
              JSON.stringify({
                jsonrpc: '2.0',
                id: msg.id,
                result: {
                  structuredContent: {
                    granularity: 'page',
                    hits: [
                      {
                        page_id: 'markdown/instances/note/roadmap (1).md',
                        slug: 'roadmap (1)',
                        skill: 'note',
                        page_kind: 'instance',
                        anchor: null,
                        snippet: 'Roadmap draft',
                        score: 1.0,
                      },
                      {
                        page_id: 'markdown/instances/note/normal-notes.md',
                        slug: 'normal-notes',
                        skill: 'note',
                        page_kind: 'instance',
                        anchor: null,
                        snippet: 'mentions conflict resolution in prose',
                        score: 0.9,
                      },
                    ],
                  },
                },
              }),
            );
          }
          res.writeHead(404).end();
        });
        return;
      }
      res.writeHead(404).end();
    });
    servers.push(srv);
    await new Promise<void>((r) => srv.listen(0, '127.0.0.1', r));
    const { port } = srv.address() as { port: number };
    const gatewayUrl = `http://127.0.0.1:${port}`;
    const tokens = { get: async () => undefined };
    const client = new EscurelClient({ gatewayUrl, workspace: 'acme-team', tokens });

    const conflicts = await loadGatewayConflicts(client, gatewayUrl, tokens, 'acme-team');
    await client.close();
    expect(conflicts.map((c) => c.label)).toEqual(['budget.conflict-mac-1.md', 'roadmap (1)']);
  });

  it('surfaces a Sync conflicts group in KnowledgeTree and Sync conflict rows in AwaitingTree', async () => {
    const conflicts: SyncConflict[] = [
      {
        id: 'c-1',
        label: 'projektplan.conflict-mac-1.md',
        pageId: 'markdown/instances/note/projektplan.conflict-mac-1.md',
        reason: 'Concurrent edit',
        source: 'watch',
      },
    ];
    const fakeClient = {
      listSkills: async () => [],
      listChangesets: async () => [],
      listDrafts: async () => [],
      listInbox: async () => ({ events: [] }),
      listEvents: async () => ({ events: [] }),
    } as unknown as EscurelClient;

    const kTree = new KnowledgeTree(
      () => fakeClient,
      async () => conflicts,
    );
    const kRoots = await kTree.getChildren();
    expect(kRoots[0]?.kind).toBe('conflicts');
    const kChildren = await kTree.getChildren(kRoots[0]);
    expect(kChildren).toHaveLength(1);
    const kItem = kTree.getTreeItem(kChildren[0]!);
    expect(kItem.label).toBe('projektplan.conflict-mac-1.md');
    expect(kItem.command).toMatchObject({ command: 'escurel.openConflict' });

    const aTree = new AwaitingTree(
      () => fakeClient,
      async () => conflicts,
    );
    const aRoots = await aTree.getChildren();
    expect(aRoots).toHaveLength(1);
    const aItem = aTree.getTreeItem(aRoots[0]!);
    expect(aItem.label).toContain('Sync conflict');
    expect(aItem.command).toMatchObject({ command: 'escurel.openConflict' });
  });

  it('opens local conflict file directly when it exists on disk, else falls back to escurel.openPage raw', async () => {
    const dir = mkdtempSync(join(tmpdir(), 'escurel-conflict-open-'));
    tempDirs.push(dir);
    const filePath = join(dir, 'plan.conflict-mac-1.md');
    writeFileSync(filePath, '# Conflict content\n', 'utf8');

    const openedDocs: string[] = [];
    const shownDocs: unknown[] = [];
    const executed: Array<[string, ...unknown[]]> = [];

    (
      vscode.workspace as unknown as { openTextDocument: (u: vscode.Uri) => Promise<unknown> }
    ).openTextDocument = async (u: vscode.Uri) => {
      openedDocs.push(u.fsPath);
      return { uri: u };
    };
    (
      vscode.window as unknown as {
        showTextDocument: (d: unknown, o?: unknown) => Promise<unknown>;
      }
    ).showTextDocument = async (d: unknown) => {
      shownDocs.push(d);
      return d;
    };
    vi.spyOn(vscode.commands, 'executeCommand').mockImplementation(async (cmd, ...args) => {
      executed.push([cmd, ...args]);
      return undefined;
    });

    await openConflictCommand({
      id: 'c-local',
      label: 'plan.conflict-mac-1.md',
      localPath: filePath,
      pageId: 'markdown/instances/note/plan.conflict-mac-1.md',
      source: 'watch',
    });
    expect(openedDocs).toEqual([filePath]);
    expect(shownDocs).toHaveLength(1);
    expect(executed).toEqual([]);

    await openConflictCommand({
      id: 'c-remote',
      label: 'remote.conflict-mac-1.md',
      pageId: 'markdown/instances/note/remote.conflict-mac-1.md',
      source: 'page',
    });
    expect(shownDocs).toHaveLength(2);
    expect((shownDocs[1] as vscode.Uri).toString()).toBe(
      'escurel:/instances/note/remote.conflict-mac-1.md',
    );
    expect(executed).toEqual([]);
  });
});
