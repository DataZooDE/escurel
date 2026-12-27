import { describe, expect, it } from 'vitest';
import {
  evaluateRunRoute,
  runnerIdentityLabel,
  runtimeDisplayName,
  runtimeSlug,
  userLabels,
} from '../../src/shared/routing';
import { buildRunView, collectRecentRuns } from '../../src/shared/runModel';
import { buildManualTriggerEvent } from '../../src/transport/types';
import type { Event as EscurelEvent, Runtime, Skill } from '../../src/shared/types';

function makeRuntime(overrides: Partial<Runtime> & Pick<Runtime, 'runner_id'>): Runtime {
  return {
    page_id: `markdown/instances/escurel-runtime/${overrides.runner_id}.md`,
    harnesses: [
      {
        name: 'claude',
        available: true,
        default_model: 'opus',
        thinking_levels: ['low', 'medium', 'high', 'max'],
      },
    ],
    labels: [],
    max_concurrent: 4,
    status: 'online',
    last_seen: '2026-12-26T05:00:00Z',
    age_s: 10,
    stale_after_s: 90,
    version: '0.15.0',
    live_runs: 0,
    ...overrides,
  };
}

function makeSkill(overrides: Partial<Skill> & Pick<Skill, 'id'>): Skill {
  return {
    description: overrides.id,
    required_frontmatter: [],
    optional_frontmatter: [],
    is_event_typed: false,
    visibility: 'public',
    owner_field: null,
    backend: { kind: 'markdown' },
    capabilities: { writable: true, granularity: 'page', search: 'hybrid', supports_crdt: false },
    layer: 'overlay',
    autonomy: 'review',
    ...overrides,
  };
}

describe('routing helpers', () => {
  it('derives runtime slugs and bounded runner:<slug> identity labels matching Rust runtime_slug', () => {
    expect(runtimeSlug('MacBook Air:8080')).toBe('macbook-air-8080');
    expect(runtimeSlug('___')).toBe('runner');
    expect(runnerIdentityLabel('MacBook Air')).toBe('runner:macbook-air');
    const longId = 'a'.repeat(80);
    const label = runnerIdentityLabel(longId);
    expect(label.startsWith('runner:')).toBe(true);
    expect(label.length).toBeLessThanOrEqual(64);
    expect(runnerIdentityLabel('mac-1', ['host:mac', 'runner:custom-slug'])).toBe('runner:custom-slug');
  });

  it('filters reserved system labels (runner:*, ledger:*, escurel:*) from user labels', () => {
    expect(
      userLabels([
        'runner:macbook-air',
        'ledger:abc123',
        'escurel:skill-improvement-v1',
        'host:mac',
        'tier:deep',
      ]),
    ).toEqual(['host:mac', 'tier:deep']);
  });

  it('resolves display_name fallback to runner_id', () => {
    expect(runtimeDisplayName({ runner_id: 'mac-1', display_name: 'MacBook Air' })).toBe('MacBook Air');
    expect(runtimeDisplayName({ runner_id: 'mac-1', display_name: '   ' })).toBe('mac-1');
    expect(runtimeDisplayName({ runner_id: 'mac-1' })).toBe('mac-1');
  });
});

