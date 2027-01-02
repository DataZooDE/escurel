import { LitElement, css, html, nothing, type PropertyValues } from 'lit';
import { property, state } from 'lit/decorators.js';
import { theme } from '../../theme/theme.css';
import type {
  DiffDraftResponse,
  Draft,
  Event as EscurelEvent,
  EventsPage,
  InboxDiagnostics,
  Runtime,
  SearchHit,
  Skill,
} from '../../shared/types';
import {
  buildManualTriggerEvent,
  summarizeOnlineRuntimes,
  type EscurelTransport,
} from '../../transport/types';
import {
  evaluateRunRoute,
  type RunTargetSelection,
} from '../../shared/routing';
import '../shared/run-target';
import '../shared/trigger-dialog';
import '../shared/loading-state';
import '../shared/draft-review';
import type {
  DraftApproveEventDetail,
  DraftDiscardEventDetail,
  EscurelDraftReview,
} from '../shared/draft-review';
import { buildApprovalBrief, draftDecisionError } from '../../shared/draftSummary';
import { HeldDecisionQueue, type HeldDecisionEntry } from '../../shared/heldDecisionQueue';
import { groupInboxEvents, type InboxGroup } from '../../shared/inboxGrouping';
import type { RunTargetChangeDetail } from '../shared/run-target';
import { formatDateTime, formatShortDate } from '../../shared/time';
import { describeRunEvent, hasRawBody } from '../../shared/runEventText';
import { readableSummary } from '../../shared/trace';
import { errorText } from '../../transport/errors';
import { pageFile, pageSlug } from '../../shared/pageId';
import { confirmRow, confirmStyles } from '../shared/confirm';
import { markdownStyles, renderMarkdown } from '../shared/markdown-view';
import {
  buildEventPreviewExcerpt,
  buildEventSearchQuery,
  buildNewRecordDraft,
  buildTriageCaptureRequest,
  buildTriageClipboardPrompt,
  extractIngestDocumentPageId,
  extractTriageParentId,
  extractWikilinks,
  parseHarnessTriageEvents,
  rankInboxCandidates,
  type HarnessTriageState,
  type InboxCandidate,
} from '../../shared/inboxCandidates';
import type { OpenRunEventDetail } from '../shared/trigger-dialog';

interface PagedRows {
  events: EscurelEvent[];
  cursor?: string;
  hasMore: boolean;
}

interface SearchRow {
  pageId: string;
  title: string;
  skill: string;
  snippet: string;
}

type QueueFilter = 'all' | 'unassigned' | 'assigned';
type InboxFilter = 'all' | 'approvals' | 'captures';
type AssistMode = 'search' | 'harness' | 'create';

export interface InboxOutboxItem {
  event_id: string;
  title: string;
  mime: string;
  status: string;
  delivery_state?: string;
  delivery_label?: string;
  action_label?: string;
  error?: string;
}

interface HeldDraftDecision {
  draft: Draft;
  action: 'approve' | 'discard';
  editedContent?: string;
  title: string;
}

const HARNESS_POLL_MS = 2500;
const HARNESS_POLL_MAX_MS = 90_000;
const PREFETCH_LIMIT = 6;
const PREFETCH_CONCURRENCY = 2;

function isSystemSkillId(skillId: string): boolean {
  if (typeof skillId !== 'string') return false;
  return skillId === 'escurel' || skillId.startsWith('escurel:') || skillId.startsWith('escurel-');
}

function isWritableMarkdownSkill(skill: Skill): boolean {
  return (
    !isSystemSkillId(skill.id) &&
    skill.backend?.kind === 'markdown' &&
    skill.capabilities?.writable === true
  );
}

function titleFromInstanceOrPath(
  pageId: string,
  frontmatter?: Record<string, unknown>,
  slug?: string | null,
): string {
  if (frontmatter) {
    if (typeof frontmatter.title === 'string' && frontmatter.title.trim()) {
      return frontmatter.title.trim();
    }
    if (typeof frontmatter.name === 'string' && frontmatter.name.trim()) {
      return frontmatter.name.trim();
    }
  }
  const base = (slug && slug.trim()) || pageSlug(pageId) || pageFile(pageId) || pageId;
  return base
    .replace(/\.md$/i, '')
    .replace(/[_-]+/g, ' ')
    .replace(/\s+/g, ' ')
    .trim()
    .replace(/\b\w/g, (c) => c.toUpperCase());
}

/**
 * Shared host-agnostic Inbox & Events panel.
 * Inbox tab presents an Apple HIG Master–Detail Triage Split View backed by
 * hybrid semantic search, inline wikilink resolution, uploaded-document linking,
 * harness-assisted triage, and guided record creation.
 */
export class EscurelInboxPanel extends LitElement {
  @property({ attribute: false }) transport?: EscurelTransport;
  @property({ type: Boolean }) hideHeader = false;
  @property({ type: String }) initialEventId?: string;
  @property({ type: String }) initialDraftId?: string;
  @property({ attribute: false }) outboxItems?: InboxOutboxItem[];
  @property({ type: Number }) holdMs = 8000;
  @property({ type: Boolean }) inlinePreview = false;
  @property({ type: Boolean }) pushActive = false;
  @property({ type: Boolean, attribute: 'compact-mobile', reflect: true }) compactMobile = false;

  @state() private tab: 'inbox' | 'log' = 'inbox';
  @state() private inbox: PagedRows = { events: [], hasMore: false };
  @state() private diagnostics?: InboxDiagnostics;
  @state() private queueFilter: QueueFilter = 'all';
  @state() private inboxFilter: InboxFilter = 'all';
  @state() private selectedEventId?: string;
  @state() private selectedDraftId?: string;
  @state() private mobileDetailOpen = false;

  private lastMobileRowKey?: string;

  get isMobileDetailOpen(): boolean {
    return Boolean(this.compactMobile && this.mobileDetailOpen);
  }

  get isMobileApprovalOpen(): boolean {
    return Boolean(this.compactMobile && this.mobileDetailOpen && this.selectedDraftId);
  }

  /** Called by host shell on Android system back gesture; returns true if handled. */
  closeMobileDetail(): boolean {
    if (!this.compactMobile || !this.mobileDetailOpen) return false;
    this.mobileDetailOpen = false;
    this.dispatchEvent(
      new CustomEvent('escurel-mobile-detail-close', {
        bubbles: true,
        composed: true,
      }),
    );
    this.dispatchEvent(
      new CustomEvent('escurel-mobile-approval-open', {
        detail: { open: false },
        bubbles: true,
        composed: true,
      }),
    );
    const key = this.lastMobileRowKey;
    if (key) {
      void this.updateComplete.then(() => {
        const el = this.renderRoot.querySelector<HTMLElement>(
          `[data-draft-id="${key}"], [data-event-id="${key}"]`,
        );
        el?.focus();
      });
    }
    return true;
  }

  private emitMobileBack(): void {
    this.closeMobileDetail();
  }

  @state() private drafts: Draft[] = [];
  @state() private canListDrafts = false;
  @state() private draftDiffsById: Record<string, DiffDraftResponse> = {};
  @state() private draftDiffErrorsById: Record<string, string> = {};
  @state() private committingDraftIds: ReadonlySet<string> = new Set();

  @state() private stackMode = false;
  @state() private stackQueueIds: string[] = [];
  @state() private stackSkippedIds: string[] = [];
  @state() private stackTotal = 0;
  @state() private heldDecisions: readonly HeldDecisionEntry<HeldDraftDecision>[] = [];
  @state() private lastHeldId?: string;

  @state() private log: PagedRows = { events: [], hasMore: false };
  @state() private logLabelFilter = 'escurel:run';
  private logLabel = '';

  @state() private skills: Skill[] = [];
  @state() private runtimes: Runtime[] = [];
  @state() private loading = false;
  @state() private errorMessage = '';
  @state() private statusMessage = '';
  @state() private statusOpenPageId?: string;

  @state() private candidatesByEvent: Record<string, InboxCandidate[]> = {};
  @state() private candidatesLoadingByEvent: Record<string, boolean> = {};
  @state() private ingestDocByEvent: Record<string, { pageId: string; title: string; skill: string }> = {};
  @state() private resolvedTitlesByPage: Record<string, { title: string; skill: string }> = {};

  @state() private assignDrafts: Record<string, string> = {};
  @state() private assigningId?: string;
  @state() private canDismiss = false;
  @state() private confirmDismissId?: string;
  @state() private dismissingId?: string;
  @state() private assistExpandedByEvent: Record<string, boolean> = {};
  @state() private assistMode: AssistMode = 'search';

  @state() private spotlightQuery = '';
  @state() private spotlightSkill = '';
  @state() private spotlightResults: SearchRow[] = [];
  @state() private spotlightLoading = false;
  @state() private spotlightTouched = false;

  @state() private harnessMode: 'plan' | 'run' = 'plan';
  @state() private triageTargetSelection: RunTargetSelection = {};
  @state() private assignedTargetSelection: RunTargetSelection = {};
  @state() private harnessStartingFor?: string;
  @state() private harnessTriageByEvent: Record<string, HarnessTriageState> = {};
  @state() private copiedForEvent?: string;

  @state() private createSkillId = '';
  @state() private createTitle = '';
  @state() private createNotes = '';
  @state() private createFields: Record<string, string> = {};
  @state() private creating = false;
  private createInitEventId?: string;

  @state() private previewOpen = false;
  @state() private previewLoading = false;
  @state() private previewError = '';
  @state() private previewPage?: { pageId: string; title: string; skill: string; summary?: string; body: string };

  @state() private triggerOpen = false;
  @property({ type: String }) triggerSkill = '';
  @state() private lastCaptured?: { eventId: string; runId?: string };
  @state() private triggeringEventKey = '';
  @state() private triggeredRunByEvent: Record<string, { eventId: string; runId?: string; mode: 'run' | 'plan' }> = {};

  private lastTransport?: EscurelTransport;
  private draftDiffInFlight = new Set<string>();
  private candidateReqSeq = new Map<string, number>();
  private spotlightReqSeq = 0;
  private spotlightTimer?: ReturnType<typeof setTimeout>;
  private harnessPollTimer?: ReturnType<typeof setInterval>;
  private harnessPollStartedAt = new Map<string, number>();
  private copiedTimer?: ReturnType<typeof setTimeout>;
  private isConnectedLive = false;
  private pendingPushRefresh = false;
  private decisionQueue = this.createDecisionQueue();

  private createDecisionQueue(): HeldDecisionQueue<HeldDraftDecision> {
    return new HeldDecisionQueue<HeldDraftDecision>({
      holdMs: this.holdMs,
      onChange: (entries) => {
        this.heldDecisions = entries;
        if (!entries.length) {
          this.lastHeldId = undefined;
        } else if (!this.lastHeldId || !entries.some((e) => e.id === this.lastHeldId)) {
          this.lastHeldId = entries[entries.length - 1]!.id;
        }
        this.emitCountsChanged();
      },
      onCommitted: (_id, decision) => {
        this.drafts = this.drafts.filter((d) => d.draft_id !== decision.draft.draft_id);
        const nextCommitting = new Set(this.committingDraftIds);
        nextCommitting.delete(decision.draft.draft_id);
        this.committingDraftIds = nextCommitting;
        this.statusMessage = `${decision.action === 'approve' ? 'Approved' : 'Rejected'}: ${decision.title}`;
        this.statusOpenPageId = undefined;
        this.emitCountsChanged();
      },
      onCommitError: (_id, decision, err) => {
        const nextCommitting = new Set(this.committingDraftIds);
        nextCommitting.delete(decision.draft.draft_id);
        this.committingDraftIds = nextCommitting;
        if (!this.drafts.some((d) => d.draft_id === decision.draft.draft_id)) {
          this.drafts = [decision.draft, ...this.drafts];
        }
        const verb = decision.action === 'approve' ? 'approve' : 'reject';
        this.errorMessage = `Failed to ${verb} "${decision.title}": ${errorText(err)}`;
        this.emitCountsChanged();
      },
    });
  }

