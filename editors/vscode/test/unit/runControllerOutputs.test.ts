import { afterEach, expect, it, vi } from 'vitest';
import * as vscode from 'vscode';
import type { Services } from '../../src/services';
import type { RunView, RunWebviewToHost } from '../../src/shared/protocol';
import { RunController } from '../../src/runs/controller';

const state = vi.hoisted(() => ({ receive: undefined as undefined | ((message: RunWebviewToHost) => Promise<void>), posted: [] as unknown[] }));
vi.mock('vscode', async (original) => {
  const actual = await original<typeof vscode>();
  return { ...actual, EventEmitter: class<T> extends actual.EventEmitter<T> { dispose() {} }, ViewColumn: { Active: 1 }, window: { ...actual.window,
    createWebviewPanel: () => ({ webview: { postMessage: (message: unknown) => { state.posted.push(message); return Promise.resolve(true); },
      onDidReceiveMessage: (handler: typeof state.receive) => { state.receive = handler; return { dispose() {} }; } },
      onDidDispose: () => ({ dispose() {} }), dispose() {},
    }),
  } };
});
vi.mock('../../src/shared/webviewHtml', () => ({ webviewOptions: () => ({}), webviewHtml: () => '' }));
vi.mock('../../src/liveView', () => ({ LiveViewSocket: class { dispose() {} } }));
vi.mock('../../src/log', () => ({ log: () => ({ warn() {} }) }));
vi.mock('../../src/runs/loadRun', () => ({
  carryCalls: (view: RunView) => view,
  loadRun: async () => ({ view: { runId: 'r', status: 'failed', tone: 'failed', attempts: [], plan: [], calls: [], nextAfter: 1000, injections: [] } }),
}));
afterEach(() => { vi.restoreAllMocks(); state.posted = []; });

it('opens the host-authorized output fetched by Load more and rejects a forged target', async () => {
  const execute = vi.spyOn(vscode.commands, 'executeCommand');
  const services = { client: { callTool: async () => ({}), getRunToolCalls: async () => ({ run_id: 'r', next_after: null,
    calls: [{ seq: 1001, tool: 'create_draft', status: 'ok', at: '', duration_ms: 0, request_bytes: 0, response_bytes: 0,
      output: { disposition: 'proposed', draft_id: 'later-draft' } }],
  }) }, admin: { get: async () => 'not-admin', onDidChange: () => ({ dispose() {} }) }, onDidChange: () => ({ dispose() {} }) } as unknown as Services;
  const controller = new RunController({ extensionUri: vscode.Uri.file('/ext') } as vscode.ExtensionContext, services);
  controller.open('r');
  await state.receive!({ type: 'ready' });
  await vi.waitFor(() => expect(state.posted).toContainEqual(expect.objectContaining({ type: 'run' })));
  await state.receive!({ type: 'load-more-calls', after: 1000 });
  expect(state.posted).toContainEqual(expect.objectContaining({ type: 'run', view: expect.objectContaining({ calls: expect.arrayContaining([expect.objectContaining({ seq: 1001 })]) }) }));
  expect(await controller.handleWebviewMessage('r', { type: 'open-output', seq: 1001 })).toBe(true);
  expect(execute).toHaveBeenCalledWith('escurel.openReview', { draftId: 'later-draft' });
  expect(await controller.handleWebviewMessage('r', { type: 'open-output', seq: 1001, draftId: 'forged' })).toBe(false);
  controller.dispose();
});
