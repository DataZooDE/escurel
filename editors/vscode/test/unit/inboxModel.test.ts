import { describe, expect, it } from 'vitest';
import type { Event } from '../../src/client';
import {
  buildInboxRows,
  formatRelativeTime,
  inboxRow,
  sortEventsNewestFirst,
} from '../../src/views/inboxModel';
import { pageSlug } from '../../src/shared/pageId';
import { fixture } from './mockGateway';

const inboxFixture = (
  fixture('list_inbox').response as { result: { structuredContent: { events: Event[] } } }
).result.structuredContent.events;

describe('inboxModel', () => {
  const baseNow = new Date('2026-09-25T12:00:00Z').getTime();

  it('pageSlug reads flat and nested page ids, and keeps a name the skill does not prefix', () => {
    expect(pageSlug('markdown/instances/customer__alpina-biotech.md')).toBe('alpina-biotech');
    expect(pageSlug('markdown/instances/customer/alpina-biotech.md')).toBe('alpina-biotech');
    expect(pageSlug('markdown/skills/customer.md')).toBe('customer');
    // With the skill known, only that exact prefix is a separator.
    expect(pageSlug('markdown/instances/customer__acme.md', 'customer')).toBe('acme');
    expect(pageSlug('markdown/instances/other__acme.md', 'customer')).toBe('other__acme');
  });

  describe('formatRelativeTime', () => {
    it('formats seconds, minutes, hours, and days relative to now', () => {
      expect(formatRelativeTime(null, baseNow)).toBe('');
      expect(formatRelativeTime(undefined, baseNow)).toBe('');
      expect(formatRelativeTime('invalid-date', baseNow)).toBe('');

      // < 60s
      expect(formatRelativeTime('2026-09-25T11:59:30Z', baseNow)).toBe('just now');
      // minutes
      expect(formatRelativeTime('2026-09-25T11:45:00Z', baseNow)).toBe('15m ago');
      // hours
      expect(formatRelativeTime('2026-09-25T08:00:00Z', baseNow)).toBe('4h ago');
      // days
      expect(formatRelativeTime('2026-09-22T12:00:00Z', baseNow)).toBe('3d ago');
    });
  });

  describe('inboxRow', () => {
    it('formats an event with instance_page_id showing skill, title, slug, and relative time', () => {
      const event: Event = {
        event_id: 'ev-1',
        at: '2026-09-25T10:00:00Z',
        source: 'workbench',
        mime: 'text/plain',
        label_skill: 'customer',
        instance_page_id: 'markdown/instances/customer__alpina-biotech.md',
        status: 'inbox',
        title: 'New customer registration',
        body: 'Details here',
        provenance: null,
        kind: 'user',
        root_event_id: 'ev-1',
        run_id: null,
      };

      const row = inboxRow(event, baseNow);
      expect(row.kind).toBe('event');
      // What tells two rows apart comes FIRST (the row is narrow and the end is cut off); the skill
      // that routes it is the dimmed secondary text.
      expect(row.label).toBe('alpina-biotech');
      expect(row.description).toBe('customer · 2h ago');
      expect(row.tooltip).toBe('customer · New customer registration\nalpina-biotech · 2h ago');
      expect(row.pageId).toBe('markdown/instances/customer__alpina-biotech.md');
      expect(row.event).toBe(event);
    });

    it('formats an event without instance_page_id showing only relative time in description', () => {
      const event: Event = {
        event_id: 'ev-2',
        at: '2026-09-25T11:00:00Z',
        source: 'gmail',
        mime: 'message/rfc822',
        label_skill: 'email',
        instance_page_id: null,
        status: 'inbox',
        title: 'RFQ inquiry',
        body: 'Inquiry body',
        provenance: null,
        kind: 'user',
        root_event_id: 'ev-2',
        run_id: null,
      };

      const row = inboxRow(event, baseNow);
      expect(row.label).toBe('RFQ inquiry');
      expect(row.description).toBe('email · 1h ago');
      expect(row.pageId).toBeUndefined();
    });

    it('falls back to event_id when title is missing or empty', () => {
      const event: Event = {
        event_id: 'ev-3',
        at: '2026-09-25T11:30:00Z',
        source: 'agent',
        mime: null,
        label_skill: 'doc',
        instance_page_id: null,
        status: 'inbox',
        title: null,
        body: null,
        provenance: null,
        kind: 'user',
        root_event_id: null,
        run_id: null,
      };

      const row = inboxRow(event, baseNow);
      expect(row.label).toBe('ev-3');
      expect(row.description).toContain('doc');
    });
  });

  describe('sortEventsNewestFirst', () => {
    it('sorts events in descending order by `at` timestamp', () => {
      const e1: Event = { ...inboxFixture[0]!, event_id: 'e1', at: '2026-01-01T00:00:00Z' };
      const e2: Event = { ...inboxFixture[0]!, event_id: 'e2', at: '2026-03-01T00:00:00Z' };
      const e3: Event = { ...inboxFixture[0]!, event_id: 'e3', at: '2026-02-01T00:00:00Z' };

      const sorted = sortEventsNewestFirst([e1, e2, e3]);
      expect(sorted.map((e) => e.event_id)).toEqual(['e2', 'e3', 'e1']);
    });
  });

  describe('buildInboxRows', () => {
    it('maps and sorts the inbox fixture events newest first', () => {
      const rows = buildInboxRows(inboxFixture, baseNow);
      expect(rows.length).toBe(inboxFixture.length);
      expect(rows[0]!.event.event_id).toBe('01M38SJJEMTNW3XTYQ6YJDPJ36');
      expect(rows[0]!.label).toBe('alpina-biotech');
      expect(rows[0]!.description).toContain('customer');
      expect(rows[0]!.pageId).toBe('markdown/instances/customer__alpina-biotech.md');
    });
  });
});

describe('inbox eligibility snapshots', () => {
  const now = Date.parse('2026-11-29T12:00:00Z');
  const event = inboxFixture[0]!;
  it('shows a bounded batch reason without changing event status', () => {
    const rows = buildInboxRows([event], now, {
      checked_at: new Date(now).toISOString(), complete: true,
      events: { [event.event_id]: { state: 'requirements_unmet', reason: 'Required labels: has:sap-gui' } },
    });
    expect(rows[0]!.description).toContain('Requirements unmet');
    expect(rows[0]!.tooltip).toContain('has:sap-gui');
    expect(rows[0]!.event).toBe(event);
  });
  it('distinguishes older gateways and stale snapshots from a scheduling verdict', () => {
    expect(buildInboxRows([event], now)[0]!.description).toContain('Diagnostics unavailable');
    const rows = buildInboxRows([event], now, {
      checked_at: '2026-11-28T12:00:00Z', complete: true,
      events: { [event.event_id]: { state: 'eligible', reason: 'A visible runtime matches' } },
    });
    expect(rows[0]!.description).toContain('Diagnostics stale');
    expect(rows[0]!.description).not.toContain('Eligible');
  });
});