  static override styles = [
    theme,
    confirmStyles,
    markdownStyles,
    css`
      :host {
        display: flex;
        flex-direction: column;
        height: 100%;
        min-height: 0;
        container-type: inline-size;
        background: var(--vscode-editor-background, #ffffff);
        color: var(--vscode-foreground, #0f172a);
        font-family: var(--vscode-font-family);
      }

      header.panel-header {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        padding: 10px 14px;
        background: var(--vscode-sideBar-background, #f8fafc);
        border-bottom: 1px solid var(--escurel-border);
      }

      .title {
        font-weight: 600;
        margin-right: auto;
      }

      .tabs {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 4px;
        padding: 6px 14px;
        border-bottom: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
      }

      .tab-btn {
        background: transparent;
        border: 1px solid transparent;
        border-radius: 6px;
        padding: 4px 10px;
        color: var(--escurel-muted);
      }

      .tab-btn[aria-selected='true'] {
        color: var(--vscode-foreground, #0f172a);
        background: var(--vscode-editor-background, #ffffff);
        border-color: var(--escurel-border);
        font-weight: 600;
      }

      .tabs-spacer {
        margin-right: auto;
      }

      .tabs-actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
      }

      .runner-offline-btn {
        display: inline-flex;
        align-items: center;
        gap: 5px;
        padding: 3px 10px;
        border-radius: 999px;
        font-size: 0.82em;
        font-weight: 500;
        color: var(--vscode-charts-orange, var(--vscode-editorWarning-foreground, #b45309));
        background: color-mix(in srgb, currentColor 10%, transparent);
        border: 1px solid color-mix(in srgb, currentColor 32%, transparent);
        cursor: pointer;
      }

      .runner-offline-btn:hover {
        background: color-mix(in srgb, currentColor 16%, transparent);
      }

      .badge {
        display: inline-flex;
        align-items: center;
        padding: 2px 8px;
        border-radius: 999px;
        font-size: 0.76em;
        font-weight: 600;
        border: 1px solid var(--escurel-border);
        white-space: nowrap;
      }

      .badge.ok,
      .badge.warn,
      .badge.bad,
      .badge.accent,
      .badge.teal {
        background: color-mix(in srgb, currentColor 11%, transparent);
        border-color: color-mix(in srgb, currentColor 30%, transparent);
      }

      .badge.ok {
        color: var(--vscode-charts-green, #15803d);
      }
      .badge.warn {
        color: var(--vscode-charts-orange, var(--vscode-editorWarning-foreground, #b45309));
      }
      .badge.bad {
        color: var(--vscode-errorForeground, #b91c1c);
      }
      .badge.accent {
        color: var(--vscode-textLink-foreground, #1d4ed8);
      }
      .badge.teal {
        color: var(--vscode-textLink-foreground, #0b5d56);
      }

      .event-status-dot {
        display: inline-block;
        width: 6px;
        height: 6px;
        border-radius: 999px;
        background: currentColor;
        margin-right: 5px;
        flex: none;
      }

      .skill-pill {
        display: inline-flex;
        align-items: center;
        padding: 1px 7px;
        border-radius: 999px;
        font-size: 0.75em;
        font-weight: 500;
        color: var(--escurel-muted);
        border: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
        white-space: nowrap;
      }

      .field {
        display: flex;
        flex-direction: column;
        gap: 4px;
      }

      .field label {
        font-size: 0.8em;
        font-weight: 600;
        color: var(--escurel-muted);
      }

      input[type='text'],
      select,
      textarea {
        font: inherit;
        padding: 6px 9px;
        border-radius: 7px;
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        background: var(--vscode-input-background, #ffffff);
        color: var(--vscode-input-foreground, #0f172a);
        box-sizing: border-box;
      }

      input[type='text']:focus,
      select:focus,
      textarea:focus {
        outline: 2px solid var(--vscode-focusBorder, #0b5d56);
        outline-offset: 0;
        border-color: var(--vscode-focusBorder, #0b5d56);
      }

      textarea {
        min-height: 60px;
        resize: vertical;
      }

      .drawer-actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
      }

      main.body {
        flex: 1;
        min-height: 0;
        overflow: hidden;
        display: flex;
        flex-direction: column;
      }

      main.body.log-view {
        overflow: auto;
        padding: 12px 14px;
        gap: 10px;
      }

      .banner-wrap {
        padding: 8px 14px 0;
        display: flex;
        flex-direction: column;
        gap: 6px;
        flex: none;
      }

      .banner {
        width: 100%;
        box-sizing: border-box;
        padding: 8px 11px;
        border-radius: 8px;
        border: 1px solid var(--escurel-border);
        font-size: 0.88em;
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
      }

      .banner.error {
        color: var(--vscode-errorForeground, #b91c1c);
        background: color-mix(in srgb, currentColor 10%, transparent);
        border-color: color-mix(in srgb, currentColor 28%, transparent);
      }

      .banner.ok {
        color: var(--vscode-textLink-foreground, #0b5d56);
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 32%, transparent);
      }

      .banner-actions button.link {
        text-decoration: none;
      }

      .banner-actions button.link[aria-label="Dismiss message"] {
        min-width: 36px;
        min-height: 36px;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        font-size: 1.15em;
        border-radius: 999px;
      }

      .banner-actions {
        display: flex;
        align-items: center;
        gap: 10px;
      }

      .inbox-tabpanel {
        flex: 1;
        min-height: 0;
        display: flex;
        flex-direction: column;
      }

      /* ── Master–Detail Split View ── */
      .triage-split {
        flex: 1;
        min-height: 0;
        overflow: hidden;
        display: grid;
        grid-template-columns: 300px minmax(0, 1fr);
      }

      .queue-pane {
        border-right: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
        display: flex;
        flex-direction: column;
        min-height: 0;
        min-width: 0;
      }

      .queue-filters {
        display: flex;
        flex-wrap: wrap;
        gap: 4px;
        padding: 10px 10px 8px;
        border-bottom: 1px solid var(--escurel-border);
      }

      .filter-chip {
        font-size: 0.78em;
        font-weight: 500;
        padding: 3px 9px;
        border-radius: 999px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-editor-background, #ffffff);
        color: var(--escurel-muted);
      }

      .filter-chip[aria-pressed='true'] {
        background: color-mix(in srgb, var(--vscode-textLink-foreground, #0b6b63) 14%, transparent);
        border-color: color-mix(in srgb, var(--vscode-textLink-foreground, #0b6b63) 42%, transparent);
        color: var(--vscode-textLink-foreground, #084c46);
        font-weight: 600;
      }

      .queue-list {
        flex: 1;
        min-height: 0;
        overflow-y: auto;
        padding: 8px;
        display: flex;
        flex-direction: column;
        gap: 4px;
      }

      .inbox-row {
        width: 100%;
        text-align: left;
        padding: 9px 10px;
        border-radius: 8px;
        border: 1px solid transparent;
        background: transparent;
        color: inherit;
        display: flex;
        flex-direction: column;
        gap: 4px;
        cursor: pointer;
        box-sizing: border-box;
      }

      .inbox-row:hover {
        background: color-mix(in srgb, var(--vscode-foreground, #0f172a) 4%, transparent);
      }

      .inbox-row[aria-current='true'] {
        background: color-mix(
          in srgb,
          var(--vscode-textLink-foreground, #0b6b63) 14%,
          var(--vscode-editor-background, #ffffff)
        );
        border-color: color-mix(in srgb, var(--vscode-textLink-foreground, #0b6b63) 38%, transparent);
      }

      .row-top {
        display: flex;
        align-items: baseline;
        justify-content: space-between;
        gap: 8px;
        min-width: 0;
      }

      .row-title {
        font-weight: 600;
        font-size: 0.9em;
        color: var(--vscode-foreground, #0f172a);
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
        min-width: 0;
        flex: 1;
      }

      .row-date {
        font-size: 0.74em;
        color: var(--escurel-muted);
        white-space: nowrap;
        font-variant-numeric: tabular-nums;
        flex: none;
      }

      .row-bottom {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        min-width: 0;
      }

      .row-meta {
        font-size: 0.78em;
        color: var(--escurel-muted);
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
        min-width: 0;
      }

      .row-state {
        display: inline-flex;
        align-items: center;
        font-size: 0.73em;
        font-weight: 600;
        white-space: nowrap;
        flex: none;
      }

      .row-state.teal {
        color: var(--vscode-textLink-foreground, #0b6b63);
      }
      .row-state.warn {
        color: var(--vscode-charts-orange, var(--vscode-editorWarning-foreground, #b45309));
      }
      .row-state.ok {
        color: var(--vscode-charts-green, #15803d);
      }
      .row-state.accent {
        color: var(--vscode-textLink-foreground, #1d4ed8);
      }
      .row-state.bad {
        color: var(--vscode-errorForeground, #b91c1c);
      }

      .queue-more {
        margin-top: 4px;
        width: 100%;
      }

      /* ── Right Triage Canvas ── */
      .detail-pane {
        min-height: 0;
        min-width: 0;
        overflow-y: auto;
        padding: 20px 24px 28px;
      }

      .detail-inner {
        max-width: 760px;
        margin: 0 auto;
        display: flex;
        flex-direction: column;
        gap: 16px;
      }

      .detail-header {
        display: flex;
        flex-direction: column;
        gap: 6px;
      }

      .detail-title-row {
        display: flex;
        align-items: flex-start;
        justify-content: space-between;
        gap: 12px;
      }

      .detail-title {
        margin: 0;
        font-size: 1.25em;
        font-weight: 650;
        line-height: 1.3;
        overflow-wrap: anywhere;
      }

      .event-meta {
        font-size: 0.84em;
        color: var(--escurel-muted);
        display: flex;
        flex-wrap: wrap;
        gap: 6px;
        align-items: center;
      }

      .preview-block {
        padding: 12px 14px;
        border-radius: 10px;
        background: var(--vscode-sideBar-background, #f8fafc);
        border: 1px solid var(--escurel-border);
        display: flex;
        flex-direction: column;
        gap: 8px;
      }

      .event-body {
        margin: 0;
        font-size: 0.91em;
        line-height: 1.5;
        white-space: pre-wrap;
        overflow-wrap: anywhere;
      }

      .linked-doc-row {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        font-size: 0.84em;
        color: var(--escurel-muted);
        padding-top: 4px;
        border-top: 1px solid var(--escurel-border);
      }

      .diag-line {
        font-size: 0.84em;
        color: var(--escurel-muted);
      }

      .section-label {
        font-size: 0.75rem;
        font-weight: 700;
        letter-spacing: 0.04em;
        text-transform: uppercase;
        color: var(--escurel-muted);
        margin: 0;
      }

      /* ── Assigned Card ── */
      .assigned-card {
        border: 1px solid var(--escurel-border);
        border-radius: 12px;
        padding: 14px 16px;
        background: var(--vscode-editor-background, #ffffff);
        display: flex;
        flex-direction: column;
        gap: 12px;
      }

      .assigned-head {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
      }

      .assigned-info {
        display: flex;
        flex-direction: column;
        gap: 4px;
        min-width: 0;
      }

      .assigned-title {
        font-weight: 600;
        font-size: 0.98em;
      }

      .assigned-run-row {
        border-top: 1px solid var(--escurel-border);
        padding-top: 10px;
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px 10px;
      }

      .assigned-run-row escurel-run-target {
        flex: 1 1 200px;
        min-width: 0;
      }

      .assigned-run-row escurel-run-target[expanded] {
        flex: 1 0 100%;
      }

      .assigned-run-actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
        flex: none;
      }

      /* ── Top Candidate Card ── */
      .candidate-primary {
        border: 1px solid color-mix(in srgb, var(--vscode-textLink-foreground, #0b5d56) 32%, var(--escurel-border));
        border-radius: 12px;
        padding: 15px 16px;
        background: color-mix(in srgb, var(--vscode-textLink-foreground, #0b5d56) 6%, var(--vscode-editor-background, #ffffff));
        display: flex;
        flex-direction: column;
        gap: 10px;
      }

      .candidate-head {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
      }

      .candidate-title-group {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        min-width: 0;
      }

      .candidate-title {
        font-size: 1.02em;
        font-weight: 650;
        color: var(--vscode-foreground, #0f172a);
        overflow-wrap: anywhere;
      }

      .candidate-snippet {
        margin: 0;
        font-size: 0.87em;
        line-height: 1.45;
        color: var(--escurel-muted);
        display: -webkit-box;
        -webkit-line-clamp: 2;
        -webkit-box-orient: vertical;
        overflow: hidden;
      }

      .candidate-actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
      }

      .other-matches {
        border: 1px solid var(--escurel-border);
        border-radius: 10px;
        background: var(--vscode-editor-background, #ffffff);
        overflow: hidden;
      }

      .match-row {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
        padding: 10px 12px;
        border-top: 1px solid var(--escurel-border);
      }

      .match-row:first-child {
        border-top: 0;
      }

      .match-row-main {
        display: flex;
        flex-direction: column;
        gap: 2px;
        min-width: 0;
        flex: 1;
      }

      .match-row-title {
        display: flex;
        align-items: center;
        gap: 7px;
        min-width: 0;
      }

      .match-row-name {
        font-weight: 600;
        font-size: 0.9em;
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
        min-width: 0;
      }

      .match-row-snippet {
        font-size: 0.8em;
        color: var(--escurel-muted);
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
      }

      .match-row-actions {
        display: flex;
        align-items: center;
        gap: 6px;
        flex: none;
      }

      /* ── Harness Recommendation Card ── */
      .harness-card {
        border: 1px solid color-mix(in srgb, #1d4ed8 26%, var(--escurel-border));
        border-radius: 12px;
        padding: 13px 15px;
        background: color-mix(in srgb, #1d4ed8 4%, var(--vscode-editor-background, #ffffff));
        display: flex;
        flex-direction: column;
        gap: 8px;
      }

      .harness-card.failed {
        border-color: color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 38%, var(--escurel-border));
        background: color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 5%, var(--vscode-editor-background, #ffffff));
      }

      .harness-card.failed .section-label {
        color: var(--vscode-errorForeground, #b91c1c);
      }

      .harness-error-msg {
        margin: 0;
        font-size: 0.9em;
        line-height: 1.45;
        color: var(--vscode-errorForeground, #b91c1c);
        overflow-wrap: anywhere;
      }

      .harness-summary {
        font-size: 0.92em;
        line-height: 1.5;
      }

      .harness-summary :first-child {
        margin-top: 0;
      }

      .harness-summary :last-child {
        margin-bottom: 0;
      }

      .harness-steps {
        margin: 0;
        padding-left: 18px;
        font-size: 0.85em;
        color: var(--escurel-muted);
        display: flex;
        flex-direction: column;
        gap: 3px;
      }

      /* ── Guided Assignment Assistant ── */
      .assist-toggle {
        align-self: flex-start;
        background: transparent;
        border: 1px solid var(--escurel-border);
        color: var(--escurel-muted);
        font-size: 0.85em;
        font-weight: 500;
        padding: 5px 11px;
        border-radius: 8px;
      }

      .assist-toggle:hover {
        color: var(--vscode-foreground, #0f172a);
        background: var(--vscode-sideBar-background, #f8fafc);
      }

      .assist-box {
        border: 1px solid var(--escurel-border);
        border-radius: 12px;
        background: var(--vscode-editor-background, #ffffff);
        padding: 14px 16px;
        display: flex;
        flex-direction: column;
        gap: 12px;
      }

      .empty-match-lead {
        margin: 0;
        font-size: 0.92em;
        color: var(--escurel-muted);
      }

      .empty-match-lead strong {
        color: var(--vscode-foreground, #0f172a);
      }

      .segmented {
        display: inline-flex;
        flex-wrap: wrap;
        gap: 3px;
        padding: 3px;
        border-radius: 9px;
        background: var(--vscode-sideBar-background, #f8fafc);
        border: 1px solid var(--escurel-border);
        align-self: flex-start;
      }

      .seg-btn {
        border: 1px solid transparent;
        background: transparent;
        color: var(--escurel-muted);
        font-size: 0.83em;
        font-weight: 500;
        padding: 4px 11px;
        border-radius: 6px;
      }

      .seg-btn[aria-pressed='true'] {
        background: var(--vscode-editor-background, #ffffff);
        border-color: var(--escurel-border);
        color: var(--vscode-foreground, #0f172a);
        font-weight: 600;
        box-shadow: 0 1px 2px color-mix(in srgb, #0f172a 7%, transparent);
      }

      .spotlight-input {
        width: 100%;
      }

      .pill-row {
        display: flex;
        flex-wrap: wrap;
        gap: 5px;
      }

      .helper-note {
        font-size: 0.83em;
        color: var(--escurel-muted);
        margin: 0;
      }

      .loading-card {
        padding: 12px 14px;
        border-radius: 10px;
        border: 1px dashed var(--escurel-border);
        font-size: 0.87em;
        color: var(--escurel-muted);
      }

      .create-grid {
        display: grid;
        grid-template-columns: minmax(170px, 220px) minmax(0, 1fr);
        gap: 10px;
      }

      .create-grid .full-row {
        grid-column: 1 / -1;
      }

      .create-grid input[type='text'],
      .create-grid select,
      .create-grid textarea {
        width: 100%;
      }

      .inline-preview-backdrop {
        position: fixed;
        inset: 0;
        background: color-mix(in srgb, var(--vscode-foreground, #0f172a) 28%, transparent);
        display: flex;
        align-items: center;
        justify-content: center;
        padding: 20px;
        z-index: 40;
      }

      .inline-preview-card {
        width: min(640px, 100%);
        max-height: min(76vh, 620px);
        background: var(--vscode-editor-background, #ffffff);
        border: 1px solid var(--escurel-border);
        border-radius: 12px;
        box-shadow: 0 18px 48px color-mix(in srgb, var(--vscode-foreground, #0f172a) 18%, transparent);
        display: flex;
        flex-direction: column;
        overflow: hidden;
      }

      .inline-preview-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
        padding: 12px 16px;
        border-bottom: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
      }

      .inline-preview-body {
        padding: 14px 16px;
        overflow: auto;
        display: flex;
        flex-direction: column;
        gap: 10px;
      }

      .inline-preview-pre {
        margin: 0;
        font-size: 0.88em;
        line-height: 1.5;
        white-space: pre-wrap;
        overflow-wrap: anywhere;
      }

      /* ── Event Log Rows ── */
      .filter-bar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
      }

      .rows {
        display: flex;
        flex-direction: column;
        gap: 10px;
        width: 100%;
        max-width: 960px;
        margin-inline: auto;
      }

      .event-card {
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        padding: 10px 12px;
        display: flex;
        flex-direction: column;
        gap: 6px;
        background: var(--vscode-editor-background, #ffffff);
      }

      .event-top {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
      }

      .event-title {
        font-weight: 600;
      }

      .event-actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        margin-top: 2px;
      }

      details.event-details > summary {
        cursor: pointer;
        font-size: 0.82em;
        color: var(--escurel-muted);
      }

      details.event-details .details-grid {
        margin-top: 6px;
        font-size: 0.82em;
        color: var(--escurel-muted);
        display: flex;
        flex-direction: column;
        gap: 3px;
        overflow-wrap: anywhere;
      }

      .event-raw > summary {
        cursor: pointer;
        font-size: 0.84em;
        color: var(--escurel-muted);
      }

      .event-raw > pre {
        margin: 6px 0 0;
        white-space: pre-wrap;
        overflow-wrap: anywhere;
        font-size: 0.84em;
      }

      .empty-state {
        padding: 28px 16px;
        text-align: center;
        color: var(--escurel-muted);
        border: 1px dashed var(--escurel-border);
        border-radius: 10px;
      }

      .empty-state-margin {
        margin: 16px;
      }

      button {
        font: inherit;
        padding: 5px 11px;
        border-radius: 7px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-button-secondaryBackground);
        color: var(--vscode-button-secondaryForeground);
        cursor: pointer;
      }

      button.primary {
        background: var(--vscode-button-background, #0b6b63);
        color: var(--vscode-button-foreground, #ffffff);
        border-color: transparent;
        font-weight: 500;
      }

      button.ghost {
        background: transparent;
        border-color: transparent;
        color: var(--vscode-textLink-foreground, #0b6b63);
        padding: 4px 8px;
      }

      button.ghost:hover {
        background: color-mix(in srgb, #0b6b63 8%, transparent);
      }

      button.link {
        background: none;
        border: none;
        padding: 0;
        color: var(--vscode-textLink-foreground, #0b6b63);
        text-decoration: underline;
        font-weight: 500;
      }

      button.btn-delete {
        background: transparent;
        border-color: var(--escurel-border);
        color: var(--escurel-muted);
        font-size: 0.84em;
        padding: 3px 9px;
      }

      button.btn-delete:hover:not(:disabled) {
        color: var(--vscode-errorForeground, #b91c1c);
        border-color: color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 45%, transparent);
        background: color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 8%, transparent);
      }

      .detail-header-actions {
        display: flex;
        align-items: center;
        gap: 8px;
        flex: none;
      }

      button:disabled {
        opacity: 0.55;
        cursor: not-allowed;
      }

      @container (max-width: 780px) {
        .triage-split {
          grid-template-columns: 1fr;
          grid-template-rows: minmax(150px, 34%) minmax(0, 1fr);
          overflow: hidden;
          min-height: 0;
        }
        .queue-pane {
          border-right: 0;
          border-bottom: 1px solid var(--escurel-border);
          min-height: 0;
          overflow-y: auto;
          overflow-x: hidden;
        }
        .detail-pane {
          min-height: 0;
          overflow-y: auto;
          background: var(--escurel-surface, var(--vscode-editor-background, #fff));
          padding: 14px 14px 20px;
        }
        .match-row {
          flex-wrap: wrap;
        }
        .create-grid {
          grid-template-columns: 1fr;
        }
      }

      /* ── Unified Inbox: Top Filter Pills, Stack Mode, Undo Bar, Outbox Banner ── */
      .inbox-top-bar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        padding: 8px 14px;
        border-bottom: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
        flex: none;
      }

      .inbox-filter-pills {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 5px;
      }

      .stack-launch-btn {
        font-size: 0.84em;
        font-weight: 600;
        padding: 4px 12px;
        border-radius: 10px;
        border: 1px solid var(--vscode-textLink-foreground, #0b5d56);
        color: var(--vscode-textLink-foreground, #0b5d56);
        background: transparent;
      }

      .stack-launch-btn:hover {
        background: color-mix(in srgb, var(--vscode-textLink-foreground, #0b5d56) 10%, transparent);
      }

      .outbox-banner {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        margin: 8px 14px 0;
        padding: 7px 11px;
        border-radius: 8px;
        border: 1px solid color-mix(in srgb, var(--vscode-textLink-foreground, #0b5d56) 30%, transparent);
        background: color-mix(in srgb, var(--vscode-textLink-foreground, #0b5d56) 8%, var(--vscode-editor-background, #ffffff));
        color: var(--vscode-foreground, #0f172a);
        font-size: 0.86em;
        flex: none;
      }

      .outbox-banner.needs-attention {
        border: 1px solid color-mix(in srgb, var(--vscode-editorWarning-foreground, #b45309) 42%, transparent);
        background: color-mix(in srgb, var(--vscode-editorWarning-foreground, #b45309) 14%, var(--vscode-editor-background, #ffffff));
        color: var(--vscode-editorWarning-foreground, #92400e);
      }

      .outbox-banner-text {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
        min-width: 0;
      }

      .group-count-badge {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        min-width: 18px;
        height: 18px;
        padding: 0 5px;
        border-radius: 999px;
        font-size: 0.72em;
        font-weight: 700;
        font-variant-numeric: tabular-nums;
        background: color-mix(in srgb, var(--vscode-textLink-foreground, #0b6b63) 16%, transparent);
        color: var(--vscode-textLink-foreground, #084c46);
        flex: none;
      }

      .conversation-group-panel {
        border: 1px solid var(--escurel-border);
        border-radius: 10px;
        padding: 10px 12px;
        background: var(--vscode-sideBar-background, #f8fafc);
        display: flex;
        flex-direction: column;
        gap: 6px;
      }

      .conversation-group-head {
        display: flex;
        align-items: center;
        gap: 8px;
        font-size: 0.82em;
        font-weight: 600;
        color: var(--vscode-foreground, #0f172a);
      }

      .conversation-peer-list {
        list-style: none;
        margin: 0;
        padding: 0;
        display: flex;
        flex-direction: column;
        gap: 4px;
      }

      .conversation-peer-item {
        display: flex;
        align-items: baseline;
        justify-content: space-between;
        gap: 10px;
        font-size: 0.84em;
        color: var(--escurel-muted);
      }

      .conversation-peer-title {
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        min-width: 0;
      }

      .conversation-peer-time {
        font-size: 0.88em;
        white-space: nowrap;
        flex: none;
      }

      .draft-row-tag {
        display: inline-flex;
        align-items: center;
        padding: 0 6px;
        border-radius: 999px;
        font-size: 0.7em;
        font-weight: 700;
        border: 1px solid color-mix(in srgb, var(--vscode-textLink-foreground, #0b6b63) 36%, transparent);
        background: color-mix(in srgb, var(--vscode-textLink-foreground, #0b6b63) 14%, transparent);
        color: var(--vscode-textLink-foreground, #084c46);
        flex: none;
      }

      .undo-bar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
        padding: 9px 14px;
        border-radius: 8px;
        background: #0f172a;
        color: #f8fafc;
        font-size: 0.88em;
        margin: 8px 14px 0;
        flex: none;
      }

      .undo-bar button {
        background: #ffffff;
        color: #0f172a;
        border-color: transparent;
        font-weight: 600;
        padding: 3px 10px;
      }

      .stack-shell {
        flex: 1;
        min-height: 0;
        overflow-y: auto;
        padding: 16px 20px 28px;
        display: flex;
        flex-direction: column;
        gap: 14px;
        max-width: 820px;
        width: 100%;
        margin-inline: auto;
        box-sizing: border-box;
      }

      .stack-header {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
      }

      .stack-progress-track {
        width: 100%;
        height: 6px;
        border-radius: 999px;
        background: var(--vscode-sideBar-background, #e2e8f0);
        overflow: hidden;
      }

      .stack-progress-fill {
        height: 100%;
        background: #0b6b63;
        transition: width 160ms ease;
      }

      .stack-actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        padding-top: 8px;
        border-top: 1px solid var(--escurel-border);
      }

      .stack-shortcuts {
        font-size: 0.8em;
        color: var(--escurel-muted);
      }

      .stack-shortcuts kbd {
        display: inline-block;
        padding: 1px 5px;
        border-radius: 4px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
        font-family: ui-monospace, SFMono-Regular, monospace;
        font-size: 0.92em;
        margin: 0 2px;
      }

      .stack-complete {
        border: 1px solid var(--escurel-border);
        border-radius: 12px;
        padding: 28px 20px;
        text-align: center;
        background: var(--vscode-sideBar-background, #f8fafc);
        display: flex;
        flex-direction: column;
        align-items: center;
        gap: 10px;
      }

      /* ── Material Design 3 mobile rules (48×48dp targets, 8dp gaps, rem scaling) ── */
      :host([compact-mobile]) {
        font-size: 1rem;
      }
      :host([compact-mobile]) .tabs {
        gap: 8px;
        padding: 8px 12px;
        flex-wrap: wrap;
      }
      :host([compact-mobile]) .tabs-actions {
        gap: 8px;
        flex-wrap: wrap;
      }
      :host([compact-mobile]) .tabs button,
      :host([compact-mobile]) .tabs-actions button,
      :host([compact-mobile]) button {
        min-height: 48px;
        min-width: 48px;
        padding: 10px 14px;
        font-size: 0.875rem;
        border-radius: 12px;
      }
      :host([compact-mobile]) .inbox-top-bar {
        padding: 8px 12px;
        gap: 8px;
      }
      :host([compact-mobile]) .inbox-filter-pills,
      :host([compact-mobile]) .queue-filters,
      :host([compact-mobile]) .pill-row,
      :host([compact-mobile]) .segmented,
      :host([compact-mobile]) .assist-tabs,
      :host([compact-mobile]) .detail-header-actions,
      :host([compact-mobile]) .banner-actions {
        gap: 8px;
        flex-wrap: wrap;
      }
      :host([compact-mobile]) .filter-chip,
      :host([compact-mobile]) .stack-launch-btn {
        min-height: 48px;
        min-width: 48px;
        padding: 10px 14px;
        font-size: 0.875rem;
        border-radius: 999px;
      }
      :host([compact-mobile]) .queue-list {
        gap: 8px;
        padding: 8px 12px;
      }
      :host([compact-mobile]) .inbox-row {
        min-height: 64px;
        padding: 12px 14px;
        gap: 8px;
        border-radius: 12px;
      }
      :host([compact-mobile]) .row-title {
        font-size: 1rem;
        line-height: 1.4;
        white-space: normal;
      }
      :host([compact-mobile]) .row-meta,
      :host([compact-mobile]) .detail-meta,
      :host([compact-mobile]) .helper-note {
        font-size: 0.875rem;
        line-height: 1.4;
      }
      :host([compact-mobile]) .row-state,
      :host([compact-mobile]) .row-date,
      :host([compact-mobile]) .status-pill,
      :host([compact-mobile]) .group-count-badge,
      :host([compact-mobile]) .draft-row-tag,
      :host([compact-mobile]) .chip,
      :host([compact-mobile]) .badge {
        font-size: 0.75rem;
        line-height: 1.3;
        min-height: 22px;
      }
      :host([compact-mobile]) .detail-title-row {
        flex-wrap: wrap;
        gap: 8px;
      }
      :host([compact-mobile]) .detail-title-row > * {
        min-width: 0;
        overflow-wrap: break-word;
      }
      :host([compact-mobile]) .segmented {
        display: flex;
        flex-wrap: wrap;
        gap: 8px;
        border: none;
        background: transparent;
        padding: 0;
      }
      :host([compact-mobile]) .segmented .seg-btn {
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        color: var(--vscode-foreground, #0f172a);
        background: var(--vscode-editor-background, #ffffff);
        border-radius: 12px;
      }
      :host([compact-mobile]) .segmented .seg-btn[aria-pressed='true'] {
        border-color: var(--vscode-focusBorder, #0b5d56);
        background: color-mix(in srgb, var(--vscode-focusBorder, #0b5d56) 14%, transparent);
        font-weight: 700;
      }
      :host([compact-mobile]) .triage-split:not(.mobile-detail-open) .inbox-row[aria-current='true'] {
        border-color: var(--escurel-border);
        background: var(--vscode-editor-background, #ffffff);
      }
      :host([compact-mobile]) .queue-list {
        overflow: visible;
        max-height: none;
        flex: none;
      }
      :host([compact-mobile]) .inbox-row {
        overflow: visible;
        flex: none;
      }
      :host([compact-mobile]) .row-bottom {
        flex-wrap: wrap;
      }
      :host([compact-mobile]) .spotlight-input,
      :host([compact-mobile]) input[type='text'],
      :host([compact-mobile]) input[type='search'],
      :host([compact-mobile]) textarea,
      :host([compact-mobile]) select {
        min-height: 48px;
        font-size: 1rem;
        padding: 10px 12px;
        border-radius: 12px;
      }
      :host([compact-mobile]) .detail-title {
        font-size: 1.25rem;
        line-height: 1.35;
      }
      :host([compact-mobile]) .detail-pane {
        padding: 16px 14px 28px;
      }
      /* Phone-only master -> detail navigation (Desktop & Sparrow unchanged) */
      :host([compact-mobile]) .triage-split {
        display: flex !important;
        flex-direction: column !important;
        flex: 1 1 auto;
        min-height: 0;
        overflow: hidden;
      }
      :host([compact-mobile]) .triage-split:not(.mobile-detail-open) .queue-pane {
        display: flex !important;
        flex: 1 1 auto !important;
        min-height: 0;
        overflow-y: auto !important;
        border-right: 0;
        border-bottom: 0;
      }
      :host([compact-mobile]) .triage-split:not(.mobile-detail-open) .detail-pane {
        display: none !important;
      }
      :host([compact-mobile]) .triage-split.mobile-detail-open .queue-pane {
        display: none !important;
      }
      :host([compact-mobile]) .triage-split.mobile-detail-open .detail-pane {
        display: block !important;
        flex: 1 1 auto !important;
        min-height: 0;
        overflow-y: auto !important;
        padding: 12px 14px 28px;
      }
      :host([compact-mobile]) .mobile-detail-back-bar {
        display: flex;
        align-items: center;
        margin-bottom: 10px;
      }
      :host([compact-mobile]) .mobile-detail-back-btn {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        min-height: 48px;
        padding: 8px 12px;
        font-size: 0.9375rem;
        font-weight: 600;
        border-radius: 12px;
        border: 1px solid var(--escurel-border);
        background: transparent;
        color: var(--vscode-foreground, #0f172a);
      }
      :host([compact-mobile]) .detail-title {
        font-family: var(--font-display, Georgia, serif);
      }
      :host([compact-mobile]) .queue-list {
        flex: 1 1 auto;
        overflow-y: auto;
        max-height: none;
      }
      :host([compact-mobile]) button.btn-delete {
        color: var(--vscode-errorForeground, #b91c1c);
        border-color: color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 45%, transparent);
      }
      :host([compact-mobile]) .banner.error {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        font-size: 0.875rem;
      }
    `,
  ];

