import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { inboxPanelStyles } from '../../src/components/inbox-panel/inbox-panel.styles';
import { knowledgeExplorerStyles } from '../../src/components/knowledge-explorer/knowledge-explorer.styles';
import { runsPanelStyles } from '../../src/components/runs-panel/runs-panel.styles';
import {
  diagTone,
  formatInboxErrorMessage,
  humanizeSkillLabel,
  humanizeStatus,
  inboxBusyLabel,
  isSystemSkillId,
  isWritableMarkdownSkill,
  resolveTargetLabel,
  summarizeOutboxItems,
  titleFromInstanceOrPath,
  type InboxOutboxItem,
} from '../../src/components/inbox-panel/inbox-panel.helpers';
import type { Event as EscurelEvent, Skill } from '../../src/shared/types';

const SRC_ROOT = resolve(import.meta.dirname, '../../src');

const baseSkill: Skill = {
  id: 'vendor',
  title: 'Vendor',
  description: 'Vendors',
  required_frontmatter: [],
  optional_frontmatter: [],
  is_event_typed: false,
  visibility: 'public',
  owner_field: null,
  backend: { kind: 'markdown' },
  capabilities: { writable: true, granularity: 'page', search: 'hybrid', supports_crdt: false },
  layer: 'overlay',
  autonomy: 'auto',
};

const baseEvent: EscurelEvent = {
  event_id: 'evt-1',
  at: '2027-01-02T12:00:00Z',
  source: 'mobile',
  mime: 'text/plain',
  label_skill: 'vendor',
  instance_page_id: null,
  kind: 'user',
  status: 'inbox',
  title: 'Invoice delay',
  body: 'Delayed shipment from Acme',
  provenance: {},
  run_id: null,
  root_event_id: 'evt-1',
};

