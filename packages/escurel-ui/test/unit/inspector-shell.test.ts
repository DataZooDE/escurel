import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';

const FILES = [
  'src/components/inspector/inspector-shell.ts',
  'src/components/runs-panel/runs-panel.ts',
  'src/components/chat-panel/chat-panel.ts',
];

describe('Phase 2 components strict CSP & responsive layout hygiene', () => {
  for (const rel of FILES) {
    it(`${rel} has zero inline style attributes, zero innerHTML, and @container responsiveness`, () => {
      const src = readFileSync(resolve(rel), 'utf8');
      expect(src).not.toMatch(/\bstyle\s*=\s*["'{`]/);
      expect(src).not.toMatch(/\binnerHTML\b/);
      expect(src).not.toMatch(/\bouterHTML\b/);
      expect(src).not.toMatch(/\bunsafeHTML\b/);
      expect(src).toContain('container-type: inline-size');
      expect(src).toContain('@container');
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