  private readonly onWindowKeydown = (e: KeyboardEvent): void => {
    if (e.key === 'Escape') {
      if (this.previewOpen) {
        this.previewOpen = false;
      } else if (this.stackMode) {
        this.stackMode = false;
      }
      return;
    }
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    const path = typeof e.composedPath === 'function' ? e.composedPath() : [e.target];
    const inEditable = path.some(
      (n) =>
        n instanceof HTMLElement &&
        (n.tagName === 'INPUT' ||
          n.tagName === 'TEXTAREA' ||
          n.tagName === 'SELECT' ||
          n.isContentEditable),
    );
    if (inEditable) return;

    const k = e.key.toLowerCase();
    if (k === 'z' && this.heldDecisions.length > 0) {
      e.preventDefault();
      this.undoLastDecision();
      return;
    }
    if (!this.stackMode) return;
    const current = this.currentStackDraft;
    if (!current) return;
    if (k === 'a') {
      e.preventDefault();
      const reviewEl = this.renderRoot.querySelector<EscurelDraftReview>('escurel-draft-review');
      this.decideDraftInStack(current, 'approve', reviewEl?.getEditedContent());
    } else if (k === 'r') {
      e.preventDefault();
      this.decideDraftInStack(current, 'discard');
    } else if (k === 's') {
      e.preventDefault();
      this.skipCurrentStackDraft();
    }
  };

  private readonly onPageHide = (): void => {
    void this.decisionQueue.flushNow();
  };

  override connectedCallback(): void {
    super.connectedCallback();
    this.isConnectedLive = true;
    window.addEventListener('keydown', this.onWindowKeydown);
    window.addEventListener('pagehide', this.onPageHide);
  }

  override disconnectedCallback(): void {
    this.isConnectedLive = false;
    window.removeEventListener('keydown', this.onWindowKeydown);
    window.removeEventListener('pagehide', this.onPageHide);
    void this.decisionQueue.flushNow();
    if (this.spotlightTimer) {
      clearTimeout(this.spotlightTimer);
      this.spotlightTimer = undefined;
    }
    if (this.harnessPollTimer) {
      clearInterval(this.harnessPollTimer);
      this.harnessPollTimer = undefined;
    }
    if (this.copiedTimer) {
      clearTimeout(this.copiedTimer);
      this.copiedTimer = undefined;
    }
    super.disconnectedCallback();
  }

  protected override willUpdate(changed: PropertyValues<this>): void {
    if (changed.has('holdMs') && this.decisionQueue.size === 0) {
      this.decisionQueue = this.createDecisionQueue();
    }
    if (changed.has('initialDraftId') && this.initialDraftId) {
      const id = this.initialDraftId.trim();
      if (id) {
        this.tab = 'inbox';
        this.stackMode = false;
        if (this.inboxFilter === 'captures') this.inboxFilter = 'all';
        this.selectedDraftId = id;
        this.selectedEventId = undefined;
      }
    }
  }

  protected override updated(changed: PropertyValues<this>): void {
    if (changed.has('pushActive')) {
      if (this.pushActive) {
        this.stopHarnessPolling();
      } else if (this.hasActiveHarnessTriage()) {
        this.startHarnessPolling();
      }
    }
    if (changed.has('transport') && this.transport && this.transport !== this.lastTransport) {
      this.lastTransport = this.transport;
      this.draftDiffInFlight.clear();
      queueMicrotask(() => void this.refresh());
    }
    if (changed.has('initialEventId') && this.initialEventId) {
      this.selectEventById(this.initialEventId);
    }
    if (changed.has('initialDraftId') && this.initialDraftId) {
      const id = this.initialDraftId.trim();
      if (id) void this.ensureDraftDiff(id);
    }
    const changedKeys = changed as Map<PropertyKey, unknown>;
    if (
      !this.stackMode &&
      (changedKeys.has('selectedDraftId') ||
        changedKeys.has('drafts') ||
        changedKeys.has('heldDecisions') ||
        changedKeys.has('inboxFilter'))
    ) {
      const activeDraft = this.selectedDraft;
      if (activeDraft) void this.ensureDraftDiff(activeDraft.draft_id);
    }
  }

  /** Host push hook: refresh inbox/triage state immediately on server push events. */
  notifyPushEvent(event?: {
    kind?: string;
    event_id?: string;
    label_skill?: string;
    instance_page_id?: string | null;
    workspace?: string | null;
  }): void {
    if (!this.transport) return;
    const skill = event?.label_skill ?? '';
    if (skill === 'escurel:run' || skill === 'escurel:triage-helper') {
      if (this.hasActiveHarnessTriage()) {
        void this.pollHarnessStates();
      }
      if (this.tab === 'log') {
        void this.loadEventLog(false).catch((err) => {
          this.errorMessage = err instanceof Error ? err.message : String(err);
        });
      }
      return;
    }
    if (this.loading) {
      this.pendingPushRefresh = true;
      return;
    }
    void this.refresh();
  }

  /** Programmatically focus a specific inbox event (used by VSIX sidebar and MCP Apps). */
  selectEventById(eventId: string): void {
    const id = eventId.trim();
    if (!id) return;
    this.tab = 'inbox';
    this.stackMode = false;
    this.initialEventId = id;
    this.inboxFilter = this.inboxFilter === 'approvals' ? 'all' : this.inboxFilter;
    this.queueFilter = 'all';
    this.selectedDraftId = undefined;
    if (this.visibleInboxEvents.some((ev) => ev.event_id === id)) {
      this.selectEvent(id);
    } else {
      this.selectedEventId = id;
    }
  }

  /** Programmatically focus a specific pending draft inside Inbox. */
  selectDraftById(draftId: string): void {
    const id = draftId.trim();
    if (!id) return;
    this.tab = 'inbox';
    this.stackMode = false;
    this.initialDraftId = id;
    if (this.inboxFilter === 'captures') this.inboxFilter = 'all';
    this.selectedDraftId = id;
    this.selectedEventId = undefined;
    void this.ensureDraftDiff(id);
  }

  /** Surface an external host or tool-result error inside the panel banner. */
  reportError(message: string): void {
    this.errorMessage = message;
  }

  /** Surface a non-intrusive status confirmation inside the panel banner. */
  showNotice(message: string, openPageId?: string): void {
    this.statusMessage = message;
    this.statusOpenPageId = openPageId;
  }

  /** User-facing inbox items (hides workbench-launched `triage_for_event_id` helpers). */
  private get visibleInboxEvents(): EscurelEvent[] {
    return this.inbox.events.filter((ev) => !extractTriageParentId(ev));
  }

  private get visibleDrafts(): Draft[] {
    const heldIds = new Set(this.heldDecisions.map((e) => e.id));
    return this.drafts.filter(
      (d) => !heldIds.has(d.draft_id) && !this.committingDraftIds.has(d.draft_id),
    );
  }

  private get groupedCaptures(): InboxGroup[] {
    return groupInboxEvents(this.visibleInboxEvents);
  }

  private get filteredGroups(): InboxGroup[] {
    const groups = this.groupedCaptures;
    if (this.queueFilter === 'unassigned') {
      return groups.filter((g) => g.events.some((ev) => !ev.instance_page_id));
    }
    if (this.queueFilter === 'assigned') {
      return groups.filter((g) => g.events.every((ev) => Boolean(ev.instance_page_id)));
    }
    return groups;
  }

  private get filteredQueueEvents(): EscurelEvent[] {
    return this.filteredGroups.map((g) => g.events[0]!);
  }

  private get selectedDraft(): Draft | undefined {
    const drafts = this.visibleDrafts;
    if (!drafts.length) return undefined;
    if (this.selectedDraftId) {
      const hit = drafts.find((d) => d.draft_id === this.selectedDraftId);
      if (hit) return hit;
    }
    if (this.inboxFilter === 'approvals') return drafts[0];
    if (this.inboxFilter === 'all' && !this.selectedEventId && this.filteredGroups.length === 0) {
      return drafts[0];
    }
    return undefined;
  }

  private get selectedGroup(): InboxGroup | undefined {
    const groups = this.filteredGroups;
    if (!groups.length) return undefined;
    if (this.selectedEventId) {
      const hit = groups.find((g) => g.eventIds.includes(this.selectedEventId!));
      if (hit) return hit;
    }
    return groups[0];
  }

  private get selectedEvent(): EscurelEvent | undefined {
    return this.selectedGroup?.events[0];
  }

  private get currentStackDraft(): Draft | undefined {
    const visibleMap = new Map(this.visibleDrafts.map((d) => [d.draft_id, d]));
    for (const id of this.stackQueueIds) {
      const d = visibleMap.get(id);
      if (d) return d;
    }
    return undefined;
  }

  private get userSkills(): Skill[] {
    return this.skills.filter((s) => !isSystemSkillId(s.id));
  }

  private get writableSkills(): Skill[] {
    return this.skills.filter(isWritableMarkdownSkill);
  }

  async refresh(): Promise<void> {
    if (!this.transport) return;
    this.loading = true;
    this.errorMessage = '';
    // Explicit refresh invalidates cached candidate searches.
    this.candidatesByEvent = {};
    this.ingestDocByEvent = {};
    try {
      const [rtRes, skillsRes, toolsRes] = await Promise.all([
        this.transport.listRuntimes
          ? this.transport.listRuntimes().catch(() => ({ runtimes: [] }))
          : Promise.resolve({ runtimes: [] }),
        this.transport.listSkills
          ? this.transport.listSkills().catch(() => [] as Skill[])
          : Promise.resolve([] as Skill[]),
        this.transport.listTools
          ? this.transport.listTools().catch(() => [] as string[])
          : Promise.resolve([] as string[]),
        this.loadInbox(false),
        this.tab === 'log' ? this.loadEventLog(false) : Promise.resolve(),
      ]);
      this.runtimes = rtRes.runtimes ?? [];
      this.skills = skillsRes ?? [];
      this.canDismiss = toolsRes.includes('dismiss_event');
      this.canListDrafts =
        Boolean(this.transport.listDrafts) &&
        (toolsRes.length === 0 || toolsRes.includes('list_drafts'));
      if (this.canListDrafts) {
        await this.loadDrafts();
      } else {
        this.drafts = [];
      }
      this.syncSelection();
      this.syncHarnessStatesFromInbox();
      if (this.selectedDraft) {
        void this.ensureDraftDiff(this.selectedDraft.draft_id);
      } else {
        const selected = this.selectedEvent;
        if (selected) {
          this.syncCreateFormForEvent(selected);
          if (!selected.instance_page_id) {
            void this.ensureCandidates(selected);
          } else {
            void this.ensureTitleForPage(selected.instance_page_id);
          }
        }
      }
      void this.prefetchCandidates();
      this.emitCountsChanged();
    } catch (err) {
      this.errorMessage = err instanceof Error ? err.message : String(err);
    } finally {
      this.loading = false;
      if (this.pendingPushRefresh) {
        this.pendingPushRefresh = false;
        queueMicrotask(() => void this.refresh());
      }
    }
  }

  private async loadDrafts(): Promise<void> {
    if (!this.transport?.listDrafts) return;
    try {
      const list = await this.transport.listDrafts();
      const openOnly = (list ?? []).filter((d) => !d.status || d.status === 'open');
      this.drafts = openOnly;
    } catch {
      // Leave existing drafts intact on transient error.
    }
  }

  private async ensureDraftDiff(draftId: string): Promise<void> {
    if (!this.transport?.diffDraft || !draftId) return;
    if (
      this.draftDiffsById[draftId] ||
      this.draftDiffErrorsById[draftId] ||
      this.draftDiffInFlight.has(draftId)
    ) {
      return;
    }
    this.draftDiffInFlight.add(draftId);
    try {
      const diff = await this.transport.diffDraft(draftId);
      this.draftDiffsById = { ...this.draftDiffsById, [draftId]: diff };
    } catch (err) {
      this.draftDiffErrorsById = { ...this.draftDiffErrorsById, [draftId]: errorText(err) };
    } finally {
      this.draftDiffInFlight.delete(draftId);
    }
  }

  private selectDraft(draftId: string): void {
    this.selectedDraftId = draftId;
    this.selectedEventId = undefined;
    this.confirmDismissId = undefined;
    if (this.compactMobile) {
      this.lastMobileRowKey = draftId;
      this.mobileDetailOpen = true;
      this.dispatchEvent(new CustomEvent('escurel-mobile-detail-open', { bubbles: true, composed: true }));
      this.dispatchEvent(new CustomEvent('escurel-mobile-approval-open', { detail: { open: true }, bubbles: true, composed: true }));
    }
    void this.ensureDraftDiff(draftId);
  }

