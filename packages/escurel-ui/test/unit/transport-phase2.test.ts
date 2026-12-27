import { describe, expect, it, vi } from 'vitest';
import { McpAppTransport } from '../../src/transport/mcp-app';
import { TauriTransport } from '../../src/transport/tauri';
import { VsCodeTransport } from '../../src/transport/vscode';
import { deriveCapabilities } from '../../src/transport/types';
import {
  DATAZOO_AGENTS,
  DATAZOO_AGENT_USAGE,
  DATAZOO_BINDING_PROBES,
  DATAZOO_CHAT_MESSAGES,
  DATAZOO_CREDENTIALS,
  DATAZOO_ENDPOINTS,
  DATAZOO_ENDPOINT_PROBES,
  DATAZOO_EVENTS_PAGE,
  DATAZOO_LINEAGE_RESPONSE,
  DATAZOO_PACKS,
  DATAZOO_QUERY_INSTANCE_RESULT,
  DATAZOO_RUNTIMES,
  DATAZOO_SOLO_TOOLS,
  DATAZOO_TEAM_TOOLS,
  DATAZOO_TOOL_DESCRIPTORS,
  DATAZOO_WEBHOOK_DELIVERIES,
  DATAZOO_WHOAMI,
} from '../fixtures/datazoo';

describe('Phase 2 capability discovery', () => {
  it('classifies Solo / Personal profile accurately without admin or Phase 2 surfaces', () => {
    const caps = deriveCapabilities(
      { subject: 'solo@local', is_admin: false },
      DATAZOO_SOLO_TOOLS,
    );
    expect(caps.isAdmin).toBe(false);
    expect(caps.hasRuns).toBe(false);
    expect(caps.hasChat).toBe(false);
    expect(caps.hasAgents).toBe(false);
    expect(caps.hasRuntimes).toBe(false);
    expect(caps.hasBackends).toBe(false);
    expect(caps.hasWebhooks).toBe(false);
    expect(caps.availableTools).toContain('expand');
  });

  it('classifies Team / Admin profile accurately with all Phase 2 surfaces', () => {
    const caps = deriveCapabilities(
      { subject: 'joachim@datazoo.de', is_admin: true, tenant: 'datazoo' },
      DATAZOO_TEAM_TOOLS,
    );
    expect(caps.isAdmin).toBe(true);
    expect(caps.hasRuns).toBe(true);
    expect(caps.hasChat).toBe(true);
    expect(caps.hasAgents).toBe(true);
    expect(caps.hasRuntimes).toBe(true);
    expect(caps.hasBackends).toBe(true);
    expect(caps.hasWebhooks).toBe(true);
  });
});

