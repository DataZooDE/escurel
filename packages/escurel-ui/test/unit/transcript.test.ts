import { describe, expect, it } from 'vitest';
import {
  decodeBase64Utf8,
  formatTranscriptBytes,
  normalizeTranscriptKind,
  parseTranscriptJsonl,
  stripAnsi,
  transcriptCategory,
  tryParseJsonPayload,
} from '../../src/shared/transcript';

describe('shared transcript parser & helpers', () => {
  it('parses real escurel-runner-core JSONL with RFC 3339 ts, args_digest, multiline markdown, and multi-attempt offsets', () => {
    const raw = [
      JSON.stringify({
        ts: '2026-12-26T05:10:00.000000Z',
        attempt: 1,
        kind: 'thinking',
        summary: 'Checking supplier lead-time history first.',
      }),
      JSON.stringify({
        ts: '2026-12-26T05:10:01.500000Z',
        attempt: 1,
        kind: 'tool_call',
        name: 'mcp__escurel__expand',
        args_digest: 'sha256:9f2c0011',
        input: { page_id: 'markdown/instances/supplier/sup-04.md', full: true },
        summary: '',
      }),
      JSON.stringify({
        ts: '2026-12-26T05:10:02.000000Z',
        attempt: 1,
        kind: 'tool_result',
        name: 'mcp__escurel__expand',
        summary: '{"page":{"slug":"sup-04"},"lead_time_days":18.1}',
      }),
      JSON.stringify({
        ts: '2026-12-26T05:10:04.250000Z',
        attempt: 2,
        kind: 'message',
        summary: '### Summary\n\n- Updated **SUP-04** lead time\n- Preserved `18.1d` value',
      }),
      JSON.stringify({
        ts: '2026-12-26T05:10:05.000000Z',
        attempt: 2,
        kind: 'stderr',
        summary: '\u001b[31mwarning:\u001b[0m minor retry notice',
      }),
    ].join('\n');

    const records = parseTranscriptJsonl(raw);
    expect(records).toHaveLength(5);

    expect(records[0]).toMatchObject({
      i: 0,
      kind: 'thinking',
      attempt: 1,
      offsetMs: 0,
      summary: 'Checking supplier lead-time history first.',
    });

    expect(records[1]).toMatchObject({
      i: 1,
      kind: 'tool_call',
      attempt: 1,
      name: 'mcp__escurel__expand',
      digest: 'sha256:9f2c0011',
      offsetMs: 1500,
    });
    expect(records[1]!.detail).toContain('"page_id": "markdown/instances/supplier/sup-04.md"');
    expect(records[1]!.summary).toContain('page_id');

    expect(records[2]).toMatchObject({
      i: 2,
      kind: 'tool_result',
      attempt: 1,
      name: 'mcp__escurel__expand',
      offsetMs: 2000,
    });

    expect(records[3]).toMatchObject({
      i: 3,
      kind: 'message',
      attempt: 2,
      offsetMs: 4250,
    });
    // Preserves newlines and markdown intact (never collapsed into a single line).
    expect(records[3]!.summary).toContain('### Summary\n\n- Updated **SUP-04**');

    expect(records[4]).toMatchObject({
      i: 4,
      kind: 'stderr',
      attempt: 2,
      offsetMs: 5000,
      summary: 'warning: minor retry notice',
    });
  });

  it('normalizes Claude Code stream-json and runner kind aliases cleanly', () => {
    expect(normalizeTranscriptKind('assistant')).toBe('message');
    expect(normalizeTranscriptKind('tool_use')).toBe('tool_call');
    expect(normalizeTranscriptKind('tool_output')).toBe('tool_result');
    expect(normalizeTranscriptKind('thinking')).toBe('thinking');
    expect(normalizeTranscriptKind('progress')).toBe('progress');
    expect(normalizeTranscriptKind('system')).toBe('system');
    expect(normalizeTranscriptKind('result')).toBe('result');
    expect(normalizeTranscriptKind('stderr')).toBe('stderr');
    expect(normalizeTranscriptKind('error')).toBe('error');
    expect(normalizeTranscriptKind('command')).toBe('command');
  });

  it('categorizes kinds into output, tools, and errors', () => {
    expect(transcriptCategory('message')).toBe('output');
    expect(transcriptCategory('thinking')).toBe('output');
    expect(transcriptCategory('progress')).toBe('output');
    expect(transcriptCategory('system')).toBe('output');
    expect(transcriptCategory('result')).toBe('output');
    expect(transcriptCategory('tool_call')).toBe('tools');
    expect(transcriptCategory('tool_result')).toBe('tools');
    expect(transcriptCategory('command')).toBe('tools');
    expect(transcriptCategory('error')).toBe('errors');
    expect(transcriptCategory('stderr')).toBe('errors');
  });

  it('extracts compact previews and formatted JSON from structured payloads', () => {
    const parsed = tryParseJsonPayload('{"page_id":"instances/supplier/sup-04.md","limit":25}');
    expect(parsed).not.toBeNull();
    expect(parsed!.compact).toContain('page_id');
    expect(parsed!.compact).toContain('sup-04.md');
    expect(parsed!.pretty).toContain('\n  "page_id": "instances/supplier/sup-04.md"');
    expect(tryParseJsonPayload('plain sentence')).toBeNull();
  });

  it('preserves full text field (>200 chars) alongside truncated summary per backend contract (#616)', () => {
    const fullBody = '### Full Assistant Answer\n\n' + 'Detailed analysis line.\n'.repeat(15);
    const raw = [
      JSON.stringify({
        ts: '2026-12-26T05:00:00.123456Z',
        attempt: 1,
        kind: 'message',
        name: 'thinking',
        summary: 'Short thinking preview…',
        text: 'Full thinking trace\nwith multiple lines\nexplaining every step.',
      }),
      JSON.stringify({
        ts: '2026-12-26T05:00:01.000000Z',
        attempt: 1,
        kind: 'message',
        summary: fullBody.slice(0, 199) + '…',
        text: fullBody,
      }),
      JSON.stringify({
        ts: '2026-12-26T05:00:02.000000Z',
        attempt: 1,
        kind: 'error',
        name: 'stderr',
        summary: 'stderr warning line',
      }),
    ].join('\n');

    const records = parseTranscriptJsonl(raw);
    expect(records).toHaveLength(3);
    expect(records[0]).toMatchObject({
      kind: 'message',
      name: 'thinking',
      summary: 'Short thinking preview…',
      text: 'Full thinking trace\nwith multiple lines\nexplaining every step.',
    });
    expect(records[1]!.text).toBe(fullBody.trim());
    expect(records[1]!.summary).toContain('### Full Assistant Answer');
    expect(records[2]).toMatchObject({ kind: 'error', name: 'stderr', summary: 'stderr warning line' });
  });

  it('strips ANSI sequences, decodes UTF-8 base64, and formats byte sizes', () => {
    expect(stripAnsi('\u001b[1;32mOK\u001b[0m done')).toBe('OK done');
    const b64 = Buffer.from('Prüfung €420', 'utf8').toString('base64');
    expect(decodeBase64Utf8(b64)).toBe('Prüfung €420');
    expect(formatTranscriptBytes(850)).toBe('850 B');
    expect(formatTranscriptBytes(3840)).toBe('3.8 KB');
    expect(formatTranscriptBytes(1_572_864)).toBe('1.5 MB');
  });
});
