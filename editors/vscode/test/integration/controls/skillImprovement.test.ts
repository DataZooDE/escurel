import * as assert from 'node:assert/strict';
import * as vscode from 'vscode';
import type { EscurelApi } from '../../../src/extension';
import { loadRun } from '../../../src/runs/loadRun';
import { proposeImprovement, evaluationSections } from '../../../src/runs/skillImprovement';
import { activate, signInAsAdmin, until } from '../cascade/support';
import { requireEnv } from '../requireEnv';

suite('skill improvement real review flow', () => {
  let api: EscurelApi;
  const target = 'markdown/skills/improvement-note.md';
  const suiteId = 'markdown/instances/escurel-evaluation-suite/note.md';
  suiteSetup(async function () {
    requireEnv(this, 'ESCUREL_TEST_RUNNER');
    api = await activate();
  });

  test('request opens a thread, evaluated diff can be rejected, then a new proposal is independently approved', async function () {
    this.timeout(180_000);
    const restore = signInAsAdmin(api);
    const original = await api.services.client.expand({ page_id: target, raw: true });
    assert.ok(original.content);
    try {
      for (const decision of ['reject', 'approve']) {
        signInAsAdmin(api);
        const source = await api.services.client.captureEvent({ label_skill: 'improvement-note', instance_page_id: 'markdown/instances/improvement-note/source.md', title: `Source ${decision}`, body: 'Keep the units in 12 km.' });
        const sourceRun = await until(async () => {
          const rows = await api.services.client.listEvents({ label_skill: 'escurel:run', include_system: true, newest_first: true, limit: 100 });
          return rows.events.find((event) => event.title === 'run-finished' && (event.provenance?.runner as Record<string, unknown>)?.event_id === source.event_id);
        }, 60_000, 'source run to retain its exact policy');
        assert.ok(sourceRun.run_id);
        const loaded = await loadRun(api.services.client, sourceRun.run_id);
        const catalogue = await api.services.client.callTool<{ skill_improvement?: unknown }>('list_skills', {});
        const request = await proposeImprovement({
          view: { ...loaded.view, ...loaded.configuration }, capability: catalogue.skill_improvement, admin: 'admin', subject: 'alice',
          listSuites: async () => (await api.services.client.listInstancesPage({ skill_id: 'escurel-evaluation-suite' })).instances,
          pickSuite: async (rows) => { assert.ok(rows.some((row) => row.page_id === suiteId)); assert.ok(!JSON.stringify(rows).includes('HOLDOUT:')); return suiteId; },
          askRationale: async () => 'The source omitted units; preserve units and greetings.',
          capture: (event) => api.services.client.captureEvent(event),
        });
        assert.ok(request);
        await vscode.commands.executeCommand('escurel.openThread', request.event_id);
        const draft = await until(async () => (await api.services.client.listDrafts()).find((entry) => entry.event_id === request.event_id && entry.status === 'open'), 60_000, 'evaluated candidate draft');
        const diff = await until(async () => {
          const value = await api.services.client.diffDraft({ draft_id: draft.draft_id });
          const improvement = value.skill_improvement as { status: string } | undefined;
          return improvement?.status === 'passed' ? value : undefined;
        }, 60_000, 'trusted passing receipt');
        const evidence = diff.skill_improvement;
        const display = JSON.stringify(evaluationSections(evidence));
        assert.match(display, /Baseline/);
        assert.match(display, /Candidate/);
        assert.ok(!display.includes('HOLDOUT:'));
        assert.equal((await api.services.client.expand({ page_id: target, raw: true })).content, original.content);
        await vscode.commands.executeCommand('escurel.openReview', { draftId: draft.draft_id });
        assert.ok(vscode.window.tabGroups.all.flatMap((group) => group.tabs).some((tab) => tab.input instanceof vscode.TabInputTextDiff));
        if (decision === 'reject') {
          await api.services.client.discardDraft({ draft_id: draft.draft_id, reason: 'Reject this candidate after review.' });
          assert.equal((await api.services.client.expand({ page_id: target, raw: true })).content, original.content);
        } else {
          await assert.rejects(api.services.client.promoteDraft({ draft_id: draft.draft_id }), /another person has to accept/);
          assert.equal((await api.services.client.expand({ page_id: target, raw: true })).content, original.content);
          const reviewer = process.env.ESCUREL_TEST_REVIEWER_BEARER;
          assert.ok(reviewer, 'a separate reviewer credential is required');
          api.services.auth.refresher.useStaticToken(reviewer, 'alice-reviewer');
          await vscode.commands.executeCommand('escurel.promote', { draftId: draft.draft_id });
          await until(async () => (await api.services.client.expand({ page_id: target, raw: true })).content === draft.content ? true : undefined, 20_000, 'reviewed bytes to become active');
        }
      }
    } finally {
      signInAsAdmin(api);
      await api.services.client.updatePage({ page_id: target, content: original.content });
      restore();
      await vscode.commands.executeCommand('workbench.action.closeAllEditors');
    }
  });
});
