import type { Runtime, RuntimeHarness, Skill, SkillRequires, ThinkingLevel } from './types';

export const THINKING_LEVELS: readonly ThinkingLevel[] = ['low', 'medium', 'high', 'max'] as const;

const MODEL_SYNTAX_RE = /^[A-Za-z0-9._:/@-]{1,128}$/;

const NON_THINKING_HARNESSES = new Set(['echo', 'muse', 'delegate']);

export const MODEL_PRESETS_BY_HARNESS: Readonly<Record<string, readonly string[]>> = {
  claude: ['opus', 'sonnet', 'haiku'],
  'claude-code': ['opus', 'sonnet', 'haiku'],
  codex: ['gpt-5.4', 'gpt-5.3-codex', 'o3'],
  gemini: ['gemini-3-pro-preview', 'gemini-2.5-pro', 'gemini-2.5-flash'],
  'gemini-vertex': ['gemini-3-pro-preview', 'gemini-2.5-pro', 'gemini-2.5-flash'],
  agy: ['opus', 'sonnet', 'gemini-2.5-pro'],
  'openai-compatible': ['gpt-5', 'qwen3-coder-plus'],
  alibaba: ['qwen3-coder-plus', 'qwen3-max'],
  hetzner: ['gpt-5', 'qwen3-coder-plus'],
};

export interface RunTargetSelection {
  /** Absent/empty = Auto; otherwise exact `runner_id` of a pinned runner. */
  runnerId?: string;
  /** Absent/empty = inherit default; otherwise explicit harness name. */
  harness?: string;
  /** Absent/empty = inherit default; otherwise explicit model override. */
  model?: string;
  /** Absent/empty = inherit default; otherwise explicit canonical thinking level. */
  thinking?: ThinkingLevel;
}

export type ModelControlMode = 'locked' | 'select' | 'combobox';

export interface ModelControlPolicy {
  mode: ModelControlMode;
  options: string[];
  invalidReason?: string;
}

export interface ThinkingControlPolicy {
  supported: boolean;
  levels: ThinkingLevel[];
  reason?: string;
  invalidReason?: string;
}

export type RouteStatus =
  | 'ready_auto_single'
  | 'ready_auto_multi'
  | 'ready_pinned'
  | 'no_runner_online'
  | 'pinned_offline'
  | 'unroutable'
  | 'invalid';

export type RouteTone = 'ok' | 'warn' | 'error' | 'offline';
export type RouteCtaMode = 'run' | 'queue' | 'disabled';

export interface RunnerOptionEval {
  runnerId: string;
  displayName: string;
  runtime: Runtime;
  online: boolean;
  compatible: boolean;
  autoEligible: boolean;
  incompatibleReason?: string;
  offlineAge?: string;
  defaultHarness?: string;
  defaultModel?: string;
  defaultThinking?: ThinkingLevel;
  availableHarnesses: RuntimeHarness[];
}

export interface RunRouteEvaluation {
  status: RouteStatus;
  tone: RouteTone;
  ctaMode: RouteCtaMode;
  summary: string;
  detail?: string;
  canStartRunner: boolean;
  eligibleRunners: Runtime[];
  resolvedRunner?: Runtime;
  runners: RunnerOptionEval[];
  harnessChoices: RuntimeHarness[];
  effectiveHarness?: string;
  effectiveModel?: string;
  effectiveThinking?: ThinkingLevel;
  modelPolicy: ModelControlPolicy;
  thinkingPolicy: ThinkingControlPolicy;
  hasOverrides: boolean;
  pinnedRunnerLabel?: string;
  pinnedMissingOrOffline?: { runnerId: string; displayName: string; offlineAge?: string };
}

/** Exact match of `escurel_types::runtime::runtime_slug`. */
export function runtimeSlug(runnerId: string): string {
  let slug = '';
  for (const ch of runnerId) {
    const c = ch.toLowerCase();
    if ((c >= 'a' && c <= 'z') || (c >= '0' && c <= '9')) {
      slug += c;
    } else if (!slug.endsWith('-')) {
      slug += '-';
    }
  }
  const trimmed = slug.replace(/^-+|-+$/g, '');
  return trimmed || 'runner';
}

/**
 * Reserved runner identity label (`runner:<slug>`, <= 64 chars).
 * Prefers an advertised `runner:*` label from `runtime.labels` when present.
 */
