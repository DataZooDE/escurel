import type { Event, InboxDiagnostics } from '../client';
import { pageSlug } from '../shared/pageId';
import { cleanText } from '../shared/untrustedText';
import type { InboxRowStatus } from '../api/types';

/**
 * An event's age matters more than its clock time in a queue you scan, so
 * the row carries "5m ago" rather than a timestamp. `now` is injectable
 * because a test that reads the wall clock is a test that fails at midnight.
 */
export function formatRelativeTime(at: string | null | undefined, now = Date.now()): string {
  if (!at) return '';
  const timestamp = new Date(at).getTime();
  if (Number.isNaN(timestamp)) return '';

  const diffSec = Math.floor((now - timestamp) / 1000);
  if (diffSec < 60) return 'just now';

  const diffMin = Math.floor(diffSec / 60);
  if (diffMin < 60) return `${diffMin}m ago`;

  const diffHours = Math.floor(diffMin / 60);
  if (diffHours < 24) return `${diffHours}h ago`;

  const diffDays = Math.floor(diffHours / 24);
  if (diffDays < 30) return `${diffDays}d ago`;

  const diffMonths = Math.floor(diffDays / 30);
  if (diffMonths < 12) return `${diffMonths}mo ago`;

  const diffYears = Math.floor(diffDays / 365);
  return `${diffYears}y ago`;
}

/** One inbox event as the tree shows it. */
export interface InboxRow {
  kind: 'event';
  event: Event;
  label: string;
  description: string;
  tooltip: string;
  pageId?: string;
  skillPageId?: string;
  body?: string | null;
  /** Set by a companion's decorator (api/inbox.ts); absent for a plain row. */
  status?: InboxRowStatus;
  badge?: string;
}

/**
 * The row is narrow and its END is what gets cut off, so the part that tells two rows apart comes
 * first: the page the event is about (or its title, or its id), with the skill that routes it as the
 * dimmed secondary text. The full sentence is the tooltip.
 */
export function inboxRow(event: Event, now?: number): InboxRow {
  const title = cleanText(event.title ?? '', 160);
  const slug = event.instance_page_id ? pageSlug(event.instance_page_id) : '';
  const skill = cleanText(event.label_skill, 80);
  const label = slug || title || event.event_id;

  const time = formatRelativeTime(event.at, now);
  const description = [skill, time].filter(Boolean).join(' · ');

  const headline = `${skill} · ${title || event.event_id}`;
  const where = [slug, time].filter(Boolean).join(' · ');

  return {
    kind: 'event',
    event,
    label,
    description,
    tooltip: where ? `${headline}\n${where}` : headline,
    pageId: event.instance_page_id ?? undefined,
    body: event.body,
  };
}

/**
 * Newest first (SPEC §3.2). `list_inbox` answers in id order, so the view
 * sorts; an undated capture sorts last rather than pretending to be old,
 * and the id breaks ties so the order never flickers between reads.
 */
export function sortEventsNewestFirst(events: Event[]): Event[] {
  return [...events].sort((a, b) => {
    const timeA = a.at ? new Date(a.at).getTime() : 0;
    const timeB = b.at ? new Date(b.at).getTime() : 0;
    if (timeA !== timeB) return timeB - timeA;
    return b.event_id.localeCompare(a.event_id);
  });
}

/** The whole inbox page as rows, newest first. */
export function buildInboxRows(events: Event[], now = Date.now(), diagnostics?: InboxDiagnostics): InboxRow[] {
  return sortEventsNewestFirst(events).map((event) => {
    const row = inboxRow(event, now);
    const detail = diagnostics?.events[event.event_id];
    // The server names the page that defines the skill, wherever it lies; only a page id is linked.
    const evidence = detail?.skill_page_id;
    if (evidence && /^markdown\/.+\.md$/.test(evidence) && !evidence.split('/').includes('..'))
      row.skillPageId = evidence;
    const checked = Date.parse(diagnostics?.checked_at ?? '');
    const stale = !Number.isFinite(checked) || now - checked > 90_000 || checked > now + 5_000;
    const states: Record<string, string> = {
      claimed: 'Claimed by a runner', eligible: 'Eligible · awaiting pickup',
      requirements_unmet: 'Requirements unmet', incomplete: 'Partial runtime visibility',
      unavailable: 'Diagnostics unavailable',
    };
    const status = !detail ? 'Diagnostics unavailable' : stale ? 'Diagnostics stale'
      : states[detail.state] ?? 'Diagnostics unavailable';
    row.description = [row.description, status].filter(Boolean).join(' · ');
    row.tooltip += `\n${status}`;
    if (detail && !stale) row.tooltip += `\n${cleanText(detail.reason, 400)}`;
    if (diagnostics) row.tooltip += `\nChecked: ${cleanText(diagnostics.checked_at, 40)} (${diagnostics.complete ? 'complete' : 'partial'} evidence)`;
    return row;
  });
}
