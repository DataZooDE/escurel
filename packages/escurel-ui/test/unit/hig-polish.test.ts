import { describe, expect, it } from 'vitest';
import { buildApprovalBrief, formatApprovalFieldValue } from '../../src/shared/draftSummary';
import { formatShortDate } from '../../src/shared/time';
import { isDuplicateDocumentBody } from '../../src/components/page-as-ui/page-as-ui';
import { buildThreadGraph } from '../../src/components/runs-panel/runs-panel';

describe('Apple HIG polish helpers', () => {
  it('suppresses duplicate document body when preview chunks contain the same text', () => {
    const preview = {
      kind: 'document' as const,
      readOnly: true as const,
      total: 1,
      truncated: false,
      chunks: [
        {
          anchor: 'c1',
          text: '# Prüfbericht Übermaß\n\nMessabweichung an der Kühlmittelpumpe auf Dreherei-Linie-1.',
        },
      ],
    };
    const dupBody =
      '---\ntitle: Prüfbericht Übermaß\n---\n\n# Prüfbericht Übermaß\n\nMessabweichung an der Kühlmittelpumpe auf Dreherei-Linie-1.';
    expect(isDuplicateDocumentBody(dupBody, preview)).toBe(true);
    expect(isDuplicateDocumentBody('---\ntitle: Prüfbericht\n---\n', preview)).toBe(true);
    expect(
      isDuplicateDocumentBody(
        'Eigene Notiz: Rücksprache mit Lieferant SUP-04 am Freitag vereinbart.',
        preview,
      ),
    ).toBe(false);
    expect(isDuplicateDocumentBody(dupBody, undefined)).toBe(false);
  });

  it('formats *_eur values and surfaces summary as hero subtitle on new drafts', () => {
    expect(formatApprovalFieldValue('impact_eur', '12400')).toBe('€12,400');
    expect(formatApprovalFieldValue('impact_eur', '12400.5')).toBe('€12,400.5');
    expect(formatApprovalFieldValue('supplier', '[[supplier::SUP-04]]')).toBe(
      '[[supplier::SUP-04]]',
    );

    const brief = buildApprovalBrief({
      draft_id: '01DRAFT',
      target_page_id: 'markdown/instances/decision/sup-04-lead-time.md',
      status: 'open',
      author: 'anonymous',
      created_at: '2026-12-23T22:44:31Z',
      content_sha256: 'abc',
      base_sha256: null,
      event_id: null,
      reason: null,
      decided_by: null,
      changeset_id: null,
      base_version: null,
      run_id: null,
      root_event_id: null,
      content: [
        '---',
        'title: Raise SUP-04 planned lead time to 18.1 d',
        'summary: Adjust ERP planning parameter following furnace relining drift.',
        'impact_eur: 12400',
        '---',
        '',
        'Detailed rationale for SUP-04.',
      ].join('\n'),
    });
    expect(brief.isNewPage).toBe(true);
    expect(brief.effectSummary).toBe(
      'Adjust ERP planning parameter following furnace relining drift.',
    );
    const impact = brief.keyFields.find((f) => f.key === 'impact_eur');
    expect(impact?.label).toBe('Impact (EUR)');
    expect(brief.keyFields.some((f) => f.key === 'summary')).toBe(false);
  });

  it('resolves contradictory waiting event state when child run is done', () => {
    const graph = buildThreadGraph('ev-1', [
      { id: 'ev-1', type: 'event', parent: null, state: 'inbox', title: 'Prüfbericht' },
      { id: 'run-1', type: 'run', parent: 'ev-1', state: 'done', title: 'Run 1' },
    ]);
    const evNode = graph.view.nodes.find((n) => n.id === 'ev-1');
    const runNode = graph.view.nodes.find((n) => n.id === 'run-1');
    expect(evNode?.state).toBe('processed');
    expect(evNode?.chips[0]?.text).not.toBe('waiting');
    expect(runNode?.chips[0]?.text).toBe('done');
  });

  it('formats concise short UTC dates for compact sidebar rows', () => {
    expect(formatShortDate('2026-12-23T22:44:31Z')).toBe('Dec 23, 22:44');
    expect(formatShortDate('2026-01-05 09:07:02.123456')).toBe('Jan 5, 09:07');
    expect(formatShortDate(undefined)).toBe('');
  });
});
