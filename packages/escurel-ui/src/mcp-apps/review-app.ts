import '../components/review-preview/review-preview';
import type { EscurelReviewPreview } from '../components/review-preview/review-preview';
import { buildApprovalBrief } from '../shared/draftSummary';
import type { DiffDraftResponse, Draft } from '../shared/types';
import { McpAppTransport } from '../transport/mcp-app';
import { errorText } from '../transport/errors';

const root = document.getElementById('app') ?? document.body;
const transport = new McpAppTransport();
const wrap = document.createElement('div');
wrap.style.padding = '16px';

const hero = document.createElement('div');
hero.style.padding = '14px 16px';
hero.style.borderRadius = '8px';
hero.style.border = '1px solid var(--vscode-widget-border, #E2E8F0)';
hero.style.borderLeft = '4px solid var(--vscode-focusBorder, #0B4F4A)';
hero.style.background = 'var(--vscode-sideBar-background, #F8FAFC)';
hero.style.marginBottom = '12px';

const header = document.createElement('div');
header.style.display = 'flex';
header.style.justifyContent = 'space-between';
header.style.alignItems = 'flex-start';
header.style.gap = '12px';
header.style.flexWrap = 'wrap';

const titleWrap = document.createElement('div');
titleWrap.style.flex = '1 1 220px';
titleWrap.style.minWidth = '0';

const verdictPill = document.createElement('span');
verdictPill.style.display = 'inline-block';
verdictPill.style.fontSize = '0.75em';
verdictPill.style.fontWeight = '700';
verdictPill.style.textTransform = 'uppercase';
verdictPill.style.letterSpacing = '0.04em';
verdictPill.style.padding = '2px 8px';
verdictPill.style.borderRadius = '999px';
verdictPill.style.marginBottom = '4px';
verdictPill.style.background =
  'color-mix(in srgb, var(--vscode-textLink-foreground, #0B4F4A) 14%, var(--vscode-editor-background, #FFFFFF))';
verdictPill.style.color = 'var(--vscode-textLink-foreground, #0B4F4A)';
verdictPill.style.border =
  '1px solid color-mix(in srgb, var(--vscode-textLink-foreground, #0B4F4A) 38%, transparent)';
verdictPill.textContent = 'Draft';

const title = document.createElement('div');
title.style.fontWeight = '700';
title.style.fontSize = '1.15em';
title.style.lineHeight = '1.25';
title.textContent = 'Draft Review';

const impact = document.createElement('div');
impact.style.marginTop = '4px';
impact.style.fontSize = '0.92em';
impact.style.color = 'var(--vscode-foreground, #0F172A)';

const status = document.createElement('div');
status.style.marginTop = '4px';
status.style.fontSize = '0.84em';
status.style.color = 'var(--vscode-descriptionForeground, #475569)';

titleWrap.append(verdictPill, title, impact, status);

const actions = document.createElement('div');
actions.style.display = 'flex';
actions.style.gap = '8px';
const approveBtn = document.createElement('button');
approveBtn.textContent = 'Approve';
approveBtn.style.background = 'var(--vscode-button-background, #0B4F4A)';
approveBtn.style.color = 'var(--vscode-button-foreground, #FFFFFF)';
approveBtn.style.border = 'none';
approveBtn.style.borderRadius = '4px';
approveBtn.style.padding = '6px 14px';
approveBtn.style.fontWeight = '600';
approveBtn.style.cursor = 'pointer';
const discardBtn = document.createElement('button');
discardBtn.textContent = 'Reject';
discardBtn.style.border = '1px solid var(--vscode-widget-border, #E2E8F0)';
discardBtn.style.background = 'var(--vscode-editor-background, #FFFFFF)';
discardBtn.style.color = 'var(--vscode-foreground, #0F172A)';
discardBtn.style.borderRadius = '4px';
discardBtn.style.padding = '6px 12px';
discardBtn.style.cursor = 'pointer';
actions.append(approveBtn, discardBtn);
header.append(titleWrap, actions);

const reasonBox = document.createElement('div');
reasonBox.style.display = 'none';
reasonBox.style.marginTop = '10px';
reasonBox.style.padding = '8px 10px';
reasonBox.style.borderRadius = '6px';
reasonBox.style.background = 'var(--vscode-editor-background, #FFFFFF)';
reasonBox.style.border = '1px solid var(--vscode-widget-border, #E2E8F0)';
reasonBox.style.fontSize = '0.9em';

hero.append(header, reasonBox);

const preview = document.createElement('escurel-review-preview') as EscurelReviewPreview;
preview.style.display = 'none';

