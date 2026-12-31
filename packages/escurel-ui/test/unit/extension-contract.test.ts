import { describe, expect, it, vi } from 'vitest';
import {
  applyExpandVizArgs,
  buildManualTriggerEvent,
  clearTauriToolsCache,
  TauriTransport,
  type ExpandVizOptions,
} from '../../src/transport';
import type {
  ExpandRequest,
  ExpandResponse,
  PageModel,
  RenderedVizBlock,
} from '../../src/shared';
import type { VizBlockSummary } from '../../src/shared/types';
import * as uiShared from '../../src/shared';
import * as uiMarkdown from '../../src/shared/markdown';
import * as desktopEntry from '../../src/desktop-entry';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

describe('sparrow & extension-author contract (origin/main -> HEAD)', () => {
  it('preserves ExpandVizOptions & boolean renderViz backward compatibility and clamps width', () => {
    const legacyArgs: Record<string, unknown> = { page_id: 'p1' };
    applyExpandVizArgs(legacyArgs, true);
    expect(legacyArgs).toEqual({ page_id: 'p1', render_viz: true });

    const offArgs: Record<string, unknown> = { page_id: 'p1' };
    applyExpandVizArgs(offArgs, false);
    expect(offArgs).toEqual({ page_id: 'p1' });

    const opts: ExpandVizOptions = { renderViz: true, vizTheme: 'dark', vizWidth: 100 };
    const clampedLow: Record<string, unknown> = { page_id: 'p1' };
    applyExpandVizArgs(clampedLow, opts);
    expect(clampedLow).toEqual({
      page_id: 'p1',
      render_viz: true,
      viz_theme: 'dark',
      viz_width: 240,
    });

    const clampedHigh: Record<string, unknown> = { page_id: 'p1' };
    applyExpandVizArgs(clampedHigh, { renderViz: true, vizTheme: 'light', vizWidth: 9999 });
    expect(clampedHigh).toEqual({
      page_id: 'p1',
      render_viz: true,
      viz_theme: 'light',
      viz_width: 1600,
    });

    const req: ExpandRequest = {
      page_id: 'markdown/instances/report/q4.md',
      render_viz: false,
      viz_summary: true,
      viz_theme: 'dark',
      viz_width: 760,
    };
    expect(req.viz_summary).toBe(true);
  });

  it('supports optional label/alt/text_summary/error_code on RenderedVizBlock and VizBlockSummary', () => {
    const rendered: RenderedVizBlock = {
      index: 0,
      kind: 'map',
      src: 'data:image/svg+xml;base64,AA==',
      alt: 'Regional delivery map',
      text_summary: '4 regions',
      truncated: false,
      active_filters: [{ name: 'region', value: 'EU' }],
      error_code: 'sql_error',
    };
    const summary: VizBlockSummary = {
      index: 0,
      kind: 'chart',
      caption: 'On-time %',
      text_summary: 'Alpha 94%',
      data_preview: {
        columns: ['supplier', 'pct'],
        rows: [['Alpha', 94]],
        shown_rows: 1,
        total_rows: 1,
        truncated: false,
      },
    };
    const resp: ExpandResponse = {
      page: null,
      frontmatter: {},
      body: '',
      blocks: [],
      wikilinks_out: [],
      visualizations: [summary],
      rendered_viz: [rendered],
    };
    const page: Pick<PageModel, 'pageId' | 'renderedViz'> = {
      pageId: 'p1',
      renderedViz: resp.rendered_viz,
    };
    expect(page.renderedViz?.[0]?.kind).toBe('map');
    expect(resp.visualizations?.[0]?.data_preview?.shown_rows).toBe(1);
  });

  it('keeps buildManualTriggerEvent backward-compatible while forwarding optional eventId', () => {
    const base = buildManualTriggerEvent({ skill: 'triage', mode: 'run' });
    expect(base).not.toHaveProperty('event_id');

    const withId = buildManualTriggerEvent({
      skill: 'triage',
      mode: 'plan',
      eventId: '  evt-123  ',
    });
    expect(withId.event_id).toBe('evt-123');
  });

  it('scopes TauriTransport tools/list cache by targetId and supports clearTauriToolsCache', async () => {
    clearTauriToolsCache();
    const invoke = vi.fn(async (_cmd: string, payload?: Record<string, unknown>) => {
      if (payload?.method === 'tools/list') {
        return { tools: [{ name: 'expand' }, { name: 'list_skills' }] };
      }
      return { structuredContent: { page: null, frontmatter: {}, body: '', blocks: [], wikilinks_out: [] } };
    });

    const a1 = new TauriTransport({ workspace: 'ws', targetId: 'target-a', invoke });
    const a2 = new TauriTransport({ workspace: 'ws', targetId: 'target-a', invoke });
    const b1 = new TauriTransport({ workspace: 'ws', targetId: 'target-b', invoke });

    expect(await a1.listToolDescriptors()).toHaveLength(2);
    expect(await a2.listToolDescriptors()).toHaveLength(2);
    expect(invoke).toHaveBeenCalledTimes(1);

    expect(await b1.listToolDescriptors()).toHaveLength(2);
    expect(invoke).toHaveBeenCalledTimes(2);

    clearTauriToolsCache();
    expect(await a1.listToolDescriptors()).toHaveLength(2);
    expect(invoke).toHaveBeenCalledTimes(3);
    clearTauriToolsCache();
  });

  it('exports the desktop-entry helpers and canonical markdown API', () => {
    expect(typeof desktopEntry.createTauriTransport).toBe('function');
    expect(typeof desktopEntry.clearTauriToolsCache).toBe('function');
    expect(typeof desktopEntry.mountEscurelExplorer).toBe('function');
    expect(typeof desktopEntry.mountEscurelInbox).toBe('function');

    expect(typeof uiMarkdown.parseMarkdown).toBe('function');
    expect(typeof uiMarkdown.parseInline).toBe('function');
    expect(typeof uiMarkdown.isVizLang).toBe('function');
    expect(typeof uiMarkdown.parseVizFence).toBe('function');
    expect(typeof uiMarkdown.bucketVizWidth).toBe('function');
    expect(typeof uiMarkdown.hasVizBlocks).toBe('function');
    expect(typeof uiMarkdown.chartRefs).toBe('function');
    expect(typeof uiMarkdown.chartKey).toBe('function');

    expect(uiShared.bucketVizWidth(0, false)).toBe(760);
    expect(uiShared.bucketVizWidth(0, true)).toBe(360);
    expect(uiMarkdown.isVizLang('sql')).toBe(false);
    expect(uiMarkdown.isVizLang('{sql}')).toBe(true);
    expect(uiMarkdown.isVizLang('anofox-viz')).toBe(true);
    expect(uiMarkdown.hasVizBlocks('```anofox-viz\nSELECT 1\n```')).toBe(true);

    const blocks = uiMarkdown.parseMarkdown(
      '> [!NOTE] Heads up\n> Check [[customer::acme]]\n\n| A | B |\n|---|---|\n| 1 | 2 |',
    );
    expect(blocks.some((b) => b.t === 'alert' && b.variant === 'note')).toBe(true);
    expect(blocks.some((b) => b.t === 'table')).toBe(true);
  });

  it('pins UI compatibility contracts for Reject copy, mobile events, loading element, and hideStartRunner', () => {
    const srcRoot = resolve(import.meta.dirname, '../../src');
    const draftReview = readFileSync(resolve(srcRoot, 'components/shared/draft-review.ts'), 'utf8');
    // Visible button label renamed to Reject, while event name stays draft-discard for host compatibility.
    expect(draftReview).toContain("new CustomEvent<DraftDiscardEventDetail>('draft-discard'");
    expect(draftReview).toMatch(/\bReject\b/);

    const inboxPanel = readFileSync(resolve(srcRoot, 'components/inbox-panel/inbox-panel.ts'), 'utf8');
    expect(inboxPanel).toContain("'escurel-mobile-detail-close'");
    expect(inboxPanel).toContain("'escurel-mobile-approval-open'");
    expect(inboxPanel).toContain('compactMobile');

    const runTarget = readFileSync(resolve(srcRoot, 'components/shared/run-target.ts'), 'utf8');
    expect(runTarget).toContain('hideStartRunner = false');

    const loadingState = readFileSync(resolve(srcRoot, 'components/shared/loading-state.ts'), 'utf8');
    expect(loadingState).toContain("customElements.define('escurel-loading-state', EscurelLoadingState)");
  });
});
