// Builds @escurel/ui into three targets:
// 1. dist/esm/*               — ESM modules consumed by editors/vscode/ and JS hosts
// 2. dist/desktop/*           — Single self-contained ESM bundle + Nidorel Light CSS for Tauri Desktop
// 3. dist/mcp-apps/*.html     — Self-contained single-file SEP-1865 MCP App HTML bundles
import * as esbuild from 'esbuild';
import { mkdirSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const production = process.argv.includes('--production');
rmSync('dist', { recursive: true, force: true });
mkdirSync('dist/esm', { recursive: true });
mkdirSync('dist/desktop', { recursive: true });
mkdirSync('dist/mcp-apps', { recursive: true });

function collectTs(dir, out = []) {
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) collectTs(p, out);
    else if (name.endsWith('.ts') && !name.endsWith('.d.ts')) out.push(p);
  }
  return out;
}

// 1. ESM modules (lit external so VS Code bundles one Lit copy).
const esmEntries = collectTs('src').filter((p) => !p.startsWith('src/mcp-apps/'));
await esbuild.build({
  entryPoints: esmEntries,
  bundle: false,
  platform: 'browser',
  format: 'esm',
  target: 'es2022',
  outdir: 'dist/esm',
  outbase: 'src',
  tsconfig: 'tsconfig.json',
  sourcemap: !production,
  logLevel: 'info',
});

// Extract Nidorel Light CSS string from src/theme/nidorel-light.css.ts via esbuild bundling.
const nidorelCssBuild = await esbuild.build({
  entryPoints: ['src/theme/nidorel-light.css.ts'],
  bundle: true,
  platform: 'node',
  format: 'esm',
  target: 'es2022',
  write: false,
  tsconfig: 'tsconfig.json',
});
const nidorelCssMod = await import(
  'data:text/javascript;base64,' + Buffer.from(nidorelCssBuild.outputFiles[0].text).toString('base64')
);
const nidorelLightCss = String(nidorelCssMod.NIDOREL_LIGHT_CSS);

// 2. Desktop self-contained ESM bundle + stylesheet (zero external URLs, strict CSP safe).
await esbuild.build({
  entryPoints: ['src/desktop-entry.ts'],
  bundle: true,
  platform: 'browser',
  format: 'esm',
  target: 'es2022',
  outfile: 'dist/desktop/escurel-explorer.js',
  tsconfig: 'tsconfig.json',
  minify: production,
  sourcemap: false,
  logLevel: 'info',
});
writeFileSync('dist/desktop/escurel-explorer.css', nidorelLightCss + '\n', 'utf8');

// 3. MCP App single-file HTML bundles (zero external <script>, <link>, or http(s):// references).
const mcpApps = [
  { name: 'explorer', title: 'Escurel Knowledge Explorer', entry: 'src/mcp-apps/explorer-app.ts' },
  { name: 'page', title: 'Escurel Page', entry: 'src/mcp-apps/page-app.ts' },
  { name: 'skill', title: 'Escurel Skill', entry: 'src/mcp-apps/skill-app.ts' },
  { name: 'review', title: 'Escurel Draft Review', entry: 'src/mcp-apps/review-app.ts' },
  { name: 'inspector', title: 'Escurel Inspector', entry: 'src/mcp-apps/inspector-app.ts' },
  { name: 'run', title: 'Escurel Run Detail', entry: 'src/mcp-apps/run-app.ts' },
  { name: 'inbox', title: 'Escurel Inbox', entry: 'src/mcp-apps/inbox-app.ts' },
];

for (const app of mcpApps) {
  const result = await esbuild.build({
    entryPoints: [app.entry],
    bundle: true,
    platform: 'browser',
    format: 'iife',
    target: 'es2022',
    write: false,
    tsconfig: 'tsconfig.json',
    minify: production,
    sourcemap: false,
  });
  // Escape closing script tags defensively inside inline JS.
  const js = result.outputFiles[0].text.replace(/<\/script/gi, '<\\/script');
  const html = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>${app.title}</title>
<style>
${nidorelLightCss}
html, body { margin: 0; padding: 0; height: 100%; background: var(--vscode-editor-background, #FFFFFF); color: var(--vscode-foreground, #0F172A); font-family: var(--vscode-font-family, system-ui, -apple-system, sans-serif); font-size: var(--vscode-font-size, 13px); }
#app { height: 100%; min-height: 540px; display: flex; flex-direction: column; }
#app > * { flex: 1; min-height: 0; }
</style>
</head>
<body>
<div id="app"></div>
<script>${js}</script>
</body>
</html>
`;
  writeFileSync(join('dist/mcp-apps', `${app.name}.html`), html, 'utf8');
}

// Report sizes for visibility.
for (const target of [
  'dist/desktop/escurel-explorer.js',
  'dist/desktop/escurel-explorer.css',
  ...mcpApps.map((a) => `dist/mcp-apps/${a.name}.html`),
]) {
  const bytes = statSync(target).size;
  console.log(`${target}: ${(bytes / 1024).toFixed(1)} KiB`);
}
