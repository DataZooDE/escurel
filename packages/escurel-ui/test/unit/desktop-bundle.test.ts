import { readdirSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';

const built = resolve('dist/desktop');
const vendored = resolve('../../apps/escurel-desktop/ui/vendor');

describe('built bundles', () => {
  it('Desktop serves exactly the bundle that was built (UI-39)', () => {
    const names = readdirSync(built).sort();
    expect(readdirSync(vendored).sort()).toEqual(names);
    for (const name of names) {
      const same = readFileSync(resolve(built, name)).equals(readFileSync(resolve(vendored, name)));
      expect(same, `${name} is stale: run npm run build && npm run sync:desktop`).toBe(true);
    }
  });

  it('the Inspector app ships no demo data (UI-38)', () => {
    const html = readFileSync(resolve('dist/mcp-apps/inspector.html'), 'utf8');
    expect(html).not.toMatch(/nordic[ -]freight/i);
  });
});
