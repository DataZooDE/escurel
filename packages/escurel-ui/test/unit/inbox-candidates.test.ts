import { describe, expect, it } from 'vitest';
import type { Event as EscurelEvent, SearchHit, Skill } from '../../src/shared/types';
import {
  buildEventSearchQuery,
  buildNewRecordDraft,
  buildTriageCaptureRequest,
  buildTriageClipboardPrompt,
  extractIngestDocumentPageId,
  extractTriageParentId,
  extractWikilinks,
  parseHarnessTriageEvents,
  rankInboxCandidates,
} from '../../src/shared/inboxCandidates';

function makeEvent(over: Partial<EscurelEvent> = {}): EscurelEvent {
  return {
    event_id: 'evt-1',
    at: '2026-12-24T08:15:00Z',
    source: 'lead_time_monitor',
    mime: 'text/plain',
    label_skill: 'document',
    instance_page_id: null,
    status: 'inbox',
    title: 'CUSUM alarm: Castings (SUP-04)',
    body: 'PO-26412 took 21.4 days against 14.6 days planned.',
    provenance: null,
    kind: 'user',
    root_event_id: 'evt-1',
    run_id: null,
    ...over,
  };
}

function makeHit(over: Partial<SearchHit> = {}): SearchHit {
  return {
    page_id: 'markdown/instances/supplier/SUP-04.md',
    slug: 'SUP-04',
    skill: 'supplier',
    page_kind: 'instance',
    anchor: null,
    snippet: 'Castings supplier hit by furnace relining in Q3 2026.',
    score: 0.9,
    ...over,
  };
}

