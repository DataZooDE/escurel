// Realistic integration check for P1-14 (VS Code Unified Inbox draft tools + wikilink/capture)
// running inside the VS Code extension host against a real `escurel-server`.
import * as assert from 'node:assert/strict';
import * as vscode from 'vscode';
import type { EscurelApi } from '../../../src/extension';
import { INBOX_EXTRA_ALLOWED_METHODS } from '../../../src/inbox/controller';
import { dispatchInspectorRequest } from '../../../src/inspector/dispatch';

suite('Unified Inbox (P1-14)', () => {
  let api: EscurelApi;
  let pageId1: string;
  let pageId2: string;
  let original1: string;
  let original2: string;
  let originalSha1: string | undefined;
  let originalSha2: string | undefined;

  suiteSetup(async () => {
    const ext = vscode.extensions.getExtension('datazoo.escurel')!;
    api = (await ext.activate()) as EscurelApi;
    const page = await api.services.client.listInstancesPage({ skill_id: 'customer', limit: 2 });
    assert.ok(page.instances.length >= 2, 'crm-demo seed must provide at least 2 customers');
    pageId1 = page.instances[0]!.page_id;
    pageId2 = page.instances[1]!.page_id;
    const exp1 = await api.services.client.expand({ page_id: pageId1, raw: true });
    const exp2 = await api.services.client.expand({ page_id: pageId2, raw: true });
    original1 = exp1.content!;
    original2 = exp2.content!;
    originalSha1 = exp1.content_sha256;
    originalSha2 = exp2.content_sha256;
  });

  suiteTeardown(async () => {
    await vscode.commands.executeCommand('workbench.action.closeAllEditors');
    for (const d of await api.services.client.listDrafts()) {
      if (d.status === 'open') {
        await api.services.client
          .discardDraft({ draft_id: d.draft_id, reason: 'inbox integration cleanup' })
          .catch(() => undefined);
      }
    }
    for (const [pid, orig] of [
      [pageId1, original1],
      [pageId2, original2],
    ] as const) {
      if (!pid) continue;
      const cur = await api.services.client.expand({ page_id: pid, raw: true });
      if (cur.content !== orig && cur.content_sha256) {
        await api.services.client.updatePage({
          page_id: pid,
          content: orig,
          base_sha256: cur.content_sha256,
        });
      }
    }
  });

  test('Inbox allowlist routes list_drafts, diff_draft, promote_draft, discard_draft against live server and blocks disallowed writes', async () => {
    // 1. Empty state: list_drafts works through the Inbox dispatcher without -32601.
    const emptyRes = await dispatchInspectorRequest(
      api.services.client,
      { type: 'escurel-transport-request', requestId: 'empty-1', method: 'list_drafts', params: {} },
      INBOX_EXTRA_ALLOWED_METHODS,
    );
    assert.equal(emptyRes?.error, undefined, 'list_drafts must be allowed in Inbox');

    // 2. Seed two real drafts against the live gateway.
    const drafted1 = `${original1}\n\nApproved via Unified Inbox integration test.\n`;
    const drafted2 = `${original2}\n\nRejected via Unified Inbox integration test.\n`;
    const d1 = await api.services.client.createDraft({
      target_page_id: pageId1,
      content: drafted1,
      ...(originalSha1 ? { base_sha256: originalSha1 } : {}),
    });
    const d2 = await api.services.client.createDraft({
      target_page_id: pageId2,
      content: drafted2,
      ...(originalSha2 ? { base_sha256: originalSha2 } : {}),
    });

    // 3. list_drafts returns both open drafts.
    const listRes = await dispatchInspectorRequest(
      api.services.client,
      { type: 'escurel-transport-request', requestId: 'list-1', method: 'list_drafts', params: {} },
      INBOX_EXTRA_ALLOWED_METHODS,
    );
    assert.equal(listRes?.error, undefined);
    const listed = (listRes?.result as { drafts?: Array<{ draft_id: string }> })?.drafts ?? [];
    assert.ok(listed.some((d) => d.draft_id === d1.draft.draft_id));
    assert.ok(listed.some((d) => d.draft_id === d2.draft.draft_id));

    // 4. diff_draft returns a real structured diff.
    const diffRes = await dispatchInspectorRequest(
      api.services.client,
      {
        type: 'escurel-transport-request',
        requestId: 'diff-1',
        method: 'diff_draft',
        params: { draft_id: d1.draft.draft_id },
      },
      INBOX_EXTRA_ALLOWED_METHODS,
    );
    assert.equal(diffRes?.error, undefined);
    assert.equal((diffRes?.result as { draft_id?: string })?.draft_id, d1.draft.draft_id);

    // 5. promote_draft lands draft #1 onto the real page.
    const promoteRes = await dispatchInspectorRequest(
      api.services.client,
      {
        type: 'escurel-transport-request',
        requestId: 'promote-1',
        method: 'promote_draft',
        params: { draft_id: d1.draft.draft_id },
      },
      INBOX_EXTRA_ALLOWED_METHODS,
    );
    assert.equal(promoteRes?.error, undefined);
    const afterPromote = await api.services.client.expand({ page_id: pageId1, raw: true });
    assert.equal(afterPromote.content, drafted1, 'promote_draft must land bytes on the target page');

    // 6. discard_draft rejects draft #2 without changing its target page.
    const discardRes = await dispatchInspectorRequest(
      api.services.client,
      {
        type: 'escurel-transport-request',
        requestId: 'discard-1',
        method: 'discard_draft',
        params: { draft_id: d2.draft.draft_id, reason: 'not needed' },
      },
      INBOX_EXTRA_ALLOWED_METHODS,
    );
    assert.equal(discardRes?.error, undefined);
    const afterDiscard = await api.services.client.expand({ page_id: pageId2, raw: true });
    assert.equal(afterDiscard.content, original2, 'discard_draft must leave the target page untouched');

    // 7. Error case: non-existent draft returns a user-readable server error (-32000).
    const missingRes = await dispatchInspectorRequest(
      api.services.client,
      {
        type: 'escurel-transport-request',
        requestId: 'missing-1',
        method: 'diff_draft',
        params: { draft_id: '01ZZZZZZZZZZZZZZZZZZZZZZZZ' },
      },
      INBOX_EXTRA_ALLOWED_METHODS,
    );
    assert.equal(missingRes?.error?.code, -32000);
    assert.ok(missingRes?.error?.message && missingRes.error.message.length > 0);

    // 8. Security boundary: disallowed write methods stay blocked with -32601.
    const blockedRes = await dispatchInspectorRequest(
      api.services.client,
      {
        type: 'escurel-transport-request',
        requestId: 'deny-1',
        method: 'delete_page',
        params: { page_id: pageId1 },
      },
      INBOX_EXTRA_ALLOWED_METHODS,
    );
    assert.equal(blockedRes?.error?.code, -32601);
  });

  test('escurel.openInbox opens the Unified Inbox panel cleanly', async () => {
    await vscode.commands.executeCommand('escurel.openInbox');
    assert.ok(true);
  });
});