describe('Phase 2 wire contracts across all 3 transports', () => {
  it('TauriTransport maps Phase 2 tools to exact escurel-server names & arguments', async () => {
    const seen: Array<{ method: string; params: Record<string, unknown> }> = [];
    const invoke = vi.fn(async (_cmd: string, payload: Record<string, unknown> = {}) => {
      const method = String(payload.method);
      const params = (payload.params ?? {}) as Record<string, unknown>;
      seen.push({ method, params });
      if (method === 'tools/list') {
        return { tools: DATAZOO_TOOL_DESCRIPTORS };
      }
      const name = String(params.name);
      switch (name) {
        case 'whoami':
          return { structuredContent: { subject: 'joachim@datazoo.de', is_admin: true, tenant: 'datazoo' } };
        case 'list_instances':
          return { structuredContent: { instances: DATAZOO_AGENTS, next_cursor: null } };
        case 'usage_report':
          return { structuredContent: DATAZOO_AGENT_USAGE };
        case 'list_runtimes':
          return { structuredContent: { runtimes: DATAZOO_RUNTIMES } };
        case 'list_credentials':
          return { structuredContent: { credentials: DATAZOO_CREDENTIALS } };
        case 'list_endpoints':
          return { structuredContent: { endpoints: DATAZOO_ENDPOINTS } };
        case 'validate_endpoints':
          return { structuredContent: DATAZOO_ENDPOINT_PROBES };
        case 'validate_bindings':
          return { structuredContent: DATAZOO_BINDING_PROBES };
        case 'query_instance':
          return { structuredContent: DATAZOO_QUERY_INSTANCE_RESULT };
        case 'list_packs':
          return { structuredContent: { packs: DATAZOO_PACKS } };
        case 'admin_webhook_deliveries':
          return { structuredContent: DATAZOO_WEBHOOK_DELIVERIES };
        case 'list_messages':
          return { structuredContent: DATAZOO_CHAT_MESSAGES };
        case 'append_message':
          return { structuredContent: { msg_id: 'msg-103', ts: '2026-12-20T23:45:00Z' } };
        case 'list_events':
          return { structuredContent: DATAZOO_EVENTS_PAGE };
        case 'list_lineage':
          return { structuredContent: DATAZOO_LINEAGE_RESPONSE };
        case 'get_run_tool_calls':
          return { structuredContent: { run_id: 'supplier-risk-audit', calls: [], next_after: null, coverage: 'partial' } };
        case 'fetch_blob':
          return { structuredContent: { records: [], truncated: false } };
        default:
          return { structuredContent: {} };
      }
    });

    const t = new TauriTransport({ workspace: 'team', invoke });
    const caps = await t.getCapabilities();
    expect(caps.isAdmin).toBe(true);
    expect(caps.hasWebhooks).toBe(true);

    const descs = await t.listToolDescriptors();
    expect(descs.find((d) => d.name === 'usage_report')?.scope).toBe('admin');

    expect((await t.listAgents()).map((a) => String(a.frontmatter.id))).toContain('sla-monitor');
    expect((await t.usageReport({ group_by: ['agent'] })).total.runs).toBe(48);
    expect((await t.listRuntimes()).runtimes[0]?.runner_id).toBe('anofox-runner-eu1');
    expect((await t.listCredentials()).credentials[0]?.name).toBe('duckdb-sop-prod');
    expect((await t.listEndpoints()).endpoints[0]?.name).toBe('anofox-forecast-api');
    expect((await t.validateEndpoints()).unreachable).toBe(1);
    expect((await t.validateBindings()).degraded).toBe(1);
    const qi = await t.queryInstance({ ref: 'sop-forecast', params: { horizon: 'Q1' } });
    expect(qi.rows).toHaveLength(3);
    expect(qi.schema?.[0]?.name).toBe('sku');
    expect((await t.listPacks()).packs).toHaveLength(2);
    expect((await t.listWebhookDeliveries(50)).deliveries).toHaveLength(2);
    expect((await t.listMessages({ chat_group_id: '#supply-chain' })).messages).toHaveLength(2);
    const appended = await t.appendMessage({
      chat_group_id: '#supply-chain',
      role: 'user',
      content: 'Re-check SLA.',
    });
    expect(appended.msg_id).toBe('msg-103');
    expect((await t.listEvents({ run_id: 'supplier-risk-audit' })).events).toHaveLength(1);
    expect((await t.listLineage({ root_event_id: 'evt:supplier-risk-audit-01' })).nodes).toHaveLength(2);
    expect((await t.getRunToolCalls({ run_id: 'supplier-risk-audit' })).run_id).toBe('supplier-risk-audit');
    await t.fetchRunTranscript('supplier-risk-audit');

    // Verify exact server tool names & parameter keys
    expect(seen.some((s) => s.params.name === 'list_instances' && (s.params.arguments as Record<string, unknown>).skill_id === 'escurel-agent')).toBe(true);
    expect(seen.some((s) => s.params.name === 'query_instance' && (s.params.arguments as Record<string, unknown>).ref === 'sop-forecast')).toBe(true);
    expect(seen.some((s) => s.params.name === 'admin_webhook_deliveries' && (s.params.arguments as Record<string, unknown>).limit === 50)).toBe(true);
    expect(seen.some((s) => s.params.name === 'fetch_blob' && (s.params.arguments as Record<string, unknown>).run_id === 'supplier-risk-audit')).toBe(true);
  });

  it('VsCodeTransport and McpAppTransport support Phase 2 methods & getCapabilities()', async () => {
    const listeners = new Set<(e: MessageEvent) => void>();
    const target = {
      addEventListener: (_t: string, fn: (e: MessageEvent) => void) => listeners.add(fn),
      removeEventListener: (_t: string, fn: (e: MessageEvent) => void) => listeners.delete(fn),
    };
    const vsc = new VsCodeTransport(
      {
        postMessage(msg: unknown) {
          const req = msg as { requestId: string; method: string };
          let result: unknown = {};
          if (req.method === 'whoami') result = DATAZOO_WHOAMI;
          else if (req.method === 'tools/list') result = { tools: DATAZOO_TOOL_DESCRIPTORS };
          else if (req.method === 'list_runtimes') result = { runtimes: DATAZOO_RUNTIMES };
          else if (req.method === 'admin_webhook_deliveries') result = DATAZOO_WEBHOOK_DELIVERIES;
          else if (req.method === 'query_instance') result = DATAZOO_QUERY_INSTANCE_RESULT;
          else if (req.method === 'list_packs') result = { packs: DATAZOO_PACKS };
          queueMicrotask(() => {
            for (const fn of listeners) {
              fn({ data: { type: 'escurel-transport-response', requestId: req.requestId, result } } as MessageEvent);
            }
          });
        },
      },
      target,
    );

    const caps = await vsc.getCapabilities();
    expect(caps.hasRuntimes).toBe(true);
    expect((await vsc.listRuntimes()).runtimes).toHaveLength(2);
    expect((await vsc.listWebhookDeliveries()).configured).toBe(true);
    expect((await vsc.queryInstance({ ref: 'sop-forecast' })).rows).toHaveLength(3);
    expect((await vsc.listPacks()).packs).toHaveLength(2);
    vsc.dispose();

    const mcpListeners = new Set<(e: MessageEvent) => void>();
    const parent = {
      postMessage(msg: unknown) {
        const rpc = msg as { id?: number; method: string; params?: { name?: string } };
        if (rpc.id === undefined) return;
        let result: unknown = { structuredContent: {} };
        if (rpc.method === 'tools/list') result = { tools: DATAZOO_TOOL_DESCRIPTORS };
        else if (rpc.params?.name === 'whoami') result = { structuredContent: { subject: 'joachim@datazoo.de', is_admin: true } };
        else if (rpc.params?.name === 'list_credentials') result = { structuredContent: { credentials: DATAZOO_CREDENTIALS } };
        else if (rpc.params?.name === 'validate_endpoints') result = { structuredContent: DATAZOO_ENDPOINT_PROBES };
        else if (rpc.params?.name === 'validate_bindings') result = { structuredContent: DATAZOO_BINDING_PROBES };
        queueMicrotask(() => {
          for (const fn of mcpListeners) {
            fn({ source: parent, data: { jsonrpc: '2.0', id: rpc.id, result } } as MessageEvent);
          }
        });
      },
    };
    const mcp = new McpAppTransport({
      targetWindow: {
        parent,
        addEventListener: (_t, fn) => mcpListeners.add(fn),
        removeEventListener: (_t, fn) => mcpListeners.delete(fn),
      },
    });
    expect((await mcp.getCapabilities()).hasBackends).toBe(true);
    expect((await mcp.listCredentials()).credentials).toHaveLength(2);
    expect((await mcp.validateEndpoints()).endpoints).toHaveLength(2);
    expect((await mcp.validateBindings()).bindings).toHaveLength(2);
    mcp.dispose();
  });
});
