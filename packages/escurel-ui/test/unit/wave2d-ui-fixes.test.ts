import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { buildApprovalEvent } from '../../src/transport/types';
import {
  NIDOREL_DARK_TOKENS,
  NIDOREL_LIGHT_TOKENS,
} from '../../src/theme/nidorel-light.css';

type RGB = [number, number, number];

function parseHex(hex: string): RGB {
  const clean = hex.trim().replace(/^#/, '');
  const full =
    clean.length === 3
      ? clean
          .split('')
          .map((c) => c + c)
          .join('')
      : clean;
  return [
    parseInt(full.slice(0, 2), 16),
    parseInt(full.slice(2, 4), 16),
    parseInt(full.slice(4, 6), 16),
  ];
}

function mixSrgb(fgHex: string, fgPct: number, bgHex: string): RGB {
  const fg = parseHex(fgHex);
  const bg = parseHex(bgHex);
  const a = fgPct / 100;
  return [
    Math.round(fg[0] * a + bg[0] * (1 - a)),
    Math.round(fg[1] * a + bg[1] * (1 - a)),
    Math.round(fg[2] * a + bg[2] * (1 - a)),
  ];
}

function relativeLuminance([r, g, b]: RGB): number {
  const lin = (c: number) => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
}

function contrastRatio(c1: RGB, c2: RGB): number {
  const l1 = relativeLuminance(c1);
  const l2 = relativeLuminance(c2);
  const lighter = Math.max(l1, l2);
  const darker = Math.min(l1, l2);
  return (lighter + 0.05) / (darker + 0.05);
}

const SRC_ROOT = resolve(import.meta.dirname, '../../src');

describe('Wave 2D unit contracts (P2-6, P1-22, P2-19, P2-13)', () => {
  describe('P2-6: buildApprovalEvent preserves model, thinking, and runner pin', () => {
    it('forwards model, thinking, and runnerId into provenance.manual and provenance.requires', () => {
      const ev = buildApprovalEvent({
        skill: 'vendor',
        pageId: 'markdown/instances/vendor/acme.md',
        planRunId: '01PLANRUN',
        harness: 'claude',
        model: 'opus',
        thinking: 'max',
        runnerId: 'macbook-air',
      });
      expect(ev.provenance).toEqual({
        manual: {
          mode: 'run',
          harness: 'claude',
          model: 'opus',
          thinking: 'max',
          approved_plan_run_id: '01PLANRUN',
        },
        requires: {
          harness: 'claude',
          labels: ['runner:macbook-air'],
        },
      });
    });

    it('preserves pre-resolved runnerLabel and extra requiresLabels without duplication', () => {
      const ev = buildApprovalEvent({
        skill: 'vendor',
        planRunId: '01PLANRUN2',
        harness: 'codex',
        model: 'gpt-5.4',
        thinking: 'high',
        runnerLabel: 'runner:linux-bigfox',
        requiresLabels: ['runner:linux-bigfox', 'tier:deep'],
      });
      expect(ev.provenance).toEqual({
        manual: {
          mode: 'run',
          harness: 'codex',
          model: 'gpt-5.4',
          thinking: 'high',
          approved_plan_run_id: '01PLANRUN2',
        },
        requires: {
          harness: 'codex',
          labels: ['runner:linux-bigfox', 'tier:deep'],
        },
      });
    });

    it('omits provenance.requires when no runner pin or requires constraint is given', () => {
      const ev = buildApprovalEvent({
        skill: 'vendor',
        pageId: 'instances/vendor/acme',
        planRunId: '01PLANRUN3',
        harness: 'claude',
        model: 'sonnet',
        thinking: 'medium',
      });
      expect(ev.provenance).toEqual({
        manual: {
          mode: 'run',
          harness: 'claude',
          model: 'sonnet',
          thinking: 'medium',
          approved_plan_run_id: '01PLANRUN3',
        },
      });
    });
  });

  describe('P1-22 & P2-19: WCAG AA token contrast (>= 4.5:1) & zero hardcoded light hexes in dark mode', () => {
    it('defines dedicated solid danger button tokens meeting >= 4.5:1 WCAG AA in both light and dark themes', () => {
      const lightBg = NIDOREL_LIGHT_TOKENS['--escurel-danger-solid-bg'];
      const lightFg = NIDOREL_LIGHT_TOKENS['--escurel-danger-solid-fg'];
      const darkBg = NIDOREL_DARK_TOKENS['--escurel-danger-solid-bg'];
      const darkFg = NIDOREL_DARK_TOKENS['--escurel-danger-solid-fg'];

      expect(lightBg, 'light --escurel-danger-solid-bg should be defined').toBeDefined();
      expect(lightFg, 'light --escurel-danger-solid-fg should be defined').toBeDefined();
      expect(darkBg, 'dark --escurel-danger-solid-bg should be defined').toBeDefined();
      expect(darkFg, 'dark --escurel-danger-solid-fg should be defined').toBeDefined();

      expect(contrastRatio(parseHex(lightFg!), parseHex(lightBg!))).toBeGreaterThanOrEqual(4.5);
      expect(contrastRatio(parseHex(darkFg!), parseHex(darkBg!))).toBeGreaterThanOrEqual(4.5);
    });

    it('maintains >= 4.5:1 contrast for semantic tinted pills/banners in both light and dark themes', () => {
      for (const [label, tokens] of [
        ['light', NIDOREL_LIGHT_TOKENS],
        ['dark', NIDOREL_DARK_TOKENS],
      ] as const) {
        const bg = tokens['--vscode-editor-background']!;
        const sideBg = tokens['--vscode-sideBar-background']!;
        const fg = tokens['--vscode-foreground']!;
        const desc = tokens['--vscode-descriptionForeground']!;
        const warn = tokens['--vscode-editorWarning-foreground']!;
        const green = tokens['--vscode-charts-green']!;
        const err = tokens['--vscode-errorForeground']!;
        const link = tokens['--vscode-textLink-foreground']!;

        // Key-field tinted cards (12% mix over editor background)
        for (const tint of [warn, green, err]) {
          const cardBg = mixSrgb(tint, 12, bg);
          expect(
            contrastRatio(parseHex(fg), cardBg),
            `${label} foreground on 12% ${tint} card`,
          ).toBeGreaterThanOrEqual(4.5);
          expect(
            contrastRatio(parseHex(desc), cardBg),
            `${label} descriptionForeground on 12% ${tint} card`,
          ).toBeGreaterThanOrEqual(4.5);
        }

        // Semantic verdict/warning/chip foregrounds on tinted backgrounds
        expect(
          contrastRatio(parseHex(warn), mixSrgb(warn, 14, sideBg)),
          `${label} warning badge on sidebar`,
        ).toBeGreaterThanOrEqual(4.5);
        expect(
          contrastRatio(parseHex(warn), mixSrgb(warn, 12, bg)),
          `${label} warning banner on editor`,
        ).toBeGreaterThanOrEqual(4.5);
        expect(
          contrastRatio(parseHex(green), mixSrgb(green, 12, bg)),
          `${label} green verdict pill`,
        ).toBeGreaterThanOrEqual(4.5);
        expect(
          contrastRatio(parseHex(link), mixSrgb(link, 14, bg)),
          `${label} wikilink chip`,
        ).toBeGreaterThanOrEqual(4.5);
      }
    });

    it('removes hardcoded light-only background/chip hexes from review-app.ts and knowledge-explorer.ts', () => {
      const reviewApp = readFileSync(resolve(SRC_ROOT, 'mcp-apps/review-app.ts'), 'utf8');
      for (const badHex of ['#FFFBEB', '#F0FDF4', '#FEF2F2', '#DCFCE7', '#FEF3C7', '#E6F4F1', '#99D5CE', '#FCD34D']) {
        expect(reviewApp, `review-app.ts must not hardcode ${badHex}`).not.toContain(badHex);
      }

      const explorer = readFileSync(
        resolve(SRC_ROOT, 'components/knowledge-explorer/knowledge-explorer.ts'),
        'utf8',
      );
      const explorerStyles = readFileSync(
        resolve(SRC_ROOT, 'components/knowledge-explorer/knowledge-explorer.styles.ts'),
        'utf8',
      );
      for (const badHex of ['#E6F4F1', '#D1ECE7', '#99D5CE', '#FEF3C7', '#FCD34D', '#084C46']) {
        expect(explorer, `knowledge-explorer.ts must not hardcode ${badHex}`).not.toContain(badHex);
        expect(
          explorerStyles,
          `knowledge-explorer.styles.ts must not hardcode ${badHex}`,
        ).not.toContain(badHex);
      }

      const draftReview = readFileSync(
        resolve(SRC_ROOT, 'components/shared/draft-review.ts'),
        'utf8',
      );
      expect(draftReview).not.toMatch(/button\.danger-solid\s*\{[^}]*var\(--vscode-errorForeground/);
    });
  });

  describe('P2-13: Approve / Reject copy unification and knowledge-explorer .compactMobile wiring', () => {
    it('uses Reject instead of Discard across inbox-panel, knowledge-explorer, and review-app', () => {
      const inboxPanel = readFileSync(
        resolve(SRC_ROOT, 'components/inbox-panel/inbox-panel.ts'),
        'utf8',
      );
      expect(inboxPanel).toContain('<kbd>R</kbd> Reject');
      expect(inboxPanel).not.toContain('<kbd>R</kbd> Discard');
      expect(inboxPanel).not.toContain("? 'Approved' : 'Discarded'");

      const explorer = readFileSync(
        resolve(SRC_ROOT, 'components/knowledge-explorer/knowledge-explorer.ts'),
        'utf8',
      );
      expect(explorer).not.toContain("? 'Approved' : 'Discarded'");
      expect(explorer).not.toContain('Discard this draft?');
      expect(explorer).not.toContain("button: 'Discard draft'");
      expect(explorer).toContain('.compactMobile=${this.compactMobile}');

      const reviewApp = readFileSync(resolve(SRC_ROOT, 'mcp-apps/review-app.ts'), 'utf8');
      expect(reviewApp).not.toContain("= 'Discard'");
      expect(reviewApp).not.toContain("'Discard this draft?'");
      expect(reviewApp).not.toContain("'Discarded.'");
      expect(reviewApp).toContain("= 'Reject'");
      expect(reviewApp).toContain("'Reject this draft?'");
      expect(reviewApp).toContain("'Rejected.'");
    });
  });
});
