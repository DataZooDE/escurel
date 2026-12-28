import { describe, expect, it } from 'vitest';
import {
  isVizLang as uiIsVizLang,
  parseVizFence as uiParseVizFence,
} from '../../../../packages/escurel-ui/src/shared/markdown';
import { isVizLang, parseVizFence } from '../../src/shared/markdown';
import { buildPageModel } from '../../src/shared/page';
import type { ExpandResponse, RenderedVizBlock, Skill } from '../../src/client/types';

describe('markdown parseVizFence parity', () => {
  it('matches packages/escurel-ui on language detection and shared directives', () => {
    for (const lang of ['{sql}', '{sql label=a}', 'anofox-viz', 'anofox', 'viz', 'sql', undefined]) {
      expect(isVizLang(lang), String(lang)).toBe(uiIsVizLang(lang));
    }

    const fence = [
      '#| include: false',
      '#| label: "setup-vars"',
      '#| fig-cap: "Caption text"',
      'SELECT 1;',
    ].join('\n');
    expect(parseVizFence(fence)).toEqual(uiParseVizFence(fence));
  });

  it('parses fig-alt, alt, width, height, theme, include, label, and caption directives', () => {
    const fullSrc = [
      '#| label: fig-sales',
      '#| fig-cap: "Monthly sales"',
      '#| fig-alt: "Bar chart of monthly sales"',
      '#| width: 640',
      '#| height: 280',
      '#| theme: dark',
      '#| include: true',
      'SELECT * FROM sales;',
    ].join('\n');
    const full = parseVizFence(fullSrc);
    expect(full).toEqual({
      include: true,
      label: 'fig-sales',
      caption: 'Monthly sales',
      alt: 'Bar chart of monthly sales',
      width: 640,
      height: 280,
      theme: 'dark',
      sql: 'SELECT * FROM sales;',
    });
    expect(uiParseVizFence(fullSrc)).toEqual(full);

    const fallbackSrc = [
      '#| tbl-cap: "Summary table"',
      '#| alt: "Table summary"',
      '#| width: 100',
      '#| height: 5000',
      '#| theme: LIGHT',
      '#| include: false',
      'SELECT 1;',
    ].join('\n');
    const fallback = parseVizFence(fallbackSrc);
    expect(fallback).toEqual({
      include: false,
      caption: 'Summary table',
      alt: 'Table summary',
      width: 240,
      height: 1200,
      theme: 'light',
      sql: 'SELECT 1;',
    });
    expect(uiParseVizFence(fallbackSrc)).toEqual(fallback);

    const captionFallbackSrc = [
      '#| caption: "Plain cap"',
      '#| width: 9999',
      '#| height: 40',
      '#| theme: other',
      'SELECT 2;',
    ].join('\n');
    const captionFallback = parseVizFence(captionFallbackSrc);
    expect(captionFallback).toEqual({
      include: true,
      caption: 'Plain cap',
      width: 1600,
      height: 120,
      theme: 'light',
      sql: 'SELECT 2;',
    });
    expect(uiParseVizFence(captionFallbackSrc)).toEqual(captionFallback);
  });

  it('ignores invalid numeric width/height values and empty caption/alt directives', () => {
    const src = [
      '#| fig-cap: ""',
      '#| caption: "Fallback cap"',
      '#| fig-alt: ""',
      '#| alt: "Fallback alt"',
      '#| width: abc',
      '#| height: -10',
      'SELECT 1;',
    ].join('\n');
    const parsed = parseVizFence(src);
    expect(parsed).toEqual({
      include: true,
      caption: 'Fallback cap',
      alt: 'Fallback alt',
      sql: 'SELECT 1;',
    });
    expect(uiParseVizFence(src)).toEqual(parsed);
  });
});

describe('RenderedVizBlock fields through page model', () => {
  it('preserves alt, text_summary, truncated, active_filters, and error_code', () => {
    const okBlock: RenderedVizBlock = {
      index: 0,
      label: 'fig-orders',
      caption: 'Orders by region',
      kind: 'map',
      src: 'data:image/svg+xml;base64,PHN2Zz48L3N2Zz4=',
      alt: 'Choropleth map of orders by region',
      text_summary: 'EMEA leads with 420 orders.',
      truncated: true,
      active_filters: [{ name: 'region', value: 'EMEA' }],
    };
    const errBlock: RenderedVizBlock = {
      index: 1,
      label: 'fig-bad',
      kind: 'chart',
      error: 'Query timed out after 5s',
      error_code: 'timeout',
    };

    const expanded: ExpandResponse = {
      page: {
        page_id: 'markdown/instances/report/r1.md',
        slug: 'r1',
        skill: 'report',
        page_kind: 'instance',
      },
      frontmatter: { title: 'Regional report' },
      body: '# Report',
      blocks: [],
      wikilinks_out: [],
      rendered_viz: [okBlock, errBlock],
    };
    const skill: Skill = {
      id: 'report',
      description: 'Report',
      required_frontmatter: [],
      optional_frontmatter: [],
      is_event_typed: false,
      visibility: 'public',
      owner_field: null,
      backend: { kind: 'markdown' },
      capabilities: { writable: false, granularity: 'page', search: 'fts', supports_crdt: false },
      layer: 'overlay',
    };

    const model = buildPageModel(expanded, skill);
    expect(model.renderedViz).toEqual([okBlock, errBlock]);
  });
});
