// Copies the built Desktop bundle to where Tauri serves it from. `test/unit/desktop-bundle.test.ts`
// fails when the two differ, so a UI change cannot ship without this step.
import { copyFileSync, readdirSync } from 'node:fs';

const from = new URL('./dist/desktop/', import.meta.url);
const to = new URL('../../apps/escurel-desktop/ui/vendor/', import.meta.url);
for (const name of readdirSync(from)) {
  copyFileSync(new URL(name, from), new URL(name, to));
  console.log(`synced ${name}`);
}
