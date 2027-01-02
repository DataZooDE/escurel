import { LitElement, css, html, nothing, svg } from 'lit';
import { property, state } from 'lit/decorators.js';
import { buildPageModel } from '../../shared/page';
import { bucketVizWidth, hasVizBlocks } from '../../shared/markdown';
import { detectVizTheme } from '../../theme/detect-viz-theme';
import { buildApprovalBrief, draftDecisionError } from '../../shared/draftSummary';
import { buildSkillPageModel, isSystemSkillId } from '../../shared/skillPage';
import { collectRecentRuns, type RecentRunEntry } from '../../shared/runModel';
import type {
  OverviewTile,
  OverviewView,
  PageModel,
  WebviewToHost,
} from '../../shared/protocol';
import type { DiffDraftResponse, Draft, ExpandResponse, Instance, Runtime, SearchHit, Skill } from '../../shared/types';
import type { EscurelTransport, ExpandVizOptions, NeighboursResponse } from '../../transport/types';
import { errorText } from '../../transport/errors';
import { hostCan, type HostCapabilities } from '../../shared/hostCapabilities';
import { pageFile, pageSkill, pageSlug } from '../../shared/pageId';
import { formatDateTime, formatShortDate } from '../../shared/time';
import { confirmRow, confirmStyles } from '../shared/confirm';
import type { NeighbourEdge } from '../../transport/types';
import { theme } from '../../theme/theme.css';
import '../overview/overview';
import '../page-as-ui/page-as-ui';
import '../skill-page/skill-page';
import '../review-preview/review-preview';
import '../shared/run-rail';
import '../shared/draft-review';
import '../shared/loading-state';
import type { DraftApproveEventDetail, DraftDiscardEventDetail } from '../shared/draft-review';
import type { EditorPageSummary } from '../shared/markdown-editor';
import { ensureMarkdownEditor } from '../shared/markdown-editor-loader';
import type { EscurelRunRail, RailFactRow, RailLinkItem } from '../shared/run-rail';

const RAIL_PREF_KEY = 'escurel:explorer-rail-open';
const RAIL_DOCK_MIN_WIDTH = 1040;

const railToggleIcon = () => svg`<svg viewBox="0 0 16 16" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  <rect x="2" y="2.5" width="12" height="11" rx="1.6" />
  <line x1="10.2" y1="2.5" x2="10.2" y2="13.5" />
</svg>`;

type ActiveView =
  | { kind: 'home' }
  | { kind: 'page'; pageId: string }
  | { kind: 'skill'; skillId: string }
  | { kind: 'draft'; draftId: string };

/**
 * 3-pane host-agnostic Knowledge Explorer:
 *   - Left Catalogue Pane: instant search, collapsible Skills tree with live instance counts,
 *     and capability-gated Pending Drafts.
 *   - Center Document Pane: Overview, Page-as-UI (+ Raw Markdown editor with CAS save),
 *     Skill Page, or Draft Review Preview (Approve / Discard).
 *   - Right Context Rail: `<escurel-details>`, inbound backlinks & outbound links (`neighbours`),
 *     frontmatter provenance, and review status.
 */
export class EscurelKnowledgeExplorer extends LitElement {
  static override properties = {
    transport: { attribute: false },
    initialPageId: { type: String },
    initialSkillId: { type: String },
    initialDraftId: { type: String },
    hostCapabilities: { attribute: false },
    showDraftsInSidebar: { type: Boolean },
    compactMobile: { type: Boolean, attribute: 'compact-mobile', reflect: true },
  };

  /**
   * What the embedding host does for the explorer: `show-runs`, `open-run`, `open-thread`. Each is
   * sent as an `escurel-<name>` event. Without them those actions are not offered.
   */
  @property({ attribute: false }) hostCapabilities: HostCapabilities = [];
  @property({ type: Boolean }) showDraftsInSidebar = false;
  @property({ type: Boolean, attribute: 'compact-mobile', reflect: true }) compactMobile = false;

  @property({ attribute: false }) transport: EscurelTransport | undefined;
  @property({ type: String }) initialPageId: string | undefined;
  @property({ type: String }) initialSkillId: string | undefined;
  @property({ type: String }) initialDraftId: string | undefined;

  @state() private skills: Skill[] = [];
  @state() private instancesBySkill: Record<string, Instance[]> = {};
  @state() private expandedSkills: Record<string, boolean> = {};
  @state() private loadedSkills: Record<string, boolean> = {};
  @state() private loadingSkills: Record<string, boolean> = {};
  @state() private drafts: Draft[] = [];
  @state() private canListDrafts = false;
  @state() private canDeletePage = true;
  @state() private confirmDeletePageId: string | undefined;
  @state() private deleting = false;

  @state() private searchQuery = '';
  @state() private searchHits: SearchHit[] = [];
  @state() private searching = false;

  @state() private activeView: ActiveView = { kind: 'home' };
  @state() private activePage: ExpandResponse | undefined;
  @state() private activePageModel: PageModel | undefined;
  @state() private activeDraft: Draft | undefined;
  @state() private activeDraftDiff: DiffDraftResponse | undefined;
  @state() private neighbours: NeighboursResponse | undefined;
  @state() private recentRuns: RecentRunEntry[] = [];
  @state() private contextOpen = false;
  @state() private isWideViewport = false;
  @state() private mobileDetailOpen = false;

  @state() private rawMode = false;
  @state() private rawContent = '';
  @state() private saving = false;
  @state() private loadingPage = false;
  @state() private loadingLink = false;
  private searchDebounceTimer?: number;
  private inFlightPageId = '';
  @state() private statusMessage = '';
  @state() private errorMessage = '';
  @state() private loaded = false;
  @state() private runtimes: Runtime[] = [];

  get activePageId(): string | undefined {
    return this.activeView.kind === 'page' ? this.activeView.pageId : undefined;
  }

