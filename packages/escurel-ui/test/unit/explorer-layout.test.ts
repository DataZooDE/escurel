import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';

describe('knowledge-explorer responsive container layout', () => {
  const source = readFileSync(
    resolve('src/components/knowledge-explorer/knowledge-explorer.ts'),
    'utf8',
  );

  it('uses container-type: inline-size on :host and collapses .pane-context after its base rule', () => {
    const hostIdx = source.indexOf(':host {');
    const hostEnd = source.indexOf('}', hostIdx);
    const hostBlock = source.slice(hostIdx, hostEnd);
    expect(hostBlock).toContain('container-type: inline-size;');

    const paneCtxIdx = source.indexOf('.pane-context {');
    expect(paneCtxIdx).toBeGreaterThan(-1);
    const paneCtxEnd = source.indexOf('}', paneCtxIdx);
    expect(source.slice(paneCtxIdx, paneCtxEnd)).toContain('display: flex;');

    const containerIdx = source.indexOf('@container (max-width: 860px)');
    expect(containerIdx).toBeGreaterThan(paneCtxEnd);
    const afterContainer = source.slice(containerIdx, containerIdx + 240);
    expect(afterContainer).toContain('.pane-context');
    expect(afterContainer).toContain('display: none;');
  });
});
