import type { CaptureEventRequest, Event as EscurelEvent, SearchHit, Skill, ThinkingLevel } from './types';
import { pageFile, pageSlug } from './pageId';
import { runnerIdentityLabel } from './routing';

export interface InboxCandidate {
  pageId: string;
  title: string;
  skill: string;
  snippet: string;
  reason: string;
  confidence: 'high' | 'medium' | 'low';
  source: 'wikilink' | 'semantic' | 'ingest_doc' | 'harness';
  score: number;
}

export interface HarnessTriageState {
  helperEventId: string;
  runId?: string;
  mode: 'plan' | 'run';
  harness?: string;
  status: 'queued' | 'running' | 'completed' | 'failed';
  summary?: string;
  steps: string[];
  suggestedCandidates: Array<{ pageId?: string; wikilink?: string; rationale?: string }>;
}

const JSON_TEXT_KEYS = ['summary', 'message', 'text', 'body', 'description', 'title', 'reason'] as const;

function stripMarkdownNoise(raw: string): string {
  return raw
    .replace(/```[\s\S]*?```/g, ' ')
    .replace(/^\s*---\s*[\s\S]*?\s*---\s*/, ' ')
    .replace(/---\s*(?:title|name|id|skill|kind)\s*:[\s\S]*?---\s*/gi, ' ')
    .replace(/\[\[[^\]|#]+::[^\]|#]+(?:#[^\]|]*)?\|([^\]]+)\]\]/g, '$1')
    .replace(/\[\[[^\]|#]+::([^\]|#]+)(?:#[^\]|]*)?\]\]/g, (_m, id: string) =>
      String(id).replace(/[_-]+/g, ' ').trim(),
    )
    .replace(/`([^`]*)`/g, '$1')
    .replace(/^\s*#{1,6}\s+/gm, '')
    .replace(/[*_~>|]+/g, ' ')
    .replace(/\[([^\]]+)\]\([^)]*\)/g, '$1')
    .replace(/\s+/g, ' ')
    .trim();
}

function extractReadableBodyText(ev: Pick<EscurelEvent, 'body' | 'mime'>): string {
  const raw = (ev.body ?? '').trim();
  if (!raw) return '';
  const looksJson = ev.mime === 'application/json' || raw.startsWith('{') || raw.startsWith('[');
  if (looksJson) {
    try {
      const parsed = JSON.parse(raw) as unknown;
      if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) {
        const obj = parsed as Record<string, unknown>;
        const parts: string[] = [];
        for (const key of JSON_TEXT_KEYS) {
          const val = obj[key];
          if (typeof val === 'string' && val.trim()) {
            parts.push(val.trim());
          }
        }
        return stripMarkdownNoise(parts.join(' '));
      }
      return '';
    } catch {
      // Not valid JSON; treat as plain text below.
    }
  }
  return stripMarkdownNoise(raw);
}

/** Build a clean hybrid semantic search query from an event's title and readable body excerpt. */
export function buildEventSearchQuery(ev: Pick<EscurelEvent, 'title' | 'body' | 'mime'>): string {
  const title = stripMarkdownNoise(ev.title ?? '');
  const body = extractReadableBodyText(ev).slice(0, 240).trim();
  const combined = [title, body].filter(Boolean).join(' ').replace(/\s+/g, ' ').trim();
  return combined.slice(0, 320).trim();
}

/** Return a clean human excerpt for display on the Triage Canvas. */
export function buildEventPreviewExcerpt(ev: Pick<EscurelEvent, 'body' | 'mime'>, maxChars = 280): string {
  const text = extractReadableBodyText(ev);
  if (!text) return '';
  return text.length > maxChars ? `${text.slice(0, maxChars - 1).trimEnd()}…` : text;
}

/** Extract unique `skill::slug` wikilinks from event text (stripping optional `#anchor` and `|alias`). */
export function extractWikilinks(text: string): string[] {
  const out: string[] = [];
  const seen = new Set<string>();
  const re = /\[\[([^\]|#]+::[^\]|#]+)(?:#[^\]|]*)?(?:\|[^\]]*)?\]\]/g;
  let m: RegExpExecArray | null;
  while ((m = re.exec(text)) !== null) {
    const link = m[1]!.trim();
    if (!link || seen.has(link)) continue;
    seen.add(link);
    out.push(link);
  }
  return out;
}

/** Derive `markdown/instances/<skill>/doc-<hex12>.md` when an ingest event carries a blob hash. */
export function extractIngestDocumentPageId(ev: EscurelEvent): string | undefined {
  if (ev.source !== 'ingest') return undefined;
  const prov = ev.provenance;
  if (!prov || typeof prov !== 'object') return undefined;
  const rawBlob = prov.blob_id;
  if (typeof rawBlob !== 'string') return undefined;
  const hex = rawBlob.replace(/^sha256:/i, '').trim().toLowerCase();
  if (!/^[0-9a-f]{12,}$/.test(hex)) return undefined;
  const skill = (ev.label_skill ?? '').trim() || 'document';
  if (skill.startsWith('escurel:')) return undefined;
  return `markdown/instances/${skill}/doc-${hex.slice(0, 12)}.md`;
}

function isSystemSkill(skill: string): boolean {
  if (typeof skill !== 'string') return false;
  return skill === 'escurel' || skill.startsWith('escurel:') || skill.startsWith('escurel-');
}

function humanizeSlug(raw: string): string {
  return raw
    .replace(/\.md$/i, '')
    .replace(/[_-]+/g, ' ')
    .replace(/\s+/g, ' ')
    .trim()
    .replace(/\b\w/g, (c) => c.toUpperCase());
}

function titleFromHit(hit: SearchHit): string {
  const fm = hit.frontmatter_excerpt;
  if (fm && typeof fm === 'object') {
    if (typeof fm.title === 'string' && fm.title.trim()) return fm.title.trim();
    if (typeof fm.name === 'string' && fm.name.trim()) return fm.name.trim();
  }
  if (hit.slug && hit.slug.trim()) return humanizeSlug(hit.slug);
  return humanizeSlug(pageSlug(hit.page_id) || pageFile(hit.page_id) || hit.page_id);
}

const STOP_WORDS = new Set([
  'the', 'and', 'for', 'from', 'with', 'this', 'that', 'into', 'have', 'been', 'will', 'about',
  'after', 'before', 'under', 'over', 'between', 'across', 'during', 'until', 'against', 'sent',
  'draft', 'review', 'check', 'all', 'are', 'but', 'not', 'was', 'were', 'has', 'had', 'can',
  'may', 'one', 'two', 'per', 'via', 'new', 'old', 'now', 'our', 'your', 'its', 'their',
  'der', 'die', 'das', 'und', 'für', 'mit', 'von', 'auf', 'aus', 'bei', 'nach', 'über',
  'eine', 'einer', 'eines', 'einem', 'einen', 'dem', 'den', 'des', 'ist', 'sind', 'wurde', 'wird',
]);

function meaningfulTokens(text: string): Set<string> {
  const out = new Set<string>();
  for (const raw of text.toLowerCase().split(/[^a-z0-9äöüß]+/i)) {
    if (raw.length < 3) continue;
    if (STOP_WORDS.has(raw)) continue;
    if (/^20\d{2}$/.test(raw) || /^q[1-4]$/.test(raw)) continue;
    out.add(raw);
  }
  return out;
}

function candidateMetadataText(hit: SearchHit, title: string, snippet: string): string {
  const fm = hit.frontmatter_excerpt ?? {};
  const tags = Array.isArray(fm.tags) ? fm.tags.join(' ') : typeof fm.tags === 'string' ? fm.tags : '';
  const summary = typeof fm.summary === 'string' ? fm.summary : '';
  const statement = typeof fm.statement === 'string' ? fm.statement : '';
  const id = typeof fm.id === 'string' ? fm.id : '';
  return [title, hit.slug ?? '', id, tags, summary, statement, snippet].join(' ');
}

function countOverlap(a: Set<string>, b: Set<string>): number {
  let n = 0;
  for (const tok of a) {
    if (b.has(tok)) n++;
  }
  return n;
}

export interface RankCandidateExtras {
  wikilinkPages?: Array<{ pageId: string; title: string; skill: string }>;
  ingestDoc?: { pageId: string; title: string; skill: string };
}

/** Deduplicate, filter, and rank candidate target records for an unassigned inbox event. */
export function rankInboxCandidates(
  ev: EscurelEvent,
  hits: SearchHit[],
  extras?: RankCandidateExtras,
): InboxCandidate[] {
  const MAX_TOTAL = 4;
  const result: InboxCandidate[] = [];
  const seen = new Set<string>();

  for (const wl of extras?.wikilinkPages ?? []) {
    if (!wl.pageId || isSystemSkill(wl.skill) || seen.has(wl.pageId)) continue;
    seen.add(wl.pageId);
    result.push({
      pageId: wl.pageId,
      title: wl.title.trim() || humanizeSlug(pageSlug(wl.pageId)),
      skill: wl.skill,
      snippet: '',
      reason: 'Referenced in event',
      confidence: 'high',
      source: 'wikilink',
      score: 10,
    });
  }

  // Deduplicate block-level search hits by page_id, keeping highest score and best snippet.
  const bestByPage = new Map<string, { hit: SearchHit; snippet: string }>();
  for (const hit of hits) {
    if (!hit.page_id || hit.page_kind === 'skill' || isSystemSkill(hit.skill)) continue;
    if (seen.has(hit.page_id)) continue;
    const cleanSnippet = stripMarkdownNoise(hit.snippet ?? '');
    const existing = bestByPage.get(hit.page_id);
    if (!existing) {
      bestByPage.set(hit.page_id, { hit, snippet: cleanSnippet });
    } else {
      const bestHit = hit.score > existing.hit.score ? hit : existing.hit;
      const bestSnippet =
        hit.score > existing.hit.score
          ? cleanSnippet || existing.snippet
          : existing.snippet || cleanSnippet;
      bestByPage.set(hit.page_id, { hit: bestHit, snippet: bestSnippet });
    }
  }

  const semanticSorted = [...bestByPage.values()].sort((a, b) => b.hit.score - a.hit.score);
  const ingestDocId = extras?.ingestDoc?.pageId;
  const eventText = `${ev.title ?? ''} ${extractReadableBodyText(ev)}`;
  const eventTokens = meaningfulTokens(eventText);
  const eventTitleTokens = meaningfulTokens(ev.title ?? '');

  const semanticCandidates: InboxCandidate[] = [];
  for (const { hit, snippet } of semanticSorted) {
    const title = titleFromHit(hit);
    const sim = typeof hit.similarity === 'number' ? hit.similarity : undefined;
    const isIngestDoc = Boolean(ingestDocId && hit.page_id === ingestDocId);
    const candTokens = meaningfulTokens(candidateMetadataText(hit, title, snippet));
    const titleTokens = meaningfulTokens(`${title} ${hit.slug ?? ''}`);
    const overlap = countOverlap(eventTokens, candTokens);
    const titleOverlap = countOverlap(eventTitleTokens, titleTokens);
    const hasVectorMatch = sim !== undefined && sim >= 0.45;

    // Gate out weak keyword-only RRF hits (e.g. matching only "2026" or "Q4").
    if (!isIngestDoc && !hasVectorMatch && overlap < 2 && titleOverlap < 1) {
      continue;
    }

    const isTop = semanticCandidates.length === 0 && result.length === 0;
    const highConf =
      (sim !== undefined && sim >= 0.55) ||
      overlap >= 3 ||
      (isTop && (hasVectorMatch || titleOverlap >= 1 || overlap >= 2));

    semanticCandidates.push({
      pageId: hit.page_id,
      title,
      skill: hit.skill,
      snippet,
      reason: isIngestDoc ? 'Uploaded document' : isTop && highConf ? 'Best match' : 'Semantic match',
      confidence: isIngestDoc ? 'medium' : highConf ? 'high' : 'medium',
      source: isIngestDoc ? 'ingest_doc' : 'semantic',
      score: hit.score,
    });
  }

  // Ensure an uploaded document is offered alongside related non-document semantic matches.
  const ingestDoc = extras?.ingestDoc;
  const ingestAlreadyInSemantic =
    Boolean(ingestDoc && semanticCandidates.some((c) => c.pageId === ingestDoc.pageId));
  const reserveSlotForIngest = Boolean(
    ingestDoc && !seen.has(ingestDoc.pageId) && !ingestAlreadyInSemantic,
  );
  const semanticLimit = Math.max(0, MAX_TOTAL - result.length - (reserveSlotForIngest ? 1 : 0));

  for (const cand of semanticCandidates) {
    if (result.length >= MAX_TOTAL) break;
    if (seen.has(cand.pageId)) continue;
    if (result.filter((r) => r.source === 'semantic').length >= semanticLimit && cand.source === 'semantic') {
      continue;
    }
    seen.add(cand.pageId);
    result.push(cand);
  }

  if (ingestDoc && !seen.has(ingestDoc.pageId) && result.length < MAX_TOTAL) {
    seen.add(ingestDoc.pageId);
    result.push({
      pageId: ingestDoc.pageId,
      title: ingestDoc.title.trim() || humanizeSlug(pageSlug(ingestDoc.pageId)),
      skill: ingestDoc.skill || 'document',
      snippet: '',
      reason: 'Uploaded document',
      confidence: result.length === 0 ? 'medium' : 'low',
      source: 'ingest_doc',
      score: 0.1,
    });
  }

  return result.slice(0, MAX_TOTAL);
}

/** Return the parent inbox event ID if this event is a workbench-launched triage helper. */
export function extractTriageParentId(ev: EscurelEvent): string | undefined {
  const raw = ev.provenance?.triage_for_event_id;
  return typeof raw === 'string' && raw.trim() ? raw.trim() : undefined;
}

function scanCandidateRefs(text: string): Array<{ pageId?: string; wikilink?: string; rationale: string }> {
  const refs: Array<{ pageId?: string; wikilink?: string; rationale: string }> = [];
  const cleaned = stripMarkdownNoise(text);
  const rationale = cleaned.length > 240 ? `${cleaned.slice(0, 237).trimEnd()}…` : cleaned;
  const pathRe = /markdown\/instances\/[a-zA-Z0-9_-]+\/[a-zA-Z0-9._-]+\.md/g;
  let m: RegExpExecArray | null;
  while ((m = pathRe.exec(text)) !== null) {
    refs.push({ pageId: m[0], rationale });
  }
  for (const wl of extractWikilinks(text)) {
    refs.push({ wikilink: wl, rationale });
  }
  return refs;
}

/** Parse lifecycle events emitted for a harness triage helper run into structured recommendations. */
export function parseHarnessTriageEvents(
  helperEventId: string,
  events: EscurelEvent[],
  meta: { mode: 'plan' | 'run'; harness?: string; runId?: string },
): HarnessTriageState {
  const state: HarnessTriageState = {
    helperEventId,
    ...(meta.runId ? { runId: meta.runId } : {}),
    mode: meta.mode,
    ...(meta.harness ? { harness: meta.harness } : {}),
    status: 'queued',
    steps: [],
    suggestedCandidates: [],
  };

  const matching = events
    .filter((e) => e.root_event_id === helperEventId || (meta.runId && e.run_id === meta.runId))
    .slice()
    .sort((a, b) => (a.at ?? '').localeCompare(b.at ?? ''));

  const seenRefs = new Set<string>();
  const pushRefsFrom = (text: string) => {
    for (const ref of scanCandidateRefs(text)) {
      const key = ref.pageId ?? ref.wikilink ?? '';
      if (!key || seenRefs.has(key)) continue;
      seenRefs.add(key);
      state.suggestedCandidates.push(ref);
    }
  };

  for (const ev of matching) {
    if (!state.runId && ev.run_id) state.runId = ev.run_id;
    let bodyObj: Record<string, unknown> | undefined;
    if (ev.body && ev.body.trim().startsWith('{')) {
      try {
        const parsed = JSON.parse(ev.body);
        if (parsed && typeof parsed === 'object') bodyObj = parsed as Record<string, unknown>;
      } catch {
        // Ignore malformed JSON body.
      }
    }

    if (ev.title === 'run-started') {
      if (state.status === 'queued') state.status = 'running';
    } else if (ev.title === 'run-progress') {
      if (state.status === 'queued') state.status = 'running';
      const plan = bodyObj?.plan;
      if (Array.isArray(plan)) {
        const nextSteps: string[] = [];
        for (const item of plan) {
          const stepText =
            typeof item === 'string'
              ? item.trim()
              : item && typeof item === 'object' && typeof (item as { step?: unknown }).step === 'string'
                ? ((item as { step: string }).step).trim()
                : '';
          if (stepText) {
            nextSteps.push(stepText);
            pushRefsFrom(stepText);
          }
        }
        if (nextSteps.length) state.steps = nextSteps;
      }
    } else if (ev.title === 'run-finished') {
      const runStatus =
        typeof bodyObj?.status === 'string' ? bodyObj.status.trim().toLowerCase() : '';
      const isFailure = ['failed', 'dead_letter', 'cancelled', 'error'].includes(runStatus);
      const extractPlanSteps = (plan: unknown) => {
        if (!Array.isArray(plan) || state.steps.length > 0) return;
        const nextSteps: string[] = [];
        for (const item of plan) {
          const stepText =
            typeof item === 'string'
              ? item.trim()
              : item && typeof item === 'object' && typeof (item as { step?: unknown }).step === 'string'
                ? ((item as { step: string }).step).trim()
                : '';
          if (stepText) {
            nextSteps.push(stepText);
            pushRefsFrom(stepText);
          }
        }
        if (nextSteps.length) state.steps = nextSteps;
      };
      if (isFailure) {
        state.status = 'failed';
        const rawErr =
          typeof bodyObj?.error === 'string' && bodyObj.error.trim()
            ? bodyObj.error.trim()
            : typeof bodyObj?.summary === 'string' && bodyObj.summary.trim()
              ? bodyObj.summary.trim()
              : '';
        const reason =
          typeof bodyObj?.reason === 'string' && bodyObj.reason.trim()
            ? bodyObj.reason.trim()
            : '';
        state.summary =
          rawErr ||
          (reason && reason !== 'permanent'
            ? reason
            : 'Harness run failed. Open run to inspect the transcript.');
      } else {
        state.status = 'completed';
        if (bodyObj) {
          extractPlanSteps(bodyObj.plan);
          const summary =
            typeof bodyObj.summary === 'string' && bodyObj.summary.trim()
              ? bodyObj.summary.trim()
              : typeof bodyObj.note === 'string' && bodyObj.note.trim()
                ? bodyObj.note.trim()
                : undefined;
          if (summary) {
            state.summary = summary;
            pushRefsFrom(summary);
          }
        } else if (ev.body?.trim()) {
          state.summary = ev.body.trim();
          pushRefsFrom(state.summary);
        }
      }
    } else if (ev.title === 'run-failed') {
      state.status = 'failed';
      const errText =
        typeof bodyObj?.error === 'string' && bodyObj.error.trim()
          ? bodyObj.error.trim()
          : typeof bodyObj?.summary === 'string' && bodyObj.summary.trim()
            ? bodyObj.summary.trim()
            : ev.body?.trim() || 'Harness run failed.';
      state.summary = errText;
    }
  }

  return state;
}

/** Build a `capture_event` payload asking a local runner harness to triage an unassigned inbox event. */
export function buildTriageCaptureRequest(
  ev: EscurelEvent,
  opts: {
    skillId: string;
    mode: 'plan' | 'run';
    harness?: string;
    model?: string;
    thinking?: ThinkingLevel;
    runnerId?: string;
    runnerLabel?: string;
    linkedDocPageId?: string;
  },
): CaptureEventRequest {
  const skillId = opts.skillId.trim();
  if (!skillId) throw new Error('A skill is required to ask a harness to triage this event.');
  const harness = opts.harness?.trim();
  const model = opts.model?.trim();
  const thinking = opts.thinking;
  const rawRunnerLabel = opts.runnerLabel?.trim();
  const rawRunnerId = opts.runnerId?.trim();
  const runnerLabel = rawRunnerLabel
    ? rawRunnerLabel
    : rawRunnerId
      ? rawRunnerId.startsWith('runner:')
        ? rawRunnerId
        : runnerIdentityLabel(rawRunnerId)
      : undefined;
  const requires: { harness?: string; labels?: string[] } = {};
  if (harness) requires.harness = harness;
  if (runnerLabel) requires.labels = [runnerLabel];
  const excerpt = buildEventPreviewExcerpt(ev, 500);
  const lines = [
    `Triage unassigned inbox event \`${ev.event_id}\`.`,
    ev.title ? `Title: ${ev.title}` : '',
    `Original skill: ${ev.label_skill || 'unknown'}`,
    ev.source ? `Source: ${ev.source}` : '',
    opts.linkedDocPageId ? `Linked uploaded document: \`${opts.linkedDocPageId}\`` : '',
    excerpt ? `Excerpt: ${excerpt}` : '',
    '',
    'Search the knowledge base with `search` and `list_instances` to find the best matching target record.',
    opts.mode === 'plan'
      ? 'Report the top 1–3 candidate `markdown/instances/...md` page IDs and a one-line reason for each via `report_progress`. Do not modify or assign the event yet.'
      : `Call \`assign_event\` with \`event_id: "${ev.event_id}"\` and the best matching \`instance_page_id\` (or create a new record first if none exists).`,
  ].filter((line, idx, arr) => line !== '' || (idx > 0 && arr[idx - 1] !== ''));

  return {
    label_skill: skillId,
    source: 'workbench',
    mime: 'text/plain',
    title: `Triage: ${ev.title || ev.event_id}`,
    body: lines.join('\n').trim(),
    provenance: {
      manual: {
        mode: opts.mode,
        ...(harness ? { harness } : {}),
        ...(model ? { model } : {}),
        ...(thinking ? { thinking } : {}),
      },
      ...(requires.harness || requires.labels ? { requires } : {}),
      triage_for_event_id: ev.event_id,
    },
  };
}

/** Build a ready-to-paste triage prompt for external agents (Claude / Codex / ChatGPT) when runner is offline. */
export function buildTriageClipboardPrompt(ev: EscurelEvent, linkedDocPageId?: string): string {
  const excerpt = buildEventPreviewExcerpt(ev, 500);
  const lines = [
    `Please triage unassigned Escurel inbox event \`${ev.event_id}\`.`,
    ev.title ? `- Title: ${ev.title}` : '',
    `- Skill: ${ev.label_skill || 'unknown'}`,
    ev.source ? `- Source: ${ev.source}` : '',
    linkedDocPageId ? `- Uploaded document: \`${linkedDocPageId}\`` : '',
    excerpt ? `- Excerpt: ${excerpt}` : '',
    '',
    'Use `search` (and `list_instances` if needed) to find the best matching record, confirm it briefly, and assign it with `assign_event` (`event_id`, `instance_page_id`). If no suitable record exists, suggest creating one first.',
  ].filter((line, idx, arr) => line !== '' || (idx > 0 && arr[idx - 1] !== ''));
  return lines.join('\n').trim();
}

function slugifyTitle(title: string): string {
  const mapped = title
    .toLowerCase()
    .replace(/ä/g, 'ae')
    .replace(/ö/g, 'oe')
    .replace(/ü/g, 'ue')
    .replace(/ß/g, 'ss')
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '');
  const slug = mapped
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 64)
    .replace(/-+$/g, '');
  return slug || `record-${Date.now()}`;
}

function yamlScalar(value: string): string {
  if (/^[a-zA-Z0-9._-]+$/.test(value)) return value;
  return JSON.stringify(value);
}

/** Build a valid new markdown instance page draft for a writable skill from an unassigned inbox event. */
export function buildNewRecordDraft(
  skill: Skill,
  input: {
    title: string;
    summary?: string;
    fieldValues?: Record<string, string>;
    event: EscurelEvent;
    linkedDocPageId?: string;
  },
): { pageId: string; content: string } {
  const cleanTitle = input.title.trim() || input.event.title?.trim() || 'Untitled record';
  const slug = slugifyTitle(cleanTitle);
  const pageId = `markdown/instances/${skill.id}/${slug}.md`;

  const required = new Set(skill.required_frontmatter ?? []);
  const fieldDefs = new Map((skill.fields ?? []).map((f) => [f.name, f]));
  const provided = input.fieldValues ?? {};
  const fmLines: string[] = [
    '---',
    'kind: instance',
    `id: ${yamlScalar(slug)}`,
    `skill: ${yamlScalar(skill.id)}`,
  ];

  const written = new Set<string>(['kind', 'id', 'skill']);
  const emit = (key: string, value: string) => {
    if (written.has(key) || !value.trim()) return;
    written.add(key);
    fmLines.push(`${key}: ${yamlScalar(value.trim())}`);
  };

  if (required.has('name') || (!required.has('title') && fieldDefs.has('name') && !fieldDefs.has('title'))) {
    emit('name', provided.name || cleanTitle);
  } else {
    emit('title', provided.title || cleanTitle);
  }

  for (const reqKey of required) {
    if (written.has(reqKey)) continue;
    const def = fieldDefs.get(reqKey);
    const supplied = provided[reqKey]?.trim();
    if (supplied) {
      emit(reqKey, supplied);
    } else if (reqKey === 'at' || def?.kind === 'date' || def?.kind === 'datetime') {
      const iso = (input.event.at ?? '').trim();
      const dateValue =
        def?.kind === 'date'
          ? (iso ? iso.slice(0, 10) : new Date().toISOString().slice(0, 10))
          : (iso || new Date().toISOString());
      emit(reqKey, dateValue);
    } else if (def?.kind === 'enum' && def.values && def.values.length > 0) {
      emit(reqKey, def.values[0]!);
    } else if (def?.kind === 'bool') {
      emit(reqKey, 'false');
    } else if (def?.kind === 'int' || def?.kind === 'float') {
      emit(reqKey, '0');
    }
  }

  for (const [k, v] of Object.entries(provided)) {
    if (!written.has(k) && v.trim()) {
      emit(k, v);
    }
  }

  fmLines.push('---');

  const bodyLines: string[] = ['', `# ${cleanTitle}`, ''];
  const summaryText = (input.summary ?? '').trim() || buildEventPreviewExcerpt(input.event, 500);
  if (summaryText) {
    bodyLines.push(summaryText, '');
  }
  if (input.linkedDocPageId) {
    const docSlug = pageSlug(input.linkedDocPageId);
    const docSkill = input.linkedDocPageId.split('/')[2] || 'document';
    if (docSlug) {
      bodyLines.push(`Source document: [[${docSkill}::${docSlug}]]`, '');
    }
  }
  bodyLines.push(`Created from inbox event \`${input.event.event_id}\`.`, '');

  return { pageId, content: fmLines.join('\n') + bodyLines.join('\n') };
}
