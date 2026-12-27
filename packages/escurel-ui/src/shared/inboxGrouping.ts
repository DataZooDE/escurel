import type { Event as EscurelEvent } from './types';

export interface InboxGroup {
  key: string;
  conversationId?: string;
  eventIds: string[];
  events: EscurelEvent[];
  count: number;
  latestTimestamp: string | null;
  representativeTitle: string;
}

function conversationOf(ev: EscurelEvent): string | undefined {
  const raw = ev.provenance?.conversation;
  if (typeof raw !== 'string') return undefined;
  const trimmed = raw.trim();
  return trimmed ? trimmed : undefined;
}

function timestampMs(at: string | null | undefined): number {
  if (!at) return Number.NEGATIVE_INFINITY;
  const parsed = Date.parse(at);
  return Number.isNaN(parsed) ? Number.NEGATIVE_INFINITY : parsed;
}

/**
 * Group inbox events sharing a non-empty `provenance.conversation`.
 * Events without a conversation stay singletons keyed by `event_id`.
 * Groups and events within each group are ordered newest-first by `at`.
 */
export function groupInboxEvents(events: readonly EscurelEvent[]): InboxGroup[] {
  if (events.length === 0) return [];

  const buckets = new Map<string, { conversationId?: string; events: EscurelEvent[]; order: number }>();
  let seq = 0;

  for (const ev of events) {
    const conv = conversationOf(ev);
    const key = conv ? `conv:${conv}` : ev.event_id;
    const existing = buckets.get(key);
    if (existing) {
      existing.events.push(ev);
    } else {
      buckets.set(key, {
        ...(conv ? { conversationId: conv } : {}),
        events: [ev],
        order: seq++,
      });
    }
  }

  const groups: Array<{ group: InboxGroup; sortMs: number; order: number }> = [];

  for (const [key, bucket] of buckets) {
    const sorted = bucket.events
      .map((ev, idx) => ({ ev, ms: timestampMs(ev.at), idx }))
      .sort((a, b) => {
        if (a.ms !== b.ms) return b.ms - a.ms;
        return a.idx - b.idx;
      });
    const orderedEvents = sorted.map((s) => s.ev);
    const latestWithTs = sorted.find((s) => s.ev.at)?.ev ?? null;
    const representativeTitle =
      orderedEvents.find((ev) => typeof ev.title === 'string' && ev.title.trim())?.title?.trim() ??
      orderedEvents[0]!.event_id;

    groups.push({
      group: {
        key,
        ...(bucket.conversationId ? { conversationId: bucket.conversationId } : {}),
        eventIds: orderedEvents.map((ev) => ev.event_id),
        events: orderedEvents,
        count: orderedEvents.length,
        latestTimestamp: latestWithTs?.at ?? null,
        representativeTitle,
      },
      sortMs: sorted[0]?.ms ?? Number.NEGATIVE_INFINITY,
      order: bucket.order,
    });
  }

  groups.sort((a, b) => {
    if (a.sortMs !== b.sortMs) return b.sortMs - a.sortMs;
    return a.order - b.order;
  });

  return groups.map((g) => g.group);
}