  static override styles = [
    theme,
    confirmStyles,
    css`
      :host {
        display: block;
        position: relative;
        container-type: inline-size;
        height: 100%;
        min-height: 480px;
        box-sizing: border-box;
        background: var(--vscode-editor-background, #FFFFFF);
        color: var(--vscode-foreground, #0F172A);
      }
      .shell {
        display: grid;
        position: relative;
        grid-template-columns: 244px minmax(0, 1fr);
        height: 100%;
        min-height: 480px;
      }
      .shell.context-open {
        grid-template-columns: 244px minmax(0, 1fr) 272px;
      }
      .pane-catalogue {
        border-right: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #F8FAFC);
        padding: 12px;
        overflow: auto;
        display: flex;
        flex-direction: column;
        gap: 12px;
      }
      .pane-document {
        overflow: auto;
        min-width: 0;
        display: flex;
        flex-direction: column;
      }
      .doc-measure {
        width: 100%;
        max-width: 960px;
        margin-inline: auto;
        box-sizing: border-box;
      }
      .pane-context {
        display: none;
        border-left: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #F8FAFC);
        padding: 0;
        overflow: auto;
        min-width: 0;
        overflow-wrap: anywhere;
        flex-direction: column;
      }
      .shell.context-open .pane-context {
        display: flex;
      }
      .pane-context escurel-run-rail {
        flex: 1 0 auto;
      }
      .draft-item .tag {
        flex-shrink: 0;
        font-size: 0.72em;
        padding: 0 6px;
        border-radius: 999px;
        border: 1px solid var(--escurel-border);
        color: var(--escurel-muted);
      }
      .context-toggle {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        white-space: nowrap;
        flex-shrink: 0;
        width: 28px;
        height: 26px;
        padding: 0;
        border-radius: 6px;
        border: 1px solid transparent;
        background: transparent;
        color: var(--escurel-muted);
      }
      .context-toggle:hover {
        background: var(--vscode-list-hoverBackground, #F1F5F9);
        color: var(--vscode-foreground, #0F172A);
      }
      .context-toggle[aria-expanded='true'] {
        background: color-mix(in srgb, var(--vscode-focusBorder, #0B4F4A) 10%, transparent);
        border-color: color-mix(in srgb, var(--vscode-focusBorder, #0B4F4A) 28%, transparent);
        color: var(--vscode-focusBorder, #0B4F4A);
      }
      .doc-segmented {
        display: inline-flex;
        padding: 2px;
        border-radius: 7px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #F8FAFC);
        flex-shrink: 0;
      }
      .doc-segmented button {
        border: 1px solid transparent;
        border-radius: 5px;
        background: transparent;
        color: var(--escurel-muted);
        padding: 2px 9px;
        font-size: 12px;
        font-weight: 500;
        line-height: 1.4;
      }
      .doc-segmented button[aria-pressed='true'] {
        background: var(--vscode-editor-background, #FFFFFF);
        border-color: var(--escurel-border);
        color: var(--vscode-foreground, #0F172A);
        font-weight: 600;
        box-shadow: 0 1px 2px color-mix(in srgb, #0F172A 6%, transparent);
      }
      details.doc-overflow {
        position: relative;
        flex-shrink: 0;
      }
      details.doc-overflow > summary {
        list-style: none;
        cursor: pointer;
        width: 28px;
        height: 26px;
        border-radius: 6px;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        color: var(--escurel-muted);
        font-size: 15px;
        line-height: 1;
        user-select: none;
      }
      details.doc-overflow > summary::-webkit-details-marker {
        display: none;
      }
      details.doc-overflow > summary:hover,
      details.doc-overflow[open] > summary {
        background: var(--vscode-list-hoverBackground, #F1F5F9);
        color: var(--vscode-foreground, #0F172A);
      }
      .doc-overflow-menu {
        position: absolute;
        top: calc(100% + 4px);
        right: 0;
        z-index: 30;
        min-width: 156px;
        padding: 4px;
        border-radius: 8px;
        border: 1px solid var(--vscode-menu-border, var(--escurel-border));
        background: var(--vscode-menu-background, #FFFFFF);
        box-shadow: 0 8px 24px rgba(15, 23, 42, 0.14);
        display: flex;
        flex-direction: column;
        gap: 2px;
      }
      .doc-overflow-menu button {
        width: 100%;
        text-align: left;
        border: none;
        border-radius: 5px;
        padding: 5px 9px;
        font-size: 12.5px;
        background: transparent;
        color: var(--vscode-menu-foreground, #0F172A);
      }
      .doc-overflow-menu button:hover:not(:disabled) {
        background: var(--vscode-menu-selectionBackground, #F1F5F9);
      }
      .doc-overflow-menu button.danger {
        color: var(--vscode-errorForeground, #B91C1C);
      }
      .doc-overflow-menu button.danger:hover:not(:disabled) {
        background: color-mix(in srgb, var(--vscode-errorForeground, #B91C1C) 9%, transparent);
      }
      .wikilink-chip {
        display: inline-flex;
        align-items: center;
        gap: 4px;
        padding: 1px 7px;
        margin: 1px 4px 1px 0;
        border-radius: 999px;
        border: 1px solid color-mix(in srgb, var(--vscode-textLink-foreground, #0B4F4A) 38%, transparent);
        background: color-mix(in srgb, var(--vscode-textLink-foreground, #0B4F4A) 14%, var(--vscode-editor-background, #FFFFFF));
        color: var(--vscode-textLink-foreground, #0B4F4A);
        font: inherit;
        font-size: 0.88em;
        font-weight: 500;
        cursor: pointer;
      }
      .wikilink-chip:hover {
        background: color-mix(in srgb, var(--vscode-textLink-foreground, #0B4F4A) 22%, var(--vscode-editor-background, #FFFFFF));
      }
      .drafts-section.is-urgent {
        padding-bottom: 10px;
        border-bottom: 1px solid var(--escurel-border);
      }
      .drafts-section.is-urgent .count-badge {
        background: color-mix(in srgb, var(--vscode-editorWarning-foreground, #92400E) 14%, var(--vscode-sideBar-background, #F8FAFC));
        color: var(--vscode-editorWarning-foreground, #92400E);
        border-color: color-mix(in srgb, var(--vscode-editorWarning-foreground, #92400E) 42%, transparent);
        font-weight: 700;
      }
      .mobile-back-btn {
        display: none;
        align-items: center;
        gap: 4px;
        height: 28px;
        padding: 0 8px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #F8FAFC);
        color: var(--vscode-foreground, #0F172A);
        font-size: 12.5px;
        font-weight: 500;
        white-space: nowrap;
        flex-shrink: 0;
        cursor: pointer;
      }
      .mobile-back-btn:hover {
        background: var(--vscode-list-hoverBackground, #F1F5F9);
      }
      @container (max-width: 1039px) {
        .shell,
        .shell.context-open {
          grid-template-columns: 220px minmax(0, 1fr);
        }
        .shell.context-open .pane-context {
          position: absolute;
          top: 0;
          right: 0;
          bottom: 0;
          width: min(300px, 85%);
          z-index: 20;
          box-shadow: -8px 0 24px rgba(15, 23, 42, 0.14);
        }
      }
      @container (max-width: 780px) {
        .shell,
        .shell.context-open {
          grid-template-columns: minmax(0, 1fr);
          overflow-x: hidden;
        }
        .shell .pane-catalogue {
          display: flex;
          border-right: none;
          min-width: 0;
        }
        .shell .pane-document {
          display: none;
          min-width: 0;
          max-width: 100%;
          overflow-x: hidden;
        }
        .shell.detail-open .pane-catalogue {
          display: none;
        }
        .shell.detail-open .pane-document {
          display: flex;
        }
        .shell .mobile-back-btn {
          display: inline-flex;
        }
        .shell .doc-toolbar {
          padding: 0 8px;
          gap: 6px;
          min-width: 0;
          max-width: 100%;
        }
        .shell .doc-path {
          flex: 1 1 0;
          min-width: 0;
        }
        .shell .doc-measure {
          min-width: 0;
          max-width: 100%;
          overflow-x: hidden;
        }
        .shell .draft-toolbar-row {
          padding: 8px 12px 0;
          justify-content: space-between;
          align-items: center;
          gap: 8px;
        }
        .shell .draft-review-wrap {
          padding: 12px 12px 10px;
        }
        .shell .draft-diff {
          padding: 0 12px 16px;
        }
        .shell .connections-section {
          margin: 12px 12px 20px;
        }
        .shell .raw-wrap {
          padding: 10px;
        }
        .shell.context-open .pane-context {
          position: absolute;
          top: 0;
          right: 0;
          bottom: 0;
          width: min(320px, 92%);
          z-index: 25;
          box-shadow: -8px 0 24px rgba(15, 23, 42, 0.18);
        }
      }
      .shell.compact-mobile,
      .shell.compact-mobile.context-open {
        grid-template-columns: minmax(0, 1fr);
        overflow-x: hidden;
      }
      .shell.compact-mobile .pane-catalogue {
        display: flex;
        border-right: none;
        min-width: 0;
      }
      .shell.compact-mobile .pane-document {
        display: none;
        min-width: 0;
        max-width: 100%;
        overflow-x: hidden;
      }
      .shell.compact-mobile.detail-open .pane-catalogue {
        display: none;
      }
      .shell.compact-mobile.detail-open .pane-document {
        display: flex;
      }
      .shell.compact-mobile .mobile-back-btn {
        display: inline-flex;
      }
      .shell.compact-mobile .doc-toolbar {
        padding: 0 8px;
        gap: 6px;
        min-width: 0;
        max-width: 100%;
      }
      .shell.compact-mobile .doc-path {
        flex: 1 1 0;
        min-width: 0;
      }
      .shell.compact-mobile .doc-measure {
        min-width: 0;
        max-width: 100%;
        overflow-x: hidden;
      }
      .shell.compact-mobile .draft-toolbar-row {
        padding: 8px 12px 0;
        justify-content: space-between;
        align-items: center;
        gap: 8px;
      }
      .shell.compact-mobile .draft-review-wrap {
        padding: 12px 12px 10px;
      }
      .shell.compact-mobile .draft-diff {
        padding: 0 12px 16px;
      }
      .shell.compact-mobile .connections-section {
        margin: 12px 12px 20px;
      }
      .shell.compact-mobile .raw-wrap {
        padding: 10px;
      }
      .shell.compact-mobile.context-open .pane-context {
        position: absolute;
        top: 0;
        right: 0;
        bottom: 0;
        width: min(320px, 92%);
        z-index: 25;
        box-shadow: -8px 0 24px rgba(15, 23, 42, 0.18);
      }
      .brand-row {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
      }
      .home-btn {
        font-weight: 600;
        padding: 2px 4px;
        border: none;
        text-align: left;
      }
      .search-input {
        width: 100%;
        box-sizing: border-box;
        padding: 6px 8px;
        font: inherit;
        color: var(--vscode-input-foreground, #0F172A);
        background: var(--vscode-input-background, #FFFFFF);
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        border-radius: 4px;
      }
      .section-heading {
        font-size: 0.78em;
        font-weight: 600;
        text-transform: uppercase;
        letter-spacing: 0.04em;
        color: var(--escurel-muted);
        margin: 0 0 6px;
        display: flex;
        align-items: center;
        justify-content: space-between;
      }
      ul.list {
        list-style: none;
        margin: 0;
        padding: 0;
      }
      .skill-group {
        margin-bottom: 2px;
      }
      .skill-row,
      .instance-row,
      .search-hit,
      .edge-link {
        width: 100%;
        text-align: left;
        border: none;
        border-radius: 6px;
        padding: 4px 8px;
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 6px;
        min-width: 0;
        box-sizing: border-box;
      }
      .skill-row {
        min-height: 28px;
        font-weight: 540;
      }
      .skill-label {
        display: flex;
        align-items: center;
        gap: 6px;
        min-width: 0;
        flex: 1;
      }
      .skill-chevron {
        width: 10px;
        flex-shrink: 0;
        color: var(--escurel-muted);
        text-align: center;
      }
      .row-ellipsis {
        display: block;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        min-width: 0;
      }
      .instance-row {
        min-height: 28px;
        font-size: 0.92em;
        color: var(--vscode-foreground, #0F172A);
      }
      .instance-row .row-ellipsis {
        width: 100%;
      }
      .loading-row {
        padding: 4px 8px;
        font-size: 0.9em;
      }
      .draft-item {
        width: 100%;
        text-align: left;
        border: 1px solid var(--escurel-border);
        border-radius: 7px;
        padding: 8px 10px;
        display: flex;
        flex-direction: column;
        align-items: stretch;
        gap: 4px;
        background: var(--vscode-editor-background, #FFFFFF);
        min-width: 0;
        box-sizing: border-box;
      }
      .draft-item-meta {
        display: flex;
        align-items: center;
        gap: 6px;
        min-width: 0;
      }
      .draft-item-title {
        display: -webkit-box;
        -webkit-line-clamp: 2;
        -webkit-box-orient: vertical;
        overflow: hidden;
        line-height: 1.32;
        font-weight: 600;
        font-size: 0.92em;
        text-wrap: balance;
      }
      .skill-row:hover,
      .instance-row:hover,
      .draft-item:hover,
      .search-hit:hover,
      .edge-link:hover {
        background: var(--vscode-list-hoverBackground, #F1F5F9);
      }
      .active {
        background: color-mix(in srgb, var(--vscode-textLink-foreground, #0B4F4A) 14%, transparent);
        color: var(--vscode-textLink-foreground, #0B4F4A);
        font-weight: 600;
      }
      .draft-item.active {
        border-color: color-mix(in srgb, var(--vscode-textLink-foreground, #0B4F4A) 42%, transparent);
      }
      .instance-list {
        margin: 2px 0 6px 12px;
        padding-left: 10px;
        border-left: 1px solid var(--escurel-border);
        display: flex;
        flex-direction: column;
        gap: 1px;
      }
      .search-hit {
        flex-direction: column;
        align-items: flex-start;
        gap: 2px;
        margin-bottom: 4px;
        max-width: 100%;
        width: 100%;
        box-sizing: border-box;
        overflow-wrap: anywhere;
        word-break: break-word;
        text-align: left;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-editor-background, #FFFFFF);
      }
      .hit-title {
        font-weight: 600;
        overflow-wrap: anywhere;
      }
      .hit-snippet {
        font-size: 0.85em;
        color: var(--escurel-muted);
        overflow-wrap: anywhere;
      }
      .count-badge {
        flex-shrink: 0;
        font-variant-numeric: tabular-nums;
        font-size: 0.8em;
        padding: 0 6px;
        border-radius: 999px;
        background: var(--vscode-badge-background, #E2E8F0);
        color: var(--vscode-badge-foreground, #0F172A);
      }
      .doc-toolbar {
        display: flex;
        align-items: center;
        justify-content: space-between;
        flex-wrap: nowrap;
        gap: 8px;
        height: 38px;
        min-height: 38px;
        padding: 0 14px;
        border-bottom: 1px solid var(--escurel-border);
        background: var(--vscode-editor-background, #FFFFFF);
        box-sizing: border-box;
        flex-shrink: 0;
      }
      .doc-path {
        flex: 1 1 120px;
        min-width: 120px;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        font-size: 12.5px;
      }
      .toolbar-actions {
        display: flex;
        align-items: center;
        gap: 6px;
        flex-shrink: 0;
      }
      .toolbar-actions button {
        white-space: nowrap;
        flex-shrink: 0;
      }
      .save-raw {
        height: 26px;
        padding: 0 10px;
        border-radius: 6px;
        font-size: 12px;
        font-weight: 600;
        display: inline-flex;
        align-items: center;
        gap: 5px;
      }
      .unsaved-dot {
        width: 6px;
        height: 6px;
        border-radius: 50%;
        background: var(--vscode-editorWarning-foreground, #F59E0B);
        flex-shrink: 0;
      }
      .system-skills {
        margin-top: 8px;
        border-top: 1px solid var(--escurel-border);
        padding-top: 6px;
      }
      .system-skills > summary {
        cursor: pointer;
        font-size: 0.82em;
        color: var(--escurel-muted);
        padding: 3px 4px;
        user-select: none;
      }
      .item-stack {
        display: flex;
        flex-direction: column;
        align-items: flex-start;
        min-width: 0;
        gap: 1px;
      }
      .item-title {
        display: block;
        max-width: 100%;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        font-weight: 500;
      }
      .edge-link .item-title {
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
        display: block;
        max-width: 100%;
      }
      .item-sub {
        font-size: 0.76em;
        color: var(--escurel-muted);
        max-width: 100%;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }
      .draft-review-wrap {
        padding: 16px 20px 12px;
      }
      .draft-toolbar-row {
        display: flex;
        justify-content: flex-end;
        padding: 8px 20px 0;
      }
      .draft-toolbar-row .context-toggle {
        margin-left: auto;
      }
      .raw-draft-details > summary {
        cursor: pointer;
        font-size: 0.82em;
        font-weight: 600;
        text-transform: uppercase;
        letter-spacing: 0.04em;
        color: var(--escurel-muted);
        margin-bottom: 6px;
      }
      .raw-wrap {
        padding: 16px;
        display: flex;
        flex-direction: column;
        gap: 10px;
        flex: 1;
      }
      .raw-editor {
        width: 100%;
        min-height: 360px;
        flex: 1;
        box-sizing: border-box;
        font-family: var(--vscode-editor-font-family, ui-monospace, SFMono-Regular, monospace);
        font-size: 0.95em;
        color: var(--vscode-input-foreground, #0F172A);
        background: var(--vscode-input-background, #FFFFFF);
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        border-radius: 4px;
        padding: 10px;
      }
      .banner {
        margin: 8px 16px 0;
        padding: 6px 10px;
        border-radius: 4px;
        font-size: 0.9em;
        border: 1px solid var(--escurel-border);
      }
      .banner.error {
        border-color: var(--vscode-errorForeground, #B91C1C);
        color: var(--vscode-errorForeground, #B91C1C);
      }
      .draft-diff {
        padding: 0 20px 20px;
      }
      .draft-diff pre {
        margin: 0;
        padding: 10px;
        border-radius: 4px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-textCodeBlock-background, #F8FAFC);
        overflow: auto;
        white-space: pre-wrap;
      }
      .loading-note {
        padding: 16px;
      }
      .confirm-wrap {
        padding: 8px 16px;
      }
      .page-draft-banner {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        margin: 8px 16px 0;
        padding: 7px 12px;
        border-radius: 7px;
        border: 1px solid color-mix(in srgb, var(--vscode-editorWarning-foreground, #b45309) 45%, transparent);
        background: color-mix(in srgb, var(--vscode-editorWarning-foreground, #b45309) 14%, var(--vscode-editor-background, #ffffff));
        color: var(--vscode-editorWarning-foreground, #92400e);
        font-size: 0.88em;
      }
      .page-draft-banner button {
        border: 1px solid color-mix(in srgb, var(--vscode-editorWarning-foreground, #b45309) 55%, transparent);
        background: var(--vscode-editor-background, #ffffff);
        color: var(--vscode-editorWarning-foreground, #92400e);
        font-weight: 600;
        font-size: 0.9em;
        padding: 3px 10px;
        border-radius: 6px;
        cursor: pointer;
      }
      .page-draft-banner button:hover {
        background: color-mix(in srgb, var(--vscode-editorWarning-foreground, #b45309) 22%, var(--vscode-editor-background, #ffffff));
      }
      .connections-section {
        margin: 12px 16px 24px;
        padding: 14px 16px;
        border: 1px solid var(--escurel-border);
        border-radius: 10px;
        background: var(--vscode-sideBar-background, #f8fafc);
        display: flex;
        flex-direction: column;
        gap: 10px;
      }
      .connections-groups {
        display: grid;
        grid-template-columns: repeat(auto-fit, minmax(210px, 1fr));
        gap: 10px;
      }
      .connection-group {
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        background: var(--vscode-editor-background, #ffffff);
        padding: 8px 10px;
        display: flex;
        flex-direction: column;
        gap: 6px;
      }
      .connection-group-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 6px;
        font-size: 0.8em;
        font-weight: 700;
        text-transform: uppercase;
        letter-spacing: 0.03em;
        color: var(--escurel-muted);
      }
      .connection-link {
        width: 100%;
        text-align: left;
        border: none;
        border-radius: 6px;
        padding: 4px 6px;
        background: transparent;
        color: var(--vscode-foreground, #0f172a);
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 6px;
        font-size: 0.88em;
        cursor: pointer;
      }
      .connection-link:hover {
        background: var(--vscode-list-hoverBackground, #f1f5f9);
      }
      .connection-dir {
        font-size: 0.74em;
        color: var(--escurel-muted);
        flex-shrink: 0;
      }

      /* ── Material Design 3 mobile rules (48×48dp targets, 8dp gaps, rem scaling) ── */
      :host([compact-mobile]) {
        font-size: 1rem;
      }
      .shell.compact-mobile button,
      .shell.compact-mobile summary,
      .shell.compact-mobile .home-btn,
      .shell.compact-mobile .mobile-back-btn,
      .shell.compact-mobile .connection-link {
        min-height: 48px;
        min-width: 48px;
        font-size: 0.875rem;
      }
      .shell.compact-mobile .search input,
      .shell.compact-mobile input[type='search'],
      .shell.compact-mobile input[type='text'] {
        min-height: 48px;
        font-size: 1rem;
        padding: 10px 12px;
        border-radius: 12px;
      }
      .shell.compact-mobile .pane-catalogue {
        font-size: 1rem;
      }
      .shell.compact-mobile .brand-row,
      .shell.compact-mobile .doc-toolbar,
      .shell.compact-mobile .toolbar-actions {
        gap: 8px;
      }
      .shell.compact-mobile .pane-catalogue ul {
        display: flex;
        flex-direction: column;
        gap: 8px;
      }
      .shell.compact-mobile .pane-catalogue .home-btn {
        font-family: var(--font-display, Georgia, serif);
        font-size: 1.25rem;
      }
      .shell.compact-mobile .search-input,
      .shell.compact-mobile .search-hit {
        min-height: 48px;
        font-size: 1rem;
      }
      .shell.compact-mobile .pane-catalogue .chip,
      .shell.compact-mobile .pane-catalogue .section-heading span {
        font-size: 0.75rem;
      }
      .shell.compact-mobile .cat-label,
      .shell.compact-mobile .section-head,
      .shell.compact-mobile .group-head,
      .shell.compact-mobile .chip,
      .shell.compact-mobile .count,
      .shell.compact-mobile .connection-dir {
        font-size: 0.75rem;
      }
      .shell.compact-mobile .row,
      .shell.compact-mobile .group-toggle,
      .shell.compact-mobile .skill-row,
      .shell.compact-mobile .instance-row,
      .shell.compact-mobile .tree-item {
        min-height: 48px;
        padding-top: 10px;
        padding-bottom: 10px;
        font-size: 1rem;
      }
      /* Hide desktop-only raw Markdown & ID-copy actions on phones */
      .shell.compact-mobile .doc-segmented,
      .shell.compact-mobile button.toggle-raw,
      .shell.compact-mobile button[data-action='copy-page-id'] {
        display: none;
      }
    `,
  ];