describe('Wave 5F (P2-38): @escurel/ui styles extraction & inbox-panel helpers', () => {
  describe('extracted *.styles.ts modules', () => {
    it('exports composed CSSResultGroup arrays with exact theme + shared + component layers', () => {
      expect(Array.isArray(inboxPanelStyles)).toBe(true);
      expect((inboxPanelStyles as unknown[]).length).toBe(4);

      expect(Array.isArray(knowledgeExplorerStyles)).toBe(true);
      expect((knowledgeExplorerStyles as unknown[]).length).toBe(3);

      expect(Array.isArray(runsPanelStyles)).toBe(true);
      expect((runsPanelStyles as unknown[]).length).toBe(2);
    });

    it('keeps component files free of inline css`` blocks and wired to extracted *.styles.ts', () => {
      const checks = [
        {
          component: 'components/inbox-panel/inbox-panel.ts',
          styles: 'components/inbox-panel/inbox-panel.styles.ts',
          symbol: 'inboxPanelStyles',
        },
        {
          component: 'components/knowledge-explorer/knowledge-explorer.ts',
          styles: 'components/knowledge-explorer/knowledge-explorer.styles.ts',
          symbol: 'knowledgeExplorerStyles',
        },
        {
          component: 'components/runs-panel/runs-panel.ts',
          styles: 'components/runs-panel/runs-panel.styles.ts',
          symbol: 'runsPanelStyles',
        },
      ];

      for (const item of checks) {
        const compSrc = readFileSync(resolve(SRC_ROOT, item.component), 'utf8');
        const stylesSrc = readFileSync(resolve(SRC_ROOT, item.styles), 'utf8');
        expect(compSrc).not.toMatch(/\bcss`/);
        expect(compSrc).toContain(`static override styles: CSSResultGroup = ${item.symbol};`);
        expect(stylesSrc).toContain(`export const ${item.symbol}: CSSResultGroup`);
      }
    });
  });

  describe('inbox-panel.helpers.ts pure helpers', () => {
    it('classifies system and writable markdown skills accurately', () => {
      expect(isSystemSkillId('escurel')).toBe(true);
      expect(isSystemSkillId('escurel:run')).toBe(true);
      expect(isSystemSkillId('escurel-agent')).toBe(true);
      expect(isSystemSkillId('vendor')).toBe(false);

      expect(isWritableMarkdownSkill(baseSkill)).toBe(true);
      expect(isWritableMarkdownSkill({ ...baseSkill, id: 'escurel-agent' })).toBe(false);
      expect(isWritableMarkdownSkill({ ...baseSkill, backend: { kind: 'git' } })).toBe(false);
      expect(
        isWritableMarkdownSkill({
          ...baseSkill,
          capabilities: { ...baseSkill.capabilities, writable: false },
        }),
      ).toBe(false);
    });

    it('derives human titles from frontmatter, slug, or page path', () => {
      expect(titleFromInstanceOrPath('markdown/instances/vendor/acme.md', { title: '  Acme Corp  ' })).toBe(
        'Acme Corp',
      );
      expect(titleFromInstanceOrPath('markdown/instances/vendor/acme.md', { name: 'Nordic Freight' })).toBe(
        'Nordic Freight',
      );
      expect(titleFromInstanceOrPath('markdown/instances/vendor/nordic_freight-co.md')).toBe(
        'Nordic Freight Co',
      );
      expect(resolveTargetLabel('markdown/instances/vendor/acme.md', {})).toBe('Acme');
      expect(
        resolveTargetLabel('markdown/instances/vendor/acme.md', {
          'markdown/instances/vendor/acme.md': { title: 'Acme Cached', skill: 'vendor' },
        }),
      ).toBe('Acme Cached');
    });

    it('maps diagnostic states and inbox event statuses cleanly across desktop and compact mobile', () => {
      expect(diagTone('eligible')).toBe('ok');
      expect(diagTone('claimed')).toBe('accent');
      expect(diagTone('awaiting_assignment')).toBe('warn');
      expect(diagTone('dead_letter')).toBe('bad');
      expect(humanizeSkillLabel('supply_chain-risk')).toBe('Supply Chain Risk');

      expect(humanizeStatus(baseEvent, undefined, { compactMobile: false })).toEqual({
        label: 'Needs assignment',
        tone: 'warn',
      });
      expect(humanizeStatus(baseEvent, undefined, { compactMobile: true })).toEqual({
        label: 'Unsorted',
        tone: 'warn',
      });
      expect(humanizeStatus(baseEvent, undefined, { hasSuggestedCandidate: true })).toEqual({
        label: 'Match suggested',
        tone: 'teal',
      });
      expect(
        humanizeStatus(
          { ...baseEvent, instance_page_id: 'markdown/instances/vendor/acme.md' },
          { state: 'unavailable' },
          { compactMobile: true },
        ),
      ).toEqual({
        label: 'Paused',
        tone: 'warn',
        hint: 'Paused — waiting for runner.',
      });
    });

    it('formats busy labels, mobile network error wording, and outbox banner summaries', () => {
      expect(inboxBusyLabel({ dismissingId: 'e1' })).toBe('Dismissing inbox item…');
      expect(inboxBusyLabel({ assigningId: 'e1' })).toBe('Assigning inbox item…');
      expect(inboxBusyLabel({ creating: true })).toBe('Creating record…');
      expect(inboxBusyLabel({ harnessStartingFor: 'e1' })).toBe('Starting harness…');
      expect(inboxBusyLabel({ triggeringEventKey: 'e1:run' })).toBe('Starting skill run…');
      expect(inboxBusyLabel({ loading: true })).toBe('Loading inbox…');

      expect(formatInboxErrorMessage('ECONNREFUSED', true)).toContain("Couldn't reach your computer");
      expect(formatInboxErrorMessage('ECONNREFUSED', false)).toBe('ECONNREFUSED');

      expect(summarizeOutboxItems([])).toBeNull();
      const items: InboxOutboxItem[] = [
        { event_id: 'e1', title: 'Photo 1', mime: 'image/jpeg', status: 'queued' },
        {
          event_id: 'e2',
          title: 'Voice note',
          mime: 'audio/webm',
          status: 'failed',
          delivery_state: 'needs_attention',
          delivery_label: 'Needs attention',
          action_label: 'Retry now',
          error: 'Too large',
        },
        { event_id: 'e3', title: 'Receipt', mime: 'image/png', status: 'queued' },
      ];
      expect(summarizeOutboxItems(items)).toEqual({
        count: 3,
        needsAttention: true,
        deliveryState: 'needs_attention',
        stateLabel: 'Needs attention',
        actionLabel: 'Retry now',
        summary: 'Photo 1, Voice note',
        more: ' +1 more',
        firstError: 'Too large',
      });
    });
  });
});