describe('inboxCandidates helpers', () => {
  it('builds a clean search query from plain text and JSON event bodies', () => {
    const plain = makeEvent({
      title: 'Prüfbericht Übermaß',
      body: '## Heading\n```sql\nSELECT 1;\n```\nMessabweichung an der Kühlmittelpumpe.',
    });
    const q1 = buildEventSearchQuery(plain);
    expect(q1).toContain('Prüfbericht Übermaß');
    expect(q1).toContain('Messabweichung an der Kühlmittelpumpe.');
    expect(q1).not.toContain('```');
    expect(q1).not.toContain('##');

    const jsonEv = makeEvent({
      mime: 'application/json',
      title: 'Drift Alert',
      body: JSON.stringify({
        code: 'E123',
        summary: 'Castings lead time spiked above threshold',
        message: 'Check furnace relining schedule',
        nested: { ignore: true },
      }),
    });
    const q2 = buildEventSearchQuery(jsonEv);
    expect(q2).toContain('Drift Alert');
    expect(q2).toContain('Castings lead time spiked above threshold');
    expect(q2).toContain('Check furnace relining schedule');
    expect(q2).not.toContain('{');
    expect(q2).not.toContain('"summary"');

    const longBody = 'word '.repeat(120);
    expect(buildEventSearchQuery(makeEvent({ title: 'Title', body: longBody })).length).toBeLessThanOrEqual(320);
  });

  it('extracts unique wikilinks without aliases or anchors', () => {
    const text =
      'See [[supplier::SUP-04|Castings]] and [[dashboard::q3-report#summary]] and again [[supplier::SUP-04]].';
    expect(extractWikilinks(text)).toEqual(['supplier::SUP-04', 'dashboard::q3-report']);
  });

  it('derives the uploaded document page id from ingest provenance blob_id', () => {
    expect(
      extractIngestDocumentPageId(
        makeEvent({
          source: 'ingest',
          label_skill: 'document',
          provenance: { blob_id: 'sha256:abcdef1234567890fedcba' },
        }),
      ),
    ).toBe('markdown/instances/document/doc-abcdef123456.md');

    expect(
      extractIngestDocumentPageId(
        makeEvent({
          source: 'ingest',
          label_skill: '',
          provenance: { blob_id: '0123456789abcdef' },
        }),
      ),
    ).toBe('markdown/instances/document/doc-0123456789ab.md');

    expect(extractIngestDocumentPageId(makeEvent({ source: 'webhook', provenance: { blob_id: 'sha256:abcdef123456' } }))).toBeUndefined();
    expect(extractIngestDocumentPageId(makeEvent({ source: 'ingest', provenance: { blob_id: 'short' } }))).toBeUndefined();
  });

  it('ranks, deduplicates, filters skills/system hits, and keeps ingest doc alongside semantic matches', () => {
    const ev = makeEvent({
      title: 'Prüfbericht Ofen-Neuzustellung & Übermaß',
      source: 'ingest',
      label_skill: 'document',
      provenance: { blob_id: 'sha256:f23564b72006959c86610cf' },
    });
    const hits: SearchHit[] = [
      makeHit({
        page_id: 'markdown/skills/supplier.md',
        skill: 'supplier',
        page_kind: 'skill',
        score: 99,
      }),
      makeHit({
        page_id: 'markdown/instances/escurel-agent/helper.md',
        skill: 'escurel-agent',
        page_kind: 'instance',
        score: 98,
      }),
      makeHit({
        page_id: 'markdown/instances/supplier/SUP-04.md',
        slug: 'SUP-04',
        skill: 'supplier',
        score: 0.72,
        similarity: 0.62,
        snippet: 'Lower score chunk',
        frontmatter_excerpt: { title: 'Castings (SUP-04)' },
      }),
      makeHit({
        page_id: 'markdown/instances/supplier/SUP-04.md',
        slug: 'SUP-04',
        skill: 'supplier',
        score: 0.88,
        similarity: 0.71,
        snippet: 'Castings supplier furnace relining disruption',
        frontmatter_excerpt: { title: 'Castings (SUP-04)' },
      }),
      makeHit({
        page_id: 'markdown/instances/disruption/furnace-relining.md',
        slug: 'furnace-relining',
        skill: 'disruption',
        score: 0.64,
        similarity: 0.51,
        frontmatter_excerpt: { title: 'Furnace Relining' },
      }),
      makeHit({
        page_id: 'markdown/instances/note/n1.md',
        slug: 'n1',
        skill: 'note',
        score: 0.5,
      }),
      makeHit({
        page_id: 'markdown/instances/note/n2.md',
        slug: 'n2',
        skill: 'note',
        score: 0.4,
      }),
    ];

    const ranked = rankInboxCandidates(ev, hits, {
      wikilinkPages: [{ pageId: 'markdown/instances/project/q3-risk.md', title: 'Q3 Risk Review', skill: 'project' }],
      ingestDoc: {
        pageId: 'markdown/instances/document/doc-f23564b72006.md',
        title: 'Prüfbericht Ofen-Neuzustellung & Übermaß',
        skill: 'document',
      },
    });

    expect(ranked.length).toBeLessThanOrEqual(4);
    expect(ranked[0]).toMatchObject({
      pageId: 'markdown/instances/project/q3-risk.md',
      title: 'Q3 Risk Review',
      confidence: 'high',
      source: 'wikilink',
      reason: 'Referenced in event',
    });
    expect(ranked.some((c) => c.pageId === 'markdown/instances/supplier/SUP-04.md' && c.snippet.includes('furnace relining'))).toBe(true);
    expect(ranked.some((c) => c.pageId === 'markdown/instances/document/doc-f23564b72006.md' && c.source === 'ingest_doc')).toBe(true);
    expect(ranked.some((c) => c.pageId === 'markdown/skills/supplier.md')).toBe(false);
    expect(ranked.some((c) => c.skill === 'escurel-agent')).toBe(false);
  });

  it('drops weak RRF hits that share only year/quarter tokens and strips inline wikilinks from snippets', () => {
    const unrelated = makeEvent({
      title: 'Q4 2026 Munich Office Lease Renewal',
      body: 'Landlord sent draft addendum for parking spaces and lobby HVAC fees.',
    });
    const rrfHits: SearchHit[] = [
      makeHit({
        page_id: 'markdown/instances/disruption/sea-freight-port-congestion.md',
        slug: 'sea-freight-port-congestion',
        score: 0.01639,
        snippet: 'Origin port congestion impacted [[supplier::SUP-05|Motors]] during late Q4 2025.',
        frontmatter_excerpt: { title: 'Motors origin port congestion' },
      }),
    ];
    expect(rankInboxCandidates(unrelated, rrfHits)).toEqual([]);

    const matched = makeEvent({
      title: 'CUSUM alarm: Castings (SUP-04)',
      body: 'Furnace relining pushed lead time to 21.4 days.',
    });
    const cleanHits = rankInboxCandidates(matched, [
      makeHit({
        page_id: 'markdown/instances/dashboard/castings-drift.md',
        slug: 'castings-drift',
        score: 0.01639,
        snippet: 'Following [[disruption::castings-furnace-relining|furnace relining]], [[supplier::SUP-04]] drifted.',
        frontmatter_excerpt: { title: 'Castings (SUP-04) Drift Investigation' },
      }),
    ]);
    expect(cleanHits).toHaveLength(1);
    expect(cleanHits[0]!.snippet).toBe('Following furnace relining, SUP 04 drifted.');
    expect(cleanHits[0]!.snippet).not.toContain('[[');

    const fmDoc = makeEvent({
      source: 'ingest',
      label_skill: 'document',
      title: 'Echter Prüfbericht Übermaß',
      body: '',
      provenance: { blob_id: 'sha256:abcdef1234567890' },
    });
    const fmHits = rankInboxCandidates(fmDoc, [
      makeHit({
        page_id: 'markdown/instances/document/doc-abcdef123456.md',
        slug: 'doc-abcdef123456',
        skill: 'document',
        score: 0.016,
        snippet: '--- title: Echter Prüfbericht Übermaß --- Echter Prüfbericht Kühlmittelpumpe im Werk Schwärzweg getestet.',
        frontmatter_excerpt: { title: 'Echter Prüfbericht Übermaß' },
      }),
    ], {
      ingestDoc: {
        pageId: 'markdown/instances/document/doc-abcdef123456.md',
        title: 'Echter Prüfbericht Übermaß',
        skill: 'document',
      },
    });
    expect(fmHits[0]!.snippet).toBe('Echter Prüfbericht Kühlmittelpumpe im Werk Schwärzweg getestet.');
    expect(fmHits[0]!.snippet).not.toContain('---');
  });

  it('extracts triage parent id and builds triage capture request + clipboard prompt', () => {
    const ev = makeEvent();
    const req = buildTriageCaptureRequest(ev, {
      skillId: 'document',
      mode: 'plan',
      harness: 'claude',
      linkedDocPageId: 'markdown/instances/document/doc-1234567890ab.md',
    });
    expect(req.label_skill).toBe('document');
    expect(req.source).toBe('workbench');
    expect(req.title).toBe('Triage: CUSUM alarm: Castings (SUP-04)');
    expect(req.provenance).toEqual({
      manual: { mode: 'plan', harness: 'claude' },
      requires: { harness: 'claude' },
      triage_for_event_id: 'evt-1',
    });
    expect(req.body).toContain('report_progress');
    expect(req.body).toContain('doc-1234567890ab.md');

    const helperEv = makeEvent({ provenance: req.provenance ?? null });
    expect(extractTriageParentId(helperEv)).toBe('evt-1');
    expect(extractTriageParentId(ev)).toBeUndefined();

    const prompt = buildTriageClipboardPrompt(ev, 'markdown/instances/document/doc-1234567890ab.md');
    expect(prompt).toContain('evt-1');
    expect(prompt).toContain('assign_event');
    expect(prompt).toContain('doc-1234567890ab.md');
  });

  it('parses harness triage lifecycle events and extracts candidate page_ids and wikilinks', () => {
    const events: EscurelEvent[] = [
      makeEvent({
        event_id: 'sys-1',
        kind: 'system',
        label_skill: 'escurel:run',
        title: 'run-started',
        root_event_id: 'helper-1',
        run_id: 'run-42',
        body: '{}',
      }),
      makeEvent({
        event_id: 'sys-2',
        kind: 'system',
        label_skill: 'escurel:run',
        title: 'run-progress',
        root_event_id: 'helper-1',
        run_id: 'run-42',
        body: JSON.stringify({
          plan: [
            { step: 'Best match: markdown/instances/supplier/SUP-04.md (matches furnace relining)' },
            { step: 'Secondary option: [[disruption::castings-furnace-relining]]' },
          ],
        }),
      }),
      makeEvent({
        event_id: 'sys-3',
        kind: 'system',
        label_skill: 'escurel:run',
        title: 'run-finished',
        root_event_id: 'helper-1',
        run_id: 'run-42',
        body: JSON.stringify({ summary: 'Recommend assigning to markdown/instances/supplier/SUP-04.md.' }),
      }),
    ];

    const state = parseHarnessTriageEvents('helper-1', events, { mode: 'plan', harness: 'claude' });
    expect(state.status).toBe('completed');
    expect(state.runId).toBe('run-42');
    expect(state.steps).toHaveLength(2);
    expect(state.summary).toContain('SUP-04.md');
    expect(state.suggestedCandidates.map((c) => c.pageId ?? c.wikilink)).toEqual([
      'markdown/instances/supplier/SUP-04.md',
      'disruption::castings-furnace-relining',
    ]);
  });

  it('marks dead_letter/failed run-finished as failed and never dumps raw JSON', () => {
    const failedEvents: EscurelEvent[] = [
      makeEvent({
        event_id: 'sys-f1',
        kind: 'system',
        label_skill: 'escurel:run',
        title: 'run-finished',
        root_event_id: 'helper-err',
        run_id: 'run-err',
        body: JSON.stringify({
          status: 'dead_letter',
          attempts: 1,
          summary: '',
          reason: 'permanent',
          error: 'harness "claude" exited with status Some(1): Not logged in · Please run /login',
        }),
      }),
    ];
    const failed = parseHarnessTriageEvents('helper-err', failedEvents, {
      mode: 'plan',
      harness: 'claude',
    });
    expect(failed.status).toBe('failed');
    expect(failed.summary).toBe(
      'harness "claude" exited with status Some(1): Not logged in · Please run /login',
    );
    expect(failed.summary).not.toContain('{"status":');

    const emptyPlanned: EscurelEvent[] = [
      makeEvent({
        event_id: 'sys-p1',
        kind: 'system',
        label_skill: 'escurel:run',
        title: 'run-finished',
        root_event_id: 'helper-p',
        run_id: 'run-p',
        body: JSON.stringify({
          status: 'planned',
          summary: '',
          plan: [{ step: 'Assign to [[supplier::SUP-04]]' }],
        }),
      }),
    ];
    const planned = parseHarnessTriageEvents('helper-p', emptyPlanned, {
      mode: 'plan',
      harness: 'claude',
    });
    expect(planned.status).toBe('completed');
    expect(planned.summary).toBeUndefined();
    expect(planned.steps).toEqual(['Assign to [[supplier::SUP-04]]']);
    expect(planned.suggestedCandidates.map((c) => c.wikilink)).toEqual(['supplier::SUP-04']);
  });

  it('builds a valid new record draft with German transliteration and required frontmatter', () => {
    const skill: Skill = {
      id: 'decision',
      description: 'Decision record',
      required_frontmatter: ['at', 'title', 'status'],
      optional_frontmatter: ['tags'],
      is_event_typed: false,
      visibility: 'public',
      owner_field: null,
      backend: { kind: 'markdown' },
      capabilities: { writable: true, granularity: 'page', search: 'hybrid', supports_crdt: false },
      layer: 'overlay',
      fields: [
        { name: 'at', kind: 'datetime', required: true },
        { name: 'title', kind: 'string', required: true },
        { name: 'status', kind: 'enum', required: true, values: ['active', 'superseded'] },
      ],
    };
    const ev = makeEvent({
      title: 'Prüfbericht Übermaß Größe',
      body: 'Messabweichung an der Kühlmittelpumpe.',
    });
    const draft = buildNewRecordDraft(skill, {
      title: 'Prüfbericht Übermaß Größe',
      event: ev,
      linkedDocPageId: 'markdown/instances/document/doc-f23564b72006.md',
    });
    expect(draft.pageId).toBe('markdown/instances/decision/pruefbericht-uebermass-groesse.md');
    expect(draft.content).toContain('kind: instance');
    expect(draft.content).toContain('id: pruefbericht-uebermass-groesse');
    expect(draft.content).toContain('skill: decision');
    expect(draft.content).toContain('status: active');
    expect(draft.content).toContain('at: ');
    expect(draft.content).toContain('[[document::doc-f23564b72006]]');
  });
});
