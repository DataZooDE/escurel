import { describe, expect, it } from 'vitest';
import { applyFrontmatterFieldEdits, extractEditableFrontmatterFields } from '../../src/shared/draftEdit';

describe('applyFrontmatterFieldEdits', () => {
  it('updates existing scalar keys and adds new keys with YAML-safe double quoting', () => {
    const input = [
      '---',
      'kind: instance',
      'skill: decision',
      'id: dec-01',
      'title: Old title',
      'status: proposed',
      '---',
      '',
      '## Body',
      '',
      'Keep this status: proposed line untouched.',
    ].join('\n');

    const output = applyFrontmatterFieldEdits(input, {
      title: 'Prüfbericht: "Übermaß" \\ Q4',
      status: 'approved',
      owner: 'Müllers: Team',
    });

    expect(output).toContain('kind: instance');
    expect(output).toContain('skill: decision');
    expect(output).toContain('id: dec-01');
    expect(output).toContain('title: "Prüfbericht: \\"Übermaß\\" \\\\ Q4"');
    expect(output).toContain('status: "approved"');
    expect(output).toContain('owner: "Müllers: Team"');
    expect(output).toContain('## Body\n\nKeep this status: proposed line untouched.');
  });

  it('ignores plumbing keys and never mutates them', () => {
    const input = [
      '---',
      'kind: instance',
      'skill: vendor',
      'id: nordic',
      'page_kind: instance',
      'base_version: v4',
      'backend_ref:',
      '  provider: postgres',
      '  table: vendors',
      'risk_tier: medium',
      '---',
      '',
      'Body text.',
    ].join('\n');

    const output = applyFrontmatterFieldEdits(input, {
      kind: 'skill',
      skill: 'hacked',
      id: 'evil',
      backend_ref: 'broken',
      page_kind: 'skill',
      base_version: 'v999',
      risk_tier: 'high',
    });

    expect(output).toContain('kind: instance');
    expect(output).toContain('skill: vendor');
    expect(output).toContain('id: nordic');
    expect(output).toContain('page_kind: instance');
    expect(output).toContain('base_version: v4');
    expect(output).toContain('backend_ref:\n  provider: postgres\n  table: vendors');
    expect(output).toContain('risk_tier: "high"');
  });

  it('never corrupts nested YAML blocks when editing adjacent keys', () => {
    const input = [
      '---',
      'title: Plan',
      'nested:',
      '  status: inner-value',
      '  items:',
      '    - one',
      'status: draft',
      '---',
      'Body',
    ].join('\n');

    const output = applyFrontmatterFieldEdits(input, { status: 'final' });
    expect(output).toContain('nested:\n  status: inner-value\n  items:\n    - one');
    expect(output).toContain('\nstatus: "final"\n---');
  });

  it('prepends frontmatter when markdown has none and preserves UTF-8 BOM & CRLF', () => {
    const noFm = applyFrontmatterFieldEdits('# Hello\n\nWorld', { title: 'Note: A' });
    expect(noFm).toBe('---\ntitle: "Note: A"\n---\n# Hello\n\nWorld');

    const crlf = '\uFEFF---\r\ntitle: Old\r\n---\r\n\r\nBody\r\n';
    const updated = applyFrontmatterFieldEdits(crlf, { title: 'New' });
    expect(updated).toBe('\uFEFF---\r\ntitle: "New"\r\n---\r\n\r\nBody\r\n');
  });

  it('returns markdown unchanged when edits are empty or contain only plumbing keys', () => {
    const input = '---\nkind: instance\ntitle: Same\n---\nBody';
    expect(applyFrontmatterFieldEdits(input, {})).toBe(input);
    expect(applyFrontmatterFieldEdits(input, { kind: 'other', skill: 'x' })).toBe(input);
  });

  it('does not overwrite nested YAML block key values as scalars', () => {
    const input = [
      '---',
      'title: Item',
      'backend_meta:',
      '  host: localhost',
      '  port: 5432',
      '---',
      'Body',
    ].join('\n');

    const output = applyFrontmatterFieldEdits(input, { backend_meta: 'oops', title: 'Updated' });
    expect(output).toContain('backend_meta:\n  host: localhost\n  port: 5432');
    expect(output).toContain('title: "Updated"');
  });

  it('handles multiline scalar values safely via JSON double-quoting', () => {
    const input = '---\ntitle: Test\n---\nBody';
    const output = applyFrontmatterFieldEdits(input, { summary: 'Line 1\nLine 2' });
    expect(output).toContain('summary: "Line 1\\nLine 2"');
  });

  it('skips flow arrays and flow maps in extractEditableFrontmatterFields', () => {
    const input = [
      '---',
      'kind: instance',
      'title: Editable',
      'tags: [alpha, beta]',
      'meta: { owner: bob }',
      'status: proposed',
      '---',
      'Body',
    ].join('\n');

    expect(extractEditableFrontmatterFields(input)).toEqual([
      { key: 'title', value: 'Editable' },
      { key: 'status', value: 'proposed' },
    ]);
  });
});