const diffSection = document.createElement('section');
diffSection.style.margin = '12px 0';
diffSection.style.display = 'none';

const rawDetails = document.createElement('details');
rawDetails.style.marginTop = '12px';
const rawSummary = document.createElement('summary');
rawSummary.textContent = 'Raw proposed Markdown';
rawSummary.style.cursor = 'pointer';
rawSummary.style.fontWeight = '600';
rawSummary.style.marginBottom = '8px';
rawSummary.style.fontSize = '0.84em';
rawSummary.style.color = 'var(--vscode-descriptionForeground, #475569)';
const techMeta = document.createElement('div');
techMeta.style.fontSize = '0.82em';
techMeta.style.color = 'var(--vscode-descriptionForeground, #475569)';
techMeta.style.marginBottom = '6px';
techMeta.style.fontFamily = 'var(--vscode-editor-font-family, ui-monospace, monospace)';
const pre = document.createElement('pre');
pre.style.background = 'var(--vscode-textCodeBlock-background, #F8FAFC)';
pre.style.border = '1px solid var(--vscode-widget-border, #E2E8F0)';
pre.style.borderRadius = '4px';
pre.style.padding = '12px';
pre.style.whiteSpace = 'pre-wrap';
rawDetails.append(rawSummary, techMeta, pre);

wrap.append(hero, diffSection, preview, rawDetails);
root.replaceChildren(wrap);

let activeDraft: Draft | undefined;
let activeDraftId: string | undefined;

let deciding = false;
let confirmingDiscard = false;

function setDeciding(value: boolean): void {
  deciding = value;
  approveBtn.disabled = value;
  discardBtn.disabled = value;
}

function resetDiscard(): void {
  confirmingDiscard = false;
  discardBtn.textContent = 'Reject';
}

function warning(text: string): HTMLElement {
  const warn = document.createElement('div');
  warn.textContent = text;
  warn.style.color = 'var(--vscode-editorWarning-foreground, #92400E)';
  warn.style.background =
    'color-mix(in srgb, var(--vscode-editorWarning-foreground, #92400E) 12%, var(--vscode-editor-background, #FFFFFF))';
  warn.style.border =
    '1px solid color-mix(in srgb, var(--vscode-editorWarning-foreground, #92400E) 42%, transparent)';
  warn.style.borderRadius = '6px';
  warn.style.padding = '6px 10px';
  warn.style.fontWeight = '600';
  warn.style.marginBottom = '8px';
  return warn;
}

function applyVerdictStyle(verdict: 'create' | 'update' | 'conflict'): void {
  if (verdict === 'create') {
    hero.style.borderLeftColor = 'var(--vscode-charts-green, #047857)';
    verdictPill.style.background =
      'color-mix(in srgb, var(--vscode-charts-green, #047857) 12%, var(--vscode-editor-background, #FFFFFF))';
    verdictPill.style.color = 'var(--vscode-charts-green, #047857)';
    verdictPill.style.borderColor =
      'color-mix(in srgb, var(--vscode-charts-green, #047857) 40%, transparent)';
  } else if (verdict === 'conflict') {
    hero.style.borderLeftColor = 'var(--vscode-editorWarning-foreground, #92400E)';
    verdictPill.style.background =
      'color-mix(in srgb, var(--vscode-editorWarning-foreground, #92400E) 12%, var(--vscode-editor-background, #FFFFFF))';
    verdictPill.style.color = 'var(--vscode-editorWarning-foreground, #92400E)';
    verdictPill.style.borderColor =
      'color-mix(in srgb, var(--vscode-editorWarning-foreground, #92400E) 42%, transparent)';
  } else {
    hero.style.borderLeftColor = 'var(--vscode-focusBorder, #0B4F4A)';
    verdictPill.style.background =
      'color-mix(in srgb, var(--vscode-textLink-foreground, #0B4F4A) 14%, var(--vscode-editor-background, #FFFFFF))';
    verdictPill.style.color = 'var(--vscode-textLink-foreground, #0B4F4A)';
    verdictPill.style.borderColor =
      'color-mix(in srgb, var(--vscode-textLink-foreground, #0B4F4A) 38%, transparent)';
  }
}

