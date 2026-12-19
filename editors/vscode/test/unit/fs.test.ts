import { afterAll, beforeAll, describe, expect, it, vi } from 'vitest';
import * as vscode from 'vscode';
import { EscurelClient, EscurelError } from '../../src/client';
import { EscurelFileSystem, uriForPage } from '../../src/fs/provider';
import { pageIdFromPath, pathForPage, readPageMarkdown } from '../../src/fs/read';
import { writeSkill } from '../../src/fs/write';
import { fixture, startMockGateway, type MockGateway } from './mockGateway';

let gw: MockGateway;
let client: EscurelClient;
beforeAll(async () => {
  gw = await startMockGateway();
  client = new EscurelClient({ gatewayUrl: gw.url, tokens: { get: async () => undefined } });
});
afterAll(async () => {
  await client.close();
  await gw.close();
});

describe('escurel: paths', () => {
  it('maps skill and instance page ids to escurel: paths and back, flat and nested layouts alike', () => {
    expect(pathForPage('markdown/skills/customer.md')).toBe('/skills/customer.md');
    expect(pathForPage('markdown/instances/customer__acme.md')).toBe(
      '/instances/customer__acme.md',
    );
    expect(pageIdFromPath('/skills/customer.md')).toEqual({
      pageId: 'markdown/skills/customer.md',
      kind: 'skill',
    });
    expect(pageIdFromPath('/instances/customer__acme.md')).toEqual({
      pageId: 'markdown/instances/customer__acme.md',
      kind: 'instance',
      skill: 'customer',
    });
    expect(pageIdFromPath('/instances/customer/acme.md')).toEqual({
      pageId: 'markdown/instances/customer/acme.md',
      kind: 'instance',
      skill: 'customer',
    });
    expect(pageIdFromPath('/instances/customer')).toEqual({
      kind: 'instances-skill',
      skill: 'customer',
    });
    expect(pageIdFromPath('/')).toEqual({ kind: 'root' });
    expect(pageIdFromPath('/skills')).toEqual({ kind: 'skills-root' });
    expect(pageIdFromPath('/nope/x.md')).toBeUndefined();
  });
});

describe('readPageMarkdown', () => {
  it('serves the stored markdown verbatim and its hash when the gateway returns content', async () => {
    const r = await readPageMarkdown(client, 'markdown/skills/customer.md');
    const raw = fixture('expand_skill_raw').response as {
      result: { structuredContent: { content: string; content_sha256: string } };
    };
    expect(r?.text).toBe(raw.result.structuredContent.content);
    expect(r?.sha256).toBe(raw.result.structuredContent.content_sha256);
    expect(r?.degraded).toBe(false);
    expect(gw.calls.at(-1)?.arguments.raw).toBe(true);
  });

  it('reassembles frontmatter + body, flagged degraded, when an older gateway sends no content', async () => {
    const r = await readPageMarkdown(client, 'markdown/instances/customer__acme.md');
    expect(r?.degraded).toBe(true);
    expect(r?.text.startsWith('---\n')).toBe(true);
    expect(r?.text).toContain('\n---\n');
    const inst = fixture('expand_instance').response as {
      result: { structuredContent: { body: string } };
    };
    expect(r?.text.endsWith(inst.result.structuredContent.body)).toBe(true);
  });

  it('a missing page reads as undefined', async () => {
    expect(await readPageMarkdown(client, 'markdown/instances/nope/x.md')).toBeUndefined();
  });
});

describe('writeSkill', () => {
  it('sends update_page with the base hash the page was read at', async () => {
    const err = await writeSkill(client, 'markdown/skills/customer.md', 'x', 'a'.repeat(64)).catch(
      (e) => e,
    );
    expect(gw.calls.at(-1)?.arguments.base_sha256).toBe('a'.repeat(64));
    expect(err).toBeInstanceOf(EscurelError);
    expect(err.kind).toBe('conflict');
    expect(typeof err.head_content).toBe('string');
  });
});

describe('readPageMarkdown on a row instance', () => {
  const projection = {
    instances: 'rows',
    source: { sales_doc: 4500131, sold_to_name: 'Kessler' },
    linked: { enabled: true, exists: false, orphan: false },
  };
  const client = (e: Record<string, unknown>) =>
    ({ expand: async () => e }) as unknown as Parameters<typeof readPageMarkdown>[0];

  it('without notes yet, the Markdown view is an empty skeleton to write notes into, not the row', async () => {
    const r = await readPageMarkdown(
      client({
        page: {
          page_id: 'markdown/instances/customer-order/order-4500131.md',
          skill: 'customer-order',
          page_kind: 'instance',
        },
        frontmatter: { sales_doc: 4500131, sold_to_name: 'Kessler' },
        body: '',
        backend_projection: projection,
      }),
      'markdown/instances/customer-order/order-4500131.md',
    );
    expect(r?.text).toBe('---\nkind: instance\nid: order-4500131\nskill: customer-order\n---\n');
    expect(r?.degraded).toBe(false);
    expect(r?.sha256).toBeUndefined();
  });

  it('with notes, the stored bytes ARE the Markdown (they never carry the source columns)', async () => {
    const stored =
      '---\nkind: instance\nid: order-4500131\nskill: customer-order\ndelivery_risk: low\n---\nNotes.\n';
    const r = await readPageMarkdown(
      client({
        page: {
          page_id: 'markdown/instances/customer-order/order-4500131.md',
          skill: 'customer-order',
          page_kind: 'instance',
        },
        frontmatter: { delivery_risk: 'low', sales_doc: 4500131 },
        body: 'Notes.\n',
        content: stored,
        content_sha256: 'abc',
        backend_projection: {
          ...projection,
          linked: { enabled: true, exists: true, orphan: false },
        },
      }),
      'markdown/instances/customer-order/order-4500131.md',
    );
    expect(r?.text).toBe(stored);
    expect(r?.sha256).toBe('abc');
  });
});

