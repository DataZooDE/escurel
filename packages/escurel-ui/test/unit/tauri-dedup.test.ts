import { describe, expect, it, vi } from 'vitest';
import { TauriTransport } from '../../src/transport/tauri';

function mcpText(obj: unknown) {
  return { content: [{ type: 'text', text: JSON.stringify(obj) }] };
}

describe('TauriTransport shared in-flight read deduplication', () => {
  it('collapses concurrent identical read calls across screens into one IPC call', async () => {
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

    // Explicit refresh after completion fetches fresh server truth (no stale TTL cache)
    const c = await t2.listSkills();
    expect(calls).toBe(2);
    expect(c).toEqual(a);
  });

  it('deduplicates concurrent listToolDescriptors calls', async () => {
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
  });
});
