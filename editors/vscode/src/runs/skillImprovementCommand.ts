import * as vscode from 'vscode';
import type { Services } from '../services';
import { describeError } from '../errors';
import { loadRun } from './loadRun';
import { proposeImprovement } from './skillImprovement';
import { controlRequest, type Argument } from './controlCommands';

export function registerSkillImprovement(context: vscode.ExtensionContext, services: Services): void {
  context.subscriptions.push(
    vscode.commands.registerCommand('escurel.proposeSkillImprovement', async (arg?: Argument) => {
      const request = controlRequest('retry', arg);
      const runId = 'runId' in request ? request.runId : undefined;
      if (!runId) {
        void vscode.window.showInformationMessage('Select a run, then choose Propose skill improvement.');
        return;
      }
      try {
        const client = services.client;
        const [catalogue, admin, subject, loaded] = await Promise.all([
          client.callTool<{ skill_improvement?: unknown }>('list_skills', {}), services.admin.get(), services.subject(), loadRun(client, runId),
        ]);
        const view = { ...loaded.view, harness: loaded.configuration?.harness, model: loaded.configuration?.model, runnerLedgerId: loaded.configuration?.runnerLedgerId };
        const result = await proposeImprovement({
          view, capability: catalogue.skill_improvement, admin, subject,
          listSuites: async () => {
            const rows = [];
            let cursor: string | undefined;
            for (let i = 0; i < 10; i++) {
              const page = await client.listInstancesPage({ skill_id: 'escurel-evaluation-suite', frontmatter_key: 'owner', frontmatter_value: subject, limit: 100, ...(cursor ? { cursor } : {}) });
              rows.push(...page.instances);
              if (!page.next_cursor) return rows;
              cursor = page.next_cursor;
            }
            throw new Error('Too many evaluation suites to list. Narrow the owned suite catalogue before retrying.');
          },
          pickSuite: async (rows) => (await vscode.window.showQuickPick(rows.map((row) => ({ label: row.title, description: row.page_id, pageId: row.page_id })), { title: 'Choose your reviewed evaluation suite', placeHolder: 'Baseline and candidate use this same frozen suite. Private cases are not displayed.' }))?.pageId,
          askRationale: async () => vscode.window.showInputBox({ title: 'Propose skill improvement', prompt: 'Describe the correction supported by this run. A failed run alone may be a tool or infrastructure problem.', validateInput: (value) => value.trim() ? undefined : 'Describe the correction first.' }).then((value) => value),
          capture: (event) => client.captureEvent(event),
        });
        if (result) {
          services.onDidChangeEmit();
          await vscode.commands.executeCommand('escurel.openThread', result.event_id);
        }
      } catch (error) {
        void vscode.window.showWarningMessage(`Skill improvement unavailable: ${describeError(error)}`);
      }
    }),

  );
}
