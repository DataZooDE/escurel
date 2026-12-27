import { afterEach, describe, expect, it, vi } from 'vitest';
import { createServer, type IncomingMessage, type Server } from 'node:http';
import { chmodSync, mkdtempSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { WebSocketServer, type WebSocket } from 'ws';
import {
  createLocalAwareTokenSource,
  expandHomePath,
  isLoopbackGatewayUrl,
  readLocalTokenFile,
  redactSecret,
} from '../../src/auth/localToken';
import { TokenRefresher } from '../../src/auth/refresher';
import { EscurelClient } from '../../src/client';
import { EventSocket } from '../../src/client/ws';
import { startMockGateway } from './mockGateway';

const tempDirs: string[] = [];
function makeTmpDir(): string {
  const dir = mkdtempSync(join(tmpdir(), 'escurel-local-token-'));
  tempDirs.push(dir);
  return dir;
}

afterEach(() => {
  for (const d of tempDirs.splice(0)) rmSync(d, { recursive: true, force: true });
});

describe('expandHomePath', () => {
  it('expands ~/ and ~\\ prefixes and bare ~ using the given home directory', () => {
    expect(expandHomePath('~/.local/share/escurel/token', '/home/alice')).toBe(
      join('/home/alice', '.local/share/escurel/token'),
    );
    expect(expandHomePath('~\\.escurel\\token', '/Users/alice')).toBe(
      join('/Users/alice', '.escurel', 'token'),
    );
    expect(expandHomePath('~', '/home/alice')).toBe('/home/alice');
    expect(expandHomePath('  /etc/escurel/token  ', '/home/alice')).toBe('/etc/escurel/token');
  });
});

describe('readLocalTokenFile & redaction', () => {
  it('reads and trims the bearer token from disk, expanding ~/', async () => {
    const home = makeTmpDir();
    const tokenDir = join(home, '.local', 'share', 'escurel');
    mkdirSync(tokenDir, { recursive: true });
    writeFileSync(join(tokenDir, 'token'), '  local-secret-bearer-999\n\n', 'utf8');

    const token = await readLocalTokenFile('~/.local/share/escurel/token', { homeDir: home });
    expect(token).toBe('local-secret-bearer-999');
  });

  it('fails with a clear actionable error when the file is missing, a directory, or empty', async () => {
    const home = makeTmpDir();
    const missingErr = await readLocalTokenFile('~/missing-token', { homeDir: home }).catch(
      (e: unknown) => e,
    );
    if (!(missingErr instanceof Error)) throw new Error('expected Error');
    expect(missingErr.message).toMatch(/escurel\.auth\.localTokenFile/i);
    expect(missingErr.message).toContain(join(home, 'missing-token'));

    const emptyPath = join(home, 'empty-token');
    writeFileSync(emptyPath, '   \n\t ', 'utf8');
    const emptyErr = await readLocalTokenFile(emptyPath, { homeDir: home }).catch(
      (e: unknown) => e,
    );
    if (!(emptyErr instanceof Error)) throw new Error('expected Error');
    expect(emptyErr.message).toMatch(/empty/i);
    expect(emptyErr.message).toContain(emptyPath);

    const dirErr = await readLocalTokenFile(home, { homeDir: home }).catch((e: unknown) => e);
    if (!(dirErr instanceof Error)) throw new Error('expected Error');
    expect(dirErr.message).toMatch(/escurel\.auth\.localTokenFile/i);
  });

  it('redacts secret tokens completely from strings', () => {
    const secret = 'tok-super-secret-value-12345';
    expect(redactSecret(`Authorization: Bearer ${secret} failed`, secret)).toBe(
      'Authorization: Bearer [REDACTED] failed',
    );
  });
});

describe('createLocalAwareTokenSource', () => {
  const makeRefresher = (oidcToken?: string) =>
    new TokenRefresher({
      load: async () =>
        oidcToken
          ? {
              accessToken: oidcToken,
              subject: 'oidc-user',
              issuer: 'https://issuer.test',
              clientId: 'cli',
            }
          : undefined,
      save: async () => undefined,
      refresh: async () => {
        throw new Error('no refresh');
      },
    });

  it('attaches Authorization: Bearer <token> on MCP HTTP and WS requests when issuer is empty', async () => {
    const home = makeTmpDir();
    const tokenPath = join(home, 'token');
    const secret = 'local-mode-bearer-abcdef123456';
    writeFileSync(tokenPath, `${secret}\n`, 'utf8');

    const notices: string[] = [];
    const gw = await startMockGateway();
    try {
      const tokens = createLocalAwareTokenSource({
        refresher: makeRefresher(),
        hasIssuer: () => false,
        localTokenFile: () => tokenPath,
        gatewayUrl: () => gw.url,
        homeDir: home,
        onErrorNotice: (msg) => notices.push(msg),
      });
      const client = new EscurelClient({ gatewayUrl: gw.url, tokens });
      await client.listSkills();
      expect(gw.calls.at(-1)?.authorization).toBe(`Bearer ${secret}`);
      await client.close();
    } finally {
      await gw.close();
    }

    // Also verify WebSocket upgrade carries Bearer <token>
    const upgrades: (string | undefined)[] = [];
    const wss = new WebSocketServer({ noServer: true });
    const srv: Server = createServer((_req, res) => res.writeHead(404).end());
    srv.on('upgrade', (req: IncomingMessage, socket, head) => {
      upgrades.push(req.headers.authorization);
      wss.handleUpgrade(req, socket, head, (ws: WebSocket) => {
        ws.on('message', () => undefined);
      });
    });
    await new Promise<void>((r) => srv.listen(0, '127.0.0.1', r));
    const { port } = srv.address() as { port: number };
    const wsGatewayUrl = `http://127.0.0.1:${port}`;
    const wsTokens = createLocalAwareTokenSource({
      refresher: makeRefresher(),
      hasIssuer: () => false,
      localTokenFile: () => tokenPath,
      gatewayUrl: () => wsGatewayUrl,
      homeDir: home,
      onErrorNotice: (msg) => notices.push(msg),
    });
    const ws = new EventSocket({
      gatewayUrl: wsGatewayUrl,
      tokens: wsTokens,
      onEvent: () => undefined,
      onWarning: () => undefined,
      onError: () => undefined,
    });
    try {
      ws.connect();
      const deadline = Date.now() + 3000;
      while (upgrades.length === 0 && Date.now() < deadline) {
        await new Promise((r) => setTimeout(r, 10));
      }
      expect(upgrades).toEqual([`Bearer ${secret}`]);
      expect(notices).toEqual([]);
    } finally {
      ws.close();
      wss.close();
      await new Promise<void>((r) => srv.close(() => r()));
    }
  });

  it('prefers OIDC refresher when escurel.auth.issuer is configured', async () => {
    const home = makeTmpDir();
    const tokenPath = join(home, 'token');
    writeFileSync(tokenPath, 'local-token-should-not-be-used', 'utf8');

    const tokens = createLocalAwareTokenSource({
      refresher: makeRefresher('oidc-jwt-token'),
      hasIssuer: () => true,
      localTokenFile: () => tokenPath,
      gatewayUrl: () => 'http://127.0.0.1:8080',
      homeDir: home,
    });
    expect(await tokens.get()).toBe('oidc-jwt-token');
  });

  it('prefers useStaticToken over localTokenFile even when issuer is empty', async () => {
    const home = makeTmpDir();
    const tokenPath = join(home, 'token');
    writeFileSync(tokenPath, 'local-token', 'utf8');
    const refresher = makeRefresher();
    refresher.useStaticToken('static-test-token', 'alice');

    const tokens = createLocalAwareTokenSource({
      refresher,
      hasIssuer: () => false,
      localTokenFile: () => tokenPath,
      gatewayUrl: () => 'http://127.0.0.1:8080',
      homeDir: home,
    });
    expect(await tokens.get()).toBe('static-test-token');
    expect(await tokens.subject?.()).toBe('alice');
  });

  it('notifies once per broken token file path without leaking tokens or spamming', async () => {
    const home = makeTmpDir();
    const missing = join(home, 'does-not-exist');
    const onErrorNotice = vi.fn();

    const tokens = createLocalAwareTokenSource({
      refresher: makeRefresher(),
      hasIssuer: () => false,
      localTokenFile: () => missing,
      gatewayUrl: () => 'http://127.0.0.1:8080',
      homeDir: home,
      onErrorNotice,
    });

    await expect(tokens.get()).rejects.toThrow(/escurel\.auth\.localTokenFile/i);
    await expect(tokens.get()).rejects.toThrow(/escurel\.auth\.localTokenFile/i);
    expect(onErrorNotice).toHaveBeenCalledTimes(1);
    expect(onErrorNotice.mock.calls[0]?.[0]).toContain(missing);
  });

  it('surfaces a missing localTokenFile on EventSocket without an unhandled rejection', async () => {
    const home = makeTmpDir();
    const missing = join(home, 'missing-ws-token');
    const tokens = createLocalAwareTokenSource({
      refresher: makeRefresher(),
      hasIssuer: () => false,
      localTokenFile: () => missing,
      gatewayUrl: () => 'http://127.0.0.1:8080',
      homeDir: home,
    });
    const errors: string[] = [];
    const ws = new EventSocket({
      gatewayUrl: 'http://127.0.0.1:9',
      tokens,
      onEvent: () => undefined,
      onWarning: () => undefined,
      onError: (e) => errors.push(e.message),
    });
    ws.connect();
    const deadline = Date.now() + 2000;
    while (errors.length === 0 && Date.now() < deadline) {
      await new Promise((r) => setTimeout(r, 10));
    }
    expect(ws.state).toBe('closed');
    expect(errors[0]).toContain('escurel.auth.localTokenFile');
    ws.close();
  });

  it('allows only loopback gatewayUrl origins (127.0.0.1, localhost, [::1]) for localTokenFile', async () => {
    expect(isLoopbackGatewayUrl('http://127.0.0.1:8080')).toBe(true);
    expect(isLoopbackGatewayUrl('http://localhost:8080')).toBe(true);
    expect(isLoopbackGatewayUrl('http://[::1]:8080')).toBe(true);
    expect(isLoopbackGatewayUrl('https://escurel.example.com')).toBe(false);
    expect(isLoopbackGatewayUrl('http://192.168.1.50:8080')).toBe(false);
    expect(isLoopbackGatewayUrl('http://127.0.0.2:8080')).toBe(false);
    expect(isLoopbackGatewayUrl('')).toBe(false);

    const home = makeTmpDir();
    const tokenPath = join(home, 'token');
    writeFileSync(tokenPath, 'super-secret-local-token\n', { mode: 0o600 });
    const onErrorNotice = vi.fn();

    const tokens = createLocalAwareTokenSource({
      refresher: makeRefresher(),
      hasIssuer: () => false,
      localTokenFile: () => tokenPath,
      gatewayUrl: () => 'https://remote.attacker.test:8443',
      homeDir: home,
      onErrorNotice,
    });

    await expect(tokens.get()).rejects.toThrow(/non-loopback|loopback/i);
    expect(onErrorNotice).toHaveBeenCalledTimes(1);
    expect(onErrorNotice.mock.calls[0]?.[0]).toMatch(/loopback/i);
  });

  it.skipIf(process.platform === 'win32')(
    'warns on POSIX when localTokenFile permissions are wider than 0600 (mode & 0o077 != 0)',
    async () => {
      const home = makeTmpDir();
      const tokenPath = join(home, 'token');
      writeFileSync(tokenPath, 'local-bearer-secret\n', 'utf8');
      chmodSync(tokenPath, 0o644);

      const onPermissionWarning = vi.fn();
      const tokens = createLocalAwareTokenSource({
        refresher: makeRefresher(),
        hasIssuer: () => false,
        localTokenFile: () => tokenPath,
        gatewayUrl: () => 'http://127.0.0.1:8080',
        homeDir: home,
        onPermissionWarning,
      });

      expect(await tokens.get()).toBe('local-bearer-secret');
      expect(onPermissionWarning).toHaveBeenCalledTimes(1);
      expect(onPermissionWarning.mock.calls[0]?.[0]).toMatch(/0?644/);
      expect(onPermissionWarning.mock.calls[0]?.[0]).toMatch(/0?600/);

      // Tightening to 0600 produces no new warning.
      chmodSync(tokenPath, 0o600);
      const onTightWarning = vi.fn();
      const tightTokens = createLocalAwareTokenSource({
        refresher: makeRefresher(),
        hasIssuer: () => false,
        localTokenFile: () => tokenPath,
        gatewayUrl: () => 'http://localhost:8080',
        homeDir: home,
        onPermissionWarning: onTightWarning,
      });
      expect(await tightTokens.get()).toBe('local-bearer-secret');
      expect(onTightWarning).not.toHaveBeenCalled();
    },
  );
});