function renderBrief(draft: Draft, diff: DiffDraftResponse | undefined, problem = ''): void {
  const brief = buildApprovalBrief(draft, diff);
  applyVerdictStyle(brief.verdict);
  verdictPill.textContent = brief.verdictLabel;
  title.textContent = brief.headline;
  impact.textContent = brief.effectSummary;
  approveBtn.textContent = brief.approveLabel;

  if (brief.reason) {
    reasonBox.style.display = 'block';
    reasonBox.replaceChildren();
    const label = document.createElement('strong');
    label.textContent = 'Why: ';
    reasonBox.append(label, document.createTextNode(brief.reason));
  } else {
    reasonBox.style.display = 'none';
  }

  const metaParts = [`Target: ${draft.target_page_id}`, `Draft: ${draft.draft_id}`];
  if (draft.base_sha256) metaParts.push(`Base: ${draft.base_sha256.slice(0, 16)}`);
  techMeta.textContent = metaParts.join(' · ');

  diffSection.replaceChildren();
  let showDiffSection = false;
  if (problem) {
    showDiffSection = true;
    const note = warning(
      `Could not load the list of changes: ${problem} Read the full Markdown below before you decide.`,
    );
    note.setAttribute('role', 'alert');
    diffSection.append(note);
  }
  if (brief.truncated) {
    showDiffSection = true;
    diffSection.append(warning('Preview shortened. The full proposed text is below.'));
  }
  if (brief.baseMoved) {
    showDiffSection = true;
    diffSection.append(warning('Target changed since draft — promotion may need a merge.'));
  }

  if (brief.keyFields.length) {
    showDiffSection = true;
    const h = document.createElement('h3');
    h.textContent = brief.isNewPage ? 'Key fields' : 'Changed fields';
    h.style.margin = '8px 0 6px';
    h.style.fontSize = '0.86em';
    h.style.textTransform = 'uppercase';
    h.style.letterSpacing = '0.04em';
    h.style.color = 'var(--vscode-descriptionForeground, #475569)';

    const grid = document.createElement('div');
    grid.style.display = 'grid';
    grid.style.gridTemplateColumns = 'repeat(auto-fit, minmax(180px, 1fr))';
    grid.style.gap = '6px';
    for (const f of brief.keyFields) {
      const card = document.createElement('div');
      card.style.padding = '6px 8px';
      card.style.borderRadius = '6px';
      card.style.border =
        f.kind === 'changed'
          ? '1px solid color-mix(in srgb, var(--vscode-editorWarning-foreground, #92400E) 45%, transparent)'
          : f.kind === 'added'
            ? '1px solid color-mix(in srgb, var(--vscode-charts-green, #047857) 42%, transparent)'
            : f.kind === 'removed'
              ? '1px solid color-mix(in srgb, var(--vscode-errorForeground, #B91C1C) 45%, transparent)'
              : '1px solid var(--vscode-widget-border, #E2E8F0)';
      card.style.background =
        f.kind === 'changed'
          ? 'color-mix(in srgb, var(--vscode-editorWarning-foreground, #92400E) 12%, var(--vscode-editor-background, #FFFFFF))'
          : f.kind === 'added'
            ? 'color-mix(in srgb, var(--vscode-charts-green, #047857) 12%, var(--vscode-editor-background, #FFFFFF))'
            : f.kind === 'removed'
              ? 'color-mix(in srgb, var(--vscode-errorForeground, #B91C1C) 12%, var(--vscode-editor-background, #FFFFFF))'
              : 'var(--vscode-editor-background, #FFFFFF)';
      const lbl = document.createElement('div');
      lbl.textContent = f.label;
      lbl.style.fontSize = '0.75em';
      lbl.style.fontWeight = '600';
      lbl.style.color = 'var(--vscode-descriptionForeground, #475569)';
      const val = document.createElement('div');
      val.style.fontSize = '0.88em';
      val.style.marginTop = '2px';
      val.textContent =
        f.kind === 'changed'
          ? `${f.fromText || '—'} → ${f.toText || '—'}`
          : f.kind === 'removed'
            ? `− ${f.fromText || '—'}`
            : f.kind === 'added'
              ? `+ ${f.toText || '—'}`
              : f.toText || '—';
      card.append(lbl, val);
      grid.append(card);
    }
    diffSection.append(h, grid);
  }

  if (brief.blockChanges.length) {
    showDiffSection = true;
    const h = document.createElement('h3');
    h.textContent = 'Section changes';
    h.style.margin = '10px 0 6px';
    h.style.fontSize = '0.86em';
    h.style.textTransform = 'uppercase';
    h.style.letterSpacing = '0.04em';
    h.style.color = 'var(--vscode-descriptionForeground, #475569)';
    diffSection.append(h);
    for (const blk of brief.blockChanges) {
      const card = document.createElement('div');
      card.style.padding = '8px 10px';
      card.style.marginBottom = '6px';
      card.style.borderRadius = '6px';
      card.style.border = '1px solid var(--vscode-widget-border, #E2E8F0)';
      card.style.background = 'var(--vscode-textCodeBlock-background, #F8FAFC)';
      const head = document.createElement('div');
      head.textContent = `${blk.kindLabel} · ${blk.anchor}`;
      head.style.fontSize = '0.8em';
      head.style.fontWeight = '600';
      head.style.color = 'var(--vscode-descriptionForeground, #475569)';
      const body = document.createElement('div');
      body.textContent = blk.preview;
      body.style.whiteSpace = 'pre-wrap';
      body.style.marginTop = '4px';
      card.append(head, body);
      diffSection.append(card);
    }
  } else if (brief.renderedBody) {
    showDiffSection = true;
    const h = document.createElement('h3');
    h.textContent = 'Proposed content';
    h.style.margin = '10px 0 6px';
    h.style.fontSize = '0.86em';
    h.style.textTransform = 'uppercase';
    h.style.letterSpacing = '0.04em';
    h.style.color = 'var(--vscode-descriptionForeground, #475569)';
    const box = document.createElement('div');
    box.style.padding = '10px 12px';
    box.style.borderRadius = '6px';
    box.style.border = '1px solid var(--vscode-widget-border, #E2E8F0)';
    box.style.background = 'var(--vscode-editor-background, #FFFFFF)';
    box.style.whiteSpace = 'pre-wrap';
    box.style.lineHeight = '1.45';
    box.textContent = brief.renderedBody;
    diffSection.append(h, box);
  }

  diffSection.style.display = showDiffSection ? 'block' : 'none';
  rawDetails.open = Boolean(problem) || brief.truncated || (!brief.blockChanges.length && !brief.renderedBody);
}

