/** A frontmatter value as a person reads it: lists joined with commas, objects as JSON, nothing for null. */
export function fieldText(value: unknown): string {
  if (value === null || value === undefined) return '';
  if (Array.isArray(value)) return value.map(fieldText).filter(Boolean).join(', ');
  if (typeof value === 'object') return JSON.stringify(value);
  return String(value);
}

export type TextPart = { text: string } | { wikilink: string; label: string };

/** Splits text around its `[[skill::id|label]]` links; a link is labelled by its alias, else by its id. */
export function splitWikilinks(value: string): TextPart[] {
  const parts: TextPart[] = [];
  let last = 0;
  for (const m of value.matchAll(/\[\[([^[\]]+)\]\]/g)) {
    if (m.index > last) parts.push({ text: value.slice(last, m.index) });
    const [target = '', alias] = m[1]!.split('|');
    const id = target.split('::').pop()!.split(/[#@]/)[0]!;
    parts.push({ wikilink: m[0], label: alias?.trim() || id.trim() || target });
    last = m.index + m[0].length;
  }
  if (last < value.length) parts.push({ text: value.slice(last) });
  return parts;
}
