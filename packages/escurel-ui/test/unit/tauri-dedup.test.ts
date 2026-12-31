import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  TauriTransport,
  clearTauriReadCache,
  clearTauriToolsCache,
} from '../../src/transport/tauri';

function mcpText(obj: unknown) {
  return { content: [{ type: 'text', text: JSON.stringify(obj) }] };
}

afterEach(() => {
  vi.useRealTimers();
  clearTauriToolsCache();
});

describe('TauriTransport shared in-flight and short-TTL read deduplication', () => {
  it('collapses concurrent and short-TTL sequential reads across instances into one IPC call', async () => {
    let calls = 0;
    const invoke = vi.fn(async (_cmd: string, args?: Record<string, unknown>) => {
      calls += 1;
      await new Promise((r) => setTimeout(r, 25));
      const tool = (args?.params as { name?: string })?.name;
      if (tool === 'list_skills') return mcpText({ skills: [{ id: 'supplier', title: 'Supplier' }] });
      return mcpText({ ok: true });
    });

    const t1 = new TauriTransport({ workspace: 'ws-dedup-1', invoke });
    const t2 = new TauriTransport({ workspace: 'ws-dedup-1', invoke });

    const [a, b] = await Promise.all([t1.listSkills(), t2.listSkills()]);
    expect(calls).toBe(1);
    expect(a).toEqual(b);

    // Sequential read within the short TTL reuses the cached response across instances.
    const c = await t2.listSkills();
    expect(calls).toBe(1);
    expect(c).toEqual(a);

    // Explicit cache clear forces a fresh server fetch.
    clearTauriReadCache('|ws-dedup-1|', ['list_skills']);
    const d = await t2.listSkills();
    expect(calls).toBe(2);
    expect(d).toEqual(a);

    // Different target/workspace fetches independently.
    const tRemote = new TauriTransport({ workspace: 'ws-dedup-1', targetId: 'remote:mac', invoke });
    await tRemote.listSkills();
    expect(calls).toBe(3);
  });

  it('canonicalizes argument key order so identical list_inbox queries share one cache entry', async () => {
    let calls = 0;
    const invoke = vi.fn(async () => {
      calls += 1;
      return mcpText({ events: [{ event_id: 'e1' }], has_more: false });
    });

    const t = new TauriTransport({ workspace: 'ws-canon', invoke });
    await t.listInbox({ include_diagnostics: true, limit: 50 });
    await t.listInbox({ limit: 50, include_diagnostics: true });
    expect(calls).toBe(1);
  });

  it('invalidates affected read caches on mutations and prevents stale in-flight repopulation', async () => {
    let inboxCalls = 0;
    let draftCalls = 0;
    let resolveStaleInbox!: (v: unknown) => void;
    const invoke = vi.fn(async (_cmd: string, args?: Record<string, unknown>) => {
      const tool = (args?.params as { name?: string })?.name;
      if (tool === 'list_inbox') {
        inboxCalls += 1;
        if (inboxCalls === 1) {
          return new Promise((r) => {
            resolveStaleInbox = r;
          });
        }
        return mcpText({ events: [{ event_id: `ev-${inboxCalls}` }], has_more: false });
      }
      if (tool === 'list_drafts') {
        draftCalls += 1;
        return mcpText({ drafts: [{ draft_id: `d-${draftCalls}` }] });
      }
      return mcpText({ ok: true });
    });

    const t = new TauriTransport({ workspace: 'ws-mut', targetId: 'local', invoke });
    await t.listDrafts();
    expect(draftCalls).toBe(1);

    // Start an inbox read, let a capture mutation finish while the read is still in flight.
    const staleInboxPromise = t.listInbox({ include_diagnostics: true, limit: 50 });
    await t.captureEvent({ source: 'manual', body: 'hi', label_skill: 'note' });
    resolveStaleInbox(mcpText({ events: [{ event_id: 'stale' }], has_more: false }));
    await staleInboxPromise;

    // Stale read must NOT poison the cache after the mutation invalidated it.
    const freshInbox = await t.listInbox({ include_diagnostics: true, limit: 50 });
    expect(inboxCalls).toBe(2);
    expect(freshInbox.events[0]?.event_id).toBe('ev-2');

    // promote_draft invalidates list_drafts and list_inbox.
    await t.promoteDraft('d-1');
    const freshDrafts = await t.listDrafts();
    expect(draftCalls).toBe(2);
    expect(freshDrafts[0]?.draft_id).toBe('d-2');

    await t.listInbox({ include_diagnostics: true, limit: 50 });
    expect(inboxCalls).toBe(3);

    // Unrelated list_skills cache stays intact across capture_event.
    const skillInvoke = vi.fn(async (_cmd: string, args?: Record<string, unknown>) => {
      const tool = (args?.params as { name?: string })?.name;
      if (tool === 'list_skills') return mcpText({ skills: [{ id: 'note', title: 'Note' }] });
      return mcpText({ ok: true });
    });
    const ts = new TauriTransport({ workspace: 'ws-keep-skills', targetId: 'local', invoke: skillInvoke });
    await ts.listSkills();
    await ts.captureEvent({ source: 'manual', body: 'hi', label_skill: 'note' });
    await ts.listSkills();
    expect(skillInvoke.mock.calls.filter((c) => (c[1]?.params as { name?: string })?.name === 'list_skills')).toHaveLength(1);
  });

  it('expires cached reads after their TTL', async () => {
    vi.useFakeTimers();
    let calls = 0;
    const invoke = vi.fn(async () => {
      calls += 1;
      return mcpText({ drafts: [] });
    });

    const t = new TauriTransport({ workspace: 'ws-ttl', invoke });
    await t.listDrafts();
    expect(calls).toBe(1);

    vi.advanceTimersByTime(10_000);
    await t.listDrafts();
    expect(calls).toBe(1);

    vi.advanceTimersByTime(6_000);
    await t.listDrafts();
    expect(calls).toBe(2);
  });

  it('does not coalesce post-invalidation reads onto a stale in-flight request', async () => {
    let calls = 0;
    let resolveStale!: (v: unknown) => void;
    let resolveFresh!: (v: unknown) => void;
    const invoke = vi.fn(async (_cmd: string, args?: Record<string, unknown>) => {
      const tool = (args?.params as { name?: string })?.name;
      if (tool === 'list_inbox') {
        calls += 1;
        if (calls === 1) {
          return new Promise((r) => {
            resolveStale = r;
          });
        }
        return new Promise((r) => {
          resolveFresh = r;
        });
      }
      return mcpText({ ok: true });
    });

    const t = new TauriTransport({ workspace: 'ws-inflight', targetId: 'local', invoke });
    const staleReq = t.listInbox({ include_diagnostics: true, limit: 50 });
    await t.captureEvent({ source: 'manual', body: 'new', label_skill: 'note' });

    // A read started AFTER the mutation while the stale read is still on the wire
    // must launch a fresh RPC instead of joining staleReq.
    const freshReq = t.listInbox({ include_diagnostics: true, limit: 50 });
    expect(calls).toBe(2);

    // Resolve stale first, then fresh; fresh must win and populate cache cleanly.
    resolveStale(mcpText({ events: [{ event_id: 'stale' }], has_more: false }));
    expect((await staleReq).events[0]?.event_id).toBe('stale');

    resolveFresh(mcpText({ events: [{ event_id: 'fresh' }], has_more: false }));
    expect((await freshReq).events[0]?.event_id).toBe('fresh');

    const cached = await t.listInbox({ include_diagnostics: true, limit: 50 });
    expect(calls).toBe(2);
    expect(cached.events[0]?.event_id).toBe('fresh');
  });

  it('scopes invalidation by targetId|workspace without clearing other targets', async () => {
    let localCalls = 0;
    let remoteCalls = 0;
    const invoke = vi.fn(async (_cmd: string, args?: Record<string, unknown>) => {
      const tool = (args?.params as { name?: string })?.name;
      if (tool === 'list_runtimes') {
        return mcpText({ runtimes: [] });
      }
      return mcpText({ ok: true });
    });

    const local = new TauriTransport({
      workspace: 'shared-ws',
      targetId: 'local',
      invoke: async (cmd, args) => {
        localCalls += 1;
        return invoke(cmd, args);
      },
    });
    const remote = new TauriTransport({
      workspace: 'shared-ws',
      targetId: 'remote:mac',
      invoke: async (cmd, args) => {
        remoteCalls += 1;
        return invoke(cmd, args);
      },
    });

    await local.listRuntimes();
    await remote.listRuntimes();
    expect(localCalls).toBe(1);
    expect(remoteCalls).toBe(1);

    clearTauriReadCache('local|shared-ws|', ['list_runtimes']);
    await local.listRuntimes();
    await remote.listRuntimes();
    expect(localCalls).toBe(2);
    expect(remoteCalls).toBe(1);
  });

  it('does not cache rejected read responses', async () => {
    let calls = 0;
    const invoke = vi.fn(async () => {
      calls += 1;
      if (calls === 1) throw new Error('boom');
      return mcpText({ skills: [{ id: 'note', title: 'Note' }] });
    });

    const t = new TauriTransport({ workspace: 'ws-err', invoke });
    await expect(t.listSkills()).rejects.toThrow();
    const res = await t.listSkills();
    expect(res).toEqual([{ id: 'note', title: 'Note' }]);
    expect(calls).toBe(2);
  });

  it('deduplicates concurrent listToolDescriptors calls', async () => {
    clearTauriToolsCache();
    let calls = 0;
    const invoke = vi.fn(async () => {
      calls += 1;
      await new Promise((r) => setTimeout(r, 20));
      return { tools: [{ name: 'list_skills' }] };
    });

    const t1 = new TauriTransport({ workspace: 'ws-dedup-2', invoke });
    const t2 = new TauriTransport({ workspace: 'ws-dedup-2', invoke });
    const [a, b] = await Promise.all([t1.listToolDescriptors(), t2.listToolDescriptors()]);
    expect(calls).toBe(1);
    expect(a).toEqual(b);

    // Sequential calls for the same target+workspace hit the cache (no repeat 72 KB tools/list fetch).
    const c = await t2.listToolDescriptors();
    expect(calls).toBe(1);
    expect(c).toEqual(a);

    // Different target fetches independently.
    const tOther = new TauriTransport({ workspace: 'ws-dedup-2', targetId: 'remote:mac', invoke });
    await tOther.listToolDescriptors();
    expect(calls).toBe(2);

    // Clearing the cache allows a fresh fetch.
    clearTauriToolsCache('remote:mac|');
    await tOther.listToolDescriptors();
    expect(calls).toBe(3);
  });

  it('invalidates list_skills and list_drafts on page/draft mutations that can alter skills or held drafts', async () => {
    let skillCalls = 0;
    let draftCalls = 0;
    let instanceCalls = 0;
    const invoke = vi.fn(async (_cmd: string, args?: Record<string, unknown>) => {
      const tool = (args?.params as { name?: string })?.name;
      if (tool === 'list_skills') {
        skillCalls += 1;
        return mcpText({ skills: [{ id: `skill-${skillCalls}`, title: 'Skill' }] });
      }
      if (tool === 'list_drafts') {
        draftCalls += 1;
        return mcpText({ drafts: [{ draft_id: `d-${draftCalls}` }] });
      }
      if (tool === 'list_instances') {
        instanceCalls += 1;
        return mcpText({ instances: [] });
      }
      return mcpText({ ok: true });
    });

    const t = new TauriTransport({ workspace: 'ws-skill-mut', targetId: 'local', invoke });
    await t.listSkills();
    await t.listDrafts();
    await t.listInstances('note');
    expect([skillCalls, draftCalls, instanceCalls]).toEqual([1, 1, 1]);

    // update_page can touch a skill page or create a held draft under autonomy: review.
    await t.updatePage('markdown/skills/note.md', '# Note', 'sha0');
    await t.listSkills();
    await t.listDrafts();
    await t.listInstances('note');
    expect([skillCalls, draftCalls, instanceCalls]).toEqual([2, 2, 2]);

    // delete_page can delete a skill page or instance.
    await t.deletePage('markdown/skills/note.md');
    await t.listSkills();
    await t.listInstances('note');
    expect([skillCalls, draftCalls, instanceCalls]).toEqual([3, 2, 3]);

    // promote_draft can promote a skill page draft.
    await t.promoteDraft('d-2');
    await t.listSkills();
    await t.listDrafts();
    await t.listInstances('note');
    expect([skillCalls, draftCalls, instanceCalls]).toEqual([4, 3, 4]);
  });

  it('prevents an evicted in-flight tools/list from repopulating after clearTauriToolsCache', async () => {
    let calls = 0;
    let resolveStale!: (v: unknown) => void;
    let resolveFresh!: (v: unknown) => void;
    const invoke = vi.fn(async () => {
      calls += 1;
      if (calls === 1) {
        return new Promise((r) => {
          resolveStale = r;
        });
      }
      return new Promise((r) => {
        resolveFresh = r;
      });
    });

    const t = new TauriTransport({ workspace: 'ws-tools-gen', targetId: 'local', invoke });
    const staleReq = t.listToolDescriptors();
    clearTauriToolsCache('local|ws-tools-gen|');

    // A post-clear call must launch a fresh tools/list instead of joining the stale one.
    const freshReq = t.listToolDescriptors();
    expect(calls).toBe(2);

    resolveStale({ tools: [{ name: 'stale_tool' }] });
    expect((await staleReq).map((d) => d.name)).toEqual(['stale_tool']);

    resolveFresh({ tools: [{ name: 'fresh_tool' }] });
    expect((await freshReq).map((d) => d.name)).toEqual(['fresh_tool']);

    const cached = await t.listToolDescriptors();
    expect(calls).toBe(2);
    expect(cached.map((d) => d.name)).toEqual(['fresh_tool']);
  });

  it('does not cache empty or rejected tools/list responses', async () => {
    clearTauriToolsCache();
    let calls = 0;
    const invoke = vi.fn(async () => {
      calls += 1;
      if (calls === 1) return { tools: [] };
      return { tools: [{ name: 'list_skills' }] };
    });
    const t = new TauriTransport({ workspace: 'ws-dedup-empty', invoke });
    const first = await t.listToolDescriptors();
    expect(first).toEqual([]);
    const second = await t.listToolDescriptors();
    expect(second).toEqual([{ name: 'list_skills' }]);
    expect(calls).toBe(2);
  });
});
