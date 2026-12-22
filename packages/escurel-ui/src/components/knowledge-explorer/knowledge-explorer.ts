import { LitElement, css, html, nothing } from 'lit';
import { property, state } from 'lit/decorators.js';
import { buildPageModel } from '../../shared/page';
import { formatDraftDiff } from '../../shared/draftDiff';
import { buildSkillPageModel, isSystemSkillId } from '../../shared/skillPage';
import type {
  OverviewTile,
  OverviewView,
  PageModel,
  ShownDetails,
  WebviewToHost,
} from '../../shared/protocol';
import type { DiffDraftResponse, Draft, ExpandResponse, Instance, Runtime, SearchHit, Skill } from '../../shared/types';
import type { EscurelTransport, NeighboursResponse } from '../../transport/types';
import { theme } from '../../theme/theme.css';
import '../overview/overview';
import '../page-as-ui/page-as-ui';
import '../skill-page/skill-page';
import '../details/details';
import '../review-preview/review-preview';
import '../shared/trigger-dialog';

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
  };

  @property({ attribute: false }) transport: EscurelTransport | undefined;
  @property({ type: String }) initialPageId: string | undefined;
  @property({ type: String }) initialSkillId: string | undefined;
  @property({ type: String }) initialDraftId: string | undefined;

  @state() private skills: Skill[] = [];
  @state() private instancesBySkill: Record<string, Instance[]> = {};
  @state() private expandedSkills: Record<string, boolean> = {};
  @state() private drafts: Draft[] = [];
  @state() private canListDrafts = false;

  @state() private searchQuery = '';
  @state() private searchHits: SearchHit[] = [];
  @state() private searching = false;

  @state() private activeView: ActiveView = { kind: 'home' };
  @state() private activePage: ExpandResponse | undefined;
  @state() private activePageModel: PageModel | undefined;
  @state() private activeDraft: Draft | undefined;
  @state() private activeDraftDiff: DiffDraftResponse | undefined;
  @state() private neighbours: NeighboursResponse | undefined;
  @state() private contextOpen = false;

  @state() private rawMode = false;
  @state() private rawContent = '';
  @state() private saving = false;
  @state() private statusMessage = '';
  @state() private errorMessage = '';
  @state() private loaded = false;
  @state() private runtimes: Runtime[] = [];
  @state() private triggerOpen = false;
  @state() private triggerSkill = '';
  @state() private triggerPageId = '';
  @state() private triggerMode: 'run' | 'plan' = 'run';

  get activePageId(): string | undefined {
    return this.activeView.kind === 'page' ? this.activeView.pageId : undefined;
  }

  static override styles = [
    theme,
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
        grid-template-columns: 260px minmax(0, 1fr) 280px;
        height: 100%;
        min-height: 480px;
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
      .pane-context {
        border-left: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #F8FAFC);
        padding: 12px;
        overflow: auto;
        min-width: 0;
        overflow-wrap: anywhere;
        display: flex;
        flex-direction: column;
        gap: 14px;
      }
      .context-drawer-head {
        display: none;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
      }
      .context-toggle {
        display: none;
        white-space: nowrap;
        flex-shrink: 0;
      }
      @container (max-width: 860px) {
        .shell {
          grid-template-columns: 220px minmax(0, 1fr);
        }
        .pane-context {
          display: none;
        }
        .context-toggle {
          display: inline-flex;
          align-items: center;
        }
        .shell.context-open .pane-context {
          display: flex;
          position: absolute;
          top: 0;
          right: 0;
          bottom: 0;
          width: min(320px, 85%);
          z-index: 20;
          box-shadow: -8px 0 24px rgba(15, 23, 42, 0.14);
        }
        .shell.context-open .context-drawer-head {
          display: flex;
        }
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
        margin-bottom: 4px;
      }
      .skill-row,
      .instance-row,
      .draft-item,
      .search-hit,
      .edge-link {
        width: 100%;
        text-align: left;
        border: none;
        border-radius: 4px;
        padding: 4px 6px;
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 6px;
      }
      .skill-row:hover,
      .instance-row:hover,
      .draft-item:hover,
      .search-hit:hover,
      .edge-link:hover {
        background: var(--vscode-list-hoverBackground, #F1F5F9);
      }
      .active {
        background: var(--vscode-editor-inactiveSelectionBackground, #E2E8F0);
        font-weight: 600;
      }
      .instance-list {
        padding-left: 14px;
      }
      .search-hit {
        flex-direction: column;
        align-items: flex-start;
        gap: 2px;
        margin-bottom: 4px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-editor-background, #FFFFFF);
      }
      .hit-title {
        font-weight: 600;
      }
      .hit-snippet {
        font-size: 0.85em;
        color: var(--escurel-muted);
      }
      .count-badge {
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
        gap: 8px;
        padding: 8px 16px;
        border-bottom: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #F8FAFC);
      }
      .doc-path {
        min-width: 0;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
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
        overflow-wrap: anywhere;
        font-weight: 500;
      }
      .item-sub {
        font-size: 0.76em;
        color: var(--escurel-muted);
        max-width: 100%;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }
      .draft-structured-diff {
        padding: 0 20px 12px;
        display: flex;
        flex-direction: column;
        gap: 8px;
      }
      .diff-badge {
        font-size: 0.82em;
        font-weight: 600;
        padding: 4px 8px;
        border-radius: 4px;
        border: 1px solid var(--escurel-border);
      }
      .diff-badge.new {
        color: var(--vscode-charts-green, #15803D);
        border-color: var(--vscode-charts-green, #15803D);
      }
      .diff-badge.warn {
        color: var(--vscode-editorWarning-foreground, #B45309);
        border-color: var(--vscode-editorWarning-foreground, #B45309);
      }
      .diff-fm-list {
        list-style: none;
        margin: 0;
        padding: 0;
        display: flex;
        flex-direction: column;
        gap: 4px;
      }
      .diff-fm-row {
        padding: 4px 8px;
        border: 1px solid var(--escurel-border);
        border-radius: 4px;
        font-family: var(--vscode-editor-font-family, ui-monospace, SFMono-Regular, monospace);
        font-size: 0.88em;
        overflow-wrap: anywhere;
      }
      .diff-fm-row.added {
        color: var(--vscode-charts-green, #15803D);
      }
      .diff-fm-row.removed {
        color: var(--vscode-errorForeground, #B91C1C);
      }
      .diff-fm-row.changed {
        color: var(--vscode-editorWarning-foreground, #B45309);
      }
      .diff-block-card {
        border: 1px solid var(--escurel-border);
        border-radius: 4px;
        padding: 8px 10px;
        background: var(--vscode-textCodeBlock-background, #F8FAFC);
      }
      .diff-block-head {
        font-size: 0.78em;
        font-weight: 600;
        text-transform: uppercase;
        color: var(--escurel-muted);
        margin-bottom: 4px;
      }
      .diff-block-body {
        white-space: pre-wrap;
        overflow-wrap: anywhere;
        font-size: 0.9em;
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
      .context-card {
        border: 1px solid var(--escurel-border);
        border-radius: 6px;
        padding: 10px;
        background: var(--vscode-editor-background, #FFFFFF);
      }
      .context-card h3 {
        margin: 0 0 8px;
        font-size: 0.85em;
        text-transform: uppercase;
        letter-spacing: 0.04em;
        color: var(--escurel-muted);
      }
      .meta-dl {
        display: grid;
        grid-template-columns: max-content 1fr;
        gap: 4px 10px;
        margin: 0;
        font-size: 0.9em;
      }
      .meta-dl dt {
        color: var(--escurel-muted);
      }
      .meta-dl dd {
        margin: 0;
        word-break: break-word;
      }
      .draft-header {
        padding: 12px 20px;
        border-bottom: 1px solid var(--escurel-border);
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
        flex-wrap: wrap;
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
    `,
  ];

  private lastTransport: EscurelTransport | undefined;

  override updated(changed: Map<string | number | symbol, unknown>): void {
    if (changed.has('transport') && this.transport && this.transport !== this.lastTransport) {
      this.lastTransport = this.transport;
      void this.bootstrap();
    }
  }

  async bootstrap(options: { preserveView?: boolean } = {}): Promise<void> {
    const t = this.transport;
    if (!t) return;
    this.errorMessage = '';
    try {
      const [tools, skills, rtRes] = await Promise.all([
        t.listTools().catch(() => [] as string[]),
        t.listSkills(),
        t.listRuntimes ? t.listRuntimes().catch(() => ({ runtimes: [] })) : Promise.resolve({ runtimes: [] }),
      ]);
      this.skills = skills;
      this.runtimes = rtRes.runtimes ?? [];
      this.canListDrafts = tools.includes('list_drafts');

      const instanceEntries = await Promise.all(
        skills.map(async (s) => {
          try {
            const res = await t.listInstances(s.id);
            return [s.id, res.instances] as const;
          } catch {
            return [s.id, [] as Instance[]] as const;
          }
        }),
      );
      this.instancesBySkill = Object.fromEntries(instanceEntries);

      if (this.canListDrafts) {
        this.drafts = await t.listDrafts().catch(() => []);
      } else {
        this.drafts = [];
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

  private get userSkills(): Skill[] {
    return this.skills.filter((s) => !isSystemSkillId(s.id));
  }

  private get systemSkills(): Skill[] {
    return this.skills.filter((s) => isSystemSkillId(s.id));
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

  private async onSearchInput(e: Event): Promise<void> {
    const value = (e.target as HTMLInputElement).value;
    this.searchQuery = value;
    const q = value.trim();
    if (!q || !this.transport) {
      this.searchHits = [];
      return;
    }
    this.searching = true;
    try {
      const res = await this.transport.search(q);
      this.searchHits = res.hits;
    } catch (err) {
      this.errorMessage = err instanceof Error ? err.message : String(err);
    } finally {
      this.searching = false;
    }
  }

  async openPage(pageId: string): Promise<void> {
    const t = this.transport;
    if (!t) return;
    this.errorMessage = '';
    this.statusMessage = '';
    this.activeView = { kind: 'page', pageId };
    this.rawMode = false;
    try {
      const [page, neighbours] = await Promise.all([
        t.expand(pageId, true, true),
        t.neighbours(pageId, 'both').catch(() => ({ page_id: pageId, inbound: [], outbound: [] })),
      ]);
      this.activePage = page;
      this.neighbours = neighbours;
      const skillId = page.page?.skill ?? pageId.split('/')[1] ?? '';
      const skill = this.skills.find((s) => s.id === skillId) ?? fallbackSkill(skillId);
      this.activePageModel = buildPageModel(page, skill);
      this.rawContent = page.content ?? page.body ?? '';
    } catch (err) {
      this.errorMessage = err instanceof Error ? err.message : String(err);
    }
  }

  openSkill(skillId: string): void {
    this.errorMessage = '';
    this.statusMessage = '';
    this.activeView = { kind: 'skill', skillId };
    this.rawMode = false;
    this.activePage = undefined;
    this.activePageModel = undefined;
    this.neighbours = undefined;
  }

  async openDraft(draftId: string): Promise<void> {
    const t = this.transport;
    if (!t) return;
    this.errorMessage = '';
    this.statusMessage = '';
    this.activeView = { kind: 'draft', draftId };
    this.activeDraftDiff = undefined;
    try {
      const [draft, diff] = await Promise.all([
        t.getDraft(draftId),
        t.diffDraft ? t.diffDraft(draftId).catch(() => undefined) : Promise.resolve(undefined),
      ]);
      this.activeDraft = draft;
      this.activeDraftDiff = diff;
      this.neighbours = undefined;
    } catch (err) {
      this.errorMessage = err instanceof Error ? err.message : String(err);
    }
  }

  async openWikilink(wikilink: string): Promise<void> {
    const t = this.transport;
    if (!t) return;
    try {
      const resolved = await t.resolve(wikilink);
      if (resolved.exists && resolved.page?.page_id) {
        await this.openPage(resolved.page.page_id);
      } else {
        this.errorMessage = `Unresolved wikilink: ${wikilink}`;
      }
    } catch (err) {
      this.errorMessage = err instanceof Error ? err.message : String(err);
    }
  }

  private async saveRaw(): Promise<void> {
    const t = this.transport;
    const page = this.activePage;
    if (!t || !page?.page?.page_id) return;
    this.saving = true;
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
      if (res.held_for_review) {
        this.statusMessage = 'Change held for review as a pending draft.';
      } else {
        const refreshed = await t.expand(page.page.page_id, true, true);
        this.activePage = refreshed;
        const skillId = refreshed.page?.skill ?? page.page.skill;
        const refreshedSkill = this.skills.find((s) => s.id === skillId) ?? fallbackSkill(skillId);
        this.activePageModel = buildPageModel(refreshed, refreshedSkill);
        this.rawContent = refreshed.content ?? refreshed.body ?? '';
        this.statusMessage = `Saved${res.new_version ? ` (${res.new_version})` : ''}.`;
      }
    } catch (err) {
      this.errorMessage = err instanceof Error ? err.message : String(err);
    } finally {
      this.saving = false;
    }
  }

  private async approveDraft(draftId: string): Promise<void> {
    if (!this.transport) return;
    try {
      await this.transport.promoteDraft(draftId);
      this.drafts = this.drafts.filter((d) => d.draft_id !== draftId);
      this.statusMessage = `Draft ${draftId} approved.`;
      this.activeDraft = undefined;
      this.activeDraftDiff = undefined;
      this.activeView = { kind: 'home' };
      await this.bootstrap({ preserveView: true });
    } catch (err) {
      this.errorMessage = err instanceof Error ? err.message : String(err);
    }
  }

  private async discardDraft(draftId: string): Promise<void> {
    if (!this.transport) return;
    try {
      await this.transport.discardDraft(draftId);
      this.drafts = this.drafts.filter((d) => d.draft_id !== draftId);
      this.statusMessage = `Draft ${draftId} discarded.`;
      this.activeDraft = undefined;
      this.activeDraftDiff = undefined;
      this.activeView = { kind: 'home' };
      await this.bootstrap({ preserveView: true });
    } catch (err) {
      this.errorMessage = err instanceof Error ? err.message : String(err);
    }
  }

  private toggleSkillExpanded(skillId: string): void {
    this.expandedSkills = {
      ...this.expandedSkills,
      [skillId]: !this.expandedSkills[skillId],
    };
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
        tone: this.drafts.length ? 'attention' : 'ok',
        headline: this.drafts.length
          ? `${this.drafts.length} waiting for review`
          : 'All caught up',
        empty: 'No drafts waiting for review.',
        items: this.drafts.map((d) => ({
          key: `draft:${d.draft_id}`,
          label: this.resolvePageTitle(d.target_page_id),
          detail: d.reason ?? d.target_page_id,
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

  private buildContextDetails(): ShownDetails | undefined {
    const page = this.activePage;
    if (!page?.page) return undefined;
    const rows = Object.entries(page.frontmatter ?? {})
      .slice(0, 8)
      .map(([k, value]) => ({ k, v: String(value ?? '') }));
    return {
      rootEventId: 'explorer',
      nodeId: page.page.page_id,
      detail: {
        kindLabel: page.page.page_kind,
        title:
          typeof page.frontmatter.title === 'string'
            ? page.frontmatter.title
            : (page.page.slug ?? page.page.page_id),
        rows: [
          ...rows,
          ...(page.page.last_written_by
            ? [{ k: 'Last written by', v: page.page.last_written_by }]
            : []),
        ],
        sideTitle: 'Skill',
        side: [{ k: 'Skill', v: page.page.skill }],
      },
    };
  }

  private openTrigger(skill: string, pageId = '', mode: 'run' | 'plan' = 'run'): void {
    this.triggerSkill = skill;
    this.triggerPageId = pageId;
    this.triggerMode = mode;
    this.triggerOpen = true;
  }

  private onPageMessage(e: CustomEvent<WebviewToHost>): void {
    const m = e.detail;
    if (m.type === 'show-raw') {
      this.rawMode = true;
    } else if (m.type === 'open-wikilink') {
      void this.openWikilink(m.wikilink);
    } else if (m.type === 'open-page' || (m as { pageId?: string }).pageId) {
      const target = (m as { pageId?: string }).pageId;
      if (target) void this.openPage(target);
    } else if (m.type === 'view-skill') {
      const skillId = this.activePage?.page?.skill;
      if (skillId) this.openSkill(skillId);
    } else if (m.type === 'start-skill') {
      const mode = m.mode === 'plan' ? 'plan' : 'run';
      const pageId = this.activePage?.page?.page_id ?? '';
      this.openTrigger(m.skill, pageId, mode);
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
    return html`
      <li class="skill-group">
        <button
          class=${`skill-row ${isActive ? 'active' : ''}`}
          @click=${() => {
            this.toggleSkillExpanded(skill.id);
            this.openSkill(skill.id);
          }}
        >
          <span>${expanded ? '▾' : '▸'} ${skill.title ?? skill.id}</span>
          <span class="count-badge">${items.length}</span>
        </button>
        ${expanded
          ? html`
              <ul class="list instance-list">
                ${items.map((inst) => {
                  const instActive =
                    this.activeView.kind === 'page' &&
                    this.activeView.pageId === inst.page_id;
                  const label =
                    typeof inst.frontmatter.title === 'string'
                      ? inst.frontmatter.title
                      : inst.page_id.split('/').pop() ?? inst.page_id;
                  return html`
                    <li>
                      <button
                        class=${`instance-row ${instActive ? 'active' : ''}`}
                        @click=${() => void this.openPage(inst.page_id)}
                      >
                        <span>${label}</span>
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

  private renderCatalogue() {
    const userSkills = this.userSkills;
    const systemSkills = this.systemSkills;
    const activeIsSystem =
      this.activeView.kind === 'skill' && isSystemSkillId(this.activeView.skillId);
    return html`
      <aside class="pane-catalogue" aria-label="Knowledge catalogue">
        <div class="brand-row">
          <button
            class="home-btn"
            @click=${() => {
              this.activeView = { kind: 'home' };
              this.rawMode = false;
            }}
          >
            Escurel Explorer
          </button>
          <span class="chip">${userSkills.length}</span>
        </div>

        <input
          class="search-input"
          type="search"
          placeholder="Search knowledge…"
          aria-label="Search knowledge"
          .value=${this.searchQuery}
          @input=${this.onSearchInput}
        />

        ${this.searchQuery.trim()
          ? html`
              <section>
                <div class="section-heading">
                  <span>Search results</span>
                  <span>${this.searching ? '…' : this.searchHits.length}</span>
                </div>
                ${this.searchHits.length
                  ? this.searchHits.map(
                      (hit) => html`
                        <button
                          class="search-hit"
                          @click=${() => void this.openPage(hit.page_id)}
                        >
                          <span class="hit-title">${hit.slug ?? hit.page_id}</span>
                          <span class="hit-snippet">${hit.snippet}</span>
                        </button>
                      `,
                    )
                  : html`<p class="muted">No matching pages.</p>`}
              </section>
            `
          : nothing}

        <section>
          <div class="section-heading"><span>Skills</span></div>
          <ul class="list">
            ${userSkills.map((skill) => this.renderSkillItem(skill))}
          </ul>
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

        ${this.canListDrafts
          ? html`
              <section class="drafts-section">
                <div class="section-heading">
                  <span>Pending Drafts</span>
                  <span class="count-badge">${this.drafts.length}</span>
                </div>
                ${this.drafts.length
                  ? html`
                      <ul class="list">
                        ${this.drafts.map((d) => {
                          const dActive =
                            this.activeView.kind === 'draft' &&
                            this.activeView.draftId === d.draft_id;
                          return html`
                            <li>
                              <button
                                class=${`draft-item ${dActive ? 'active' : ''}`}
                                title=${d.target_page_id}
                                @click=${() => void this.openDraft(d.draft_id)}
                              >
                                <span class="item-stack">
                                  <span class="item-title">${this.resolvePageTitle(d.target_page_id)}</span>
                                  <span class="item-sub">${d.target_page_id}</span>
                                </span>
                              </button>
                            </li>
                          `;
                        })}
                      </ul>
                    `
                  : html`<p class="muted">No pending drafts.</p>`}
              </section>
            `
          : nothing}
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
          ${banners}
          <escurel-overview
            .view=${this.loaded ? this.buildOverview() : undefined}
            @escurel-message=${this.onOverviewMessage}
          ></escurel-overview>
        </main>
      `;
    }

    if (view.kind === 'skill') {
      const skill = this.skills.find((s) => s.id === view.skillId);
      const model = skill
        ? buildSkillPageModel(skill, this.instancesBySkill[skill.id] ?? [], [])
        : undefined;
      return html`
        <main class="pane-document">
          <div class="doc-toolbar">
            <span class="muted doc-path">skill/${view.skillId}</span>
            <div class="toolbar-actions">
              <button
                type="button"
                class="context-toggle"
                data-action="toggle-context"
                aria-expanded=${this.contextOpen ? 'true' : 'false'}
                @click=${() => {
                  this.contextOpen = !this.contextOpen;
                }}
              >
                Context
              </button>
              <button
                type="button"
                class="primary"
                data-action="run-with-harness"
                @click=${() => this.openTrigger(view.skillId, '', 'run')}
              >
                Run with Harness…
              </button>
            </div>
          </div>
          ${banners}
          <escurel-skill-page
            .model=${model}
            @escurel-message=${(e: CustomEvent<{ type: string; pageId?: string; skill?: string; mode?: string }>) => {
              if (e.detail.type === 'open-page' && e.detail.pageId) {
                void this.openPage(e.detail.pageId);
              } else if (e.detail.type === 'start-skill' && e.detail.skill) {
                this.openTrigger(e.detail.skill, '', e.detail.mode === 'plan' ? 'plan' : 'run');
              }
            }}
          ></escurel-skill-page>
        </main>
      `;
    }

    if (view.kind === 'draft') {
      const draft = this.activeDraft;
      const diffView = this.activeDraftDiff ? formatDraftDiff(this.activeDraftDiff) : undefined;
      return html`
        <main class="pane-document">
          ${banners}
          ${draft
            ? html`
                <div class="draft-header">
                  <div>
                    <strong>Draft: ${this.resolvePageTitle(draft.target_page_id)}</strong>
                    <div class="muted">
                      ${draft.target_page_id} · ${draft.author}${draft.reason ? ` · ${draft.reason}` : ''}
                    </div>
                  </div>
                  <div class="toolbar-actions">
                    <button
                      type="button"
                      class="context-toggle"
                      data-action="toggle-context"
                      aria-expanded=${this.contextOpen ? 'true' : 'false'}
                      @click=${() => {
                        this.contextOpen = !this.contextOpen;
                      }}
                    >
                      Context
                    </button>
                    <button
                      class="primary draft-approve"
                      @click=${() => void this.approveDraft(draft.draft_id)}
                    >
                      Approve
                    </button>
                    <button
                      class="draft-discard"
                      @click=${() => void this.discardDraft(draft.draft_id)}
                    >
                      Discard
                    </button>
                  </div>
                </div>
                <escurel-review-preview
                  .view=${{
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
                              ...(draft.reason
                                ? [{ label: 'Reason', value: draft.reason }]
                                : []),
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
                  }}
                ></escurel-review-preview>
                ${diffView
                  ? html`
                      <div class="draft-structured-diff">
                        ${diffView.isNewPage
                          ? html`<div class="diff-badge new">New page (will be created on approve)</div>`
                          : nothing}
                        ${diffView.baseMoved
                          ? html`<div class="diff-badge warn">Target changed since draft — promotion may need a merge.</div>`
                          : nothing}
                        ${diffView.frontmatterChanges.length
                          ? html`
                              <div class="section-heading"><span>Frontmatter changes</span></div>
                              <ul class="diff-fm-list">
                                ${diffView.frontmatterChanges.map(
                                  (ch) => html`
                                    <li class=${`diff-fm-row ${ch.kind}`}>
                                      ${ch.kind === 'added'
                                        ? `+ ${ch.key}: ${ch.toText ?? ''}`
                                        : ch.kind === 'removed'
                                          ? `− ${ch.key}: ${ch.fromText ?? ''}`
                                          : `~ ${ch.key}: ${ch.fromText ?? ''} → ${ch.toText ?? ''}`}
                                    </li>
                                  `,
                                )}
                              </ul>
                            `
                          : nothing}
                        ${diffView.blockChanges.length
                          ? html`
                              <div class="section-heading"><span>Body changes</span></div>
                              ${diffView.blockChanges.map(
                                (blk) => html`
                                  <div class="diff-block-card">
                                    <div class="diff-block-head">${blk.kind} · ${blk.anchor}</div>
                                    <div class="diff-block-body">${blk.preview}</div>
                                  </div>
                                `,
                              )}
                            `
                          : nothing}
                      </div>
                    `
                  : nothing}
                <div class="draft-diff">
                  <details class="raw-draft-details" ?open=${!diffView || !diffView.hasChanges}>
                    <summary>Raw proposed Markdown</summary>
                    <pre>${draft.content}</pre>
                  </details>
                </div>
              `
            : html`<p class="muted loading-note">Loading draft…</p>`}
        </main>
      `;
    }

    // Active page view
    return html`
      <main class="pane-document">
        <div class="doc-toolbar">
          <span class="muted doc-path" title=${view.pageId}>${view.pageId}</span>
          <div class="toolbar-actions">
            <button
              type="button"
              class="context-toggle"
              data-action="toggle-context"
              aria-expanded=${this.contextOpen ? 'true' : 'false'}
              @click=${() => {
                this.contextOpen = !this.contextOpen;
              }}
            >
              Backlinks &amp; Context
            </button>
            <button
              type="button"
              class="primary"
              data-action="run-with-harness"
              @click=${() =>
                this.openTrigger(
                  this.activePage?.page?.skill ?? view.pageId.split('/')[1] ?? '',
                  view.pageId,
                  'run',
                )}
            >
              Run with Harness…
            </button>
            <button
              class="toggle-raw"
              @click=${() => {
                this.rawMode = !this.rawMode;
              }}
            >
              ${this.rawMode ? 'Page view' : 'Raw Markdown'}
            </button>
            ${this.rawMode
              ? html`
                  <button
                    class="primary save-raw"
                    ?disabled=${this.saving}
                    @click=${() => void this.saveRaw()}
                  >
                    ${this.saving ? 'Saving…' : 'Save'}
                  </button>
                `
              : nothing}
          </div>
        </div>
        ${banners}
        ${this.rawMode
          ? html`
              <div class="raw-wrap">
                <textarea
                  class="raw-editor"
                  aria-label="Raw Markdown editor"
                  .value=${this.rawContent}
                  @input=${(e: Event) => {
                    this.rawContent = (e.target as HTMLTextAreaElement).value;
                  }}
                ></textarea>
              </div>
            `
          : html`
              <escurel-page-as-ui
                .model=${this.activePageModel}
                .hideViewToggle=${true}
                @escurel-message=${this.onPageMessage}
              ></escurel-page-as-ui>
            `}
      </main>
    `;
  }

  private renderContextRail() {
    const details = this.buildContextDetails();
    const inbound = this.neighbours?.inbound ?? [];
    const outbound = this.neighbours?.outbound ?? [];
    const page = this.activePage;
    const view = this.activeView;
    const activeSkill =
      view.kind === 'skill' ? this.skills.find((s) => s.id === view.skillId) : undefined;
    return html`
      <aside class="pane-context" aria-label="Context rail">
        <div class="context-drawer-head">
          <strong>Context</strong>
          <button
            type="button"
            data-action="close-context"
            @click=${() => {
              this.contextOpen = false;
            }}
          >
            Close
          </button>
        </div>
        ${details
          ? html`<escurel-details .shown=${details}></escurel-details>`
          : html`
              <div class="context-card">
                <h3>
                  ${view.kind === 'draft'
                    ? 'Draft context'
                    : view.kind === 'skill'
                      ? 'Skill context'
                      : 'Workspace'}
                </h3>
                <dl class="meta-dl">
                  ${view.kind === 'draft' && this.activeDraft
                    ? html`
                        <dt>Target</dt>
                        <dd>${this.activeDraft.target_page_id}</dd>
                        <dt>Status</dt>
                        <dd>${this.activeDraft.status}</dd>
                        <dt>Author</dt>
                        <dd>${this.activeDraft.author}</dd>
                      `
                    : activeSkill
                      ? html`
                          <dt>Skill</dt>
                          <dd>${activeSkill.id}</dd>
                          <dt>Records</dt>
                          <dd>${(this.instancesBySkill[activeSkill.id] ?? []).length}</dd>
                          <dt>Review</dt>
                          <dd>${activeSkill.autonomy ?? 'review'}</dd>
                        `
                      : html`
                          <dt>Skills</dt>
                          <dd>${this.userSkills.length}</dd>
                          ${this.canListDrafts
                            ? html`<dt>Pending drafts</dt>
                                <dd>${this.drafts.length}</dd>`
                            : nothing}
                        `}
                </dl>
              </div>
            `}

        ${page?.page
          ? html`
              <div class="context-card">
                <h3>Provenance</h3>
                <dl class="meta-dl">
                  <dt>Skill</dt>
                  <dd>${page.page.skill}</dd>
                  <dt>Review</dt>
                  <dd>${this.skills.find((s) => s.id === page.page?.skill)?.autonomy ?? 'review'}</dd>
                  ${page.content_sha256
                    ? html`<dt>SHA-256</dt>
                        <dd>${page.content_sha256.slice(0, 16)}</dd>`
                    : nothing}
                </dl>
              </div>
            `
          : nothing}

        <div class="context-card">
          <h3>Backlinks (${inbound.length})</h3>
          ${inbound.length
            ? html`
                <ul class="list">
                  ${inbound.map(
                    (edge) => html`
                      <li>
                        <button
                          class="edge-link"
                          title=${edge.page_id}
                          @click=${() => {
                            this.contextOpen = false;
                            void this.openPage(edge.page_id);
                          }}
                        >
                          <span class="item-stack">
                            <span class="item-title">← ${this.resolvePageTitle(edge.page_id, edge.title)}</span>
                            <span class="item-sub">${edge.page_id}</span>
                          </span>
                        </button>
                      </li>
                    `,
                  )}
                </ul>
              `
            : html`<p class="muted">No inbound backlinks.</p>`}
        </div>

        <div class="context-card">
          <h3>Outbound links (${outbound.length})</h3>
          ${outbound.length
            ? html`
                <ul class="list">
                  ${outbound.map(
                    (edge) => html`
                      <li>
                        <button
                          class="edge-link"
                          title=${edge.page_id}
                          @click=${() => {
                            this.contextOpen = false;
                            void this.openPage(edge.page_id);
                          }}
                        >
                          <span class="item-stack">
                            <span class="item-title">→ ${this.resolvePageTitle(edge.page_id, edge.title)}</span>
                            <span class="item-sub">${edge.page_id}</span>
                          </span>
                        </button>
                      </li>
                    `,
                  )}
                </ul>
              `
            : html`<p class="muted">No outbound links.</p>`}
        </div>
      </aside>
    `;
  }

  override render() {
    return html`
      <div class=${`shell${this.contextOpen ? ' context-open' : ''}`}>
        ${this.renderCatalogue()} ${this.renderDocument()} ${this.renderContextRail()}
      </div>
      <escurel-trigger-dialog
        .open=${this.triggerOpen}
        .transport=${this.transport}
        .skill=${this.triggerSkill}
        .pageId=${this.triggerPageId}
        .mode=${this.triggerMode}
        .skills=${this.skills}
        .runtimes=${this.runtimes}
        @escurel-close=${() => {
          this.triggerOpen = false;
        }}
        @escurel-triggered=${(e: CustomEvent<{ eventId: string }>) => {
          this.statusMessage = `Queued manual run event ${e.detail.eventId}.`;
        }}
      ></escurel-trigger-dialog>
    `;
  }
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