describe('EscurelFileSystem CAS & workspace-switch isolation', () => {
  it('clears baseSha/degraded on workspace switch and refuses blind overwrite of unread Workspace B page', async () => {
    let epoch = 1;
    let activeWs = 'ws-a';
    const onDidChange = new vscode.EventEmitter<void>();
    const updateCalls: Array<{ ws: string; base_sha256?: string }> = [];

    const clientStub = () =>
      ({
        expand: async () => ({
          page: {
            page_id: 'markdown/skills/customer.md',
            skill: 'customer',
            page_kind: 'skill',
          },
          frontmatter: { id: 'customer' },
          body: '# customer',
          content:
            activeWs === 'ws-a'
              ? '---\nkind: skill\nid: customer\n---\n# A\n'
              : '---\nkind: skill\nid: customer\n---\n# B\n',
          content_sha256: activeWs === 'ws-a' ? 'sha-ws-a' : 'sha-ws-b',
        }),
        updatePage: async (args: { base_sha256?: string }) => {
          updateCalls.push({ ws: activeWs, base_sha256: args.base_sha256 });
          return { page_id: 'markdown/skills/customer.md', new_version: 'v2' };
        },
      }) as unknown as EscurelClient;

    const fs = new EscurelFileSystem(clientStub, undefined, undefined, {
      epoch: () => epoch,
      onDidChange: onDidChange.event,
    });
    const uri = uriForPage('markdown/skills/customer.md');

    // Read in Workspace A -> captures sha-ws-a
    const bytesA = await fs.readFile(uri);
    expect(Buffer.from(bytesA).toString('utf8')).toContain('# A');

    // Switch to Workspace B -> clears baseSha/degraded
    activeWs = 'ws-b';
    epoch = 2;
    onDidChange.fire();

    // Saving the stale Workspace A tab without re-reading in Workspace B must be refused!
    await expect(
      fs.writeFile(uri, Buffer.from('---\nkind: skill\nid: customer\n---\n# Edited A\n')),
    ).rejects.toThrow(/reload|workspace|read/i);
    expect(updateCalls).toEqual([]);

    // Re-reading in Workspace B establishes sha-ws-b, allowing CAS-guarded save.
    const bytesB = await fs.readFile(uri);
    expect(Buffer.from(bytesB).toString('utf8')).toContain('# B');
    await fs.writeFile(uri, Buffer.from('---\nkind: skill\nid: customer\n---\n# Edited B\n'));
    expect(updateCalls).toEqual([{ ws: 'ws-b', base_sha256: 'sha-ws-b' }]);
  });

  it('retains previous baseSha when post-save refresh fails so CAS is never silently disabled', async () => {
    let failSecondExpand = false;
    const sentBaseShas: Array<string | undefined> = [];
    const clientStub = {
      expand: vi.fn(async () => {
        if (failSecondExpand) {
          throw new Error('transient network drop');
        }
        return {
          page: {
            page_id: 'markdown/skills/customer.md',
            skill: 'customer',
            page_kind: 'skill',
          },
          frontmatter: { id: 'customer' },
          body: '# customer',
          content: '---\nkind: skill\nid: customer\n---\n# customer\n',
          content_sha256: 'sha-initial-111',
        };
      }),
      updatePage: vi.fn(async (args: { base_sha256?: string }) => {
        sentBaseShas.push(args.base_sha256);
        return { page_id: 'markdown/skills/customer.md', new_version: 'v2' };
      }),
    } as unknown as EscurelClient;

    const fs = new EscurelFileSystem(() => clientStub);
    const uri = uriForPage('markdown/skills/customer.md');
    await fs.readFile(uri);

    // Next save triggers post-save re-read, which fails.
    failSecondExpand = true;
    await fs.writeFile(uri, Buffer.from('updated 1'));

    // Next save MUST still pass a base_sha256 (retained sha-initial-111), NEVER undefined!
    await fs.writeFile(uri, Buffer.from('updated 2'));
    expect(sentBaseShas).toEqual(['sha-initial-111', 'sha-initial-111']);
  });
});
