// Copies the built Desktop bundle (including code-split lazy chunks) to where Tauri serves it from.
// `test/unit/desktop-bundle.test.ts` builds in memory and fails whenever `ui/vendor/` drifts,
// so a UI change cannot ship without running `npm run build && npm run sync:desktop`.
import { copyFileSync, mkdirSync, readdirSync, rmSync } from 'node:fs';

const from = new URL('./dist/desktop/', import.meta.url);
const to = new URL('../../apps/escurel-desktop/ui/vendor/', import.meta.url);

mkdirSync(to, { recursive: true });

// Prune stale hashed chunks so previous builds never linger in packaged frontendDist.
for (const existing of readdirSync(to)) {
  if (existing.endsWith('.js') || existing.endsWith('.css')) {
    rmSync(new URL(existing, to), { force: true });
  }
}

for (const name of readdirSync(from).sort()) {
  copyFileSync(new URL(name, from), new URL(name, to));
  console.log(`synced ${name}`);
}
