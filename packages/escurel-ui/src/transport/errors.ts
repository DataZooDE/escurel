/** A gateway or host error, with the machine-readable code (`transcript_absent`) and optional HTTP status. */
export class EscurelRpcError extends Error {
  readonly code: string | undefined;
  readonly status: number | undefined;

  constructor(message: string, code?: string, status?: number) {
    super(message);
    this.name = 'EscurelRpcError';
    this.code = code;
    this.status = status;
  }
}

function record(value: unknown): Record<string, unknown> | undefined {
  return value !== null && typeof value === 'object' ? (value as Record<string, unknown>) : undefined;
}

/**
 * Reads whatever a host rejected with: a JSON-RPC error (`data.code`), Desktop's `{message, code, status}`, an
 * `Error`, or a plain string. A numeric JSON-RPC code says nothing a view can act on, so it is dropped.
 */
export function toRpcError(raw: unknown, fallback = 'The request failed.'): EscurelRpcError {
  if (raw instanceof EscurelRpcError) return raw;
  if (typeof raw === 'string') return new EscurelRpcError(raw || fallback);
  const obj = record(raw);
  const code = [record(obj?.data)?.code, obj?.code].find((c) => typeof c === 'string' && c !== '');
  const status = typeof obj?.status === 'number' ? obj.status : undefined;
  const message = typeof obj?.message === 'string' && obj.message ? obj.message : fallback;
  return new EscurelRpcError(message, code as string | undefined, status);
}

export function errorText(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}
