import * as assert from 'node:assert/strict';
import * as vscode from 'vscode';
import type { EscurelApi } from '../../../src/extension';
import type { RunView } from '../../../src/shared/protocol';
import { EscurelClient } from '../../../src/client';
import { staticTokens } from '../../../src/auth/tokenSource';
import { activate, signInAsAdmin } from './support';
import { requireEnv } from '../requireEnv';

suite('recorded run outputs', () => {
  let api: EscurelApi;
  suiteSetup(async function () {
    requireEnv(this, 'ESCUREL_TEST_ADMIN_BEARER');
    api = await activate();
  });

  test('cancelled two-page-write run opens its recorded draft through existing Review', async function () {
    this.timeout(120_000);
    const back = signInAsAdmin(api);
    const skill = `outputs-${Date.now()}`;
    const page = `markdown/instances/${skill}/a.md`;
    const draftPage = `markdown/instances/${skill}/b.md`;
    let agent: EscurelClient | undefined;
    try {
      assert.equal(
        (
          await api.services.client.updatePage({
            page_id: `markdown/skills/${skill}.md`,
            content: `---\nkind: skill\nid: ${skill}\ndescription: output evidence test\n---\n# Outputs\n`,
          })
        ).ok,
        true,
      );
      const root = await api.services.client.captureEvent({
        source: 'integration',
        mime: 'text/plain',
        label_skill: skill,
        title: 'Output evidence',
        body: '',
      });
      const token = await api.services.client.mintAgentToken({
        skill,
        root_event_id: root.event_id,
        target_page_id: page,
      });
      agent = new EscurelClient({
        gatewayUrl: api.services.gatewayUrl,
        tokens: staticTokens(token.token),
      });
      const provenance = {
        runner: {
          run_id: token.run_id,
          root_event_id: root.event_id,
          event_id: root.event_id,
          harness: 'integration',
        },
      };
      await api.services.client.captureEvent({
        event_id: `run:${token.run_id}:started`,
        source: 'escurel-runner',
        kind: 'system',
        mime: 'application/json',
        label_skill: 'escurel:run',
        title: 'run-started',
        body: '{}',
        provenance,
      });
      const content = (id: string) =>
        `---\nkind: instance\nskill: ${skill}\nid: ${id}\n---\n# ${id}\n`;
      assert.equal((await agent.updatePage({ page_id: page, content: content('a') })).ok, true);
      const draft = await agent.createDraft({
        target_page_id: draftPage,
        content: content('b'),
        base_sha256: '',
      });
      assert.ok(draft.draft);
      await api.services.client.captureEvent({
        event_id: `run:${token.run_id}:finished`,
        source: 'escurel-runner',
        kind: 'system',
        mime: 'application/json',
        label_skill: 'escurel:run',
        title: 'run-finished',
        body: JSON.stringify({ status: 'cancelled' }),
        provenance,
      });
      const loaded = new Promise<RunView>((resolve, reject) => {
        const timer = setTimeout(() => reject(new Error('run detail did not load')), 30_000);
        const sub = api.runs.onDidLoad(({ runId, view }) => {
          if (runId !== token.run_id) return;
          clearTimeout(timer);
          sub.dispose();
          resolve(view);
        });
      });
      await vscode.commands.executeCommand('escurel.openRun', token.run_id);
      const view = await loaded;
      assert.equal(view.status, 'cancelled');
      assert.deepEqual(
        view.calls.filter((c) => c.output).map((c) => c.output?.disposition),
        ['committed', 'proposed'],
      );
      const proposed = view.calls.find((c) => c.output?.draftId === draft.draft!.draft_id)!;
      assert.equal(
        await api.runs.handleWebviewMessage(token.run_id, {
          type: 'open-output',
          seq: proposed.seq,
          draftId: 'forged',
        }),
        false,
      );
      assert.equal(
        await api.runs.handleWebviewMessage(token.run_id, {
          type: 'open-output',
          seq: proposed.seq,
        }),
        true,
      );
      assert.ok(
        vscode.window.tabGroups.all
          .flatMap((g) => g.tabs)
          .some(
            (tab) =>
              tab.input instanceof vscode.TabInputTextDiff &&
              tab.input.modified.path.includes(draft.draft!.draft_id),
          ),
        'existing Review diff is open',
      );
      await api.services.client.discardDraft({ draft_id: draft.draft!.draft_id });
    } finally {
      await agent?.close();
      back();
      await vscode.commands.executeCommand('workbench.action.closeAllEditors');
    }
  });
});
