import { describe, expect, it, vi } from 'vitest';
import { VsCodeTransport } from '../../src/transport/vscode';
import { DATAZOO_PAGES, DATAZOO_SKILLS, DATAZOO_WHOAMI } from '../fixtures/datazoo';

function createMockHost() {
  const listeners = new Set<(event: MessageEvent) => void>();
  const posted: unknown[] = [];
  const api = {
    postMessage: vi.fn((msg: unknown) => {
      posted.push(msg);
    }),
    getState: vi.fn(),
    setState: vi.fn(),
  };
  const target = {
    addEventListener: (type: string, cb: (event: MessageEvent) => void) => {
      if (type === 'message') listeners.add(cb);
    },
    removeEventListener: (type: string, cb: (event: MessageEvent) => void) => {
      if (type === 'message') listeners.delete(cb);
    },
    emit: (data: unknown) => {
      for (const cb of listeners) cb({ data } as MessageEvent);
    },
  };
  return { api, target, posted };
}

describe('VsCodeTransport', () => {
  it('bridges transport calls over postMessage and correlates requestId responses', async () => {
    const { api, target, posted } = createMockHost();
    const transport = new VsCodeTransport(api, target);

    const pWho = transport.whoami();
    const req1 = posted[0] as { type: string; requestId: string; method: string };
    expect(req1.type).toBe('escurel-transport-request');
    expect(req1.method).toBe('whoami');
    target.emit({
      type: 'escurel-transport-response',
      requestId: req1.requestId,
      result: DATAZOO_WHOAMI,
    });
    expect(await pWho).toEqual(DATAZOO_WHOAMI);

    const pSkills = transport.listSkills();
    const req2 = posted[1] as { requestId: string; method: string };
    expect(req2.method).toBe('list_skills');
    target.emit({
      type: 'escurel-transport-response',
      requestId: req2.requestId,
      result: DATAZOO_SKILLS,
    });
    expect(await pSkills).toEqual(DATAZOO_SKILLS);

    const pExpand = transport.expand('instances/vendor/nordic-freight', true);
    const req3 = posted[2] as {
      requestId: string;
      method: string;
      params: { page_id: string; full: boolean };
    };
    expect(req3.method).toBe('expand');
    expect(req3.params).toEqual({ page_id: 'instances/vendor/nordic-freight', full: true });
    target.emit({
      type: 'escurel-transport-response',
      requestId: req3.requestId,
      result: DATAZOO_PAGES['instances/vendor/nordic-freight'],
    });
    expect((await pExpand).content_sha256).toBe('sha256-nordic-v1');

    transport.dispose();
  });

  it('rejects cleanly when the VS Code host replies with an error', async () => {
    const { api, target, posted } = createMockHost();
    const transport = new VsCodeTransport(api, target);

    const p = transport.updatePage('instances/vendor/nordic-freight', '# stale', 'sha-old');
    const req = posted[0] as { requestId: string };
    target.emit({
      type: 'escurel-transport-response',
      requestId: req.requestId,
      error: { code: -32001, message: 'base_sha256 mismatch' },
    });
    await expect(p).rejects.toThrow(/base_sha256 mismatch/);
    transport.dispose();
  });
});
