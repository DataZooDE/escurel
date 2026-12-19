import { readFile } from 'node:fs/promises';
import { homedir } from 'node:os';
import { join } from 'node:path';
import { EscurelError } from '../client/errors';
import type { TokenRefresher } from './refresher';
import type { TokenSource } from './tokenSource';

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
 * Never includes file contents in thrown errors.
 */
export async function readLocalTokenFile(
  rawPath: string,
  opts: { homeDir?: string } = {},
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
  try {
    raw = await readFile(expanded, 'utf8');
  } catch (e) {
    const code = (e as NodeJS.ErrnoException)?.code;
    const msg =
      code === 'ENOENT'
        ? `Local bearer token file not found at "${expanded}". Check escurel.auth.localTokenFile or run "escurel init".`
        : `Cannot read local bearer token file at "${expanded}"${code ? ` (${code})` : ''}. Check permissions or escurel.auth.localTokenFile.`;
    throw new EscurelError('unauthorized', msg, {
      data: { code: 'local_token_error', path: expanded },
    });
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
  homeDir?: string;
  onErrorNotice?: (message: string) => void;
}

/**
 * Resolves the bearer token across OIDC (`escurel.auth.issuer`), integration static tokens,
 * and local-mode bearer files (`escurel.auth.localTokenFile` when `issuer` is empty).
 */
export function createLocalAwareTokenSource(opts: LocalAwareTokenSourceOptions): TokenSource {
  let lastNotifiedKey: string | undefined;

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
      try {
        const token = await readLocalTokenFile(rawPath, {
          ...(opts.homeDir ? { homeDir: opts.homeDir } : {}),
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