function hydrateDraft(draft: Draft): void {
  activeDraft = draft;
  activeDraftId = draft.draft_id;
  setDeciding(false);
  resetDiscard();
  status.textContent = `Proposed by ${draft.author}${draft.created_at ? ` · ${draft.created_at}` : ''}`;
  pre.textContent = draft.content;
  renderBrief(draft, undefined);
  void transport
    .diffDraft(draft.draft_id)
    .then((diff) => {
      if (activeDraftId === draft.draft_id && activeDraft) {
        renderBrief(activeDraft, diff);
        transport.notifySizeChange(root.scrollWidth, root.scrollHeight);
      }
    })
    .catch((err) => {
      if (activeDraftId === draft.draft_id && activeDraft) {
        renderBrief(activeDraft, undefined, errorText(err));
      }
    });
  transport.notifySizeChange(root.scrollWidth, root.scrollHeight);
}

function decide(send: (draftId: string) => Promise<unknown>, done: string): void {
  const draftId = activeDraftId;
  if (!draftId || deciding) return;
  setDeciding(true);
  resetDiscard();
  void send(draftId)
    .then((res) => {
      if ((res as { ok?: boolean } | undefined)?.ok === false)
        throw new Error('The draft could not be changed. Reload it and try again.');
      if (activeDraftId === draftId) status.textContent = done;
    })
    .catch((err) => {
      if (activeDraftId !== draftId) return;
      status.textContent = errorText(err);
      setDeciding(false);
    });
}

approveBtn.addEventListener('click', () => decide((id) => transport.promoteDraft(id), 'Approved.'));

discardBtn.addEventListener('click', () => {
  if (!activeDraftId || deciding) return;
  // A sandboxed app has no modal: the button asks once more itself.
  if (!confirmingDiscard) {
    confirmingDiscard = true;
    discardBtn.textContent = 'Reject this draft?';
    return;
  }
  decide((id) => transport.discardDraft(id), 'Rejected.');
});
discardBtn.addEventListener('blur', resetDiscard);

function reportProblem(message: string): void {
  status.textContent = message;
  status.setAttribute('role', 'alert');
}

transport.onToolResult((result) => {
  if (result.error) {
    reportProblem(result.error.message);
    return;
  }
  const data = result.data as { draft?: Draft } | Draft | null;
  const draft = data && 'draft' in data && data.draft ? data.draft : (data as Draft | null);
  if (draft && typeof draft.draft_id === 'string') hydrateDraft(draft);
});

transport.onToolInput((params) => {
  const args = (params.arguments ?? params) as Record<string, unknown>;
  if (typeof args.draft_id === 'string') {
    void transport.getDraft(args.draft_id).then(hydrateDraft).catch((err) => reportProblem(errorText(err)));
  }
});

void transport.initialize({ name: 'escurel-review', version: '0.1.0' }).catch(() => undefined);