export function runnerIdentityLabel(runnerId: string, labels?: readonly string[]): string {
  const advertised = labels?.find((l) => l.startsWith('runner:') && l.length > 'runner:'.length);
  if (advertised) return advertised;
  return `runner:${runtimeSlug(runnerId).slice(0, 57)}`;
}

/** True for reserved/system routing labels hidden from user-facing label chips. */
export function isSystemLabel(label: string): boolean {
  const clean = label.trim().toLowerCase();
  return clean.startsWith('runner:') || clean.startsWith('ledger:') || clean.startsWith('escurel:');
}

/** Filter out reserved system labels (`runner:*`, `ledger:*`, `escurel:*`). */
export function userLabels(labels?: readonly string[]): string[] {
  return (labels ?? []).map((l) => l.trim()).filter((l) => l.length > 0 && !isSystemLabel(l));
}

/** Human-friendly runner display name, falling back to `runner_id`. */
export function runtimeDisplayName(runtime: Pick<Runtime, 'runner_id' | 'display_name'>): string {
  const name = runtime.display_name?.trim();
  return name || runtime.runner_id;
}

export function thinkingLabel(level?: ThinkingLevel | string | null): string {
  switch ((level ?? '').toLowerCase()) {
    case 'low':
      return 'Low';
    case 'medium':
      return 'Medium';
    case 'high':
      return 'High';
    case 'max':
      return 'Max';
    default:
      return 'Default';
  }
}

export function formatOfflineAge(
  runtime: Pick<Runtime, 'age_s' | 'last_seen'>,
  nowMs: number = Date.now(),
): string {
  let secs = typeof runtime.age_s === 'number' && Number.isFinite(runtime.age_s) ? runtime.age_s : undefined;
  if (secs === undefined && runtime.last_seen) {
    const parsed = Date.parse(runtime.last_seen);
    if (!Number.isNaN(parsed)) secs = Math.max(0, Math.floor((nowMs - parsed) / 1000));
  }
  if (secs === undefined || secs < 0) return '';
  if (secs < 60) return `${Math.max(1, Math.floor(secs))}s ago`;
  const mins = Math.floor(secs / 60);
  if (mins < 60) return `${mins}m ago`;
  const hours = Math.floor(mins / 60);
  if (hours < 24) return `${hours}h ago`;
  return `${Math.floor(hours / 24)}d ago`;
}

export function modelPresetsForHarness(harness?: string): string[] {
  const key = (harness ?? '').trim().toLowerCase();
  if (!key) return ['opus', 'sonnet', 'gpt-5.4', 'gemini-2.5-pro'];
  const exact = MODEL_PRESETS_BY_HARNESS[key];
  if (exact) return [...exact];
  return [];
}

function availableHarnessesOf(runtime: Runtime): RuntimeHarness[] {
  return (runtime.harnesses ?? []).filter((h) => h.available !== false && Boolean(h.name?.trim()));
}

function defaultHarnessOf(runtime: Runtime): string | undefined {
  const available = availableHarnessesOf(runtime);
  const declared = runtime.default_harness?.trim();
  if (declared && available.some((h) => h.name === declared)) return declared;
  return available[0]?.name ?? declared ?? runtime.harnesses?.[0]?.name;
}

function harnessEntryOf(runtime: Runtime | undefined, name: string | undefined): RuntimeHarness | undefined {
  if (!runtime || !name) return undefined;
  return (runtime.harnesses ?? []).find((h) => h.name === name);
}

function runtimeHasLabel(runtime: Runtime, label: string): boolean {
  if ((runtime.labels ?? []).includes(label)) return true;
  if (label.startsWith('runner:')) {
    return runnerIdentityLabel(runtime.runner_id, runtime.labels) === label;
  }
  return false;
}

function skillAsksForRunner(skillReq: SkillRequires | undefined, runtime: Runtime): boolean {
  if (!skillReq || skillReq.invalid) return false;
  const reqLabels = (skillReq.labels ?? []).map((l) => l.trim()).filter(Boolean);
  if (reqLabels.some((l) => runtimeHasLabel(runtime, l))) return true;
  const reqHarness = skillReq.harness?.trim();
  if (reqHarness) {
    const offered = availableHarnessesOf(runtime).map((h) => h.name);
    const primary = defaultHarnessOf(runtime);
    if (offered.includes(reqHarness) && primary !== reqHarness) return true;
  }
  return false;
}

