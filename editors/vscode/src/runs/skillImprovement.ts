import type { CaptureEventRequest } from '../client';
import type { AugmentSectionData } from '../api/types';
import type { RunView } from '../shared/protocol';

const object = (value: unknown): Record<string, unknown> | undefined =>
  value && typeof value === 'object' && !Array.isArray(value) ? value as Record<string, unknown> : undefined;
const text = (value: unknown): string | undefined => typeof value === 'string' && value ? value : undefined;

export function improvementAvailability(view: RunView & { runnerLedgerId?: string }, capability: unknown, admin: string): { available: true } | { available: false; reason: string } {
  const marker = object(capability);
  let reason: string | undefined;
  if (marker?.readFailed === true) reason = 'The skill improvement capability check failed. Refresh to retry.';
  else if (marker?.version !== 1 || marker.evaluator !== 'text-assertions-v1') reason = 'This gateway does not support evaluated skill improvements.';
  else if (admin !== 'admin') reason = 'Skill improvement requires a human administrator.';
  else if (!view.skillRevision || view.skillRevision.hashKind !== 'stored_markdown') reason = 'The exact stored skill revision is unavailable for this run.';
  else if (view.skillChanged) reason = 'The skill has changed since this run. Select evidence from its current revision.';
  else if (view.skillChanged !== false) reason = 'The current skill revision could not be verified; evidence may be unavailable or access denied.';
  else if (!view.runnerLedgerId) reason = 'This run does not identify the runner ledger retaining its source evidence.';
  else if (!view.harness || !view.model) reason = 'This run does not record an explicit harness and model for comparable evaluation.';
  return reason ? { available: false, reason } : { available: true };
}

export function improvementRequest(view: RunView, suite: string, rationale: string): CaptureEventRequest {
  if (!view.skillRevision || !suite || !rationale.trim()) throw new Error('Select a source run, evaluation suite and correction first.');
  return {
    label_skill: 'escurel-skill-improvement', instance_page_id: view.skillRevision.pageId,
    title: `Improve skill from run ${view.runId}`, body: rationale.trim(),
    provenance: { skill_improvement: { source_run_id: view.runId, suite_page_id: suite, max_attempts: 1 } },
  };
}

/** Explicit allowlist: private assertions, fixtures and outputs never enter the review webview. */
export function evaluationSections(value: unknown): AugmentSectionData[] {
  const info = object(value);
  if (!info) return [];
  const envelope = object(info.evaluation);
  const evaluation = object(envelope?.result) ?? envelope;
  const binding = object(envelope?.binding);
  const status = text(info.status) ?? 'unavailable';
  const blocks: AugmentSectionData['blocks'] = [{ type: 'text', text: `${status}: ${text(info.reason) ?? (status === 'passed' ? 'The tested candidate is ready for an independent review; it is not active yet.' : 'The candidate cannot be promoted until its evaluation passes.')}` }];
  if (evaluation) {
    const usage = object(evaluation.usage);
    blocks.push({ type: 'facts', rows: [
      { label: 'Samples', value: typeof evaluation.sample_count === 'number' ? String(evaluation.sample_count) : 'Unavailable' },
      { label: 'Cost (USD)', value: typeof usage?.cost_usd === 'number' ? String(usage.cost_usd) : 'Unavailable' },
      { label: 'Input tokens', value: typeof usage?.input_tokens === 'number' ? String(usage.input_tokens) : 'Unavailable' },
      { label: 'Output tokens', value: typeof usage?.output_tokens === 'number' ? String(usage.output_tokens) : 'Unavailable' },
    ] });
    const cases = Array.isArray(evaluation.cases) ? evaluation.cases.slice(0, 50).map(object).filter((entry) => !!entry) : [];
    if (cases.length) blocks.push({ type: 'table', columns: ['Case', 'Baseline', 'Candidate', 'Regression'], rows: cases.map((entry) => [
      text(entry.id) ?? 'Case', entry.baseline_pass === true ? 'Pass' : entry.baseline_pass === false ? 'Fail' : 'Unavailable',
      entry.candidate_pass === true ? 'Pass' : entry.candidate_pass === false ? 'Fail' : 'Unavailable',
      entry.baseline_pass === true && entry.candidate_pass === false ? 'Yes' : 'No',
    ]) });
  }
  if (binding) blocks.push({ type: 'facts', rows: ['base_sha256', 'candidate_sha256', 'suite_sha256', 'configuration_sha256', 'evaluator_version'].map((key) => ({ label: key.replaceAll('_', ' '), value: text(binding[key]) ?? 'Unavailable' })) });
  const links: Extract<AugmentSectionData['blocks'][number], { type: 'list' }>['items'] = [];
  if (text(info.source_run_id)) links.push({ label: 'Source run', command: 'escurel.openRun', args: [info.source_run_id] });
  if (text(info.request_event_id)) links.push({ label: 'Improvement thread', command: 'escurel.openThread', args: [info.request_event_id] });
  if (links.length) blocks.push({ type: 'list', items: links });
  return [{ id: 'skill-improvement', title: 'Skill evaluation', blocks }];
}

export interface ImprovementFlow {
  view: RunView & { runnerLedgerId?: string };
  capability: unknown;
  admin: string;
  subject: string | undefined;
  listSuites(): Promise<{ page_id: string; frontmatter: Record<string, unknown> }[]>;
  pickSuite(rows: { page_id: string; title: string }[]): Promise<string | undefined>;
  askRationale(): Promise<string | undefined>;
  capture(request: CaptureEventRequest): Promise<{ event_id: string }>;
}

/** Selection happens before capture; only suite metadata crosses into the picker. */
export async function proposeImprovement(flow: ImprovementFlow): Promise<{ event_id: string } | undefined> {
  const availability = improvementAvailability(flow.view, flow.capability, flow.admin);
  if (!availability.available) throw new Error(availability.reason);
  if (!flow.subject) throw new Error('Sign in as the owner of an evaluation suite first.');
  const suites = (await flow.listSuites()).filter((row) => row.frontmatter.owner === flow.subject)
    .map((row) => ({ page_id: row.page_id, title: text(row.frontmatter.title) ?? row.page_id }));
  if (!suites.length) throw new Error('No evaluation suite owned by you is available. Create an owner-reviewed escurel-evaluation-suite first.');
  const suite = await flow.pickSuite(suites);
  if (!suite || !suites.some((row) => row.page_id === suite)) return undefined;
  const rationale = await flow.askRationale();
  if (!rationale?.trim()) return undefined;
  return flow.capture(improvementRequest(flow.view, suite, rationale));
}
