import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';

describe('knowledge-explorer responsive container layout', () => {
  const componentSource = readFileSync(
    resolve('src/components/knowledge-explorer/knowledge-explorer.ts'),
    'utf8',
  );
  const source = readFileSync(
    resolve('src/components/knowledge-explorer/knowledge-explorer.styles.ts'),
    'utf8',
  );

  it('attaches extracted knowledgeExplorerStyles to EscurelKnowledgeExplorer', () => {
    expect(componentSource).toContain("from './knowledge-explorer.styles'");
    expect(componentSource).toContain('static override styles: CSSResultGroup = knowledgeExplorerStyles;');
  });

  it('uses container-type: inline-size on :host, 244px catalogue + 272px rail, and collapses .pane-context below 1040px', () => {
    const hostIdx = source.indexOf(':host {');
    const hostEnd = source.indexOf('}', hostIdx);
    const hostBlock = source.slice(hostIdx, hostEnd);
    expect(hostBlock).toContain('container-type: inline-size;');

    expect(source).toContain('grid-template-columns: 244px minmax(0, 1fr);');
    expect(source).toContain('grid-template-columns: 244px minmax(0, 1fr) 272px;');

    const paneCtxIdx = source.indexOf('.pane-context {');
    expect(paneCtxIdx).toBeGreaterThan(-1);
    const paneCtxEnd = source.indexOf('}', paneCtxIdx);
    expect(source.slice(paneCtxIdx, paneCtxEnd)).toContain('display: none;');

    const openRuleIdx = source.indexOf('.shell.context-open .pane-context {');
    expect(openRuleIdx).toBeGreaterThan(paneCtxEnd);
    const openRuleEnd = source.indexOf('}', openRuleIdx);
    expect(source.slice(openRuleIdx, openRuleEnd)).toContain('display: flex;');

    const containerIdx = source.indexOf('@container (max-width: 1039px)');
    expect(containerIdx).toBeGreaterThan(openRuleEnd);
    const afterContainer = source.slice(containerIdx, containerIdx + 320);
    expect(afterContainer).toContain('.shell.context-open .pane-context');
    expect(afterContainer).toContain('position: absolute;');
  });
});
