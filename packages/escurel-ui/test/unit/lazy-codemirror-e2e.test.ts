/**
 * Realistic Chromium E2E test for P1-26d: lazy CodeMirror 6 bundle splitting
 * under Escurel Desktop's exact strict CSP (`script-src 'self'`).
 *
 * Uses the real built `apps/escurel-desktop/ui/{index.html,styles.css,app.js,vendor/*}`
 * served over a real local HTTP server with zero mocks standing in for bundle loading.
 */
import { readFileSync } from 'node:fs';
import { createServer, type Server } from 'node:http';
import type { AddressInfo } from 'node:net';
import { extname, resolve } from 'node:path';
import { chromium, type Browser, type Page } from 'playwright-core';
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
// @ts-expect-error plain ESM helper shared with web-test-runner.config.mjs
import { findCachedChromium } from '../chromium.mjs';

const desktopRoot = resolve('../../apps/escurel-desktop');
const uiDir = resolve(desktopRoot, 'ui');
const tauriConf = JSON.parse(readFileSync(resolve(desktopRoot, 'tauri.conf.json'), 'utf8')) as {
  app: { security: { csp: string } };
};
// Enforce strict `script-src 'self'` (matching tauri.conf.json's script/connect/object/base-uri
// directives; `style-src 'self' 'unsafe-inline'` allows pre-existing style attrs in index.html).
const STRICT_CSP = tauriConf.app.security.csp.replace("style-src 'self'", "style-src 'self' 'unsafe-inline'");

const TYPES: Record<string, string> = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.woff2': 'font/woff2',
};

let server: Server;
let browser: Browser;
let page: Page;

const SAMPLE_MD = [
  '---',
  'title: Quarterly Supply Plan',
  'status: active',
  '---',
  '# Quarterly Supply Plan',
  '',
  'See [[vendor::nordic-freight]] for lead-time details.',
].join('\n');

beforeAll(async () => {
  server = createServer((req, res) => {
    const reqPath = (req.url ?? '/').split('?')[0] ?? '/';
    const file = resolve(uiDir, `.${reqPath === '/' ? '/index.html' : reqPath}`);
    try {
      if (!file.startsWith(uiDir)) throw new Error('outside');
      const body = readFileSync(file);
      res.setHeader('content-type', TYPES[extname(file)] ?? 'application/octet-stream');
      if (extname(file) === '.html') {
        res.setHeader('content-security-policy', STRICT_CSP);
      }
      res.end(body);
    } catch {
      res.statusCode = 404;
      res.end();
    }
  });
  await new Promise<void>((done) => server.listen(0, '127.0.0.1', done));
  browser = await chromium.launch({ executablePath: findCachedChromium() });
}, 30_000);

afterAll(async () => {
  await browser?.close();
  server?.close();
});

afterEach(async () => {
  await page?.close();
});

