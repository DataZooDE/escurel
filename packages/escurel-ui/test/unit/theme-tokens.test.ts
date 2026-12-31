import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { theme } from '../../src/theme/theme.css';
import { NIDOREL_LIGHT_CSS, NIDOREL_LIGHT_TOKENS } from '../../src/theme/nidorel-light.css';
import { THEME_CSS, THEME_TOKENS } from '../../src/shared/themeTokens';

describe('dual-theme tokens', () => {
  const css = theme.cssText;
  const desktopStyles = readFileSync(resolve('../../apps/escurel-desktop/ui/styles.css'), 'utf8');

  it('keeps THEME_TOKENS pure --vscode-* references without literal colours', () => {
    expect(THEME_CSS).not.toMatch(/#[0-9a-f]{3,8}\b|rgb|hsl/i);
    for (const v of Object.values(THEME_TOKENS)) {
      expect(v).toMatch(/^var\(--vscode-/);
    }
  });

  it('provides Nidorel Light fallbacks for every core token in theme.css.ts', () => {
    expect(css).toContain('var(--vscode-editor-background, #FFFFFF)');
    expect(css).toContain('var(--vscode-foreground, #0F172A)');
    expect(css).toContain('var(--vscode-descriptionForeground, #475569)');
    expect(css).toContain('var(--vscode-button-background, #0B4F4A)');
    expect(css).toContain('#E2E8F0');
    expect(css).toContain('#F8FAFC');
  });

  it('keeps reduced-motion and forced-colors accessibility rules', () => {
    expect(css).toContain('@media (prefers-reduced-motion: reduce)');
    expect(css).toContain('@media (forced-colors: active)');
  });

  it('exports standalone Nidorel Light CSS mapping --vscode-* vars on :root', () => {
    expect(NIDOREL_LIGHT_TOKENS['--vscode-editor-background']).toBe('#FFFFFF');
    expect(NIDOREL_LIGHT_CSS).toContain('--vscode-editor-background: #FFFFFF');
    expect(NIDOREL_LIGHT_CSS).toContain('--vscode-sideBar-background: #F8FAFC');
    expect(NIDOREL_LIGHT_CSS).toContain('--vscode-foreground: #0F172A');
    expect(NIDOREL_LIGHT_CSS).toContain('--vscode-descriptionForeground: #475569');
    expect(NIDOREL_LIGHT_CSS).toContain('--vscode-button-background: #0B5D56');
    expect(NIDOREL_LIGHT_CSS).toContain('--vscode-widget-border: #E2E8F0');
  });

  it('defines Nidorel Dark tokens with OS dark media query and explicit light/dark overrides', () => {
    expect(NIDOREL_LIGHT_CSS).toContain('@media (prefers-color-scheme: dark)');
    expect(NIDOREL_LIGHT_CSS).toContain(':root:not([data-theme="light"])');
    expect(NIDOREL_LIGHT_CSS).toContain('[data-theme="dark"]');
    expect(NIDOREL_LIGHT_CSS).toContain('[data-theme="light"]');
    expect(NIDOREL_LIGHT_CSS).toMatch(/\[data-theme="light"\][\s\S]*--vscode-editor-background:\s*#FFFFFF/);
    expect(NIDOREL_LIGHT_CSS).toMatch(/\[data-theme="dark"\][\s\S]*--vscode-editor-background:\s*#0/);
  });

  it('defines desktop shell dark tokens with explicit light override over OS dark mode', () => {
    expect(desktopStyles).toContain('@media (prefers-color-scheme: dark)');
    expect(desktopStyles).toContain(':root:not([data-theme="light"])');
    expect(desktopStyles).toContain('[data-theme="dark"]');
    expect(desktopStyles).toContain('[data-theme="light"]');
    expect(desktopStyles).toMatch(/\[data-theme="light"\][\s\S]*--canvas-bg:\s*#FFFFFF/);
    expect(desktopStyles).toMatch(/\[data-theme="dark"\][\s\S]*--canvas-bg:\s*#0/);
  });
});
