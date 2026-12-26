// Two bundles: the extension host (CommonJS, `vscode` external) and one ESM
// bundle per webview under webview/<name>/main.ts → dist/webview/<name>.js.
import * as esbuild from 'esbuild';
import { cpSync, readdirSync, existsSync, rmSync } from 'node:fs';
import { join, resolve } from 'node:path';

const litAlias = {
  lit: resolve('node_modules/lit'),
  'lit/decorators.js': resolve('node_modules/lit/decorators.js'),
  'lit/directive.js': resolve('node_modules/lit/directive.js'),
  'lit/directives/unsafe-html.js': resolve('node_modules/lit/directives/unsafe-html.js'),
  'lit/directives/style-map.js': resolve('node_modules/lit/directives/style-map.js'),
  'lit/directives/class-map.js': resolve('node_modules/lit/directives/class-map.js'),
};

const production = process.argv.includes('--production');
const watch = process.argv.includes('--watch');

// A renamed or deleted source leaves its old bundle behind, and the integration
// suites load every `*.test.js` they find — so a stale bundle keeps running, and
// a test that was renamed runs twice under two names. One of those cost an hour:
// the orphan consumed the fixture the live test needed. Never skipped in watch
// mode either, where renames are most frequent.
if (!watch) rmSync('dist', { recursive: true, force: true });

const webviews = readdirSync('webview', { withFileTypes: true })
  .filter((d) => d.isDirectory() && existsSync(join('webview', d.name, 'main.ts')))
  .map((d) => d.name);

// `loro-crdt` cannot be bundled: its Node build reads a `.wasm` file next to itself. It ships as a copy
// inside `dist/`, so the extension loads whether or not `vsce package` keeps `node_modules`.
const LORO = 'vendor/loro-crdt';
function vendorLoro() {
  const from = 'node_modules/loro-crdt';
  const to = join('dist', LORO);
  cpSync(join(from, 'package.json'), join(to, 'package.json'));
  cpSync(join(from, 'nodejs'), join(to, 'nodejs'), {
    recursive: true,
    filter: (src) => !/\.(d\.ts|map)$/.test(src),
  });
}

/** @type {import('esbuild').Plugin} */
const vendoredLoro = {
  name: 'vendored-loro',
  setup(build) {
    build.onResolve({ filter: /^loro-crdt$/ }, () => ({
      path: `./${LORO}/nodejs/index.js`,
      external: true,
    }));
  },
};

/** @type {import('esbuild').BuildOptions} */
const host = {
  entryPoints: ['src/extension.ts'],
  bundle: true,
  platform: 'node',
  format: 'cjs',
  target: 'node22',
  external: ['vscode'],
  plugins: [vendoredLoro],
  outfile: 'dist/extension.js',
  sourcemap: !production,
  minify: production,
  logLevel: 'info',
};

/** @type {import('esbuild').BuildOptions} */
const webview = {
  entryPoints: Object.fromEntries(webviews.map((n) => [n, `webview/${n}/main.ts`])),
  bundle: true,
  platform: 'browser',
  format: 'esm',
  target: 'es2022',
  outdir: 'dist/webview',
  tsconfig: 'tsconfig.webview.json',
  alias: litAlias,
  sourcemap: !production,
  minify: production,
  logLevel: 'info',
};

/** @type {import('esbuild').BuildOptions} */
const integration = {
  entryPoints: [
    'test/integration/runTests.ts',
    // Three suite roots, each with its own gateway: `suite` runs against the
    // crm-demo corpus, `cascade` against a seed with an empty inbox and a real
    // runner, `controls` the same with a runner whose harness idles, so a run is
    // still live when it is cancelled. See the header of runTests.ts for why
    // they cannot share one.
    ...['suite', 'cascade', 'controls'].flatMap((dir) => [
      `test/integration/${dir}/index.ts`,
      ...readdirSync(`test/integration/${dir}`)
        .filter((f) => f.endsWith('.test.ts'))
        .map((f) => `test/integration/${dir}/${f}`),
    ]),
  ],
  bundle: true,
  platform: 'node',
  format: 'cjs',
  target: 'node22',
  // `loro-crdt` is external here because its
  // Node build `require`s a `.wasm` file next to itself, which a bundle cannot
  // carry. Bundling it makes the integration suite fail at load, not at use.
  external: ['vscode', 'mocha', '@vscode/test-electron', 'loro-crdt'],
  outdir: 'dist/test/integration',
  logLevel: 'info',
};

/** @type {import('esbuild').BuildOptions} */
const harness = {
  // One harness page per webview, each loading its own bundle with a recorded fixture.
  entryPoints: {
    harness: 'test/visual/harness/main.ts',
    'run-harness': 'test/visual/harness/run.ts',
    'thread-harness': 'test/visual/harness/thread.ts',
    'details-harness': 'test/visual/harness/details.ts',
    'skill-harness': 'test/visual/harness/skill.ts',
    'overview-harness': 'test/visual/harness/overview.ts',
    'chat-harness': 'test/visual/harness/chat.ts',
  },
  bundle: true,
  platform: 'browser',
  format: 'esm',
  target: 'es2022',
  outdir: 'dist/test/visual',
  tsconfig: 'tsconfig.webview.json',
  alias: litAlias,
  logLevel: 'info',
};

vendorLoro();

const configs = [
  host,
  ...(webviews.length ? [webview] : []),
  harness,
  ...(existsSync('test/integration/runTests.ts') ? [integration] : []),
];

if (watch) {
  const contexts = await Promise.all(configs.map((c) => esbuild.context(c)));
  await Promise.all(contexts.map((c) => c.watch()));
  console.log('watching…');
} else {
  await Promise.all(configs.map((c) => esbuild.build(c)));
}