  private setInboxFilter(next: InboxFilter): void {
    this.inboxFilter = next;
    this.confirmDismissId = undefined;
    const drafts = this.visibleDrafts;
    const groups = this.filteredGroups;
    if (next === 'approvals') {
      this.selectedEventId = undefined;
      if (this.selectedDraftId && drafts.some((d) => d.draft_id === this.selectedDraftId)) {
        return;
      }
      if (drafts[0]) {
        this.selectDraft(drafts[0].draft_id);
      } else {
        this.selectedDraftId = undefined;
      }
      return;
    }
    if (next === 'captures') {
      this.selectedDraftId = undefined;
      if (
        this.selectedEventId &&
        groups.some((g) => g.eventIds.includes(this.selectedEventId!))
      ) {
        return;
      }
      const firstEv = groups[0]?.events[0];
      if (firstEv) {
        this.selectEvent(firstEv.event_id);
      } else {
        this.selectedEventId = undefined;
      }
      return;
    }
    if (this.selectedDraftId && drafts.some((d) => d.draft_id === this.selectedDraftId)) {
      return;
    }
    if (this.selectedEventId && groups.some((g) => g.eventIds.includes(this.selectedEventId!))) {
      this.selectedDraftId = undefined;
      return;
    }
    const firstEv = groups[0]?.events[0];
    if (firstEv) {
      this.selectEvent(firstEv.event_id);
    } else if (drafts[0]) {
      this.selectDraft(drafts[0].draft_id);
    } else {
      this.selectedDraftId = undefined;
      this.selectedEventId = undefined;
    }
  }

  private setQueueFilter(next: QueueFilter): void {
    this.queueFilter = next;
    this.confirmDismissId = undefined;
    const groups = this.filteredGroups;
    if (
      this.selectedEventId &&
      groups.some((g) => g.eventIds.includes(this.selectedEventId!))
    ) {
      return;
    }
    if (!this.selectedDraftId) {
      const firstEv = groups[0]?.events[0];
      if (firstEv) {
        this.selectEvent(firstEv.event_id);
      } else {
        this.selectedEventId = undefined;
      }
    }
  }

  private startReviewStack(): void {
    const ids = this.visibleDrafts.map((d) => d.draft_id);
    if (!ids.length) return;
    this.stackQueueIds = ids;
    this.stackSkippedIds = [];
    this.stackTotal = ids.length;
    this.stackMode = true;
    this.tab = 'inbox';
    void this.ensureDraftDiff(ids[0]!);
  }

  private decideDraftWithUndo(
    draft: Draft,
    action: 'approve' | 'discard',
    editedContent?: string,
  ): void {
    if (!this.transport) {
      this.errorMessage = 'No transport connected; cannot decide draft.';
      return;
    }
    if (this.decisionQueue.has(draft.draft_id) || this.committingDraftIds.has(draft.draft_id)) {
      return;
    }
    const prevDrafts = this.visibleDrafts;
    const prevIdx = prevDrafts.findIndex((d) => d.draft_id === draft.draft_id);
    const title = buildApprovalBrief(draft).headline;
    this.errorMessage = '';
    if (this.stackMode) {
      this.stackQueueIds = this.stackQueueIds.filter((id) => id !== draft.draft_id);
      this.stackSkippedIds = this.stackSkippedIds.filter((id) => id !== draft.draft_id);
    }
    this.lastHeldId = draft.draft_id;
    this.decisionQueue.enqueue(
      draft.draft_id,
      { draft, action, ...(editedContent ? { editedContent } : {}), title },
      async () => {
        if (!this.transport) {
          throw new Error('No transport connected; cannot commit draft decision.');
        }
        this.committingDraftIds = new Set([...this.committingDraftIds, draft.draft_id]);
        const res =
          action === 'approve'
            ? await this.transport.promoteDraft(
                draft.draft_id,
                editedContent ? { content: editedContent } : undefined,
              )
            : await this.transport.discardDraft(draft.draft_id);
        if ((res as { ok?: boolean } | undefined)?.ok === false) {
          throw new Error(
            draftDecisionError(
              res,
              `The draft could not be ${action === 'approve' ? 'approved' : 'rejected'}.`,
            ),
          );
        }
      },
    );
    if (this.stackMode) {
      const next = this.currentStackDraft;
      if (next) void this.ensureDraftDiff(next.draft_id);
    } else {
      const remaining = this.visibleDrafts;
      if (remaining.length > 0 && this.inboxFilter !== 'captures') {
        const nextDraft = remaining[Math.min(prevIdx >= 0 ? prevIdx : 0, remaining.length - 1)]!;
        this.selectedDraftId = nextDraft.draft_id;
        this.selectedEventId = undefined;
        void this.ensureDraftDiff(nextDraft.draft_id);
      } else {
        this.syncSelection();
        if (this.compactMobile && remaining.length === 0) {
          this.emitMobileBack();
        }
      }
    }
  }

  private decideDraftInStack(
    draft: Draft,
    action: 'approve' | 'discard',
    editedContent?: string,
  ): void {
    this.decideDraftWithUndo(draft, action, editedContent);
  }

  private skipCurrentStackDraft(): void {
    const current = this.currentStackDraft;
    if (!current) return;
    const rest = this.stackQueueIds.filter((id) => id !== current.draft_id);
    this.stackQueueIds = rest;
    if (!this.stackSkippedIds.includes(current.draft_id)) {
      this.stackSkippedIds = [...this.stackSkippedIds, current.draft_id];
    }
    const next = this.currentStackDraft;
    if (next) void this.ensureDraftDiff(next.draft_id);
  }

  private undoLastDecision(): void {
    const id = this.lastHeldId ?? this.heldDecisions[this.heldDecisions.length - 1]?.id;
    if (!id) return;
    const undone = this.decisionQueue.undo(id);
    if (!undone) return;
    if (this.stackMode) {
      this.stackQueueIds = [id, ...this.stackQueueIds.filter((x) => x !== id)];
    } else {
      this.selectedDraftId = id;
      this.selectedEventId = undefined;
      if (this.inboxFilter === 'captures') this.inboxFilter = 'all';
    }
    void this.ensureDraftDiff(id);
  }

  private syncSelection(): void {
    const drafts = this.visibleDrafts;
    if (this.initialDraftId && drafts.some((d) => d.draft_id === this.initialDraftId)) {
      this.selectedDraftId = this.initialDraftId;
      this.selectedEventId = undefined;
      if (this.inboxFilter === 'captures') this.inboxFilter = 'all';
      return;
    }
    if (this.selectedDraftId && drafts.some((d) => d.draft_id === this.selectedDraftId)) {
      return;
    }
    if (this.inboxFilter === 'approvals' && drafts.length > 0) {
      this.selectedDraftId = drafts[0]!.draft_id;
      this.selectedEventId = undefined;
      return;
    }
    this.selectedDraftId = undefined;
    const visible = this.visibleInboxEvents;
    if (this.initialEventId && visible.some((e) => e.event_id === this.initialEventId)) {
      this.selectedEventId = this.initialEventId;
      return;
    }
    if (this.selectedEventId && visible.some((e) => e.event_id === this.selectedEventId)) {
      return;
    }
    const nextUnassigned = visible.find((e) => !e.instance_page_id);
    this.selectedEventId = nextUnassigned?.event_id ?? visible[0]?.event_id;
    if (!this.selectedEventId && drafts.length > 0 && this.inboxFilter !== 'captures') {
      this.selectedDraftId = drafts[0]!.draft_id;
    }
  }

  private syncHarnessStatesFromInbox(): void {
    let anyActive = false;
    const next = { ...this.harnessTriageByEvent };
    for (const ev of this.inbox.events) {
      const parentId = extractTriageParentId(ev);
      if (!parentId) continue;
      if (!next[parentId]) {
        const manual = ev.provenance?.manual as { mode?: string; harness?: string } | undefined;
        next[parentId] = {
          helperEventId: ev.event_id,
          ...(ev.run_id ? { runId: ev.run_id } : {}),
          mode: manual?.mode === 'run' ? 'run' : 'plan',
          ...(manual?.harness ? { harness: manual.harness } : {}),
          status: ev.status === 'processed' ? 'completed' : 'queued',
          steps: [],
          suggestedCandidates: [],
        };
      }
      if (next[parentId]!.status === 'queued' || next[parentId]!.status === 'running') {
        anyActive = true;
        if (!this.harnessPollStartedAt.has(parentId)) {
          this.harnessPollStartedAt.set(parentId, Date.now());
        }
      }
    }
    this.harnessTriageByEvent = next;
    if (anyActive) {
      this.startHarnessPolling();
      void this.pollHarnessStates();
    }
  }

  private async loadRows(
    list: PagedRows,
    append: boolean,
    fetchPage: (cursor: string | undefined) => Promise<EventsPage>,
  ): Promise<PagedRows> {
    let page = await fetchPage(append ? list.cursor : undefined);
    const rows = new Map((append ? list.events : []).map((e) => [e.event_id, e]));
    const add = (p: EventsPage): void => (p.events ?? []).forEach((e) => rows.set(e.event_id, e));
    add(page);
    while (!append && rows.size < list.events.length && page.has_more && page.next_cursor) {
      page = await fetchPage(page.next_cursor);
      add(page);
    }
    return {
      events: [...rows.values()],
      ...(page.next_cursor ? { cursor: page.next_cursor } : {}),
      hasMore: Boolean(page.has_more && page.next_cursor),
    };
  }

  private emitCountsChanged(): void {
    const groupedUnassignedCount = groupInboxEvents(
      this.visibleInboxEvents.filter((ev) => !ev.instance_page_id),
    ).length;
    const draftCount = this.visibleDrafts.length;
    this.dispatchEvent(
      new CustomEvent<{ inbox: number; drafts: number; captures: number }>('escurel-counts-changed', {
        detail: {
          inbox: groupedUnassignedCount + draftCount,
          drafts: draftCount,
          captures: groupedUnassignedCount,
        },
        bubbles: true,
        composed: true,
      }),
    );
  }

  private async loadInbox(append: boolean): Promise<void> {
    if (!this.transport?.listInbox) return;
    let diagnostics = append ? this.diagnostics : undefined;
    this.inbox = await this.loadRows(this.inbox, append, async (cursor) => {
      const res = await this.transport!.listInbox!({
        include_diagnostics: true,
        limit: 50,
        ...(cursor ? { cursor } : {}),
      });
      if (res.diagnostics) {
        diagnostics = {
          ...res.diagnostics,
          events: { ...diagnostics?.events, ...res.diagnostics.events },
        };
      }
      return res;
    });
    this.diagnostics = diagnostics;
    this.emitCountsChanged();
  }

  private async loadEventLog(append: boolean): Promise<void> {
    if (!this.transport?.listEvents) return;
    const label = this.logLabelFilter.trim() || 'escurel:run';
    const shown = label === this.logLabel ? this.log : { events: [], hasMore: false };
    const next = await this.loadRows(shown, append, (cursor) =>
      this.transport!.listEvents!({
        label_skill: label,
        newest_first: true,
        include_system: true,
        limit: 50,
        ...(cursor ? { cursor } : {}),
      }),
    );
    this.logLabel = label;
    this.log = next;
  }

  private async ensureTitleForPage(pageId: string): Promise<void> {
    if (!pageId || this.resolvedTitlesByPage[pageId] || !this.transport?.expand) return;
    try {
      const expanded = await this.transport.expand(pageId);
      const title = titleFromInstanceOrPath(pageId, expanded.frontmatter, expanded.page?.slug);
      this.resolvedTitlesByPage = {
        ...this.resolvedTitlesByPage,
        [pageId]: { title, skill: expanded.page?.skill ?? pageId.split('/')[2] ?? '' },
      };
    } catch {
      // Fall back to humanized slug.
    }
  }

  private async findCandidatesForEvent(ev: EscurelEvent): Promise<InboxCandidate[]> {
    const transport = this.transport;
    if (!transport) return [];

    const wikilinkPages: Array<{ pageId: string; title: string; skill: string }> = [];
    const wikilinks = extractWikilinks(`${ev.title ?? ''}\n${ev.body ?? ''}`).slice(0, 4);
    if (wikilinks.length && transport.resolve) {
      const resolved = await Promise.all(
        wikilinks.map(async (wl) => {
          try {
            const res = await transport.resolve(`[[${wl}]]`);
            if (!res.exists || !res.page?.page_id) return null;
            return {
              pageId: res.page.page_id,
              title: titleFromInstanceOrPath(res.page.page_id, undefined, res.page.slug),
              skill: res.page.skill,
            };
          } catch {
            return null;
          }
        }),
      );
      for (const item of resolved) {
        if (item) wikilinkPages.push(item);
      }
    }

    let ingestDoc: { pageId: string; title: string; skill: string } | undefined;
    const derivedDocId = extractIngestDocumentPageId(ev);
    if (derivedDocId) {
      let confirmedTitle: string | undefined;
      let confirmedSkill = ev.label_skill || 'document';
      if (transport.expand) {
        try {
          const exp = await transport.expand(derivedDocId);
          confirmedTitle = titleFromInstanceOrPath(derivedDocId, exp.frontmatter, exp.page?.slug);
          confirmedSkill = exp.page?.skill ?? confirmedSkill;
        } catch {
          // Derived doc may not exist if ingest failed.
        }
      }
      if (confirmedTitle) {
        ingestDoc = { pageId: derivedDocId, title: confirmedTitle, skill: confirmedSkill };
        this.ingestDocByEvent = { ...this.ingestDocByEvent, [ev.event_id]: ingestDoc };
        this.resolvedTitlesByPage = {
          ...this.resolvedTitlesByPage,
          [derivedDocId]: { title: confirmedTitle, skill: confirmedSkill },
        };
      }
    }

    let hits: SearchHit[] = [];
    const query = buildEventSearchQuery(ev);
    if (query && transport.search) {
      try {
        const res = await transport.search(query, { k: 8, page_kind: 'instance' });
        hits = res?.hits ?? [];
      } catch {
        hits = [];
      }
    }

    const ranked = rankInboxCandidates(ev, hits, { wikilinkPages, ...(ingestDoc ? { ingestDoc } : {}) });
    const titleUpdates: Record<string, { title: string; skill: string }> = {};
    for (const c of ranked) {
      if (!this.resolvedTitlesByPage[c.pageId]) {
        titleUpdates[c.pageId] = { title: c.title, skill: c.skill };
      }
    }
    if (Object.keys(titleUpdates).length) {
      this.resolvedTitlesByPage = { ...this.resolvedTitlesByPage, ...titleUpdates };
    }
    return ranked;
  }

  private async ensureCandidates(ev: EscurelEvent): Promise<void> {
    if (!this.transport || ev.instance_page_id) return;
    if (this.candidatesByEvent[ev.event_id] !== undefined) return;
    if (this.candidatesLoadingByEvent[ev.event_id]) return;

    const seq = (this.candidateReqSeq.get(ev.event_id) ?? 0) + 1;
    this.candidateReqSeq.set(ev.event_id, seq);
    this.candidatesLoadingByEvent = { ...this.candidatesLoadingByEvent, [ev.event_id]: true };
    try {
      const candidates = await this.findCandidatesForEvent(ev);
      if (this.candidateReqSeq.get(ev.event_id) !== seq) return;
      this.candidatesByEvent = { ...this.candidatesByEvent, [ev.event_id]: candidates };
    } finally {
      if (this.candidateReqSeq.get(ev.event_id) === seq) {
        this.candidatesLoadingByEvent = { ...this.candidatesLoadingByEvent, [ev.event_id]: false };
      }
    }
  }

  private async prefetchCandidates(): Promise<void> {
    const queue = this.visibleInboxEvents
      .filter((ev) => !ev.instance_page_id && this.candidatesByEvent[ev.event_id] === undefined)
      .slice(0, PREFETCH_LIMIT);
    let idx = 0;
    const worker = async () => {
      while (this.isConnectedLive && idx < queue.length) {
        const ev = queue[idx++]!;
        await this.ensureCandidates(ev);
      }
    };
    await Promise.all(Array.from({ length: Math.min(PREFETCH_CONCURRENCY, queue.length) }, () => worker()));
  }

  private selectEvent(eventId: string): void {
    if (this.selectedEventId === eventId && !this.selectedDraftId) {
      if (this.compactMobile && !this.mobileDetailOpen) {
        this.mobileDetailOpen = true;
        this.dispatchEvent(new CustomEvent('escurel-mobile-detail-open', { bubbles: true, composed: true }));
      }
      return;
    }
    this.selectedDraftId = undefined;
    this.selectedEventId = eventId;
    this.confirmDismissId = undefined;
    this.spotlightQuery = '';
    this.spotlightSkill = '';
    this.spotlightResults = [];
    this.spotlightTouched = false;
    if (this.compactMobile) {
      this.lastMobileRowKey = eventId;
      this.mobileDetailOpen = true;
      this.dispatchEvent(new CustomEvent('escurel-mobile-detail-open', { bubbles: true, composed: true }));
      this.dispatchEvent(new CustomEvent('escurel-mobile-approval-open', { detail: { open: false }, bubbles: true, composed: true }));
    }
    this.copiedForEvent = undefined;
    const ev = this.visibleInboxEvents.find((e) => e.event_id === eventId);
    if (ev) {
      this.syncCreateFormForEvent(ev);
      if (!ev.instance_page_id) {
        void this.ensureCandidates(ev);
      } else {
        void this.ensureTitleForPage(ev.instance_page_id);
      }
    }
  }

  private onQueueKey(e: KeyboardEvent): void {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    const list = this.filteredQueueEvents;
    if (!list.length) return;
    const currentIdx = Math.max(0, list.findIndex((ev) => ev.event_id === this.selectedEvent?.event_id));
    const nextIdx =
      e.key === 'ArrowDown' ? Math.min(list.length - 1, currentIdx + 1) : Math.max(0, currentIdx - 1);
    const next = list[nextIdx];
    if (!next) return;
    e.preventDefault();
    this.selectEvent(next.event_id);
    void this.updateComplete.then(() => {
      this.renderRoot
        .querySelector<HTMLElement>(`.inbox-row[data-event-id="${CSS.escape(next.event_id)}"]`)
        ?.focus();
    });
  }

  private syncCreateFormForEvent(ev: EscurelEvent): void {
    if (this.createInitEventId === ev.event_id) return;
    this.createInitEventId = ev.event_id;
    const writable = this.writableSkills;
    const defaultSkill =
      writable.find((s) => s.id === ev.label_skill) ??
      writable.find((s) => s.id === 'note') ??
      writable[0];
    this.createSkillId = defaultSkill?.id ?? '';
    this.createTitle = ev.title?.trim() ?? '';
    this.createNotes = buildEventPreviewExcerpt(ev, 400);
    const initialFields: Record<string, string> = {};
    for (const f of defaultSkill?.fields ?? []) {
      if (f.required && f.kind === 'enum' && f.values?.length) {
        initialFields[f.name] = f.values[0]!;
      }
    }
    this.createFields = initialFields;
  }

  private onCreateSkillChange(skillId: string): void {
    this.createSkillId = skillId;
    const skill = this.writableSkills.find((s) => s.id === skillId);
    const nextFields: Record<string, string> = {};
    for (const f of skill?.fields ?? []) {
      if (f.required && f.kind === 'enum' && f.values?.length) {
        nextFields[f.name] = this.createFields[f.name] || f.values[0]!;
      }
    }
    this.createFields = nextFields;
  }

  private scheduleSpotlightSearch(): void {
    if (this.spotlightTimer) clearTimeout(this.spotlightTimer);
    this.spotlightTouched = true;
    const q = this.spotlightQuery.trim();
    if (!q && !this.spotlightSkill) {
      this.spotlightResults = [];
      this.spotlightLoading = false;
      return;
    }
    this.spotlightTimer = setTimeout(() => {
      void this.runSpotlightSearch();
    }, 200);
  }

