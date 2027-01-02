import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import {
  KNOWLEDGE_EXTRA_TOOL_NAMES,
  KNOWLEDGE_PROFILE_TOOL_NAMES,
  PERSONAL_PROFILE_TOOL_NAMES,
  filterToolsByProfile,
} from '../../src/shared/toolProfiles';

function parseRustConstStringSlice(source: string, constName: string): string[] {
  const re = new RegExp(`const\\s+${constName}\\s*:\\s*&\\[&str\\]\\s*=\\s*&\\[([\\s\\S]*?)\\];`);
  const match = source.match(re);
  if (!match || !match[1]) {
    throw new Error(`Could not locate Rust slice ${constName} in profile.rs`);
  }
  const items: string[] = [];
  for (const m of match[1].matchAll(/"([^"]+)"/g)) {
    items.push(m[1]!);
  }
  return items;
}

const EXPECTED_PERSONAL = [
  'list_skills',
  'list_instances',
  'search',
  'resolve',
  'expand',
  'export_page',
  'neighbours',
  'update_page',
  'delete_page',
  'ingest_upload',
  'provenance_ancestry',
  'capture_event',
  'list_inbox',
  'assign_event',
  'dismiss_event',
  'list_drafts',
  'diff_draft',
  'promote_draft',
  'discard_draft',
];

const EXPECTED_KNOWLEDGE_EXTRA = [
  'fetch_blob',
  'validate',
  'list_events',
  'query_instance',
];

describe('canonical MCP tool profiles', () => {
  it('exports the exact 19 personal and 23 knowledge tool names', () => {
    expect([...PERSONAL_PROFILE_TOOL_NAMES]).toEqual(EXPECTED_PERSONAL);
    expect([...KNOWLEDGE_EXTRA_TOOL_NAMES]).toEqual(EXPECTED_KNOWLEDGE_EXTRA);
    expect([...KNOWLEDGE_PROFILE_TOOL_NAMES]).toEqual([
      ...EXPECTED_PERSONAL,
      ...EXPECTED_KNOWLEDGE_EXTRA,
    ]);
    expect(new Set(PERSONAL_PROFILE_TOOL_NAMES).size).toBe(19);
    expect(new Set(KNOWLEDGE_PROFILE_TOOL_NAMES).size).toBe(23);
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

  it('matches crates/escurel-server/src/mcp/profile.rs with 100% set equality (P1-24)', () => {
    const profileRsPath = resolve('../../crates/escurel-server/src/mcp/profile.rs');
    if (!existsSync(profileRsPath)) return;
    const rustSrc = readFileSync(profileRsPath, 'utf8');
    const rustPersonal = parseRustConstStringSlice(rustSrc, 'PERSONAL_PROFILE_TOOLS');
    const rustKnowledgeExtra = parseRustConstStringSlice(rustSrc, 'KNOWLEDGE_EXTRA_TOOLS');
    const rustKnowledge = [...rustPersonal, ...rustKnowledgeExtra];

    expect(new Set(PERSONAL_PROFILE_TOOL_NAMES)).toEqual(new Set(rustPersonal));
    expect(PERSONAL_PROFILE_TOOL_NAMES.length).toBe(rustPersonal.length);

    expect(new Set(KNOWLEDGE_EXTRA_TOOL_NAMES)).toEqual(new Set(rustKnowledgeExtra));
    expect(KNOWLEDGE_EXTRA_TOOL_NAMES.length).toBe(rustKnowledgeExtra.length);

    expect(new Set(KNOWLEDGE_PROFILE_TOOL_NAMES)).toEqual(new Set(rustKnowledge));
    expect(KNOWLEDGE_PROFILE_TOOL_NAMES.length).toBe(rustKnowledge.length);
  });

  it('removes hand-copied tool profile lists from Desktop app.js/modules and consumes escurel-explorer.js exports (P1-24)', () => {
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
    expect(appJs).not.toMatch(/const\s+PERSONAL_PROFILE_TOOL_NAMES\s*=/);
    expect(appJs).not.toMatch(/const\s+KNOWLEDGE_PROFILE_TOOL_NAMES\s*=/);
    expect(appJs).toContain('filterToolsByProfile');

    const desktopEntry = readFileSync(resolve('src/desktop-entry.ts'), 'utf8');
    expect(desktopEntry).toMatch(/export\s+[\s\S]*from\s+['"]\.\/shared\/toolProfiles['"]/);
    expect(desktopEntry).toMatch(/export\s+[\s\S]*from\s+['"]\.\/shared\/inboxGrouping['"]/);
  });
});