function checkRunnerCompatibility(
  runtime: Runtime,
  requiredHarness: string | undefined,
  requiredLabels: readonly string[],
): { compatible: boolean; reason?: string } {
  const missingLabels = requiredLabels.filter((l) => !runtimeHasLabel(runtime, l));
  if (missingLabels.length > 0) {
    return { compatible: false, reason: `missing ${missingLabels.join(', ')}` };
  }
  if (requiredHarness) {
    const entry = (runtime.harnesses ?? []).find((h) => h.name === requiredHarness);
    if (!entry) {
      return { compatible: false, reason: `no ${requiredHarness}` };
    }
    if (entry.available === false) {
      const err = (entry.probe_error ?? '').toLowerCase();
      if (err.includes('login') || err.includes('auth')) {
        return { compatible: false, reason: `${requiredHarness} login required` };
      }
      return { compatible: false, reason: `${requiredHarness} unavailable` };
    }
  }
  return { compatible: true };
}

function resolveModelPolicy(
  resolvedRunner: Runtime | undefined,
  eligibleRunners: readonly Runtime[],
  effectiveHarness: string | undefined,
  selectedModel: string | undefined,
): ModelControlPolicy {
  const cleanModel = selectedModel?.trim();
  if (cleanModel && !MODEL_SYNTAX_RE.test(cleanModel)) {
    return {
      mode: 'combobox',
      options: modelPresetsForHarness(effectiveHarness),
      invalidReason: 'Model names may only contain letters, digits, and . _ : / @ - (max 128 chars)',
    };
  }

  const target = resolvedRunner ?? (eligibleRunners.length === 1 ? eligibleRunners[0] : undefined);
  const allowed = target?.allowed_models;
  if (Array.isArray(allowed)) {
    if (allowed.length === 0) {
      return {
        mode: 'locked',
        options: [],
        ...(cleanModel ? { invalidReason: 'Model overrides are locked by runner' } : {}),
      };
    }
    if (allowed.includes('*')) {
      return {
        mode: 'combobox',
        options: modelPresetsForHarness(effectiveHarness),
      };
    }
    const unique = [...new Set(allowed.map((m) => m.trim()).filter(Boolean))];
    return {
      mode: 'select',
      options: unique,
      ...(cleanModel && !unique.includes(cleanModel)
        ? {
            invalidReason: `Model "${cleanModel}" is not allowed on ${runtimeDisplayName(target!)}`,
          }
        : {}),
    };
  }

  // When Auto spans 2+ runners, check if every eligible runner explicitly locks models.
  if (!target && eligibleRunners.length > 0) {
    const allLocked = eligibleRunners.every(
      (r) => Array.isArray(r.allowed_models) && r.allowed_models.length === 0,
    );
    if (allLocked) {
      return {
        mode: 'locked',
        options: [],
        ...(cleanModel ? { invalidReason: 'Model overrides are locked by runner' } : {}),
      };
    }
  }

  return {
    mode: 'combobox',
    options: modelPresetsForHarness(effectiveHarness),
  };
}

function resolveThinkingPolicy(
  resolvedRunner: Runtime | undefined,
  eligibleRunners: readonly Runtime[],
  effectiveHarness: string | undefined,
  selectedThinking: ThinkingLevel | undefined,
): ThinkingControlPolicy {
  const harnessName = effectiveHarness?.trim();
  let levels: ThinkingLevel[] | undefined;

  if (resolvedRunner && harnessName) {
    const entry = harnessEntryOf(resolvedRunner, harnessName);
    if (Array.isArray(entry?.thinking_levels)) {
      levels = entry.thinking_levels.filter((l): l is ThinkingLevel =>
        (THINKING_LEVELS as readonly string[]).includes(l),
      );
    }
  } else if (harnessName && eligibleRunners.length > 0) {
    const matchingEntries = eligibleRunners
      .map((r) => harnessEntryOf(r, harnessName))
      .filter((h): h is RuntimeHarness => Boolean(h));
    const explicitLists = matchingEntries
      .map((h) => h.thinking_levels)
      .filter((l): l is ThinkingLevel[] => Array.isArray(l));
    if (explicitLists.length > 0) {
      const union = new Set<ThinkingLevel>();
      for (const list of explicitLists) {
        for (const lvl of list) {
          if ((THINKING_LEVELS as readonly string[]).includes(lvl)) union.add(lvl);
        }
      }
      levels = THINKING_LEVELS.filter((l) => union.has(l));
    }
  }

  if (levels === undefined) {
    if (harnessName && NON_THINKING_HARNESSES.has(harnessName.toLowerCase())) {
      levels = [];
    } else {
      levels = [...THINKING_LEVELS];
    }
  }

  if (levels.length === 0) {
    const reason = harnessName
      ? `${harnessName} does not support thinking levels`
      : 'Harness does not support thinking levels';
    return {
      supported: false,
      levels: [],
      reason,
      ...(selectedThinking ? { invalidReason: reason } : {}),
    };
  }

  if (selectedThinking && !levels.includes(selectedThinking)) {
    return {
      supported: true,
      levels,
      invalidReason: `${harnessName || 'Harness'} does not support thinking "${selectedThinking}"`,
    };
  }

  return { supported: true, levels };
}

