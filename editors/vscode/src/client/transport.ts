import { StreamableHTTPClientTransport } from '@modelcontextprotocol/sdk/client/streamableHttp.js';
import type { TokenSource } from '../auth/tokenSource';
import { EscurelError } from './errors';

const WORKSPACE_NAME_RE = /^[a-z0-9_-]{1,64}$/;

/**
 * Return a human-readable validation message if `workspace` is non-empty and does
 * not match Rust's `^[a-z0-9_-]{1,64}$` rule, or `undefined` when valid/empty.
 */
export function validateWorkspaceNameError(workspace?: string): string | undefined {
  const trimmed = workspace?.trim();
  if (!trimmed) return undefined;
  if (!WORKSPACE_NAME_RE.test(trimmed)) {
    return `Invalid escurel.workspace "${trimmed}": must be 1-64 lowercase ASCII letters, digits, "-", or "_".`;
  }
  return undefined;
}

/**
 * Validate and normalize an optional workspace name (`escurel.workspace`),
 * aligned with Rust's `^[a-z0-9_-]{1,64}$`.
 */
export function validateWorkspaceName(workspace?: string): string | undefined {
  const trimmed = workspace?.trim();
  if (!trimmed) return undefined;
  const err = validateWorkspaceNameError(trimmed);
  if (err) throw new Error(err);
  return trimmed;
}

/** Path prefix for a named workspace (`/w/<name>`), or empty string for the default workspace. */
export function workspacePrefix(workspace?: string): string {
  const valid = validateWorkspaceName(workspace);
  return valid ? `/w/${encodeURIComponent(valid)}` : '';
}

function baseGatewayUrl(gatewayUrl: string): string {
  return gatewayUrl.replace(/\/+$/, '') + '/';
}

/**
 * The SDK's streamable-HTTP transport pointed at `<gateway>/mcp` (or `<gateway>/w/<workspace>/mcp`).
 * The gateway is POST-only (its GET answers 405, which the SDK treats as "no
 * SSE stream" by spec), so this is plain JSON-RPC per call in practice.
 *
 * The bearer is injected per request from the shared token source, so a
 * refresh needs no new transport; a plain-HTTP refusal (401/403/429, no
 * envelope) is turned into an `EscurelError` before the SDK sees it.
 */
export function authedFetch(tokens: TokenSource) {
  return async (input: string | URL, init?: RequestInit): Promise<Response> => {
    const headers = new Headers(init?.headers);
    const token = await tokens.get();
    if (token) headers.set('authorization', `Bearer ${token}`);
    const res = await fetch(input, { ...init, headers });
    if (res.status === 401 || res.status === 403 || res.status === 429) {
      let body: { error?: string; message?: string } | undefined;
      try {
        body = (await res.json()) as typeof body;
      } catch {
        body = undefined;
      }
      throw EscurelError.fromHttp(res.status, body);
    }
    return res;
  };
}

export function mcpUrl(gatewayUrl: string, workspace?: string): URL {
  return new URL(`${workspacePrefix(workspace)}/mcp`, baseGatewayUrl(gatewayUrl));
}

export function wsUrl(gatewayUrl: string, workspace?: string): URL {
  const url = new URL(`${workspacePrefix(workspace)}/ws`, baseGatewayUrl(gatewayUrl));
  url.protocol = url.protocol === 'https:' ? 'wss:' : 'ws:';
  return url;
}

export function readyzUrl(gatewayUrl: string, workspace?: string): URL {
  return new URL(`${workspacePrefix(workspace)}/readyz`, baseGatewayUrl(gatewayUrl));
}

export function createTransport(
  gatewayUrl: string,
  tokens: TokenSource,
  workspace?: string,
): StreamableHTTPClientTransport {
  const fetchWithAuth = authedFetch(tokens);
  return new StreamableHTTPClientTransport(mcpUrl(gatewayUrl, workspace), {
    fetch: fetchWithAuth as unknown as typeof fetch,
  });
}
