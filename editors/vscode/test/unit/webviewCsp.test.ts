import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

const SHELLS = ['src/shared/webviewHtml.ts', 'src/editors/pageAsUi.ts', 'src/editors/skillPage.ts'];

describe('webview content security policy', () => {
  it.each(SHELLS)('%s allows only its own nonced styles and scripts', (file) => {
    const src = readFileSync(file, 'utf8');
    expect(src).not.toContain('unsafe-inline');
    expect(src).toMatch(/style-src \$\{webview\.cspSource\} 'nonce-\$\{nonce\}'/);
    expect(src).toContain('<style nonce="${nonce}">');
    expect(src).not.toContain('<style>');
  });
});
