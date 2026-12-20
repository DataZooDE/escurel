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
});