function deduplicateHarnesses(runners: readonly Runtime[]): RuntimeHarness[] {
  const byName = new Map<string, RuntimeHarness>();
  for (const r of runners) {
    for (const h of availableHarnessesOf(r)) {
      if (!byName.has(h.name)) byName.set(h.name, h);
    }
  }
  return [...byName.values()];
}

function formatSummaryTokens(parts: Array<string | undefined>): string {
  return parts.map((p) => p?.trim()).filter(Boolean).join(' · ');
}

/**
 * Pure preflight routing evaluator backing `<escurel-run-target>`.
 * Deterministic mirror of the runner's admission, precedence, and allow-list rules.
 */
export function evaluateRunRoute(
  skill: Pick<Skill, 'id' | 'harness' | 'model' | 'thinking' | 'requires'> | undefined,
  selection: RunTargetSelection,
  runtimes: readonly Runtime[],
  nowMs: number = Date.now(),
): RunRouteEvaluation {
  const pinnedId = selection.runnerId?.trim() || undefined;
  const selectedHarness = selection.harness?.trim() || undefined;
  const selectedModel = selection.model?.trim() || undefined;
  const selectedThinking = selection.thinking || undefined;
  const hasOverrides = Boolean(pinnedId || selectedHarness || selectedModel || selectedThinking);

  const skillReq = skill?.requires;
  const skillInvalid = Boolean(skillReq?.invalid);
  const skillReqHarness = skillReq?.harness?.trim() || undefined;
  const skillReqLabels = (skillReq?.labels ?? []).map((l) => l.trim()).filter(Boolean);
  const harnessConflict = Boolean(
    skillReqHarness && selectedHarness && skillReqHarness !== selectedHarness,
  );
  const requiredHarness = selectedHarness ?? skillReqHarness;

  const runnerEvals: RunnerOptionEval[] = runtimes.map((runtime) => {
    const online = runtime.status === 'online';
    const availableHarnesses = availableHarnessesOf(runtime);
    const defaultHarness = defaultHarnessOf(runtime);
    const defaultHarnessObj = harnessEntryOf(runtime, defaultHarness);
    const defaultModel = defaultHarnessObj?.default_model?.trim() || undefined;
    const defaultThinking = runtime.default_thinking || undefined;
    const compat = skillInvalid
      ? { compatible: false, reason: 'invalid skill requires' }
      : harnessConflict
        ? { compatible: false, reason: `requires ${skillReqHarness}` }
        : checkRunnerCompatibility(runtime, requiredHarness, skillReqLabels);
    const autoEligible =
      online &&
      compat.compatible &&
      (!runtime.exclusive || skillAsksForRunner(skillReq, runtime));
    const offlineAge = !online ? formatOfflineAge(runtime, nowMs) : undefined;
    return {
      runnerId: runtime.runner_id,
      displayName: runtimeDisplayName(runtime),
      runtime,
      online,
      compatible: compat.compatible,
      autoEligible,
      ...(compat.reason ? { incompatibleReason: compat.reason } : {}),
      ...(offlineAge ? { offlineAge } : {}),
      ...(defaultHarness ? { defaultHarness } : {}),
      ...(defaultModel ? { defaultModel } : {}),
      ...(defaultThinking ? { defaultThinking } : {}),
      availableHarnesses,
    };
  });

  const onlineRunners = runnerEvals.filter((r) => r.online);
  const autoEligibleEvals = runnerEvals.filter((r) => r.autoEligible);
  const pinnedEval = pinnedId ? runnerEvals.find((r) => r.runnerId === pinnedId) : undefined;

  let resolvedRunner: Runtime | undefined;
  let eligibleRunners: Runtime[] = [];
  let harnessChoices: RuntimeHarness[] = [];

  if (pinnedId) {
    resolvedRunner = pinnedEval?.runtime;
    eligibleRunners = pinnedEval && pinnedEval.online && pinnedEval.compatible ? [pinnedEval.runtime] : [];
    harnessChoices = pinnedEval ? pinnedEval.availableHarnesses : [];
  } else {
    eligibleRunners = autoEligibleEvals.map((r) => r.runtime);
    if (eligibleRunners.length === 1) {
      resolvedRunner = eligibleRunners[0];
      harnessChoices = availableHarnessesOf(resolvedRunner!);
    } else {
      harnessChoices = deduplicateHarnesses(
        eligibleRunners.length > 0 ? eligibleRunners : onlineRunners.map((r) => r.runtime),
      );
    }
  }

  // Precedence: manual > skill > runner default
  const runnerDefaultHarness = resolvedRunner
    ? defaultHarnessOf(resolvedRunner)
    : eligibleRunners.length > 0
      ? (() => {
          const defaults = new Set(eligibleRunners.map((r) => defaultHarnessOf(r)).filter(Boolean));
          return defaults.size === 1 ? [...defaults][0] : undefined;
        })()
      : undefined;
  const effectiveHarness = selectedHarness ?? skill?.harness?.trim() ?? skillReqHarness ?? runnerDefaultHarness;

  const runnerDefaultModel = resolvedRunner
    ? harnessEntryOf(resolvedRunner, effectiveHarness)?.default_model?.trim() || undefined
    : undefined;
  const effectiveModel = selectedModel ?? skill?.model?.trim() ?? runnerDefaultModel;

  const runnerDefaultThinking = resolvedRunner?.default_thinking || undefined;
  const thinkingPolicy = resolveThinkingPolicy(
    resolvedRunner,
    eligibleRunners,
    effectiveHarness,
    selectedThinking,
  );
  const effectiveThinking =
    selectedThinking ??
    skill?.thinking ??
    (thinkingPolicy.supported ? runnerDefaultThinking : undefined);

  const modelPolicy = resolveModelPolicy(
    resolvedRunner,
    eligibleRunners,
    effectiveHarness,
    selectedModel,
  );

  const pinnedRunnerLabel = pinnedId
    ? runnerIdentityLabel(pinnedId, pinnedEval?.runtime.labels)
    : undefined;

  const base = {
    eligibleRunners,
    ...(resolvedRunner ? { resolvedRunner } : {}),
    runners: runnerEvals,
    harnessChoices,
    ...(effectiveHarness ? { effectiveHarness } : {}),
    ...(effectiveModel ? { effectiveModel } : {}),
    ...(effectiveThinking ? { effectiveThinking } : {}),
    modelPolicy,
    thinkingPolicy,
    hasOverrides,
    ...(pinnedRunnerLabel ? { pinnedRunnerLabel } : {}),
  };

  // 1. Hard-disabled invalid conditions
  if (skillInvalid) {
    return {
      ...base,
      status: 'invalid',
      tone: 'error',
      ctaMode: 'disabled',
      summary: 'Skill requires is invalid',
      detail: 'Fix this skill’s `requires:` declaration before running it.',
      canStartRunner: false,
    };
  }
  if (harnessConflict) {
    return {
      ...base,
      status: 'invalid',
      tone: 'error',
      ctaMode: 'disabled',
      summary: `Requires harness ${skillReqHarness}`,
      detail: `This skill requires harness "${skillReqHarness}" (conflicts with "${selectedHarness}").`,
      canStartRunner: false,
    };
  }
  if (pinnedEval && !pinnedEval.compatible) {
    return {
      ...base,
      status: 'invalid',
      tone: 'error',
      ctaMode: 'disabled',
      summary: `${pinnedEval.displayName} incompatible (${pinnedEval.incompatibleReason})`,
      detail: `${pinnedEval.displayName} cannot run this skill: ${pinnedEval.incompatibleReason}.`,
      canStartRunner: false,
    };
  }
  if (modelPolicy.invalidReason) {
    return {
      ...base,
      status: 'invalid',
      tone: 'error',
      ctaMode: 'disabled',
      summary: modelPolicy.invalidReason,
      detail: modelPolicy.invalidReason,
      canStartRunner: false,
    };
  }
  if (thinkingPolicy.invalidReason) {
    return {
      ...base,
      status: 'invalid',
      tone: 'error',
      ctaMode: 'disabled',
      summary: thinkingPolicy.invalidReason,
      detail: thinkingPolicy.invalidReason,
      canStartRunner: false,
    };
  }

  // 2. Pinned runner evaluation (NEVER silently falls back when offline!)
  if (pinnedId) {
    if (!pinnedEval || !pinnedEval.online) {
      const displayName = pinnedEval?.displayName ?? pinnedId;
      const offlineAge = pinnedEval?.offlineAge;
      const ageSuffix = offlineAge ? ` (${offlineAge})` : '';
      return {
        ...base,
        status: 'pinned_offline',
        tone: 'warn',
        ctaMode: 'queue',
        summary: `${displayName} (offline)${offlineAge ? ` · ${offlineAge}` : ''}`,
        detail: `${displayName} is offline${ageSuffix}. Switch to Auto or queue for when it returns.`,
        canStartRunner: onlineRunners.length === 0,
        pinnedMissingOrOffline: {
          runnerId: pinnedId,
          displayName,
          ...(offlineAge ? { offlineAge } : {}),
        },
      };
    }
    return {
      ...base,
      status: 'ready_pinned',
      tone: 'ok',
      ctaMode: 'run',
      summary: formatSummaryTokens([
        pinnedEval.displayName,
        effectiveHarness,
        effectiveModel,
        effectiveThinking,
      ]),
      canStartRunner: false,
    };
  }

  // 3. No runners online at all
  if (onlineRunners.length === 0) {
    return {
      ...base,
      status: 'no_runner_online',
      tone: 'offline',
      ctaMode: 'queue',
      summary: 'No runner online',
      detail: 'Start the local runner to execute immediately, or queue for later.',
      canStartRunner: true,
    };
  }

  // 4. Auto with 1 eligible online runner
  if (autoEligibleEvals.length === 1) {
    const only = autoEligibleEvals[0]!;
    const tail = formatSummaryTokens([
      effectiveHarness,
      effectiveModel,
      effectiveThinking,
    ]);
    return {
      ...base,
      status: 'ready_auto_single',
      tone: 'ok',
      ctaMode: 'run',
      summary: tail ? `Auto → ${only.displayName} · ${tail}` : `Auto → ${only.displayName}`,
      canStartRunner: false,
    };
  }

  // 5. Auto with 2+ eligible online runners
  if (autoEligibleEvals.length > 1) {
    const tail = formatSummaryTokens([
      effectiveHarness,
      effectiveModel ?? (effectiveHarness ? 'default' : undefined),
      effectiveThinking,
    ]);
    return {
      ...base,
      status: 'ready_auto_multi',
      tone: 'ok',
      ctaMode: 'run',
      summary: tail
        ? `Auto (${autoEligibleEvals.length} eligible) · ${tail}`
        : `Auto (${autoEligibleEvals.length} eligible)`,
      canStartRunner: false,
    };
  }

  // 6. Online runners exist, but none qualify under Auto (unmet requires or exclusive-only)
  const offlineMatching = runnerEvals.find(
    (r) =>
      !r.online &&
      r.compatible &&
      (!r.runtime.exclusive || skillAsksForRunner(skillReq, r.runtime)),
  );
  const reqTokens = [
    ...(skillReqLabels.length ? skillReqLabels : []),
    ...(requiredHarness ? [requiredHarness] : []),
  ];
  const reqPhrase = reqTokens.length ? `Requires ${reqTokens.join(', ')}` : '';
  const exclusiveOnly = onlineRunners.some((r) => r.compatible && r.runtime.exclusive);

  let summary: string;
  let detail: string;
  if (offlineMatching && reqPhrase) {
    const age = offlineMatching.offlineAge ? ` (${offlineMatching.offlineAge})` : '';
    summary = `${reqPhrase} — ${offlineMatching.displayName} offline${age}`;
    detail = `${offlineMatching.displayName} matches ${reqTokens.join(', ')} but is offline${age}.`;
  } else if (reqPhrase) {
    summary = `${reqPhrase} — no matching runner`;
    detail = `No online runner satisfies ${reqTokens.join(', ')}.`;
  } else if (exclusiveOnly) {
    summary = 'Exclusive runners only — pick a runner';
    detail = 'Online runners are in exclusive mode. Pin a runner explicitly or queue.';
  } else {
    summary = 'No eligible runner online';
    detail = 'No online runner can currently claim this skill.';
  }

  return {
    ...base,
    status: 'unroutable',
    tone: 'warn',
    ctaMode: 'queue',
    summary,
    detail,
    canStartRunner: false,
  };
}
