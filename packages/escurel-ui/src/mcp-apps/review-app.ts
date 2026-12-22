import '../components/review-preview/review-preview';
import type { EscurelReviewPreview } from '../components/review-preview/review-preview';
import type { PageAugmentView } from '../shared/augment';
import { formatDraftDiff } from '../shared/draftDiff';
import type { DiffDraftResponse, Draft } from '../shared/types';
import { McpAppTransport } from '../transport/mcp-app';
import { unwrapMcpToolResult } from '../transport/types';

const root = document.getElementById('app') ?? document.body;
const transport = new McpAppTransport();
const wrap = document.createElement('div');
wrap.style.padding = '16px';
const header = document.createElement('div');
header.style.display = 'flex';
header.style.justifyContent = 'space-between';
header.style.alignItems = 'center';
header.style.gap = '12px';
header.style.marginBottom = '12px';
const title = document.createElement('strong');
title.textContent = 'Draft Review';
const actions = document.createElement('div');
actions.style.display = 'flex';
actions.style.gap = '8px';
const approveBtn = document.createElement('button');
approveBtn.textContent = 'Approve';
approveBtn.style.background = 'var(--vscode-button-background, #0B4F4A)';
approveBtn.style.color = 'var(--vscode-button-foreground, #FFFFFF)';
approveBtn.style.border = 'none';
approveBtn.style.borderRadius = '4px';
approveBtn.style.padding = '4px 12px';
approveBtn.style.cursor = 'pointer';
const discardBtn = document.createElement('button');
discardBtn.textContent = 'Discard';
discardBtn.style.border = '1px solid var(--vscode-widget-border, #E2E8F0)';
discardBtn.style.background = 'var(--vscode-editor-background, #FFFFFF)';
discardBtn.style.color = 'var(--vscode-foreground, #0F172A)';
discardBtn.style.borderRadius = '4px';
discardBtn.style.padding = '4px 12px';
discardBtn.style.cursor = 'pointer';
actions.append(approveBtn, discardBtn);
header.append(title, actions);

const status = document.createElement('div');
status.style.marginBottom = '10px';
status.style.color = 'var(--vscode-descriptionForeground, #475569)';

const preview = document.createElement('escurel-review-preview') as EscurelReviewPreview;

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
const pre = document.createElement('pre');
pre.style.background = 'var(--vscode-textCodeBlock-background, #F8FAFC)';
pre.style.border = '1px solid var(--vscode-widget-border, #E2E8F0)';
pre.style.borderRadius = '4px';
pre.style.padding = '12px';
pre.style.whiteSpace = 'pre-wrap';
rawDetails.append(rawSummary, pre);

wrap.append(header, status, preview, diffSection, rawDetails);
root.replaceChildren(wrap);

let activeDraftId: string | undefined;

function renderDiff(diff: DiffDraftResponse | undefined): void {
  diffSection.replaceChildren();
  if (!diff) {
    diffSection.style.display = 'none';
    rawDetails.open = true;
    return;
  }
  const view = formatDraftDiff(diff);
  diffSection.style.display = 'block';
  rawDetails.open = !view.hasChanges;

  if (view.isNewPage) {
    const badge = document.createElement('div');
    badge.textContent = 'New page (will be created on approve)';
    badge.style.color = 'var(--vscode-charts-green, #0B4F4A)';
    badge.style.fontWeight = '600';
    badge.style.marginBottom = '8px';
    diffSection.append(badge);
  }
  if (view.baseMoved) {
    const warn = document.createElement('div');
    warn.textContent = 'Target changed since draft — promotion may need a merge.';
    warn.style.color = 'var(--vscode-editorWarning-foreground, #B45309)';
    warn.style.fontWeight = '600';
    warn.style.marginBottom = '8px';
    diffSection.append(warn);
  }

  if (view.frontmatterChanges.length) {
    const h = document.createElement('h3');
    h.textContent = 'Frontmatter changes';
    h.style.margin = '8px 0 6px';
    h.style.fontSize = '0.9em';
    const ul = document.createElement('ul');
    ul.style.listStyle = 'none';
    ul.style.padding = '0';
    ul.style.margin = '0';
    for (const ch of view.frontmatterChanges) {
      const li = document.createElement('li');
      li.style.padding = '4px 8px';
      li.style.marginBottom = '4px';
      li.style.borderRadius = '4px';
      li.style.border = '1px solid var(--vscode-widget-border, #E2E8F0)';
      li.style.fontFamily = 'var(--vscode-editor-font-family, ui-monospace, monospace)';
      li.style.fontSize = '0.88em';
      const detail =
        ch.kind === 'added'
          ? `+ ${ch.key}: ${ch.toText ?? ''}`
          : ch.kind === 'removed'
            ? `− ${ch.key}: ${ch.fromText ?? ''}`
            : `~ ${ch.key}: ${ch.fromText ?? ''} → ${ch.toText ?? ''}`;
      li.textContent = detail;
      if (ch.kind === 'added') li.style.color = 'var(--vscode-charts-green, #15803D)';
      if (ch.kind === 'removed') li.style.color = 'var(--vscode-errorForeground, #B91C1C)';
      if (ch.kind === 'changed') li.style.color = 'var(--vscode-editorWarning-foreground, #B45309)';
      ul.append(li);
    }
    diffSection.append(h, ul);
  }

  if (view.blockChanges.length) {
    const h = document.createElement('h3');
    h.textContent = 'Body changes';
    h.style.margin = '10px 0 6px';
    h.style.fontSize = '0.9em';
    diffSection.append(h);
    for (const blk of view.blockChanges) {
      const card = document.createElement('div');
      card.style.padding = '6px 8px';
      card.style.marginBottom = '6px';
      card.style.borderRadius = '4px';
      card.style.border = '1px solid var(--vscode-widget-border, #E2E8F0)';
      card.style.background = 'var(--vscode-textCodeBlock-background, #F8FAFC)';
      const head = document.createElement('div');
      head.textContent = `${blk.kind.toUpperCase()} · ${blk.anchor}`;
      head.style.fontSize = '0.82em';
      head.style.fontWeight = '600';
      head.style.color = 'var(--vscode-descriptionForeground, #475569)';
      const body = document.createElement('div');
      body.textContent = blk.preview;
      body.style.whiteSpace = 'pre-wrap';
      body.style.marginTop = '4px';
      card.append(head, body);
      diffSection.append(card);
    }
  }
}