  private lastTransport: EscurelTransport | undefined;
  private resizeObserver: ResizeObserver | undefined;
  private themeObserver: MutationObserver | undefined;
  private colorSchemeMedia: MediaQueryList | undefined;
  private vizReloadTimer: number | undefined;
  private lastVizTheme: 'light' | 'dark' | undefined;
  private lastVizWidth: number | undefined;
  private inFlightVizKey: string | undefined;
  private vizRequestGeneration = 0;
  /** Raised by every navigation: an answer that belongs to an earlier one is dropped. */
  private loadGeneration = 0;
  private bootstrapGeneration = 0;
  private searchGeneration = 0;
  /** The raw Markdown as it was read, to know whether the editor holds unsaved text. */
  private rawBaseline = '';
  @state() private deciding = false;
  @state() private decidingAction: 'approve' | 'discard' | undefined;
  @state() private confirmDiscard = false;
  @state() private diffError = '';
  @state() private failedSkills: ReadonlySet<string> = new Set();
  @state() private draftsFailed = false;

  private readonly onWindowKeydown = (e: KeyboardEvent): void => {
    if (e.key !== 'Escape') return;
    this.closeOverflowMenus();
    if ((!this.isWideViewport || this.compactMobile) && this.contextOpen) {
      this.contextOpen = false;
    }
  };

  private readonly onColorSchemeChange = (): void => {
    this.scheduleVizRefreshIfChanged();
  };

