import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { isSystemSkillId, buildSkillPageModel } from '../../src/shared/skillPage';
import { collectRecentRuns } from '../../src/components/runs-panel/runs-panel';
import { formatDraftDiff } from '../../src/shared/draftDiff';
import type { DiffDraftResponse, Event as EscurelEvent, Skill } from '../../src/shared/types';

const baseSkill: Skill = {
  id: 'triage-policy',
  title: 'Triage Policy',
  description: 'Policy rules for FNOL triage.',
  required_frontmatter: [],
  optional_frontmatter: [],
  is_event_typed: false,
  visibility: 'public',
  owner_field: null,
  backend: { kind: 'git' },
  capabilities: { writable: true, granularity: 'page', search: 'hybrid', supports_crdt: false },
  layer: 'overlay',
  autonomy: 'auto',
};

describe('Round 1 UI fixes — unit tests', () => {
  it('classifies internal escurel / escurel-* skills as system skills', () => {
    expect(isSystemSkillId('escurel')).toBe(true);
    expect(isSystemSkillId('escurel-agent')).toBe(true);
    expect(isSystemSkillId('escurel-chat-channel')).toBe(true);
    expect(isSystemSkillId('escurel-evaluation-suite')).toBe(true);
    expect(isSystemSkillId('escurel-runtime')).toBe(true);
    expect(isSystemSkillId('escurel-skill-improvement')).toBe(true);
    expect(isSystemSkillId('supplier')).toBe(false);
    expect(isSystemSkillId('calibration-proposal')).toBe(false);
    expect(isSystemSkillId('document')).toBe(false);
    expect(isSystemSkillId('escurelish')).toBe(false);
  });

  it('produces readable Recent run pill labels without literal run-finished / processed / inbox', () => {
    const events: EscurelEvent[] = [
      {
        event_id: 'evt-fin-1',
        at: '2026-12-22T07:30:00Z',
        source: 'runner',
        mime: 'application/json',
        label_skill: 'escurel:run',
        instance_page_id: null,
        kind: 'system',
        status: 'processed',
        title: 'run-finished',
        body: '{"status":"processed"}',
        provenance: { runner: { skill: 'triage-policy', harness: 'echo' } },
        run_id: '01MAEAS7J1C96ND5FPDW6DC655',
        root_event_id: 'evt-root-1',
      },
      {
        event_id: 'evt-start-1',
        at: '2026-12-22T07:29:00Z',
        source: 'runner',
        mime: 'application/json',
        label_skill: 'escurel:run',
        instance_page_id: null,
        kind: 'system',
        status: 'processed',
        title: 'run-started',
        body: '{}',
        provenance: { runner: { skill: 'triage-policy', harness: 'echo' } },
        run_id: '01MAEAS7J1C96ND5FPDW6DC655',
        root_event_id: 'evt-root-1',
      },
      {
        event_id: 'evt-fin-2',
        at: '2026-12-22T07:31:00Z',
        source: 'runner',
        mime: 'application/json',
        label_skill: 'escurel:run',
        instance_page_id: null,
        kind: 'system',
        status: 'inbox',
        title: 'run-finished',
        body: '{"status":"planned"}',
        provenance: { manual: { mode: 'plan', harness: 'echo' } },
        run_id: '01MAEAS7HSVSK05NRNHP834N0B',
        root_event_id: 'evt-root-2',
      },
      {
        event_id: 'evt-root-2',
        at: '2026-12-22T07:30:50Z',
        source: 'workbench',
        mime: 'text/plain',
        label_skill: 'claim',
        instance_page_id: null,
        kind: 'user',
        status: 'inbox',
        title: 'FNOL-24902 storm claim',
        body: 'Hail damage',
        provenance: {},
        run_id: '01MAEAS7HSVSK05NRNHP834N0B',
        root_event_id: 'evt-root-2',
      },
    ];

    const runs = collectRecentRuns(events);
    expect(runs).toHaveLength(2);

    const first = runs.find((r) => r.runId === '01MAEAS7J1C96ND5FPDW6DC655')!;
    expect(first.title).not.toContain('run-finished');
    expect(first.title).toContain('triage-policy');
    expect(first.shortId).toBe('6DC655');
    expect(first.status).toBe('done');

    const second = runs.find((r) => r.runId === '01MAEAS7HSVSK05NRNHP834N0B')!;
    expect(second.title).toBe('FNOL-24902 storm claim');
    expect(second.shortId).toBe('834N0B');
    expect(second.status).toBe('plan ready');
  });

  it('formats structured diff_draft frontmatter and block changes cleanly', () => {
    const diff: DiffDraftResponse = {
      ok: true,
      draft_id: 'd1',
      target_page_id: 'markdown/instances/calibration-proposal/sup-02.md',
      exists: true,
      base_moved: true,
      run_id: 'r1',
      root_event_id: 'e1',
      frontmatter_changes: [
        { key: 'proposed_days', from: 15, to: 17 },
        { key: 'reviewer', from: null, to: 'ops-lead' },
        { key: 'obsolete', from: 'old', to: null },
      ],
      block_changes: [
        { anchor: 'rationale', kind: 'replace', preview: 'Lead time rose after port strike.' },
        { anchor: 'notes', kind: 'insert', preview: 'Verify Q4 SLA.' },
      ],
      issues: [],
    };
    const view = formatDraftDiff(diff);
    expect(view.isNewPage).toBe(false);
    expect(view.baseMoved).toBe(true);
    expect(view.hasChanges).toBe(true);
    expect(view.frontmatterChanges.map((c) => c.kind)).toEqual(['changed', 'added', 'removed']);
    expect(view.frontmatterChanges[0]).toMatchObject({ key: 'proposed_days', fromText: '15', toText: '17' });
    expect(view.blockChanges).toHaveLength(2);
    expect(view.blockChanges[0]).toMatchObject({ anchor: 'rationale', kind: 'replace' });
  });

  it('exposes declared actions including prompt actions on skill page model', () => {
    const skill: Skill = {
      ...baseSkill,
      actions: [
        { name: 'review-triage', kind: 'event', label: 'Review triage', event: 'claim-review' },
        { name: 'summarize-policy', kind: 'prompt', label: 'Summarize policy', prompt: 'Summarize rules.' },
      ],
    };
    const model = buildSkillPageModel(skill, [], []);
    expect(model.actions.some((a) => a.label === 'Review triage' && a.skill === 'claim-review')).toBe(true);
    expect(model.declaredActions?.length).toBe(2);
    expect(model.declaredActions?.[1]).toMatchObject({
      name: 'summarize-policy',
      kind: 'prompt',
      label: 'Summarize policy',
    });
  });

  it('provides semantic Spotlight search and master-detail triage for inbox-panel assignment', () => {
    const src = readFileSync(resolve('src/components/inbox-panel/inbox-panel.ts'), 'utf8');
    expect(src).toContain("Search records semantically or by keyword…");
    expect(src).toContain('data-spotlight-search=');
    expect(src).not.toContain('<datalist');
  });

  it('sets Desktop default window dimensions to 1220x780 with min 900x640', () => {
    const conf = JSON.parse(
      readFileSync(resolve('../../apps/escurel-desktop/tauri.conf.json'), 'utf8'),
    ) as { app: { windows: Array<{ width: number; height: number; minWidth: number; minHeight: number }> } };
    const win = conf.app.windows[0]!;
    expect(win.width).toBe(1220);
    expect(win.height).toBe(780);
    expect(win.minWidth).toBe(900);
    expect(win.minHeight).toBe(640);
  });

  it('shows echo as Built-in / Available in Desktop Local Runner settings even if CLI detect omits it', () => {
    const uiDir = resolve('../../apps/escurel-desktop/ui');
    const modDir = resolve(uiDir, 'modules');
    const uiFiles = [
      resolve(uiDir, 'app.js'),
      ...(existsSync(modDir)
        ? readdirSync(modDir)
            .filter((f) => f.endsWith('.js'))
            .sort()
            .map((f) => resolve(modDir, f))
        : []),
    ];
    const appJs = uiFiles.map((p) => readFileSync(p, 'utf8')).join('\n');
    expect(appJs).toContain('Built-in');
    expect(appJs).toContain('isEchoHarnessAvailable');
  });

  it('resolves real skill metadata in page-app and recent runs in skill-app and diff_draft in review-app', () => {
    const pageApp = readFileSync(resolve('src/mcp-apps/page-app.ts'), 'utf8');
    expect(pageApp).toContain('listSkills');
    const skillApp = readFileSync(resolve('src/mcp-apps/skill-app.ts'), 'utf8');
    expect(skillApp).toContain('listEvents');
    const reviewApp = readFileSync(resolve('src/mcp-apps/review-app.ts'), 'utf8');
    expect(reviewApp).toContain('diffDraft');
    expect(reviewApp).toContain('Raw proposed Markdown');
  });

  it('omits dangling em-dash when skill description is empty in page-as-ui', () => {
    const src = readFileSync(resolve('src/components/page-as-ui/page-as-ui.ts'), 'utf8');
    expect(src).toContain('hideViewToggle');
    expect(src).not.toContain('— ${m.skill.summary ?? m.skill.description}');
  });
});