  private async runSpotlightSearch(): Promise<void> {
    if (!this.transport) return;
    const seq = ++this.spotlightReqSeq;
    const q = this.spotlightQuery.trim();
    const skill = this.spotlightSkill;
    this.spotlightLoading = true;
    try {
      let rows: SearchRow[] = [];
      if (q && this.transport.search) {
        const res = await this.transport.search(q, {
          k: 10,
          page_kind: 'instance',
          ...(skill ? { skill } : {}),
        });
        rows = (res?.hits ?? [])
          .filter((h) => h.page_kind !== 'skill' && !isSystemSkillId(h.skill))
          .reduce<SearchRow[]>((acc, h) => {
            if (acc.some((r) => r.pageId === h.page_id)) return acc;
            acc.push({
              pageId: h.page_id,
              title: titleFromInstanceOrPath(h.page_id, h.frontmatter_excerpt, h.slug),
              skill: h.skill,
              snippet: (h.snippet ?? '').replace(/\s+/g, ' ').trim(),
            });
            return acc;
          }, []);
      } else if (skill && this.transport.listInstances) {
        const res = await this.transport.listInstances(skill);
        rows = (res?.instances ?? []).slice(0, 20).map((inst) => ({
          pageId: inst.page_id,
          title: titleFromInstanceOrPath(inst.page_id, inst.frontmatter),
          skill: inst.skill || skill,
          snippet:
            typeof inst.frontmatter?.summary === 'string' ? inst.frontmatter.summary.trim() : '',
        }));
      }
      if (seq !== this.spotlightReqSeq) return;
      this.spotlightResults = rows;
    } catch {
      if (seq !== this.spotlightReqSeq) return;
      this.spotlightResults = [];
    } finally {
      if (seq === this.spotlightReqSeq) {
        this.spotlightLoading = false;
      }
    }
  }

  private async guard(work: () => Promise<void>): Promise<void> {
    this.errorMessage = '';
    try {
      await work();
    } catch (err) {
      this.errorMessage = errorText(err);
    }
  }

  private async switchTab(next: 'inbox' | 'log'): Promise<void> {
    this.tab = next;
    if (next === 'log') await this.guard(() => this.loadEventLog(false));
  }

  private onTabKey(event: KeyboardEvent): void {
    const other = this.tab === 'inbox' ? 'log' : 'inbox';
    const to = (
      { ArrowRight: other, ArrowLeft: other, Home: 'inbox', End: 'log' } as Record<
        string,
        'inbox' | 'log' | undefined
      >
    )[event.key];
    if (!to) return;
    event.preventDefault();
    void this.switchTab(to);
    void this.updateComplete.then(() =>
      this.renderRoot.querySelector<HTMLElement>(`#tab-${to}`)?.focus(),
    );
  }

  private async assignTarget(eventId: string, rawTarget: string, labelHint?: string): Promise<void> {
    const target = rawTarget.trim();
    if (!target) {
      this.errorMessage = 'Choose a record before assigning.';
      return;
    }
    if (!this.transport?.assignEvent) {
      this.errorMessage = 'This transport does not support assign_event.';
      return;
    }
    const group = this.groupedCaptures.find((g) => g.eventIds.includes(eventId));
    const eventIds = group ? group.eventIds : [eventId];
    this.assigningId = eventId;
    this.errorMessage = '';
    try {
      const results = await Promise.allSettled(
        eventIds.map((id) => this.transport!.assignEvent!(id, target)),
      );
      const succeeded = results.filter((r) => r.status === 'fulfilled').length;
      const failures = results
        .filter((r): r is PromiseRejectedResult => r.status === 'rejected')
        .map((r) => errorText(r.reason));

      if (succeeded === 0) {
        this.errorMessage = failures[0] || 'Could not assign event.';
        return;
      }

      // Best-effort settle any attached triage helper event so no orphan stays in Inbox.
      for (const id of eventIds) {
        const helper = this.harnessTriageByEvent[id];
        if (helper?.helperEventId) {
          void this.transport.assignEvent(helper.helperEventId, target).catch(() => {});
        }
      }
      this.lastCaptured = undefined;
      const display = labelHint || this.resolveTargetLabel(target);
      if (failures.length > 0) {
        this.errorMessage = `Assigned ${succeeded} of ${eventIds.length}; ${failures.length} failed: ${failures[0]}`;
        this.statusMessage = '';
      } else {
        this.statusMessage =
          eventIds.length > 1
            ? `Assigned ${succeeded} events to ${display}.`
            : `Assigned to ${display}.`;
      }
      this.statusOpenPageId = target;
      const nextDrafts = { ...this.assignDrafts };
      for (const id of eventIds) nextDrafts[id] = '';
      this.assignDrafts = nextDrafts;
      await this.loadInbox(false);
      // Auto-advance to the next unassigned Inbox item.
      const next = this.visibleInboxEvents.find(
        (ev) => !ev.instance_page_id && !eventIds.includes(ev.event_id),
      );
      this.selectedEventId = next?.event_id ?? this.visibleInboxEvents[0]?.event_id;
      if (next) {
        this.syncCreateFormForEvent(next);
        void this.ensureCandidates(next);
      }
    } catch (err) {
      this.errorMessage = err instanceof Error ? err.message : String(err);
    } finally {
      this.assigningId = undefined;
    }
  }

  private async dismissInboxEvent(ev: EscurelEvent): Promise<void> {
    if (!this.transport?.dismissEvent) {
      this.errorMessage = 'This transport does not support dismiss_event.';
      return;
    }
    const group = this.groupedCaptures.find((g) => g.eventIds.includes(ev.event_id));
    const eventIds = group ? group.eventIds : [ev.event_id];
    this.dismissingId = ev.event_id;
    this.errorMessage = '';
    try {
      const results = await Promise.allSettled(
        eventIds.map((id) => this.transport!.dismissEvent!(id)),
      );
      const succeeded = results.filter((r) => r.status === 'fulfilled').length;
      const failures = results
        .filter((r): r is PromiseRejectedResult => r.status === 'rejected')
        .map((r) => errorText(r.reason));

      this.confirmDismissId = undefined;
      if (succeeded === 0) {
        this.errorMessage = failures[0] || 'Could not dismiss event.';
        return;
      }

      for (const id of eventIds) {
        const helper = this.harnessTriageByEvent[id];
        if (helper?.helperEventId) {
          void this.transport.dismissEvent(helper.helperEventId).catch(() => {});
        }
      }
      if (failures.length > 0) {
        this.errorMessage = `Dismissed ${succeeded} of ${eventIds.length}; ${failures.length} failed: ${failures[0]}`;
        this.statusMessage = '';
      } else {
        this.statusMessage =
          eventIds.length > 1
            ? `Dismissed ${succeeded} events from "${ev.title || ev.event_id}".`
            : `Dismissed "${ev.title || ev.event_id}".`;
      }
      this.statusOpenPageId = undefined;
      this.lastCaptured = undefined;
      await this.loadInbox(false);
      const next = this.visibleInboxEvents.find(
        (item) => !item.instance_page_id && !eventIds.includes(item.event_id),
      );
      this.selectedEventId = next?.event_id ?? this.visibleInboxEvents[0]?.event_id;
      if (next) {
        this.syncCreateFormForEvent(next);
        void this.ensureCandidates(next);
      }
    } catch (err) {
      this.errorMessage = err instanceof Error ? err.message : String(err);
      this.confirmDismissId = undefined;
    } finally {
      this.dismissingId = undefined;
    }
  }

  private async createAndAssign(ev: EscurelEvent): Promise<void> {
    if (!this.transport?.updatePage || !this.transport?.assignEvent) {
      this.errorMessage = 'This transport does not support creating and assigning records.';
      return;
    }
    const skill = this.writableSkills.find((s) => s.id === this.createSkillId);
    if (!skill) {
      this.errorMessage = 'Choose a writable skill first.';
      return;
    }
    const title = this.createTitle.trim();
    if (!title) {
      this.errorMessage = 'Enter a title for the new record.';
      return;
    }
    this.creating = true;
    this.errorMessage = '';
    try {
      const linkedDocPageId = this.ingestDocByEvent[ev.event_id]?.pageId;
      const draft = buildNewRecordDraft(skill, {
        title,
        summary: this.createNotes,
        fieldValues: this.createFields,
        event: ev,
        ...(linkedDocPageId ? { linkedDocPageId } : {}),
      });
      await this.transport.updatePage(draft.pageId, draft.content, '');
      this.resolvedTitlesByPage = {
        ...this.resolvedTitlesByPage,
        [draft.pageId]: { title, skill: skill.id },
      };
      this.candidatesByEvent = {};
      await this.assignTarget(ev.event_id, draft.pageId, title);
    } catch (err) {
      this.errorMessage = err instanceof Error ? err.message : String(err);
    } finally {
      this.creating = false;
    }
  }

  private async askHarnessToTriage(ev: EscurelEvent): Promise<void> {
    if (!this.transport?.captureEvent) {
      this.errorMessage = 'This transport does not support capture_event.';
      return;
    }
    const skillId =
      this.skills.find((s) => s.id === ev.label_skill && !isSystemSkillId(s.id))?.id ||
      this.userSkills[0]?.id ||
      ev.label_skill;
    if (!skillId) {
      this.errorMessage = 'No skill available to run a triage harness.';
      return;
    }
    this.harnessStartingFor = ev.event_id;
    this.errorMessage = '';
    try {
      const skillObj = this.skills.find((s) => s.id === skillId);
      const route = evaluateRunRoute(skillObj, this.triageTargetSelection, this.runtimes);
      if (route.ctaMode === 'disabled') {
        this.errorMessage = route.detail || route.summary;
        return;
      }
      const linkedDocPageId = this.ingestDocByEvent[ev.event_id]?.pageId;
      const req = buildTriageCaptureRequest(ev, {
        skillId,
        mode: this.harnessMode,
        ...(this.triageTargetSelection.harness ? { harness: this.triageTargetSelection.harness } : {}),
        ...(this.triageTargetSelection.model ? { model: this.triageTargetSelection.model } : {}),
        ...(this.triageTargetSelection.thinking ? { thinking: this.triageTargetSelection.thinking } : {}),
        ...(this.triageTargetSelection.runnerId ? { runnerId: this.triageTargetSelection.runnerId } : {}),
        ...(route.pinnedRunnerLabel ? { runnerLabel: route.pinnedRunnerLabel } : {}),
        ...(linkedDocPageId ? { linkedDocPageId } : {}),
      });
      const res = await this.transport.captureEvent(req);
      const state: HarnessTriageState = {
        helperEventId: res.event_id,
        ...(res.run_id ? { runId: res.run_id } : {}),
        mode: this.harnessMode,
        ...(this.triageTargetSelection.harness ? { harness: this.triageTargetSelection.harness } : {}),
        status: 'queued',
        steps: [],
        suggestedCandidates: [],
      };
      this.harnessTriageByEvent = { ...this.harnessTriageByEvent, [ev.event_id]: state };
      this.harnessPollStartedAt.set(ev.event_id, Date.now());
      this.startHarnessPolling();
      void this.pollHarnessStates();
      this.dispatchEvent(
        new CustomEvent('escurel-run-triggered', {
          bubbles: true,
          composed: true,
          detail: { source: 'inbox-triage', eventId: res.event_id, runId: res.run_id },
        }),
      );
    } catch (err) {
      this.errorMessage = err instanceof Error ? err.message : String(err);
    } finally {
      this.harnessStartingFor = undefined;
    }
  }

  private stopHarnessPolling(): void {
    if (this.harnessPollTimer) {
      clearInterval(this.harnessPollTimer);
      this.harnessPollTimer = undefined;
    }
  }

  private hasActiveHarnessTriage(): boolean {
    return Object.values(this.harnessTriageByEvent).some(
      (st) => st.status === 'queued' || st.status === 'running',
    );
  }

  private startHarnessPolling(): void {
    if (this.pushActive) {
      this.stopHarnessPolling();
      return;
    }
    if (this.harnessPollTimer || !this.isConnectedLive) return;
    this.harnessPollTimer = setInterval(() => {
      if (this.pushActive) {
        this.stopHarnessPolling();
        return;
      }
      void this.pollHarnessStates();
    }, HARNESS_POLL_MS);
  }

  private async pollHarnessStates(): Promise<void> {
    if (!this.transport?.listEvents || !this.isConnectedLive) return;
    const entries = Object.entries(this.harnessTriageByEvent).filter(
      ([, st]) => st.status === 'queued' || st.status === 'running',
    );
    if (!entries.length) {
      if (this.harnessPollTimer) {
        clearInterval(this.harnessPollTimer);
        this.harnessPollTimer = undefined;
      }
      return;
    }

    const now = Date.now();
    const updated = { ...this.harnessTriageByEvent };
    let changed = false;

    for (const [parentEventId, st] of entries) {
      const started = this.harnessPollStartedAt.get(parentEventId) ?? now;
      if (now - started > HARNESS_POLL_MAX_MS) continue;
      try {
        const res = await this.transport.listEvents({
          root_event_id: st.helperEventId,
          include_system: true,
          limit: 50,
        });
        const parsed = parseHarnessTriageEvents(st.helperEventId, res.events ?? [], {
          mode: st.mode,
          ...(st.harness ? { harness: st.harness } : {}),
          ...(st.runId ? { runId: st.runId } : {}),
        });
        // Resolve any wikilinks returned by the harness into concrete page_ids.
        for (const cand of parsed.suggestedCandidates) {
          if (!cand.pageId && cand.wikilink && this.transport.resolve) {
            try {
              const r = await this.transport.resolve(`[[${cand.wikilink}]]`);
              if (r.exists && r.page?.page_id) {
                cand.pageId = r.page.page_id;
                this.resolvedTitlesByPage = {
                  ...this.resolvedTitlesByPage,
                  [r.page.page_id]: {
                    title: titleFromInstanceOrPath(r.page.page_id, undefined, r.page.slug),
                    skill: r.page.skill,
                  },
                };
              }
            } catch {
              // Keep raw wikilink if unresolvable.
            }
          }
        }
        updated[parentEventId] = parsed;
        changed = true;
      } catch {
        // Keep polling transiently until cap.
      }
    }

    if (changed) {
      this.harnessTriageByEvent = updated;
    }
    const stillActive = Object.values(updated).some(
      (st) =>
        (st.status === 'queued' || st.status === 'running') &&
        now - (this.harnessPollStartedAt.get(st.helperEventId) ?? now) <= HARNESS_POLL_MAX_MS,
    );
    if (!stillActive && this.harnessPollTimer) {
      clearInterval(this.harnessPollTimer);
      this.harnessPollTimer = undefined;
    }
  }

  private async copyTriagePrompt(ev: EscurelEvent): Promise<void> {
    const linkedDocPageId = this.ingestDocByEvent[ev.event_id]?.pageId;
    const prompt = buildTriageClipboardPrompt(ev, linkedDocPageId);
    try {
      await navigator.clipboard.writeText(prompt);
    } catch {
      // Clipboard API may be unavailable in headless tests; still confirm state.
    }
    this.copiedForEvent = ev.event_id;
    if (this.copiedTimer) clearTimeout(this.copiedTimer);
    this.copiedTimer = setTimeout(() => {
      if (this.copiedForEvent === ev.event_id) this.copiedForEvent = undefined;
    }, 2500);
  }

  private emitOpenPage(pageId: string): void {
    if (this.inlinePreview && this.transport?.expand) {
      void this.openInlinePreview(pageId);
      return;
    }
    this.dispatchEvent(
      new CustomEvent<{ pageId: string }>('escurel-open-page', {
        detail: { pageId },
        bubbles: true,
        composed: true,
      }),
    );
  }

  private async openInlinePreview(pageId: string): Promise<void> {
    if (!this.transport?.expand) return;
    this.previewOpen = true;
    this.previewLoading = true;
    this.previewError = '';
    this.previewPage = {
      pageId,
      title: this.resolveTargetLabel(pageId),
      skill: pageId.split('/')[2] || 'record',
      body: '',
    };
    try {
      const exp = await this.transport.expand(pageId);
      const fm = exp.frontmatter ?? {};
      const title = titleFromInstanceOrPath(pageId, fm, exp.page?.slug);
      const skill = exp.page?.skill ?? (pageId.split('/')[2] || 'record');
      const summary = typeof fm.summary === 'string' && fm.summary.trim() ? fm.summary.trim() : undefined;
      const body = (exp.body ?? '').replace(/^---\r?\n[\s\S]*?\r?\n---\r?\n?/, '').trim();
      this.previewPage = { pageId, title, skill, ...(summary ? { summary } : {}), body };
    } catch (err) {
      this.previewError = err instanceof Error ? err.message : String(err);
    } finally {
      this.previewLoading = false;
    }
  }

  private renderInlinePreview() {
    if (!this.previewOpen) return nothing;
    const p = this.previewPage;
    const selected = this.selectedEvent;
    const canAssign = Boolean(
      selected && !selected.instance_page_id && p?.pageId && !this.previewLoading && !this.previewError,
    );
    return html`
      <div
        class="inline-preview-backdrop"
        role="dialog"
        aria-modal="true"
        aria-label=${p?.title || 'Record preview'}
        @click=${(e: Event) => {
          if (e.target === e.currentTarget) this.previewOpen = false;
        }}
      >
        <div class="inline-preview-card" data-inline-preview=${p?.pageId ?? ''}>
          <div class="inline-preview-head">
            <div class="candidate-title-group">
              <span class="candidate-title">${p?.title || 'Loading…'}</span>
              ${p?.skill ? html`<span class="skill-pill">${this.humanizeSkillLabel(p.skill)}</span>` : nothing}
            </div>
            <div class="candidate-actions">
              ${canAssign
                ? html`<button
                    type="button"
                    class="primary"
                    data-action="assign-inline-preview"
                    ?disabled=${this.assigningId === selected!.event_id}
                    @click=${() => {
                      const targetId = p!.pageId;
                      const title = p!.title;
                      this.previewOpen = false;
                      void this.assignTarget(selected!.event_id, targetId, title);
                    }}
                  >
                    Assign
                  </button>`
                : nothing}
              <button
                type="button"
                data-action="close-inline-preview"
                @click=${() => {
                  this.previewOpen = false;
                }}
              >
                ← Back
              </button>
            </div>
          </div>
          <div class="inline-preview-body">
            ${this.previewLoading
              ? html`<div class="loading-card">Loading record…</div>`
              : this.previewError
                ? html`<div class="banner error">${this.previewError}</div>`
                : html`
                    ${p?.summary ? html`<p class="event-body"><strong>${p.summary}</strong></p>` : nothing}
                    ${p?.body
                      ? html`<pre class="inline-preview-pre">${p.body.slice(0, 4000)}</pre>`
                      : html`<p class="helper-note">No body text on this record.</p>`}
                    <span class="row-meta">${p?.pageId}</span>
                  `}
          </div>
        </div>
      </div>
    `;
  }

  private emitOpenRun(detail: OpenRunEventDetail): void {
    this.dispatchEvent(
      new CustomEvent<OpenRunEventDetail>('escurel-open-run', {
        detail,
        bubbles: true,
        composed: true,
      }),
    );
  }

  private emitStartRunner(): void {
    this.dispatchEvent(new CustomEvent('escurel-start-runner', { bubbles: true, composed: true }));
  }

  private diagTone(state: string): string {
    if (state === 'eligible' || state === 'ready' || state === 'processed') return 'ok';
    if (state === 'claimed') return 'accent';
    if (
      state === 'incomplete' ||
      state === 'unavailable' ||
      state === 'awaiting_assignment' ||
      state === 'queued'
    ) {
      return 'warn';
    }
    if (
      state === 'requirements_unmet' ||
      state === 'rejected' ||
      state === 'error' ||
      state === 'dead_letter'
    ) {
      return 'bad';
    }
    return 'accent';
  }