  override connectedCallback(): void {
    super.connectedCallback();
    window.addEventListener('keydown', this.onWindowKeydown);
    this.updateViewportWidth(this.clientWidth);
    if (typeof ResizeObserver !== 'undefined') {
      this.resizeObserver = new ResizeObserver((entries) => {
        const w = entries[0]?.contentRect?.width ?? this.clientWidth;
        this.updateViewportWidth(w);
        this.scheduleVizRefreshIfChanged(w);
      });
      this.resizeObserver.observe(this);
    }
    if (typeof MutationObserver !== 'undefined') {
      this.themeObserver = new MutationObserver(() => {
        this.scheduleVizRefreshIfChanged();
      });
      this.themeObserver.observe(this, { attributes: true, attributeFilter: ['data-theme'] });
      if (typeof document !== 'undefined' && document.documentElement) {
        this.themeObserver.observe(document.documentElement, {
          attributes: true,
          attributeFilter: ['data-theme'],
        });
      }
    }
    if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
      this.colorSchemeMedia = window.matchMedia('(prefers-color-scheme: dark)');
      this.colorSchemeMedia.addEventListener?.('change', this.onColorSchemeChange);
    }
  }

  override disconnectedCallback(): void {
    window.removeEventListener('keydown', this.onWindowKeydown);
    this.resizeObserver?.disconnect();
    this.resizeObserver = undefined;
    this.themeObserver?.disconnect();
    this.themeObserver = undefined;
    this.colorSchemeMedia?.removeEventListener?.('change', this.onColorSchemeChange);
    this.colorSchemeMedia = undefined;
    if (this.vizReloadTimer !== undefined) {
      window.clearTimeout(this.vizReloadTimer);
      this.vizReloadTimer = undefined;
    }
    super.disconnectedCallback();
  }

  private currentVizOptions(measuredWidth?: number): ExpandVizOptions {
    const rawWidth = measuredWidth ?? this.clientWidth;
    const vizTheme = detectVizTheme(this);
    const vizWidth = bucketVizWidth(rawWidth, this.compactMobile);
    return { renderViz: true, vizTheme, vizWidth };
  }

  private vizKey(opts: ExpandVizOptions): string {
    return `${opts.vizTheme ?? ''}|${opts.vizWidth ?? ''}`;
  }

  private scheduleVizRefreshIfChanged(measuredWidth?: number): void {
    if (this.activeView.kind !== 'page' || !this.activePage) return;
    if (!hasVizBlocks(this.activePage.body)) return;
    const next = this.currentVizOptions(measuredWidth);
    const nextKey = this.vizKey(next);
    const activeKey =
      this.inFlightVizKey ??
      (this.lastVizTheme !== undefined || this.lastVizWidth !== undefined
        ? `${this.lastVizTheme ?? ''}|${this.lastVizWidth ?? ''}`
        : undefined);
    if (nextKey === activeKey) return;
    if (this.vizReloadTimer !== undefined) {
      window.clearTimeout(this.vizReloadTimer);
    }
    this.vizReloadTimer = window.setTimeout(() => {
      this.vizReloadTimer = undefined;
      void this.reloadActivePageViz();
    }, 250);
  }

  private async reloadActivePageViz(): Promise<void> {
    const t = this.transport;
    const view = this.activeView;
    if (
      !t ||
      view.kind !== 'page' ||
      !this.activePage ||
      !hasVizBlocks(this.activePage.body) ||
      this.hasUnsavedRaw ||
      this.saving ||
      this.deciding
    ) {
      return;
    }
    const opts = this.currentVizOptions();
    const nextKey = this.vizKey(opts);
    const activeKey =
      this.inFlightVizKey ??
      (this.lastVizTheme !== undefined || this.lastVizWidth !== undefined
        ? `${this.lastVizTheme ?? ''}|${this.lastVizWidth ?? ''}`
        : undefined);
    if (nextKey === activeKey) return;
    this.inFlightVizKey = nextKey;
    const gen = this.loadGeneration;
    const vizGen = ++this.vizRequestGeneration;
    const page = await t.expand(view.pageId, true, true, opts).catch(() => undefined);
    if (vizGen === this.vizRequestGeneration) {
      this.inFlightVizKey = undefined;
    }
    if (
      !page ||
      gen !== this.loadGeneration ||
      vizGen !== this.vizRequestGeneration ||
      this.hasUnsavedRaw ||
      this.saving
    ) {
      return;
    }
    this.lastVizTheme = opts.vizTheme;
    this.lastVizWidth = opts.vizWidth;
    this.showPage(page, view.pageId);
  }

  private readRailPref(): boolean | undefined {
    try {
      const val = window.localStorage?.getItem(RAIL_PREF_KEY);
      if (val === 'true') return true;
      if (val === 'false') return false;
    } catch {
      // Storage may be blocked in sandboxed frames.
    }
    return undefined;
  }

  private writeRailPref(open: boolean): void {
    try {
      window.localStorage?.setItem(RAIL_PREF_KEY, String(open));
    } catch {
      // Storage may be blocked in sandboxed frames.
    }
  }

  private updateViewportWidth(width: number): void {
    if (width <= 0) return;
    const wide = width >= RAIL_DOCK_MIN_WIDTH;
    if (wide === this.isWideViewport) return;
    this.isWideViewport = wide;
    this.syncRailForView(this.activeView);
  }

  private syncRailForView(view: ActiveView): void {
    if (this.isWideViewport && !this.compactMobile) {
      if (view.kind === 'page' || view.kind === 'skill') {
        this.contextOpen = this.readRailPref() ?? true;
      } else {
        this.contextOpen = false;
      }
    } else {
      this.contextOpen = false;
    }
  }

  private toggleContextRail(): void {
    const next = !this.contextOpen;
    this.contextOpen = next;
    if (this.isWideViewport && !this.compactMobile && (this.activeView.kind === 'page' || this.activeView.kind === 'skill')) {
      this.writeRailPref(next);
    }
  }

  private closeContextRail(): void {
    this.contextOpen = false;
    if (this.isWideViewport && !this.compactMobile && (this.activeView.kind === 'page' || this.activeView.kind === 'skill')) {
      this.writeRailPref(false);
    }
  }

  private backToCatalogue(): void {
    this.mobileDetailOpen = false;
    this.contextOpen = false;
    this.closeOverflowMenus();
  }

  private renderMobileBackButton() {
    return html`<button
      type="button"
      class="mobile-back-btn"
      data-action="mobile-back"
      aria-label="Back to list"
      @click=${() => this.backToCatalogue()}
    >← Back</button>`;
  }

  private closeOverflowMenus(): void {
    for (const d of Array.from(this.renderRoot.querySelectorAll<HTMLDetailsElement>('details.doc-overflow[open]'))) {
      d.open = false;
    }
  }

  private onShellClick(e: Event): void {
    const path = e.composedPath();
    const inOverflow = path.some(
      (n) => n instanceof HTMLElement && n.classList?.contains('doc-overflow'),
    );
    if (!inOverflow) this.closeOverflowMenus();

    if ((!this.isWideViewport || this.compactMobile) && this.contextOpen) {
      const inRail = path.some(
        (n) =>
          n instanceof HTMLElement &&
          (n.classList?.contains('pane-context') || n.dataset?.action === 'toggle-context'),
      );
      if (!inRail) this.contextOpen = false;
    }
  }

  private get hasUnsavedRaw(): boolean {
    return this.rawMode && this.rawContent !== this.rawBaseline;
  }

  /** Leaves whatever is on screen: nothing of the old view may show, or be saved, under the new one. */
  private navigate(view: ActiveView): number {
    this.activeView = view;
    this.mobileDetailOpen = view.kind !== 'home';
    this.confirmDeletePageId = undefined;
    this.rawMode = false;
    this.rawContent = '';
    this.rawBaseline = '';
    this.activePage = undefined;
    this.activePageModel = undefined;
    this.neighbours = undefined;
    this.recentRuns = [];
    this.activeDraft = undefined;
    this.activeDraftDiff = undefined;
    this.diffError = '';
    this.confirmDiscard = false;
    this.errorMessage = '';
    this.statusMessage = '';
    if (this.vizReloadTimer !== undefined) {
      window.clearTimeout(this.vizReloadTimer);
      this.vizReloadTimer = undefined;
    }
    this.inFlightVizKey = undefined;
    this.lastVizTheme = undefined;
    this.lastVizWidth = undefined;
    this.vizRequestGeneration += 1;
    this.syncRailForView(view);
    return ++this.loadGeneration;
  }

  /** Shows an error the host reported (an MCP tool result with `isError`). */
  reportError(message: string): void {
    this.errorMessage = message;
  }

  private showPage(page: ExpandResponse, pageId: string): void {
    const skillId = page.page?.skill ?? pageId.split('/')[1] ?? '';
    const skill = this.skills.find((s) => s.id === skillId) ?? fallbackSkill(skillId);
    this.activePage = page;
    this.activePageModel = buildPageModel(page, skill);
    this.rawContent = page.content ?? page.body ?? '';
    this.rawBaseline = this.rawContent;
  }

  /** A live change on the server: updates the lists and the open page, never text being edited. */
  async refreshLive(): Promise<void> {
    if (!this.transport || this.hasUnsavedRaw || this.saving || this.deciding) return;
    await this.bootstrap({ preserveView: true });
    // Re-check after awaiting bootstrap so an active save/edit/decision never loses its generation.
    if (!this.transport || this.hasUnsavedRaw || this.saving || this.deciding) return;
    const view = this.activeView;
    if (view.kind !== 'page' || !this.activePage) return;
    const gen = this.loadGeneration;
    const vizGen = ++this.vizRequestGeneration;
    const vizOpts = this.currentVizOptions();
    this.inFlightVizKey = this.vizKey(vizOpts);
    const page = await this.transport
      .expand(view.pageId, true, true, vizOpts)
      .catch(() => undefined);
    if (vizGen === this.vizRequestGeneration) {
      this.inFlightVizKey = undefined;
    }
    if (
      !page ||
      gen !== this.loadGeneration ||
      vizGen !== this.vizRequestGeneration ||
      this.hasUnsavedRaw ||
      this.saving ||
      this.deciding
    ) {
      return;
    }
    this.lastVizTheme = vizOpts.vizTheme;
    this.lastVizWidth = vizOpts.vizWidth;
    if (page.content_sha256 !== this.activePage?.content_sha256) {
      this.showPage(page, view.pageId);
    } else {
      const skillId = page.page?.skill ?? view.pageId.split('/')[1] ?? '';
      const skill = this.skills.find((s) => s.id === skillId) ?? fallbackSkill(skillId);
      this.activePage = page;
      this.activePageModel = buildPageModel(page, skill);
    }
  }

  override updated(changed: Map<string | number | symbol, unknown>): void {
    if (changed.has('compactMobile') && (this.compactMobile || changed.get('compactMobile') === true)) {
      this.syncRailForView(this.activeView);
      this.scheduleVizRefreshIfChanged();
    }
    if (changed.has('transport') && this.transport && this.transport !== this.lastTransport) {
      this.lastTransport = this.transport;
      void this.bootstrap();
    }
    if (changed.has('rawMode') && this.rawMode && !customElements.get('escurel-markdown-editor')) {
      void ensureMarkdownEditor().then((loaded) => {
        if (loaded && this.rawMode) this.requestUpdate();
      });
    }
  }

  private emitCountsChanged(): void {
    this.dispatchEvent(
      new CustomEvent<{ drafts: number }>('escurel-counts-changed', {
        detail: { drafts: this.drafts.length },
        bubbles: true,
        composed: true,
      }),
    );
  }

  async bootstrap(options: { preserveView?: boolean } = {}): Promise<void> {
    const t = this.transport;
    if (!t) return;
    const gen = ++this.bootstrapGeneration;
    if (!options.preserveView) this.errorMessage = '';
    try {
      const [tools, skills, rtRes] = await Promise.all([
        t.listTools().catch(() => [] as string[]),
        t.listSkills(),
        t.listRuntimes ? t.listRuntimes().catch(() => ({ runtimes: [] })) : Promise.resolve({ runtimes: [] }),
      ]);
      if (gen !== this.bootstrapGeneration) return;
      this.skills = skills;
      this.runtimes = rtRes.runtimes ?? [];
      this.canListDrafts = tools.includes('list_drafts');
      this.canDeletePage = tools.length === 0 || tools.includes('delete_page');

      const failed = new Set<string>();
      const eagerSkills = this.compactMobile
        ? []
        : skills.filter((s) => !this.isDataFeedSkill(s));
      let draftsFailed = false;
      const [instanceEntries, drafts] = await Promise.all([
        Promise.all(
          eagerSkills.map(async (s) => {
            try {
              const res = await t.listInstances(s.id);
              return [s.id, res.instances] as const;
            } catch {
              failed.add(s.id);
              return [s.id, [] as Instance[]] as const;
            }
          }),
        ),
        this.canListDrafts
          ? t.listDrafts().catch(() => {
              draftsFailed = true;
              return [] as Draft[];
            })
          : Promise.resolve([] as Draft[]),
      ]);
      if (gen !== this.bootstrapGeneration) return;
      this.instancesBySkill = {
        ...this.instancesBySkill,
        ...Object.fromEntries(instanceEntries),
      };
      this.loadedSkills = {
        ...this.loadedSkills,
        ...Object.fromEntries(eagerSkills.map((s) => [s.id, true])),
      };
      this.failedSkills = failed;
      this.drafts = drafts;
      this.draftsFailed = draftsFailed;
      if (this.canListDrafts && !draftsFailed) {
        this.emitCountsChanged();
      }

      this.loaded = true;

      if (!options.preserveView) {
        if (this.initialPageId) {
          await this.openPage(this.initialPageId);
        } else if (this.initialSkillId) {
          this.openSkill(this.initialSkillId);
        } else if (this.initialDraftId) {
          await this.openDraft(this.initialDraftId);
        }
      }
    } catch (err) {
      this.errorMessage = err instanceof Error ? err.message : String(err);
    }
  }

  private isDataFeedSkill(s: Skill): boolean {
    return !isSystemSkillId(s.id) && s.role === 'helper' && s.backend?.kind === 'sql_view';
  }

  private get userSkills(): Skill[] {
    return this.skills
      .filter((s) => !isSystemSkillId(s.id) && !this.isDataFeedSkill(s))
      .sort((a, b) => {
        const ra = a.role === 'report' ? 0 : 1;
        const rb = b.role === 'report' ? 0 : 1;
        return ra - rb;
      });
  }

  private get dataFeedSkills(): Skill[] {
    return this.skills.filter((s) => this.isDataFeedSkill(s));
  }

  private get systemSkills(): Skill[] {
    return this.skills.filter((s) => isSystemSkillId(s.id));
  }

  private instanceLabel(inst: Instance, skillId: string): string {
    const fm = inst.frontmatter ?? {};
    if (typeof fm.title === 'string' && fm.title.trim()) return fm.title.trim();
    if (typeof fm.name === 'string' && fm.name.trim()) return fm.name.trim();
    const slug = pageSlug(inst.page_id, skillId);
    if (typeof fm.description === 'string' && fm.description.trim()) {
      return `${slug} · ${fm.description.trim()}`;
    }
    return slug || (inst.page_id.split('/').pop()?.replace(/\.md$/i, '') ?? inst.page_id);
  }

  private async ensureSkillInstances(skillId: string): Promise<void> {
    const t = this.transport;
    if (!t || this.loadedSkills[skillId] || this.loadingSkills[skillId]) return;
    this.loadingSkills = { ...this.loadingSkills, [skillId]: true };
    try {
      const res = await t.listInstances(skillId);
      this.instancesBySkill = { ...this.instancesBySkill, [skillId]: res.instances };
      this.loadedSkills = { ...this.loadedSkills, [skillId]: true };
      if (this.failedSkills.has(skillId)) {
        const next = new Set(this.failedSkills);
        next.delete(skillId);
        this.failedSkills = next;
      }
    } catch {
      const next = new Set(this.failedSkills);
      next.add(skillId);
      this.failedSkills = next;
    } finally {
      const { [skillId]: _done, ...rest } = this.loadingSkills;
      this.loadingSkills = rest;
    }
  }

  private resolvePageTitle(pageId: string, fallbackTitle?: string): string {
    if (fallbackTitle && fallbackTitle.trim() && fallbackTitle.trim() !== pageId) {
      return fallbackTitle.trim();
    }
    for (const list of Object.values(this.instancesBySkill)) {
      const hit = list.find((inst) => inst.page_id === pageId);
      if (hit) {
        const title = hit.frontmatter?.title ?? hit.frontmatter?.name;
        if (typeof title === 'string' && title.trim()) return title.trim();
      }
    }
    const base = pageId.split('/').pop() ?? pageId;
    return base.replace(/\.md$/i, '');
  }

  /** The instance a link names: a full page id, or a slug within its skill. */
  private findInstance(ref: string, skill?: string): Instance | undefined {
    const lists = skill && this.instancesBySkill[skill] ? [this.instancesBySkill[skill]!] : Object.values(this.instancesBySkill);
    for (const list of lists) {
      const hit = list.find((i) => i.page_id === ref || (skill && pageSlug(i.page_id, skill) === ref));
      if (hit) return hit;
    }
    return undefined;
  }

  private edgeTitle(edge: NeighbourEdge): string {
    return this.resolvePageTitle(this.findInstance(edge.page_id, edge.skill)?.page_id ?? edge.page_id, edge.title);
  }

  /** The gateway names an outbound target by its slug, which only `resolve` turns into a page. */
  private async openEdge(edge: NeighbourEdge): Promise<void> {
    if (!this.isWideViewport || this.compactMobile) this.contextOpen = false;
    if (edge.skill && !edge.page_id.includes('/'))
      await this.openWikilink(`[[${edge.skill}::${edge.page_id}]]`);
    else await this.openPage(edge.page_id);
  }

  private isNewPageDraft(d: Draft): boolean {
    return !d.base_sha256 && !this.findInstance(d.target_page_id);
  }

  private onSearchInput(e: Event): void {
    const value = (e.target as HTMLInputElement).value;
    this.searchQuery = value;
    const gen = ++this.searchGeneration;
    if (this.searchDebounceTimer !== undefined) {
      window.clearTimeout(this.searchDebounceTimer);
      this.searchDebounceTimer = undefined;
    }
    const q = value.trim();
    if (!q || !this.transport) {
      this.searchHits = [];
      this.searching = false;
      return;
    }
    this.searching = true;
    const transport = this.transport;
    const run = async () => {
      try {
        const res = await transport.search(q);
        if (gen === this.searchGeneration) this.searchHits = res.hits;
      } catch (err) {
        if (gen === this.searchGeneration) this.errorMessage = errorText(err);
      } finally {
        if (gen === this.searchGeneration) this.searching = false;
      }
    };
    this.searchDebounceTimer = window.setTimeout(() => {
      this.searchDebounceTimer = undefined;
      void run();
    }, 220);
  }

  private async refreshRecentRunsForPage(pageId: string, gen = this.loadGeneration): Promise<void> {
    const t = this.transport;
    if (!t?.listEvents) return;
    const res = await t
      .listEvents({
        instance_page_id: pageId,
        label_skill: 'escurel:run',
        include_system: true,
        newest_first: true,
        limit: 20,
      })
      .catch(() => ({ events: [] }));
    if (gen !== this.loadGeneration) return;
    this.recentRuns = collectRecentRuns(res.events ?? []);
  }

  async openPage(pageId: string): Promise<void> {
    const t = this.transport;
    if (!t) return;
    if (this.loadingPage && this.inFlightPageId === pageId) return;
    this.inFlightPageId = pageId;
    const gen = this.navigate({ kind: 'page', pageId });
    const vizGen = this.vizRequestGeneration;
    const vizOpts = this.currentVizOptions();
    this.lastVizTheme = vizOpts.vizTheme;
    this.lastVizWidth = vizOpts.vizWidth;
    this.loadingPage = true;
    try {
      const [page, neighbours, runsRes] = await Promise.all([
        t.expand(pageId, true, true, vizOpts),
        t.neighbours(pageId, 'both').catch(() => ({ page_id: pageId, inbound: [], outbound: [] })),
        t.listEvents
          ? t
              .listEvents({
                instance_page_id: pageId,
                label_skill: 'escurel:run',
                include_system: true,
                newest_first: true,
                limit: 20,
              })
              .catch(() => ({ events: [] }))
          : Promise.resolve({ events: [] }),
      ]);
      if (gen !== this.loadGeneration || vizGen !== this.vizRequestGeneration) return;
      this.neighbours = neighbours;
      this.recentRuns = collectRecentRuns(runsRes.events ?? []);
      this.showPage(page, pageId);
    } catch (err) {
      if (gen === this.loadGeneration) this.errorMessage = errorText(err);
    } finally {
      if (gen === this.loadGeneration) {
        this.loadingPage = false;
        this.inFlightPageId = '';
      }
    }
  }

  openSkill(skillId: string): void {
    this.navigate({ kind: 'skill', skillId });
  }

  async openDraft(draftId: string): Promise<void> {
    const t = this.transport;
    if (!t) return;
    const gen = this.navigate({ kind: 'draft', draftId });
    let diffError = '';
    try {
      const [draft, diff] = await Promise.all([
        t.getDraft(draftId),
        t.diffDraft
          ? t.diffDraft(draftId).catch((err: unknown) => {
              diffError = errorText(err);
              return undefined;
            })
          : Promise.resolve(undefined),
      ]);
      if (gen !== this.loadGeneration) return;
      this.activeDraft = draft;
      this.activeDraftDiff = diff;
      this.diffError = diffError;
    } catch (err) {
      if (gen === this.loadGeneration) this.errorMessage = errorText(err);
    }
  }

  async openWikilink(wikilink: string): Promise<void> {
    const t = this.transport;
    if (!t || this.loadingLink) return;
    const gen = this.loadGeneration;
    this.loadingLink = true;
    try {
      const resolved = await t.resolve(wikilink);
      if (gen !== this.loadGeneration) return;
      if (resolved.exists && resolved.page?.page_id) {
        await this.openPage(resolved.page.page_id);
      } else {
        this.errorMessage = `Unresolved wikilink: ${wikilink}`;
      }
    } catch (err) {
      this.errorMessage = err instanceof Error ? err.message : String(err);
    } finally {
      this.loadingLink = false;
    }
  }

  private async saveRaw(): Promise<void> {
    const t = this.transport;
    const page = this.activePage;
    if (!t || !page?.page?.page_id) return;
    const gen = this.loadGeneration;
    this.saving = true;
    this.vizRequestGeneration += 1;
    this.inFlightVizKey = undefined;
    this.errorMessage = '';
    this.statusMessage = '';
    try {
      const skill = this.skills.find((s) => s.id === page.page?.skill);
      const res = await t.updatePage(
        page.page.page_id,
        this.rawContent,
        page.content_sha256 ?? '',
        skill?.autonomy,
      );
      if (gen !== this.loadGeneration) return;
      if (res.held_for_review) {
        this.rawBaseline = this.rawContent;
        this.statusMessage = 'Change held for review as a pending draft.';
      } else {
        const vizGen = ++this.vizRequestGeneration;
        const vizOpts = this.currentVizOptions();
        this.inFlightVizKey = this.vizKey(vizOpts);
        const refreshed = await t.expand(page.page.page_id, true, true, vizOpts);
        if (vizGen === this.vizRequestGeneration) {
          this.inFlightVizKey = undefined;
        }
        if (gen !== this.loadGeneration || vizGen !== this.vizRequestGeneration) return;
        this.lastVizTheme = vizOpts.vizTheme;
        this.lastVizWidth = vizOpts.vizWidth;
        this.showPage(refreshed, page.page.page_id);
        this.statusMessage = `Saved${res.new_version ? ` (${res.new_version})` : ''}.`;
      }
    } catch (err) {
      this.inFlightVizKey = undefined;
      if (gen === this.loadGeneration) this.errorMessage = errorText(err);
    } finally {
      this.saving = false;
    }
  }

  /** One decision at a time: a second click while the first is on its way does nothing. */
  private async decideDraft(
    draft: Draft,
    decision: 'approve' | 'discard',
    editedContent?: string,
  ): Promise<void> {
    if (!this.transport || this.deciding) return;
    const gen = this.loadGeneration;
    const title = draftTitle(draft);
    this.deciding = true;
    this.decidingAction = decision;
    this.confirmDiscard = false;
    this.errorMessage = '';
    try {
      const res =
        decision === 'approve'
          ? await this.transport.promoteDraft(
              draft.draft_id,
              editedContent ? { content: editedContent } : undefined,
            )
          : await this.transport.discardDraft(draft.draft_id);
      if ((res as { ok?: boolean } | undefined)?.ok === false)
        throw new Error(
          draftDecisionError(
            res,
            `The draft could not be ${decision === 'approve' ? 'approved' : 'rejected'}.`,
          ),
        );
      this.drafts = this.drafts.filter((d) => d.draft_id !== draft.draft_id);
      this.emitCountsChanged();
      if (gen === this.loadGeneration) this.navigate({ kind: 'home' });
      this.statusMessage = `${decision === 'approve' ? 'Approved' : 'Rejected'}: ${title}`;
      await this.bootstrap({ preserveView: true });
    } catch (err) {
      this.errorMessage = errorText(err);
    } finally {
      this.deciding = false;
      this.decidingAction = undefined;
    }
  }

  private toggleSkillExpanded(skillId: string): void {
    const nextExpanded = !this.expandedSkills[skillId];
    this.expandedSkills = {
      ...this.expandedSkills,
      [skillId]: nextExpanded,
    };
    if (nextExpanded) {
      void this.ensureSkillInstances(skillId);
    }
  }

  private buildOverview(): OverviewView {
    const userSkills = this.userSkills;
    const tiles: OverviewTile[] = [
      {
        id: 'open',
        title: 'Skills',
        tone: 'neutral',
        headline: `${userSkills.length} skill${userSkills.length === 1 ? '' : 's'}`,
        empty: 'No skills loaded yet.',
        items: userSkills.slice(0, 6).map((s) => ({
          key: `skill:${s.id}`,
          label: s.title ?? s.id,
          detail: s.summary ?? s.description,
          tone: 'neutral',
        })),
      },
    ];
    if (this.canListDrafts) {
      tiles.push({
        id: 'decisions',
        title: 'Pending Drafts',
        tone: this.drafts.length || this.draftsFailed ? 'attention' : 'ok',
        headline: this.draftsFailed
          ? 'Could not load drafts'
          : this.drafts.length
          ? `${this.drafts.length} waiting for review`
          : 'All caught up',
        empty: this.draftsFailed ? 'Refresh to try again.' : 'No drafts waiting for review.',
        items: this.drafts.map((d) => ({
          key: `draft:${d.draft_id}`,
          label: draftTitle(d),
          detail: `${this.isNewPageDraft(d) ? 'New page' : 'Update'} · ${d.reason ?? d.target_page_id}`,
          tone: 'attention',
        })),
      });
    }
    return {
      updatedAt: new Date().toISOString(),
      focusOn: false,
      tiles,
    };
  }

  private focusRailForSkill(skill: string, mode: 'run' | 'plan' = 'run'): void {
    this.contextOpen = true;
    void this.updateComplete.then(() => {
      const rail = this.renderRoot.querySelector<EscurelRunRail>('escurel-run-rail');
      rail?.prefillSkill(skill, mode);
    });
  }

  private async copyPageId(pageId: string): Promise<void> {
    this.closeOverflowMenus();
    try {
      await navigator.clipboard?.writeText(pageId);
    } catch {
      // Clipboard API may be unavailable in headless tests.
    }
    this.statusMessage = `Copied page ID: ${pageId}`;
  }

  /** What a page may offer here: what the explorer does itself, plus what its host does. */
  private get pageCapabilities(): HostCapabilities {
    return [
      'show-raw',
      'open-wikilink',
      'open-page',
      'view-skill',
      'start-skill',
      'refresh',
      ...this.hostCapabilities,
    ];
  }

  private askHost(name: string, detail: Record<string, string>): void {
    if (!hostCan(this.hostCapabilities, name)) return;
    this.dispatchEvent(
      new CustomEvent(`escurel-${name}`, { detail, bubbles: true, composed: true }),
    );
  }

  private onPageMessage(e: CustomEvent<WebviewToHost>): void {
    const m = e.detail;
    if (m.type === 'show-runs') {
      const pageId = this.activePage?.page?.page_id;
      if (pageId) this.askHost('show-runs', { pageId });
    } else if (m.type === 'open-run') {
      this.askHost('open-run', { runId: m.runId });
    } else if (m.type === 'open-thread') {
      this.askHost('open-thread', { rootEventId: m.rootEventId });
    } else if (m.type === 'refresh') {
      if (this.activeView.kind === 'page') void this.openPage(this.activeView.pageId);
    } else if (m.type === 'show-raw') {
      this.rawMode = true;
    } else if (m.type === 'open-wikilink') {
      void this.openWikilink(m.wikilink);
    } else if (m.type === 'open-page' || (m as { pageId?: string }).pageId) {
      const target = (m as { pageId?: string }).pageId;
      if (target) void this.openPage(target);
    } else if (m.type === 'view-skill') {
      const skillId = m.skill || this.activePage?.page?.skill;
      if (skillId) this.openSkill(skillId);
    } else if (m.type === 'start-skill') {
      const mode = m.mode === 'plan' ? 'plan' : 'run';
      this.focusRailForSkill(m.skill, mode);
    }
  }

  private onOverviewMessage(e: CustomEvent<{ type: string; key?: string }>): void {
    const m = e.detail;
    if (m.type === 'refresh') {
      void this.bootstrap();
    } else if (m.type === 'open' && m.key) {
      if (m.key.startsWith('skill:')) this.openSkill(m.key.slice('skill:'.length));
      else if (m.key.startsWith('draft:')) void this.openDraft(m.key.slice('draft:'.length));
      else if (m.key.startsWith('page:')) void this.openPage(m.key.slice('page:'.length));
    }
  }

  private renderSkillItem(skill: Skill) {
    const items = this.instancesBySkill[skill.id] ?? [];
    const expanded = Boolean(this.expandedSkills[skill.id]);
    const isActive = this.activeView.kind === 'skill' && this.activeView.skillId === skill.id;
    const isLoaded = Boolean(this.loadedSkills[skill.id]);
    const isLoading = Boolean(this.loadingSkills[skill.id]);
    const badge = this.failedSkills.has(skill.id)
      ? '—'
      : isLoading
        ? '…'
        : isLoaded
          ? String(items.length)
          : this.isDataFeedSkill(skill)
            ? 'feed'
            : '›';
    const skillLabel = skill.title ?? skill.id;
    return html`
      <li class="skill-group">
        <button
          class=${`skill-row ${isActive ? 'active' : ''}`}
          title=${skillLabel}
          aria-expanded=${expanded ? 'true' : 'false'}
          @click=${() => {
            this.toggleSkillExpanded(skill.id);
            this.openSkill(skill.id);
          }}
        >
          <span class="skill-label">
            <span class="skill-chevron" aria-hidden="true">${expanded ? '▾' : '▸'}</span>
            <span class="row-ellipsis">${skillLabel}</span>
          </span>
          <span class="count-badge">${badge}</span>
        </button>
        ${expanded
          ? html`
              <ul class="list instance-list">
                ${isLoading && !items.length
                  ? html`<li class="loading-row" style="list-style:none;">
                      <escurel-loading-state
                        variant="inline"
                        label="Loading notes…"
                        .active=${true}
                        @escurel-retry=${() => void this.ensureSkillInstances(skill.id)}
                      ></escurel-loading-state>
                    </li>`
                  : items.map((inst) => {
                      const instActive =
                        this.activeView.kind === 'page' &&
                        this.activeView.pageId === inst.page_id;
                      const label = this.instanceLabel(inst, skill.id);
                      return html`
                        <li>
                          <button
                            class=${`instance-row ${instActive ? 'active' : ''}`}
                            title=${label}
                            @click=${() => void this.openPage(inst.page_id)}
                          >
                            <span class="row-ellipsis">${label}</span>
                          </button>
                        </li>
                      `;
                    })}
              </ul>
            `
          : nothing}
      </li>
    `;
  }

  private renderDraftsSection(urgent = false) {
    if (!this.showDraftsInSidebar || !this.canListDrafts) return nothing;
    return html`
      <section class=${`drafts-section${urgent ? ' is-urgent' : ''}`}>
        <div class="section-heading">
          <span>Pending Drafts</span>
          <span class="count-badge">${this.draftsFailed ? '—' : this.drafts.length}</span>
        </div>
        ${this.drafts.length
          ? html`
              <ul class="list">
                ${this.drafts.map((d) => {
                  const dActive =
                    this.activeView.kind === 'draft' &&
                    this.activeView.draftId === d.draft_id;
                  const author = d.author === 'anonymous' ? 'Local agent' : d.author;
                  const fullTitle = draftTitle(d);
                  const shortDate = formatShortDate(d.created_at);
                  const fullDate = formatDateTime(d.created_at);
                  return html`
                    <li>
                      <button
                        class=${`draft-item ${dActive ? 'active' : ''}`}
                        title=${`${fullTitle}\n${d.target_page_id}`}
                        @click=${() => void this.openDraft(d.draft_id)}
                      >
                        <span class="draft-item-meta">
                          <span class="tag">${this.isNewPageDraft(d) ? 'New' : 'Update'}</span>
                          <span class="item-sub" title=${fullDate}
                            >${[author, shortDate].filter(Boolean).join(' · ')}</span
                          >
                        </span>
                        <span class="draft-item-title">${fullTitle}</span>
                      </button>
                    </li>
                  `;
                })}
              </ul>
            `
          : html`<p class="muted">
              ${this.draftsFailed ? 'Drafts could not be loaded.' : 'No pending drafts.'}
            </p>`}
      </section>
    `;
  }

  private renderCatalogue() {
    const userSkills = this.userSkills;
    const dataFeedSkills = this.dataFeedSkills;
    const systemSkills = this.systemSkills;
    const activeIsFeed =
      this.activeView.kind === 'skill' &&
      dataFeedSkills.some((s) => s.id === (this.activeView as { skillId: string }).skillId);
    const activeIsSystem =
      this.activeView.kind === 'skill' && isSystemSkillId(this.activeView.skillId);
    const hasPendingDrafts =
      this.showDraftsInSidebar && this.canListDrafts && this.drafts.length > 0;
    return html`
      <aside class="pane-catalogue" aria-label="Knowledge catalogue">
        ${this.compactMobile
          ? nothing
          : html`<div class="brand-row">
              <button
                class="home-btn"
                @click=${() => {
                  this.navigate({ kind: 'home' });
                }}
              >
                Escurel Explorer
              </button>
              <span class="chip">${userSkills.length}</span>
            </div>`}

        <input
          class="search-input"
          type="search"
          placeholder=${this.compactMobile ? 'Search notes…' : 'Search knowledge…'}
          aria-label=${this.compactMobile ? 'Search notes' : 'Search knowledge'}
          .value=${this.searchQuery}
          @input=${this.onSearchInput}
        />

        ${this.searchQuery.trim()
          ? html`
              <section>
                <div class="section-heading">
                  <span>Search results</span>
                  ${this.searching
                    ? html`<escurel-loading-state variant="inline" label="Searching…" .active=${true}></escurel-loading-state>`
                    : html`<span>${this.searchHits.length}</span>`}
                </div>
                ${this.searching
                  ? html`<escurel-loading-state
                      variant="list"
                      label="Searching notes…"
                      .rows=${2}
                      .active=${true}
                    ></escurel-loading-state>`
                  : this.searchHits.length
                    ? this.searchHits.map(
                      (hit) => {
                        const fm = hit.frontmatter_excerpt as Record<string, unknown> | undefined;
                        const fmTitle =
                          typeof fm?.title === 'string' && fm.title.trim()
                            ? fm.title.trim()
                            : typeof fm?.name === 'string' && fm.name.trim()
                              ? fm.name.trim()
                              : '';
                        const rawSlug = (hit.slug ?? hit.page_id ?? '').replace(/\\/g, '/').split('/').pop() ?? '';
                        const cleanSlug = rawSlug
                          .replace(/\.md$/i, '')
                          .replace(/[_-]+/g, ' ')
                          .replace(/\s+/g, ' ')
                          .trim();
                        const niceTitle =
                          fmTitle ||
                          (cleanSlug ? cleanSlug.charAt(0).toUpperCase() + cleanSlug.slice(1) : hit.page_id);
                        return html`
                        <button
                          class="search-hit"
                          @click=${() => void this.openPage(hit.page_id)}
                        >
                          <span class="hit-title">${niceTitle}</span>
                          <span class="hit-snippet">${hit.snippet}</span>
                        </button>
                      `;
                      },
                    )
                  : html`<p class="muted">${this.compactMobile ? 'No matching notes.' : 'No matching pages.'}</p>`}
              </section>
            `
          : nothing}

        ${hasPendingDrafts ? this.renderDraftsSection(true) : nothing}

        <section>
          <div class="section-heading"><span>${this.compactMobile ? 'Collections' : 'Skills'}</span></div>
          ${!this.loaded && !this.errorMessage
            ? html`<escurel-loading-state
                variant="list"
                label="Loading notes…"
                .rows=${3}
                .active=${true}
                @escurel-retry=${() => void this.bootstrap()}
              ></escurel-loading-state>`
            : html`<ul class="list">
                ${userSkills.map((skill) => this.renderSkillItem(skill))}
              </ul>`}
          ${dataFeedSkills.length
            ? html`
                <details class="system-skills data-feeds" ?open=${activeIsFeed}>
                  <summary>Data feeds (${dataFeedSkills.length})</summary>
                  <ul class="list">
                    ${dataFeedSkills.map((skill) => this.renderSkillItem(skill))}
                  </ul>
                </details>
              `
            : nothing}
          ${systemSkills.length
            ? html`
                <details class="system-skills" ?open=${activeIsSystem}>
                  <summary>System skills (${systemSkills.length})</summary>
                  <ul class="list">
                    ${systemSkills.map((skill) => this.renderSkillItem(skill))}
                  </ul>
                </details>
              `
            : nothing}
        </section>

        ${hasPendingDrafts ? nothing : this.renderDraftsSection(false)}
      </aside>
    `;
  }

  private renderDocument() {
    const view = this.activeView;
    const banners = html`
      ${this.errorMessage
        ? html`<div class="banner error" role="alert">${this.errorMessage}</div>`
        : nothing}
      ${this.statusMessage
        ? html`<div class="banner" role="status">${this.statusMessage}</div>`
        : nothing}
    `;

    if (view.kind === 'home') {
      return html`
        <main class="pane-document">
          ${this.deciding
            ? html`<div
                class="escurel-progress-bar"
                role="progressbar"
                aria-label=${this.decidingAction === 'discard' ? 'Rejecting draft…' : 'Approving draft…'}
              ></div>`
            : nothing}
          <div class="doc-measure">
            ${banners}
            <escurel-overview
              .view=${this.loaded ? this.buildOverview() : undefined}
              .hostCapabilities=${['refresh', 'open']}
              @escurel-message=${this.onOverviewMessage}
            ></escurel-overview>
          </div>
        </main>
      `;
    }

    if (view.kind === 'skill') {
      const skill = this.skills.find((s) => s.id === view.skillId);
      const model = skill
        ? buildSkillPageModel(skill, this.instancesBySkill[skill.id] ?? [], [])
        : undefined;
      const skillPageId = `markdown/skills/${view.skillId}.md`;
      const deletable = this.isPageDeletable(view);
      return html`
        <main class="pane-document">
          <div class="doc-toolbar">
            ${this.renderMobileBackButton()}
            <span class="muted doc-path" title=${skillPageId}>Skills / ${skill?.title ?? view.skillId}</span>
            <div class="toolbar-actions">
              <details class="doc-overflow">
                <summary aria-label="More actions" title="More actions">⋯</summary>
                <div class="doc-overflow-menu" role="menu">
                  <button
                    type="button"
                    role="menuitem"
                    data-action="copy-page-id"
                    @click=${() => void this.copyPageId(skillPageId)}
                  >
                    Copy page ID
                  </button>
                  ${deletable
                    ? html`<button
                        type="button"
                        role="menuitem"
                        class="danger"
                        data-action="delete-page"
                        ?disabled=${this.deleting}
                        @click=${() => {
                          this.closeOverflowMenus();
                          this.confirmDeletePageId =
                            this.confirmDeletePageId === skillPageId ? undefined : skillPageId;
                        }}
                      >
                        Delete…
                      </button>`
                    : nothing}
                </div>
              </details>
              <button
                type="button"
                class="context-toggle"
                data-action="toggle-context"
                aria-expanded=${this.contextOpen ? 'true' : 'false'}
                aria-label="Toggle run and info rail"
                title="Toggle run & info rail"
                @click=${() => this.toggleContextRail()}
              >
                ${railToggleIcon()}
              </button>
            </div>
          </div>
          ${this.confirmDeletePageId === skillPageId
            ? html`<div class="confirm-wrap">
                ${confirmRow(
                  {
                    message: `Delete skill "${skill?.title || view.skillId}"?`,
                    button: 'Delete skill',
                    detail: 'Only skills with no remaining records can be deleted.',
                  },
                  () =>
                    void this.executeDeletePage(
                      skillPageId,
                      skill?.title || view.skillId,
                      'skill',
                    ),
                  () => {
                    this.confirmDeletePageId = undefined;
                  },
                  { busy: this.deleting, busyLabel: 'Deleting…' },
                )}
              </div>`
            : nothing}
          <div class="doc-measure">
            ${banners}
            <escurel-skill-page
              .model=${model}
              .hostCapabilities=${['open-page', 'start-skill']}
              @escurel-message=${(e: CustomEvent<{ type: string; pageId?: string; skill?: string; mode?: string }>) => {
                if (e.detail.type === 'open-page' && e.detail.pageId) {
                  void this.openPage(e.detail.pageId);
                } else if (e.detail.type === 'start-skill' && e.detail.skill) {
                  this.focusRailForSkill(e.detail.skill, e.detail.mode === 'plan' ? 'plan' : 'run');
                }
              }}
            ></escurel-skill-page>
          </div>
        </main>
      `;
    }

    if (view.kind === 'draft') {
      const draft = this.activeDraft;
      const live = draft ? this.findInstance(draft.target_page_id) : undefined;
      const liveTitle = live ? this.resolvePageTitle(live.page_id) : undefined;
      const brief = draft ? buildApprovalBrief(draft, this.activeDraftDiff, liveTitle) : undefined;
      const hasBodyPreview = Boolean(brief?.renderedBody);
      const showTruncatedWarning = Boolean(brief?.truncated && !(brief.isNewPage && hasBodyPreview));
      const displayAuthor = draft?.author === 'anonymous' ? 'Local agent' : (draft?.author ?? '');
      return html`
        <main class="pane-document">
          ${this.deciding
            ? html`<div
                class="escurel-progress-bar"
                role="progressbar"
                aria-label=${this.decidingAction === 'discard' ? 'Rejecting draft…' : 'Approving draft…'}
              ></div>`
            : nothing}
          <div class="doc-measure">
          ${banners}
          ${draft && brief
            ? html`
                <div class="draft-toolbar-row">
                  ${this.renderMobileBackButton()}
                  <button
                    type="button"
                    class="context-toggle"
                    data-action="toggle-context"
                    aria-expanded=${this.contextOpen ? 'true' : 'false'}
                    aria-label="Toggle info rail"
                    title="Toggle info rail"
                    @click=${() => this.toggleContextRail()}
                  >
                    ${railToggleIcon()}
                  </button>
                </div>
                <div class="draft-review-wrap">
                  <escurel-draft-review
                    .draft=${draft}
                    .diff=${this.activeDraftDiff}
                    .targetTitle=${liveTitle}
                    .diffError=${this.diffError}
                    .compactMobile=${this.compactMobile}
                    .busy=${this.deciding}
                    .busyAction=${this.decidingAction}
                    @draft-approve=${(e: CustomEvent<DraftApproveEventDetail>) =>
                      void this.decideDraft(e.detail.draft, 'approve', e.detail.editedContent)}
                    @draft-discard=${(e: CustomEvent<DraftDiscardEventDetail>) => {
                      if (this.compactMobile) {
                        void this.decideDraft(e.detail.draft, 'discard');
                      } else {
                        this.confirmDiscard = true;
                      }
                    }}
                  ></escurel-draft-review>
                </div>
                ${this.confirmDiscard
                  ? html`<div class="confirm-wrap">
                      ${confirmRow(
                        {
                          message: 'Reject this draft?',
                          detail: 'The proposed change is dropped. The current page stays as it is.',
                          button: 'Reject draft',
                        },
                        () => void this.decideDraft(draft, 'discard'),
                        () => {
                          this.confirmDiscard = false;
                        },
                        { busy: this.deciding && this.decidingAction === 'discard', busyLabel: 'Rejecting…' },
                      )}
                    </div>`
                  : nothing}
                ${showTruncatedWarning
                  ? html`<div class="banner" role="note">
                      Preview shortened. The full proposed text is below.
                    </div>`
                  : nothing}
                <div class="draft-diff">
                  <details
                    class="raw-draft-details"
                    ?open=${!this.activeDraftDiff || (!brief.keyFields.length && !brief.blockChanges.length && !hasBodyPreview) || showTruncatedWarning}
                  >
                    <summary>Raw proposed Markdown &amp; technical details</summary>
                    <escurel-review-preview
                      .view=${{
                        sections: [
                          {
                            id: 'draft-summary',
                            title: 'Technical summary',
                            blocks: [
                              {
                                type: 'facts',
                                rows: [
                                  { label: 'Target', value: draft.target_page_id },
                                  { label: 'Draft ID', value: draft.draft_id },
                                  { label: 'Author', value: displayAuthor },
                                  { label: 'Status', value: draft.status },
                                  ...(draft.base_sha256
                                    ? [{ label: 'Base SHA', value: draft.base_sha256.slice(0, 16) }]
                                    : []),
                                  ...(brief.boilerplateFields.length
                                    ? [
                                        {
                                          label: 'Metadata',
                                          value: brief.boilerplateFields
                                            .map((b) => `${b.key}: ${b.toText ?? b.fromText ?? ''}`)
                                            .join(' · '),
                                        },
                                      ]
                                    : []),
                                ],
                              },
                            ],
                          },
                        ],
                        actions: [],
                        forms: [],
                      }}
                    ></escurel-review-preview>
                    <pre>${draft.content}</pre>
                  </details>
                </div>
              `
            : this.errorMessage
              ? nothing
              : html`<p class="muted loading-note">Loading draft…</p>`}
          </div>
        </main>
      `;
    }

    // Active page view
    const pageBusy = this.loadingPage || this.saving || this.deleting;
    const pageBusyLabel = this.saving
      ? 'Saving changes…'
      : this.deleting
        ? 'Deleting record…'
        : 'Loading page…';
    const pageSkillId = this.activePage?.page?.skill ?? view.pageId.split('/')[1] ?? '';
    const pageSkillObj = this.skills.find((s) => s.id === pageSkillId);
    const breadcrumb = this.rawMode
      ? 'Editing Markdown'
      : `${pageSkillObj?.title ?? (pageSkillId || 'Record')} / ${pageFile(view.pageId)}`;
    const deletable = this.isPageDeletable(view);
    return html`
      <main class="pane-document">
        ${this.loadingLink || pageBusy
          ? html`<escurel-loading-state
              variant="bar"
              label=${this.loadingLink ? 'Opening link…' : pageBusyLabel}
              .active=${true}
            ></escurel-loading-state>`
          : nothing}
        <div class="doc-toolbar">
          ${this.renderMobileBackButton()}
          <span class="muted doc-path" title=${view.pageId}>${breadcrumb}</span>
          <div class="toolbar-actions">
            ${this.activePage
              ? html`<div class="doc-segmented" role="group" aria-label="View mode">
                  <button
                    type="button"
                    data-mode="read"
                    aria-pressed=${!this.rawMode ? 'true' : 'false'}
                    @click=${() => {
                      this.rawMode = false;
                    }}
                  >
                    Read
                  </button>
                  <button
                    type="button"
                    class="toggle-raw"
                    data-mode="edit"
                    aria-pressed=${this.rawMode ? 'true' : 'false'}
                    @click=${() => {
                      this.rawMode = true;
                    }}
                  >
                    Edit
                  </button>
                </div>`
              : nothing}
            ${this.rawMode && this.activePage
              ? html`
                  <button
                    type="button"
                    class="primary save-raw"
                    data-action="save-raw"
                    ?disabled=${this.saving}
                    title=${this.hasUnsavedRaw ? 'Save unsaved changes (Cmd/Ctrl+S)' : 'Save changes'}
                    @click=${() => void this.saveRaw()}
                  >
                    ${this.saving
                      ? html`<span class="escurel-spinner" aria-hidden="true"></span>Saving…`
                      : html`Save${this.hasUnsavedRaw ? html`<span class="unsaved-dot" aria-label="Unsaved changes"></span>` : nothing}`}
                  </button>
                `
              : nothing}
            <details class="doc-overflow">
              <summary aria-label="More actions" title="More actions">⋯</summary>
              <div class="doc-overflow-menu" role="menu">
                <button
                  type="button"
                  role="menuitem"
                  data-action="copy-page-id"
                  @click=${() => void this.copyPageId(view.pageId)}
                >
                  Copy page ID
                </button>
                ${deletable
                  ? html`<button
                      type="button"
                      role="menuitem"
                      class="danger"
                      data-action="delete-page"
                      ?disabled=${this.deleting}
                      @click=${() => {
                        this.closeOverflowMenus();
                        this.confirmDeletePageId =
                          this.confirmDeletePageId === view.pageId ? undefined : view.pageId;
                      }}
                    >
                      Delete…
                    </button>`
                  : nothing}
              </div>
            </details>
            <button
              type="button"
              class="context-toggle"
              data-action="toggle-context"
              aria-expanded=${this.contextOpen ? 'true' : 'false'}
              aria-label="Toggle run and info rail"
              title="Toggle run & info rail"
              @click=${() => this.toggleContextRail()}
            >
              ${railToggleIcon()}
            </button>
          </div>
        </div>
        ${this.confirmDeletePageId === view.pageId
          ? html`<div class="confirm-wrap">
              ${confirmRow(
                {
                  message: `Delete "${this.resolvePageTitle(view.pageId, this.activePageModel?.title)}"?`,
                  button: 'Delete',
                  detail: 'Removes this record from Explore and search (archived in history).',
                },
                () =>
                  void this.executeDeletePage(
                    view.pageId,
                    this.resolvePageTitle(view.pageId, this.activePageModel?.title),
                    'page',
                    this.activePage?.page?.skill,
                  ),
                () => {
                  this.confirmDeletePageId = undefined;
                },
                { busy: this.deleting, busyLabel: 'Deleting…' },
              )}
            </div>`
          : nothing}
        ${banners}
        ${this.renderPageDraftBanner(view.pageId)}
        ${this.rawMode
          ? html`
              <div class="raw-wrap">
                ${customElements.get('escurel-markdown-editor')
                  ? html`<escurel-markdown-editor
                      class="raw-editor-enhanced"
                      .value=${this.rawContent}
                      .skillSchema=${pageSkillObj}
                      .skills=${this.skills}
                      .pages=${this.knownEditorPages()}
                      .renderedViz=${this.activePage?.rendered_viz}
                      .dirty=${this.hasUnsavedRaw}
                      @escurel-change=${(e: CustomEvent<{ value: string }>) => {
                        this.rawContent = e.detail.value;
                      }}
                      @escurel-save=${() => void this.saveRaw()}
                    ></escurel-markdown-editor>`
                  : html`<textarea
                      class="raw-editor"
                      aria-label="Raw Markdown editor"
                      .value=${this.rawContent}
                      @input=${(e: Event) => {
                        this.rawContent = (e.target as HTMLTextAreaElement).value;
                      }}
                    ></textarea>`}
              </div>
            `
          : this.loadingPage && !this.activePage
            ? html`<p class="muted loading-note"><span class="escurel-spinner" aria-hidden="true"></span>Loading page…</p>`
            : this.errorMessage && !this.activePageModel
              ? nothing
              : html`
              <div class="doc-measure">
                <escurel-page-as-ui
                  .model=${this.activePageModel}
                  .hostCapabilities=${this.pageCapabilities}
                  .hideViewToggle=${true}
                  .hasSideRail=${true}
                  @escurel-message=${this.onPageMessage}
                ></escurel-page-as-ui>
                ${this.renderConnectionsSection()}
              </div>
            `}
      </main>
    `;
  }

  private knownEditorPages(): EditorPageSummary[] {
    const out: EditorPageSummary[] = [];
    const seen = new Set<string>();
    for (const [skill, list] of Object.entries(this.instancesBySkill)) {
      for (const inst of list) {
        if (seen.has(inst.page_id)) continue;
        seen.add(inst.page_id);
        const rawTitle = inst.frontmatter?.title ?? inst.frontmatter?.name;
        const title = typeof rawTitle === 'string' && rawTitle.trim() ? rawTitle.trim() : undefined;
        out.push({
          pageId: inst.page_id,
          skill: inst.skill || skill,
          id: pageSlug(inst.page_id, inst.skill || skill),
          ...(title ? { title } : {}),
        });
      }
    }
    return out;
  }

  private inferEdgeSkill(edge: NeighbourEdge): string {
    const normPath = edge.page_id.trim().replace(/\\/g, '/');
    const fromPath = pageSkill(normPath);
    if (fromPath) return fromPath;
    if (edge.skill && edge.skill.trim()) return edge.skill.trim();
    const parts = normPath.split('/').filter(Boolean);
    const instIdx = parts.indexOf('instances');
    if (instIdx >= 0 && parts[instIdx + 1]) return parts[instIdx + 1]!;
    return 'other';
  }

  private connectionDedupKey(edge: NeighbourEdge): string {
    const normPath = edge.page_id.trim().replace(/\\/g, '/');
    const skill = this.inferEdgeSkill(edge);
    const slug = pageSlug(normPath.replace(/\.md$/i, ''), skill);
    return `${skill}::${slug}`.toLowerCase().trim();
  }

  private renderPageDraftBanner(pageId: string) {
    const matching = this.drafts.filter((d) => d.target_page_id === pageId);
    if (!matching.length) return nothing;
    const count = matching.length;
    const targetDraft = matching[0]!;
    return html`
      <div class="page-draft-banner" data-page-draft-banner role="status">
        <span>
          ${count} pending draft${count === 1 ? '' : 's'} for this page — Review in Inbox
        </span>
        <button
          type="button"
          data-action="open-inbox-draft"
          @click=${() =>
            this.dispatchEvent(
              new CustomEvent<{ draftId: string }>('escurel-open-inbox-draft', {
                detail: { draftId: targetDraft.draft_id },
                bubbles: true,
                composed: true,
              }),
            )}
        >
          Review in Inbox
        </button>
      </div>
    `;
  }

  private renderConnectionsSection() {
    const inbound = this.neighbours?.inbound ?? [];
    const outbound = this.neighbours?.outbound ?? [];
    if (!inbound.length && !outbound.length) return nothing;

    type ConnectionEntry = {
      edge: NeighbourEdge;
      hasInbound: boolean;
      hasOutbound: boolean;
    };
    const pathRank = (pageId: string): number => {
      const norm = pageId.trim().replace(/\\/g, '/');
      if (norm.startsWith('markdown/')) return 2;
      if (norm.includes('/')) return 1;
      return 0;
    };
    const mergeEdge = (current: NeighbourEdge, incoming: NeighbourEdge): NeighbourEdge => {
      const preferred = pathRank(incoming.page_id) > pathRank(current.page_id) ? incoming : current;
      const other = preferred === incoming ? current : incoming;
      const title = preferred.title || other.title;
      const skill = pageSkill(preferred.page_id.trim().replace(/\\/g, '/')) ?? preferred.skill ?? other.skill;
      if (preferred === current && title === current.title && skill === current.skill) {
        return current;
      }
      return { ...preferred, title, skill };
    };

    const byKey = new Map<string, ConnectionEntry>();
    for (const edge of inbound) {
      const key = this.connectionDedupKey(edge);
      const existing = byKey.get(key);
      if (existing) {
        existing.hasInbound = true;
        existing.edge = mergeEdge(existing.edge, edge);
      } else {
        byKey.set(key, { edge, hasInbound: true, hasOutbound: false });
      }
    }
    for (const edge of outbound) {
      const key = this.connectionDedupKey(edge);
      const existing = byKey.get(key);
      if (existing) {
        existing.hasOutbound = true;
        existing.edge = mergeEdge(existing.edge, edge);
      } else {
        byKey.set(key, { edge, hasInbound: false, hasOutbound: true });
      }
    }

    const deduped = [...byKey.values()];
    const bySkill = new Map<string, ConnectionEntry[]>();
    for (const entry of deduped) {
      const skill = this.inferEdgeSkill(entry.edge);
      const bucket = bySkill.get(skill);
      if (bucket) bucket.push(entry);
      else bySkill.set(skill, [entry]);
    }

    const sortedGroups = [...bySkill.entries()].sort((a, b) => {
      if (a[1].length !== b[1].length) return b[1].length - a[1].length;
      return a[0].localeCompare(b[0]);
    });

    return html`
      <section class="connections-section" data-connections-section aria-label="Connections">
        <div class="section-heading">
          <span>Connections</span>
          <span class="count-badge">${deduped.length}</span>
        </div>
        <div class="connections-groups">
          ${sortedGroups.map(([skill, entries]) => {
            const skillObj = this.skills.find((s) => s.id === skill);
            const label = skillObj?.title ?? skill;
            return html`
              <div class="connection-group" data-connection-skill=${skill}>
                <div class="connection-group-head">
                  <span class="row-ellipsis">${label}</span>
                  <span class="count-badge">${entries.length}</span>
                </div>
                ${entries.map(({ edge, hasInbound, hasOutbound }) => {
                  const glyph = hasInbound && hasOutbound ? '↔' : hasInbound ? '←' : '→';
                  const dirLabel =
                    hasInbound && hasOutbound
                      ? 'Bidirectional link'
                      : hasInbound
                        ? 'Incoming link'
                        : 'Outgoing link';
                  return html`
                    <button
                      type="button"
                      class="connection-link"
                      data-connection-page=${edge.page_id}
                      @click=${() => void this.openEdge(edge)}
                    >
                      <span class="row-ellipsis">${this.edgeTitle(edge)}</span>
                      <span class="connection-dir" title=${dirLabel} aria-label=${dirLabel}>${glyph}</span>
                    </button>
                  `;
                })}
              </div>
            `;
          })}
        </div>
      </section>
    `;
  }

  private isPageDeletable(view: ActiveView): boolean {
    if (!this.canDeletePage || !this.transport?.deletePage) return false;
    if (view.kind === 'skill') {
      const skill = this.skills.find((s) => s.id === view.skillId);
      return Boolean(skill && skill.layer === 'overlay' && !isSystemSkillId(skill.id));
    }
    if (view.kind === 'page' && this.activePage) {
      const skillId = this.activePage.page?.skill ?? '';
      if (isSystemSkillId(skillId)) return false;
      const skill = this.skills.find((s) => s.id === skillId);
      const layer = String(this.activePage.frontmatter?.layer ?? skill?.layer ?? 'overlay');
      if (layer.startsWith('base@')) return false;
      const backendKind = skill?.backend?.kind;
      if (backendKind === 'sql_view' || backendKind === 'openapi' || backendKind === 'mcp') {
        return false;
      }
      return true;
    }
    return false;
  }

  private async executeDeletePage(
    pageId: string,
    title: string,
    kind: 'page' | 'skill',
    parentSkillId?: string,
  ): Promise<void> {
    if (!this.transport?.deletePage || this.deleting) return;
    this.deleting = true;
    this.errorMessage = '';
    this.statusMessage = '';
    try {
      const res = (await this.transport.deletePage(pageId)) as {
        ok?: boolean;
        issues?: Array<{ message?: string }>;
      };
      if (res?.ok === false) {
        const msg =
          res.issues
            ?.map((i) => i.message)
            .filter(Boolean)
            .join('; ') || `Could not delete ${title}.`;
        this.errorMessage = msg;
        this.confirmDeletePageId = undefined;
        return;
      }
      this.confirmDeletePageId = undefined;
      if (kind === 'page' && parentSkillId) {
        this.openSkill(parentSkillId);
      } else {
        this.navigate({ kind: 'home' });
      }
      this.statusMessage = `Deleted: ${title}`;
      await this.bootstrap({ preserveView: true });
    } catch (err) {
      this.errorMessage = errorText(err);
      this.confirmDeletePageId = undefined;
    } finally {
      this.deleting = false;
    }
  }

  private buildRailAbout(): { about: RailFactRow[]; technical: RailFactRow[] } {
    const view = this.activeView;
    const page = this.activePage;
    if (view.kind === 'page' && page?.page) {
      const sk = this.skills.find((s) => s.id === page.page?.skill);
      const gate = sk?.autonomy ?? 'review';
      const reviewLabel =
        gate === 'auto' ? 'Auto-updated' : gate === 'confirm' ? 'Confirm first' : 'Approval req.';
      const about: RailFactRow[] = [{ label: 'Review', value: reviewLabel }];
      if (page.page.last_written_by) {
        about.push({ label: 'Updated', value: page.page.last_written_by });
      }
      const technical: RailFactRow[] = [
        { label: 'Skill', value: page.page.skill },
        { label: 'Page ID', value: page.page.page_id },
      ];
      if (page.content_sha256) {
        technical.push({ label: 'SHA-256', value: page.content_sha256.slice(0, 16) });
      }
      return { about, technical };
    }
    if (view.kind === 'skill') {
      const sk = this.skills.find((s) => s.id === view.skillId);
      const gate = sk?.autonomy ?? 'review';
      const reviewLabel =
        gate === 'auto' ? 'Auto-updated' : gate === 'confirm' ? 'Confirm first' : 'Approval req.';
      return {
        about: [
          { label: 'Records', value: String((this.instancesBySkill[view.skillId] ?? []).length) },
          { label: 'Review', value: reviewLabel },
        ],
        technical: [
          { label: 'Skill', value: view.skillId },
          { label: 'Page ID', value: `markdown/skills/${view.skillId}.md` },
        ],
      };
    }
    if (view.kind === 'draft' && this.activeDraft) {
      return {
        about: [
          { label: 'Target', value: pageSlug(this.activeDraft.target_page_id) },
          { label: 'Status', value: this.activeDraft.status },
          {
            label: 'Author',
            value: this.activeDraft.author === 'anonymous' ? 'Local agent' : this.activeDraft.author,
          },
        ],
        technical: [
          { label: 'Draft ID', value: this.activeDraft.draft_id },
          { label: 'Page ID', value: this.activeDraft.target_page_id },
        ],
      };
    }
    return {
      about: [
        { label: 'Skills', value: String(this.userSkills.length) },
        ...(this.canListDrafts ? [{ label: 'Pending drafts', value: String(this.drafts.length) }] : []),
      ],
      technical: [],
    };
  }

  private renderContextRail() {
    const view = this.activeView;
    const inbound = this.neighbours?.inbound ?? [];
    const outbound = this.neighbours?.outbound ?? [];
    const links: RailLinkItem[] = [
      ...inbound.map((edge) => ({ direction: 'inbound' as const, title: this.edgeTitle(edge), edge })),
      ...outbound.map((edge) => ({ direction: 'outbound' as const, title: this.edgeTitle(edge), edge })),
    ];
    const { about, technical } = this.buildRailAbout();
    const activePageId = view.kind === 'page' ? view.pageId : '';
    const activeSkillId =
      view.kind === 'skill'
        ? view.skillId
        : view.kind === 'page'
          ? (this.activePage?.page?.skill ?? view.pageId.split('/')[1] ?? '')
          : '';
    const followUps =
      view.kind === 'page'
        ? (this.activePageModel?.actions ?? [])
        : view.kind === 'skill'
          ? (this.skills.find((s) => s.id === view.skillId)?.actions ?? [])
              .filter((a) => a.kind === 'event' && a.event)
              .map((a) => ({ skill: a.event!, label: a.label }))
          : [];

    return html`
      <aside class="pane-context" aria-label="Run and info rail">
        <escurel-run-rail
          .transport=${this.transport}
          .viewKind=${view.kind}
          .pageId=${activePageId}
          .skillId=${activeSkillId}
          .skills=${this.skills}
          .runtimes=${this.runtimes}
          .followUpActions=${followUps}
          .recentRuns=${this.recentRuns}
          .links=${links}
          .aboutRows=${about}
          .technicalRows=${technical}
          .canShowRuns=${hostCan(this.hostCapabilities, 'show-runs')}
          .canOpenRun=${hostCan(this.hostCapabilities, 'open-run')}
          .compactMobile=${this.compactMobile}
          @escurel-rail-close=${() => this.closeContextRail()}
          @escurel-rail-open-edge=${(e: CustomEvent<{ edge: NeighbourEdge }>) =>
            void this.openEdge(e.detail.edge)}
          @escurel-rail-open-run=${(e: CustomEvent<{ runId: string }>) =>
            this.askHost('open-run', { runId: e.detail.runId })}
          @escurel-rail-show-runs=${(e: CustomEvent<{ pageId: string }>) =>
            this.askHost('show-runs', { pageId: e.detail.pageId })}
          @escurel-rail-triggered=${(e: CustomEvent<{ eventId: string; runId?: string }>) => {
            this.statusMessage = `Queued run event ${e.detail.eventId}.`;
            if (activePageId) void this.refreshRecentRunsForPage(activePageId);
            this.dispatchEvent(
              new CustomEvent('escurel-run-triggered', {
                bubbles: true,
                composed: true,
                detail: { source: 'explorer-rail', eventId: e.detail.eventId, runId: e.detail.runId },
              }),
            );
          }}
        ></escurel-run-rail>
      </aside>
    `;
  }

  override render() {
    const classes = [
      'shell',
      this.contextOpen ? 'context-open' : '',
      this.compactMobile ? 'compact-mobile' : '',
      this.mobileDetailOpen ? 'detail-open' : '',
    ]
      .filter(Boolean)
      .join(' ');
    return html`
      <div
        class=${classes}
        @click=${this.onShellClick}
      >
        ${this.renderCatalogue()} ${this.renderDocument()} ${this.renderContextRail()}
      </div>
    `;
  }
}

/** What a draft calls itself: the title it proposes, else its first heading, else its page. */
function draftTitle(draft: Draft): string {
  const frontmatter = /^---\r?\n([\s\S]*?)\r?\n---/.exec(draft.content ?? '')?.[1];
  const proposed =
    /^(?:title|name):[ \t]*(.+)$/m.exec(frontmatter ?? '')?.[1] ??
    /^#[ \t]+(.+)$/m.exec(draft.content ?? '')?.[1];
  return proposed?.trim().replace(/^(["'])(.*)\1$/, '$2') || pageSlug(draft.target_page_id);
}

function fallbackSkill(id: string): Skill {
  return {
    id: id || 'page',
    description: '',
    required_frontmatter: [],
    optional_frontmatter: [],
    is_event_typed: false,
    visibility: 'public',
    owner_field: null,
    backend: { kind: 'git' },
    capabilities: { writable: true, granularity: 'page', search: 'hybrid', supports_crdt: false },
    layer: 'overlay',
    autonomy: 'review',
  };
}

if (!customElements.get('escurel-knowledge-explorer')) {
  customElements.define('escurel-knowledge-explorer', EscurelKnowledgeExplorer);
}
