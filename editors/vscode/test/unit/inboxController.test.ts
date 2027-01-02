import { afterEach, describe, expect, it, vi } from 'vitest';
import * as vscode from 'vscode';
import { InboxPanelController } from '../../src/inbox/controller';

function fakePanel() {
  const posted: unknown[] = [];
  let receive: (m: unknown) => Promise<void> | void = () => undefined;
  let onDispose: () => void = () => undefined;
  const panel = {
    webview: {
      options: {},
      html: '',
      cspSource: 'vscode-webview:',
      asWebviewUri: (u: unknown) => u,
      postMessage: (m: unknown) => (posted.push(m), Promise.resolve(true)),
      onDidReceiveMessage: (f: (m: unknown) => Promise<void> | void) => (
        (receive = f),
        { dispose() {} }
      ),
    },
    title: 'Escurel Inbox',
    reveal: vi.fn(),
    dispose: () => onDispose(),
    onDidDispose: (f: () => void) => ((onDispose = f), { dispose() {} }),
  };
  return {
    panel,
    posted,
    send: async (m: unknown) => {
      await receive(m);
    },
    triggerDispose: () => onDispose(),
  };
}

function setup() {
  const panels: ReturnType<typeof fakePanel>[] = [];
  const client = {
    listTools: vi.fn(async () => []),
    callTool: vi.fn(async (tool: string, args?: Record<string, unknown>) => ({
      ok: true,
      tool,
      args,
    })),
    listSkills: vi.fn(async () => [
      { id: 'note', summary: 'General notes' },
      { id: 'customer', summary: 'Customer records' },
      { id: 'escurel:run', summary: 'Internal system skill' },
    ]),
    captureEvent: vi.fn(async (req: Record<string, unknown>) => ({
      event_id: 'evt-captured-1',
      ...req,
    })),
  };
  const context = {
    extensionUri: vscode.Uri.file('/ext/escurel'),
    subscriptions: [] as vscode.Disposable[],
  } as unknown as vscode.ExtensionContext;
  const services = { client } as never;
  const controller = new InboxPanelController(context, services, () => {
    const f = fakePanel();
    panels.push(f);
    return f.panel as never;
  });
  controller.open();
  return { controller, client, panel: panels[0]! };
}

afterEach(() => vi.restoreAllMocks());

