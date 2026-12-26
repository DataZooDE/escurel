import { open } from 'node:fs/promises';
import { homedir } from 'node:os';
import { join } from 'node:path';
import { EscurelError } from '../client/errors';
import type { TokenRefresher } from './refresher';
import type { TokenSource } from './tokenSource';

const LOOPBACK_HOSTS = new Set(['127.0.0.1', 'localhost', '[::1]', '::1']);

/**
 * Returns true only when `gatewayUrl` targets a loopback host (`127.0.0.1`, `localhost`, or `[::1]`).
 * Local bearer token files must never be sent over non-loopback network origins.
 */
export function isLoopbackGatewayUrl(gatewayUrl: string): boolean {
  const trimmed = gatewayUrl.trim();
  if (!trimmed) return false;
  try {
    const parsed = new URL(trimmed);
    const host = parsed.hostname.toLowerCase();
    return LOOPBACK_HOSTS.has(host);
  } catch {
    return false;
  }
}

/** Expand a leading `~/`, `~\`, or bare `~` using the user's home directory. */
export function expandHomePath(rawPath: string, homeDir: string = homedir()): string {
  const trimmed = rawPath.trim();
  if (trimmed === '~') return homeDir;
  if (trimmed.startsWith('~/') || trimmed.startsWith('~\\')) {
    const parts = trimmed
      .slice(2)
      .split(/[/\\]+/)
      .filter(Boolean);
    return join(homeDir, ...parts);
  }
  return trimmed;
}

/** Redact a secret bearer token from logs or error strings. */
export function redactSecret(text: string, secret: string | undefined): string {
  if (!secret) return text;
  return text.split(secret).join('[REDACTED]');
}

/**
 * Read and trim the local bearer token from `escurel.auth.localTokenFile`.
 * Never includes file contents in thrown errors. On POSIX, warns via
 * `onPermissionWarning` if group/world permissions (`mode & 0o077 != 0`) are set.
 */
export async function readLocalTokenFile(
  rawPath: string,
  opts: { homeDir?: string; onPermissionWarning?: (message: string, modeOctal: string) => void } = {},
): Promise<string> {
  const expanded = expandHomePath(rawPath, opts.homeDir);
  if (!expanded) {
    throw new EscurelError(
      'unauthorized',
      'escurel.auth.localTokenFile is empty; set a valid token file path.',
      { data: { code: 'local_token_error' } },
    );
  }
  let raw: string;
  let handle: Awaited<ReturnType<typeof open>> | undefined;
  try {
    handle = await open(expanded, 'r');
    const st = await handle.stat();
    if (st.isDirectory()) {
      const err = new Error('EISDIR') as NodeJS.ErrnoException;
      err.code = 'EISDIR';
      throw err;
    }
    if (process.platform !== 'win32' && (st.mode & 0o077) !== 0) {
      const modeOctal = (st.mode & 0o777).toString(8).padStart(3, '0');
      opts.onPermissionWarning?.(
        `Local bearer token file "${expanded}" has permissions ${modeOctal} (expected 0600). Run "chmod 600 ${expanded}".`,
        modeOctal,
      );
    }
    raw = await handle.readFile('utf8');
  } catch (e) {
    const code = (e as NodeJS.ErrnoException)?.code;
    const msg =
      code === 'ENOENT'
        ? `Local bearer token file not found at "${expanded}". Check escurel.auth.localTokenFile or run "escurel init".`
        : `Cannot read local bearer token file at "${expanded}"${code ? ` (${code})` : ''}. Check permissions or escurel.auth.localTokenFile.`;
    throw new EscurelError('unauthorized', msg, {
      data: { code: 'local_token_error', path: expanded },
    });
  } finally {
    await handle?.close().catch(() => undefined);
  }
  const token = raw.trim();
  if (!token) {
    throw new EscurelError(
      'unauthorized',
      `Local bearer token file at "${expanded}" is empty. Check escurel.auth.localTokenFile or run "escurel init".`,
      { data: { code: 'local_token_error', path: expanded } },
    );
  }
  return token;
}

export interface LocalAwareTokenSourceOptions {
  refresher: TokenRefresher;
  hasIssuer: () => boolean;
  localTokenFile: () => string;
  gatewayUrl: () => string;
  homeDir?: string;
  onErrorNotice?: (message: string) => void;
  onPermissionWarning?: (message: string) => void;
}

/**
 * Resolves the bearer token across OIDC (`escurel.auth.issuer`), integration static tokens,
 * and local-mode bearer files (`escurel.auth.localTokenFile` when `issuer` is empty).
 * Refuses to attach `localTokenFile` to non-loopback `gatewayUrl` origins.
 */
export function createLocalAwareTokenSource(opts: LocalAwareTokenSourceOptions): TokenSource {
  let lastNotifiedKey: string | undefined;
  let lastWarnedPermKey: string | undefined;

  return {
    async get(): Promise<string | undefined> {
      if (opts.hasIssuer() || opts.refresher.hasStaticToken()) {
        lastNotifiedKey = undefined;
        return opts.refresher.get();
      }
      const rawPath = opts.localTokenFile().trim();
      if (!rawPath) {
        lastNotifiedKey = undefined;
        return undefined;
      }
      const gatewayUrl = opts.gatewayUrl();
      if (!isLoopbackGatewayUrl(gatewayUrl)) {
        const msg =
          `Refusing to send escurel.auth.localTokenFile to non-loopback gateway "${gatewayUrl}". ` +
          'Local bearer token files are only permitted for loopback origins (127.0.0.1, localhost, [::1]).';
        const key = `non-loopback:${gatewayUrl}:${rawPath}`;
        if (lastNotifiedKey !== key) {
          lastNotifiedKey = key;
          opts.onErrorNotice?.(msg);
        }
        throw new EscurelError('unauthorized', msg, {
          data: { code: 'local_token_non_loopback', gatewayUrl },
        });
      }
      try {
        const expanded = expandHomePath(rawPath, opts.homeDir);
        const token = await readLocalTokenFile(rawPath, {
          ...(opts.homeDir ? { homeDir: opts.homeDir } : {}),
          onPermissionWarning: (msg, modeOctal) => {
            const permKey = `${expanded}:${modeOctal}`;
            if (lastWarnedPermKey !== permKey) {
              lastWarnedPermKey = permKey;
              opts.onPermissionWarning?.(msg);
            }
          },
        });
        lastNotifiedKey = undefined;
        return token;
      } catch (e) {
        const msg = e instanceof Error ? e.message : String(e);
        const key = `${expandHomePath(rawPath, opts.homeDir)}:${msg}`;
        if (lastNotifiedKey !== key) {
          lastNotifiedKey = key;
          opts.onErrorNotice?.(msg);
        }
        throw e;
      }
    },
    subject(): Promise<string | undefined> {
      return opts.refresher.subject();
    },
    onDidRefresh(listener: (token: string | undefined) => void): { dispose(): void } {
      return opts.refresher.onDidRefresh(listener);
    },
  };
}
