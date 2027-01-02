import type { Event as EscurelEvent, Skill } from '../../shared/types';
import { pageFile, pageSlug } from '../../shared/pageId';

export interface InboxOutboxItem {
  event_id: string;
  title: string;
  mime: string;
  status: string;
  delivery_state?: string;
  delivery_label?: string;
  action_label?: string;
  error?: string;
}

export interface InboxStatusBadge {
  label: string;
  tone: string;
  hint?: string;
}

export interface InboxBusyFlags {
  loading?: boolean;
  assigningId?: string;
  dismissingId?: string;
  creating?: boolean;
  harnessStartingFor?: string;
  triggeringEventKey?: string;
}

export interface InboxOutboxSummary {
  count: number;
  needsAttention: boolean;
  deliveryState: string;
  stateLabel: string;
  actionLabel: string;
  summary: string;
  more: string;
  firstError?: string;
}

export function isSystemSkillId(skillId: string): boolean {
  if (typeof skillId !== 'string') return false;
  return skillId === 'escurel' || skillId.startsWith('escurel:') || skillId.startsWith('escurel-');
}

export function isWritableMarkdownSkill(skill: Skill): boolean {
  return (
    !isSystemSkillId(skill.id) &&
    skill.backend?.kind === 'markdown' &&
    skill.capabilities?.writable === true
  );
}

export function titleFromInstanceOrPath(
  pageId: string,
  frontmatter?: Record<string, unknown>,
  slug?: string | null,
): string {
  if (frontmatter) {
    if (typeof frontmatter.title === 'string' && frontmatter.title.trim()) {
      return frontmatter.title.trim();
    }
    if (typeof frontmatter.name === 'string' && frontmatter.name.trim()) {
      return frontmatter.name.trim();
    }
  }
  const base = (slug && slug.trim()) || pageSlug(pageId) || pageFile(pageId) || pageId;
  return base
    .replace(/\.md$/i, '')
    .replace(/[_-]+/g, ' ')
    .replace(/\s+/g, ' ')
    .trim()
    .replace(/\b\w/g, (c) => c.toUpperCase());
}

export function diagTone(state: string): string {
  if (state === 'eligible' || state === 'ready' || state === 'processed') return 'ok';
  if (state === 'claimed') return 'accent';
  if (
    state === 'incomplete' ||
    state === 'unavailable' ||
    state === 'awaiting_assignment' ||
    state === 'queued'
  ) {
    return 'warn';
  }
  if (
    state === 'requirements_unmet' ||
    state === 'rejected' ||
    state === 'error' ||
    state === 'dead_letter'
  ) {
    return 'bad';
  }
  return 'accent';
}

export function humanizeSkillLabel(raw: string): string {
  return raw.replace(/[_-]+/g, ' ').replace(/\b\w/g, (c) => c.toUpperCase());
}

export function humanizeStatus(
  ev: EscurelEvent,
  diag: { state: string; reason?: string } | undefined,
  opts?: { hasSuggestedCandidate?: boolean; compactMobile?: boolean },
): InboxStatusBadge {
  const state = diag?.state ?? '';
  const compactMobile = Boolean(opts?.compactMobile);
  if (ev.status === 'processed' || state === 'processed') {
    return { label: 'Processed', tone: 'ok' };
  }
  if (state === 'claimed') {
    return { label: 'Agent working', tone: 'accent', hint: 'Agent working on this now…' };
  }
  if (state === 'recovering') {
    return {
      label: 'Recovering',
      tone: 'warn',
      hint:
        diag?.reason ||
        'Server recently restarted; waiting for the claim recovery window before picking up pre-restart events.',
    };
  }
  if (state === 'dead_letter' || state === 'error' || state === 'rejected') {
    return { label: 'Failed', tone: 'bad', ...(diag?.reason ? { hint: diag.reason } : {}) };
  }
  // Unassigned events always surface clean triage wording rather than backend admission jargon.
  if (!ev.instance_page_id && !ev.run_id) {
    if (opts?.hasSuggestedCandidate) {
      return { label: 'Match suggested', tone: 'teal' };
    }
    return { label: compactMobile ? 'Unsorted' : 'Needs assignment', tone: 'warn' };
  }
  if (state === 'eligible' || state === 'ready') {
    return { label: 'Ready', tone: 'ok' };
  }
  if (state === 'incomplete') {
    return { label: 'Incomplete', tone: 'warn', hint: 'Waiting for an eligible runner.' };
  }
  if (state === 'requirements_unmet' || state === 'unavailable') {
    return {
      label: 'Paused',
      tone: 'warn',
      hint: compactMobile
        ? 'Paused — waiting for runner.'
        : 'Paused — start the local runner to process this item.',
    };
  }
  return {
    label: ev.status === 'inbox' ? 'Waiting' : ev.status,
    tone: diagTone(state || ev.status),
  };
}

export function resolveTargetLabel(
  pageId: string,
  resolvedTitlesByPage: Readonly<Record<string, { title: string; skill: string }>>,
): string {
  const known = resolvedTitlesByPage[pageId];
  if (known) return known.title;
  return titleFromInstanceOrPath(pageId);
}

export function inboxBusyLabel(flags: InboxBusyFlags): string {
  if (flags.dismissingId) return 'Dismissing inbox item…';
  if (flags.assigningId) return 'Assigning inbox item…';
  if (flags.creating) return 'Creating record…';
  if (flags.harnessStartingFor) return 'Starting harness…';
  if (flags.triggeringEventKey) return 'Starting skill run…';
  return 'Loading inbox…';
}

export function formatInboxErrorMessage(errorMessage: string, compactMobile: boolean): string {
  if (compactMobile && /network|reset|fetch|timeout|ECONN/i.test(errorMessage)) {
    return "Couldn't reach your computer right now. Check your connection and try again.";
  }
  return errorMessage;
}

export function summarizeOutboxItems(items: readonly InboxOutboxItem[]): InboxOutboxSummary | null {
  if (!items.length) return null;
  const attentionItem = items.find((item) => item.delivery_state === 'needs_attention');
  const needsAttention = Boolean(attentionItem);
  const primary = attentionItem ?? items[0];
  const summary = items
    .slice(0, 2)
    .map((item) => item.title || item.event_id)
    .join(', ');
  const more = items.length > 2 ? ` +${items.length - 2} more` : '';
  const firstError = primary?.error || items.find((item) => item.error)?.error;
  return {
    count: items.length,
    needsAttention,
    deliveryState: needsAttention ? 'needs_attention' : primary?.delivery_state || 'saved_local',
    stateLabel: primary?.delivery_label || 'Saved on this phone',
    actionLabel: primary?.action_label || 'Retry',
    summary,
    more,
    ...(firstError ? { firstError } : {}),
  };
}
