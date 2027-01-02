/**
 * Red/Green Playwright-backed unit tests for Escurel Desktop per-KB Sync
 * Configuration, Device-Code OAuth, Preflight Review, Blocking Migration
 * Overlay (UI + external CLI maintenance lock), Recovery Banner, Backups &
 * Health Sync Health Card, and live `escurel:sync` push refresh.
 */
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
const DATA = '/home/someone/.local/share/escurel';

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
  platformOs?: string;
  defaultRoot?: string | null;
  syncHealth?: Record<string, unknown> | null;
  workspaceOverrides?: Record<string, unknown>;
  maintenanceLock?: Record<string, unknown> | null;
  pendingMigration?: Record<string, unknown> | null;
  detectedFolders?: Array<{ provider: string; label: string; path: string }>;
  on?: string;
}

async function openDesktop({
  platformOs = 'macos',
  defaultRoot = null,
  syncHealth = null,
  workspaceOverrides = {},
  maintenanceLock = null,
  pendingMigration = null,
  detectedFolders = [
    { provider: 'icloud', label: 'iCloud Drive', path: '/Users/jr/Library/Mobile Documents/com~apple~CloudDocs' },
    { provider: 'onedrive', label: 'OneDrive', path: '/Users/jr/OneDrive' },
  ],
  on = '() => undefined',
}: OpenOpts = {}): Promise<void> {
  page = await browser.newPage({ viewport: { width: 1120, height: 760 } });
  await page.addInitScript(
    ({ platformOs, defaultRoot, syncHealth, workspaceOverrides, maintenanceLock, pendingMigration, detectedFolders, on, DATA }) => {
      const w = window as any;
      const override = (0, eval)(on);
      w.calls = [];
      w.syncHealth = syncHealth;
      w.workspaceOverrides = workspaceOverrides;
      w.maintenanceLock = maintenanceLock;
      w.pendingMigration = pendingMigration;
      w.__tauriListeners = new Map<string, Array<(ev: { event: string; payload: unknown }) => void>>();
      w.__emitTauriEvent = (event: string, payload: unknown) => {
        const list = w.__tauriListeners.get(event) ?? [];
        for (const cb of list) cb({ event, payload });
      };
      const invoke = async (cmd: string, args: any) => {
        w.calls.push({ cmd, args });
        const custom = await override(cmd, args);
        if (custom !== undefined) return custom;
        switch (cmd) {
          case 'get_snapshot': {
            const ws = {
              name: 'personal',
              is_default: true,
              sync_path: '/Users/jr/Escurel/personal',
              sync_kind: 'local',
              pack: 'personal-kb',
              db_exists: true,
              ready: true,
              retrieval_mode: 'fts_only',
              sync_conflict_count: (w.syncHealth?.conflict_count as number) ?? 0,
              sync_conflict_paths: (w.syncHealth?.conflicts ?? []).map((c: any) => c.path),
              sync_health: w.syncHealth,
              pending_migration: w.pendingMigration,
              ...w.workspaceOverrides,
            };
            return {
              app_version: '1.0.0',
              platform_os: platformOs,
              binary_path: '/usr/local/bin/escurel',
              detected_folders: detectedFolders,
              detected_clients: [],
              detected_env_keys: [],
              detected_harnesses: [],
              content_counts: { skills: 4, instances: 18 },
              data_dir: DATA,
              default_root: defaultRoot ?? '/Users/jr/Escurel',
              autostart_enabled: false,
              remote_gateways: [],
              active_target: 'local',
              sync_health: w.syncHealth,
              maintenance_lock: w.maintenanceLock,
              pending_migration: w.pendingMigration,
              error: null,
              status: {
                state: 'running',
                running: true,
                stale_lock: false,
                listen_url: 'http://127.0.0.1:18420',
                pid: 4201,
                active_workspace: 'personal',
                retrieval_mode: 'fts_only',
                sync_conflict_count: (w.syncHealth?.conflict_count as number) ?? 0,
                sync_conflict_paths: (w.syncHealth?.conflicts ?? []).map((c: any) => c.path),
                embedding_provider: 'zero',
                version: '1.0.0',
                config_path: `${DATA}/config.toml`,
                data_dir: DATA,
                config_exists: true,
                initialized: true,
                workspaces: [ws],
                runner: null,
              },
            };
          }
          case 'get_sync_status_cmd':
            return {
              workspace: args?.workspace || 'personal',
              daemon_running: true,
              sync_health: w.syncHealth || {
                kind: 'local',
                state: 'local_only',
                syncing: false,
                stale: false,
                synced_count: 18,
                conflict_count: 0,
                error_count: 0,
                conflicts: [],
                errors: [],
                notices: [],
              },
              maintenance_lock: w.maintenanceLock,
              pending_migration: w.pendingMigration,
              config: {
                kind: w.syncHealth?.kind || 'local',
                path: w.workspaceOverrides?.sync_path ?? null,
                folder: w.workspaceOverrides?.sync_folder ?? null,
                folder_id: w.workspaceOverrides?.sync_folder_id ?? null,
                client_id: w.workspaceOverrides?.sync_client_id ?? null,
                device_name: w.workspaceOverrides?.sync_device_name ?? 'MacBook-Air',
                sync_secs: w.workspaceOverrides?.sync_secs ?? 30,
              },
              oauth: null,
            };
          case 'mcp_call_cmd':
            return { content: [{ type: 'text', text: '{}' }], structuredContent: {} };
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
    },
    { platformOs, defaultRoot, syncHealth, workspaceOverrides, maintenanceLock, pendingMigration, detectedFolders, on, DATA },
  );
  await page.goto(`http://127.0.0.1:${(server.address() as AddressInfo).port}/`);
  await page.waitForSelector('#shell-app:not(.hidden)');
}

describe('Escurel Desktop Per-KB Sync UI', { timeout: 30_000 }, () => {
  it('renders live Overview sync pill and hairline Sync row for Local, Healthy Cloud, Conflicts, Auth Required, and Missing Folder', async () => {
    // 1. Local only
    await openDesktop({
      syncHealth: {
        kind: 'local',
        state: 'local_only',
        syncing: false,
        stale: false,
        synced_count: 18,
        conflict_count: 0,
        error_count: 0,
        conflicts: [],
        errors: [],
        notices: [],
      },
    });
    expect((await page.locator('#overview-sync-pill').textContent())?.trim()).toBe('Local');
    expect(await page.locator('#overview-sync-strip').isVisible()).toBe(true);
    expect(await page.locator('#overview-sync-now-btn').isVisible()).toBe(false);
    expect(await page.locator('#overview-sync-configure-btn').isVisible()).toBe(true);

    // 2. Healthy OneDrive + Sync Now action
    await page.close();
    await openDesktop({
      workspaceOverrides: {
        sync_kind: 'onedrive',
        sync_path: null,
        sync_folder: 'Escurel/personal',
        sync_device_name: 'MacBook-Air',
      },
      syncHealth: {
        kind: 'onedrive',
        state: 'healthy',
        target: 'Escurel/personal',
        device_name: 'MacBook-Air',
        sync_secs: 30,
        syncing: false,
        last_sync_at: new Date(Date.now() - 120_000).toISOString(),
        stale: false,
        auth_state: 'ok',
        synced_count: 42,
        conflict_count: 0,
        error_count: 0,
        conflicts: [],
        errors: [],
        notices: [],
      },
      on: `(cmd) => cmd === 'trigger_sync_now_cmd' ? {
        workspace: 'personal',
        triggered: true,
        completed: true,
        timed_out: false,
        duration_ms: 48,
        sync_health: {
          kind: 'onedrive',
          state: 'healthy',
          target: 'Escurel/personal',
          syncing: false,
          last_sync_at: new Date().toISOString(),
          stale: false,
          auth_state: 'ok',
          synced_count: 43,
          conflict_count: 0,
          error_count: 0,
          conflicts: [],
          errors: [],
          notices: [],
        },
      } : undefined`,
    });
    const pillText = (await page.locator('#overview-sync-pill').textContent())?.trim() ?? '';
    expect(pillText).toContain('OneDrive');
    expect(pillText).toContain('Synced');
    expect(await page.locator('#overview-sync-now-btn').isVisible()).toBe(true);
    await page.locator('#overview-sync-now-btn').click();
    await expect
      .poll(() => page.evaluate(() => (window as any).calls.some((c: any) => c.cmd === 'trigger_sync_now_cmd')))
      .toBe(true);
    await expect.poll(() => page.locator('#overview-sync-summary').textContent()).toContain('43');

    // 3. Auth required
    await page.close();
    await openDesktop({
      workspaceOverrides: { sync_kind: 'onedrive', sync_path: null, sync_folder: 'Escurel/personal' },
      syncHealth: {
        kind: 'onedrive',
        state: 'auth_required',
        target: 'Escurel/personal',
        auth_state: 'expired',
        syncing: false,
        stale: false,
        synced_count: 42,
        conflict_count: 0,
        error_count: 1,
        conflicts: [],
        errors: [{ path: 'oauth', message: 'Token expired (401)', at: '2026-12-26T06:00:00Z' }],
        notices: ['peer_auth_required'],
      },
    });
    expect((await page.locator('#overview-sync-pill').textContent())?.trim()).toContain('Sign in required');

    // 4. Folder missing
    await page.close();
    await openDesktop({
      workspaceOverrides: {
        sync_kind: 'local_folder',
        sync_path: '/Volumes/MissingDrive/Escurel/personal',
      },
      syncHealth: {
        kind: 'local_folder',
        state: 'error',
        target: '/Volumes/MissingDrive/Escurel/personal',
        syncing: false,
        stale: false,
        synced_count: 12,
        conflict_count: 0,
        error_count: 1,
        conflicts: [],
        errors: [{ path: 'watcher', message: 'Sync folder is missing or unmounted', at: '2026-12-26T06:00:00Z' }],
        notices: ['watch_degraded'],
      },
    });
    expect((await page.locator('#overview-sync-pill').textContent())?.trim()).toContain('Folder missing');
  });

  it('walks through Configure Sync sheet: 4 backends, progressive disclosure, device-code OAuth, preflight review, and blocking migration overlay', async () => {
    await openDesktop({
      on: `(cmd, args) => {
        const w = window;
        if (cmd === 'pick_folder_cmd') return '/Users/jr/Dropbox/Escurel/personal';
        if (cmd === 'sync_login_start_cmd') return { started: true, provider: args.provider, workspace: args.workspace };
        if (cmd === 'sync_login_cancel_cmd') return true;
        if (cmd === 'open_external_url_cmd') return null;
        if (cmd === 'preview_sync_migration_cmd') {
          return {
            status: 'dry_run',
            workspace: 'personal',
            from: { kind: 'local', target: 'Local only' },
            to: { kind: args.kind, target: args.folder || args.path || 'Escurel/personal', client_id: args.clientId ?? args.client_id },
            no_op: false,
            source_policy: args.sourcePolicy ?? args.source_policy ?? 'keep',
            conflict_policy: args.conflictPolicy ?? args.conflict_policy ?? 'keep_both',
            auth_required: false,
            will_stop_daemon: true,
            will_stop_runner: false,
            will_create_backup: true,
            will_final_pull: false,
            files_total: 12,
            canonical_files: 10,
            data_files: 1,
            user_files: 1,
            bytes_total: 45678,
            collisions: [],
            collision_count: 0,
            warnings: [],
            safety_note: 'Automatic backup created; old files kept.',
          };
        }
        if (cmd === 'migrate_sync_cmd') {
          return new Promise((resolve) => {
            w.__finishMigration = (result) => resolve(result);
          });
        }
        return undefined;
      }`,
    });

    // Open Configure Sync modal from Overview
    await page.locator('#overview-sync-configure-btn').click();
    await page.locator('#modal-sync-config:not(.hidden)').waitFor();

    // 4-option backend picker
    for (const kind of ['local', 'local_folder', 'onedrive', 'gdrive']) {
      expect(await page.locator(`#sync-backend-picker [data-sync-kind="${kind}"]`).isVisible()).toBe(true);
    }

    // Progressive disclosure: Synced Folder
    await page.locator('#sync-backend-picker [data-sync-kind="local_folder"]').click();
    expect(await page.locator('#sync-panel-local-folder').isVisible()).toBe(true);
    expect(await page.locator('#sync-panel-cloud').isVisible()).toBe(false);
    expect(await page.locator('#sync-source-move-toggle').isChecked()).toBe(false);
    await page.locator('#sync-choose-folder-btn').click();
    await expect.poll(() => page.locator('#sync-folder-path-input').inputValue()).toBe('/Users/jr/Dropbox/Escurel/personal');

    // Progressive disclosure: OneDrive + collapsed Advanced OAuth disclosure + device-code OAuth
    await page.locator('#sync-backend-picker [data-sync-kind="onedrive"]').click();
    expect(await page.locator('#sync-panel-cloud').isVisible()).toBe(true);
    expect(await page.locator('#sync-panel-local-folder').isVisible()).toBe(false);
    expect(await page.locator('#sync-remote-folder-input').inputValue()).toBe('Escurel/personal');
    expect(await page.locator('#sync-oauth-advanced').evaluate((el) => (el as HTMLDetailsElement).open)).toBe(false);
    await page.locator('#sync-oauth-advanced > summary').click();
    expect(await page.locator('#sync-oauth-hint').isVisible()).toBe(true);
    await page.locator('#sync-client-id-input').fill('azure-client-001');

    // Start device-code flow
    await page.locator('#sync-oauth-start-btn').click();
    await expect
      .poll(() => page.evaluate(() => (window as any).calls.some((c: any) => c.cmd === 'sync_login_start_cmd')))
      .toBe(true);

    // Emit device_code event — code card appears live without blocking window
    await page.evaluate(() => {
      (window as any).__emitTauriEvent('escurel://sync-login-event', {
        event: 'device_code',
        provider: 'onedrive',
        workspace: 'personal',
        verification_uri: 'https://microsoft.com/devicelogin',
        user_code: 'WXYZ-9876',
        expires_in: 900,
        interval: 5,
      });
    });
    await expect.poll(() => page.locator('#sync-device-code-value').textContent()).toBe('WXYZ-9876');

    // Open Verification Page invokes open_external_url_cmd
    await page.locator('#sync-device-open-btn').click();
    await expect
      .poll(() =>
        page.evaluate(() =>
          (window as any).calls.some(
            (c: any) => c.cmd === 'open_external_url_cmd' && c.args?.url === 'https://microsoft.com/devicelogin',
          ),
        ),
      )
      .toBe(true);

    // Cancel invokes sync_login_cancel_cmd
    await page.locator('#sync-device-cancel-btn').click();
    await expect
      .poll(() => page.evaluate(() => (window as any).calls.some((c: any) => c.cmd === 'sync_login_cancel_cmd')))
      .toBe(true);

    // Re-start and complete authentication
    await page.locator('#sync-oauth-start-btn').click();
    await page.evaluate(() => {
      (window as any).__emitTauriEvent('escurel://sync-login-event', {
        event: 'authenticated',
        provider: 'onedrive',
        workspace: 'personal',
        token_path: '/data/oauth/personal-onedrive.json',
        folder: 'Escurel/personal',
        client_id: 'azure-client-001',
        config_updated: false,
      });
    });
    await expect.poll(() => page.locator('#sync-auth-status-text').textContent()).toContain('Signed in');

    // Mandatory Preflight Review step
    await page.locator('#sync-review-btn').click();
    await page.locator('#sync-stage-review:not(.hidden)').waitFor();
    const reviewText = (await page.locator('#sync-review-summary').textContent()) ?? '';
    expect(reviewText).toContain('From');
    expect(reviewText).toContain('To');
    expect(reviewText).toContain('12 files');
    expect(reviewText).toContain('Automatic backup created; old files kept');

    // Click Migrate & Restart -> Blocking Migration Overlay activates & blocks #shell-app
    await page.locator('#sync-migrate-confirm-btn').click();
    await page.locator('#modal-sync-migration:not(.hidden)').waitFor();
    expect(await page.locator('#shell-app').evaluate((el) => (el as HTMLElement).inert)).toBe(true);

    // Stream live progress NDJSON events
    await page.evaluate(() => {
      const emit = (window as any).__emitTauriEvent;
      emit('escurel://sync-migration-progress', {
        event: 'step',
        step: 'stopping_services',
        label: 'Stopping services',
        status: 'completed',
      });
      emit('escurel://sync-migration-progress', {
        event: 'step',
        step: 'creating_backup',
        label: 'Creating backup',
        status: 'completed',
      });
      emit('escurel://sync-migration-progress', {
        event: 'step',
        step: 'copying_files',
        label: 'Copying files',
        status: 'in_progress',
        files_copied: 4,
        files_total: 10,
        bytes_copied: 16384,
        bytes_total: 45678,
      });
    });
    await expect.poll(() => page.locator('#sync-migration-steps').textContent()).toContain('4/10 files');

    // Finish migration
    await page.evaluate(() => {
      const emit = (window as any).__emitTauriEvent;
      emit('escurel://sync-migration-progress', {
        event: 'completed',
        workspace: 'personal',
        backup_archive: '/data/backups/pre-sync-migrate-personal.tar.gz',
        files_copied: 10,
        bytes_copied: 45678,
        restarted_server: true,
        restarted_runner: false,
      });
      (window as any).__finishMigration({
        event: 'completed',
        workspace: 'personal',
        backup_archive: '/data/backups/pre-sync-migrate-personal.tar.gz',
        files_copied: 10,
        bytes_copied: 45678,
        restarted_server: true,
        restarted_runner: false,
      });
    });
    await page.locator('#modal-sync-migration.hidden').waitFor({ state: 'attached' });
    expect(await page.locator('#shell-app').evaluate((el) => (el as HTMLElement).inert)).toBe(false);
  });

  it('activates Blocking Migration Overlay on external CLI maintenance://sync-migrate lock and clears automatically', async () => {
    await openDesktop({
      maintenanceLock: {
        active: true,
        purpose: 'sync-migrate',
        pid: 8841,
        url: 'maintenance://sync-migrate',
        workspaces: ['personal'],
        started_at: '2026-12-26T06:10:00Z',
      },
    });
    await page.locator('#modal-sync-migration:not(.hidden)').waitFor();
    expect(await page.locator('#sync-migration-subtitle').textContent()).toContain('8841');
    expect(await page.locator('#shell-app').evaluate((el) => (el as HTMLElement).inert)).toBe(true);

    // Clear lock and trigger refresh -> overlay disappears and shell becomes interactive again
    await page.evaluate(() => {
      (window as any).maintenanceLock = null;
      (window as any).__emitTauriEvent('escurel://status-updated', null);
    });
    await page.locator('#modal-sync-migration.hidden').waitFor({ state: 'attached' });
    expect(await page.locator('#shell-app').evaluate((el) => (el as HTMLElement).inert)).toBe(false);
  });

  it('renders Recovery Banner for unfinished migration journal and invokes Resume / Roll Back commands', async () => {
    await openDesktop({
      pendingMigration: {
        version: 1,
        workspace: 'personal',
        phase: 'copying_files',
        backup_archive: '/data/backups/pre-sync-migrate-personal.tar.gz',
        files_total: 10,
        files_copied: 4,
        last_error: 'disk full while copying',
      },
      on: `(cmd, args) => {
        if (cmd === 'recover_sync_migration_cmd') {
          window.pendingMigration = null;
          return {
            status: 'recovered',
            mode: args.mode,
            workspace: args.workspace,
            from_phase: 'copying_files',
            restarted_server: true,
          };
        }
        return undefined;
      }`,
    });

    await page.locator('#sync-recovery-banner:not(.hidden)').waitFor();
    const text = (await page.locator('#sync-recovery-banner').textContent()) ?? '';
    expect(text).toContain('personal');
    expect(text).toContain('disk full while copying');
    expect(await page.locator('#sync-recover-resume-btn').isVisible()).toBe(true);
    expect(await page.locator('#sync-recover-rollback-btn').isVisible()).toBe(true);

    await page.locator('#sync-recover-rollback-btn').click();
    await expect
      .poll(() =>
        page.evaluate(() =>
          (window as any).calls.find((c: any) => c.cmd === 'recover_sync_migration_cmd')?.args,
        ),
      )
      .toEqual({ workspace: 'personal', mode: 'rollback' });
    await page.locator('#sync-recovery-banner.hidden').waitFor({ state: 'attached' });
  });

  it('renders Backups & Health Sync Health card with conflicts (Open/Reveal), error remediation, and live escurel:sync push updates', async () => {
    await openDesktop({
      workspaceOverrides: {
        sync_kind: 'onedrive',
        sync_path: null,
        sync_folder: 'Escurel/personal',
      },
      syncHealth: {
        kind: 'onedrive',
        state: 'degraded',
        target: 'Escurel/personal',
        device_name: 'MacBook-Air',
        sync_secs: 30,
        syncing: false,
        last_sync_at: new Date(Date.now() - 180_000).toISOString(),
        stale: false,
        auth_state: 'ok',
        synced_count: 37,
        conflict_count: 1,
        error_count: 1,
        conflicts: [
          {
            path: 'markdown/instances/note/roadmap.conflict-mac-123.md',
            base_path: 'markdown/instances/note/roadmap.md',
            kind: 'escurel_conflict',
            page_id: 'markdown/instances/note/roadmap.conflict-mac-123.md',
            detected_at: '2026-12-26T05:55:00Z',
          },
        ],
        errors: [
          {
            path: 'pull',
            message: 'Temporary rate limit from Microsoft Graph',
            at: '2026-12-26T05:56:00Z',
          },
        ],
        notices: ['peer_conflicts', 'peer_sync_errors'],
        remediation: 'Review conflict copies or retry sync.',
      },
    });

    await page.locator('#nav-health').click();
    await page.locator('#health-sync-card').waitFor({ state: 'visible' });
    expect((await page.locator('#health-sync-card').textContent()) ?? '').toContain('Escurel/personal');
    expect((await page.locator('#health-sync-conflicts').textContent()) ?? '').toContain('roadmap.conflict-mac-123.md');
    expect((await page.locator('#health-sync-errors').textContent()) ?? '').toContain('Temporary rate limit');

    // Reveal conflict calls reveal_path_cmd
    await page.locator('#health-sync-conflicts button', { hasText: 'Reveal' }).first().click();
    await expect
      .poll(() => page.evaluate(() => (window as any).calls.some((c: any) => c.cmd === 'reveal_path_cmd')))
      .toBe(true);

    // Open conflict navigates cleanly to Explore
    await page.locator('#health-sync-conflicts button', { hasText: 'Open' }).first().click();
    await expect.poll(() => page.locator('#view-explore').evaluate((el) => !el.classList.contains('hidden'))).toBe(true);
    await page.locator('#nav-health').click();
    await page.locator('#health-sync-card').waitFor({ state: 'visible' });

    // Auth-required and missing-folder remediation actions
    await page.evaluate(() => {
      (window as any).syncHealth = {
        kind: 'onedrive',
        state: 'auth_required',
        target: 'Escurel/personal',
        auth_state: 'expired',
        syncing: false,
        stale: false,
        synced_count: 37,
        conflict_count: 0,
        error_count: 1,
        conflicts: [],
        errors: [{ path: 'oauth', message: 'Refresh token revoked', at: '2026-12-26T05:57:00Z' }],
        notices: ['peer_auth_required'],
      };
      (window as any).__emitTauriEvent('escurel://push-event', {
        kind: 'event',
        event_kind: 'system',
        label_skill: 'escurel:sync',
        title: 'Sync auth_required',
        status: 'auth_required',
        workspace: 'personal',
      });
    });
    await expect.poll(() => page.locator('#health-sync-errors').textContent()).toContain('Sign in again');
    await page.locator('#health-sync-errors button', { hasText: 'Sign in again' }).click();
    await page.locator('#modal-sync-config:not(.hidden)').waitFor();
    await page.locator('#sync-config-close-btn').click();

    // Live escurel:sync push event updates Sync Health card to healthy without polling
    await page.evaluate(() => {
      (window as any).syncHealth = {
        kind: 'onedrive',
        state: 'healthy',
        target: 'Escurel/personal',
        device_name: 'MacBook-Air',
        sync_secs: 30,
        syncing: false,
        last_sync_at: new Date().toISOString(),
        stale: false,
        auth_state: 'ok',
        synced_count: 38,
        conflict_count: 0,
        error_count: 0,
        conflicts: [],
        errors: [],
        notices: [],
      };
      (window as any).__emitTauriEvent('escurel://push-event', {
        kind: 'event',
        event_kind: 'system',
        label_skill: 'escurel:sync',
        title: 'Sync healthy',
        status: 'healthy',
        workspace: 'personal',
      });
    });

    await expect.poll(() => page.locator('#health-sync-pill').textContent()).toContain('Synced');
    await expect
      .poll(() => page.locator('#health-sync-conflicts').evaluate((el) => el.classList.contains('hidden')))
      .toBe(true);

    // Fresh get_snapshot status-updated overwrites cached sync_health (missing folder -> Choose Folder…)
    await page.evaluate(() => {
      (window as any).workspaceOverrides = {
        sync_kind: 'local_folder',
        sync_path: '/Volumes/OfflineDrive/Escurel/personal',
      };
      (window as any).syncHealth = {
        kind: 'local_folder',
        state: 'error',
        target: '/Volumes/OfflineDrive/Escurel/personal',
        syncing: false,
        stale: false,
        synced_count: 12,
        conflict_count: 0,
        error_count: 1,
        conflicts: [],
        errors: [{ path: 'watcher', message: 'Sync folder is missing or unmounted', at: '2026-12-26T06:00:00Z' }],
        notices: ['watch_degraded'],
      };
      (window as any).__emitTauriEvent('escurel://status-updated', null);
    });
    await expect.poll(() => page.locator('#health-sync-pill').textContent()).toContain('Folder missing');
    await expect.poll(() => page.locator('#health-sync-errors').textContent()).toContain('Choose Folder…');
  });

  it('links + Add Knowledge Base modal cleanly into Configure Sync sheet when requested', async () => {
    await openDesktop({
      on: `(cmd, args) => {
        if (cmd === 'run_workspace_add_cmd') {
          return { status: 'created', workspace: args.name };
        }
        return undefined;
      }`,
    });

    await page.locator('#sidebar-add-ws-btn').click();
    await page.locator('#modal-add-ws:not(.hidden)').waitFor();
    await page.locator('#add-ws-name').fill('work');
    await page.locator('#add-ws-configure-sync-checkbox').check();
    await page.locator('#add-ws-submit-btn').click();

    await page.locator('#modal-sync-config:not(.hidden)').waitFor();
    expect((await page.locator('#sync-config-ws-chip').textContent())?.trim()).toBe('work');
  });

  it('joins Windows detected cloud folders and placeholders with backslashes only', async () => {
    await openDesktop({
      platformOs: 'windows',
      defaultRoot: 'C:\\Users\\jr\\Escurel',
      detectedFolders: [{ provider: 'onedrive', label: 'OneDrive', path: 'C:\\Users\\jr\\OneDrive' }],
      workspaceOverrides: {
        sync_kind: 'local_folder',
        sync_path: 'C:\\Users\\jr\\OneDrive\\Escurel\\personal',
      },
    });

    await page.locator('#overview-sync-configure-btn').click();
    await page.locator('#modal-sync-config:not(.hidden)').waitFor();

    const optValues = await page
      .locator('#sync-folder-select option')
      .evaluateAll((opts) => opts.map((o) => ({ value: (o as HTMLOptionElement).value, text: o.textContent ?? '' })));
    const oneDriveOpt = optValues.find((o) => o.text.includes('OneDrive'));
    expect(oneDriveOpt?.value).toBe('C:\\Users\\jr\\OneDrive\\Escurel\\personal');
    expect(oneDriveOpt?.text).toBe('OneDrive (C:\\Users\\jr\\OneDrive\\Escurel\\personal)');
    expect(oneDriveOpt?.value).not.toContain('/');
    expect(await page.locator('#sync-folder-path-input').getAttribute('placeholder')).toBe(
      'C:\\Users\\you\\Escurel\\personal',
    );
  });

  it('validates Google Drive Client ID + Client Secret cleanly in GUI before invoking CLI and clears secret after start', async () => {
    await openDesktop({
      on: `(cmd, args) => {
        if (cmd === 'sync_login_start_cmd') return { started: true, provider: args.provider, workspace: args.workspace };
        return undefined;
      }`,
    });

    await page.locator('#overview-sync-configure-btn').click();
    await page.locator('#modal-sync-config:not(.hidden)').waitFor();

    // OneDrive keeps Advanced OAuth collapsed and Client Secret hidden even when expanded
    await page.locator('#sync-backend-picker [data-sync-kind="onedrive"]').click();
    expect(await page.locator('#sync-oauth-advanced').evaluate((el) => (el as HTMLDetailsElement).open)).toBe(false);
    await page.locator('#sync-oauth-advanced > summary').click();
    expect(await page.locator('#sync-client-secret-wrap').isVisible()).toBe(false);

    // Google Drive starts with Advanced OAuth collapsed; blank Client ID auto-expands Advanced OAuth + hint + Client Secret
    await page.locator('#sync-backend-picker [data-sync-kind="gdrive"]').click();
    expect(await page.locator('#sync-oauth-advanced').evaluate((el) => (el as HTMLDetailsElement).open)).toBe(false);

    // Blank Client ID -> friendly guidance, auto-expanded Advanced OAuth + hint, zero CLI invocation
    await page.locator('#sync-oauth-start-btn').click();
    const errNoId = (await page.locator('#sync-auth-error').textContent()) ?? '';
    expect(errNoId).toContain('Google Drive Client ID');
    expect(errNoId).not.toContain('--client-id');
    expect(await page.locator('#sync-oauth-advanced').evaluate((el) => (el as HTMLDetailsElement).open)).toBe(true);
    expect(await page.locator('#sync-oauth-hint').evaluate((el) => (el as HTMLDetailsElement).open)).toBe(true);
    expect(await page.locator('#sync-client-secret-wrap').isVisible()).toBe(true);
    expect(await page.evaluate(() => (window as any).calls.some((c: any) => c.cmd === 'sync_login_start_cmd'))).toBe(false);

    // Client ID without Client Secret -> prompts for Client Secret, zero CLI invocation
    await page.locator('#sync-client-id-input').fill('gd-client-123.apps.googleusercontent.com');
    await page.locator('#sync-oauth-start-btn').click();
    const errNoSecret = (await page.locator('#sync-auth-error').textContent()) ?? '';
    expect(errNoSecret).toContain('Client Secret');
    expect(await page.evaluate(() => (window as any).calls.some((c: any) => c.cmd === 'sync_login_start_cmd'))).toBe(false);

    // Both filled -> invokes sync_login_start_cmd and immediately clears secret input
    await page.locator('#sync-client-secret-input').fill('GOCSPX-test-secret');
    await page.locator('#sync-oauth-start-btn').click();
    await expect
      .poll(() =>
        page.evaluate(() =>
          (window as any).calls.find((c: any) => c.cmd === 'sync_login_start_cmd'),
        ),
      )
      .toMatchObject({
        cmd: 'sync_login_start_cmd',
        args: {
          provider: 'gdrive',
          workspace: 'personal',
          clientId: 'gd-client-123.apps.googleusercontent.com',
          clientSecret: 'GOCSPX-test-secret',
        },
      });
    await expect.poll(() => page.locator('#sync-client-secret-input').inputValue()).toBe('');
  });
});