describe('evaluateRunRoute', () => {
  const macAir = makeRuntime({
    runner_id: 'macbook-air',
    display_name: 'MacBook Air',
    default_harness: 'claude',
    default_thinking: 'high',
    labels: ['runner:macbook-air', 'host:mac', 'tier:deep'],
    allowed_models: ['*'],
    harnesses: [
      {
        name: 'claude',
        available: true,
        default_model: 'opus',
        thinking_levels: ['low', 'medium', 'high', 'max'],
      },
      {
        name: 'codex',
        available: true,
        default_model: 'gpt-5.4',
        thinking_levels: ['low', 'medium', 'high', 'max'],
      },
    ],
  });

  const bigFox = makeRuntime({
    runner_id: 'linux-bigfox',
    display_name: 'Linux BigFox',
    default_harness: 'codex',
    default_thinking: 'medium',
    labels: ['runner:linux-bigfox', 'host:linux'],
    allowed_models: ['gpt-5.4', 'o3'],
    harnesses: [
      {
        name: 'codex',
        available: true,
        default_model: 'gpt-5.4',
        thinking_levels: ['low', 'medium', 'high'],
      },
      {
        name: 'echo',
        available: true,
        thinking_levels: [],
      },
    ],
  });

  it('resolves Auto with 1 eligible runner to "Auto → <name> · <harness> · <model> · <thinking>"', () => {
    const res = evaluateRunRoute(makeSkill({ id: 'vendor' }), {}, [macAir]);
    expect(res.status).toBe('ready_auto_single');
    expect(res.tone).toBe('ok');
    expect(res.ctaMode).toBe('run');
    expect(res.summary).toBe('Auto → MacBook Air · claude · opus · high');
    expect(res.resolvedRunner?.runner_id).toBe('macbook-air');
    expect(res.hasOverrides).toBe(false);
  });

  it('resolves Auto with 2+ eligible runners to "Auto (2 eligible) ..."', () => {
    const res = evaluateRunRoute(makeSkill({ id: 'vendor' }), {}, [macAir, bigFox]);
    expect(res.status).toBe('ready_auto_multi');
    expect(res.tone).toBe('ok');
    expect(res.ctaMode).toBe('run');
    expect(res.summary).toContain('Auto (2 eligible)');
    expect(res.eligibleRunners).toHaveLength(2);
  });

  it('resolves Auto to single matching runner when skill.requires narrows eligibility', () => {
    const deepSkill = makeSkill({
      id: 'audit',
      requires: { labels: ['tier:deep'] },
    });
    const res = evaluateRunRoute(deepSkill, {}, [macAir, bigFox]);
    expect(res.status).toBe('ready_auto_single');
    expect(res.summary).toBe('Auto → MacBook Air · claude · opus · high');
    expect(res.resolvedRunner?.runner_id).toBe('macbook-air');
    const bigFoxOpt = res.runners.find((r) => r.runnerId === 'linux-bigfox');
    expect(bigFoxOpt?.compatible).toBe(false);
    expect(bigFoxOpt?.incompatibleReason).toBe('missing tier:deep');
  });

  it('flags unmet skill requires with offline matching runner age and Queue CTA', () => {
    const offlineMac = { ...macAir, status: 'stale', age_s: 840 };
    const deepSkill = makeSkill({
      id: 'audit',
      requires: { labels: ['tier:deep'] },
    });
    const res = evaluateRunRoute(deepSkill, {}, [offlineMac, bigFox]);
    expect(res.status).toBe('unroutable');
    expect(res.tone).toBe('warn');
    expect(res.ctaMode).toBe('queue');
    expect(res.summary).toContain('Requires tier:deep');
    expect(res.summary).toContain('MacBook Air');
    expect(res.summary).toContain('14m ago');
  });

  it('NEVER silently falls back when a pinned runner goes offline', () => {
    const offlineMac = { ...macAir, status: 'stopped', age_s: 300 };
    const res = evaluateRunRoute(
      makeSkill({ id: 'vendor' }),
      { runnerId: 'macbook-air' },
      [offlineMac, bigFox],
    );
    expect(res.status).toBe('pinned_offline');
    expect(res.tone).toBe('warn');
    expect(res.ctaMode).toBe('queue');
    expect(res.summary).toContain('MacBook Air (offline)');
    expect(res.resolvedRunner?.runner_id).toBe('macbook-air');
    expect(res.pinnedRunnerLabel).toBe('runner:macbook-air');
  });

  it('skips exclusive runners under Auto unless skill.requires asks for them, but admits explicit manual pin', () => {
    const exclusiveMac = { ...macAir, exclusive: true };
    const plainSkill = makeSkill({ id: 'vendor' });

    const autoRes = evaluateRunRoute(plainSkill, {}, [exclusiveMac]);
    expect(autoRes.status).toBe('unroutable');
    expect(autoRes.ctaMode).toBe('queue');

    const pinRes = evaluateRunRoute(plainSkill, { runnerId: 'macbook-air' }, [exclusiveMac]);
    expect(pinRes.status).toBe('ready_pinned');
    expect(pinRes.ctaMode).toBe('run');
    expect(pinRes.pinnedRunnerLabel).toBe('runner:macbook-air');

    const askedSkill = makeSkill({ id: 'deep', requires: { labels: ['tier:deep'] } });
    const askedAuto = evaluateRunRoute(askedSkill, {}, [exclusiveMac]);
    expect(askedAuto.status).toBe('ready_auto_single');
  });

  it('hard-disables CTA on skill.requires.invalid or harness conflict', () => {
    const badSkill = makeSkill({ id: 'broken', requires: { invalid: true } });
    const resInvalid = evaluateRunRoute(badSkill, {}, [macAir]);
    expect(resInvalid.status).toBe('invalid');
    expect(resInvalid.ctaMode).toBe('disabled');

    const claudeSkill = makeSkill({ id: 'strict', requires: { harness: 'claude' } });
    const resConflict = evaluateRunRoute(claudeSkill, { harness: 'codex' }, [macAir]);
    expect(resConflict.status).toBe('invalid');
    expect(resConflict.ctaMode).toBe('disabled');
  });

  it('adapts Model control policy for locked ([]), explicit list, and wildcard/absent allowed_models', () => {
    const lockedRunner = makeRuntime({
      runner_id: 'locked',
      display_name: 'Locked Box',
      allowed_models: [],
    });
    expect(evaluateRunRoute(makeSkill({ id: 'v' }), {}, [lockedRunner]).modelPolicy.mode).toBe('locked');
    expect(
      evaluateRunRoute(makeSkill({ id: 'v' }), { model: 'sonnet' }, [lockedRunner]).ctaMode,
    ).toBe('disabled');

    const selectEval = evaluateRunRoute(makeSkill({ id: 'v' }), { runnerId: 'linux-bigfox' }, [bigFox]);
    expect(selectEval.modelPolicy.mode).toBe('select');
    expect(selectEval.modelPolicy.options).toEqual(['gpt-5.4', 'o3']);

    const comboEval = evaluateRunRoute(makeSkill({ id: 'v' }), { runnerId: 'macbook-air' }, [macAir]);
    expect(comboEval.modelPolicy.mode).toBe('combobox');
    expect(comboEval.modelPolicy.options.length).toBeGreaterThan(0);
  });

  it('filters thinking policy by harness thinking_levels and marks non-thinking harnesses unsupported', () => {
    const echoEval = evaluateRunRoute(
      makeSkill({ id: 'v' }),
      { runnerId: 'linux-bigfox', harness: 'echo' },
      [bigFox],
    );
    expect(echoEval.thinkingPolicy.supported).toBe(false);
    expect(echoEval.thinkingPolicy.levels).toEqual([]);

    const echoWithThinking = evaluateRunRoute(
      makeSkill({ id: 'v' }),
      { runnerId: 'linux-bigfox', harness: 'echo', thinking: 'high' },
      [bigFox],
    );
    expect(echoWithThinking.status).toBe('invalid');
    expect(echoWithThinking.ctaMode).toBe('disabled');

    const codexEval = evaluateRunRoute(
      makeSkill({ id: 'v' }),
      { runnerId: 'linux-bigfox', harness: 'codex' },
      [bigFox],
    );
    expect(codexEval.thinkingPolicy.supported).toBe(true);
    expect(codexEval.thinkingPolicy.levels).toEqual(['low', 'medium', 'high']);
  });

  it('returns no_runner_online with canStartRunner when 0 runners are online', () => {
    const res = evaluateRunRoute(makeSkill({ id: 'vendor' }), {}, []);
    expect(res.status).toBe('no_runner_online');
    expect(res.tone).toBe('offline');
    expect(res.canStartRunner).toBe(true);
    expect(res.summary).toBe('No runner online');
  });
});

