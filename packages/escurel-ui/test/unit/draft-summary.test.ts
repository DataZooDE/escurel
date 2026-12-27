import { describe, expect, it } from 'vitest';
import { buildApprovalBrief, draftDecisionError, splitFrontmatter } from '../../src/shared/draftSummary';
import type { DiffDraftResponse, Draft } from '../../src/shared/types';

const baseDraft: Draft = {
  draft_id: '01BASE',
  target_page_id: 'markdown/instances/decision/base.md',
  content: '',
  content_sha256: 'deadbeef',
  base_sha256: '',
  author: 'escurel-runner',
  event_id: null,
  status: 'open',
  reason: null,
  decided_by: null,
  created_at: '2026-12-23T20:00:00Z',
  changeset_id: null,
  base_version: 'v0',
  run_id: null,
  root_event_id: null,
};

describe('draftSummary', () => {
  it('strips UTF-8 BOM and frontmatter cleanly', () => {
    const { frontmatter, body } = splitFrontmatter(
      '\uFEFF---\ntitle: "Prüfbericht Übermaß"\nskill: decision\n---\n\n# Heading\n\nBody text.',
    );
    expect(frontmatter).toContain('title: "Prüfbericht Übermaß"');
    expect(body).toBe('\n# Heading\n\nBody text.');
  });

  it('builds a clean new-decision brief hiding plumbing metadata and defaulting to preview', () => {
    const draft: Draft = {
      ...baseDraft,
      draft_id: '01TESTNEWDEC',
      target_page_id: 'markdown/instances/decision/supplier-leadtime-q4.md',
      content: [
        '---',
        'kind: instance',
        'skill: decision',
        'id: supplier-leadtime-q4',
        'title: "Raise Castings lead time to 17 days"',
        'status: proposed',
        'at: "2026-12-23"',
        'related: "[[supplier::sup-03]]"',
        '---',
        '',
        '## Recommendation',
        '',
        'Approve a 17-day planned lead time after the Q3 CUSUM alarm.',
      ].join('\n'),
      author: 'escurel-runner',
      status: 'open',
      reason: 'Castings averaged 17.2 days across the last 12 POs',
      base_sha256: '',
      created_at: '2026-12-23T20:00:00Z',
    };

    const brief = buildApprovalBrief(draft);
    expect(brief.verdict).toBe('create');
    expect(brief.verdictLabel).toBe('New Decision');
    expect(brief.approveLabel).toBe('Approve & Create');
    expect(brief.headline).toBe('Raise Castings lead time to 17 days');
    expect(brief.defaultTab).toBe('preview');
    expect(brief.effectSummary).toBe('Creates a new Decision with 3 fields.');
    expect(brief.reason).toBe('Castings averaged 17.2 days across the last 12 POs');
    expect(brief.keyFields.map((f) => f.key)).toEqual(['status', 'at', 'related']);
    expect(brief.boilerplateFields.map((f) => f.key)).toEqual(['kind', 'skill', 'id']);
    expect(brief.renderedBody).toContain('## Recommendation');
    expect(brief.renderedBody).not.toContain('kind: instance');
  });

  it('builds a conflict update brief with human-readable field & section summaries', () => {
    const draft: Draft = {
      ...baseDraft,
      draft_id: '01TESTUPD',
      target_page_id: 'markdown/instances/decision/win-verify-dec.md',
      content: '---\nkind: instance\nskill: decision\nid: win-verify-dec\ntitle: Link DuckDB statically\nstatus: active\n---\n\nUpdated rationale.',
      author: 'claude-desktop',
      status: 'open',
      reason: 'CI passed on Windows static DuckDB',
      base_sha256: 'abc123def456',
    };
    const diff: DiffDraftResponse = {
      ok: true,
      draft_id: '01TESTUPD',
      target_page_id: draft.target_page_id,
      exists: true,
      base_moved: true,
      run_id: 'r1',
      root_event_id: 'e1',
      frontmatter_changes: [
        { key: 'kind', from: 'instance', to: 'instance' },
        { key: 'status', from: 'proposed', to: 'active' },
      ],
      block_changes: [
        { anchor: 'rationale', kind: 'replace', preview: 'Static build verified with zero duckdb.dll imports.' },
      ],
      issues: [],
    };

    const brief = buildApprovalBrief(draft, diff, 'Link DuckDB statically');
    expect(brief.verdict).toBe('conflict');
    expect(brief.verdictLabel).toBe('Merge check needed');
    expect(brief.approveLabel).toBe('Approve & Apply');
    expect(brief.defaultTab).toBe('changes');
    expect(brief.effectSummary).toBe('Changes status (proposed → active) and 1 section.');
    expect(brief.keyFields).toHaveLength(1);
    expect(brief.keyFields[0]).toMatchObject({
      key: 'status',
      kind: 'changed',
      fromText: 'proposed',
      toText: 'active',
    });
    expect(brief.boilerplateFields.map((f) => f.key)).toEqual(['kind']);
    expect(brief.blockChanges[0]).toMatchObject({
      kindLabel: 'Updated',
      anchor: 'Rationale',
    });
  });

  it('extracts issue messages from { ok: false, issues } responses with fallback', () => {
    expect(
      draftDecisionError(
        { ok: false, issues: [{ message: 'base_sha256 conflict' }, { message: 'reload draft' }] },
        'Generic error',
      ),
    ).toBe('base_sha256 conflict; reload draft');
    expect(draftDecisionError({ ok: false, issues: [] }, 'Generic error')).toBe('Generic error');
    expect(draftDecisionError(undefined, 'Fallback')).toBe('Fallback');
  });
});
