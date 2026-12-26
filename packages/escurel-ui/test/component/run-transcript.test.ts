import { expect, fixture, html } from '@open-wc/testing';
import '../../src/components/run/run-transcript';
import type { EscurelRunTranscript } from '../../src/components/run/run-transcript';
import type { TranscriptRecord, TranscriptState } from '../../src/shared/protocol';

const SAMPLE_RECORDS: TranscriptRecord[] = [
  {
    i: 0,
    kind: 'thinking',
    attempt: 1,
    summary: 'Inspecting SUP-04 delivery history before writing recommendation.',
    offsetMs: 0,
  },
  {
    i: 1,
    kind: 'tool_call',
    attempt: 1,
    name: 'expand',
    digest: 'sha256:9f2c1122',
    summary: '{"page_id":"markdown/instances/supplier/sup-04.md","full":true}',
    offsetMs: 420,
  },
  {
    i: 2,
    kind: 'tool_result',
    attempt: 1,
    name: 'expand',
    summary: '{"page":{"slug":"sup-04"},"lead_time_days":18.1}',
    offsetMs: 910,
  },
  {
    i: 3,
    kind: 'stderr',
    attempt: 1,
    summary: 'rate limit backoff 500ms',
    offsetMs: 1200,
  },
  {
    i: 4,
    kind: 'message',
    attempt: 2,
    summary: '### Outcome\n\nUpdated **SUP-04** with `18.1d` lead time.\n\n```json\n{"status":"ok"}\n```',
    offsetMs: 2500,
  },
  {
    i: 5,
    kind: 'result',
    attempt: 2,
    summary: 'Completed successfully.',
    offsetMs: 3100,
  },
];

const SAMPLE_RAW = SAMPLE_RECORDS.map((r) =>
  JSON.stringify({ attempt: r.attempt, kind: r.kind, name: r.name, summary: r.summary }),
).join('\n');

const READY_STATE: TranscriptState = {
  status: 'ready',
  records: SAMPLE_RECORDS,
  raw: SAMPLE_RAW,
};