describe('buildManualTriggerEvent Wave 3 routing contract', () => {
  it('omits provenance.requires when Auto + default harness', () => {
    const ev = buildManualTriggerEvent({
      skill: 'vendor',
      pageId: 'instances/vendor/acme',
      mode: 'run',
    });
    expect(ev.provenance).toEqual({ manual: { mode: 'run' } });
  });

  it('mirrors explicit harness into provenance.requires.harness and puts runner:<slug> in requires.labels when pinned', () => {
    const ev = buildManualTriggerEvent({
      skill: 'vendor',
      pageId: 'instances/vendor/acme',
      mode: 'plan',
      harness: 'claude',
      model: 'opus',
      thinking: 'high',
      runnerId: 'MacBook Air',
    });
    expect(ev.provenance).toEqual({
      manual: {
        mode: 'plan',
        harness: 'claude',
        model: 'opus',
        thinking: 'high',
      },
      requires: {
        harness: 'claude',
        labels: ['runner:macbook-air'],
      },
    });
  });

  it('emits only requires.labels when runner is pinned without harness override', () => {
    const ev = buildManualTriggerEvent({
      skill: 'vendor',
      mode: 'run',
      runnerId: 'linux-bigfox',
    });
    expect(ev.provenance).toEqual({
      manual: { mode: 'run' },
      requires: { labels: ['runner:linux-bigfox'] },
    });
  });
});

describe('shared runModel Wave 3 additions', () => {
  it('collectRecentRuns lives in shared/runModel and extracts harness + rawStatus', () => {
    const events: EscurelEvent[] = [
      {
        event_id: 'e1',
        at: '2026-12-26T05:00:00Z',
        source: 'runner',
        mime: 'application/json',
        label_skill: 'escurel:run',
        instance_page_id: 'instances/vendor/acme',
        status: 'processed',
        title: 'run-finished',
        body: JSON.stringify({
          status: 'processed',
          harness: 'claude',
          model: 'opus',
          thinking: 'high',
          runner_id: 'macbook-air',
        }),
        provenance: {
          runner: {
            skill: 'vendor',
            harness: 'claude',
            model: 'opus',
            thinking: 'high',
            runner_id: 'macbook-air',
          },
        },
        kind: 'system',
        root_event_id: 'root-1',
        run_id: 'run-abc123',
      },
    ];
    const recent = collectRecentRuns(events);
    expect(recent).toHaveLength(1);
    expect(recent[0]).toMatchObject({
      runId: 'run-abc123',
      status: 'done',
      harness: 'claude',
      rawStatus: 'processed',
    });

    const view = buildRunView(undefined, events);
    expect(view.harness).toBe('claude');
    expect(view.model).toBe('opus');
    expect(view.thinking).toBe('high');
    expect(view.runnerId).toBe('macbook-air');
  });
});