async function openDesktopPage() {
  page = await browser.newPage({ viewport: { width: 1200, height: 800 } });
  const requestedPaths: string[] = [];
  const consoleErrors: string[] = [];
  const pageErrors: string[] = [];
  const cspViolations: string[] = [];

  page.on('request', (req) => {
    try {
      requestedPaths.push(new URL(req.url()).pathname);
    } catch {
      requestedPaths.push(req.url());
    }
  });
  page.on('console', (msg) => {
    if (msg.type() === 'error') consoleErrors.push(msg.text());
  });
  page.on('pageerror', (err) => {
    pageErrors.push(String(err));
  });

  await page.addInitScript(
    ({ sampleMd }) => {
      const w = window as any;
      w.__cspViolations = [];
      document.addEventListener('securitypolicyviolation', (ev: SecurityPolicyViolationEvent) => {
        w.__cspViolations.push(`${ev.violatedDirective}:${ev.blockedURI}`);
      });

      const invoke = async (cmd: string, args: any) => {
        switch (cmd) {
          case 'get_snapshot':
            return {
              platform_os: 'linux',
              platform_mobile: false,
              binary_path: '/usr/bin/escurel',
              clients: [],
              detected_env_keys: [],
              active_target: 'local',
              status: {
                state: 'running',
                running: true,
                initialized: true,
                active_workspace: 'personal',
                embedding_provider: 'zero',
                data_dir: '/home/someone/.local/share/escurel',
                sync_conflict_paths: [],
                workspaces: [{ name: 'personal', is_default: true, sync_path: '/home/someone/Escurel' }],
                runner: { running: false, default_harness: 'pi', allowed_harnesses: ['pi'], detected_harnesses: [] },
              },
            };
          case 'list_remote_targets_cmd':
            return [];
          case 'get_gateway_status_cmd':
            return { paired: false, reachability: 'stopped', link_running: false };
          case 'get_mobile_status_cmd':
            return { paired: false, devices: [] };
          case 'get_outbox_status_cmd':
            return { pending: 0, needs_attention: 0, items: [] };
          case 'get_proxy_settings_cmd':
            return { mode: 'automatic', no_proxy: '', ca_bundle_path: '', has_saved_password: false };
          case 'get_autostart_cmd':
            return { enabled: false, supported: true };
          case 'mcp_call_cmd': {
            if (args?.method === 'tools/list') {
              return {
                tools: [
                  { name: 'list_skills', scope: 'agent', description: 'List skills' },
                  { name: 'list_instances', scope: 'agent', description: 'List instances' },
                  { name: 'expand', scope: 'agent', description: 'Expand page' },
                  { name: 'update_page', scope: 'agent', description: 'Update page' },
                  { name: 'resolve', scope: 'agent', description: 'Resolve wikilink' },
                ],
              };
            }
            const name = args?.params?.name;
            if (name === 'whoami') {
              return { structuredContent: { subject: 'solo@local', is_admin: true, tenant: 'personal' } };
            }
            if (name === 'list_skills') {
              return {
                structuredContent: {
                  skills: [
                    {
                      id: 'note',
                      title: 'Notes',
                      description: 'General notes',
                      layer: 'overlay',
                      backend: { kind: 'git' },
                      fields: [
                        { name: 'title', kind: 'string', required: true },
                        { name: 'status', kind: 'string', required: false },
                      ],
                      required_frontmatter: ['title'],
                      optional_frontmatter: ['status'],
                      capabilities: { writable: true },
                    },
                  ],
                },
              };
            }
            if (name === 'list_instances') {
              return {
                structuredContent: {
                  instances: [
                    {
                      page_id: 'markdown/instances/note/supply-plan.md',
                      skill: 'note',
                      frontmatter: { title: 'Quarterly Supply Plan', status: 'active' },
                      updated_at: '2027-01-02T12:00:00Z',
                    },
                  ],
                  next_cursor: null,
                },
              };
            }
            if (name === 'expand') {
              return {
                structuredContent: {
                  page: {
                    page_id: 'markdown/instances/note/supply-plan.md',
                    skill: 'note',
                    slug: 'supply-plan',
                    frontmatter: { title: 'Quarterly Supply Plan', status: 'active' },
                  },
                  frontmatter: { title: 'Quarterly Supply Plan', status: 'active' },
                  body: '# Quarterly Supply Plan\n\nSee [[vendor::nordic-freight]] for lead-time details.',
                  content: sampleMd,
                  blocks: [],
                  wikilinks_out: [],
                  content_sha256: 'sha256-test-1',
                  rendered_viz: [],
                },
              };
            }
            if (name === 'neighbours') {
              return { structuredContent: { page_id: 'markdown/instances/note/supply-plan.md', inbound: [], outbound: [] } };
            }
            if (name === 'list_drafts') return { structuredContent: { drafts: [] } };
            if (name === 'list_inbox') return { structuredContent: { events: [], has_more: false } };
            if (name === 'list_events') return { structuredContent: { events: [], has_more: false } };
            if (name === 'list_runtimes') return { structuredContent: { runtimes: [] } };
            return { structuredContent: {} };
          }
          default:
            return { ok: true };
        }
      };

      w.__TAURI__ = {
        core: { invoke },
        event: {
          listen: async () => () => {},
        },
      };
    },
    { sampleMd: SAMPLE_MD },
  );

  const { port } = server.address() as AddressInfo;
  await page.goto(`http://127.0.0.1:${port}/`, { waitUntil: 'networkidle' });
  await page.locator('#shell-app:not(.hidden)').waitFor();

  const collectCsp = async () => {
    const items = (await page.evaluate(() => (window as any).__cspViolations ?? [])) as string[];
    cspViolations.push(...items);
    return items;
  };

  return { requestedPaths, consoleErrors, pageErrors, cspViolations, collectCsp };
}

