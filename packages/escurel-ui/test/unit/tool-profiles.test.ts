import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import {
  KNOWLEDGE_EXTRA_TOOL_NAMES,
  KNOWLEDGE_PROFILE_TOOL_NAMES,
  PERSONAL_PROFILE_TOOL_NAMES,
  filterToolsByProfile,
} from '../../src/shared/toolProfiles';

const EXPECTED_PERSONAL = [
  'list_skills',
  'list_instances',
  'search',
  'resolve',
  'expand',
  'neighbours',
  'update_page',
  'delete_page',
  'ingest_upload',
  'provenance_ancestry',
];

const EXPECTED_KNOWLEDGE_EXTRA = [
  'fetch_blob',
  'validate',
  'capture_event',
  'list_events',
  'list_inbox',
  'assign_event',
  'dismiss_event',
  'query_instance',
  'list_drafts',
  'diff_draft',
  'promote_draft',
  'discard_draft',
];

describe('canonical MCP tool profiles', () => {
  it('exports the exact 10 personal and 21 knowledge tool names', () => {
    expect([...PERSONAL_PROFILE_TOOL_NAMES]).toEqual(EXPECTED_PERSONAL);
    expect([...KNOWLEDGE_EXTRA_TOOL_NAMES]).toEqual(EXPECTED_KNOWLEDGE_EXTRA);
    expect([...KNOWLEDGE_PROFILE_TOOL_NAMES]).toEqual([
      ...EXPECTED_PERSONAL,
      ...EXPECTED_KNOWLEDGE_EXTRA,
    ]);
    expect(new Set(PERSONAL_PROFILE_TOOL_NAMES).size).toBe(10);
    expect(new Set(KNOWLEDGE_PROFILE_TOOL_NAMES).size).toBe(22);
  });

  it('filters tool descriptors strictly by personal, knowledge, and all profiles', () => {
    const tools = [
      ...KNOWLEDGE_PROFILE_TOOL_NAMES.map((name) => ({ name, scope: 'agent' as const })),
      { name: 'whoami', scope: 'agent' as const },
      { name: 'list_runtimes', scope: 'agent' as const },
      { name: 'usage_report', scope: 'admin' as const },
    ];

    expect(filterToolsByProfile(tools, 'personal').map((t) => t.name)).toEqual(EXPECTED_PERSONAL);
    expect(filterToolsByProfile(tools, 'knowledge').map((t) => t.name)).toEqual([
      ...EXPECTED_PERSONAL,
      ...EXPECTED_KNOWLEDGE_EXTRA,
    ]);
    expect(filterToolsByProfile(tools, 'all')).toHaveLength(tools.length);
  });

  it('preserves strict CSP hygiene in inspector-shell.ts and desktop-entry.ts', () => {
    for (const rel of [
      'src/shared/toolProfiles.ts',
      'src/components/inspector/inspector-shell.ts',
      'src/desktop-entry.ts',
    ]) {
      const src = readFileSync(resolve(rel), 'utf8');
      expect(src).not.toMatch(/\bstyle\s*=\s*["'{`]/);
      expect(src).not.toMatch(/\binnerHTML\b/);
      expect(src).not.toMatch(/\bouterHTML\b/);
      expect(src).not.toMatch(/\bunsafeHTML\b/);
      // No external resource loads (ignoring sample Markdown fixture text inside DEFAULT_SAMPLE_MD).
      expect(src).not.toMatch(/(?:src|href|url)\s*[=(]\s*["']?https?:\/\//i);
    }
    expect(readFileSync(resolve('src/shared/toolProfiles.ts'), 'utf8')).not.toMatch(/https?:\/\//);
    expect(readFileSync(resolve('src/desktop-entry.ts'), 'utf8')).not.toMatch(/https?:\/\//);
  });
});
