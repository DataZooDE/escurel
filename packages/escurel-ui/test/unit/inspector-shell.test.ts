import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';

const COMPONENTS: Array<{ component: string; styles?: string }> = [
  { component: 'src/components/inspector/inspector-shell.ts' },
  {
    component: 'src/components/runs-panel/runs-panel.ts',
    styles: 'src/components/runs-panel/runs-panel.styles.ts',
  },
  { component: 'src/components/chat-panel/chat-panel.ts' },
];

describe('Phase 2 components strict CSP & responsive layout hygiene', () => {
  for (const { component, styles } of COMPONENTS) {
    it(`${component} has zero inline style attributes, zero innerHTML, and @container responsiveness`, () => {
      const src = readFileSync(resolve(component), 'utf8');
      const styleSrc = styles ? readFileSync(resolve(styles), 'utf8') : src;
      expect(src).not.toMatch(/\bstyle\s*=\s*["'{`]/);
      expect(src).not.toMatch(/\binnerHTML\b/);
      expect(src).not.toMatch(/\bouterHTML\b/);
      expect(src).not.toMatch(/\bunsafeHTML\b/);
      expect(styleSrc).toContain('container-type: inline-size');
      expect(styleSrc).toContain('@container');
    });
  }

  for (const rel of [
    'src/components/run/run-detail.ts',
    'src/components/thread/thread-canvas.ts',
  ]) {
    it(`${rel} uses CSSOM cspStyle() directive instead of inline style= bindings`, () => {
      const src = readFileSync(resolve(rel), 'utf8');
      expect(src).not.toMatch(/\bstyle\s*=\s*["'{`$]/);
      expect(src).not.toContain('styleMap');
      expect(src).toContain('cspStyle(');
    });
  }
});