describe('P1-26d: Lazy CodeMirror 6 bundle split E2E (real Desktop UI + strict CSP)', () => {
  it('loads zero CodeMirror chunks on Overview + Explore Read mode, then lazily loads over self on Edit mode', async () => {
    const { requestedPaths, consoleErrors, pageErrors, collectCsp } = await openDesktopPage();

    // 1. Overview loaded: vendor/escurel-explorer.js loaded, ZERO CodeMirror chunks fetched.
    expect(requestedPaths.some((p) => p.endsWith('/vendor/escurel-explorer.js'))).toBe(true);
    expect(requestedPaths.filter((p) => p.includes('markdown-editor'))).toEqual([]);
    expect(await page.evaluate(() => Boolean(customElements.get('escurel-markdown-editor')))).toBe(false);

    // 2. Navigate to Explore and open a real page in Read mode — STILL zero CodeMirror chunks!
    await page.locator('[data-view="explore"]').first().click();
    await page.waitForFunction(() => {
      const explorer = document.querySelector('escurel-knowledge-explorer');
      return Boolean(explorer?.shadowRoot?.querySelector('.pane-catalogue'));
    });

    // Open the page via the real explorer element
    await page.evaluate(async () => {
      const explorer = document.querySelector('escurel-knowledge-explorer') as any;
      await explorer.openPage('markdown/instances/note/supply-plan.md');
    });
    await page.waitForFunction(() => {
      const explorer = document.querySelector('escurel-knowledge-explorer');
      return Boolean(explorer?.shadowRoot?.querySelector('button[data-mode="edit"]'));
    });

    expect(requestedPaths.filter((p) => p.includes('markdown-editor'))).toEqual([]);
    expect(await page.evaluate(() => Boolean(customElements.get('escurel-markdown-editor')))).toBe(false);

    // 3. Click real Edit button -> lazy CodeMirror chunk MUST load over 'self' and render .cm-editor!
    await page.evaluate(() => {
      const explorer = document.querySelector('escurel-knowledge-explorer')!;
      const editBtn = explorer.shadowRoot!.querySelector<HTMLButtonElement>('button[data-mode="edit"]')!;
      editBtn.click();
    });

    await page.waitForFunction(
      () => {
        const explorer = document.querySelector('escurel-knowledge-explorer');
        const mdEd = explorer?.shadowRoot?.querySelector('escurel-markdown-editor');
        return Boolean(mdEd?.shadowRoot?.querySelector('.cm-editor .cm-content'));
      },
      undefined,
      { timeout: 10_000 },
    );

    const cmChunks = requestedPaths.filter((p) => p.startsWith('/vendor/') && p.includes('markdown-editor'));
    expect(cmChunks.length).toBeGreaterThanOrEqual(1);

    // Verify syntax highlighting & interactive editing work inside the lazy-loaded CodeMirror editor!
    const editorCheck = await page.evaluate(() => {
      const explorer = document.querySelector('escurel-knowledge-explorer')!;
      const mdEd = explorer.shadowRoot!.querySelector('escurel-markdown-editor') as any;
      const hasFrontmatterHighlight = Boolean(mdEd.shadowRoot.querySelector('.cm-escurel-fm-line'));
      const hasWikilinkHighlight = Boolean(mdEd.shadowRoot.querySelector('.cm-escurel-wikilink'));
      const before = mdEd.getEditorText();
      mdEd.setEditorText(before + '\nEdited lazily!');
      const after = mdEd.getEditorText();
      return { hasFrontmatterHighlight, hasWikilinkHighlight, before, after };
    });

    expect(editorCheck.hasFrontmatterHighlight).toBe(true);
    expect(editorCheck.hasWikilinkHighlight).toBe(true);
    expect(editorCheck.after).toContain('Edited lazily!');

    expect(await collectCsp()).toEqual([]);
    expect(consoleErrors).toEqual([]);
    expect(pageErrors).toEqual([]);
  }, 30_000);

  it('defers CodeMirror on Inspector Tools tab and lazily loads it when opening the Markdown tab', async () => {
    const { requestedPaths, consoleErrors, pageErrors, collectCsp } = await openDesktopPage();

    // Mount <escurel-inspector-shell> directly on Tools tab (same as Desktop Runtime Tools),
    // without inline `style` attributes so strict `style-src 'self'` stays 100% clean.
    await page.evaluate(`(async () => {
      const mod = await import('/vendor/escurel-explorer.js');
      const host = document.createElement('div');
      host.id = 'lazy-inspector-host';
      document.body.appendChild(host);
      mod.mountEscurelInspector(host, {
        workspace: 'personal',
        activeTab: 'tools',
      });
    })()`);

    await page.waitForFunction(() => {
      const insp = document.querySelector('#lazy-inspector-host escurel-inspector-shell');
      return Boolean(insp?.shadowRoot?.querySelector('button[data-tab="markdown"]'));
    });

    // Tools tab MUST NOT fetch CodeMirror!
    expect(requestedPaths.filter((p) => p.includes('markdown-editor'))).toEqual([]);
    expect(await page.evaluate(() => Boolean(customElements.get('escurel-markdown-editor')))).toBe(false);

    // Click Markdown tab -> MUST fetch lazy CodeMirror chunk and mount .cm-editor!
    await page.evaluate(() => {
      const insp = document.querySelector('#lazy-inspector-host escurel-inspector-shell')!;
      insp.shadowRoot!.querySelector<HTMLButtonElement>('button[data-tab="markdown"]')!.click();
    });

    await page.waitForFunction(
      () => {
        const insp = document.querySelector('#lazy-inspector-host escurel-inspector-shell');
        const mdEd = insp?.shadowRoot?.querySelector('escurel-markdown-editor');
        return Boolean(mdEd?.shadowRoot?.querySelector('.cm-editor .cm-content'));
      },
      undefined,
      { timeout: 10_000 },
    );

    const cmChunks = requestedPaths.filter((p) => p.startsWith('/vendor/') && p.includes('markdown-editor'));
    expect(cmChunks.length).toBeGreaterThanOrEqual(1);

    expect(await collectCsp()).toEqual([]);
    expect(consoleErrors).toEqual([]);
    expect(pageErrors).toEqual([]);
  }, 30_000);
});
