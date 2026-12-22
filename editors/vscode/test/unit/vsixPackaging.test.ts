import { listFiles, PackageManager } from '@vscode/vsce';
import { execFileSync } from 'node:child_process';
import { cpSync, existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';

// The release job packages with `--no-dependencies`: `node_modules` is never in the archive.
const root = process.cwd();
const VENDORED = 'dist/vendor/loro-crdt';
let files: string[] = [];
let installed = '';

beforeAll(async () => {
  if (!existsSync('dist/extension.js')) execFileSync('node', ['esbuild.mjs', '--production']);
  files = await listFiles({ cwd: root, packageManager: PackageManager.None });
  installed = mkdtempSync(join(tmpdir(), 'escurel-vsix-'));
  for (const f of files) cpSync(join(root, f), join(installed, f), { recursive: true });
}, 120_000);

afterAll(() => rmSync(installed, { recursive: true, force: true }));

/** Runs code the way the extension host does: from the installed files, with only `vscode` provided. */
function inHost(code: string): string {
  const stub = `
    const Module = require('module');
    const load = Module._load;
    const any = () => new Proxy(function () {}, { get: (_, k) => k === Symbol.toPrimitive ? () => '' : k === 'prototype' ? {} : any(), construct: () => ({}), apply: () => any() });
    Module._load = (id, ...rest) => id === 'vscode' ? any() : load(id, ...rest);
  `;
  return execFileSync('node', ['-e', stub + code], {
    cwd: installed,
    encoding: 'utf8',
    env: { PATH: process.env.PATH ?? '' },
  });
}

describe('the packaged extension', () => {
  it('ships no test bundles, sources or node_modules', () => {
    expect(files.filter((f) => /^(dist\/test|src|test|node_modules)\//.test(f))).toEqual([]);
  });

  it('ships every file package.json contributes, plus licence and changelog', () => {
    const manifest = readFileSync('package.json', 'utf8');
    const { contributes, main, icon, license } = JSON.parse(manifest) as {
      contributes: unknown;
      main: string;
      icon?: string;
      license?: string;
    };
    const paths = [...JSON.stringify(contributes).matchAll(/"((?:\.\/)?(?:media|themes|dist)\/[^"]+)"/g)]
      .map((m) => m[1]!)
      .concat(main, icon ?? [])
      .map((p) => p.replace(/^\.\//, ''));
    expect(paths).toContain('themes/escurel-calm-color-theme.json');
    for (const p of paths) expect(files, p).toContain(p);
    expect(files).toEqual(expect.arrayContaining(['LICENSE', 'CHANGELOG.md', 'README.md']));
    if (license?.startsWith('SEE LICENSE IN ')) {
      expect(files).toContain(license.slice('SEE LICENSE IN '.length).trim());
    }
  });

  it('ships the loro runtime without its types and source maps', () => {
    expect(files).toContain(`${VENDORED}/nodejs/loro_wasm_bg.wasm`);
    expect(files.filter((f) => f.startsWith(VENDORED) && /\.(d\.ts|map)$/.test(f))).toEqual([]);
  });

  it('loads without node_modules, and its CRDT works', () => {
    expect(inHost(`console.log(typeof require('./dist/extension.js').activate)`)).toBe('function\n');
    expect(
      inHost(`const { LoroDoc } = require('./${VENDORED}/nodejs/index.js');
        const d = new LoroDoc(); d.getText('t').insert(0, 'ok'); console.log(d.getText('t').toString())`),
    ).toBe('ok\n');
  });

  it('rebuilds before every vsce package', () => {
    const { scripts } = JSON.parse(readFileSync('package.json', 'utf8')) as {
      scripts: Record<string, string>;
    };
    expect(scripts['vscode:prepublish']).toBe('npm run build');
  });
});