function hydrateDraft(draft: Draft): void {
  activeDraftId = draft.draft_id;
  title.textContent = `Draft: ${draft.target_page_id}`;
  status.textContent = `${draft.author}${draft.reason ? ` · ${draft.reason}` : ''}`;
  pre.textContent = draft.content;
  preview.view = {
    sections: [
      {
        id: 'draft-summary',
        title: 'Review summary',
        blocks: [
          {
            type: 'facts',
            rows: [
              { label: 'Target', value: draft.target_page_id },
              { label: 'Author', value: draft.author },
              { label: 'Status', value: draft.status },
              ...(draft.reason ? [{ label: 'Reason', value: draft.reason }] : []),
              ...(draft.base_sha256
                ? [{ label: 'Base SHA', value: draft.base_sha256.slice(0, 16) }]
                : []),
            ],
          },
        ],
      },
    ],
    actions: [],
    forms: [],
  } as PageAugmentView;
  renderDiff(undefined);
  void transport
    .diffDraft(draft.draft_id)
    .then((diff) => {
      if (activeDraftId === draft.draft_id) {
        renderDiff(diff);
        transport.notifySizeChange(root.scrollWidth, root.scrollHeight);
      }
    })
    .catch(() => {
      if (activeDraftId === draft.draft_id) {
        renderDiff(undefined);
      }
    });
  transport.notifySizeChange(root.scrollWidth, root.scrollHeight);
}

approveBtn.addEventListener('click', () => {
  if (!activeDraftId) return;
  void transport
    .promoteDraft(activeDraftId)
    .then(() => {
      status.textContent = 'Approved.';
      approveBtn.disabled = true;
      discardBtn.disabled = true;
    })
    .catch((err) => {
      status.textContent = err instanceof Error ? err.message : String(err);
    });
});

discardBtn.addEventListener('click', () => {
  if (!activeDraftId) return;
  void transport
    .discardDraft(activeDraftId)
    .then(() => {
      status.textContent = 'Discarded.';
      approveBtn.disabled = true;
      discardBtn.disabled = true;
    })
    .catch((err) => {
      status.textContent = err instanceof Error ? err.message : String(err);
    });
});

transport.onToolResult((params) => {
  const data = unwrapMcpToolResult<{ draft?: Draft } | Draft>(params);
  const draft = 'draft' in data && data.draft ? data.draft : (data as Draft);
  if (draft && typeof draft.draft_id === 'string') hydrateDraft(draft);
});

transport.onToolInput((params) => {
  const args = (params.arguments ?? params) as Record<string, unknown>;
  if (typeof args.draft_id === 'string') {
    void transport.getDraft(args.draft_id).then(hydrateDraft).catch((err) => {
      status.textContent = err instanceof Error ? err.message : String(err);
    });
  }
});

void transport.initialize({ name: 'escurel-review', version: '0.1.0' }).catch(() => undefined);
