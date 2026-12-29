import { expect, fixture, html } from '@open-wc/testing';
import '../../src/components/shared/draft-review';
import type { DraftApproveEventDetail, DraftDiscardEventDetail, EscurelDraftReview } from '../../src/components/shared/draft-review';
import type { DiffDraftResponse, Draft } from '../../src/shared/types';

function makeDraft(over: Partial<Draft> = {}): Draft {
  return {
    draft_id: 'draft-01',
    target_page_id: 'markdown/instances/decision/leadtime-q4.md',
    content: [
      '---',
      'kind: instance',
      'skill: decision',
      'id: leadtime-q4',
      'title: "Raise Castings lead time"',
      'status: proposed',
      'owner: "Alice"',
      '---',
      '',
      '## Rationale',
      '',
      'Lead time averaged 17.2 days in Q3.',
    ].join('\n'),
    content_sha256: 'abc123',
    base_sha256: 'base123',
    author: 'escurel-runner',
    event_id: null,
    status: 'open',
    reason: 'Q3 CUSUM alarm fired',
    decided_by: null,
    created_at: '2026-12-26T10:00:00Z',
    changeset_id: null,
    base_version: 'v1',
    run_id: null,
    root_event_id: null,
    ...over,
  };
}

function makeDiff(over: Partial<DiffDraftResponse> = {}): DiffDraftResponse {
  return {
    ok: true,
    draft_id: 'draft-01',
    target_page_id: 'markdown/instances/decision/leadtime-q4.md',
    exists: true,
    base_moved: false,
    run_id: 'r1',
    root_event_id: 'e1',
    frontmatter_changes: [
      { key: 'status', from: 'proposed', to: 'active' },
      { key: 'owner', from: 'Bob', to: 'Alice' },
    ],
    block_changes: [
      { anchor: 'rationale', kind: 'replace', preview: 'Line one\nLine two\nLine three' },
    ],
    issues: [],
    ...over,
  };
}

