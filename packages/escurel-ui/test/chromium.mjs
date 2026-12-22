import { existsSync, readdirSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';

/** Newest Playwright Chromium in the local cache, or an explicit override. */
export function findCachedChromium() {
  const explicit = process.env.ESCUREL_WTR_CHROME || process.env.ESCUREL_WTR_CHROMIUM;
  if (explicit) return explicit;
  const cacheDir = join(homedir(), '.cache', 'ms-playwright');
  if (!existsSync(cacheDir)) return undefined;
  const dirs = readdirSync(cacheDir)
    .filter((name) => /^chromium(_headless_shell)?-\d+$/.test(name))
    .sort()
    .reverse();
  for (const dir of dirs) {
    const candidates = [
      join(cacheDir, dir, 'chrome-headless-shell-linux64', 'chrome-headless-shell'),
      join(cacheDir, dir, 'chrome-linux64', 'chrome'),
      join(cacheDir, dir, 'chrome-linux', 'chrome'),
    ];
    for (const candidate of candidates) {
      if (existsSync(candidate)) return candidate;
    }
  }
  return undefined;
}
