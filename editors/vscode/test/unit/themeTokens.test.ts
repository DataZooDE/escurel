import { describe, expect, it } from 'vitest';
import { THEME_CSS, THEME_TOKENS } from '../../src/shared/themeTokens';
import { theme } from '../../webview/shared/theme.css';

// The tokens a companion gets on :root must be the ones the core webviews declare.
describe('theme tokens', () => {
  const squash = (t: string) => t.replace(/\s+/g, '');
  const source = squash(theme.cssText);

  it('match the declarations in @escurel/ui theme.css.ts (VS Code token first)', () => {
    for (const [name, value] of Object.entries(THEME_TOKENS)) {
      const inner = value.replace(/^var\((--vscode-[a-zA-Z0-9-]+).*\)$/, '$1');
      expect(source, name).toContain(squash(`${name}:var(${inner}`));
    }
  });

  it('are theme variables only', () => {
    expect(THEME_CSS).not.toMatch(/#[0-9a-f]{3,8}\b|rgb|hsl/i);
    for (const v of Object.values(THEME_TOKENS)) expect(v).toMatch(/^var\(--vscode-/);
  });
});
