import { StreamableHTTPClientTransport } from '@modelcontextprotocol/sdk/client/streamableHttp.js';
import type { TokenSource } from '../auth/tokenSource';
import { EscurelError } from './errors';

/**
 * Validate and normalize an optional workspace name (`escurel.workspace`),
 * rejecting path-traversal characters (`..`, `/`, `\`, `?`, `#`).
 */
export function validateWorkspaceName(workspace?: string): string | undefined {
  const trimmed = workspace?.trim();
  if (!trimmed) return undefined;
  if (
    trimmed === '.' ||
    trimmed === '..' ||
    trimmed.includes('/') ||
    trimmed.includes('\\') ||
    trimmed.includes('?') ||
    trimmed.includes('#')
  ) {
    throw new Error(`Invalid escurel.workspace "${trimmed}": must be a single workspace segment.`);
  }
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
