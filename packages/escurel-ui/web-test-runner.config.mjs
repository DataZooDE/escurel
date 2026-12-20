import { esbuildPlugin } from '@web/dev-server-esbuild';
import { playwrightLauncher } from '@web/test-runner-playwright';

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
      ...(process.env.ESCUREL_WTR_CHROME
        ? { launchOptions: { executablePath: process.env.ESCUREL_WTR_CHROME } }
        : {}),
    }),
  ],
};
