import { afterEach, describe, expect, it, vi } from 'vitest';

describe('markdown-editor-loader', () => {
  afterEach(() => {
    vi.resetModules();
    vi.unstubAllGlobals();
  });

  it('returns false when no loader is registered (lean MCP App fallback)', async () => {
    vi.stubGlobal('customElements', { get: () => undefined });
    const mod = await import('../../src/components/shared/markdown-editor-loader');
    expect(await mod.ensureMarkdownEditor()).toBe(false);
  });

  it('deduplicates concurrent loads and resolves true once custom element is defined', async () => {
    let defined = false;
    vi.stubGlobal('customElements', { get: (name: string) => (name === 'escurel-markdown-editor' && defined ? {} : undefined) });
    const mod = await import('../../src/components/shared/markdown-editor-loader');

    let calls = 0;
    mod.registerMarkdownEditorLoader(async () => {
      calls += 1;
      await Promise.resolve();
      defined = true;
    });

    const [a, b] = await Promise.all([mod.ensureMarkdownEditor(), mod.ensureMarkdownEditor()]);
    expect(a).toBe(true);
    expect(b).toBe(true);
    expect(calls).toBe(1);
    expect(await mod.ensureMarkdownEditor()).toBe(true);
    expect(calls).toBe(1);
  });

  it('allows retry after a transient chunk load failure', async () => {
    let defined = false;
    vi.stubGlobal('customElements', { get: (name: string) => (name === 'escurel-markdown-editor' && defined ? {} : undefined) });
    const mod = await import('../../src/components/shared/markdown-editor-loader');

    let attempt = 0;
    mod.registerMarkdownEditorLoader(async () => {
      attempt += 1;
      if (attempt === 1) throw new Error('transient network error');
      defined = true;
    });

    expect(await mod.ensureMarkdownEditor()).toBe(false);
    expect(await mod.ensureMarkdownEditor()).toBe(true);
    expect(attempt).toBe(2);
  });
});