  private humanizeSkillLabel(raw: string): string {
    return raw.replace(/[_-]+/g, ' ').replace(/\b\w/g, (c) => c.toUpperCase());
  }

  private async triggerAssignedEvent(ev: EscurelEvent, mode: 'run' | 'plan'): Promise<void> {
    if (!this.transport?.captureEvent) {
      this.errorMessage = 'This transport does not support triggering runs.';
      return;
    }
    const skill = (ev.label_skill ?? '').trim();
    if (!skill || skill.startsWith('escurel:')) {
      this.errorMessage = 'This event does not have a runnable skill.';
      return;
    }
    const key = `${ev.event_id}:${mode}`;
    if (this.triggeringEventKey) return;
    const skillObj = this.skills.find((s) => s.id === skill);
    const route = evaluateRunRoute(skillObj, this.assignedTargetSelection, this.runtimes);
    if (route.ctaMode === 'disabled') {
      this.errorMessage = route.detail || route.summary;
      return;
    }
    this.triggeringEventKey = key;
    this.errorMessage = '';
    try {
      const payload = buildManualTriggerEvent({
        skill,
        ...(ev.instance_page_id ? { pageId: ev.instance_page_id } : {}),
        mode,
        ...(this.assignedTargetSelection.harness ? { harness: this.assignedTargetSelection.harness } : {}),
        ...(this.assignedTargetSelection.model ? { model: this.assignedTargetSelection.model } : {}),
        ...(this.assignedTargetSelection.thinking ? { thinking: this.assignedTargetSelection.thinking } : {}),
        ...(this.assignedTargetSelection.runnerId ? { runnerId: this.assignedTargetSelection.runnerId } : {}),
        ...(route.pinnedRunnerLabel ? { runnerLabel: route.pinnedRunnerLabel } : {}),
        title: ev.title?.trim() || `${this.humanizeSkillLabel(skill)}`,
        body: ev.body?.trim() || `Triggered from inbox event ${ev.event_id}.`,
        extraProvenance: { triggered_from_event_id: ev.event_id },
      });
      const res = await this.transport.captureEvent(payload);
      this.triggeredRunByEvent = {
        ...this.triggeredRunByEvent,
        [ev.event_id]: {
          eventId: res.event_id,
          ...(res.run_id ? { runId: res.run_id } : {}),
          mode,
        },
      };
      this.lastCaptured = { eventId: res.event_id, ...(res.run_id ? { runId: res.run_id } : {}) };
      this.statusMessage = `${mode === 'plan' ? 'Plan' : 'Run'} queued (${res.event_id}).`;
      this.dispatchEvent(
        new CustomEvent('escurel-run-triggered', {
          bubbles: true,
          composed: true,
          detail: { source: 'inbox-assigned', eventId: res.event_id, runId: res.run_id },
        }),
      );
      this.statusOpenPageId = ev.instance_page_id ?? undefined;
      this.emitCountsChanged();
      await this.loadInbox(false);
    } catch (err) {
      this.errorMessage = err instanceof Error ? err.message : String(err);
    } finally {
      this.triggeringEventKey = '';
    }
  }

  private humanizeStatus(
    ev: EscurelEvent,
    diag: { state: string; reason?: string } | undefined,
    opts?: { hasSuggestedCandidate?: boolean },
  ): { label: string; tone: string; hint?: string } {
    const state = diag?.state ?? '';
    if (ev.status === 'processed' || state === 'processed') {
      return { label: 'Processed', tone: 'ok' };
    }
    if (state === 'claimed') {
      return { label: 'Agent working', tone: 'accent', hint: 'Agent working on this now…' };
    }
    if (state === 'recovering') {
      return {
        label: 'Recovering',
        tone: 'warn',
        hint:
          diag?.reason ||
          'Server recently restarted; waiting for the claim recovery window before picking up pre-restart events.',
      };
    }
    if (state === 'dead_letter' || state === 'error' || state === 'rejected') {
      return { label: 'Failed', tone: 'bad', ...(diag?.reason ? { hint: diag.reason } : {}) };
    }
    // Unassigned events always surface clean triage wording rather than backend admission jargon.
    if (!ev.instance_page_id && !ev.run_id) {
      if (opts?.hasSuggestedCandidate) {
        return { label: 'Match suggested', tone: 'teal' };
      }
      return { label: this.compactMobile ? 'Unsorted' : 'Needs assignment', tone: 'warn' };
    }
    if (state === 'eligible' || state === 'ready') {
      return { label: 'Ready', tone: 'ok' };
    }
    if (state === 'incomplete') {
      return { label: 'Incomplete', tone: 'warn', hint: 'Waiting for an eligible runner.' };
    }
    if (state === 'requirements_unmet' || state === 'unavailable') {
      return {
        label: 'Paused',
        tone: 'warn',
        hint: this.compactMobile
          ? 'Paused — waiting for runner.'
          : 'Paused — start the local runner to process this item.',
      };
    }
    return {
      label: ev.status === 'inbox' ? 'Waiting' : ev.status,
      tone: this.diagTone(state || ev.status),
    };
  }

  private resolveTargetLabel(pageId: string): string {
    const known = this.resolvedTitlesByPage[pageId];
    if (known) return known.title;
    return titleFromInstanceOrPath(pageId);
  }

  private async openWikilink(raw: string): Promise<void> {
    if (this.transport?.resolve) {
      try {
        const res = await this.transport.resolve(raw);
        const pageId = res?.page?.page_id;
        if (pageId) {
          this.emitOpenPage(pageId);
          return;
        }
      } catch {
        // Fall through to host event.
      }
    }
    this.dispatchEvent(
      new CustomEvent<string>('escurel-wikilink', {
        detail: raw,
        bubbles: true,
        composed: true,
      }),
    );
  }

  private renderHarnessCard(ev: EscurelEvent) {
    const st = this.harnessTriageByEvent[ev.event_id];
    if (!st) return nothing;
    const isBusy = st.status === 'queued' || st.status === 'running';
    const isFailed = st.status === 'failed';
    const needsAuth = isFailed && /not logged in|\/login/i.test(st.summary ?? '');
    return html`
      <section
        class=${`harness-card ${isFailed ? 'failed' : ''}`}
        data-harness-triage=${ev.event_id}
      >
        <div class="candidate-head">
          <span class="section-label">
            ${isBusy
              ? this.compactMobile ? 'Assistant working…' : 'Harness triaging…'
              : isFailed
                ? 'Harness triage failed'
                : 'Harness recommendation'}
          </span>
          <div class="candidate-actions">
            ${st.harness ? html`<span class="skill-pill">${st.harness}</span>` : nothing}
            <button
              type="button"
              class="ghost"
              data-open-run=${st.runId ?? st.helperEventId}
              @click=${() =>
                this.emitOpenRun({
                  eventId: st.helperEventId,
                  ...(st.runId ? { runId: st.runId } : {}),
                })}
            >
              Open run →
            </button>
          </div>
        </div>
        ${isFailed
          ? html`
              ${st.summary ? html`<p class="harness-error-msg">${st.summary}</p>` : nothing}
              ${needsAuth
                ? html`<p class="helper-note">
                    Authenticate this harness CLI (for example, run <code>claude /login</code> in your terminal) or choose another harness below.
                  </p>`
                : nothing}
            `
          : st.summary
            ? html`<div
                class="harness-summary markdown-body"
                @escurel-wikilink=${(e: CustomEvent<string>) => void this.openWikilink(e.detail)}
              >
                ${renderMarkdown(st.summary)}
              </div>`
            : nothing}
        ${st.steps.length
          ? html`<ul class="harness-steps">
              ${st.steps.map((step) => html`<li>${step}</li>`)}
            </ul>`
          : isBusy
            ? html`<p class="helper-note">Searching your knowledge base and preparing suggestions…</p>`
            : nothing}
        ${st.suggestedCandidates.some((c) => c.pageId)
          ? html`<div class="other-matches">
              ${st.suggestedCandidates
                .filter((c): c is { pageId: string; wikilink?: string; rationale?: string } => Boolean(c.pageId))
                .map(
                  (c) => html`
                    <div class="match-row">
                      <div class="match-row-main">
                        <div class="match-row-title">
                          <span class="match-row-name">${this.resolveTargetLabel(c.pageId)}</span>
                          <span class="skill-pill">${this.humanizeSkillLabel(c.pageId.split('/')[2] || 'record')}</span>
                        </div>
                        ${c.rationale ? html`<span class="match-row-snippet">${c.rationale}</span>` : nothing}
                      </div>
                      <div class="match-row-actions">
                        <button
                          type="button"
                          class="ghost"
                          @click=${() => this.emitOpenPage(c.pageId)}
                        >
                          Preview
                        </button>
                        <button
                          type="button"
                          class="primary"
                          data-assign-harness-btn=${c.pageId}
                          ?disabled=${this.assigningId === ev.event_id}
                          @click=${() => void this.assignTarget(ev.event_id, c.pageId)}
                        >
                          Assign
                        </button>
                      </div>
                    </div>
                  `,
                )}
            </div>`
          : nothing}
      </section>
    `;
  }

  private renderAssignmentAssistant(ev: EscurelEvent, hasCandidates: boolean) {
    const summary = summarizeOnlineRuntimes(this.runtimes);
    const hasOnline = summary.onlineCount > 0;
    const expanded = this.assistExpandedByEvent[ev.event_id] ?? !hasCandidates;
    const directPath = this.spotlightQuery.trim();
    const looksLikePath = directPath.startsWith('markdown/') || directPath.startsWith('instances/');

    if (!expanded) {
      return html`
        <button
          type="button"
          class="assist-toggle"
          data-action="toggle-assist"
          @click=${() => {
            this.assistExpandedByEvent = { ...this.assistExpandedByEvent, [ev.event_id]: true };
          }}
        >
          ${this.compactMobile
            ? 'Find another note, ask the assistant, or create new'
            : 'Find another record, ask a harness, or create new'}
        </button>
      `;
    }

    const activeCreateSkill = this.writableSkills.find((s) => s.id === this.createSkillId);
    const extraRequiredFields = (activeCreateSkill?.fields ?? []).filter(
      (f) => f.required && f.name !== 'title' && f.name !== 'name' && f.name !== 'at',
    );

    return html`
      <section class="assist-box" data-assist-panel=${ev.event_id}>
        ${!hasCandidates
          ? html`<p class="empty-match-lead">
              ${this.compactMobile
                ? html`<strong>No matching note yet</strong> — search your notes, ask an assistant, or create a new note.`
                : html`<strong>No strong match found yet</strong> — search your knowledge base, ask an agent harness, or create a new record.`}
            </p>`
          : html`<div class="candidate-head">
              <span class="section-label">Assignment assistant</span>
              <button
                type="button"
                class="ghost"
                @click=${() => {
                  this.assistExpandedByEvent = { ...this.assistExpandedByEvent, [ev.event_id]: false };
                }}
              >
                Hide
              </button>
            </div>`}

        <div class="segmented" role="group" aria-label="Assignment options">
          <button
            type="button"
            class="seg-btn"
            data-assist-mode="search"
            aria-pressed=${this.assistMode === 'search' ? 'true' : 'false'}
            @click=${() => {
              this.assistMode = 'search';
            }}
          >
            Search
          </button>
          <button
            type="button"
            class="seg-btn"
            data-assist-mode="harness"
            aria-pressed=${this.assistMode === 'harness' ? 'true' : 'false'}
            @click=${() => {
              this.assistMode = 'harness';
            }}
          >
            ${this.compactMobile ? 'Ask assistant' : 'Ask Harness'}
          </button>
          <button
            type="button"
            class="seg-btn"
            data-assist-mode="create"
            aria-pressed=${this.assistMode === 'create' ? 'true' : 'false'}
            @click=${() => {
              this.assistMode = 'create';
              this.syncCreateFormForEvent(ev);
            }}
          >
            ${this.compactMobile ? 'New note' : 'Create New'}
          </button>
        </div>

        ${this.assistMode === 'search'
          ? html`
              <input
                type="text"
                class="spotlight-input"
                aria-label=${this.compactMobile ? 'Search notes' : 'Search records semantically or by keyword'}
                data-spotlight-search=${ev.event_id}
                placeholder=${this.compactMobile ? 'Search notes…' : 'Search records semantically or by keyword…'}
                .value=${this.spotlightQuery}
                @input=${(e: Event) => {
                  this.spotlightQuery = (e.target as HTMLInputElement).value;
                  this.scheduleSpotlightSearch();
                }}
              />
              ${this.userSkills.length
                ? html`<div class="pill-row" role="group" aria-label="Filter search by skill">
                    <button
                      type="button"
                      class="filter-chip"
                      aria-pressed=${this.spotlightSkill === '' ? 'true' : 'false'}
                      @click=${() => {
                        this.spotlightSkill = '';
                        this.spotlightTouched = Boolean(this.spotlightQuery.trim());
                        void this.runSpotlightSearch();
                      }}
                    >
                      All
                    </button>
                    ${this.userSkills.slice(0, 8).map(
                      (s) => html`
                        <button
                          type="button"
                          class="filter-chip"
                          data-skill-filter=${s.id}
                          aria-pressed=${this.spotlightSkill === s.id ? 'true' : 'false'}
                          @click=${() => {
                            this.spotlightSkill = s.id;
                            this.spotlightTouched = true;
                            void this.runSpotlightSearch();
                          }}
                        >
                          ${s.title || this.humanizeSkillLabel(s.id)}
                        </button>
                      `,
                    )}
                  </div>`
                : nothing}
              ${this.spotlightLoading
                ? html`<div class="loading-card">Searching records…</div>`
                : this.spotlightResults.length || looksLikePath
                  ? html`<div class="other-matches">
                      ${looksLikePath
                        ? html`
                            <div class="match-row">
                              <div class="match-row-main">
                                <div class="match-row-title">
                                  <span class="match-row-name">${directPath}</span>
                                  <span class="skill-pill">Direct path</span>
                                </div>
                              </div>
                              <div class="match-row-actions">
                                <button
                                  type="button"
                                  class="primary"
                                  data-assign-direct-btn=${ev.event_id}
                                  ?disabled=${this.assigningId === ev.event_id}
                                  @click=${() => void this.assignTarget(ev.event_id, directPath)}
                                >
                                  Assign
                                </button>
                              </div>
                            </div>
                          `
                        : nothing}
                      ${this.spotlightResults.map(
                        (r) => html`
                          <div class="match-row" data-search-hit=${r.pageId}>
                            <div class="match-row-main">
                              <div class="match-row-title">
                                <span class="match-row-name" title=${r.title}>${r.title}</span>
                                <span class="skill-pill">${this.humanizeSkillLabel(r.skill)}</span>
                              </div>
                              ${r.snippet
                                ? html`<span class="match-row-snippet">${r.snippet}</span>`
                                : nothing}
                            </div>
                            <div class="match-row-actions">
                              <button
                                type="button"
                                class="ghost"
                                @click=${() => this.emitOpenPage(r.pageId)}
                              >
                                Preview
                              </button>
                              <button
                                type="button"
                                data-assign-search-btn=${r.pageId}
                                ?disabled=${this.assigningId === ev.event_id}
                                @click=${() => void this.assignTarget(ev.event_id, r.pageId, r.title)}
                              >
                                Assign
                              </button>
                            </div>
                          </div>
                        `,
                      )}
                    </div>`
                  : this.spotlightTouched
                    ? html`<p class="helper-note">${this.compactMobile
                      ? 'No matching notes found. Try another term, pick a skill above, or switch to New note.'
                      : 'No matching records found. Try another term, pick a skill above, or switch to Create New.'}</p>`
                    : html`<p class="helper-note">Type a topic or click a skill pill to browse existing records.</p>`}
            `
          : nothing}

        ${this.assistMode === 'harness'
          ? (() => {
              const triageSkillId =
                this.skills.find((s) => s.id === ev.label_skill && !isSystemSkillId(s.id))?.id ||
                this.userSkills[0]?.id ||
                ev.label_skill;
              const triageSkillObj = this.skills.find((s) => s.id === triageSkillId);
              const route = evaluateRunRoute(triageSkillObj, this.triageTargetSelection, this.runtimes);
              return html`
                <p class="helper-note">
                  ${this.compactMobile
                    ? 'Ask the assistant to search your notes and suggest the best match.'
                    : 'Ask a runner harness to search your knowledge base and suggest or assign the best record.'}
                </p>
                <div class="segmented" role="group" aria-label="Triage mode">
                  <button
                    type="button"
                    class="seg-btn"
                    data-triage-mode="plan"
                    aria-pressed=${this.harnessMode === 'plan' ? 'true' : 'false'}
                    @click=${() => {
                      this.harnessMode = 'plan';
                    }}
                  >
                    Suggest first
                  </button>
                  <button
                    type="button"
                    class="seg-btn"
                    data-triage-mode="run"
                    aria-pressed=${this.harnessMode === 'run' ? 'true' : 'false'}
                    @click=${() => {
                      this.harnessMode = 'run';
                    }}
                  >
                    Auto-assign
                  </button>
                </div>
                <escurel-run-target
                  .skill=${triageSkillObj}
                  .runtimes=${this.runtimes}
                  .selection=${this.triageTargetSelection}
                  .hideStartRunner=${this.compactMobile}
                  @escurel-target-change=${(e: CustomEvent<RunTargetChangeDetail>) => {
                    this.triageTargetSelection = e.detail.selection;
                  }}
                ></escurel-run-target>
                <div class="drawer-actions">
                  <button
                    type="button"
                    class=${route.ctaMode === 'queue' ? '' : 'primary'}
                    data-ask-harness-btn=${ev.event_id}
                    ?disabled=${this.harnessStartingFor === ev.event_id || route.ctaMode === 'disabled'}
                    @click=${() => void this.askHarnessToTriage(ev)}
                  >
                    ${this.harnessStartingFor === ev.event_id
                      ? html`<span class="escurel-spinner" aria-hidden="true"></span>Starting…`
                      : route.ctaMode === 'queue'
                        ? this.compactMobile ? 'Queue task' : 'Queue Triage'
                        : this.compactMobile
                          ? 'Ask assistant'
                          : 'Ask Harness'}
                  </button>
                  <button
                    type="button"
                    data-copy-prompt-btn=${ev.event_id}
                    @click=${() => void this.copyTriagePrompt(ev)}
                  >
                    ${this.copiedForEvent === ev.event_id ? 'Copied' : 'Copy Prompt'}
                  </button>
                </div>
              `;
            })()
          : nothing}

        ${this.assistMode === 'create'
          ? this.writableSkills.length
            ? html`
                <div class="create-grid">
                  <div class="field">
                    <label for="create-skill">Skill</label>
                    <select
                      id="create-skill"
                      .value=${this.createSkillId}
                      @change=${(e: Event) => {
                        this.onCreateSkillChange((e.target as HTMLSelectElement).value);
                      }}
                    >
                      ${this.writableSkills.map(
                        (s) => html`<option value=${s.id}>${s.title || this.humanizeSkillLabel(s.id)}</option>`,
                      )}
                    </select>
                  </div>
                  <div class="field">
                    <label for="create-title">Title</label>
                    <input
                      id="create-title"
                      type="text"
                      data-create-title=${ev.event_id}
                      .value=${this.createTitle}
                      @input=${(e: Event) => {
                        this.createTitle = (e.target as HTMLInputElement).value;
                      }}
                    />
                  </div>
                  ${extraRequiredFields.map((f) =>
                    f.kind === 'enum' && f.values?.length
                      ? html`
                          <div class="field">
                            <label for=${`create-field-${f.name}`}>${f.label || this.humanizeSkillLabel(f.name)}</label>
                            <select
                              id=${`create-field-${f.name}`}
                              .value=${this.createFields[f.name] ?? f.values[0]!}
                              @change=${(e: Event) => {
                                this.createFields = {
                                  ...this.createFields,
                                  [f.name]: (e.target as HTMLSelectElement).value,
                                };
                              }}
                            >
                              ${f.values.map((v) => html`<option value=${v}>${v}</option>`)}
                            </select>
                          </div>
                        `
                      : html`
                          <div class="field">
                            <label for=${`create-field-${f.name}`}>${f.label || this.humanizeSkillLabel(f.name)}</label>
                            <input
                              id=${`create-field-${f.name}`}
                              type="text"
                              .value=${this.createFields[f.name] ?? ''}
                              @input=${(e: Event) => {
                                this.createFields = {
                                  ...this.createFields,
                                  [f.name]: (e.target as HTMLInputElement).value,
                                };
                              }}
                            />
                          </div>
                        `,
                  )}
                  <div class="field full-row">
                    <label for="create-notes">Notes (optional)</label>
                    <textarea
                      id="create-notes"
                      .value=${this.createNotes}
                      @input=${(e: Event) => {
                        this.createNotes = (e.target as HTMLTextAreaElement).value;
                      }}
                    ></textarea>
                  </div>
                </div>
                <div class="drawer-actions">
                  <button
                    type="button"
                    class="primary"
                    data-create-assign-btn=${ev.event_id}
                    ?disabled=${this.creating || this.assigningId === ev.event_id}
                    @click=${() => void this.createAndAssign(ev)}
                  >
                    ${this.creating
                      ? html`<span class="escurel-spinner" aria-hidden="true"></span>Creating…`
                      : 'Create & Assign'}
                  </button>
                </div>
              `
            : html`<p class="helper-note">No writable markdown skills are available in this knowledge base.</p>`
          : nothing}
      </section>
    `;
  }

