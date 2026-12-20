import { esbuildPlugin } from '@web/dev-server-esbuild';
import { playwrightLauncher } from '@web/test-runner-playwright';
import { existsSync, readdirSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';

function findCachedChromium() {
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

const executablePath = findCachedChromium();

export default {
  files: 'test/component/**/*.test.ts',
  nodeResolve: true,
  plugins: [esbuildPlugin({ ts: true, json: true, target: 'es2022', tsconfig: 'tsconfig.json' })],
  ...(process.env.ESCUREL_WTR_TIMEOUT_MS
    ? { testFramework: { config: { timeout: Number(process.env.ESCUREL_WTR_TIMEOUT_MS) } } }
    : {}),
  ...(process.env.ESCUREL_WTR_FINISH_MS
    ? { testsFinishTimeout: Number(process.env.ESCUREL_WTR_FINISH_MS) }
    : {}),
  browsers: [
    playwrightLauncher({
      product: 'chromium',
      ...(executablePath ? { launchOptions: { executablePath } } : {}),
    }),
  ],
};