describe('<escurel-draft-review>', () => {
  it('renders 5-second approval brief and collapsible diff summary with N fields · M lines', async () => {
    const el = await fixture<EscurelDraftReview>(html`
      <escurel-draft-review .draft=${makeDraft()} .diff=${makeDiff()}></escurel-draft-review>
    `);
    await el.updateComplete;
    const root = el.shadowRoot!;
    const text = root.textContent ?? '';

    expect(text).to.include('Raise Castings lead time');
    expect(text).to.include('Update Decision');
    expect(text).to.include('Q3 CUSUM alarm fired');
    expect(text).to.include('Approve & Apply');
    expect(text).to.include('Discard');

    const diffSummary = root.querySelector('details.diff-disclosure > summary')?.textContent ?? '';
    expect(diffSummary).to.include('2 fields');
    expect(diffSummary).to.include('3 lines');
    expect(root.querySelector<HTMLDetailsElement>('details.diff-disclosure')?.open).to.equal(false);
  });

  it('switches CTA to "Approve with edit" when correcting a field and emits editedContent', async () => {
    const el = await fixture<EscurelDraftReview>(html`
      <escurel-draft-review .draft=${makeDraft()} .diff=${makeDiff()}></escurel-draft-review>
    `);
    await el.updateComplete;
    const root = el.shadowRoot!;

    const approved: DraftApproveEventDetail[] = [];
    el.addEventListener('draft-approve', (e) => {
      approved.push((e as CustomEvent<DraftApproveEventDetail>).detail);
    });

    // Open "Correct a field" inline edit mode.
    root.querySelector<HTMLButtonElement>('button[data-action="toggle-edit"]')?.click();
    await el.updateComplete;

    const ownerInput = root.querySelector<HTMLInputElement>('input[data-edit-field="owner"]');
    expect(ownerInput).to.exist;
    expect(root.querySelector('input[data-edit-field="kind"]')).to.not.exist;
    expect(root.querySelector('input[data-edit-field="skill"]')).to.not.exist;

    ownerInput!.value = 'Müller: Team';
    ownerInput!.dispatchEvent(new Event('input', { bubbles: true }));
    await el.updateComplete;

    const approveBtn = root.querySelector<HTMLButtonElement>('button.draft-approve')!;
    expect(approveBtn.textContent?.trim()).to.include('Approve with edit');
    approveBtn.click();

    expect(approved).to.have.length(1);
    expect(approved[0]!.draft.draft_id).to.equal('draft-01');
    expect(approved[0]!.editedContent).to.include('owner: "Müller: Team"');
    expect(approved[0]!.editedContent).to.include('kind: instance');
    expect(approved[0]!.editedContent).to.include('Lead time averaged 17.2 days in Q3.');
  });

  it('emits draft-approve without editedContent when unchanged, and draft-discard on Discard', async () => {
    const el = await fixture<EscurelDraftReview>(html`
      <escurel-draft-review .draft=${makeDraft({ base_sha256: '' })}></escurel-draft-review>
    `);
    await el.updateComplete;
    const root = el.shadowRoot!;

    const approved: DraftApproveEventDetail[] = [];
    const discarded: DraftDiscardEventDetail[] = [];
    el.addEventListener('draft-approve', (e) => approved.push((e as CustomEvent<DraftApproveEventDetail>).detail));
    el.addEventListener('draft-discard', (e) => discarded.push((e as CustomEvent<DraftDiscardEventDetail>).detail));

    expect(root.querySelector('button.draft-approve')?.textContent?.trim()).to.include('Approve & Create');
    root.querySelector<HTMLButtonElement>('button.draft-approve')!.click();
    expect(approved).to.have.length(1);
    expect(approved[0]!.editedContent).to.equal(undefined);

    root.querySelector<HTMLButtonElement>('button.draft-discard')!.click();
    expect(discarded).to.have.length(1);
    expect(discarded[0]!.draft.draft_id).to.equal('draft-01');
  });

  it('never executes or displays rendered visualizations for unapproved drafts containing {sql} blocks and shows safe notice', async () => {
    const draftWithSql = makeDraft({
      draft_id: 'draft-sql-01',
      base_sha256: '',
      content: [
        '---',
        'kind: instance',
        'skill: report',
        'id: draft-sql-01',
        'title: "Draft report with SQL"',
        '---',
        '',
        '```{sql}',
        '#| label: fig-evil',
        "SELECT * FROM read_csv('/etc/passwd');",
        '```',
      ].join('\n'),
    });

    const el = await fixture<EscurelDraftReview>(html`
      <escurel-draft-review .draft=${draftWithSql}></escurel-draft-review>
    `);
    await el.updateComplete;

    const root = el.shadowRoot!;
    expect(root.querySelector('figure.anofox-viz img')).to.not.exist;
    const notice = root.querySelector('.draft-viz-notice');
    expect(notice).to.exist;
    expect(notice!.textContent).to.include('Live visualization preview is disabled for unapproved drafts');
  });

  it('renders block change previews as safe markdown', async () => {
    const el = await fixture<EscurelDraftReview>(html`
      <escurel-draft-review
        .draft=${makeDraft()}
        .diff=${makeDiff({
          block_changes: [
            {
              anchor: 'lead-time',
              kind: 'replace',
              preview: 'Updated lead time to **14 business days**.<script>window.__xss=1</script>',
            },
          ],
        })}
      ></escurel-draft-review>
    `);
    await el.updateComplete;

    const root = el.shadowRoot!;
    const blockBody = root.querySelector('.block-body');
    expect(blockBody).to.exist;
    expect(blockBody!.querySelector('strong')?.textContent).to.equal('14 business days');
    expect(blockBody!.querySelector('script')).to.not.exist;
    expect(blockBody!.textContent).to.not.include('**14 business days**');
  });
});