  private renderDetailPane(ev: EscurelEvent, group?: InboxGroup) {
    const diag = this.diagnostics?.events?.[ev.event_id];
    const candidates = this.candidatesByEvent[ev.event_id];
    const loadingCandidates = Boolean(this.candidatesLoadingByEvent[ev.event_id]);
    const hasSuggested = Boolean(
      !ev.instance_page_id && candidates?.some((c) => c.confidence === 'high' || c.confidence === 'medium'),
    );
    const status = this.humanizeStatus(ev, diag, { hasSuggestedCandidate: hasSuggested });
    const excerpt = describeRunEvent(ev) || buildEventPreviewExcerpt(ev, 420);
    const ingestDoc = this.ingestDocByEvent[ev.event_id];
    const topCandidate = candidates?.[0];
    const otherCandidates = candidates?.slice(1) ?? [];
    const eventGroup = group ?? this.groupedCaptures.find((g) => g.eventIds.includes(ev.event_id));
    const groupCount = eventGroup?.count ?? 1;
    const isGrouped = Boolean(eventGroup && groupCount > 1);

    return html`
      <div class="detail-inner" data-detail-event-id=${ev.event_id}>
        <div class="detail-header">
          <div class="detail-title-row">
            <h2 class="detail-title">${ev.title || ev.event_id}</h2>
            <div class="detail-header-actions">
              <span class=${`badge ${status.tone}`} data-diag-state=${diag?.state ?? ''}>
                <span class="event-status-dot" aria-hidden="true"></span>${status.label}
              </span>
              ${this.canDismiss && this.transport?.dismissEvent && ev.status === 'inbox'
                ? html`<button
                    type="button"
                    class="btn-delete"
                    data-action="dismiss-event"
                    data-dismiss-event=${ev.event_id}
                    ?disabled=${this.dismissingId === ev.event_id}
                    @click=${() => {
                      this.confirmDismissId =
                        this.confirmDismissId === ev.event_id ? undefined : ev.event_id;
                    }}
                  >
                    Dismiss
                  </button>`
                : nothing}
            </div>
          </div>
          ${this.confirmDismissId === ev.event_id
            ? confirmRow(
                isGrouped
                  ? {
                      message: `Dismiss all ${groupCount} events in "${ev.title || ev.event_id}" from Inbox?`,
                      button: `Dismiss ${groupCount} events`,
                      detail: `Removes all ${groupCount} messages in this conversation from your Inbox without assigning them to a record.`,
                    }
                  : {
                      message: `Dismiss "${ev.title || ev.event_id}" from Inbox?`,
                      button: 'Dismiss',
                      detail: 'Removes this item from your Inbox without assigning it to a record.',
                    },
                () => void this.dismissInboxEvent(ev),
                () => {
                  this.confirmDismissId = undefined;
                },
                {
                  busy: this.dismissingId === ev.event_id,
                  busyLabel: 'Dismissing…',
                },
              )
            : nothing}
          <div class="event-meta">
            <span>${this.humanizeSkillLabel(ev.label_skill)}</span>
            ${ev.source ? html`<span>· ${this.humanizeSkillLabel(ev.source)}</span>` : nothing}
            ${ev.at ? html`<span title=${formatDateTime(ev.at)}>· ${formatShortDate(ev.at)}</span>` : nothing}
          </div>
        </div>

        ${isGrouped && eventGroup
          ? html`
              <div class="conversation-group-panel" data-conversation-group=${groupCount}>
                <div class="conversation-group-head">
                  <span class="group-count-badge">${groupCount} messages in conversation</span>
                </div>
                <ul class="conversation-peer-list">
                  ${eventGroup.events.map(
                    (peer) => html`
                      <li class="conversation-peer-item">
                        <span class="conversation-peer-title" title=${peer.title || peer.event_id}>
                          ${peer.title || peer.event_id}
                        </span>
                        ${peer.at
                          ? html`<span class="conversation-peer-time" title=${formatDateTime(peer.at)}>
                              ${formatShortDate(peer.at)}
                            </span>`
                          : nothing}
                      </li>
                    `,
                  )}
                </ul>
              </div>
            `
          : nothing}

        ${excerpt || (ingestDoc && topCandidate?.pageId !== ingestDoc.pageId)
          ? html`
              <div class="preview-block">
                ${excerpt ? html`<p class="event-body">${excerpt}</p>` : nothing}
                ${ingestDoc && topCandidate?.pageId !== ingestDoc.pageId
                  ? html`<div class="linked-doc-row">
                      <span>Uploaded file: <strong>${ingestDoc.title}</strong></span>
                      <button
                        type="button"
                        class="link"
                        @click=${() => this.emitOpenPage(ingestDoc.pageId)}
                      >
                        Open
                      </button>
                    </div>`
                  : nothing}
              </div>
            `
          : nothing}

        ${status.hint ? html`<div class="diag-line">${status.hint}</div>` : nothing}

        ${ev.instance_page_id
          ? (() => {
              const skillLabel = this.humanizeSkillLabel(ev.label_skill || 'Skill');
              const skillObj = this.skills.find((s) => s.id === ev.label_skill);
              const route = evaluateRunRoute(skillObj, this.assignedTargetSelection, this.runtimes);
              const canTrigger =
                Boolean(this.transport?.captureEvent) &&
                ev.status !== 'processed' &&
                !ev.run_id &&
                Boolean(ev.label_skill) &&
                !ev.label_skill.startsWith('escurel:');
              const triggered = this.triggeredRunByEvent[ev.event_id];
              const runBusy = this.triggeringEventKey === `${ev.event_id}:run`;
              const planBusy = this.triggeringEventKey === `${ev.event_id}:plan`;
              const anyBusy = Boolean(this.triggeringEventKey);
              const ctaDisabled = anyBusy || route.ctaMode === 'disabled';
              return html`
                <section class="assigned-card">
                  <div class="assigned-head">
                    <div class="assigned-info">
                      <span class="section-label">Assigned record</span>
                      <span class="assigned-title">${this.resolveTargetLabel(ev.instance_page_id)}</span>
                    </div>
                    <div class="candidate-actions">
                      <button
                        type="button"
                        class=${canTrigger ? '' : 'primary'}
                        data-open-page=${ev.instance_page_id}
                        @click=${() => this.emitOpenPage(ev.instance_page_id!)}
                      >
                        Open record
                      </button>
                      ${ev.run_id
                        ? html`<button
                            type="button"
                            data-open-run=${ev.run_id}
                            @click=${() =>
                              this.emitOpenRun({
                                runId: ev.run_id!,
                                eventId: ev.event_id,
                                skill: ev.label_skill,
                                pageId: ev.instance_page_id!,
                              })}
                          >
                            View run →
                          </button>`
                        : triggered
                          ? html`<button
                              type="button"
                              data-open-run=${triggered.runId ?? triggered.eventId}
                              @click=${() =>
                                this.emitOpenRun({
                                  ...(triggered.runId ? { runId: triggered.runId } : {}),
                                  eventId: triggered.eventId,
                                  skill: ev.label_skill,
                                  pageId: ev.instance_page_id!,
                                })}
                            >
                              View run →
                            </button>`
                          : nothing}
                    </div>
                  </div>
                  ${canTrigger
                    ? html`<div class="assigned-run-row">
                        <escurel-run-target
                          compact
                          .skill=${skillObj}
                          .runtimes=${this.runtimes}
                          .selection=${this.assignedTargetSelection}
                          .hideStartRunner=${this.compactMobile}
                          @escurel-target-change=${(e: CustomEvent<RunTargetChangeDetail>) => {
                            this.assignedTargetSelection = e.detail.selection;
                          }}
                        ></escurel-run-target>
                        <div class="assigned-run-actions">
                          <button
                            type="button"
                            data-plan-assigned=${ev.event_id}
                            ?disabled=${ctaDisabled}
                            @click=${() => void this.triggerAssignedEvent(ev, 'plan')}
                          >
                            ${planBusy
                              ? html`<span class="escurel-spinner" aria-hidden="true"></span>Planning…`
                              : 'Plan'}
                          </button>
                          <button
                            type="button"
                            class=${route.ctaMode === 'queue' ? '' : 'primary'}
                            data-run-assigned=${ev.event_id}
                            ?disabled=${ctaDisabled}
                            @click=${() => void this.triggerAssignedEvent(ev, 'run')}
                          >
                            ${runBusy
                              ? html`<span class="escurel-spinner" aria-hidden="true"></span>Starting…`
                              : route.ctaMode === 'queue'
                                ? `Queue ${skillLabel}`
                                : `Run ${skillLabel}`}
                          </button>
                        </div>
                      </div>`
                    : nothing}
                </section>
              `;
            })()
          : html`
              ${loadingCandidates && !candidates
                ? html`<div class="loading-card">Searching your knowledge base for matching records…</div>`
                : topCandidate
                  ? html`
                      <section class="candidate-primary" data-top-candidate=${topCandidate.pageId}>
                        <div class="candidate-head">
                          <span class="section-label">Suggested match</span>
                          <span class="badge teal">${topCandidate.reason}</span>
                        </div>
                        <div class="candidate-title-group">
                          <span class="candidate-title">${topCandidate.title}</span>
                          <span class="skill-pill">${this.humanizeSkillLabel(topCandidate.skill)}</span>
                        </div>
                        ${topCandidate.snippet
                          ? html`<p class="candidate-snippet">${topCandidate.snippet}</p>`
                          : nothing}
                        <div class="candidate-actions">
                          <button
                            type="button"
                            class="primary"
                            data-assign-candidate-btn=${topCandidate.pageId}
                            ?disabled=${this.assigningId === ev.event_id}
                            @click=${() =>
                              void this.assignTarget(ev.event_id, topCandidate.pageId, topCandidate.title)}
                          >
                            ${this.assigningId === ev.event_id
                              ? html`<span class="escurel-spinner" aria-hidden="true"></span>Assigning…`
                              : `Assign to "${topCandidate.title}"`}
                          </button>
                          <button
                            type="button"
                            @click=${() => this.emitOpenPage(topCandidate.pageId)}
                          >
                            Preview
                          </button>
                        </div>
                      </section>
                      ${otherCandidates.length
                        ? html`
                            <span class="section-label">Other close matches</span>
                            <div class="other-matches">
                              ${otherCandidates.map(
                                (c) => html`
                                  <div class="match-row" data-candidate-row=${c.pageId}>
                                    <div class="match-row-main">
                                      <div class="match-row-title">
                                        <span class="match-row-name" title=${c.title}>${c.title}</span>
                                        <span class="skill-pill">${this.humanizeSkillLabel(c.skill)}</span>
                                      </div>
                                      ${c.snippet
                                        ? html`<span class="match-row-snippet">${c.snippet}</span>`
                                        : html`<span class="match-row-snippet">${c.reason}</span>`}
                                    </div>
                                    <div class="match-row-actions">
                                      <button
                                        type="button"
                                        class="ghost"
                                        @click=${() => this.emitOpenPage(c.pageId)}
                                      >
                                        Preview
                                      </button>
                                      <button
                                        type="button"
                                        data-assign-candidate-btn=${c.pageId}
                                        ?disabled=${this.assigningId === ev.event_id}
                                        @click=${() => void this.assignTarget(ev.event_id, c.pageId, c.title)}
                                      >
                                        Assign
                                      </button>
                                    </div>
                                  </div>
                                `,
                              )}
                            </div>
                          `
                        : nothing}
                    `
                  : nothing}

              ${this.renderHarnessCard(ev)}
              ${!loadingCandidates || Boolean(candidates)
                ? this.renderAssignmentAssistant(ev, Boolean(topCandidate))
                : nothing}
            `}

        <details class="event-details">
          <summary>Technical details</summary>
          <div class="details-grid">
            <span>Event ID: ${ev.event_id}</span>
            ${ev.instance_page_id ? html`<span>Target path: ${ev.instance_page_id}</span>` : nothing}
            ${diag?.reason ? html`<span>Diagnostic: ${diag.reason}</span>` : nothing}
            ${hasRawBody(ev)
              ? html`<details class="event-raw">
                  <summary>Raw event data</summary>
                  <pre>${readableSummary(ev.body ?? undefined)}</pre>
                </details>`
              : nothing}
          </div>
        </details>
      </div>
    `;
  }

  private renderLogEventCard(ev: EscurelEvent) {
    const sentence = describeRunEvent(ev);
    const status = this.humanizeStatus(ev, undefined);
    return html`
      <article class="event-card" data-event-id=${ev.event_id}>
        <div class="event-top">
          <span class="event-title">${ev.title || ev.event_id}</span>
          <span class=${`badge ${status.tone}`}>
            <span class="event-status-dot" aria-hidden="true"></span>${status.label}
          </span>
        </div>
        <div class="event-meta">
          <span>${this.humanizeSkillLabel(ev.label_skill)}</span>
          ${ev.source ? html`<span>· ${this.humanizeSkillLabel(ev.source)}</span>` : nothing}
          ${ev.at ? html`<span>· ${formatDateTime(ev.at)}</span>` : nothing}
          ${ev.instance_page_id
            ? html`<span>· ${this.resolveTargetLabel(ev.instance_page_id)}</span>`
            : html`<span>· Unassigned</span>`}
        </div>
        ${sentence ? html`<p class="event-body">${sentence}</p>` : nothing}
        <div class="event-actions">
          ${ev.instance_page_id
            ? html`<button
                type="button"
                data-open-page=${ev.instance_page_id}
                @click=${() => this.emitOpenPage(ev.instance_page_id!)}
              >
                Open record
              </button>`
            : nothing}
          ${ev.run_id
            ? html`<button
                type="button"
                data-open-run=${ev.run_id}
                @click=${() =>
                  this.emitOpenRun({
                    runId: ev.run_id!,
                    eventId: ev.event_id,
                    skill: ev.label_skill,
                    ...(ev.instance_page_id ? { pageId: ev.instance_page_id } : {}),
                  })}
              >
                View run →
              </button>`
            : nothing}
        </div>
        <details class="event-details">
          <summary>Details</summary>
          <div class="details-grid">
            <span>Event ID: ${ev.event_id}</span>
            ${ev.instance_page_id ? html`<span>Target path: ${ev.instance_page_id}</span>` : nothing}
            ${hasRawBody(ev)
              ? html`<details class="event-raw">
                  <summary>Raw event data</summary>
                  <pre>${readableSummary(ev.body ?? undefined)}</pre>
                </details>`
              : nothing}
          </div>
        </details>
      </article>
    `;
  }

  private renderOutboxBanner() {
    const items = this.outboxItems ?? [];
    if (!items.length) return nothing;
    const attentionItem = items.find((item) => item.delivery_state === 'needs_attention');
    const needsAttention = Boolean(attentionItem);
    const primary = attentionItem ?? items[0];
    const summary = items
      .slice(0, 2)
      .map((item) => item.title || item.event_id)
      .join(', ');
    const more = items.length > 2 ? ` +${items.length - 2} more` : '';
    const firstErr = primary?.error || items.find((item) => item.error)?.error;
    const stateLabel = primary?.delivery_label || 'Saved on this phone';
    const actionLabel = primary?.action_label || 'Retry';
    const deliveryState = needsAttention ? 'needs_attention' : primary?.delivery_state || 'saved_local';
    return html`
      <div
        class="outbox-banner ${needsAttention ? 'needs-attention' : ''}"
        data-outbox-banner
        data-delivery-state=${deliveryState}
        role="status"
      >
        <span class="outbox-banner-text">
          <strong>${stateLabel} (${items.length}):</strong>
          <span>${summary}${more}</span>
          ${firstErr ? html`<span class="muted">(${firstErr})</span>` : nothing}
        </span>
        <button
          type="button"
          data-action="retry-outbox"
          @click=${() =>
            this.dispatchEvent(
              new CustomEvent('escurel-outbox-flush', { bubbles: true, composed: true }),
            )}
        >
          ${actionLabel}
        </button>
      </div>
    `;
  }

  private renderUndoBar() {
    if (!this.heldDecisions.length) return nothing;
    const latest =
      this.heldDecisions.find((e) => e.id === this.lastHeldId) ??
      this.heldDecisions[this.heldDecisions.length - 1]!;
    const verb = latest.item.action === 'approve' ? 'Approved' : 'Rejected';
    const extra = this.heldDecisions.length > 1 ? ` (+${this.heldDecisions.length - 1} more queued)` : '';
    return html`
      <div class="undo-bar" data-undo-bar role="status">
        <span>${verb} "${latest.item.title}"${extra} — committing shortly</span>
        <button type="button" data-action="undo-decision" @click=${() => this.undoLastDecision()}>
          ${this.compactMobile ? 'Undo' : 'Undo (Z)'}
        </button>
      </div>
    `;
  }