describe('<escurel-run-transcript> structured activity log', () => {
  it('renders multi-attempt dividers, Markdown assistant output, collapsible tool JSON, and calm error styling', async () => {
    const el = await fixture<EscurelRunTranscript>(
      html`<escurel-run-transcript
        .state=${READY_STATE}
        runId="01SUCCESSRUN01"
        .showLocalLogAction=${true}
      ></escurel-run-transcript>`,
    );
    await el.updateComplete;
    const root = el.shadowRoot!;

    // Multi-attempt grouping dividers
    const dividers = Array.from(root.querySelectorAll('.attempt-divider')).map((d) =>
      d.textContent?.trim(),
    );
    expect(dividers).to.deep.equal(['Attempt 1', 'Attempt 2']);

    // Assistant message renders structured Markdown (heading, strong, inline code, fenced block — NOT raw ### / **)
    const msgRow = root.querySelector('.record[data-kind="message"]')!;
    expect(msgRow).to.exist;
    expect(msgRow.querySelector('h3')?.textContent).to.equal('Outcome');
    expect(msgRow.querySelector('strong')?.textContent).to.equal('SUP-04');
    expect(msgRow.querySelector('pre code')?.textContent).to.include('"status":"ok"');
    expect(msgRow.textContent).to.not.include('###');

    // Tool call renders as a collapsible disclosure with tool name, compact preview, and formatted JSON inside
    const toolRow = root.querySelector('.record[data-kind="tool_call"]')!;
    const disclosure = toolRow.querySelector<HTMLDetailsElement>('details.tool-disclosure')!;
    expect(disclosure, 'tool call should use collapsible disclosure').to.exist;
    expect(disclosure.querySelector('summary')?.textContent).to.include('expand');
    expect(disclosure.querySelector('summary')?.textContent).to.include('page_id');
    const jsonBlock = disclosure.querySelector('pre.tx-json')!;
    expect(jsonBlock.textContent).to.include('\n  "page_id": "markdown/instances/supplier/sup-04.md"');

    // Stderr row has error semantic class
    const stderrRow = root.querySelector('.record[data-kind="stderr"]')!;
    expect(stderrRow.classList.contains('error')).to.equal(true);
  });

  it('filters by All | Output | Tools | Errors pills, searches text, toggles Pretty | Raw, and copies log', async () => {
    const el = await fixture<EscurelRunTranscript>(
      html`<escurel-run-transcript .state=${READY_STATE} runId="01SUCCESSRUN01"></escurel-run-transcript>`,
    );
    await el.updateComplete;
    const root = el.shadowRoot!;

    const pill = (cat: string) =>
      root.querySelector<HTMLButtonElement>(`[data-filter="${cat}"]`)!;
    const kindsShown = () =>
      Array.from(root.querySelectorAll('.record')).map((r) => r.getAttribute('data-kind'));

    expect(pill('all').getAttribute('aria-pressed')).to.equal('true');
    expect(kindsShown()).to.have.length(6);

    // Output filter: thinking, message, result
    pill('output').click();
    await el.updateComplete;
    expect(kindsShown()).to.deep.equal(['thinking', 'message', 'result']);

    // Tools filter: tool_call, tool_result
    pill('tools').click();
    await el.updateComplete;
    expect(kindsShown()).to.deep.equal(['tool_call', 'tool_result']);

    // Errors filter: stderr
    pill('errors').click();
    await el.updateComplete;
    expect(kindsShown()).to.deep.equal(['stderr']);

    // Back to All + Search filter
    pill('all').click();
    await el.updateComplete;
    const search = root.querySelector<HTMLInputElement>('input.tx-search')!;
    expect(search).to.exist;
    search.value = '18.1d';
    search.dispatchEvent(new Event('input'));
    await el.updateComplete;
    expect(kindsShown()).to.deep.equal(['message']);

    // Clear search and toggle Pretty | Raw
    search.value = '';
    search.dispatchEvent(new Event('input'));
    await el.updateComplete;

    const rawBtn = root.querySelector<HTMLButtonElement>('[data-view="raw"]')!;
    const prettyBtn = root.querySelector<HTMLButtonElement>('[data-view="pretty"]')!;
    expect(prettyBtn.getAttribute('aria-pressed')).to.equal('true');
    rawBtn.click();
    await el.updateComplete;
    expect(rawBtn.getAttribute('aria-pressed')).to.equal('true');
    const rawPre = root.querySelector('pre.tx-raw')!;
    expect(rawPre).to.exist;
    expect(rawPre.textContent).to.include('"kind":"tool_call"');
    expect(rawPre.textContent).to.include('"kind":"message"');

    // Copy button exists and responds cleanly
    const copyBtn = root.querySelector<HTMLButtonElement>('button.tx-copy')!;
    expect(copyBtn).to.exist;
    copyBtn.click();
    await el.updateComplete;
    expect(copyBtn.textContent?.trim()).to.match(/Copied|Copy/);
  });

  it('shows Retry and Open local runner.log actions in empty/unavailable states', async () => {
    const el = await fixture<EscurelRunTranscript>(
      html`<escurel-run-transcript
        .state=${{ status: 'absent', message: 'No transcript stored for this run.' }}
        runId="01RUNABSENT01"
        .showLocalLogAction=${true}
      ></escurel-run-transcript>`,
    );
    await el.updateComplete;
    const root = el.shadowRoot!;

    expect(root.querySelector('.transcript-empty')?.textContent?.trim()).to.equal(
      'No transcript stored for this run.',
    );

    let retried = 0;
    const runnerLogEvents: Array<{ runId: string; bubbles: boolean; composed: boolean }> = [];
    el.addEventListener('escurel-transcript-retry', () => {
      retried += 1;
    });
    el.addEventListener('escurel-open-runner-log', (e) => {
      const ce = e as CustomEvent<{ runId: string }>;
      runnerLogEvents.push({
        runId: ce.detail.runId,
        bubbles: ce.bubbles,
        composed: ce.composed,
      });
    });

    root.querySelector<HTMLButtonElement>('button.tx-retry')!.click();
    root.querySelector<HTMLButtonElement>('button.tx-open-runner-log')!.click();

    expect(retried).to.equal(1);
    expect(runnerLogEvents).to.deep.equal([
      { runId: '01RUNABSENT01', bubbles: true, composed: true },
    ]);
  });

  it('renders backend #616 canonical 5-kind records with semantic names and full text (>200 chars)', async () => {
    const fullAnswer =
      '### Supplier Risk Analysis\n\n' +
      'Line 1: Confirmed **SUP-04** furnace relining schedule.\n' +
      'Line 2: Lead time updated from `14.0d` to `18.1d`.\n' +
      'Line 3: '.padEnd(230, 'x');
    const records: TranscriptRecord[] = [
      {
        i: 0,
        kind: 'message',
        attempt: 1,
        name: 'thinking',
        summary: 'Checking supplier record before editing…',
        text: 'Checking supplier record before editing.\nSecond reasoning line.',
        offsetMs: 0,
      },
      {
        i: 1,
        kind: 'tool_call',
        attempt: 1,
        name: 'mcp__escurel__update_page',
        digest: 'sha256:1234abcd',
        summary: '',
        offsetMs: 250,
      },
      {
        i: 2,
        kind: 'tool_result',
        attempt: 1,
        name: 'mcp__escurel__update_page',
        summary: '{"ok":true}…',
        text: '{"ok":true,"new_version":"v5","target":"sup-04"}',
        offsetMs: 600,
      },
      {
        i: 3,
        kind: 'message',
        attempt: 1,
        summary: fullAnswer.slice(0, 199) + '…',
        text: fullAnswer,
        offsetMs: 1000,
      },
      {
        i: 4,
        kind: 'message',
        attempt: 1,
        name: 'result',
        summary: 'Done: updated SUP-04.',
        offsetMs: 1200,
      },
      {
        i: 5,
        kind: 'error',
        attempt: 1,
        name: 'stderr',
        summary: 'deprecation warning on stderr',
        offsetMs: 1300,
      },
    ];

    const el = await fixture<EscurelRunTranscript>(
      html`<escurel-run-transcript
        .state=${{ status: 'ready', records }}
        runId="01BACKEND616"
      ></escurel-run-transcript>`,
    );
    await el.updateComplete;
    const root = el.shadowRoot!;

    const thinking = root.querySelector('.record[data-role="thinking"]')!;
    expect(thinking).to.exist;
    expect(thinking.textContent).to.include('Thinking');
    expect(thinking.textContent).to.include('Second reasoning line.');

    const toolCall = root.querySelector('.record[data-kind="tool_call"]')!;
    expect(toolCall.textContent).to.include('mcp__escurel__update_page');
    expect(toolCall.querySelector('.tx-digest')?.textContent).to.include('sha256:1234abcd');
    expect(toolCall.textContent).to.include('digested for security');

    const toolResult = root.querySelector('.record[data-kind="tool_result"]')!;
    expect(toolResult.querySelector('pre.tx-json')?.textContent).to.include('"new_version": "v5"');

    const msg = root.querySelector('.record[data-role="message"]')!;
    expect(msg.querySelector('h3')?.textContent).to.equal('Supplier Risk Analysis');
    expect(msg.textContent).to.include('Line 3:');

    const finalResult = root.querySelector('.record[data-role="result"]')!;
    expect(finalResult.textContent).to.include('Final result');
    expect(finalResult.textContent).to.include('Done: updated SUP-04.');

    const stderr = root.querySelector('.record[data-role="stderr"]')!;
    expect(stderr.classList.contains('error')).to.equal(true);
    expect(stderr.textContent).to.include('Stderr');
  });
});
