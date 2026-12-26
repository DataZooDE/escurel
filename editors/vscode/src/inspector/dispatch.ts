import { EscurelError } from '../client/errors';
import { describeError } from '../errors';

/** Explicit allow-list of MCP methods the Inspector webview may request through the host. */
export const ALLOWED_INSPECTOR_METHODS: ReadonlySet<string> = new Set([
  'whoami',
  'tools/list',
  'list_skills',
  'list_instances',
  'expand',
  'search',
  'resolve',
  'neighbours',
  'query_instance',
  'list_runtimes',
  'usage_report',
  'list_credentials',
  'list_endpoints',
  'validate_endpoints',
  'validate_bindings',
  'list_packs',
  'admin_webhook_deliveries',
  'list_events',
  'list_inbox',
  'capture_event',
  'assign_event',
  'list_lineage',
  'get_run_tool_calls',
  'fetch_blob',
  'list_messages',
  'append_message',
]);

export interface InspectorTransportClient {
  listTools(): Promise<unknown>;
  callTool(tool: string, args?: Record<string, unknown>): Promise<unknown>;
}

export interface InspectorTransportRequest {
  type: 'escurel-transport-request';
  requestId: string;
  method: string;
  params?: Record<string, unknown>;
}

export interface InspectorTransportResponse {
  type: 'escurel-transport-response';
  requestId: string;
  result?: unknown;
  error?: { code: number; message: string; data?: { code: string } };
}

/** Pure request dispatcher (no `vscode` dependency) for unit testing. */
export async function dispatchInspectorRequest(
  client: InspectorTransportClient,
  raw: unknown,
  extraAllowed?: ReadonlySet<string>,
): Promise<InspectorTransportResponse | undefined> {
  if (!raw || typeof raw !== 'object') return undefined;
  const req = raw as Partial<InspectorTransportRequest>;
  if (
    req.type !== 'escurel-transport-request' ||
    typeof req.requestId !== 'string' ||
    typeof req.method !== 'string'
  ) {
    return undefined;
  }
  if (!ALLOWED_INSPECTOR_METHODS.has(req.method) && !extraAllowed?.has(req.method)) {
    return {
      type: 'escurel-transport-response',
      requestId: req.requestId,
      error: { code: -32601, message: `Method not allowed in Inspector: ${req.method}` },
    };
  }
  try {
    const result =
      req.method === 'tools/list'
        ? { tools: await client.listTools() }
        : await client.callTool(req.method, req.params ?? {});
    return {
      type: 'escurel-transport-response',
      requestId: req.requestId,
      result,
    };
  } catch (error) {
    // The gateway's own code (`transcript_absent`): the view picks its wording by it.
    const code = gatewayCode(error);
    return {
      type: 'escurel-transport-response',
      requestId: req.requestId,
      error: {
        code: -32000,
        message: describeError(error),
        ...(code ? { data: { code } } : {}),
      },
    };
  }
}

function gatewayCode(error: unknown): string | undefined {
  const data = error instanceof EscurelError ? (error.data as { code?: unknown } | undefined) : undefined;
  return typeof data?.code === 'string' ? data.code : undefined;
}
