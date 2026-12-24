/** Runs the real Desktop WebView page in Chromium; only the Tauri IPC is replaced. */
import { readFileSync } from 'node:fs';
import { createServer, type Server } from 'node:http';
import type { AddressInfo } from 'node:net';
import { extname, resolve } from 'node:path';
import { chromium, type Browser, type Page } from 'playwright-core';
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
// @ts-expect-error plain ESM helper shared with web-test-runner.config.mjs
import { findCachedChromium } from '../chromium.mjs';

const ui = resolve('../../apps/escurel-desktop/ui');
const TYPES: Record<string, string> = {
  '.html': 'text/html',
  '.js': 'text/javascript',
  '.css': 'text/css',
  '.svg': 'image/svg+xml',
};
const DATA = '/home/someone/.local/share/dev.escurel.desktop/a-rather-long-profile-directory';

let server: Server;
let browser: Browser;
let page: Page;

beforeAll(async () => {
  server = createServer((req, res) => {
    const path = (req.url ?? '/').split('?')[0];
    const file = resolve(ui, `.${path === '/' ? '/index.html' : path}`);
    try {
      if (!file.startsWith(ui)) throw new Error('outside');
      const body = readFileSync(file);
      res.setHeader('content-type', TYPES[extname(file)] ?? 'application/octet-stream');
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

interface Mock {
  running?: boolean;
  runner?: boolean;
  /** JS source of `(cmd, args) => result | undefined`, tried before the defaults. */
  on?: string;
}

async function open({ running = true, runner = false, on = '() => undefined' }: Mock = {}): Promise<void> {
  page = await browser.newPage({ viewport: { width: 900, height: 700 } });
  await page.addInitScript(
    ({ running, runner, on, DATA }) => {
      const w = window as any;
      const override = (0, eval)(on);
      w.calls = [];
      w.running = running;
      w.lineage = [];
      const log = Array.from({ length: 400 }, (_, i) => `line ${i}`).join('\n');
      const invoke = async (cmd: string, args: any) => {
        w.calls.push({ cmd, args });
        const custom = override(cmd, args);
        if (custom !== undefined) return custom;
        switch (cmd) {
          case 'get_snapshot':
            return {
              platform_os: 'linux',
              binary_path: '/usr/bin/escurel',
              clients: [],
              detected_env_keys: [],
              status: {
                state: w.running ? 'running' : 'stopped',
                running: w.running,
                initialized: true,
                active_workspace: 'personal',
                embedding_provider: 'zero',
                data_dir: DATA,
                sync_conflict_paths: [],
                workspaces: [{ name: 'personal', is_default: true, sync_path: '/home/someone/Escurel' }],
                runner: {
                  running: runner,
                  default_harness: 'pi',
                  allowed_harnesses: ['claude', 'pi'],
                  detected_harnesses: [
                    { name: 'claude', path: '/usr/bin/claude' },
                    { name: 'pi', path: '/usr/bin/pi' },
                  ],
                },
              },
            };
          case 'get_runtime_details_cmd':
            return {
              workspace: 'personal',
              data_dir: DATA,
              processes: [
                { name: 'escurel-server', running: true, binary_path: `${DATA}/bin/escurel-server`, lock_path: `${DATA}/server.lock` },
              ],
              databases: [{ label: 'Index', kind: 'duckdb', path: `${DATA}/workspaces/personal/index.duckdb`, exists: true, bytes: 1 }],
              mcp_endpoints: [],
              mcp_tools: [],
              mcp_resources: [],
            };
          case 'read_log_tail_cmd':
            return { kind: args.kind, path: `${DATA}/${args.kind}.log`, exists: true, bytes: 9, total_lines_returned: 400, truncated: false, content: log };
          case 'mcp_call_cmd': {
            const name = args.params?.name;
            const value = name === 'list_lineage' ? { root_event_id: 'ev-1', nodes: w.lineage } : {};
            return { content: [{ type: 'text', text: JSON.stringify(value) }], structuredContent: value };
          }
          default:
            return {};
        }
      };
      w.__ESCUREL_MOCK_TAURI__ = { invoke, listen: async () => () => undefined };
      try {
        localStorage.setItem('escurel.onboarding.dismissed', '1');
      } catch {
        // Storage is optional here.
      }
    },
    { running, runner, on, DATA },
  );
  await page.goto(`http://127.0.0.1:${(server.address() as AddressInfo).port}/`);
  await page.waitForFunction(() => (window as any).calls.length > 0);
}

const nav = (view: string) => page.locator(`.nav-item[data-view="${view}"]`).first().click();
const toast = () => page.locator('#toast-slot .toast');

/** Dispatch a workbench event from the mounted panel and report whether the host took it. */
const emit = (mount: string, type: string, detail: unknown) =>
  page.evaluate(
    ({ mount, type, detail }) => {
      const target = document.querySelector(`${mount} > *`)!;
      const event = new CustomEvent(type, { detail, bubbles: true, composed: true, cancelable: true });
      target.dispatchEvent(event);
      return event.defaultPrevented;
    },
    { mount, type, detail },
  );

// A real browser on a busy machine can need more than the default 5 s.
describe('Desktop WebView', { timeout: 30_000 }, () => {
  it('shows a failed action as a short alert that leads to the server log (UI-03, UI-05)', async () => {
    await open({
      running: false,
      on: `(cmd) => cmd === 'save_api_key_and_set_embedding_cmd'
        ? Promise.reject('\\u001b[31mbad key\\u001b[0m ' + 'x\\n'.repeat(400)) : undefined`,
    });
    await nav('search');
    await page.locator('#mode-card-hybrid').click();
    await page.locator('#embedding-api-key-input').fill('sk-typed-secret');
    const button = page.locator('#embedding-apply-btn');
    expect((await button.textContent())?.trim()).toBe('Save & Start Daemon');
    const before = await page.evaluate(() => (window as any).calls.filter((c: any) => c.cmd === 'get_snapshot').length);
    await button.click();
    await toast().waitFor();
    expect(await toast().getAttribute('role')).toBe('alert');
    expect(await toast().textContent()).not.toContain('\u001b');
    expect((await toast().boundingBox())!.height).toBeLessThan(200);
    expect(await page.locator('#embedding-api-key-input').inputValue()).toBe('');
    const after = await page.evaluate(() => (window as any).calls.filter((c: any) => c.cmd === 'get_snapshot').length);
    expect(after).toBeGreaterThan(before);
    await toast().getByRole('button', { name: 'View server log' }).click();
    expect(await page.locator('#rt-server-log-pre').isVisible()).toBe(true);
  });

  it('reports a rolled-back save as a failure (UI-04)', async () => {
    await open({
      on: `(cmd) => cmd === 'save_api_key_and_set_embedding_cmd'
        ? { saved: false, restarted: false, rolled_back: true, daemon_running: true, error: 'The daemon did not start: bad model' } : undefined`,
    });
    await nav('search');
    expect((await page.locator('#embedding-apply-btn').textContent())?.trim()).toBe('Save & Restart Daemon');
    expect(await page.locator('#embedding-current-chip').textContent()).toBe('Current: Offline keyword');
    await page.locator('#embedding-apply-btn').click();
    await toast().waitFor();
    const text = await toast().textContent();
    expect(text).toContain('bad model');
    expect(text).toContain('Your previous settings were restored');
    expect(await page.locator('#embedding-status').textContent()).toBe('');
  });

  it('confirms a save once and suggests the current Gemini model (UI-24, UI-32)', async () => {
    await open({ on: `(cmd) => cmd === 'save_api_key_and_set_embedding_cmd' ? { saved: true, restarted: true } : undefined` });
    await nav('search');
    expect(await page.locator('#embedding-model-input').getAttribute('placeholder')).toBe('gemini-embedding-001 (default)');
    await page.locator('#embedding-apply-btn').click();
    await toast().waitFor();
    expect(await page.locator('#embedding-status').textContent()).toBe('');
    expect(await page.locator('#nav-settings').innerText()).toBe('Settings');
  });

  it('lists pi as a detected, allowable harness but not as a default (UI-19, UI-28)', async () => {
    await open();
    await nav('settings');
    expect(await page.locator('#runner-harnesses-list').innerText()).toContain('pi');
    const pi = page.getByLabel('Allow pi harness');
    expect(await pi.isChecked()).toBe(true);
    expect(await pi.isEnabled()).toBe(true);
    const option = page.locator('#runner-default-harness option[value="pi"]');
    expect(await option.evaluate((o: any) => o.disabled)).toBe(true);
    expect(await option.textContent()).toContain('not supported by this runner yet');
    expect(await page.locator('#runner-default-harness').inputValue()).toBe('claude');
    const css = await page.locator('.runner-allow-option').first().evaluate((n) => {
      const s = getComputedStyle(n);
      return [s.display, s.gap, s.marginBottom];
    });
    expect(css).toEqual(['flex', '6px', '0px']);
    expect(await page.locator('#runner-config-locked-hint').isVisible()).toBe(false);

    await page.close();
    await open({ runner: true });
    await nav('settings');
    expect(await page.locator('#runner-config-locked-hint').innerText()).toBe('Stop the runner to change these.');
    expect(await page.getByLabel('Allow pi harness').isEnabled()).toBe(false);
  });

  it('opens the run an event caused, and waits while there is none (UI-23)', async () => {
    await open({ runner: true });
    await nav('explore');
    await page.waitForSelector('#explore-mount > *');
    expect(await emit('#explore-mount', 'escurel-open-run', { eventId: 'ev-1' })).toBe(true);
    await toast().waitFor();
    expect(await toast().textContent()).toContain('Waiting for a runner to pick up this event.');
    const asked = await page.evaluate(() => (window as any).calls.filter((c: any) => c.args?.params?.name === 'list_lineage').map((c: any) => c.args.params.arguments));
    expect(asked[0]).toEqual({ root_event_id: 'ev-1' });
    await page.evaluate(() => {
      (window as any).lineage = [
        { id: 'ev-1', type: 'event', parent: null, state: 'processed' },
        { id: 'run-7', type: 'run', parent: 'ev-1', state: 'running' },
      ];
    });
    await toast().waitFor({ state: 'detached', timeout: 8_000 });
    const loaded = await page.evaluate(() => (document.querySelector('#runs-mount escurel-runs-panel') as any)?.initialRunId || (window as any).calls.some((c: any) => JSON.stringify(c.args ?? {}).includes('run-7')));
    expect(loaded).toBeTruthy();
  });

  it('offers to start the runner when Runs is still locked (UI-13, UI-23)', async () => {
    await open();
    await nav('explore');
    await page.waitForSelector('#explore-mount > *');
    await emit('#explore-mount', 'escurel-open-run', { eventId: 'ev-1' });
    await toast().waitFor();
    expect(await toast().textContent()).toContain('Start Local Runner');
    expect(await page.locator('#settings-runner-card').isVisible()).toBe(true);
  });

  it('takes the workbench navigation events it can handle (UI-13)', async () => {
    await open({ runner: true });
    await nav('explore');
    await page.waitForSelector('#explore-mount > *');
    expect(await emit('#explore-mount', 'escurel-show-runs', { pageId: 'skill/x' })).toBe(true);
    await page.waitForSelector('#runs-mount > *');
    for (const [type, detail, method] of [
      ['escurel-view-skill', { skill: 'triage' }, 'openSkill'],
      ['escurel-review-draft', { draftId: 'd-1' }, 'openDraft'],
      ['escurel-open-page', { pageId: 'p-1' }, 'openPage'],
    ] as const) {
      await page.evaluate((method) => {
        const explorer = document.querySelector('#explore-mount escurel-knowledge-explorer') as any;
        explorer[method] = (id: string) => ((window as any).opened = [method, id]);
      }, method);
      expect(await emit('#runs-mount', type, detail)).toBe(true);
      await page.waitForFunction((m) => (window as any).opened?.[0] === m, method);
      expect(await page.evaluate(() => (window as any).opened[1])).toBe(Object.values(detail)[0]);
      await nav('explore');
    }
  });

  it('keeps file names readable and follows the log until the reader scrolls (UI-27, UI-33)', async () => {
    await open();
    expect(await page.locator('#sidebar-status-strip').count()).toBe(0);
    expect(await page.locator('#sidebar-workbench-section #nav-explore').count()).toBe(1);
    expect(await page.locator('.sidebar-section-label', { hasText: 'Knowledge Bases' }).count()).toBe(1);
    await page.locator('#status-badge').click();
    const bases = page.locator('#view-body .path-base');
    await bases.first().waitFor();
    const names = await bases.allTextContents();
    expect(names).toContain('escurel-server');
    expect(names).toContain('index.duckdb');
    for (const width of [900, 1220]) {
      await page.setViewportSize({ width, height: 700 });
      const clipped = await page.locator('.path-value').evaluateAll((all) =>
        all.filter((v) => (v as HTMLElement).offsetParent).filter((v) => {
          const base = v.querySelector('.path-base')!.getBoundingClientRect();
          return base.right > v.getBoundingClientRect().right + 1;
        }).length,
      );
      expect(clipped, `clipped names at ${width}px`).toBe(0);
    }
    await page.locator('[data-rt-tab="server-log"]').first().click();
    const pre = page.locator('#rt-server-log-pre');
    const distance = () => pre.evaluate((n) => n.scrollHeight - n.scrollTop - n.clientHeight);
    await expect.poll(distance).toBeLessThan(4);
    await pre.evaluate((n) => (n.scrollTop = 50));
    await page.waitForTimeout(50);
    await page.locator('#rt-server-log-refresh').click();
    await page.waitForTimeout(200);
    expect(await pre.evaluate((n) => n.scrollTop)).toBe(50);
  });

  it('shows Back to Inbox when previewing a record from Inbox and returns on click', async () => {
    await open({ runner: true });
    await nav('inbox');
    await page.waitForSelector('#inbox-mount > *');
    expect(await page.locator('#runtime-back-btn').isVisible()).toBe(false);

    expect(await emit('#inbox-mount', 'escurel-open-page', { pageId: 'markdown/instances/note/x.md' })).toBe(true);
    await page.waitForSelector('#explore-mount > *');
    const backBtn = page.locator('#runtime-back-btn');
    expect(await backBtn.isVisible()).toBe(true);
    expect((await backBtn.textContent())?.trim()).toBe('Back to Inbox');

    await backBtn.click();
    await page.waitForSelector('#inbox-mount > *');
    expect(await page.locator('#view-inbox').isVisible()).toBe(true);
    expect(await backBtn.isVisible()).toBe(false);
  });
});
