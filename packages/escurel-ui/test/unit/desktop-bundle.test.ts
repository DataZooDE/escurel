import { readdirSync, readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
// @ts-expect-error plain ESM build helper shared with esbuild.mjs
import { buildDesktopBundle } from '../../desktop-build.mjs';

const desktopUi = resolve('../../apps/escurel-desktop/ui');
const vendored = resolve(desktopUi, 'vendor');

function collectTestFiles(dir: string, out: string[] = []): string[] {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = join(dir, entry.name);
    if (entry.isDirectory()) collectTestFiles(full, out);
    else if (/\.test\.[^.]+$/i.test(entry.name)) out.push(full);
  }
  return out;
}

describe('built bundles', () => {
  it('Desktop serves exactly the bundle that was built (UI-39)', async () => {
    const { files } = (await buildDesktopBundle({
      production: true,
      write: false,
      logLevel: 'silent',
    })) as { files: Map<string, Uint8Array> };

    const expectedNames = Array.from(files.keys()).sort();
    const actualNames = readdirSync(vendored).sort();
    expect(actualNames).toEqual(expectedNames);

    for (const name of expectedNames) {
      const builtBytes = Buffer.from(files.get(name)!);
      const vendoredBytes = readFileSync(resolve(vendored, name));
      expect(
        builtBytes.equals(vendoredBytes),
        `${name} is stale: run npm run build && npm run sync:desktop`,
      ).toBe(true);
    }
  });

  it('splits CodeMirror 6 out of the initial escurel-explorer.js entry into a lazy chunk (P1-26d)', () => {
    const names = readdirSync(vendored).sort();
    const entryJs = readFileSync(resolve(vendored, 'escurel-explorer.js'), 'utf8');
    const editorChunks = names.filter((n) => /^markdown-editor-.*\.js$/.test(n));

    expect(editorChunks.length).toBe(1);
    expect(entryJs).not.toContain('cm-editor');
    expect(entryJs).not.toContain('cm-escurel-wikilink');
    expect(entryJs).toContain(editorChunks[0]!);
    expect(entryJs).toContain('validateHttpsOriginInfo');
    expect(entryJs).toContain('loadMarkdownEditor');

    const chunkJs = readFileSync(resolve(vendored, editorChunks[0]!), 'utf8');
    expect(chunkJs).toContain('cm-editor');
    expect(chunkJs).toContain('escurel-markdown-editor');
  });

  it('Desktop frontendDist ships zero *.test.* files (P1-26c)', () => {
    expect(collectTestFiles(desktopUi)).toEqual([]);
  });

  it('the Inspector app ships no demo data (UI-38) and MCP apps stay lean without CodeMirror', () => {
    const inspectorHtml = readFileSync(resolve('dist/mcp-apps/inspector.html'), 'utf8');
    expect(inspectorHtml).not.toMatch(/nordic[ -]freight/i);
    expect(inspectorHtml).not.toContain('cm-escurel-wikilink');

    const explorerHtml = readFileSync(resolve('dist/mcp-apps/explorer.html'), 'utf8');
    expect(explorerHtml).not.toContain('cm-escurel-wikilink');
  });
});
