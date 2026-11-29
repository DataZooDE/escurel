import { describe, expect, it, vi } from 'vitest';
import { improvementAvailability, improvementRequest, evaluationSections } from '../../src/runs/skillImprovement';
import type { RunView } from '../../src/shared/protocol';

const view: RunView & { runnerLedgerId?: string } = {
  runId: 'run-1', status: 'failed', tone: 'failed', attempts: [], plan: [], calls: [],
  runnerLedgerId: 'ledger-1', nextAfter: null, injections: [], skillChanged: false, harness: 'claude-code', model: 'sonnet',
  skillRevision: { pageId: 'markdown/skills/note.md', sha256: 'a'.repeat(64), hashKind: 'stored_markdown' },
};
const capability = { version: 1, evaluator: 'text-assertions-v1' };

describe('skill improvement uses existing run evidence and review', () => {
  it('requires a supporting gateway, human admin context, exact unchanged revision and explicit configuration', () => {
    expect(improvementAvailability(view, capability, 'admin')).toEqual({ available: true });
    expect(improvementAvailability(view, undefined, 'admin')).toMatchObject({ available: false, reason: expect.stringMatching(/gateway/i) });
    expect(improvementAvailability(view, capability, 'member')).toMatchObject({ available: false });
    expect(improvementAvailability({ ...view, skillRevision: undefined }, capability, 'admin')).toMatchObject({ available: false });
    expect(improvementAvailability({ ...view, skillChanged: true }, capability, 'admin')).toMatchObject({ available: false });
    expect(improvementAvailability({ ...view, skillChanged: undefined }, capability, 'admin')).toMatchObject({ available: false });
    expect(improvementAvailability({ ...view, model: undefined }, capability, 'admin')).toMatchObject({ available: false });
  });
  it('captures one bounded ordinary request without evaluation cases or an asserted passing receipt', () => {
    expect(improvementRequest(view, 'markdown/instances/escurel-evaluation-suite/suite.md', 'Correct the omitted greeting')).toEqual({
      label_skill: 'escurel-skill-improvement', instance_page_id: 'markdown/skills/note.md',
      title: 'Improve skill from run run-1', body: 'Correct the omitted greeting',
      provenance: { skill_improvement: { source_run_id: 'run-1', suite_page_id: 'markdown/instances/escurel-evaluation-suite/suite.md', max_attempts: 1 } },
    });
  });
  it('shows baseline/candidate evidence, regression, cost and source links through existing preview sections', () => {
    const sections = evaluationSections({ status: 'failed', reason: 'A regression failed', source_run_id: 'run-1', request_event_id: 'event-1',
      evaluation: { status: 'failed', cases: [{ id: 'greeting', baseline_pass: false, candidate_pass: true }, { id: 'privacy', baseline_pass: true, candidate_pass: false }], sample_count: 4, usage: { cost_usd: 0.03 }, assertions: 'PRIVATE', outputs: 'PRIVATE' },
    });
    const text = JSON.stringify(sections);
    for (const expected of ['Baseline', 'Candidate', 'Regression', '0.03', 'escurel.openRun', 'escurel.openThread']) expect(text).toContain(expected);
    expect(text).not.toContain('PRIVATE');
  });
  it('keeps unavailable, cancelled and stale evidence explicit and leaves ordinary drafts alone', () => {
    expect(evaluationSections(undefined)).toEqual([]);
    for (const status of ['unavailable', 'cancelled', 'stale']) {
      expect(JSON.stringify(evaluationSections({ status, reason: 'Evidence is unavailable' }))).toContain('Evidence is unavailable');
    }
  });
});

describe('request orchestration', () => {
  it('does not capture or read suites on an old gateway', async () => {
    const { proposeImprovement } = await import('../../src/runs/skillImprovement');
    const capture = vi.fn();
    const suites = vi.fn();
    await expect(proposeImprovement({ view, capability: undefined, admin: 'admin', subject: 'alice',
      listSuites: suites, pickSuite: vi.fn(), askRationale: vi.fn(), capture,
    })).rejects.toThrow(/gateway/i);
    expect(capture).not.toHaveBeenCalled();
    expect(suites).not.toHaveBeenCalled();
  });
  it('offers only caller-owned suite metadata and captures the selected suite after a correction', async () => {
    const { proposeImprovement } = await import('../../src/runs/skillImprovement');
    const capture = vi.fn().mockResolvedValue({ event_id: 'request-1' });
    const pickSuite = vi.fn(async (rows) => rows[0].page_id);
    const result = await proposeImprovement({ view, capability, admin: 'admin', subject: 'alice',
      listSuites: async () => [
        { page_id: 'owned', frontmatter: { owner: 'alice', title: 'Owner-reviewed', secret: 'PRIVATE' } },
        { page_id: 'other', frontmatter: { owner: 'bob' } },
      ], pickSuite, askRationale: async () => 'Fix the greeting', capture,
    });
    expect(pickSuite).toHaveBeenCalledWith([{ page_id: 'owned', title: 'Owner-reviewed' }]);
    expect(JSON.stringify(pickSuite.mock.calls)).not.toContain('PRIVATE');
    expect(capture).toHaveBeenCalledWith(expect.objectContaining({ provenance: { skill_improvement: { source_run_id: 'run-1', suite_page_id: 'owned', max_attempts: 1 } } }));
    expect(result?.event_id).toBe('request-1');
  });
});

it('renders the verified gateway receipt envelope and frozen hashes without leaking result extras', () => {
  const sections = evaluationSections({ status: 'passed', evaluation: {
    result: { sample_count: 2, usage: { cost_usd: 0.02 }, cases: [{ id: 'case1', baseline_pass: false, candidate_pass: true }], output: 'PRIVATE' },
    binding: { base_sha256: 'a'.repeat(64), candidate_sha256: 'b'.repeat(64), suite_sha256: 'c'.repeat(64), configuration_sha256: 'd'.repeat(64), evaluator_version: 'text-assertions-v1' },
  } });
  const text = JSON.stringify(sections);
  expect(text).toContain('case1');
  expect(text).toContain('0.02');
  expect(text).toContain('a'.repeat(64));
  expect(text).toContain('text-assertions-v1');
  expect(text).not.toContain('PRIVATE');
});

it('distinguishes a failed capability read from an unsupported old gateway', () => {
  expect(improvementAvailability(view, { readFailed: true }, 'admin')).toEqual({ available: false, reason: 'The skill improvement capability check failed. Refresh to retry.' });
});

it('refuses legacy source evidence without a retained runner ledger identity', () => {
  expect(improvementAvailability({ ...view, runnerLedgerId: undefined }, capability, 'admin')).toMatchObject({ available: false, reason: expect.stringMatching(/ledger/i) });
});