describe('InboxPanelController (P1-14)', () => {
  it('allows list_drafts, diff_draft, promote_draft, and discard_draft and forwards results', async () => {
    const exec = vi.spyOn(vscode.commands, 'executeCommand');
    const { client, panel } = setup();

    for (const [idx, call] of (
      [
        ['list_drafts', {}],
        ['diff_draft', { draft_id: 'd-1' }],
        ['promote_draft', { draft_id: 'd-1' }],
        ['discard_draft', { draft_id: 'd-2', reason: 'outdated' }],
      ] as const
    ).entries()) {
      const [method, params] = call;
      await panel.send({
        type: 'escurel-transport-request',
        requestId: `draft-${idx}`,
        method,
        params,
      });
    }

    expect(client.callTool).toHaveBeenCalledTimes(4);
    expect(client.callTool).toHaveBeenNthCalledWith(1, 'list_drafts', {});
    expect(client.callTool).toHaveBeenNthCalledWith(2, 'diff_draft', { draft_id: 'd-1' });
    expect(client.callTool).toHaveBeenNthCalledWith(3, 'promote_draft', { draft_id: 'd-1' });
    expect(client.callTool).toHaveBeenNthCalledWith(4, 'discard_draft', {
      draft_id: 'd-2',
      reason: 'outdated',
    });

    const responses = panel.posted as Array<{
      requestId: string;
      result?: unknown;
      error?: unknown;
    }>;
    expect(responses).toHaveLength(4);
    for (const r of responses) {
      expect(r.error).toBeUndefined();
      expect(r.result).toBeDefined();
    }

    // Read-only draft tools must NOT trigger escurel.refresh; only promote_draft and discard_draft do.
    const refreshCalls = exec.mock.calls.filter((c) => c[0] === 'escurel.refresh');
    expect(refreshCalls).toHaveLength(2);
  });

  it('does not invoke escurel.refresh when promote_draft or discard_draft fails', async () => {
    const exec = vi.spyOn(vscode.commands, 'executeCommand');
    const { client, panel } = setup();
    client.callTool.mockRejectedValue(new Error('draft conflict'));

    await panel.send({
      type: 'escurel-transport-request',
      requestId: 'p-err',
      method: 'promote_draft',
      params: { draft_id: 'd-missing' },
    });
    await panel.send({
      type: 'escurel-transport-request',
      requestId: 'd-err',
      method: 'discard_draft',
      params: { draft_id: 'd-missing' },
    });

    const responses = panel.posted as Array<{ error?: { code: number; message: string } }>;
    expect(responses).toHaveLength(2);
    expect(responses[0]?.error?.code).toBe(-32000);
    expect(responses[1]?.error?.code).toBe(-32000);
    expect(exec.mock.calls.filter((c) => c[0] === 'escurel.refresh')).toHaveLength(0);
  });

  it('still blocks disallowed write methods with -32601 without calling the gateway', async () => {
    const exec = vi.spyOn(vscode.commands, 'executeCommand');
    const { client, panel } = setup();

    for (const method of [
      'delete_page',
      'delete_credential',
      'create_draft',
      'promote_changeset',
      'discard_changeset',
    ]) {
      await panel.send({
        type: 'escurel-transport-request',
        requestId: `deny-${method}`,
        method,
        params: {},
      });
    }

    expect(client.callTool).not.toHaveBeenCalled();
    expect(exec.mock.calls.filter((c) => c[0] === 'escurel.refresh')).toHaveLength(0);
    const responses = panel.posted as Array<{ error?: { code: number; message: string } }>;
    expect(responses).toHaveLength(5);
    for (const r of responses) {
      expect(r.error?.code).toBe(-32601);
    }
  });

  it('opens wikilinks via escurel.resolve (and direct markdown page ids via escurel.openPage)', async () => {
    const exec = vi.spyOn(vscode.commands, 'executeCommand');
    const { panel } = setup();

    await panel.send({ type: 'escurel-wikilink', wikilink: '[[customer::acme]]' });
    await panel.send({ type: 'escurel-wikilink', wikilink: 'customer::globex' });
    await panel.send({
      type: 'escurel-wikilink',
      wikilink: 'markdown/instances/customer/acme.md',
    });
    await panel.send({ type: 'escurel-wikilink', wikilink: '   ' });

    expect(exec.mock.calls).toEqual([
      ['escurel.resolve', '[[customer::acme]]'],
      ['escurel.resolve', '[[customer::globex]]'],
      ['escurel.openPage', 'markdown/instances/customer/acme.md'],
    ]);
  });

  it('executes Quick Capture flow on escurel-quick-capture, refreshes inbox and views', async () => {
    const exec = vi.spyOn(vscode.commands, 'executeCommand');
    const input = vi
      .spyOn(vscode.window, 'showInputBox')
      .mockResolvedValue('Follow up with Alpina\nCheck Q3 shipment dates.');
    const pick = vi
      .spyOn(vscode.window, 'showQuickPick')
      .mockImplementation(async (items) => (items as Array<{ label: string }>)[0] as never);
    const { client, panel } = setup();

    await panel.send({ type: 'escurel-quick-capture' });

    expect(input).toHaveBeenCalledOnce();
    expect(pick).toHaveBeenCalledOnce();
    // System skill `escurel:run` must be filtered out; `note` comes first.
    const offered = (pick.mock.calls[0]![0] as Array<{ label: string }>).map((i) => i.label);
    expect(offered).toEqual(['note', 'customer']);

    expect(client.captureEvent).toHaveBeenCalledWith({
      label_skill: 'note',
      source: 'vscode',
      mime: 'text/plain',
      title: 'Follow up with Alpina',
      body: 'Follow up with Alpina\nCheck Q3 shipment dates.',
    });
    expect(panel.posted).toContainEqual({
      type: 'escurel-refresh-inbox',
      eventId: 'evt-captured-1',
    });
    expect(exec).toHaveBeenCalledWith('escurel.refresh');
  });

  it('cancels Quick Capture cleanly when the user dismisses the prompt', async () => {
    const exec = vi.spyOn(vscode.commands, 'executeCommand');
    vi.spyOn(vscode.window, 'showInputBox').mockResolvedValue(undefined);
    const { client, panel } = setup();

    await panel.send({ type: 'escurel-quick-capture' });

    expect(client.captureEvent).not.toHaveBeenCalled();
    expect(exec).not.toHaveBeenCalled();
  });

  it('reports Quick Capture errors clearly without crashing', async () => {
    const showErr = vi.spyOn(vscode.window, 'showErrorMessage');
    vi.spyOn(vscode.window, 'showInputBox').mockResolvedValue('A quick note');
    vi.spyOn(vscode.window, 'showQuickPick').mockImplementation(
      async (items) => (items as Array<{ label: string }>)[0] as never,
    );
    const { client, panel } = setup();
    client.captureEvent.mockRejectedValue(new Error('gateway unreachable'));

    await panel.send({ type: 'escurel-quick-capture' });

    expect(showErr).toHaveBeenCalledWith(expect.stringMatching(/Could not capture note/));
  });
});
