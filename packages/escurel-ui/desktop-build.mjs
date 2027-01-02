import * as esbuild from 'esbuild';
import { mkdirSync, writeFileSync } from 'node:fs';
import { basename, join } from 'node:path';

/**
 * Extracts the Nidorel Light stylesheet string from `src/theme/nidorel-light.css.ts`.
 */
export async function extractNidorelLightCss() {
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
  return String(nidorelCssMod.NIDOREL_LIGHT_CSS) + '\n';
}

/**
 * Builds the code-split Desktop ESM bundle + Nidorel Light stylesheet.
 *
 * When `write` is `false`, returns an in-memory map of `{ filename -> Uint8Array }`
 * without touching disk (used by unit tests to verify `apps/escurel-desktop/ui/vendor/`
 * freshness even on a clean checkout before `npm run build`).
 */
export async function buildDesktopBundle({
  production = true,
  outdir = 'dist/desktop',
  write = true,
  nidorelLightCss,
  logLevel = write ? 'info' : 'silent',
} = {}) {
  const css = nidorelLightCss ?? (await extractNidorelLightCss());
  if (write) {
    mkdirSync(outdir, { recursive: true });
  }

  const result = await esbuild.build({
    entryPoints: { 'escurel-explorer': 'src/desktop-entry.ts' },
    bundle: true,
    splitting: true,
    platform: 'browser',
    format: 'esm',
    target: 'es2022',
    outdir,
    entryNames: '[name]',
    chunkNames: '[name]-[hash]',
    tsconfig: 'tsconfig.json',
    minify: production,
    sourcemap: false,
    write,
    metafile: true,
    logLevel,
  });

  if (write) {
    writeFileSync(join(outdir, 'escurel-explorer.css'), css, 'utf8');
  }

  const files = new Map();
  if (!write && result.outputFiles) {
    for (const out of result.outputFiles) {
      files.set(basename(out.path), out.contents);
    }
    files.set('escurel-explorer.css', Buffer.from(css, 'utf8'));
  }

  return { result, css, files };
}
