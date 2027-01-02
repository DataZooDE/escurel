/**
 * Canonical MCP tool profile sets matching `crates/escurel-server/src/mcp/profile.rs`.
 */
export const PERSONAL_PROFILE_TOOL_NAMES = [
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
] as const;

export const KNOWLEDGE_EXTRA_TOOL_NAMES = [
  'fetch_blob',
  'validate',
  'list_events',
  'query_instance',
] as const;

export const KNOWLEDGE_PROFILE_TOOL_NAMES = [
  ...PERSONAL_PROFILE_TOOL_NAMES,
  ...KNOWLEDGE_EXTRA_TOOL_NAMES,
] as const;

export type ToolProfileFilter = 'personal' | 'knowledge' | 'all';

export const PERSONAL_PROFILE_TOOL_SET: ReadonlySet<string> = new Set(PERSONAL_PROFILE_TOOL_NAMES);
export const KNOWLEDGE_PROFILE_TOOL_SET: ReadonlySet<string> = new Set(KNOWLEDGE_PROFILE_TOOL_NAMES);

export function filterToolsByProfile<T extends { name: string }>(
  tools: readonly T[],
  profile: ToolProfileFilter,
): T[] {
  if (profile === 'personal') {
    return tools.filter((t) => PERSONAL_PROFILE_TOOL_SET.has(t.name));
  }
  if (profile === 'knowledge') {
    return tools.filter((t) => KNOWLEDGE_PROFILE_TOOL_SET.has(t.name));
  }
  return [...tools];
}
