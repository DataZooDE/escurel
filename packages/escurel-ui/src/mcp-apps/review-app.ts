import '../components/review-preview/review-preview';
import type { EscurelReviewPreview } from '../components/review-preview/review-preview';
import type { PageAugmentView } from '../shared/augment';
import type { Draft } from '../shared/types';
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
const pre = document.createElement('pre');
pre.style.background = 'var(--vscode-textCodeBlock-background, #F8FAFC)';
pre.style.border = '1px solid var(--vscode-widget-border, #E2E8F0)';
pre.style.borderRadius = '4px';
pre.style.padding = '12px';
pre.style.whiteSpace = 'pre-wrap';

wrap.append(header, status, preview, pre);
root.replaceChildren(wrap);

let activeDraftId: string | undefined;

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
