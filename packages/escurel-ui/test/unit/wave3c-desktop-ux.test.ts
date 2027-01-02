/**
 * Wave 3C Desktop UX, Contrast, Accessibility & Modal Contracts (Real Chromium E2E + Static).
 *
 * Covers: P1-20, P1-22, P1-24, P2-1, P2-2, P2-11, P2-14, P2-15, P2-16, P2-17, P2-18, P2-19, P2-23, P3-2.
 */
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { createServer, type Server } from 'node:http';
import type { AddressInfo } from 'node:net';
import { extname, resolve } from 'node:path';
import { chromium, type Browser, type Page } from 'playwright-core';
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
// @ts-expect-error plain ESM helper shared with web-test-runner.config.mjs
import { findCachedChromium } from '../chromium.mjs';
import {
  KNOWLEDGE_PROFILE_TOOL_NAMES,
  PERSONAL_PROFILE_TOOL_NAMES,
} from '../../src/shared/toolProfiles';

const ui = resolve('../../apps/escurel-desktop/ui');
const TYPES: Record<string, string> = {
  '.html': 'text/html',
  '.js': 'text/javascript',
  '.css': 'text/css',
  '.svg': 'image/svg+xml',
  '.woff2': 'font/woff2',
};

type RGBA = [number, number, number, number];
type RGB = [number, number, number];

function parseCssColor(raw: string): RGBA {
  const m = raw
    .trim()
    .match(/^rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)(?:[,\s/]+([\d.]+))?\s*\)$/i);
  if (!m) throw new Error(`Unsupported computed CSS color: ${raw}`);
  return [
    Number(m[1]),
    Number(m[2]),
    Number(m[3]),
    m[4] !== undefined ? Number(m[4]) : 1,
  ];
}

function compositeOver(fg: RGBA, bg: RGB): RGB {
  const a = fg[3];
  return [
    Math.round(fg[0] * a + bg[0] * (1 - a)),
    Math.round(fg[1] * a + bg[1] * (1 - a)),
    Math.round(fg[2] * a + bg[2] * (1 - a)),
  ];
}

function relativeLuminance([r, g, b]: RGB): number {
  const lin = (c: number) => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
}

