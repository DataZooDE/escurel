import { describe, expect, it, vi } from 'vitest';
import { TauriTransport } from '../../src/transport/tauri';
import {
  DATAZOO_DRAFTS,
  DATAZOO_INSTANCES,
  DATAZOO_SEARCH_HITS,
  DATAZOO_SKILLS,
} from '../fixtures/datazoo';

describe('TauriTransport', () => {
  it('invokes mcp_call_cmd with workspace and JSON-RPC tools/call without any token in JS', async () => {
    const invoke = vi.fn(async (_cmd: string, payload: Record<string, unknown> = {}) => {
      const params = payload.params as { name: string; arguments: Record<string, unknown> };
      switch (params.name) {
        case 'list_skills':
          return { content: [{ type: 'text', text: JSON.stringify({ skills: DATAZOO_SKILLS }) }] };
        case 'list_instances':
          return {
            structuredContent: {
              instances: DATAZOO_INSTANCES[String(params.arguments.skill_id)] ?? [],
              next_cursor: null,
            },
          };
        case 'search':
          return {
            structuredContent: { hits: DATAZOO_SEARCH_HITS, granularity: 'block' },
          };
        case 'update_page':
          return { structuredContent: { ok: true, issues: [], new_version: 'v2' } };
        case 'list_drafts':
          return { structuredContent: { drafts: DATAZOO_DRAFTS } };
        default:
          return { structuredContent: {} };
      }
    });

    const transport = new TauriTransport({ workspace: 'personal', invoke });

    const skills = await transport.listSkills();
    expect(skills).toHaveLength(DATAZOO_SKILLS.length);
    expect(invoke).toHaveBeenCalledWith('mcp_call_cmd', {
      workspace: 'personal',
      method: 'tools/call',
      params: { name: 'list_skills', arguments: {} },
    });

    const instances = await transport.listInstances('vendor', undefined, { risk_tier: 'high' });
    expect(instances.instances[0]?.page_id).toBe('instances/vendor/nordic-freight');
    expect(invoke).toHaveBeenCalledWith('mcp_call_cmd', {
      workspace: 'personal',
      method: 'tools/call',
      params: {
        name: 'list_instances',
        arguments: { skill_id: 'vendor', frontmatter_key: 'risk_tier', frontmatter_value: 'high' },
      },
    });

    const hits = await transport.search('Gothenburg');
    expect(hits.hits[0]?.page_id).toBe('instances/vendor/nordic-freight');

    await transport.updatePage('instances/vendor/nordic-freight', '# Updated', 'sha256-nordic-v1', 'review');
    expect(invoke).toHaveBeenCalledWith('mcp_call_cmd', {
      workspace: 'personal',
      method: 'tools/call',
      params: {
        name: 'update_page',
        arguments: {
          page_id: 'instances/vendor/nordic-freight',
          content: '# Updated',
          base_sha256: 'sha256-nordic-v1',
        },
      },
    });

    await transport.expand('instances/vendor/nordic-freight', true, true);
    expect(invoke).toHaveBeenCalledWith('mcp_call_cmd', {
      workspace: 'personal',
      method: 'tools/call',
      params: {
        name: 'expand',
        arguments: {
          page_id: 'instances/vendor/nordic-freight',
          full: true,
          raw: true,
        },
      },
    });

    // Ensure zero token/authorization keys ever leak into Tauri invoke args.
    for (const call of invoke.mock.calls) {
      const serialized = JSON.stringify(call).toLowerCase();
      expect(serialized).not.toContain('bearer');
      expect(serialized).not.toContain('authorization');
      expect(serialized).not.toContain('token');
    }

    const drafts = await transport.listDrafts();
    expect(drafts[0]?.draft_id).toBe('draft-nordic-sla-01');
  });

  it('calls tools/list for listTools()', async () => {
    const invoke = vi.fn(async () => ({
      tools: [{ name: 'whoami' }, { name: 'list_skills' }],
    }));
    const transport = new TauriTransport({ workspace: 'acme-team', invoke });
    const tools = await transport.listTools();
    expect(tools).toEqual(['whoami', 'list_skills']);
    expect(invoke).toHaveBeenCalledWith('mcp_call_cmd', {
      workspace: 'acme-team',
      method: 'tools/list',
      params: {},
    });
  });

  it('maps neighbours direction to in|out|both and parses real escurel-server { edges } shape', async () => {
    const invoke = vi.fn(async () => ({
      structuredContent: {
        edges: [
          {
            src_page: 'instances/sop-plan/q1-2027-emea',
            dst_page: 'instances/vendor/nordic-freight',
            link_skill: 'vendor',
            link_version: null,
            dst_anchor: null,
          },
          {
            src_page: 'instances/vendor/nordic-freight',
            dst_page: 'instances/document/nordic-freight-sla-2026',
            link_skill: 'document',
            link_version: null,
            dst_anchor: 'chunk-1',
          },
        ],
      },
    }));
    const transport = new TauriTransport({ workspace: 'personal', invoke });

    const res = await transport.neighbours('instances/vendor/nordic-freight', 'both');
    expect(invoke).toHaveBeenCalledWith('mcp_call_cmd', {
      workspace: 'personal',
      method: 'tools/call',
      params: {
        name: 'neighbours',
        arguments: { page_id: 'instances/vendor/nordic-freight', direction: 'both' },
      },
    });
    expect(res.inbound).toEqual([
      {
        page_id: 'instances/sop-plan/q1-2027-emea',
        skill: 'vendor',
        direction: 'inbound',
        link_type: 'wikilink',
      },
    ]);
    expect(res.outbound).toEqual([
      {
        page_id: 'instances/document/nordic-freight-sla-2026',
        skill: 'document',
        direction: 'outbound',
        link_type: 'wikilink',
      },
    ]);

    await transport.neighbours('instances/vendor/nordic-freight', 'inbound');
    expect(invoke).toHaveBeenCalledWith('mcp_call_cmd', {
      workspace: 'personal',
      method: 'tools/call',
      params: {
        name: 'neighbours',
        arguments: { page_id: 'instances/vendor/nordic-freight', direction: 'in' },
      },
    });

    await transport.neighbours('instances/vendor/nordic-freight', 'outbound');
    expect(invoke).toHaveBeenCalledWith('mcp_call_cmd', {
      workspace: 'personal',
      method: 'tools/call',
      params: {
        name: 'neighbours',
        arguments: { page_id: 'instances/vendor/nordic-freight', direction: 'out' },
      },
    });
  });

  it('fetchRunTranscript calls fetch_blob with { run_id } and handles JSONL blobs and transcript_absent gracefully', async () => {
    const jsonl = [
      JSON.stringify({
        ts: '2026-12-26T05:00:00.000000Z',
        attempt: 1,
        kind: 'message',
        summary: 'Checked supplier lead time.',
      }),
      JSON.stringify({
        ts: '2026-12-26T05:00:01.200000Z',
        attempt: 1,
        kind: 'tool_call',
        name: 'expand',
        args_digest: 'sha256:abc123',
        summary: '{"page_id":"markdown/instances/supplier/sup-04.md"}',
      }),
    ].join('\n');
    const b64 = Buffer.from(jsonl, 'utf8').toString('base64');

    const invoke = vi.fn(async (_cmd: string, payload: Record<string, unknown> = {}) => {
      const params = payload.params as { name: string; arguments: Record<string, unknown> };
      expect(params.name).toBe('fetch_blob');
      const runId = String(params.arguments.run_id);
      if (runId === 'run-ok') {
        return {
          structuredContent: {
            blob: {
              run_id: 'run-ok',
              content_type: 'application/x-ndjson',
              size: Buffer.byteLength(jsonl, 'utf8'),
              bytes_base64: b64,
            },
          },
        };
      }
      if (runId === 'run-null') {
        return { structuredContent: { blob: null } };
      }
      if (runId === 'run-absent-reject') {
        throw { message: 'fetch_blob: run `run-absent-reject` finished without a transcript', code: 'transcript_absent' };
      }
      if (runId === 'run-absent-mcp-error') {
        return {
          isError: true,
          content: [{ type: 'text', text: 'fetch_blob: finished without a transcript' }],
          structuredContent: { code: 'transcript_absent' },
        };
      }
      throw { message: 'fetch_blob: transcript expired', code: 'transcript_expired' };
    });

    const transport = new TauriTransport({ workspace: 'personal', invoke });

    const ok = await transport.fetchRunTranscript('run-ok');
    expect(invoke).toHaveBeenCalledWith('mcp_call_cmd', {
      workspace: 'personal',
      method: 'tools/call',
      params: { name: 'fetch_blob', arguments: { run_id: 'run-ok' } },
    });
    expect(ok.blob).not.toBeNull();
    expect(ok.blob?.run_id).toBe('run-ok');
    expect(ok.blob?.content_type).toBe('application/x-ndjson');
    expect(Buffer.from(ok.blob!.bytes_base64, 'base64').toString('utf8')).toBe(jsonl);

    // Null blob resolves cleanly without throwing.
    expect(await transport.fetchRunTranscript('run-null')).toEqual({ blob: null });

    // transcript_absent from either Rust invoke rejection or MCP isError preserves structured code (UI-11).
    await expect(transport.fetchRunTranscript('run-absent-reject')).rejects.toMatchObject({
      code: 'transcript_absent',
    });
    await expect(transport.fetchRunTranscript('run-absent-mcp-error')).rejects.toMatchObject({
      code: 'transcript_absent',
    });

    // Other structured codes (e.g. transcript_expired) remain typed RPC errors so callers can distinguish retention loss.
    await expect(transport.fetchRunTranscript('run-expired')).rejects.toMatchObject({
      code: 'transcript_expired',
    });
  });
});
