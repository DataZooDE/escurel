import { describe, expect, it } from 'vitest';
import { groupInboxEvents } from '../../src/shared/inboxGrouping';
import type { Event as EscurelEvent } from '../../src/shared/types';

function makeEvent(over: Partial<EscurelEvent> & { event_id: string }): EscurelEvent {
  return {
    at: '2026-12-26T10:00:00Z',
    source: 'slack',
    mime: 'text/plain',
    label_skill: 'vendor',
    instance_page_id: null,
    status: 'inbox',
    title: over.event_id,
    body: 'body',
    provenance: null,
    kind: 'user',
    root_event_id: null,
    run_id: null,
    ...over,
  };
}

describe('groupInboxEvents', () => {
  it('groups events sharing non-empty provenance.conversation and keeps others as singletons', () => {
    const events: EscurelEvent[] = [
      makeEvent({
        event_id: 'e1',
        title: 'Initial supplier delay message',
        at: '2026-12-26T10:00:00Z',
        provenance: { conversation: 'thread-42' },
      }),
      makeEvent({
        event_id: 'e2',
        title: 'Standalone invoice alert',
        at: '2026-12-26T10:05:00Z',
        provenance: null,
      }),
      makeEvent({
        event_id: 'e3',
        title: 'Follow-up ETA update',
        at: '2026-12-26T10:10:00Z',
        provenance: { conversation: 'thread-42' },
      }),
      makeEvent({
        event_id: 'e4',
        title: 'Blank conversation string',
        at: '2026-12-26T09:50:00Z',
        provenance: { conversation: '   ' },
      }),
    ];

    const groups = groupInboxEvents(events);
    expect(groups).toHaveLength(3);

    const thread = groups.find((g) => g.conversationId === 'thread-42');
    expect(thread).toBeDefined();
    expect(thread!.count).toBe(2);
    expect(thread!.eventIds).toEqual(['e3', 'e1']);
    expect(thread!.latestTimestamp).toBe('2026-12-26T10:10:00Z');
    expect(thread!.representativeTitle).toBe('Follow-up ETA update');

    const singleton = groups.find((g) => g.key === 'e2');
    expect(singleton).toBeDefined();
    expect(singleton!.count).toBe(1);
    expect(singleton!.eventIds).toEqual(['e2']);
    expect(singleton!.representativeTitle).toBe('Standalone invoice alert');

    const blank = groups.find((g) => g.key === 'e4');
    expect(blank).toBeDefined();
    expect(blank!.count).toBe(1);
    expect(blank!.conversationId).toBeUndefined();
  });

  it('orders groups by latestTimestamp descending and handles empty input', () => {
    expect(groupInboxEvents([])).toEqual([]);
    const groups = groupInboxEvents([
      makeEvent({ event_id: 'old', at: '2026-12-25T08:00:00Z', provenance: { conversation: 'c-old' } }),
      makeEvent({ event_id: 'new', at: '2026-12-26T12:00:00Z' }),
      makeEvent({ event_id: 'mid', at: '2026-12-26T09:00:00Z', provenance: { conversation: 'c-old' } }),
    ]);
    expect(groups.map((g) => g.eventIds)).toEqual([['new'], ['mid', 'old']]);
  });

  it('falls back to event_id when title is null or empty', () => {
    const groups = groupInboxEvents([
      makeEvent({ event_id: 'e-notitle', title: null, at: null }),
    ]);
    expect(groups[0]?.representativeTitle).toBe('e-notitle');
    expect(groups[0]?.latestTimestamp).toBeNull();
  });
});