  private renderStackMode() {
    const current = this.currentStackDraft;
    const remaining = this.stackQueueIds.filter((id) =>
      this.visibleDrafts.some((d) => d.draft_id === id),
    ).length;
    const total = Math.max(this.stackTotal, remaining);
    const done = Math.max(0, total - remaining);
    const step = current ? done + 1 : total;
    const pct = total > 0 ? Math.min(100, Math.round((done / total) * 100)) : 100;

    return html`
      <div class="stack-shell" data-stack-mode>
        <div class="stack-header">
          <div>
            <strong>${this.compactMobile ? 'Review queue' : 'Review stack'}</strong>
            <span class="muted"> · ${current ? `${step} of ${total}` : `${total} of ${total} complete`}</span>
          </div>
          <button
            type="button"
            data-action="exit-stack"
            @click=${() => {
              this.stackMode = false;
            }}
          >
            Exit stack
          </button>
        </div>
        <div class="stack-progress-track" role="progressbar" aria-valuenow=${pct} aria-valuemin="0" aria-valuemax="100">
          <div class="stack-progress-fill" style=${`width:${pct}%`}></div>
        </div>
        ${this.renderUndoBar()}
        ${current
          ? html`
              <escurel-draft-review
                .draft=${current}
                .diff=${this.draftDiffsById[current.draft_id]}
                .diffError=${this.draftDiffErrorsById[current.draft_id] ?? ''}
                @draft-approve=${(e: CustomEvent<DraftApproveEventDetail>) =>
                  this.decideDraftInStack(e.detail.draft, 'approve', e.detail.editedContent)}
                @draft-discard=${(e: CustomEvent<DraftDiscardEventDetail>) =>
                  this.decideDraftInStack(e.detail.draft, 'discard')}
              ></escurel-draft-review>
              <div class="stack-actions">
                <span class="stack-shortcuts">
                  Shortcuts: <kbd>A</kbd> Approve · <kbd>R</kbd> Reject · <kbd>S</kbd> Skip · <kbd>Z</kbd> Undo
                </span>
                <div class="candidate-actions">
                  <button
                    type="button"
                    data-action="stack-skip"
                    @click=${() => this.skipCurrentStackDraft()}
                  >
                    Skip (S)
                  </button>
                </div>
              </div>
            `
          : html`
              <div class="stack-complete" data-stack-complete>
                <strong>All caught up</strong>
                <span class="muted">
                  ${this.stackSkippedIds.length
                    ? `${this.stackSkippedIds.length} draft${this.stackSkippedIds.length === 1 ? '' : 's'} skipped for later.`
                    : 'Every draft in this stack has been decided.'}
                </span>
                <div class="candidate-actions">
                  ${this.stackSkippedIds.length
                    ? html`<button
                        type="button"
                        @click=${() => {
                          this.stackQueueIds = [...this.stackSkippedIds];
                          this.stackSkippedIds = [];
                        }}
                      >
                        Review skipped (${this.stackSkippedIds.length})
                      </button>`
                    : nothing}
                  <button
                    type="button"
                    class="primary"
                    @click=${() => {
                      this.stackMode = false;
                    }}
                  >
                    Back to Inbox
                  </button>
                </div>
              </div>
            `}
      </div>
    `;
  }

  private renderInboxView() {
    if (this.stackMode) {
      return this.renderStackMode();
    }

    const drafts = this.visibleDrafts;
    const allGroups = this.groupedCaptures;
    const unassignedCount = allGroups.filter((g) => g.events.some((ev) => !ev.instance_page_id)).length;
    const assignedCount = allGroups.length - unassignedCount;
    const actionableCount = drafts.length + unassignedCount;
    const allPillLabel =
      assignedCount > 0
        ? `All (${actionableCount} open · ${assignedCount} assigned)`
        : `All (${actionableCount})`;
    const showTopPills = !(this.compactMobile && this.errorMessage);

    const topBar = showTopPills
      ? html`
          <div class="inbox-top-bar">
            <div class="inbox-filter-pills" role="group" aria-label="Filter inbox category">
              <button
                type="button"
                class="filter-chip"
                data-inbox-filter="all"
                aria-pressed=${this.inboxFilter === 'all' ? 'true' : 'false'}
                @click=${() => this.setInboxFilter('all')}
              >
                ${allPillLabel}
              </button>
              <button
                type="button"
                class="filter-chip"
                data-inbox-filter="approvals"
                aria-pressed=${this.inboxFilter === 'approvals' ? 'true' : 'false'}
                @click=${() => this.setInboxFilter('approvals')}
              >
                Approvals (${drafts.length})
              </button>
              <button
                type="button"
                class="filter-chip"
                data-inbox-filter="captures"
                aria-pressed=${this.inboxFilter === 'captures' ? 'true' : 'false'}
                @click=${() => this.setInboxFilter('captures')}
              >
                ${this.compactMobile ? `Incoming (${allGroups.length})` : `Captures (${allGroups.length})`}
              </button>
            </div>
            ${drafts.length > 0 && !this.compactMobile
              ? html`<button
                  type="button"
                  class="stack-launch-btn"
                  data-action="review-stack"
                  @click=${() => this.startReviewStack()}
                >
                  Review stack (${drafts.length})
                </button>`
              : nothing}
          </div>
        `
      : nothing;

    const showDrafts = this.inboxFilter !== 'captures';
    const showCaptures = this.inboxFilter !== 'approvals';
    const visibleDraftList = showDrafts ? drafts : [];
    const filteredGroups = showCaptures ? this.filteredGroups : [];

    if (!visibleDraftList.length && !filteredGroups.length && !allGroups.length && !drafts.length) {
      if (this.errorMessage) {
        return html`
          ${topBar}
          ${this.renderOutboxBanner()}
          ${this.renderUndoBar()}
        `;
      }
      return html`
        ${topBar}
        ${this.renderOutboxBanner()}
        ${this.renderUndoBar()}
        ${this.loading
          ? html`<div style="padding: 8px 14px;">
              <escurel-loading-state
                variant="list"
                label="Loading inbox…"
                .rows=${3}
                .active=${true}
                @escurel-retry=${() => void this.refresh()}
              ></escurel-loading-state>
            </div>`
          : html`<div class="empty-state empty-state-margin" role="status">
              Inbox is clear. Capture an event to trigger a run.
            </div>`}
      `;
    }

    const showSubFilters = showCaptures && unassignedCount > 0 && assignedCount > 0;
    const selectedDraft = showDrafts ? this.selectedDraft : undefined;
    const selectedGroup = !selectedDraft && showCaptures ? this.selectedGroup : undefined;
    const selected = selectedGroup?.events[0];

    const hideDetailTop = this.compactMobile && this.mobileDetailOpen;
    const isSplitDetail = this.compactMobile && this.mobileDetailOpen;
    const backBar = nothing;

    return html`
      ${hideDetailTop ? nothing : topBar}
      ${this.renderOutboxBanner()}
      ${this.renderUndoBar()}
      <div class=${isSplitDetail ? 'triage-split mobile-detail-open' : 'triage-split'}>
        <aside class="queue-pane" aria-label="Inbox queue">
          ${showSubFilters
            ? html`
                <div class="queue-filters" role="group" aria-label="Filter inbox items">
                  <button
                    type="button"
                    class="filter-chip"
                    data-queue-filter="all"
                    aria-pressed=${this.queueFilter === 'all' ? 'true' : 'false'}
                    @click=${() => this.setQueueFilter('all')}
                  >
                    All (${allGroups.length})
                  </button>
                  <button
                    type="button"
                    class="filter-chip"
                    data-queue-filter="unassigned"
                    aria-pressed=${this.queueFilter === 'unassigned' ? 'true' : 'false'}
                    @click=${() => this.setQueueFilter('unassigned')}
                  >
                    ${this.compactMobile ? `Unsorted (${unassignedCount})` : `Needs assignment (${unassignedCount})`}
                  </button>
                  <button
                    type="button"
                    class="filter-chip"
                    data-queue-filter="assigned"
                    aria-pressed=${this.queueFilter === 'assigned' ? 'true' : 'false'}
                    @click=${() => this.setQueueFilter('assigned')}
                  >
                    Assigned (${assignedCount})
                  </button>
                </div>
              `
            : nothing}
          <div class="queue-list" @keydown=${this.onQueueKey}>
            ${visibleDraftList.map((d) => {
              const brief = buildApprovalBrief(d, this.draftDiffsById[d.draft_id]);
              const isSelected = selectedDraft?.draft_id === d.draft_id;
              return html`
                <button
                  type="button"
                  class="inbox-row draft-queue-row"
                  data-draft-id=${d.draft_id}
                  aria-current=${isSelected ? 'true' : 'false'}
                  @click=${() => this.selectDraft(d.draft_id)}
                >
                  <div class="row-top">
                    <span class="row-title" title=${brief.headline}>${brief.headline}</span>
                    ${d.created_at
                      ? html`<span class="row-date" title=${formatDateTime(d.created_at)}>${formatShortDate(d.created_at)}</span>`
                      : nothing}
                  </div>
                  <div class="row-bottom">
                    <span class="row-meta">${brief.skillLabel}</span>
                    <span class="draft-row-tag">${brief.isNewPage ? 'New draft' : 'Approval'}</span>
                  </div>
                </button>
              `;
            })}
            ${filteredGroups.map((group) => {
              const ev = group.events[0]!;
              const diag = this.diagnostics?.events?.[ev.event_id];
              const cands = this.candidatesByEvent[ev.event_id];
              const hasSuggested = Boolean(
                !ev.instance_page_id && cands?.some((c) => c.confidence === 'high' || c.confidence === 'medium'),
              );
              const status = this.humanizeStatus(ev, diag, { hasSuggestedCandidate: hasSuggested });
              const rowStatusLabel =
                status.label === 'Match suggested' ? 'Suggested' : status.label;
              const isSelected = !selectedDraft && selected?.event_id === ev.event_id;
              return html`
                <button
                  type="button"
                  class="inbox-row"
                  data-event-id=${ev.event_id}
                  data-diag-state=${diag?.state ?? ''}
                  aria-current=${isSelected ? 'true' : 'false'}
                  @click=${() => this.selectEvent(ev.event_id)}
                >
                  <div class="row-top">
                    <span class="row-title" title=${group.representativeTitle}>
                      ${group.representativeTitle}
                    </span>
                    ${group.count > 1
                      ? html`<span class="group-count-badge" data-group-count=${group.count}>${group.count}</span>`
                      : nothing}
                    ${group.latestTimestamp
                      ? html`<span class="row-date" title=${formatDateTime(group.latestTimestamp)}>${formatShortDate(group.latestTimestamp)}</span>`
                      : nothing}
                  </div>
                  <div class="row-bottom">
                    <span class="row-meta">
                      ${this.humanizeSkillLabel(ev.label_skill)}${ev.source ? ` · ${this.humanizeSkillLabel(ev.source)}` : ''}
                    </span>
                    <span class=${`row-state ${status.tone}`}>
                      <span class="event-status-dot" aria-hidden="true"></span>${rowStatusLabel}
                    </span>
                  </div>
                </button>
              `;
            })}
            ${showCaptures && this.inbox.hasMore
              ? html`<button
                  type="button"
                  class="queue-more"
                  @click=${() => void this.guard(() => this.loadInbox(true))}
                >
                  Load more
                </button>`
              : nothing}
          </div>
        </aside>
        <section class="detail-pane" aria-label="Selected inbox item">
          ${backBar}
          ${selectedDraft
            ? html`<div class="detail-inner">
                <escurel-draft-review
                  .draft=${selectedDraft}
                  .diff=${this.draftDiffsById[selectedDraft.draft_id]}
                  .diffError=${this.draftDiffErrorsById[selectedDraft.draft_id] ?? ''}
                  .compactMobile=${this.compactMobile}
                  @draft-approve=${(e: CustomEvent<DraftApproveEventDetail>) =>
                    this.decideDraftWithUndo(e.detail.draft, 'approve', e.detail.editedContent)}
                  @draft-discard=${(e: CustomEvent<DraftDiscardEventDetail>) =>
                    this.decideDraftWithUndo(e.detail.draft, 'discard')}
                ></escurel-draft-review>
              </div>`
            : selected
              ? this.renderDetailPane(selected, selectedGroup)
              : this.inboxFilter === 'approvals'
                ? html`<div class="empty-state">No pending approvals.</div>`
                : this.inboxFilter === 'captures'
                  ? html`<div class="empty-state">No captures match this filter.</div>`
                  : html`<div class="empty-state">Select an inbox item to triage it.</div>`}
        </section>
      </div>
    `;
  }

  override render() {
    const summary = summarizeOnlineRuntimes(this.runtimes);
    const hasOnline = summary.onlineCount > 0;
    const groupedUnassignedCount = groupInboxEvents(
      this.visibleInboxEvents.filter((ev) => !ev.instance_page_id),
    ).length;
    const inboxCount = this.visibleDrafts.length + groupedUnassignedCount;
    const statusAndActions = html`
      ${hasOnline || this.compactMobile
        ? nothing
        : html`<button
            type="button"
            class="runner-offline-btn"
            data-action="start-runner"
            @click=${() => this.emitStartRunner()}
          >
            Runner offline · Start
          </button>`}
      ${this.compactMobile
        ? nothing
        : html`<button
            type="button"
            data-action="quick-capture"
            @click=${() =>
              this.dispatchEvent(
                new CustomEvent('escurel-quick-capture', { bubbles: true, composed: true }),
              )}
          >
            + Capture
          </button>`}
      <button
        type="button"
        class=${this.compactMobile ? 'secondary' : 'primary'}
        data-action="toggle-capture"
        @click=${() => {
          this.triggerOpen = true;
        }}
      >
        ${this.compactMobile ? 'Start task' : '+ Run Skill'}
      </button>
      ${this.hideHeader
        ? nothing
        : html`<button type="button" @click=${() => void this.refresh()}>Refresh</button>`}
    `;

    const inboxBusy = Boolean(
      this.loading ||
        this.assigningId ||
        this.dismissingId ||
        this.creating ||
        this.harnessStartingFor ||
        this.triggeringEventKey,
    );
    const inboxBusyLabel = this.dismissingId
      ? 'Dismissing inbox item…'
      : this.assigningId
        ? 'Assigning inbox item…'
        : this.creating
          ? 'Creating record…'
          : this.harnessStartingFor
            ? 'Starting harness…'
            : this.triggeringEventKey
              ? 'Starting skill run…'
              : 'Loading inbox…';

    return html`
      ${inboxBusy
        ? html`<div class="escurel-progress-bar" role="progressbar" aria-label=${inboxBusyLabel}></div>`
        : nothing}
      ${this.hideHeader
        ? nothing
        : html`<header class="panel-header">
            <span class="title">Inbox &amp; Events</span>
            ${statusAndActions}
          </header>`}

      ${this.compactMobile && this.mobileDetailOpen
        ? nothing
        : html`<nav class="tabs" role="tablist" aria-label=${this.compactMobile ? 'Inbox and History tabs' : 'Inbox and Event Log tabs'} @keydown=${this.onTabKey}>
        <button
          type="button"
          role="tab"
          class="tab-btn"
          data-tab="inbox"
          id="tab-inbox"
          aria-controls="events-panel"
          tabindex=${this.tab === 'inbox' ? '0' : '-1'}
          aria-selected=${this.tab === 'inbox' ? 'true' : 'false'}
          @click=${() => void this.switchTab('inbox')}
        >
          ${(this.loading && !this.inbox.events.length && !this.drafts.length) || this.errorMessage
            ? 'Inbox'
            : `Inbox (${inboxCount})`}
        </button>
        <button
          type="button"
          role="tab"
          class="tab-btn"
          data-tab="log"
          id="tab-log"
          aria-controls="events-panel"
          tabindex=${this.tab === 'log' ? '0' : '-1'}
          aria-selected=${this.tab === 'log' ? 'true' : 'false'}
          @click=${() => void this.switchTab('log')}
        >
          ${this.compactMobile ? 'History' : 'Event Log'}
        </button>
        ${this.hideHeader
          ? html`<span class="tabs-spacer"></span><div class="tabs-actions">${statusAndActions}</div>`
          : nothing}
      </nav>`}

      <div class=${this.tab === 'log' ? 'body log-view' : 'body'}>
        ${this.errorMessage || this.statusMessage
          ? html`<div class="banner-wrap">
              ${this.errorMessage
                ? html`<div class="banner error" role="alert">
                    <span>${this.compactMobile && /network|reset|fetch|timeout|ECONN/i.test(this.errorMessage)
                      ? "Couldn't reach your computer right now. Check your connection and try again."
                      : this.errorMessage}</span>
                    <button type="button" @click=${() => void this.refresh()}>Try again</button>
                  </div>`
                : nothing}
              ${this.statusMessage
                ? html`<div class="banner ok" role="status">
                    <span>${this.statusMessage}</span>
                    <span class="banner-actions">
                      ${this.statusOpenPageId
                        ? html`<button
                            type="button"
                            class="link"
                            @click=${() => this.emitOpenPage(this.statusOpenPageId!)}
                          >
                            Open record →
                          </button>`
                        : nothing}
                      ${this.lastCaptured
                        ? html`<button
                            type="button"
                            class="link"
                            @click=${() =>
                              this.emitOpenRun({
                                eventId: this.lastCaptured!.eventId,
                                ...(this.lastCaptured!.runId ? { runId: this.lastCaptured!.runId } : {}),
                              })}
                          >
                            Open run →
                          </button>`
                        : nothing}
                      <button
                        type="button"
                        class="link"
                        aria-label="Dismiss message"
                        @click=${() => {
                          this.statusMessage = '';
                          this.statusOpenPageId = undefined;
                          this.lastCaptured = undefined;
                        }}
                      >
                        ×
                      </button>
                    </span>
                  </div>`
                : nothing}
            </div>`
          : nothing}

        ${this.tab === 'inbox'
          ? html`<div
              id="events-panel"
              class="inbox-tabpanel"
              role="tabpanel"
              aria-labelledby="tab-inbox"
            >
              ${this.renderInboxView()}
            </div>`
          : html`<div
              id="events-panel"
              class="rows"
              role="tabpanel"
              aria-labelledby="tab-log"
            >
              <div class="filter-bar">
                <label for="log-label-filter">Filter by skill</label>
                <input
                  id="log-label-filter"
                  type="text"
                  name="log-label-filter"
                  placeholder="escurel:run"
                  .value=${this.logLabelFilter}
                  @input=${(e: Event) => {
                    this.logLabelFilter = (e.target as HTMLInputElement).value;
                  }}
                />
                <button
                  type="button"
                  data-action="apply-log-filter"
                  @click=${() => void this.guard(() => this.loadEventLog(false))}
                >
                  Apply
                </button>
              </div>
              ${this.log.events.length
                ? html`
                    ${this.log.events.map((ev) => this.renderLogEventCard(ev))}
                    ${this.log.hasMore
                      ? html`<button type="button" @click=${() => void this.guard(() => this.loadEventLog(true))}>
                          Load more
                        </button>`
                      : nothing}
                  `
                : html`<div class="empty-state" role="status">
                    No events found for <code>${this.logLabelFilter || 'escurel:run'}</code>.
                  </div>`}
            </div>`}
      </div>
      ${this.renderInlinePreview()}
      <escurel-trigger-dialog
        .open=${this.triggerOpen}
        .skill=${this.triggerSkill}
        .compactMobile=${this.compactMobile}
        .transport=${this.transport}
        .skills=${this.skills}
        .runtimes=${this.runtimes}
        @escurel-close=${() => {
          this.triggerOpen = false;
          this.triggerSkill = '';
        }}
        @escurel-triggered=${(e: CustomEvent<{ eventId: string; runId?: string }>) => {
          this.lastCaptured = {
            eventId: e.detail.eventId,
            ...(e.detail.runId ? { runId: e.detail.runId } : {}),
          };
          this.statusMessage = `Captured event ${e.detail.eventId}.`;
          this.statusOpenPageId = undefined;
          this.dispatchEvent(
            new CustomEvent('escurel-run-triggered', {
              bubbles: true,
              composed: true,
              detail: { source: 'inbox-dialog', eventId: e.detail.eventId, runId: e.detail.runId },
            }),
          );
          void this.guard(() => this.loadInbox(false));
        }}
      ></escurel-trigger-dialog>
    `;
  }
}

if (!customElements.get('escurel-inbox-panel')) {
  customElements.define('escurel-inbox-panel', EscurelInboxPanel);
}
