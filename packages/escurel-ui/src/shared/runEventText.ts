import type { Event } from './types';
import { formatDuration } from './time';
import { cleanBlock } from './untrustedText';
import { bodyOf } from './runModel';
import { statusWord } from './runWording';

const MAX = 600;

function text(value: unknown): string {
  return typeof value === 'string' ? cleanBlock(value, MAX).trim() : '';
}

/** An event as one sentence for the event log; empty when its body says nothing. */
export function describeRunEvent(event: Event): string {
  const raw = (event.body ?? '').trim();
  if (event.label_skill !== 'escurel:run') {
    return raw === '{}' || raw === '[]' || raw === 'null' ? '' : cleanBlock(raw, MAX);
  }
  const body = bodyOf(event);
  switch (event.title) {
    case 'run-started':
      return 'Run started.';
    case 'run-attempt': {
      const outcome = text(body.outcome) || 'ended';
      const took = formatDuration(body.started_at, body.ended_at);
      const error = text(body.error);
      return `Attempt ${typeof body.attempt === 'number' ? body.attempt : '?'} ${outcome}${took ? ` after ${took}` : ''}${error ? `: ${error}` : '.'}`;
    }
    case 'run-finished': {
      const status = text(body.status);
      const detail = text(body.summary) || text(body.reason) || text(body.error);
      return [`Run ${status ? statusWord(status) : 'finished'}.`, detail].filter(Boolean).join(' ');
    }
    case 'run-progress': {
      const steps = Array.isArray(body.plan) ? (body.plan as Array<Record<string, unknown> | null>) : [];
      const done = steps.filter((s) => s?.status === 'completed').length;
      return steps.length ? `Progress: ${done} of ${steps.length} steps done.` : 'The agent reported progress.';
    }
    case 'run-inject':
      return text(body.text) ? `Message to the agent: ${text(body.text)}` : 'A message was sent to the agent.';
    default:
      return text(body.summary) || text(body.reason);
  }
}

/** True when the raw body holds more than the sentence shows, so a reader can open it. */
export function hasRawBody(event: Event): boolean {
  const raw = (event.body ?? '').trim();
  return raw.startsWith('{') && raw !== '{}';
}