function contrastRatio(c1: RGB, c2: RGB): number {
  const l1 = relativeLuminance(c1);
  const l2 = relativeLuminance(c2);
  return (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
}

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

interface OpenOpts {
  viewport?: { width: number; height: number };
  mobile?: boolean;
  initialized?: boolean;
  running?: boolean;
  colorScheme?: 'light' | 'dark';
  on?: string;
}

async function openDesktop({
  viewport = { width: 1280, height: 800 },
  mobile = false,
  initialized = true,
  running = true,
  colorScheme = 'light',
  on = '() => undefined',
}: OpenOpts = {}): Promise<void> {
  page = await browser.newPage({ viewport, colorScheme });
  await page.addInitScript(
    ({ mobile, initialized, running, on }) => {
      const w = window as any;
      const override = (0, eval)(on);
      w.calls = [];
      w.__tauriListeners = new Map<string, Array<(ev: { event: string; payload: unknown }) => void>>();
      w.__emitTauriEvent = (event: string, payload: unknown) => {
        const list = w.__tauriListeners.get(event) ?? [];
        for (const cb of list) cb({ event, payload });
      };
      const invoke = async (cmd: string, args: any) => {
        w.calls.push({ cmd, args });
        const custom = override(cmd, args);
        if (custom !== undefined) return custom;
        switch (cmd) {
          case 'platform_info_cmd':
            return { os: mobile ? 'android' : 'linux', mobile };
          case 'get_snapshot':
            return {
              platform_os: mobile ? 'android' : 'linux',
              binary_path: mobile ? null : '/usr/bin/escurel',
              clients: [],
              detected_env_keys: [],
              detected_folders: [{ label: 'Escurel', path: '/home/someone/Escurel', provider: 'default' }],
              default_root: '/home/someone/Escurel',
              remote_gateways: [
                { name: 'team-gw', url: 'https://gw.example.com', workspace: 'ops', has_token_file: true },
              ],
              active_target: mobile ? 'remote:team-gw' : 'local',
              status: mobile
                ? null
                : {
                    state: running ? 'running' : 'stopped',
                    running,
                    initialized,
                    config_exists: initialized,
                    active_workspace: 'personal',
                    embedding_provider: 'zero',
                    data_dir: '/home/someone/.local/share/escurel',
                    sync_conflict_paths: [],
                    workspaces: [
                      {
                        name: 'personal',
                        is_default: true,
                        pack: 'personal-kb',
                        sync_path: '/home/someone/Escurel/personal',
                      },
                    ],
                    runner: {
                      running: false,
                      default_harness: 'claude',
                      allowed_harnesses: ['claude'],
                      detected_harnesses: [{ name: 'claude', path: '/usr/bin/claude' }],
                    },
                  },
            };
          case 'outbox_list_cmd':
            return [];
          case 'outbox_enqueue_text_cmd':
            return { event_id: 'evt-1', queued_count: 1 };
          case 'outbox_flush_cmd':
            return { delivered: 1, failed: 0, remaining: 0, errors: [] };
          case 'get_sync_status_cmd':
            return {
              workspace: 'personal',
              config: { kind: 'local', path: '/home/someone/Escurel/personal' },
              health: { kind: 'local', state: 'healthy' },
            };
          case 'get_os_send_to_status_cmd':
            return { supported: false, enabled: false };
          case 'get_notification_prefs_cmd':
            return { enabled: true, inbox_items: true, runner_failures: true, sync_and_daemon: true };
          case 'get_proxy_settings_cmd':
            return { mode: 'automatic', host: '', port: null, no_proxy: '', auth_required: false, username: '', has_saved_password: false, ca_bundle_path: '', keychain_label: 'Keychain' };
          case 'gateway_status_cmd':
            return { paired: false };
          case 'mobile_status_cmd':
            return {
              tailscale_available: true,
              tailscale_serve_active: true,
              devices: [
                { id: 'mob_9f2a77cc12', label: 'Pixel 9', workspace: 'personal' },
              ],
            };
          case 'mcp_call_cmd': {
            const name = args?.params?.name;
            if (name === 'list_skills') {
              return {
                structuredContent: {
                  skills: [
                    { id: 'note', title: 'Note', description: 'General notes' },
                    { id: 'decision', title: 'Decision', description: 'Architecture decisions' },
                  ],
                },
              };
            }
            if (name === 'list_drafts') return { structuredContent: { drafts: [] } };
            if (name === 'list_inbox') return { structuredContent: { events: [], has_more: false } };
            if (name === 'list_instances') return { structuredContent: { instances: [] } };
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
          listen: async (event: string, cb: (ev: { event: string; payload: unknown }) => void) => {
            const list = w.__tauriListeners.get(event) ?? [];
            list.push(cb);
            w.__tauriListeners.set(event, list);
            return () => {
              const cur = (w.__tauriListeners.get(event) ?? []) as Array<unknown>;
              w.__tauriListeners.set(event, cur.filter((x: unknown) => x !== cb));
            };
          },
        },
      };
    },
    { mobile, initialized, running, on },
  );
  const { port } = server.address() as AddressInfo;
  await page.goto(`http://127.0.0.1:${port}/`);
  if (initialized || mobile) {
    await page.locator('#shell-app:not(.hidden)').waitFor();
  } else {
    await page.locator('#shell-onboarding:not(.hidden)').waitFor();
  }
}

describe('Wave 3C Desktop UX, Contrast, Accessibility & Modal Contracts', () => {
  it('P1-20: ignores Cmd/Ctrl+I, Cmd/Ctrl+O, Cmd/Ctrl+R inside Shadow DOM editors and when defaultPrevented, while firing outside', async () => {
    await openDesktop();

    // Lazily load and mount a REAL <escurel-markdown-editor> via the code-split Desktop bundle (P1-26d)
    await page.evaluate("import('/vendor/escurel-explorer.js').then((m) => m.loadMarkdownEditor())");
    await page.evaluate(async () => {
      await customElements.whenDefined('escurel-markdown-editor');
      const editor = document.createElement('escurel-markdown-editor') as any;
      editor.id = 'test-real-md-editor';
      editor.value = 'hello markdown';
      editor.style.position = 'fixed';
      editor.style.inset = '0';
      editor.style.zIndex = '99999';
      document.body.appendChild(editor);
    });
    await expect.poll(async () => {
      return page.evaluate(() => {
        const ed = document.getElementById('test-real-md-editor');
        return Boolean(ed?.shadowRoot?.querySelector('.cm-content'));
      });
    }).toBe(true);

    // Focus the real CodeMirror .cm-content inside Shadow DOM and press real Ctrl+I, Ctrl+O, Ctrl+R
    await page.evaluate(() => {
      const ed = document.getElementById('test-real-md-editor')!;
      const cm = ed.shadowRoot!.querySelector('.cm-content') as HTMLElement;
      cm.focus();
      (window as any).calls = [];
    });
    await page.keyboard.press('Control+i');
    await page.keyboard.press('Control+o');
    await page.keyboard.press('Control+r');

    const shadowCalls = await page.evaluate(() =>
      ((window as any).calls as Array<{ cmd: string }>).map((c) => c.cmd),
    );
    expect(shadowCalls).not.toContain('pick_files_cmd');
    expect(shadowCalls).not.toContain('reveal_path_cmd');
    expect(shadowCalls).not.toContain('get_snapshot');

    await page.evaluate(() => document.getElementById('test-real-md-editor')?.remove());

    // Dispatch a defaultPrevented Ctrl+I outside an editor -> must NOT trigger pick_files_cmd
    await page.evaluate(() => {
      (window as any).calls = [];
      (document.activeElement as HTMLElement | null)?.blur?.();
      const target = document.createElement('div');
      document.body.appendChild(target);
      target.addEventListener('keydown', (ev) => ev.preventDefault(), { once: true });
      target.dispatchEvent(
        new KeyboardEvent('keydown', {
          key: 'i',
          ctrlKey: true,
          bubbles: true,
          composed: true,
          cancelable: true,
        }),
      );
    });
    const preventedCalls = await page.evaluate(() =>
      ((window as any).calls as Array<{ cmd: string }>).map((c) => c.cmd),
    );
    expect(preventedCalls).not.toContain('pick_files_cmd');

    // Dispatch normal Ctrl+I outside any editable element -> MUST trigger pick_files_cmd
    await page.evaluate(() => {
      (window as any).calls = [];
      document.body.dispatchEvent(
        new KeyboardEvent('keydown', {
          key: 'i',
          ctrlKey: true,
          bubbles: true,
          composed: true,
          cancelable: true,
        }),
      );
    });
    await expect.poll(async () => {
      const cmds = await page.evaluate(() =>
        ((window as any).calls as Array<{ cmd: string }>).map((c) => c.cmd),
      );
      return cmds.includes('pick_files_cmd');
    }).toBe(true);
  });

  it('P1-22 & P2-19: deduplicates data-theme blocks and meets >= 4.5:1 WCAG AA contrast in Dark and Light modes', async () => {
    const stylesCss = readFileSync(resolve(ui, 'styles.css'), 'utf8');
    // Must not have conflicting duplicate html[data-theme="dark"] / html[data-theme="light"] blocks
    expect(stylesCss).not.toMatch(/html\[data-theme="dark"\]\s*\{/);
    expect(stylesCss).not.toMatch(/html\[data-theme="light"\]\s*\{/);
    // Must not hardcode light hexes on dark-sensitive rules
    expect(stylesCss).not.toMatch(/\.runner-warning-banner\s*\{[^}]*#92400E/i);
    expect(stylesCss).not.toMatch(/\.pill-run-live\.is-failed:hover\s*\{[^}]*#FEE2E2/i);

    await openDesktop({ colorScheme: 'dark' });

    for (const themeMode of ['dark', 'light'] as const) {
      const measurements = await page.evaluate((mode) => {
        document.documentElement.setAttribute('data-theme', mode);

        const canvasBg = getComputedStyle(document.documentElement).getPropertyValue('--canvas-bg').trim();
        const surfaceBg = getComputedStyle(document.documentElement).getPropertyValue('--surface-bg').trim();

        // Create real test elements matching Desktop classes above the fixed shell so :hover works
        const wrap = document.createElement('div');
        wrap.id = 'contrast-probe-wrap';
        wrap.style.position = 'fixed';
        wrap.style.inset = '0';
        wrap.style.zIndex = '99999';
        wrap.style.padding = '24px';
        wrap.style.background = 'var(--surface-bg)';
        wrap.innerHTML = `
          <div class="runner-warning-banner" id="probe-warn">Warning text</div>
          <div id="probe-subtle" style="color: var(--ink-subtle); background: var(--surface-bg);">Subtle text</div>
          <button type="button" class="pill pill-run-live is-failed" id="probe-pill">Failed run</button>
          <button type="button" class="btn btn-danger" id="probe-danger-btn">Remove</button>
        `;
        document.body.appendChild(wrap);

        const warnEl = document.getElementById('probe-warn')!;
        const subtleEl = document.getElementById('probe-subtle')!;
        const surfaceStyle = getComputedStyle(wrap);
        const warnStyle = getComputedStyle(warnEl);
        const subtleStyle = getComputedStyle(subtleEl);

        // Measure solid mobile danger button contrast
        const prevMobile = document.documentElement.dataset.mobile;
        document.documentElement.dataset.mobile = 'true';
        const dangerBtn = document.getElementById('probe-danger-btn')!;
        const solidDangerStyle = getComputedStyle(dangerBtn);
        const solidDanger = {
          color: solidDangerStyle.color,
          bg: solidDangerStyle.backgroundColor,
        };
        document.documentElement.dataset.mobile = prevMobile || 'false';

        return {
          canvasBg,
          surfaceBg,
          surfaceResolvedBg: surfaceStyle.backgroundColor,
          warn: { color: warnStyle.color, bg: warnStyle.backgroundColor },
          subtle: { color: subtleStyle.color, bg: subtleStyle.backgroundColor },
          solidDanger,
        };
      }, themeMode);

      expect(measurements.surfaceBg, `${themeMode} --surface-bg must be defined`).toBeTruthy();

      const surfaceRgb = compositeOver(parseCssColor(measurements.surfaceResolvedBg), [15, 23, 42]);

      const warnFg = compositeOver(parseCssColor(measurements.warn.color), surfaceRgb);
      const warnBg = compositeOver(parseCssColor(measurements.warn.bg), surfaceRgb);
      expect(
        contrastRatio(warnFg, warnBg),
        `${themeMode} .runner-warning-banner contrast`,
      ).toBeGreaterThanOrEqual(4.5);

      const subtleFg = compositeOver(parseCssColor(measurements.subtle.color), surfaceRgb);
      const subtleBg = compositeOver(parseCssColor(measurements.subtle.bg), surfaceRgb);
      expect(
        contrastRatio(subtleFg, subtleBg),
        `${themeMode} --ink-subtle on --surface-bg contrast`,
      ).toBeGreaterThanOrEqual(4.5);

      const solidDangerFg = compositeOver(parseCssColor(measurements.solidDanger.color), surfaceRgb);
      const solidDangerBg = compositeOver(parseCssColor(measurements.solidDanger.bg), surfaceRgb);
      expect(
        contrastRatio(solidDangerFg, solidDangerBg),
        `${themeMode} solid .btn-danger contrast`,
      ).toBeGreaterThanOrEqual(4.5);

      // Measure actual :hover on .pill-run-live.is-failed
      await page.locator('#probe-pill').hover();
      const pillHover = await page.evaluate(() => {
        const el = document.getElementById('probe-pill')!;
        const cs = getComputedStyle(el);
        return { color: cs.color, bg: cs.backgroundColor };
      });
      const pillFg = compositeOver(parseCssColor(pillHover.color), surfaceRgb);
      const pillBg = compositeOver(parseCssColor(pillHover.bg), surfaceRgb);
      expect(
        contrastRatio(pillFg, pillBg),
        `${themeMode} .pill-run-live.is-failed:hover contrast`,
      ).toBeGreaterThanOrEqual(4.5);

      await page.evaluate(() => document.getElementById('contrast-probe-wrap')?.remove());
    }
  });

  it('P1-24: Runtime Tools tab uses canonical tool profiles from escurel-explorer.js (no 10/21 drift)', async () => {
    const allToolNames = [
      ...KNOWLEDGE_PROFILE_TOOL_NAMES,
      'whoami',
      'list_runtimes',
      'usage_report',
    ];
    await openDesktop({
      on: `(cmd) => {
        if (cmd === 'get_runtime_details_cmd') {
          return {
            workspace: 'personal',
            data_dir: '/home/someone/.local/share/escurel',
            processes: [{ name: 'escurel-server', running: true }],
            storage: [],
            mcp_tools: ${JSON.stringify(allToolNames.map((name) => ({ name, description: 'desc ' + name, scope: 'agent' })))},
          };
        }
        return undefined;
      }`,
    });

    await page.locator('#status-badge').click();
    await page.locator('#rt-tab-mcp').click();

    await expect.poll(() => page.locator('[data-rt-tool-profile="personal"]').textContent()).toBe(
      `Personal (${PERSONAL_PROFILE_TOOL_NAMES.length})`,
    );
    await expect.poll(() => page.locator('[data-rt-tool-profile="knowledge"]').textContent()).toBe(
      `Knowledge (${KNOWLEDGE_PROFILE_TOOL_NAMES.length})`,
    );
    await expect.poll(() => page.locator('#rt-tools-tbody').textContent()).toContain('capture_event');
    await expect.poll(() => page.locator('#rt-tools-tbody').textContent()).toContain('dismiss_event');
    await expect.poll(() => page.locator('#rt-tools-tbody').textContent()).toContain('promote_draft');
  });

  it('P2-1: narrow Desktop viewport (720x800, data-mobile=false) hides phone chrome and opens collapsible sidebar drawer', async () => {
    await openDesktop({ viewport: { width: 720, height: 800 }, mobile: false });

    const stateCheck = await page.evaluate(() => {
      const mobileTopbar = document.querySelector('.mobile-topbar') as HTMLElement | null;
      const mobileBottom = document.querySelector('.mobile-bottom-nav') as HTMLElement | null;
      const topbar = document.querySelector('.topbar') as HTMLElement | null;
      return {
        dataMobile: document.documentElement.dataset.mobile,
        mobileTopbarDisplay: mobileTopbar ? getComputedStyle(mobileTopbar).display : 'missing',
        mobileBottomDisplay: mobileBottom ? getComputedStyle(mobileBottom).display : 'missing',
        topbarDisplay: topbar ? getComputedStyle(topbar).display : 'missing',
      };
    });
    expect(stateCheck.dataMobile).toBe('false');
    expect(stateCheck.mobileTopbarDisplay).toBe('none');
    expect(stateCheck.mobileBottomDisplay).toBe('none');
    expect(stateCheck.topbarDisplay).not.toBe('none');

    // Expand button must be visible in narrow Desktop viewport so user can open the sidebar drawer
    await expect.poll(() => page.locator('#topbar-sidebar-expand-btn').isVisible()).toBe(true);
    await page.locator('#topbar-sidebar-expand-btn').click();
    await expect.poll(() =>
      page.locator('#shell-app').evaluate((el) => el.classList.contains('sidebar-drawer-open')),
    ).toBe(true);

    // Navigating from the drawer switches views and closes the drawer
    await page.locator('#nav-settings').click();
    await expect.poll(() => page.locator('#view-settings').isVisible()).toBe(true);
    await expect.poll(() =>
      page.locator('#shell-app').evaluate((el) => el.classList.contains('sidebar-drawer-open')),
    ).toBe(false);
  });

  it('P2-2: probeLiveCounts matches inbox-panel unassigned grouped events + pending drafts without oscillation', async () => {
    await openDesktop({
      on: `(cmd, args) => {
        if (cmd === 'mcp_call_cmd') {
          const name = args?.params?.name;
          if (name === 'list_drafts') {
            return { structuredContent: { drafts: [{ draft_id: 'd1' }] } };
          }
          if (name === 'list_inbox') {
            return {
              structuredContent: {
                events: [
                  { event_id: 'e1', at: '2027-01-02T10:00:00Z', label_skill: 'note', provenance: { conversation: 'thread-1' } },
                  { event_id: 'e2', at: '2027-01-02T10:05:00Z', label_skill: 'note', provenance: { conversation: 'thread-1' } },
                  { event_id: 'e3', at: '2027-01-02T10:02:00Z', label_skill: 'note' },
                  { event_id: 'e4-assigned', at: '2027-01-02T09:00:00Z', label_skill: 'note', instance_page_id: 'markdown/instances/note/x.md' },
                  { event_id: 'e5-helper', at: '2027-01-02T09:05:00Z', label_skill: 'note', provenance: { triage_for_event_id: 'e1' } },
                ],
                has_more: false,
              },
            };
          }
          if (name === 'list_skills') return { structuredContent: { skills: [{ id: 'note', title: 'Note' }] } };
          if (name === 'list_instances') return { structuredContent: { instances: [] } };
        }
        return undefined;
      }`,
    });

    // 1 draft + 2 grouped unassigned captures (thread-1 counts as 1, e3 counts as 1; e4 assigned & e5 helper excluded) = 3
    await expect.poll(() => page.locator('#nav-inbox-badge').textContent()).toBe('3');
  });

  it('P2-11: suppresses View server log button in danger toasts on mobile shell and during onboarding wizard', async () => {
    // 1. Mobile shell: danger toast must NOT show "View server log"
    await openDesktop({
      mobile: true,
      running: false,
      on: `(cmd) => {
        if (cmd === 'set_active_target_cmd') return Promise.reject(new Error('network error'));
        return undefined;
      }`,
    });
    await page.evaluate(() => {
      window.dispatchEvent(new CustomEvent('escurel://share-error', { detail: 'Could not read shared item.' }));
    });
    await expect.poll(() => page.locator('#toast-slot .toast').count()).toBeGreaterThan(0);
    expect(await page.locator('#toast-slot').getByRole('button', { name: 'View server log' }).count()).toBe(0);
    await page.close();

    // 2. Onboarding wizard: danger toast must NOT show "View server log"
    await openDesktop({
      initialized: false,
      running: false,
      on: `(cmd) => {
        if (cmd === 'pick_folder_cmd') return Promise.reject(new Error('dialog failed'));
        return undefined;
      }`,
    });
    await page.locator('#wizard-pick-folder-btn').click();
    await expect.poll(() => page.locator('#ob-toast-slot .toast-danger').count()).toBeGreaterThan(0);
    expect(await page.locator('#ob-toast-slot').getByRole('button', { name: 'View server log' }).count()).toBe(0);
    expect(await page.locator('#toast-slot').getByRole('button', { name: 'View server log' }).count()).toBe(0);
  });

  it('P2-23: shared openModal/closeModal enforces inert, Tab focus trap, Escape close, and opener focus restoration across modals', async () => {
    await openDesktop();

    // 1. Add Knowledge Base modal (#modal-add-ws)
    await page.locator('#sidebar-add-ws-btn').focus();
    await page.locator('#sidebar-add-ws-btn').click();
    await page.locator('#modal-add-ws:not(.hidden)').waitFor();
    expect(await page.locator('#shell-app').evaluate((el) => (el as HTMLElement).inert)).toBe(true);

    // Tab wrap test inside #modal-add-ws
    await page.locator('#add-ws-submit-btn').focus();
    await page.keyboard.press('Tab');
    expect(
      await page.evaluate(() => document.getElementById('modal-add-ws')?.contains(document.activeElement)),
    ).toBe(true);
    expect(await page.evaluate(() => document.activeElement?.id)).toBe('add-ws-close-btn');

    // Shift+Tab wrap backwards
    await page.keyboard.press('Shift+Tab');
    expect(await page.evaluate(() => document.activeElement?.id)).toBe('add-ws-submit-btn');

    // Escape closes, clears inert, restores focus to #sidebar-add-ws-btn
    await page.keyboard.press('Escape');
    await page.locator('#modal-add-ws.hidden').waitFor({ state: 'attached' });
    expect(await page.locator('#shell-app').evaluate((el) => (el as HTMLElement).inert)).toBe(false);
    expect(await page.evaluate(() => document.activeElement?.id)).toBe('sidebar-add-ws-btn');

    // 2. Configure Sync modal (#modal-sync-config)
    await page.locator('#overview-sync-configure-btn').focus();
    await page.locator('#overview-sync-configure-btn').click();
    await page.locator('#modal-sync-config:not(.hidden)').waitFor();
    expect(await page.locator('#shell-app').evaluate((el) => (el as HTMLElement).inert)).toBe(true);
    await page.keyboard.press('Escape');
    await page.locator('#modal-sync-config.hidden').waitFor({ state: 'attached' });
    expect(await page.locator('#shell-app').evaluate((el) => (el as HTMLElement).inert)).toBe(false);
    expect(await page.evaluate(() => document.activeElement?.id)).toBe('overview-sync-configure-btn');

    // 3. Quick Capture modal (#modal-quick-capture) via Desktop Ctrl+Shift+N shortcut
    await page.locator('#nav-overview').focus();
    await page.keyboard.press('Control+Shift+N');
    await page.locator('#modal-quick-capture:not(.hidden)').waitFor();
    expect(await page.locator('#shell-app').evaluate((el) => (el as HTMLElement).inert)).toBe(true);
    await page.locator('#qc-submit-btn').focus();
    await page.keyboard.press('Tab');
    expect(
      await page.evaluate(() => document.getElementById('modal-quick-capture')?.contains(document.activeElement)),
    ).toBe(true);
    await page.keyboard.press('Escape');
    await page.locator('#modal-quick-capture.hidden').waitFor({ state: 'attached' });
    expect(await page.locator('#shell-app').evaluate((el) => (el as HTMLElement).inert)).toBe(false);
    expect(await page.evaluate(() => document.activeElement?.id)).toBe('nav-overview');

    await page.close();

    // 4 & 5. Mobile Settings & Mobile Pair Sheet modals
    await openDesktop({ mobile: true, running: false });
    await page.locator('#mobile-settings-open-btn').focus();
    await page.locator('#mobile-settings-open-btn').click();
    await page.locator('#modal-mobile-settings:not(.hidden)').waitFor();
    expect(await page.locator('#shell-app').evaluate((el) => (el as HTMLElement).inert)).toBe(true);

    // Tab focus trap inside Mobile Settings Sheet
    await page.locator('#mobile-signout-btn').focus();
    await page.keyboard.press('Tab');
    expect(
      await page.evaluate(() => document.getElementById('modal-mobile-settings')?.contains(document.activeElement)),
    ).toBe(true);

    // Open Mobile Pair Sheet from Mobile Settings
    await page.locator('#mobile-pair-open-btn').click();
    await page.locator('#modal-mobile-pair:not(.hidden)').waitFor();
    expect(await page.locator('#shell-app').evaluate((el) => (el as HTMLElement).inert)).toBe(true);
    await page.keyboard.press('Escape');
    await page.locator('#modal-mobile-pair.hidden').waitFor({ state: 'attached' });
    expect(await page.locator('#shell-app').evaluate((el) => (el as HTMLElement).inert)).toBe(false);
    expect(await page.evaluate(() => document.activeElement?.id)).toBe('mobile-settings-open-btn');
  });

  it('P2-14, P2-15, P2-17, P2-18 & P3-2: pairing copy, humanized errors, ARIA radio, confirm guards, Desktop QC skills, receipt title & clean copy', async () => {
    const html = readFileSync(resolve(ui, 'index.html'), 'utf8');
    const modDir = resolve(ui, 'modules');
    const uiFiles = [
      resolve(ui, 'app.js'),
      ...(existsSync(modDir)
        ? readdirSync(modDir)
            .filter((f) => f.endsWith('.js'))
            .sort()
            .map((f) => resolve(modDir, f))
        : []),
    ];
    const appJs = uiFiles.map((p) => readFileSync(p, 'utf8')).join('\n');

    // P2-14: Pairing instructions & modern v=3 placeholder
    expect(html).toContain('Pair a computer');
    expect(html).not.toContain('Pair Desktop');
    expect(html).not.toContain('escurel-pair://v2');

    // P2-15: No crypto/filesystem jargon leaks in index.html
    expect(html).not.toContain('0600');
    expect(html).not.toContain('BM25');
    expect(html).not.toContain('DuckDB');
    expect(html).not.toContain('loopback daemon');
    expect(html).not.toContain('Read strictly inside Rust');
    expect(html).not.toContain('hashed companion tokens');

    // P3-2: Friendly starter pack labels, no "Try asking Claude", no dead escurel://live-update listener
    expect(html).not.toContain('Try asking Claude');
    expect(html).not.toMatch(/<div class="choice-card-title">personal-kb<\/div>/);
    expect(html).not.toMatch(/<div class="choice-card-title">project-memory<\/div>/);
    expect(appJs).not.toContain('escurel://live-update');

    await openDesktop({
      on: `(cmd) => {
        if (cmd === 'test_proxy_connection_cmd') {
          return Promise.reject(new Error('reqwest::Error: error sending request for url (https://gateway.escurel.io): ECONNREFUSED 127.0.0.1:8080'));
        }
        return undefined;
      }`,
    });

    // P2-18: Desktop Quick Capture populates #qc-skill-options from Desktop's loaded skills & receipt title is "Captured"
    await page.keyboard.press('Control+Shift+N');
    await page.locator('#modal-quick-capture:not(.hidden)').waitFor();
    await expect.poll(async () => {
      return page.locator('#qc-skill-options option').evaluateAll((els) =>
        els.map((el) => (el as HTMLOptionElement).value),
      );
    }).toEqual(expect.arrayContaining(['note', 'decision']));

    await page.locator('#qc-body').fill('Quick desktop note');
    await page.locator('#qc-submit-btn').click();
    await expect.poll(() => page.locator('#qc-receipt-title').textContent()).toBe('Captured');
    await page.keyboard.press('Escape');

    // Navigate to Settings for P2-17 & P2-15 runtime checks
    await page.locator('#nav-settings').click();

    // P2-17: #net-proxy-mode-seg buttons have role="radio"
    const proxyRoles = await page.locator('#net-proxy-mode-seg button').evaluateAll((els) =>
      els.map((el) => el.getAttribute('role')),
    );
    expect(proxyRoles).toEqual(['radio', 'radio', 'radio']);

    // P2-15: Proxy test error is humanized (no raw reqwest::Error / ECONNREFUSED dump)
    await page.locator('#net-proxy-test-btn').click();
    await expect.poll(() => page.locator('#net-proxy-test-detail').textContent()).not.toContain('reqwest::Error');
    await expect.poll(() => page.locator('#net-proxy-test-detail').textContent()).not.toContain('ECONNREFUSED');

    // P2-17: Remote Gateway Remove requires confirmation before calling clear_remote_gateway_cmd
    await page.evaluate(() => { (window as any).calls = []; });
    await page.locator('#remote-gateways-list').getByRole('button', { name: 'Remove' }).click();
    expect(
      await page.evaluate(() =>
        ((window as any).calls as Array<{ cmd: string }>).some((c) => c.cmd === 'clear_remote_gateway_cmd'),
      ),
    ).toBe(false);
    await page.locator('#remote-gateways-list').getByRole('button', { name: /Remove Gateway|Confirm/i }).click();
    await expect.poll(() =>
      page.evaluate(() =>
        ((window as any).calls as Array<{ cmd: string }>).some((c) => c.cmd === 'clear_remote_gateway_cmd'),
      ),
    ).toBe(true);

    // P2-17: Mobile Revoke requires confirmation and shows friendly device name instead of raw device ID
    await page.evaluate(() => { (window as any).calls = []; });
    await page.locator('#mobile-devices-list').getByRole('button', { name: 'Revoke' }).click();
    expect(
      await page.evaluate(() =>
        ((window as any).calls as Array<{ cmd: string }>).some((c) => c.cmd === 'mobile_unpair_cmd'),
      ),
    ).toBe(false);
    await page.locator('#mobile-devices-list').getByRole('button', { name: /Revoke Device|Confirm/i }).click();
    await expect.poll(() =>
      page.evaluate(() =>
        ((window as any).calls as Array<{ cmd: string }>).some((c) => c.cmd === 'mobile_unpair_cmd'),
      ),
    ).toBe(true);
    const feedbackText = await page.locator('#mobile-pair-feedback').textContent();
    expect(feedbackText).toContain('Pixel 9');
    expect(feedbackText).not.toContain('mob_9f2a77cc12');
  });
});
