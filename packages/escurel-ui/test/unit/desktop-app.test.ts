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
      w.__tauriListeners = new Map<string, Array<(ev: { event: string; payload: unknown }) => void>>();
      w.__emitTauriEvent = (event: string, payload: unknown) => {
        const list = w.__tauriListeners.get(event) ?? [];
        for (const cb of list) cb({ event, payload });
      };
      w.__activeIntervals = new Map<number, number>();
      const origSetInterval = window.setInterval.bind(window);
      const origClearInterval = window.clearInterval.bind(window);
      window.setInterval = ((fn: TimerHandler, ms?: number, ...rest: unknown[]) => {
        const id = origSetInterval(fn, ms, ...rest);
        w.__activeIntervals.set(id, Number(ms ?? 0));
        return id;
      }) as typeof window.setInterval;
      window.clearInterval = ((id?: number) => {
        if (typeof id === 'number') w.__activeIntervals.delete(id);
        return origClearInterval(id);
      }) as typeof window.clearInterval;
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
      w.__ESCUREL_MOCK_TAURI__ = {
        invoke,
        listen: async (event: string, cb: (ev: { event: string; payload: unknown }) => void) => {
          const list = w.__tauriListeners.get(event) ?? [];
          list.push(cb);
          w.__tauriListeners.set(event, list);
          return () => {
            const cur = w.__tauriListeners.get(event) ?? [];
            w.__tauriListeners.set(
              event,
              cur.filter((fn: unknown) => fn !== cb),
            );
          };
        },
      };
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
    expect(await page.locator('#rt-server-log-viewport').isVisible()).toBe(true);
    expect(await page.locator('#rt-server-log-pre').isVisible()).toBe(false);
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

  it('lists pi in consolidated Harnesses table, disables pi as default, and keeps controls live-editable when running (UI-19, UI-28)', async () => {
    await open();
    await nav('settings');
    expect(await page.locator('#runner-harnesses-list').count()).toBe(0);
    expect(await page.locator('#runner-allowed-list').count()).toBe(0);
    expect(await page.locator('#runner-default-harness').count()).toBe(0);
    expect(await page.locator('#runner-config-locked-hint').count()).toBe(0);

    const table = page.locator('#runner-harnesses-table');
    expect(await table.isVisible()).toBe(true);
    expect(await table.innerText()).toContain('pi');
    const piAllow = page.getByLabel('Allow pi harness');
    expect(await piAllow.isChecked()).toBe(true);
    expect(await piAllow.isEnabled()).toBe(true);
    const piDefault = page.getByLabel('Set pi as default harness');
    expect(await piDefault.isDisabled()).toBe(true);
    expect(await page.getByLabel('Set claude as default harness').isChecked()).toBe(true);
    expect(await page.getByLabel('Allow claude harness').isChecked()).toBe(true);
    expect(await page.getByLabel('Allow claude harness').isDisabled()).toBe(true);

    await page.close();
    await open({ runner: true });
    await nav('settings');
    expect(await page.getByLabel('Allow pi harness').isEnabled()).toBe(true);
    expect(await page.getByLabel('Set claude as default harness').isEnabled()).toBe(true);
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
    expect(
      await page.locator('.sidebar-scroll > .sidebar-section').first().getAttribute('id'),
    ).toBe('sidebar-knowledge-bases-section');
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
    const viewport = page.locator('#rt-server-log-viewport');
    const distance = () => viewport.evaluate((n) => n.scrollHeight - n.scrollTop - n.clientHeight);
    await expect.poll(distance).toBeLessThan(4);
    await viewport.evaluate((n) => (n.scrollTop = 50));
    await page.waitForTimeout(50);
    await page.locator('#rt-server-log-refresh').click();
    await page.waitForTimeout(200);
    expect(await viewport.evaluate((n) => n.scrollTop)).toBe(50);
    await page.locator('#rt-server-log-bottom').click();
    await expect.poll(distance).toBeLessThan(4);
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

  it('keeps Settings interactive after clicking Start Local Runner inside a modal trigger dialog', async () => {
    await open();
    await nav('inbox');
    await page.waitForSelector('#inbox-mount escurel-inbox-panel');

    // Open the real <escurel-trigger-dialog> inside Inbox (+ Run Skill) with no online runner.
    const opened = await page.evaluate(async () => {
      const inbox = document.querySelector('#inbox-mount escurel-inbox-panel') as any;
      inbox.runtimes = [];
      inbox.triggerOpen = true;
      await inbox.updateComplete;
      const trig = inbox.shadowRoot?.querySelector('escurel-trigger-dialog');
      if (trig?.updateComplete) await trig.updateComplete;
      const dlg = trig?.shadowRoot?.querySelector('dialog');
      return Boolean(dlg && dlg.open && dlg.matches(':modal'));
    });
    expect(opened).toBe(true);

    // Click the modal dialog's embedded <escurel-run-target> "Start Runner" button using a real pointer click.
    await page
      .locator(
        '#inbox-mount escurel-inbox-panel escurel-trigger-dialog escurel-run-target button[data-action="start-runner"]',
      )
      .click();
    await page.locator('#view-settings').waitFor({ state: 'visible' });

    // Confirm the modal dialog is no longer open and the document is NOT inert/frozen:
    // clicking a real button in Settings and in the sidebar must succeed.
    const anyModalOpen = await page.evaluate(() => {
      const dialogs: HTMLDialogElement[] = [];
      const walk = (root: ParentNode) => {
        for (const d of Array.from(root.querySelectorAll('dialog'))) dialogs.push(d as HTMLDialogElement);
        for (const el of Array.from(root.querySelectorAll('*'))) {
          if (el.shadowRoot) walk(el.shadowRoot);
        }
      };
      walk(document);
      return dialogs.some((d) => d.open);
    });
    expect(anyModalOpen).toBe(false);

    await page.locator('#runner-toggle-btn').click({ timeout: 3_000 });
    const started = await page.evaluate(() =>
      (window as any).calls.some((c: any) => c.cmd === 'start_runner_cmd'),
    );
    expect(started).toBe(true);

    await nav('overview');
    expect(await page.locator('#view-overview').isVisible()).toBe(true);
  });

  it('shows attached KB and lets user switch runner workspace when active KB differs', async () => {
    await open({
      on: `(cmd) => cmd === 'get_snapshot' ? {
        platform_os: 'linux',
        binary_path: '/usr/bin/escurel',
        clients: [],
        detected_env_keys: [],
        status: {
          state: 'running',
          running: true,
          initialized: true,
          active_workspace: 'supplier-lead-times',
          embedding_provider: 'zero',
          data_dir: '${DATA}',
          sync_conflict_paths: [],
          workspaces: [
            { name: 'personal', is_default: false, sync_path: '/home/someone/Escurel/personal' },
            { name: 'supplier-lead-times', is_default: true, sync_path: '/home/someone/Escurel/supplier-lead-times' },
          ],
          runner: {
            running: true,
            workspace: 'personal',
            default_harness: 'claude',
            allowed_harnesses: ['claude'],
            detected_harnesses: [{ name: 'claude', path: '/usr/bin/claude' }],
          },
        },
      } : undefined`,
    });
    await nav('settings');
    expect(await page.locator('#runner-status-desc').innerText()).toContain('personal');
    const switchBtn = page.locator('#runner-switch-ws-btn');
    expect(await switchBtn.isVisible()).toBe(true);
    expect((await switchBtn.innerText()).trim()).toBe('Switch to supplier-lead-times');
    await switchBtn.click();
    await expect
      .poll(() =>
        page.evaluate(() => {
          const cmds = (window as any).calls
            .filter((c: any) => c.cmd === 'stop_runner_cmd' || c.cmd === 'start_runner_cmd')
            .map((c: any) => ({ cmd: c.cmd, ws: c.args?.workspace }));
          return cmds;
        }),
      )
      .toEqual([
        { cmd: 'stop_runner_cmd', ws: undefined },
        { cmd: 'start_runner_cmd', ws: 'supplier-lead-times' },
      ]);
  });

  it('shows topbar progress bar, activity pill, and button spinner while saving settings', async () => {
    await open({
      on: `(cmd) => cmd === 'save_api_key_and_set_embedding_cmd'
        ? new Promise((resolve) => { window.__resolveSave = () => resolve({ ok: true }); })
        : undefined`,
    });
    await nav('search');
    await page.locator('#mode-card-hybrid').click();
    await page.locator('#embedding-api-key-input').fill('sk-test-progress');

    const applyBtn = page.locator('#embedding-apply-btn');
    await applyBtn.click();

    await page.waitForFunction(() => typeof (window as any).__resolveSave === 'function');
    const bar = page.locator('#topbar-progress-bar');
    const activity = page.locator('#topbar-activity');
    expect(await bar.isVisible()).toBe(true);
    expect(await bar.getAttribute('aria-hidden')).toBe('false');
    expect(await activity.isVisible()).toBe(true);
    expect((await activity.innerText()).toLowerCase()).toContain('saving');
    expect(await applyBtn.evaluate((b) => b.classList.contains('is-loading'))).toBe(true);
    expect(await applyBtn.isDisabled()).toBe(true);
    expect((await applyBtn.innerText()).toLowerCase()).toContain('saving');

    await page.evaluate(() => (window as any).__resolveSave());
    await page.locator('#topbar-progress-bar.hidden').waitFor({ state: 'attached' });
    expect(await activity.isVisible()).toBe(false);
    expect(await applyBtn.evaluate((b) => b.classList.contains('is-loading'))).toBe(false);
  });

  it('refreshes Inbox runner status after starting the runner and on topbar refresh', async () => {
    await open({
      on: `(cmd, args) => {
        const w = window;
        if (w.__runnerOn === undefined) w.__runnerOn = false;
        if (w.__rtCount === undefined) w.__rtCount = 0;
        if (cmd === 'start_runner_cmd') {
          w.__runnerOn = true;
          return { status: 'running', pid: 42 };
        }
        if (cmd === 'get_snapshot') {
          return {
            platform_os: 'linux',
            binary_path: '/usr/bin/escurel',
            clients: [],
            detected_env_keys: [],
            status: {
              state: 'running',
              running: true,
              initialized: true,
              active_workspace: 'personal',
              embedding_provider: 'zero',
              data_dir: '${DATA}',
              sync_conflict_paths: [],
              workspaces: [{ name: 'personal', is_default: true, sync_path: '/home/someone/Escurel' }],
              runner: {
                running: w.__runnerOn,
                workspace: w.__runnerOn ? 'personal' : undefined,
                pid: w.__runnerOn ? 42 : undefined,
                default_harness: 'claude',
                allowed_harnesses: ['claude'],
                detected_harnesses: [{ name: 'claude', path: '/usr/bin/claude' }],
              },
            },
          };
        }
        if (cmd === 'mcp_call_cmd' && args?.params?.name === 'list_runtimes') {
          w.__rtCount += 1;
          const value = {
            runtimes: w.__runnerOn
              ? [{
                  runner_id: 'solo:mac',
                  status: 'online',
                  max_concurrent: 4,
                  live_runs: 0,
                  harnesses: [{ name: 'claude', available: true }],
                }]
              : [],
          };
          return { content: [{ type: 'text', text: JSON.stringify(value) }], structuredContent: value };
        }
        return undefined;
      }`,
    });

    await nav('inbox');
    await page.waitForSelector('#inbox-mount escurel-inbox-panel');
    await page.waitForFunction(() =>
      document.querySelector('#inbox-mount escurel-inbox-panel')?.shadowRoot?.textContent?.includes('Runner offline · Start'),
    );

    await nav('settings');
    await page.locator('#runner-toggle-btn').click();
    await page.waitForFunction(() => (window as any).__runnerOn === true);

    await nav('inbox');
    await expect
      .poll(
        () =>
          page.evaluate(
            () => document.querySelector('#inbox-mount escurel-inbox-panel')?.shadowRoot?.textContent ?? '',
          ),
        { timeout: 5_000 },
      )
      .not.toContain('Runner offline');

    const beforeRefresh = await page.evaluate(() => (window as any).__rtCount as number);
    await page.locator('#refresh-btn').click();
    await expect
      .poll(() => page.evaluate(() => (window as any).__rtCount as number))
      .toBeGreaterThan(beforeRefresh);
  });

  it('updates Explore and Inbox todo badges on escurel-counts-changed and on refresh', async () => {
    await open({
      on: `(cmd, args) => {
        const w = window;
        if (w.__drafts === undefined) {
          w.__drafts = [{ draft_id: 'd1' }, { draft_id: 'd2' }];
          w.__inbox = [{ event_id: 'e1', label_skill: 'document' }, { event_id: 'e2', label_skill: 'document' }, { event_id: 'e3', label_skill: 'document' }];
        }
        if (cmd === 'mcp_call_cmd') {
          const name = args?.params?.name;
          if (name === 'list_drafts') return { structuredContent: { drafts: w.__drafts } };
          if (name === 'list_inbox') return { structuredContent: { events: w.__inbox, has_more: false } };
          if (name === 'list_skills') return { structuredContent: { skills: [{ id: 'note', title: 'Note' }] } };
          if (name === 'list_instances') return { structuredContent: { instances: [] } };
        }
        return undefined;
      }`,
    });

    await expect.poll(() => page.locator('#nav-explore-badge').textContent()).toBe('0');
    expect(await page.locator('#nav-explore-badge').evaluate((el) => el.classList.contains('hidden'))).toBe(true);
    await expect.poll(() => page.locator('#nav-inbox-badge').textContent()).toBe('5');

    await nav('explore');
    await page.waitForSelector('#explore-mount > *');
    await emit('#explore-mount', 'escurel-counts-changed', { drafts: 1 });
    expect(await page.locator('#nav-explore-badge').textContent()).toBe('0');
    expect(await page.locator('#nav-inbox-badge').textContent()).toBe('4');

    await nav('inbox');
    await page.waitForSelector('#inbox-mount > *');
    await emit('#inbox-mount', 'escurel-counts-changed', { inbox: 2 });
    expect(await page.locator('#nav-inbox-badge').textContent()).toBe('2');

    await page.evaluate(() => {
      (window as any).__drafts = [];
      (window as any).__inbox = [];
    });
    await page.locator('#refresh-btn').click();
    await expect.poll(() => page.locator('#nav-explore-badge').evaluate((el) => el.classList.contains('hidden'))).toBe(true);
    await expect.poll(() => page.locator('#nav-inbox-badge').evaluate((el) => el.classList.contains('hidden'))).toBe(true);
  });

  it('tracks background runs, notifies on failure/plan-ready without stale alerts, and clears on View run', async () => {
    await open({
      on: `(cmd, args) => {
        const w = window;
        if (!w.__notifs) w.__notifs = [];
        if (!w.__runEvents) {
          w.__runEvents = [
            {
              event_id: 'old-start',
              run_id: 'run-old',
              label_skill: 'escurel:run',
              title: 'run-started',
              at: '2026-12-24T09:00:00Z',
              provenance: { runner: { harness: 'claude', skill: 'old_task' } },
              body: '{}',
            },
            {
              event_id: 'old-end',
              run_id: 'run-old',
              label_skill: 'escurel:run',
              title: 'run-finished',
              at: '2026-12-24T09:01:00Z',
              body: JSON.stringify({ status: 'dead_letter', error: 'harness "claude" exited with status Some(1): old failure' }),
            },
          ];
        }
        if (cmd === 'notify_desktop_cmd') {
          w.__notifs.push(args);
          return null;
        }
        if (cmd === 'mcp_call_cmd' && args?.params?.name === 'list_events' && args?.params?.arguments?.label_skill === 'escurel:run') {
          return { structuredContent: { events: w.__runEvents, has_more: false } };
        }
        return undefined;
      }`,
    });

    // Wait for initial seed poll to complete — zero stale alerts for run-old, no inline #run-toast-slot!
    await page.waitForTimeout(250);
    expect(await page.locator('#run-toast-slot').count()).toBe(0);
    expect(await page.locator('#toast-slot .toast').count()).toBe(0);
    expect(await page.locator('#nav-runs-badge').evaluate((el) => el.classList.contains('hidden'))).toBe(true);
    expect(await page.locator('#topbar-run-pill').evaluate((el) => el.classList.contains('hidden'))).toBe(true);

    // 1. A new background run starts -> compact running pill + badge appear (full detail in title tooltip).
    await page.evaluate(() => {
      (window as any).__runEvents = [
        ...(window as any).__runEvents,
        {
          event_id: 's1',
          run_id: 'run-fail-1',
          label_skill: 'escurel:run',
          title: 'run-started',
          at: '2026-12-24T12:00:00Z',
          provenance: { runner: { harness: 'claude', skill: 'triage_drift_alarm' } },
          body: '{}',
        },
        {
          event_id: 'p1',
          run_id: 'run-fail-1',
          label_skill: 'escurel:run',
          title: 'run-progress',
          at: '2026-12-24T12:00:05Z',
          body: JSON.stringify({ note: 'Checking Castings drift across all regional supplier schedules' }),
        },
      ];
    });
    await page.locator('#refresh-btn').click();
    await expect.poll(() => page.locator('#topbar-run-pill-text').textContent()).toBe('1 run active');
    expect(await page.locator('#topbar-run-pill').getAttribute('title')).toContain('Checking Castings drift');
    await expect.poll(() => page.locator('#nav-runs-badge').textContent()).toBe('1');
    expect(await page.locator('#nav-runs-badge').evaluate((el) => el.classList.contains('is-running'))).toBe(true);

    // 2. Run fails with Claude login error -> sticky danger toast in unified #toast-slot + danger badge.
    // While window is visible (document.hidden === false), native OS notification is NOT double-fired!
    await page.evaluate(() => {
      (window as any).__runEvents = [
        ...(window as any).__runEvents,
        {
          event_id: 'f1',
          run_id: 'run-fail-1',
          label_skill: 'escurel:run',
          title: 'run-finished',
          at: '2026-12-24T12:00:09Z',
          body: JSON.stringify({
            status: 'dead_letter',
            error: 'harness "claude" exited with status Some(1): Not logged in · Please run /login',
          }),
        },
      ];
    });
    await page.locator('#refresh-btn').click();
    const failToast = page.locator('#toast-slot .toast[data-run-id="run-fail-1"]');
    await failToast.waitFor();
    const failText = await failToast.textContent();
    expect(failText).toContain('claude: Not logged in · Please run /login');
    expect(failText).toContain('claude /login');
    expect(await failToast.getByRole('button', { name: 'View run' }).isVisible()).toBe(true);
    expect(await failToast.getByRole('button', { name: 'Log' }).isVisible()).toBe(true);
    expect(await page.locator('#nav-runs-badge').evaluate((el) => el.classList.contains('is-danger'))).toBe(true);
    expect(await page.evaluate(() => ((window as any).__notifs as unknown[]).length)).toBe(0);

    // Clicking "View run" opens Runs view and clears the failure badge.
    await failToast.getByRole('button', { name: 'View run' }).click();
    await expect.poll(() => page.locator('#topbar-title').textContent()).toBe('Runs & Harnesses');
    expect(await page.locator('#nav-runs-badge').evaluate((el) => el.classList.contains('hidden'))).toBe(true);
    expect(await page.locator('#toast-slot .toast[data-run-id="run-fail-1"]').count()).toBe(0);

    // 3. A second run transitions running -> planned -> success "Plan ready" toast with BOTH View run AND Log!
    await page.evaluate(() => {
      (window as any).__runEvents = [
        ...(window as any).__runEvents,
        {
          event_id: 's2',
          run_id: 'run-plan-2',
          label_skill: 'escurel:run',
          title: 'run-started',
          at: '2026-12-24T12:05:00Z',
          provenance: { runner: { harness: 'codex', skill: 'recalibrate_lead_time' } },
          body: '{}',
        },
      ];
    });
    await page.locator('#refresh-btn').click();
    await expect.poll(() => page.locator('#topbar-run-pill').evaluate((el) => el.classList.contains('hidden'))).toBe(false);

    await page.evaluate(() => {
      (window as any).__runEvents = [
        ...(window as any).__runEvents,
        {
          event_id: 'f2',
          run_id: 'run-plan-2',
          label_skill: 'escurel:run',
          title: 'run-finished',
          at: '2026-12-24T12:05:10Z',
          body: JSON.stringify({ status: 'planned', summary: 'Proposed +2.1 days buffer.' }),
        },
      ];
    });
    await page.locator('#refresh-btn').click();
    const okToast = page.locator('#toast-slot .toast[data-run-id="run-plan-2"]');
    await okToast.waitFor();
    expect(await okToast.textContent()).toContain('Plan ready');
    expect(await okToast.textContent()).toContain('Proposed +2.1 days buffer.');
    expect(await okToast.getByRole('button', { name: 'View run' }).isVisible()).toBe(true);
    expect(await okToast.getByRole('button', { name: 'Log' }).isVisible()).toBe(true);
  });

  it('renders runner session warning and harness login-required probe errors in Settings', async () => {
    await open({
      runner: true,
      on: `(cmd, args) => {
        if (cmd === 'get_snapshot') {
          return {
            platform_os: 'macos',
            binary_path: '/Applications/Escurel.app/Contents/Helpers/escurel',
            clients: [],
            detected_env_keys: [],
            status: {
              state: 'running',
              running: true,
              initialized: true,
              active_workspace: 'supplier-lead-times',
              embedding_provider: 'zero',
              data_dir: '/tmp/escurel-data',
              sync_conflict_paths: [],
              workspaces: [{ name: 'supplier-lead-times', is_default: true, sync_path: '/Users/jr/Escurel/supplier-lead-times' }],
              runner: {
                running: true,
                pid: 4242,
                workspace: 'supplier-lead-times',
                default_harness: 'claude',
                allowed_harnesses: ['claude', 'codex'],
                detected_harnesses: [
                  { name: 'claude', path: '/opt/homebrew/bin/claude' },
                  { name: 'codex', path: '/opt/homebrew/bin/codex' },
                ],
                session_warning:
                  'Runner was started in a background/SSH session; macOS Keychain credentials may be unavailable.',
              },
            },
          };
        }
        if (cmd === 'mcp_call_cmd' && args?.params?.name === 'list_runtimes') {
          return {
            structuredContent: {
              runtimes: [
                {
                  runner_id: 'solo:mac',
                  status: 'online',
                  harnesses: [
                    {
                      name: 'claude',
                      available: false,
                      probe_error: 'Not logged in — run \`claude /login\` in your terminal',
                    },
                    { name: 'codex', available: true },
                  ],
                },
              ],
            },
          };
        }
        return undefined;
      }`,
    });

    await nav('settings');
    const banner = page.locator('#runner-health-warning');
    await expect.poll(() => banner.evaluate((el) => el.classList.contains('hidden'))).toBe(false);
    const text = await banner.textContent();
    expect(text).toContain('background/SSH session');
    expect(text).toContain('Not logged in');
    expect(await banner.getByRole('button', { name: 'Restart Runner' }).isVisible()).toBe(true);
    expect(await page.locator('.runner-harness-row.is-warn').textContent()).toContain('Login required');
  });

  it('edits Solo runner profile live in Settings with validation, Save Profile, and Apply & Restart Runner', async () => {
    await open({
      runner: false,
      on: `(cmd, args) => {
        const w = window;
        if (cmd === 'save_runner_config_cmd') {
          w.__savedProfile = args;
          return { status: 'updated', ...args };
        }
        return undefined;
      }`,
    });
    await nav('settings');

    // Defaults row: model input with harness-aware datalist + 5-segment thinking control.
    const modelInput = page.locator('#runner-default-model');
    expect(await modelInput.getAttribute('placeholder')).toBe('Harness default');
    expect(await modelInput.getAttribute('list')).toBe('runner-model-presets');
    const claudePresets = await page.locator('#runner-model-presets option').evaluateAll((opts) =>
      opts.map((o) => o.getAttribute('value')),
    );
    expect(claudePresets).toContain('opus');
    expect(claudePresets).toContain('sonnet');

    // Thinking toggle has 5 segments and disables when selecting echo (non-thinking harness).
    const thinkingBtns = page.locator('#runner-default-thinking .seg-btn');
    expect(await thinkingBtns.count()).toBe(5);
    expect(await thinkingBtns.nth(3).isEnabled()).toBe(true);
    await page.getByLabel('Set echo as default harness').click();
    expect(await thinkingBtns.nth(3).isDisabled()).toBe(true);
    expect(await page.getByLabel('Allow echo harness').isChecked()).toBe(true);
    await page.getByLabel('Set claude as default harness').click();
    expect(await thinkingBtns.nth(3).isEnabled()).toBe(true);
    await page.getByLabel('Allow echo harness').uncheck();

    // Dirty save bar appears when editing while stopped ("Save Profile").
    await modelInput.fill('opus');
    await page.locator('#runner-default-thinking .seg-btn[data-thinking="high"]').click();
    const disclosure = page.locator('#runner-routing-disclosure');
    expect(await disclosure.evaluate((d: HTMLDetailsElement) => d.open)).toBe(false);
    expect((await page.locator('#runner-routing-summary').textContent())?.trim()).toBe(
      'Multi-runner routing · Auto-claim',
    );

    await page.locator('#runner-routing-summary').click();
    expect(await disclosure.evaluate((d: HTMLDetailsElement) => d.open)).toBe(true);
    await page.locator('#runner-name-input').fill('MacBook Air');

    // Inline validation rejects spaces and reserved prefixes (runner:, ledger:).
    const labelsInput = page.locator('#runner-labels-input');
    const labelsErr = page.locator('#runner-labels-error');
    const applyBtn = page.locator('#runner-profile-apply-btn');

    await labelsInput.fill('runner:spoof');
    expect(await labelsErr.isVisible()).toBe(true);
    expect(await labelsErr.textContent()).toContain('runner:');
    expect(await applyBtn.isDisabled()).toBe(true);

    await labelsInput.fill('bad label');
    expect(await labelsErr.isVisible()).toBe(true);
    expect(await applyBtn.isDisabled()).toBe(true);

    await labelsInput.fill('ledger:xyz');
    expect(await labelsErr.isVisible()).toBe(true);
    expect(await applyBtn.isDisabled()).toBe(true);

    await labelsInput.fill('host:mac, tier:deep');
    expect(await labelsErr.isVisible()).toBe(false);
    await page.locator('#runner-exclusive-switch').click();
    expect((await page.locator('#runner-routing-summary').textContent())?.trim()).toBe(
      'Multi-runner routing · Exclusive · host:mac, tier:deep',
    );
    expect((await applyBtn.textContent())?.trim()).toBe('Save Profile');
    expect(await applyBtn.isEnabled()).toBe(true);

    await applyBtn.click();
    await expect
      .poll(() => page.evaluate(() => (window as any).__savedProfile))
      .toEqual({
        name: 'MacBook Air',
        harness: 'claude',
        allowed: ['claude', 'pi'],
        model: 'opus',
        thinking: 'high',
        labels: ['host:mac', 'tier:deep'],
        exclusive: true,
      });

    // When running, controls remain editable and dirty bar shows "Apply & Restart Runner".
    await page.close();
    await open({
      runner: true,
      on: `(cmd, args) => {
        if (cmd === 'save_runner_config_cmd') return { status: 'updated', restart_required: true };
        if (cmd === 'stop_runner_cmd') return { status: 'stopped', was_running: true };
        if (cmd === 'start_runner_cmd') return { status: 'running', pid: 99 };
        return undefined;
      }`,
    });
    await nav('settings');
    await page.locator('#runner-default-model').fill('sonnet');
    const liveApply = page.locator('#runner-profile-apply-btn');
    expect(await liveApply.isVisible()).toBe(true);
    expect((await liveApply.textContent())?.trim()).toBe('Apply & Restart Runner');
    await liveApply.click();
    await expect
      .poll(() =>
        page.evaluate(() =>
          (window as any).calls
            .filter((c: any) =>
              ['save_runner_config_cmd', 'stop_runner_cmd', 'start_runner_cmd'].includes(c.cmd),
            )
            .map((c: any) => c.cmd),
        ),
      )
      .toEqual(['save_runner_config_cmd', 'stop_runner_cmd', 'start_runner_cmd']);
  });

  it('summarizes multiple online runners calmly in Overview runner strip', async () => {
    await open({
      runner: true,
      on: `(cmd, args) => {
        if (cmd === 'mcp_call_cmd' && args?.params?.name === 'list_runtimes') {
          const value = {
            runtimes: [
              {
                runner_id: 'solo:air',
                display_name: 'MacBook Air',
                status: 'online',
                harnesses: [{ name: 'claude', available: true }],
              },
              {
                runner_id: 'solo:bigfox',
                display_name: 'Linux BigFox',
                status: 'online',
                harnesses: [{ name: 'codex', available: true }],
              },
            ],
          };
          return { content: [{ type: 'text', text: JSON.stringify(value) }], structuredContent: value };
        }
        return undefined;
      }`,
    });

    await expect
      .poll(() => page.locator('#overview-runner-detail').textContent())
      .toBe('2 runners online · MacBook Air, Linux BigFox');
  });

  it('updates badges, run monitor, and mounted panels via debounced push events with 60s fallback and no 2.5s fastPollTimer', async () => {
    await open({
      runner: true,
      on: `(cmd, args) => {
        const w = window;
        if (!w.__drafts) w.__drafts = [];
        if (!w.__inbox) w.__inbox = [];
        if (!w.__runEvents) w.__runEvents = [];
        if (cmd === 'mcp_call_cmd') {
          const name = args?.params?.name;
          if (name === 'list_drafts') return { structuredContent: { drafts: w.__drafts } };
          if (name === 'list_inbox') return { structuredContent: { events: w.__inbox, has_more: false } };
          if (name === 'list_skills') return { structuredContent: { skills: [{ id: 'note', title: 'Note' }] } };
          if (name === 'list_instances') return { structuredContent: { instances: [] } };
          if (name === 'list_runtimes') return { structuredContent: { runtimes: [{ runner_id: 'solo:1', status: 'online', harnesses: [{ name: 'claude', available: true }] }] } };
          if (name === 'list_events') {
            return { structuredContent: { events: w.__runEvents, has_more: false } };
          }
          if (name === 'get_run_tool_calls') return { structuredContent: { run_id: args?.params?.arguments?.run_id ?? '', calls: [], next_after: null } };
        }
        return undefined;
      }`,
    });

    await page.waitForTimeout(150);

    // Connect push stream -> background poll slows to 60s, no 2.5s fast poll timer.
    await page.evaluate(() => {
      (window as any).__emitTauriEvent('escurel://push-state', { connected: true, workspace: 'personal' });
    });
    await expect
      .poll(() => page.evaluate(() => Array.from((window as any).__activeIntervals.values())))
      .toContain(60_000);
    expect(await page.evaluate(() => Array.from((window as any).__activeIntervals.values()))).not.toContain(10_000);
    expect(await page.evaluate(() => Array.from((window as any).__activeIntervals.values()))).not.toContain(2500);

    // Push a burst of escurel:run events -> debounced into a single run-monitor refresh, pill updates immediately, STILL no 2.5s fastPollTimer!
    const runCallsBefore = await page.evaluate(
      () =>
        (window as any).calls.filter(
          (c: any) => c.cmd === 'mcp_call_cmd' && c.args?.params?.name === 'list_events',
        ).length,
    );
    await page.evaluate(() => {
      (window as any).__runEvents = [
        {
          event_id: 'rs-1',
          run_id: 'run-push-1',
          label_skill: 'escurel:run',
          title: 'run-started',
          at: '2026-12-24T12:00:00Z',
          provenance: { runner: { harness: 'claude', skill: 'triage_alert' } },
          body: '{}',
        },
        {
          event_id: 'rp-1',
          run_id: 'run-push-1',
          label_skill: 'escurel:run',
          title: 'run-progress',
          at: '2026-12-24T12:00:02Z',
          body: JSON.stringify({ note: 'Scanning via push' }),
        },
      ];
      (window as any).__emitTauriEvent('escurel://push-event', {
        kind: 'event',
        event_kind: 'system',
        event_id: 'rs-1',
        label_skill: 'escurel:run',
        title: 'run-started',
        run_id: 'run-push-1',
        workspace: 'personal',
      });
      (window as any).__emitTauriEvent('escurel://push-event', {
        kind: 'event',
        event_kind: 'system',
        event_id: 'rp-1',
        label_skill: 'escurel:run',
        title: 'run-progress',
        run_id: 'run-push-1',
        workspace: 'personal',
      });
    });

    await expect.poll(() => page.locator('#topbar-run-pill-text').textContent()).toBe('1 run active');
    expect(await page.locator('#topbar-run-pill').getAttribute('title')).toContain('Scanning via push');
    await expect.poll(() => page.locator('#nav-runs-badge').textContent()).toBe('1');
    const runCallsAfter = await page.evaluate(
      () =>
        (window as any).calls.filter(
          (c: any) => c.cmd === 'mcp_call_cmd' && c.args?.params?.name === 'list_events',
        ).length,
    );
    expect(runCallsAfter - runCallsBefore).toBe(1);
    expect(await page.evaluate(() => Array.from((window as any).__activeIntervals.values()))).not.toContain(2500);

    // Push a review (draft-created) + inbox event -> sidebar badges update immediately without polling.
    await page.evaluate(() => {
      (window as any).__drafts = [{ draft_id: 'd-push-1' }];
      (window as any).__inbox = [{ event_id: 'in-1', label_skill: 'document' }, { event_id: 'in-2', label_skill: 'document' }];
      (window as any).__emitTauriEvent('escurel://push-event', {
        kind: 'event',
        event_kind: 'system',
        event_id: 'rev-1',
        label_skill: 'escurel:review',
        title: 'draft-created',
        workspace: 'personal',
      });
    });
    await expect.poll(() => page.locator('#nav-explore-badge').textContent()).toBe('0');
    expect(await page.locator('#nav-explore-badge').evaluate((el) => el.classList.contains('hidden'))).toBe(true);
    await expect.poll(() => page.locator('#nav-inbox-badge').textContent()).toBe('3');

    // Mount Runs panel while push is connected -> pushActive=true and zero 2.5s timers.
    await nav('runs');
    await page.waitForSelector('#runs-mount escurel-runs-panel');
    await page.waitForTimeout(150);
    expect(await page.evaluate(() => (document.querySelector('#runs-mount escurel-runs-panel') as any)?.pushActive)).toBe(true);
    expect(await page.evaluate(() => Array.from((window as any).__activeIntervals.values()))).not.toContain(2500);
  });

  it('resumes 2.5s fastPollTimer and 10s fallback polling when push disconnects during an active run and catches up on reconnect', async () => {
    await open({
      runner: true,
      on: `(cmd, args) => {
        const w = window;
        if (!w.__drafts) w.__drafts = [];
        if (!w.__inbox) w.__inbox = [];
        if (!w.__runEvents) {
          w.__runEvents = [
            {
              event_id: 'live-s1',
              run_id: 'run-live-9',
              label_skill: 'escurel:run',
              title: 'run-started',
              at: '2026-12-24T12:10:00Z',
              provenance: { runner: { harness: 'claude', skill: 'triage' } },
              body: '{}',
            },
          ];
        }
        if (cmd === 'mcp_call_cmd') {
          const name = args?.params?.name;
          if (name === 'list_drafts') return { structuredContent: { drafts: w.__drafts } };
          if (name === 'list_inbox') return { structuredContent: { events: w.__inbox, has_more: false } };
          if (name === 'list_events') return { structuredContent: { events: w.__runEvents, has_more: false } };
          if (name === 'list_runtimes') return { structuredContent: { runtimes: [{ runner_id: 'solo:1', status: 'online', harnesses: [{ name: 'claude', available: true }] }] } };
          if (name === 'list_skills') return { structuredContent: { skills: [] } };
          if (name === 'get_run_tool_calls') return { structuredContent: { run_id: 'run-live-9', calls: [], next_after: null } };
        }
        return undefined;
      }`,
    });

    await expect.poll(() => page.locator('#nav-runs-badge').textContent()).toBe('1');
    // Connect push -> fastPollTimer stops and poll slows to 60s.
    await page.evaluate(() => {
      (window as any).__emitTauriEvent('escurel://push-state', { connected: true, workspace: 'personal' });
    });
    await expect
      .poll(() => page.evaluate(() => Array.from((window as any).__activeIntervals.values())))
      .toContain(60_000);
    expect(await page.evaluate(() => Array.from((window as any).__activeIntervals.values()))).not.toContain(2500);

    // Drop push while run-live-9 is active -> 2.5s fastPollTimer + 10s poll resume seamlessly!
    await page.evaluate(() => {
      (window as any).__emitTauriEvent('escurel://push-state', { connected: false, workspace: 'personal' });
    });
    await expect
      .poll(() => page.evaluate(() => Array.from((window as any).__activeIntervals.values())))
      .toContain(2500);
    expect(await page.evaluate(() => Array.from((window as any).__activeIntervals.values()))).toContain(10_000);

    // While disconnected, a draft arrives on the server; reconnecting push triggers catch-up refresh & clears 2.5s timer.
    await page.evaluate(() => {
      (window as any).__drafts = [{ draft_id: 'd-missed-1' }, { draft_id: 'd-missed-2' }];
      (window as any).__emitTauriEvent('escurel://push-state', { connected: true, workspace: 'personal' });
    });
    await expect.poll(() => page.locator('#nav-inbox-badge').textContent()).toBe('2');
    expect(await page.locator('#nav-explore-badge').evaluate((el) => el.classList.contains('hidden'))).toBe(true);
    await expect
      .poll(() => page.evaluate(() => Array.from((window as any).__activeIntervals.values())))
      .toContain(60_000);
    expect(await page.evaluate(() => Array.from((window as any).__activeIntervals.values()))).not.toContain(2500);
  });

  it('queues and drains a push-triggered probeLiveCounts when an earlier probe is still in flight', async () => {
    await open({
      runner: true,
      on: `(cmd, args) => {
        const w = window;
        if (!w.__drafts) w.__drafts = [];
        if (!w.__inbox) w.__inbox = [];
        if (w.__draftCalls === undefined) w.__draftCalls = 0;
        if (cmd === 'mcp_call_cmd') {
          const name = args?.params?.name;
          if (name === 'list_drafts') {
            w.__draftCalls += 1;
            if (w.__holdNextDraftProbe) {
              w.__holdNextDraftProbe = false;
              const snapshot = [...w.__drafts];
              return new Promise((resolve) => {
                w.__releaseDraftProbe = () => resolve({ structuredContent: { drafts: snapshot } });
              });
            }
            return { structuredContent: { drafts: w.__drafts } };
          }
          if (name === 'list_inbox') return { structuredContent: { events: w.__inbox, has_more: false } };
          if (name === 'list_skills') return { structuredContent: { skills: [{ id: 'note', title: 'Note' }] } };
          if (name === 'list_instances') return { structuredContent: { instances: [] } };
          if (name === 'list_events') return { structuredContent: { events: [], has_more: false } };
        }
        return undefined;
      }`,
    });

    await page.waitForTimeout(150);
    await page.evaluate(() => {
      (window as any).__emitTauriEvent('escurel://push-state', { connected: true, workspace: 'personal' });
    });
    await expect
      .poll(() => page.evaluate(() => Array.from((window as any).__activeIntervals.values())))
      .toContain(60_000);

    // Start a push-triggered probeLiveCounts and hold it in flight with 0 drafts.
    await page.evaluate(() => {
      (window as any).__holdNextDraftProbe = true;
      (window as any).__emitTauriEvent('escurel://push-event', {
        kind: 'event',
        event_kind: 'system',
        event_id: 'rev-in-flight-1',
        label_skill: 'escurel:review',
        title: 'draft-created',
        workspace: 'personal',
      });
    });
    await page.waitForFunction(() => typeof (window as any).__releaseDraftProbe === 'function');

    // While the first probe is still in flight, a draft is created and pushed!
    await page.evaluate(() => {
      (window as any).__drafts = [{ draft_id: 'd-raced-1' }, { draft_id: 'd-raced-2' }];
      (window as any).__emitTauriEvent('escurel://push-event', {
        kind: 'event',
        event_kind: 'system',
        event_id: 'rev-in-flight-2',
        label_skill: 'escurel:review',
        title: 'draft-created',
        workspace: 'personal',
      });
    });

    // Wait past the 250ms debounce so flushPendingPushEvents calls probeLiveCounts({ force: true }) while probing is still true.
    await page.waitForTimeout(350);

    // Release the first (stale empty) probe; the queued follow-up probe must drain immediately and show unified inbox badge "2".
    await page.evaluate(() => (window as any).__releaseDraftProbe());
    await expect.poll(() => page.locator('#nav-inbox-badge').textContent()).toBe('2');
    expect(await page.locator('#nav-explore-badge').evaluate((el) => el.classList.contains('hidden'))).toBe(true);
  });

  it('does not let a stale subscribe_push_cmd response clobber an earlier live push-state event', async () => {
    await open({
      runner: true,
      on: `(cmd, args) => {
        const w = window;
        if (cmd === 'subscribe_push_cmd') {
          const ws = args?.workspace ?? 'personal';
          // Simulate fast localhost WS connect emitting connected:true BEFORE the IPC reply { connected: false } settles.
          return new Promise((resolve) => {
            setTimeout(() => {
              w.__emitTauriEvent('escurel://push-state', { connected: true, workspace: ws });
            }, 10);
            setTimeout(() => {
              resolve({ subscribed: true, connected: false, workspace: ws });
            }, 60);
          });
        }
        if (cmd === 'mcp_call_cmd') {
          const name = args?.params?.name;
          if (name === 'list_drafts') return { structuredContent: { drafts: [] } };
          if (name === 'list_inbox') return { structuredContent: { events: [], has_more: false } };
          if (name === 'list_skills') return { structuredContent: { skills: [{ id: 'note', title: 'Note' }] } };
          if (name === 'list_instances') return { structuredContent: { instances: [] } };
          if (name === 'list_events') return { structuredContent: { events: [], has_more: false } };
          if (name === 'list_runtimes') return { structuredContent: { runtimes: [{ runner_id: 'solo:1', status: 'online', harnesses: [{ name: 'claude', available: true }] }] } };
        }
        return undefined;
      }`,
    });

    // Wait well past the 60ms delayed `{ connected: false }` IPC resolution.
    await page.waitForTimeout(250);

    const intervals = await page.evaluate(() =>
      Array.from((window as any).__activeIntervals.values()),
    );
    expect(intervals).toContain(60_000);
    expect(intervals).not.toContain(10_000);
    expect(intervals).not.toContain(2500);

    // Mounted Runs panel must also receive pushActive=true.
    await nav('runs');
    await page.waitForSelector('#runs-mount escurel-runs-panel');
    await page.waitForTimeout(100);
    expect(
      await page.evaluate(
        () => (document.querySelector('#runs-mount escurel-runs-panel') as any)?.pushActive,
      ),
    ).toBe(true);
  });

  it('does not let a stale connected:true subscribe_push_cmd response clobber an intervening disconnect event', async () => {
    await open({
      runner: true,
      on: `(cmd, args) => {
        const w = window;
        if (cmd === 'subscribe_push_cmd') {
          const ws = args?.workspace ?? 'personal';
          return new Promise((resolve) => {
            setTimeout(() => {
              w.__emitTauriEvent('escurel://push-state', { connected: true, workspace: ws });
              w.__emitTauriEvent('escurel://push-state', { connected: false, workspace: ws });
            }, 10);
            setTimeout(() => {
              resolve({ subscribed: true, connected: true, workspace: ws });
            }, 60);
          });
        }
        if (cmd === 'mcp_call_cmd') {
          const name = args?.params?.name;
          if (name === 'list_drafts') return { structuredContent: { drafts: [] } };
          if (name === 'list_inbox') return { structuredContent: { events: [], has_more: false } };
          if (name === 'list_skills') return { structuredContent: { skills: [{ id: 'note', title: 'Note' }] } };
          if (name === 'list_instances') return { structuredContent: { instances: [] } };
          if (name === 'list_events') return { structuredContent: { events: [], has_more: false } };
        }
        return undefined;
      }`,
    });

    await page.waitForTimeout(250);
    const intervals = await page.evaluate(() =>
      Array.from((window as any).__activeIntervals.values()),
    );
    expect(intervals).toContain(10_000);
    expect(intervals).not.toContain(60_000);
  });

  it('renders structured JSONL & plain logs with ANSI stripping, filters, detail drawer, and Formatted/Raw toggle', async () => {
    const sampleLog = [
      JSON.stringify({
        ts: '2026-12-26T04:12:05.123Z',
        level: 'info',
        app: 'escurel-runner',
        env: 'prod',
        version: '1.4.0',
        target: 'escurel_runner::dispatch',
        msg: 'run.completed',
        run_id: 'run-ok-42',
        skill: 'triage_drift_alarm',
        harness: 'claude',
        duration_ms: 842,
      }),
      JSON.stringify({
        ts: '2026-12-26T04:12:07.456Z',
        level: 'warn',
        app: 'escurel-runner',
        env: 'prod',
        version: '1.4.0',
        target: 'escurel_runner::ws_wake',
        msg: 'ws reconnect backoff',
        run_id: 'run-ok-42',
        attempt: 2,
      }),
      JSON.stringify({
        ts: '2026-12-26T04:12:09.789Z',
        level: 'error',
        app: 'escurel-runner',
        env: 'prod',
        version: '1.4.0',
        target: 'escurel_runner::exec',
        msg: '\u001b[31mharness exited\u001b[0m',
        run_id: 'run-err-99',
        error: '\u001b[31mexit status 1\u001b[0m',
      }),
      '\u001b[2m2026-12-26T04:12:10.000Z\u001b[0m \u001b[32mINFO\u001b[0m escurel_runner: runner listening workspace=personal harness=claude',
    ].join('\n');

    await open({
      runner: true,
      on: `(cmd, args) => {
        if (cmd === 'read_log_tail_cmd') {
          return {
            kind: args.kind,
            path: '${DATA}/' + args.kind + '.log',
            exists: true,
            bytes: ${JSON.stringify(sampleLog)}.length,
            total_lines_returned: 4,
            truncated: false,
            content: ${JSON.stringify(sampleLog)},
          };
        }
        return undefined;
      }`,
    });

    await page.locator('#status-badge').click();
    await page.locator('[data-rt-tab="runner-log"]').click();
    const viewport = page.locator('#rt-runner-log-viewport');
    await viewport.locator('.log-row').first().waitFor();

    // Renders 4 structured rows with zero ANSI escape sequences.
    expect(await viewport.locator('.log-row').count()).toBe(4);
    expect(await viewport.textContent()).not.toContain('\u001b');

    // First JSONL row shows compact HH:MM:SS.mmm timestamp with full ISO in title,
    // semantic level badge, primary message, and interesting key=value pills while hiding noisy boilerplate.
    const firstRow = viewport.locator('.log-row').nth(0);
    expect(await firstRow.locator('.log-ts').textContent()).toMatch(/^\d{2}:\d{2}:\d{2}\.\d{3}$/);
    expect(await firstRow.locator('.log-ts').getAttribute('title')).toBe('2026-12-26T04:12:05.123Z');
    expect((await firstRow.locator('.log-level').textContent())?.trim()).toBe('INFO');
    expect(await firstRow.locator('.log-msg').textContent()).toBe('run.completed');
    const firstRowText = await firstRow.textContent();
    expect(firstRowText).toContain('run_id=run-ok-42');
    expect(firstRowText).toContain('skill=triage_drift_alarm');
    expect(firstRowText).toContain('duration_ms=842');
    expect(firstRowText).not.toContain('escurel_runner::dispatch');
    expect(firstRowText).not.toContain('1.4.0');

    // Clicking the row expands the detail drawer containing boilerplate fields (app, env, version, target).
    await firstRow.locator('.log-row-main').click();
    const detailText = await firstRow.locator('.log-row-detail').textContent();
    expect(detailText).toContain('escurel_runner::dispatch');
    expect(detailText).toContain('1.4.0');
    expect(detailText).toContain('escurel-runner');

    // Level filter segmented control: Warn+ shows warn + error (2); Error shows only error (1).
    await page.locator('#rt-panel-runner-log [data-rt-log-level="warn"]').click();
    expect(await viewport.locator('.log-row').count()).toBe(2);
    await page.locator('#rt-panel-runner-log [data-rt-log-level="error"]').click();
    expect(await viewport.locator('.log-row').count()).toBe(1);
    expect(await viewport.locator('.log-row .log-msg').textContent()).toBe('harness exited');
    await page.locator('#rt-panel-runner-log [data-rt-log-level="all"]').click();
    expect(await viewport.locator('.log-row').count()).toBe(4);

    // Client-side search input narrows rows instantly.
    await page.locator('#rt-runner-log-search').fill('run-ok-42');
    expect(await viewport.locator('.log-row').count()).toBe(2);
    await page.locator('#rt-runner-log-search').fill('');
    expect(await viewport.locator('.log-row').count()).toBe(4);

    // Formatted | Raw segmented toggle preserves clean ANSI-stripped raw output.
    await page.locator('#rt-panel-runner-log [data-rt-log-mode="raw"]').click();
    expect(await viewport.isVisible()).toBe(false);
    const rawPre = page.locator('#rt-runner-log-pre');
    expect(await rawPre.isVisible()).toBe(true);
    expect(await rawPre.textContent()).toContain('"run_id":"run-ok-42"');
    expect(await rawPre.textContent()).not.toContain('\u001b');
    await page.locator('#rt-panel-runner-log [data-rt-log-mode="formatted"]').click();
    expect(await viewport.isVisible()).toBe(true);
    expect(await rawPre.isVisible()).toBe(false);
  });

  it('handles escurel-open-runner-log from Runs panel for successful runs and pre-filters Runner Log with clear chip', async () => {
    const runnerLog = [
      JSON.stringify({ ts: '2026-12-26T04:15:00.000Z', level: 'info', msg: 'run.started', run_id: 'run-other-1', harness: 'claude' }),
      JSON.stringify({ ts: '2026-12-26T04:15:02.100Z', level: 'info', msg: 'run.started', run_id: 'run-success-77', harness: 'claude', skill: 'summarize' }),
      JSON.stringify({ ts: '2026-12-26T04:15:08.420Z', level: 'info', msg: 'run.completed', run_id: 'run-success-77', duration_ms: 6320 }),
    ].join('\n');

    await open({
      runner: true,
      on: `(cmd, args) => {
        if (cmd === 'read_log_tail_cmd' && args?.kind === 'runner') {
          return {
            kind: 'runner',
            path: '${DATA}/runner.log',
            exists: true,
            bytes: ${JSON.stringify(runnerLog)}.length,
            total_lines_returned: 3,
            truncated: false,
            content: ${JSON.stringify(runnerLog)},
          };
        }
        return undefined;
      }`,
    });

    await nav('runs');
    await page.waitForSelector('#runs-mount > *');
    expect(await emit('#runs-mount', 'escurel-open-runner-log', { runId: 'run-success-77' })).toBe(true);

    const viewport = page.locator('#rt-runner-log-viewport');
    await viewport.locator('.log-row').first().waitFor();
    expect(await page.locator('#rt-tab-runner-log').evaluate((el) => el.classList.contains('active'))).toBe(true);
    expect(await page.locator('#rt-runner-log-search').inputValue()).toBe('run-success-77');
    expect(await page.locator('#rt-runner-log-run-chip').isVisible()).toBe(true);
    expect(await viewport.locator('.log-row').count()).toBe(2);

    // Clearing the run filter chip reveals the full log.
    await page.locator('#rt-runner-log-run-clear').click();
    expect(await page.locator('#rt-runner-log-run-chip').isVisible()).toBe(false);
    expect(await page.locator('#rt-runner-log-search').inputValue()).toBe('');
    expect(await viewport.locator('.log-row').count()).toBe(3);
  });

  it('uses one fixed bottom-right toast stack with zero layout shift, deduplication, Log access on successful runs, and hidden-only OS alerts', async () => {
    const runnerLog = [
      JSON.stringify({ ts: '2026-12-26T04:20:01.000Z', level: 'info', msg: 'run.completed', run_id: 'run-ok-1', harness: 'claude', duration_ms: 410 }),
      JSON.stringify({ ts: '2026-12-26T04:20:02.000Z', level: 'info', msg: 'run.completed', run_id: 'run-ok-2', harness: 'claude', duration_ms: 520 }),
    ].join('\n');

    await open({
      runner: true,
      on: `(cmd, args) => {
        const w = window;
        if (!w.__notifs) w.__notifs = [];
        if (!w.__runEvents) w.__runEvents = [];
        if (cmd === 'notify_desktop_cmd') {
          w.__notifs.push(args);
          return null;
        }
        if (cmd === 'read_log_tail_cmd' && args?.kind === 'runner') {
          return {
            kind: 'runner',
            path: '${DATA}/runner.log',
            exists: true,
            bytes: ${JSON.stringify(runnerLog)}.length,
            total_lines_returned: 2,
            truncated: false,
            content: ${JSON.stringify(runnerLog)},
          };
        }
        if (cmd === 'mcp_call_cmd' && args?.params?.name === 'list_events' && args?.params?.arguments?.label_skill === 'escurel:run') {
          return { structuredContent: { events: w.__runEvents, has_more: false } };
        }
        return undefined;
      }`,
    });

    await page.waitForTimeout(200);

    // Measure Overview hero-card Y position before any notifications appear.
    const heroBeforeY = await page.locator('#view-overview .hero-card').evaluate((el) => el.getBoundingClientRect().top);

    // Start two concurrent runs -> topbar pill shows compact "2 runs active".
    await page.evaluate(() => {
      (window as any).__runEvents = [
        { event_id: 's1', run_id: 'run-ok-1', label_skill: 'escurel:run', title: 'run-started', at: '2026-12-26T04:20:00Z', provenance: { runner: { harness: 'claude', skill: 'digest' } }, body: '{}' },
        { event_id: 's2', run_id: 'run-ok-2', label_skill: 'escurel:run', title: 'run-started', at: '2026-12-26T04:20:00Z', provenance: { runner: { harness: 'claude', skill: 'review' } }, body: '{}' },
      ];
    });
    await page.locator('#refresh-btn').click();
    await expect.poll(() => page.locator('#topbar-run-pill-text').textContent()).toBe('2 runs active');

    // Finish run-ok-1 successfully while visible -> floating toast appears with zero layout shift & zero OS alert!
    await page.evaluate(() => {
      (window as any).__runEvents = [
        ...(window as any).__runEvents,
        { event_id: 'f1', run_id: 'run-ok-1', label_skill: 'escurel:run', title: 'run-finished', at: '2026-12-26T04:20:01Z', body: JSON.stringify({ status: 'completed', summary: 'Updated 3 pages.' }) },
      ];
    });
    await page.locator('#refresh-btn').click();
    const okToast = page.locator('#toast-slot .toast[data-run-id="run-ok-1"]');
    await okToast.waitFor();

    // Check fixed bottom-right positioning, max width <= 360px, and zero layout shift.
    const slotGeometry = await page.locator('#toast-slot').evaluate((el) => {
      const s = getComputedStyle(el);
      const r = el.getBoundingClientRect();
      return {
        position: s.position,
        rightGap: window.innerWidth - r.right,
        bottomGap: window.innerHeight - r.bottom,
        width: r.width,
      };
    });
    expect(slotGeometry.position).toBe('fixed');
    expect(slotGeometry.rightGap).toBeLessThanOrEqual(24);
    expect(slotGeometry.bottomGap).toBeLessThanOrEqual(24);
    expect(slotGeometry.width).toBeLessThanOrEqual(365);

    const heroAfterY = await page.locator('#view-overview .hero-card').evaluate((el) => el.getBoundingClientRect().top);
    expect(heroAfterY).toBe(heroBeforeY);

    // No OS notification fired while app is visible.
    expect(await page.evaluate(() => ((window as any).__notifs as unknown[]).length)).toBe(0);

    // Successful run toast has BOTH View run and Log; clicking Log jumps directly to filtered Runner Log!
    expect(await okToast.getByRole('button', { name: 'View run' }).isVisible()).toBe(true);
    await okToast.getByRole('button', { name: 'Log' }).click();
    await page.locator('#rt-runner-log-viewport .log-row').first().waitFor();
    expect(await page.locator('#rt-runner-log-search').inputValue()).toBe('run-ok-1');
    expect(await page.locator('#rt-runner-log-viewport .log-row').count()).toBe(1);

    // Now simulate window in background (document.hidden === true) and complete run-ok-2 -> OS alert FIRES!
    await page.evaluate(() => {
      Object.defineProperty(document, 'hidden', { configurable: true, get: () => true });
      (window as any).__runEvents = [
        ...(window as any).__runEvents,
        { event_id: 'f2', run_id: 'run-ok-2', label_skill: 'escurel:run', title: 'run-finished', at: '2026-12-26T04:20:02Z', body: JSON.stringify({ status: 'completed', summary: 'All checks passed.' }) },
      ];
    });
    await page.locator('#refresh-btn').click();
    await expect.poll(() => page.evaluate(() => ((window as any).__notifs as unknown[]).length)).toBe(1);

    // Also verify runId deduplication when a run transitions state or re-notifies: still max 1 card per runId.
    await page.evaluate(() => {
      (window as any).__runEvents = [
        ...(window as any).__runEvents,
        { event_id: 'f2-dup', run_id: 'run-ok-2', label_skill: 'escurel:run', title: 'run-finished', at: '2026-12-26T04:20:03Z', body: JSON.stringify({ status: 'dead_letter', error: 'post-hook failed' }) },
      ];
    });
    await page.locator('#refresh-btn').click();
    await expect.poll(() => page.locator('#toast-slot .toast[data-run-id="run-ok-2"]').count()).toBe(1);
    expect(await page.locator('#toast-slot .toast[data-run-id="run-ok-2"]').textContent()).toContain('post-hook failed');
    // And since document.hidden is true, failure also fires OS notification!
    await expect.poll(() => page.evaluate(() => ((window as any).__notifs as unknown[]).length)).toBe(2);
  });

  it('boots cleanly into mobile shell without CLI and uses camelCase IPC keys + share-error toast', async () => {
    await open({
      running: false,
      on: `(cmd, args) => {
        if (cmd === 'platform_info_cmd') return { os: 'android', mobile: true };
        if (cmd === 'get_snapshot') {
          return {
            app_version: '1.0.0',
            platform_os: 'android',
            binary_path: null,
            status: null,
            detected_folders: [],
            detected_clients: [],
            detected_env_keys: [],
            detected_harnesses: [],
            content_counts: { skills: 0, drafts: 0, docs: 0, total: 0 },
            data_dir: '/data/user/0/io.escurel.desktop/files',
            default_root: null,
            autostart_enabled: false,
            remote_gateways: [
              { name: 'desk', url: 'https://desk.ts.net', workspace: 'personal', has_token_file: true },
              { name: 'work', url: 'https://work.ts.net', workspace: 'team', has_token_file: true },
            ],
            active_target: 'remote:desk',
            sync_health: null,
            maintenance_lock: null,
            pending_migration: null,
            error: null,
          };
        }
        if (cmd === 'outbox_list_cmd') return [];
        if (cmd === 'outbox_enqueue_text_cmd') return { event_id: 'evt-t1', queued_count: 1 };
        if (cmd === 'outbox_enqueue_file_cmd') return { event_id: 'evt-f1', queued_count: 1 };
        if (cmd === 'outbox_flush_cmd') return { delivered: 1, failed: 0, remaining: 0, errors: [] };
        if (cmd === 'set_active_target_cmd') return { active_target: 'remote:work' };
        if (cmd === 'mcp_call_cmd') {
          const name = args?.params?.name;
          if (name === 'list_drafts') return { structuredContent: { drafts: [{ draft_id: 'm1' }] } };
          if (name === 'list_inbox') return { structuredContent: { events: [{ event_id: 'e1', label_skill: 'note' }], has_more: false } };
          if (name === 'list_skills') return { structuredContent: { skills: [{ id: 'note', title: 'Note' }] } };
          if (name === 'list_instances') return { structuredContent: { instances: [] } };
        }
        return undefined;
      }`,
    });

    // Must NOT render "Escurel CLI not found" shell; must show mobile shell + unified badge from reachable remote target.
    expect(await page.locator('#shell-missing').evaluate((el) => el.classList.contains('hidden'))).toBe(true);
    expect(await page.locator('#shell-app').evaluate((el) => el.classList.contains('hidden'))).toBe(false);
    expect(await page.evaluate(() => document.documentElement.dataset.platform)).toBe('android');
    await expect.poll(() => page.locator('#mobile-inbox-badge').textContent()).toBe('2');

    // Quick Capture text sends camelCase labelSkill (not label_skill).
    await page.locator('#mobile-capture-pill').click();
    await page.locator('#qc-body').fill('Hello from Android');
    await page.locator('#qc-skill').fill('note');
    await page.locator('#qc-submit-btn').click();
    await expect.poll(() => page.locator('#qc-receipt-title').textContent()).toContain('Captured');

    // Quick Capture file sends camelCase bytesB64 and labelSkill (not bytes_b64 / label_skill).
    await page.locator('#qc-cancel-btn').click();
    await page.locator('#mobile-capture-pill').click();
    await page.locator('#qc-file-input').setInputFiles({
      name: 'photo.png',
      mimeType: 'image/png',
      buffer: Buffer.from('PNGDATA'),
    });
    await page.locator('#qc-skill').fill('photos');
    await page.locator('#qc-submit-btn').click();
    await expect.poll(() => page.locator('#qc-receipt-title').textContent()).toContain('Captured');
    await page.locator('#qc-cancel-btn').click();

    // Mobile target switcher sends camelCase targetId (not target_id) and never calls run_workspace_use_cmd.
    await page.locator('#mobile-target-select').selectOption('remote:work::team');
    await expect.poll(() =>
      page.evaluate(() => (window as any).calls.some((c: any) => c.cmd === 'set_active_target_cmd')),
    ).toBe(true);

    const calls = await page.evaluate(() => (window as any).calls as Array<{ cmd: string; args: any }>);
    const textCall = calls.find((c) => c.cmd === 'outbox_enqueue_text_cmd');
    expect(textCall?.args).toMatchObject({ workspace: 'personal', labelSkill: 'note' });
    expect('label_skill' in (textCall?.args ?? {})).toBe(false);

    const fileCall = calls.find((c) => c.cmd === 'outbox_enqueue_file_cmd');
    expect(fileCall?.args).toMatchObject({ workspace: 'personal', bytesB64: 'UE5HREFUQQ==', labelSkill: 'photos' });
    expect('bytes_b64' in (fileCall?.args ?? {})).toBe(false);
    expect('label_skill' in (fileCall?.args ?? {})).toBe(false);

    const targetCall = calls.find((c) => c.cmd === 'set_active_target_cmd');
    expect(targetCall?.args).toEqual({ targetId: 'remote:work' });
    expect('target_id' in (targetCall?.args ?? {})).toBe(false);
    expect(calls.some((c) => c.cmd === 'run_workspace_use_cmd')).toBe(false);

    // Share error event surfaces user-visible toast feedback.
    await page.evaluate(() => {
      window.dispatchEvent(new CustomEvent('escurel://share-error', { detail: 'Shared file exceeds 50 MB limit.' }));
    });
    await expect.poll(() => page.locator('#toast-slot').textContent()).toContain('50 MB');
  });

  it('renders all 7 AI client cards, connects Antigravity/AGY/ChatGPT, and shows next_steps + copyable STDIO command', async () => {
    await open({
      on: `(cmd, args) => {
        if (cmd === 'run_connect_cmd') {
          if (args?.client === 'antigravity-desktop') {
            return {
              status: 'connected',
              target: 'antigravity-desktop',
              restart_required: true,
              next_steps: ['Restart Antigravity Desktop to reload mcp_config.json.'],
            };
          }
          if (args?.client === 'agy-cli') {
            return {
              status: 'connected',
              target: 'agy-cli',
              restart_required: false,
              next_steps: ['Run agy to pick up the escurel MCP server.'],
            };
          }
          if (args?.client === 'chatgpt-desktop') {
            return {
              status: 'connected',
              target: 'chatgpt-desktop',
              restart_required: true,
              manual_setup: {
                server_name: 'escurel-personal',
                transport: 'stdio',
                command: '/usr/local/bin/escurel',
                args: ['mcp', '--workspace', 'personal', '--profile', 'personal'],
              },
              next_steps: [
                'Quit and reopen ChatGPT Desktop so it reloads config.toml.',
                'Or add manually in Settings -> MCP Servers -> Add server (STDIO).',
              ],
            };
          }
        }
        return undefined;
      }`,
    });

    await nav('clients');
    expect(await page.locator('#nav-clients-count').textContent()).toBe('0/7');
    const cards = page.locator('#clients-grid .client-card');
    expect(await cards.count()).toBe(7);

    // Connect Antigravity Desktop
    const agCard = cards.filter({ hasText: 'Antigravity Desktop' });
    await agCard.getByRole('button', { name: 'Connect' }).click();
    await expect.poll(() => agCard.locator('.client-callout').textContent()).toContain(
      'Restart Antigravity Desktop to reload mcp_config.json.',
    );

    // Connect AGY CLI
    const agyCard = cards.filter({ hasText: 'AGY CLI' });
    await agyCard.getByRole('button', { name: 'Connect' }).click();
    await expect.poll(() => agyCard.getByRole('button', { name: 'Reconnect' }).isVisible()).toBe(true);

    // Connect ChatGPT Desktop -> next_steps callout + copyable STDIO command in Technical details
    const gptCard = cards.filter({ hasText: 'ChatGPT Desktop' });
    await gptCard.getByRole('button', { name: 'Connect' }).click();
    await expect.poll(() => gptCard.locator('.client-callout').textContent()).toContain(
      'Quit and reopen ChatGPT Desktop so it reloads config.toml.',
    );
    await gptCard.locator('details.disclosure > summary').click();
    const copyBtn = gptCard.getByRole('button', { name: 'Copy STDIO command' });
    expect(await copyBtn.isVisible()).toBe(true);
    await page.evaluate(() => {
      Object.defineProperty(navigator, 'clipboard', {
        configurable: true,
        value: {
          writeText: async (text: string) => {
            (window as any).__copied = text;
          },
        },
      });
    });
    await copyBtn.click();
    await expect.poll(() => page.evaluate(() => (window as any).__copied)).toBe(
      '/usr/local/bin/escurel mcp --workspace personal --profile personal',
    );

    const connectCalls = await page.evaluate(() =>
      (window as any).calls
        .filter((c: any) => c.cmd === 'run_connect_cmd')
        .map((c: any) => c.args?.client),
    );
    expect(connectCalls).toEqual(['antigravity-desktop', 'agy-cli', 'chatgpt-desktop']);
  });

  it('opens unified Send to Escurel modal from escurel://send-to-files with ZIP + CSV chips, KB picker, conversion modes, and camelCase execute_send_to_cmd', async () => {
    await open({
      on: `(cmd, args) => {
        if (cmd === 'get_snapshot') {
          return {
            platform_os: 'windows',
            binary_path: 'C:\\\\Program Files\\\\Escurel\\\\escurel.exe',
            clients: [],
            detected_env_keys: [],
            status: {
              state: 'running',
              running: true,
              initialized: true,
              active_workspace: 'personal',
              embedding_provider: 'zero',
              retrieval_mode: 'fts_only',
              workspaces: [
                { name: 'personal', is_default: true, sync_conflict_count: 0 },
                { name: 'research', is_default: false, sync_conflict_count: 0 },
              ],
            },
            detected_folders: [],
            detected_clients: [],
            detected_harnesses: [],
            content_counts: { skills: 0, instances: 0 },
            autostart_enabled: false,
            remote_gateways: [],
            active_target: 'local',
          };
        }
        if (cmd === 'take_pending_send_to_cmd') return [];
        if (cmd === 'inspect_local_paths_cmd') {
          return [
            {
              path: 'C:\\\\Users\\\\alice\\\\Downloads\\\\pack.zip',
              name: 'pack.zip',
              kind: 'zip',
              size_bytes: 20480,
              mime: 'application/zip',
              recommended_mode: 'extract_index',
              zip_entry_count: 4,
              zip_summary: '4 files (3 PDF, 1 CSV)',
            },
            {
              path: 'C:\\\\Users\\\\alice\\\\Downloads\\\\kunden.csv',
              name: 'kunden.csv',
              kind: 'file',
              size_bytes: 1024,
              mime: 'text/csv',
              recommended_mode: 'convert_markdown',
              zip_entry_count: null,
              zip_summary: null,
            },
          ];
        }
        if (cmd === 'execute_send_to_cmd') {
          return {
            delivered: true,
            mode: args?.mode,
            workspace: args?.workspace,
            count: 2,
            queued_remaining: 0,
            summary: 'Converted and delivered 2 Markdown notes to research.',
            details: {},
          };
        }
        if (cmd === 'run_workspace_use_cmd') return { ok: true };
        return undefined;
      }`,
    });

    await page.evaluate(() => {
      (window as any).__emitTauriEvent('escurel://send-to-files', [
        'C:\\Users\\alice\\Downloads\\pack.zip',
        'C:\\Users\\alice\\Downloads\\kunden.csv',
      ]);
    });

    const modal = page.locator('#modal-quick-capture');
    await expect.poll(() => modal.isVisible()).toBe(true);
    expect(await page.locator('#qc-modal-title').textContent()).toBe('Send to Escurel');
    expect(await page.locator('#qc-sendto-list .qc-sendto-item').count()).toBe(2);
    expect(await page.locator('#qc-sendto-list').textContent()).toContain('4 files (3 PDF, 1 CSV)');
    expect(await page.locator('#qc-sendto-list').textContent()).toContain('kunden.csv');

    const wsOptions = await page.locator('#qc-workspace option').allTextContents();
    expect(wsOptions).toEqual(['personal', 'research']);

    // Default recommended mode is extract_index because pack.zip is present
    expect(
      await page.locator('#qc-mode-segmented button[data-qc-mode="extract_index"]').getAttribute('aria-checked'),
    ).toBe('true');

    // Choose KB, mode, title, and skill, then submit
    await page.locator('#qc-workspace').selectOption('research');
    await page.locator('#qc-mode-segmented button[data-qc-mode="convert_markdown"]').click();
    await page.locator('#qc-title').fill('Q4 Bundle');
    await page.locator('#qc-skill').fill('research:intake');
    await page.locator('#qc-submit-btn').click();

    await expect.poll(() => page.locator('#qc-receipt-body').isVisible()).toBe(true);
    expect(await page.locator('#qc-receipt-badge').textContent()).toBe('Sent');
    expect(await page.locator('#qc-receipt-desc').textContent()).toContain(
      'Converted and delivered 2 Markdown notes to research.',
    );

    const execCall = await page.evaluate(() =>
      (window as any).calls.find((c: any) => c.cmd === 'execute_send_to_cmd'),
    );
    expect(execCall?.args).toEqual({
      paths: [
        'C:\\Users\\alice\\Downloads\\pack.zip',
        'C:\\Users\\alice\\Downloads\\kunden.csv',
      ],
      workspace: 'research',
      mode: 'convert_markdown',
      title: 'Q4 Bundle',
      labelSkill: 'research:intake',
    });

    // Open in Inbox switches to chosen KB when different from active KB
    await page.locator('#qc-open-inbox-btn').click();
    await expect.poll(() =>
      page.evaluate(() =>
        (window as any).calls.some((c: any) => c.cmd === 'run_workspace_use_cmd' && c.args?.name === 'research'),
      ),
    ).toBe(true);
  });

  it('shows OS Send-to toggle with OS-appropriate label on Windows, macOS, and Linux, and hides it on Android', async () => {
    const cases: Array<{ os: string; label: string }> = [
      { os: 'windows', label: "Windows Explorer 'Send to → Escurel'" },
      { os: 'macos', label: "Finder 'Quick Actions → Send to Escurel'" },
      { os: 'linux', label: "File Manager 'Send to / Open With Escurel'" },
    ];

    for (const c of cases) {
      await open({
        on: `(cmd, args) => {
          if (cmd === 'platform_info_cmd') return { os: '${c.os}', mobile: false };
          if (cmd === 'os_sendto_status_cmd') {
            return {
              supported: true,
              installed: true,
              os: '${c.os}',
              label: ${JSON.stringify(c.label)},
              detail: 'OS right-click integration',
            };
          }
          if (cmd === 'set_os_sendto_cmd') {
            return {
              supported: true,
              installed: Boolean(args?.enabled),
              os: '${c.os}',
              label: ${JSON.stringify(c.label)},
              detail: 'OS right-click integration',
            };
          }
          if (cmd === 'get_snapshot') {
            return {
              platform_os: '${c.os}',
              binary_path: '/usr/bin/escurel',
              clients: [],
              detected_env_keys: [],
              status: {
                state: 'running',
                running: true,
                initialized: true,
                active_workspace: 'personal',
                embedding_provider: 'zero',
                retrieval_mode: 'fts_only',
                workspaces: [{ name: 'personal', is_default: true, sync_conflict_count: 0 }],
              },
              detected_folders: [],
              detected_clients: [],
              detected_harnesses: [],
              content_counts: { skills: 0, instances: 0 },
              autostart_enabled: false,
              remote_gateways: [],
              active_target: 'local',
            };
          }
          return undefined;
        }`,
      });

      await nav('settings');
      const row = page.locator('#settings-os-sendto-row');
      await expect.poll(() => row.isVisible()).toBe(true);
      expect(await page.locator('#os-sendto-label').textContent()).toBe(c.label);
      const sw = page.locator('#os-sendto-switch');
      expect(await sw.getAttribute('aria-checked')).toBe('true');
      await sw.click();
      await expect.poll(() => sw.getAttribute('aria-checked')).toBe('false');
      await page.close();
    }

    // Hidden on Android mobile
    await open({
      on: `(cmd) => {
        if (cmd === 'platform_info_cmd') return { os: 'android', mobile: true };
        if (cmd === 'get_snapshot') {
          return {
            platform_os: 'android',
            binary_path: null,
            clients: [],
            detected_env_keys: [],
            status: null,
            detected_folders: [],
            detected_clients: [],
            detected_harnesses: [],
            content_counts: { skills: 0, instances: 0 },
            autostart_enabled: false,
            remote_gateways: [{ name: 'mac', url: 'https://mac.ts.net', workspace: 'personal', has_token_file: true }],
            active_target: 'remote:mac',
          };
        }
        return undefined;
      }`,
    });
    expect(await page.locator('#settings-os-sendto-row').isHidden()).toBe(true);
  });
});
