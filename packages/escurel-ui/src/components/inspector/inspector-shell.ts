import { LitElement, css, html, nothing, type PropertyValues } from 'lit';
import { property, state } from 'lit/decorators.js';
import { parseMarkdown, type Inline } from '../../shared/markdown';
import { hostOf, labelClaimsOtherSite } from '../../shared/links';
import {
  filterToolsByProfile,
  type ToolProfileFilter,
} from '../../shared/toolProfiles';
import { renderMarkdown, markdownStyles } from '../shared/markdown-view';
import type { EditorPageSummary } from '../shared/markdown-editor';
import { ensureMarkdownEditor } from '../shared/markdown-editor-loader';
import { theme } from '../../theme/theme.css';
import {
  resolveCapabilities,
  type CredentialSummary,
  type EndpointProbeResult,
  type EndpointSummary,
  type EscurelCapabilities,
  type EscurelTransport,
  type PackSummary,
  type ToolDescriptor,
  type BindingProbeResult,
  type WebhookDelivery,
} from '../../transport/types';
import type {
  Instance,
  QueryInstanceResponse,
  Runtime,
  UsageReportResponse,
} from '../../shared/types';

export type InspectorTab = 'markdown' | 'tools' | 'agents' | 'runtimes' | 'backends' | 'webhooks';

const MAX_QUERY_DISPLAY_ROWS = 50;

interface ParsedFrontmatterEntry {
  key: string;
  value: string;
}

function splitFrontmatter(source: string): { entries: ParsedFrontmatterEntry[]; body: string } {
  const m = /^---\r?\n([\s\S]*?)\r?\n---\r?\n?([\s\S]*)$/.exec(source);
  if (!m) return { entries: [], body: source };
  const rawFm = m[1] ?? '';
  const body = m[2] ?? '';
  const entries: ParsedFrontmatterEntry[] = [];
  for (const line of rawFm.split(/\r?\n/)) {
    const trimmed = line.trim();
    if (!trimmed || trimmed.startsWith('#')) continue;
    const idx = trimmed.indexOf(':');
    if (idx <= 0) continue;
    entries.push({
      key: trimmed.slice(0, idx).trim(),
      value: trimmed.slice(idx + 1).trim().replace(/^["']|["']$/g, ''),
    });
  }
  return { entries, body };
}

function extractLinksAndWarnings(body: string): {
  wikilinks: string[];
  linkWarnings: string[];
} {
  const wikilinks = new Set<string>();
  const linkWarnings: string[] = [];
  const walkInline = (nodes: Inline[]) => {
    for (const n of nodes) {
      if (n.t === 'wikilink') {
        wikilinks.add(`[[${n.target}]]`);
      } else if (n.t === 'link') {
        const label = n.c.map((c) => ('v' in c ? c.v : '')).join('');
        if (labelClaimsOtherSite(label, n.href)) {
          linkWarnings.push(`Link label "${label}" differs from destination host ${hostOf(n.href)}`);
        }
      } else if ('c' in n && Array.isArray(n.c)) {
        walkInline(n.c);
      }
    }
  };
  for (const b of parseMarkdown(body)) {
    if ('c' in b && Array.isArray(b.c)) {
      if (b.t === 'quote') {
        for (const inner of b.c) {
          if ('c' in inner && Array.isArray(inner.c)) walkInline(inner.c as Inline[]);
        }
      } else {
        walkInline(b.c as Inline[]);
      }
    } else if (b.t === 'ul' || b.t === 'ol') {
      for (const item of b.items) walkInline(item);
    } else if (b.t === 'table') {
      b.head.forEach(walkInline);
      b.rows.forEach((row) => row.forEach(walkInline));
    }
  }
  return { wikilinks: [...wikilinks], linkWarnings };
}

function formatIsoAge(atMs: number): string {
  if (!Number.isFinite(atMs)) return 'unknown';
  return new Date(atMs).toISOString().replace('.000Z', 'Z');
}

function thirtyDayRange(): { since: string; until: string } {
  const now = Date.now();
  return {
    since: new Date(now - 30 * 86_400_000).toISOString(),
    until: new Date(now).toISOString(),
  };
}

export class EscurelInspectorShell extends LitElement {
  @property({ attribute: false })
  transport?: EscurelTransport;

  @property({ type: String })
  activeTab: InspectorTab = 'markdown';

  @property({ type: String })
  markdownSource = '';

  @property({ type: String })
  initialQueryRef = '';

  @property({ type: String })
  defaultToolProfile?: ToolProfileFilter;

  @state() private caps?: EscurelCapabilities;
  @state() private loading = false;
  @state() private error?: string;

  // Markdown wikilink resolution status
  @state() private resolvedLinks: Record<string, 'valid' | 'missing' | 'unchecked'> = {};

  // Tools Catalogue
  @state() private tools: ToolDescriptor[] = [];
  @state() private toolProfile: ToolProfileFilter = 'all';

  // Agents
  @state() private agents: Instance[] = [];
  @state() private agentUsage?: UsageReportResponse;
  @state() private agentUsageNotice?: string;

  // Runtimes
  @state() private runtimes: Runtime[] = [];

  // Backends & Packs
  @state() private credentials: CredentialSummary[] = [];
  @state() private endpoints: EndpointSummary[] = [];
  @state() private endpointProbes: EndpointProbeResult[] = [];
  @state() private bindingProbes: BindingProbeResult[] = [];
  @state() private packs: PackSummary[] = [];
  @state() private queryRef = '';
  @state() private queryParamsText = '{}';
  @state() private queryResult?: QueryInstanceResponse;
  @state() private queryError?: string;
  @state() private probingEndpoints = false;
  @state() private probingBindings = false;
  @state() private runningQuery = false;

  // Webhooks & Shadow Metadata
  @state() private webhookConfigured = false;
  @state() private webhookDeliveries: WebhookDelivery[] = [];

  private loadedTabs = new Set<InspectorTab>();

  static override styles = [
    theme,
    markdownStyles,
    css`
      :host {
        display: flex;
        flex-direction: column;
        box-sizing: border-box;
        width: 100%;
        max-width: 100%;
        min-width: 0;
        height: 100%;
        min-height: 0;
        overflow: hidden;
        container-type: inline-size;
        background: var(--vscode-editor-background);
        color: var(--vscode-foreground);
        font-family: var(--vscode-font-family);
        font-size: var(--vscode-font-size);
      }

      *,
      *::before,
      *::after {
        box-sizing: border-box;
      }

      header.shell-header {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px 16px;
        width: 100%;
        min-width: 0;
        padding: 10px 16px;
        background: var(--vscode-sideBar-background);
        border-bottom: 1px solid var(--escurel-border);
        flex-shrink: 0;
      }

      .brand {
        display: flex;
        align-items: center;
        gap: 8px;
        min-width: 0;
        font-weight: 600;
      }

      .meta {
        display: flex;
        align-items: center;
        gap: 6px;
        min-width: 0;
        max-width: 100%;
        flex-shrink: 0;
        color: var(--escurel-muted);
        font-size: 0.9em;
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
      }

      .meta-subject {
        min-width: 0;
        overflow: hidden;
        text-overflow: ellipsis;
      }

      .meta-tenant {
        flex-shrink: 0;
      }

      nav.tabs {
        display: flex;
        flex-wrap: wrap;
        gap: 4px;
        width: 100%;
        min-width: 0;
        padding: 6px 16px;
        background: var(--vscode-sideBar-background);
        border-bottom: 1px solid var(--escurel-border);
        flex-shrink: 0;
      }

      button.tab {
        appearance: none;
        font: inherit;
        background: transparent;
        color: var(--vscode-foreground);
        border: 1px solid transparent;
        border-radius: 6px;
        padding: 5px 10px;
        cursor: pointer;
      }

      button.tab:hover {
        background: var(--vscode-list-hoverBackground);
      }

      button.tab[aria-selected='true'] {
        background: var(--vscode-editor-background);
        border-color: var(--vscode-focusBorder);
        color: var(--vscode-textLink-foreground);
        font-weight: 600;
      }

      button.action {
        font: inherit;
        background: var(--vscode-button-background);
        color: var(--vscode-button-foreground);
        border: 1px solid transparent;
        border-radius: 6px;
        padding: 5px 10px;
        cursor: pointer;
      }

      button.action:hover:not(:disabled) {
        background: var(--vscode-button-hoverBackground);
      }

      button.action.secondary {
        background: var(--vscode-button-secondaryBackground);
        color: var(--vscode-button-secondaryForeground);
        border-color: var(--escurel-border);
      }

      button.action.secondary:hover:not(:disabled) {
        background: var(--vscode-button-secondaryHoverBackground);
      }

      button:focus-visible,
      textarea:focus-visible,
      input:focus-visible {
        outline: 2px solid var(--vscode-focusBorder);
        outline-offset: 1px;
      }

      main.shell-body {
        flex: 1;
        width: 100%;
        min-width: 0;
        min-height: 0;
        overflow: auto;
        padding: 14px 16px;
      }

      .tool-profile-bar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px 12px;
        margin-bottom: 12px;
      }

      .segmented {
        display: inline-flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 2px;
        padding: 3px;
        border-radius: 8px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background);
      }

      button.seg-btn {
        appearance: none;
        font: inherit;
        font-size: 0.88em;
        font-weight: 500;
        line-height: 1.2;
        padding: 5px 11px;
        border-radius: 6px;
        border: 1px solid transparent;
        background: transparent;
        color: var(--escurel-muted);
        cursor: pointer;
        white-space: nowrap;
      }

      button.seg-btn:hover {
        color: var(--vscode-foreground);
        background: var(--vscode-list-hoverBackground);
      }

      button.seg-btn[aria-pressed='true'] {
        background: color-mix(in srgb, var(--vscode-charts-blue) 14%, var(--vscode-editor-background));
        border-color: color-mix(in srgb, var(--vscode-charts-blue) 40%, var(--escurel-border));
        color: var(--vscode-textLink-foreground);
        font-weight: 600;
      }

      .tool-profile-hint {
        color: var(--escurel-muted);
        font-size: 0.85em;
      }

      .grid-two {
        display: grid;
        grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
        gap: 14px;
      }

      @container (max-width: 860px) {
        .grid-two {
          grid-template-columns: minmax(0, 1fr);
        }
      }

      .card {
        background: var(--vscode-editorWidget-background);
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        padding: 12px;
        margin-bottom: 12px;
      }

      .card h2,
      .card h3 {
        margin: 0 0 8px;
        font-size: 1em;
        font-weight: 600;
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
      }

      .badge {
        display: inline-flex;
        align-items: center;
        gap: 4px;
        padding: 1px 6px;
        border-radius: 999px;
        font-size: 0.8em;
        background: var(--vscode-badge-background);
        color: var(--vscode-badge-foreground);
        border: 1px solid var(--escurel-border);
      }

      .badge.ok,
      .badge.warn,
      .badge.bad,
      .badge.accent,
      .badge.admin {
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
      }

      .badge.ok {
        color: var(--vscode-charts-green);
      }

      .badge.warn {
        color: var(--vscode-editorWarning-foreground);
      }

      .badge.bad {
        color: var(--vscode-errorForeground);
      }

      .badge.accent {
        color: var(--vscode-charts-blue);
      }

      .badge.admin {
        color: var(--vscode-charts-purple);
      }

      .badge-row {
        display: flex;
        flex-wrap: wrap;
        gap: 4px;
      }

      textarea.md-input,
      input.field,
      textarea.field {
        width: 100%;
        box-sizing: border-box;
        font-family: var(--vscode-editor-font-family);
        font-size: 0.92em;
        padding: 8px;
        border-radius: 6px;
        border: 1px solid var(--vscode-input-border);
        background: var(--vscode-input-background);
        color: var(--vscode-input-foreground);
      }

      textarea.md-input {
        min-height: 240px;
        resize: vertical;
      }

      .table-wrap {
        overflow-x: auto;
      }

      table {
        width: 100%;
        border-collapse: collapse;
        font-size: 0.92em;
      }

      th,
      td {
        text-align: left;
        padding: 6px 8px;
        border-bottom: 1px solid var(--escurel-border);
        vertical-align: top;
      }

      th {
        color: var(--escurel-muted);
        font-weight: 600;
        background: var(--vscode-sideBar-background);
      }

      .mono {
        font-family: var(--vscode-editor-font-family);
      }

      .muted {
        color: var(--escurel-muted);
      }

      .error-box {
        padding: 8px 10px;
        border-radius: 6px;
        border: 1px solid var(--vscode-errorForeground);
        color: var(--vscode-errorForeground);
        margin-bottom: 10px;
      }

      .toolbar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        margin-bottom: 10px;
      }

      .query-form {
        display: grid;
        grid-template-columns: minmax(140px, 1fr) minmax(160px, 2fr) auto;
        gap: 8px;
        align-items: center;
        margin-bottom: 10px;
      }

      @container (max-width: 720px) {
        .query-form {
          grid-template-columns: minmax(0, 1fr);
        }
      }

      .preview-box {
        border: 1px solid var(--escurel-border);
        border-radius: 6px;
        padding: 10px;
        background: var(--vscode-editor-background);
      }

      .empty {
        padding: 16px;
        text-align: center;
        color: var(--escurel-muted);
      }

      .kv-list {
        display: grid;
        grid-template-columns: auto minmax(0, 1fr);
        gap: 4px 12px;
        margin: 0;
      }

      .kv-list dt {
        color: var(--escurel-muted);
        font-family: var(--vscode-editor-font-family);
      }

      .kv-list dd {
        margin: 0;
        word-break: break-word;
      }
    `,
  ];

  protected override willUpdate(changed: PropertyValues): void {
    if (changed.has('defaultToolProfile')) {
      this.toolProfile = this.defaultToolProfile ?? 'all';
    }
    if (changed.has('initialQueryRef') && this.initialQueryRef && this.queryRef !== this.initialQueryRef) {
      this.queryRef = this.initialQueryRef;
    }
    if (changed.has('transport') && this.transport) {
      this.toolProfile = this.defaultToolProfile ?? 'all';
    }
  }

  protected override updated(changed: PropertyValues): void {
    if (changed.has('transport') && this.transport) {
      this.loadedTabs.clear();
      queueMicrotask(() => void this.bootstrap());
    } else if (changed.has('activeTab') && this.transport) {
      queueMicrotask(() => void this.loadTab(this.activeTab));
    }
    const tabs = this.visibleTabs();
    const showingMarkdownTab =
      !(this.loading && !this.caps) &&
      (this.activeTab === 'markdown' ||
        (Boolean(this.caps) && !tabs.some((t) => t.id === this.activeTab)));
    if (showingMarkdownTab && !customElements.get('escurel-markdown-editor')) {
      void ensureMarkdownEditor().then((loaded) => {
        if (loaded) this.requestUpdate();
      });
    }
  }

  private async bootstrap(): Promise<void> {
    if (!this.transport) return;
    this.loading = true;
    this.error = undefined;
    try {
      this.caps = await resolveCapabilities(this.transport);
      await this.loadTab(this.activeTab);
    } catch (e) {
      this.error = e instanceof Error ? e.message : String(e);
    } finally {
      this.loading = false;
    }
  }

  private async loadTab(tab: InspectorTab, force = false): Promise<void> {
    if (!this.transport) return;
    if (!force && this.loadedTabs.has(tab)) return;
    this.error = undefined;
    try {
      if (tab === 'tools') {
        this.tools = this.transport.listToolDescriptors
          ? await this.transport.listToolDescriptors()
          : (await this.transport.listTools()).map((name) => ({ name }));
        this.loadedTabs.add(tab);
      } else if (tab === 'agents' && this.caps?.hasAgents) {
        this.agents = this.transport.listAgents ? await this.transport.listAgents() : [];
        if (this.caps.isAdmin && this.transport.usageReport) {
          try {
            this.agentUsage = await this.transport.usageReport({
              group_by: ['agent'],
              ...thirtyDayRange(),
            });
            this.agentUsageNotice = undefined;
          } catch (err) {
            this.agentUsage = undefined;
            this.agentUsageNotice = err instanceof Error ? err.message : 'Run metrics require admin access.';
          }
        } else {
          this.agentUsage = undefined;
          this.agentUsageNotice = '30d run and cost metrics require an admin sign-in.';
        }
        this.loadedTabs.add(tab);
      } else if (tab === 'runtimes' && this.caps?.hasRuntimes) {
        const res = this.transport.listRuntimes
          ? await this.transport.listRuntimes()
          : { runtimes: [] };
        this.runtimes = res.runtimes ?? [];
        this.loadedTabs.add(tab);
      } else if (tab === 'backends' && this.caps?.hasBackends) {
        const [creds, eps, packs] = await Promise.all([
          this.transport.listCredentials?.().catch(() => ({ credentials: [] })),
          this.transport.listEndpoints?.().catch(() => ({ endpoints: [] })),
          this.transport.listPacks?.().catch(() => ({ packs: [] })),
        ]);
        this.credentials = creds?.credentials ?? [];
        this.endpoints = eps?.endpoints ?? [];
        this.packs = packs?.packs ?? [];
        this.loadedTabs.add(tab);
      } else if (tab === 'webhooks' && this.caps?.hasWebhooks) {
        const res = await this.transport.listWebhookDeliveries?.(100);
        this.webhookConfigured = Boolean(res?.configured);
        this.webhookDeliveries = res?.deliveries ?? [];
        this.loadedTabs.add(tab);
      }
    } catch (e) {
      this.error = e instanceof Error ? e.message : String(e);
    }
  }

  private selectTab(tab: InspectorTab): void {
    this.activeTab = tab;
  }

  private async validateWikilinks(links: string[]): Promise<void> {
    if (!this.transport || !links.length) return;
    const next: Record<string, 'valid' | 'missing' | 'unchecked'> = { ...this.resolvedLinks };
    await Promise.all(
      links.map(async (wl) => {
        try {
          const res = await this.transport!.resolve(wl);
          next[wl] = res.exists ? 'valid' : 'missing';
        } catch {
          next[wl] = 'unchecked';
        }
      }),
    );
    this.resolvedLinks = next;
  }

  private async runEndpointProbe(): Promise<void> {
    if (!this.transport?.validateEndpoints) return;
    this.probingEndpoints = true;
    try {
      const res = await this.transport.validateEndpoints();
      this.endpointProbes = res.endpoints ?? [];
    } catch (e) {
      this.error = e instanceof Error ? e.message : String(e);
    } finally {
      this.probingEndpoints = false;
    }
  }

  private async runBindingProbe(): Promise<void> {
    if (!this.transport?.validateBindings) return;
    this.probingBindings = true;
    try {
      const res = await this.transport.validateBindings();
      this.bindingProbes = res.bindings ?? [];
    } catch (e) {
      this.error = e instanceof Error ? e.message : String(e);
    } finally {
      this.probingBindings = false;
    }
  }

  private async runQueryInstance(): Promise<void> {
    if (!this.transport?.queryInstance) return;
    this.runningQuery = true;
    this.queryError = undefined;
    try {
      const parsed = this.queryParamsText.trim()
        ? (JSON.parse(this.queryParamsText) as Record<string, unknown>)
        : {};
      if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
        throw new Error('Parameters must be a JSON object.');
      }
      const typedParams: Record<string, string | number | boolean> = {};
      for (const [k, v] of Object.entries(parsed)) {
        if (typeof v === 'string' || typeof v === 'number' || typeof v === 'boolean') {
          typedParams[k] = v;
        } else {
          typedParams[k] = JSON.stringify(v);
        }
      }
      this.queryResult = await this.transport.queryInstance({
        ref: this.queryRef.trim(),
        params: typedParams,
      });
    } catch (e) {
      this.queryError = e instanceof Error ? e.message : String(e);
    } finally {
      this.runningQuery = false;
    }
  }

  private visibleTabs(): Array<{ id: InspectorTab; label: string }> {
    const tabs: Array<{ id: InspectorTab; label: string }> = [
      { id: 'markdown', label: 'Markdown' },
      { id: 'tools', label: 'Tools' },
    ];
    if (this.caps?.hasAgents) tabs.push({ id: 'agents', label: 'Agents' });
    if (this.caps?.hasRuntimes) tabs.push({ id: 'runtimes', label: 'Runtimes' });
    if (this.caps?.hasBackends) tabs.push({ id: 'backends', label: 'Backends & Packs' });
    if (this.caps?.hasWebhooks) tabs.push({ id: 'webhooks', label: 'Webhooks & Shadow' });
    return tabs;
  }

  private renderMarkdownTab() {
    const { entries, body } = splitFrontmatter(this.markdownSource);
    const { wikilinks, linkWarnings } = extractLinksAndWarnings(body);
    return html`
      <div class="grid-two">
        <div class="card">
          <h2>
            <span>Markdown Inspector</span>
            <button
              type="button"
              class="action secondary"
              data-action="validate-links"
              @click=${() => void this.validateWikilinks(wikilinks)}
            >
              Validate wikilinks (${wikilinks.length})
            </button>
          </h2>
          ${customElements.get('escurel-markdown-editor')
            ? html`<escurel-markdown-editor
                class="md-input-enhanced"
                .value=${this.markdownSource}
                .hidePreviewToggle=${true}
                .pages=${[] as EditorPageSummary[]}
                .placeholder=${"Paste a page's Markdown here to check its frontmatter and wikilinks."}
                @escurel-change=${(e: CustomEvent<{ value: string }>) => {
                  this.markdownSource = e.detail.value;
                }}
              ></escurel-markdown-editor>`
            : html`<textarea
                class="md-input"
                aria-label="Markdown source"
                placeholder="Paste a page's Markdown here to check its frontmatter and wikilinks."
                .value=${this.markdownSource}
                @input=${(e: Event) => {
                  this.markdownSource = (e.target as HTMLTextAreaElement).value;
                }}
              ></textarea>`}
        </div>
        <div>
          <div class="card">
            <h3>Frontmatter (${entries.length})</h3>
            ${entries.length
              ? html`<dl class="kv-list">
                  ${entries.map((entry) => html`<dt>${entry.key}</dt><dd>${entry.value}</dd>`)}
                </dl>`
              : html`<div class="muted">No frontmatter block detected.</div>`}
          </div>
          <div class="card">
            <h3>Wikilinks (${wikilinks.length})</h3>
            ${wikilinks.length
              ? html`<div class="badge-row">
                  ${wikilinks.map((wl) => {
                    const status = this.resolvedLinks[wl] ?? 'unchecked';
                    const cls = status === 'valid' ? 'ok' : status === 'missing' ? 'bad' : '';
                    return html`<span class="badge mono ${cls}">${wl} · ${status}</span>`;
                  })}
                </div>`
              : html`<div class="muted">No wikilinks found.</div>`}
            ${linkWarnings.map((w) => html`<div class="error-box">${w}</div>`)}
          </div>
          <div class="card">
            <h3>Preview</h3>
            <div class="preview-box md">${renderMarkdown(body)}</div>
          </div>
        </div>
      </div>
    `;
  }

  private renderToolsTab() {
    const personalTools = filterToolsByProfile(this.tools, 'personal');
    const knowledgeTools = filterToolsByProfile(this.tools, 'knowledge');
    const filteredTools = filterToolsByProfile(this.tools, this.toolProfile);
    const agentTools = filteredTools.filter((t) => (t.scope ?? 'agent') !== 'admin');
    const adminTools = filteredTools.filter((t) => t.scope === 'admin');
    const renderGroup = (title: string, list: ToolDescriptor[]) => html`
      <div class="card">
        <h2>
          <span>${title}</span>
          <span class="badge">${list.length}</span>
        </h2>
        ${list.length
          ? html`<div class="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th>Tool</th>
                    <th>Safety Badges</th>
                    <th>Description</th>
                  </tr>
                </thead>
                <tbody>
                  ${list.map((t) => html`
                    <tr>
                      <td class="mono">${t.name}</td>
                      <td>
                        <div class="badge-row">
                          <span class="badge ${t.scope === 'admin' ? 'admin' : 'accent'}"
                            >${t.scope ?? 'agent'}</span
                          >
                          ${t.annotations?.readOnlyHint
                            ? html`<span class="badge ok">read-only</span>`
                            : nothing}
                          ${t.annotations?.destructiveHint
                            ? html`<span class="badge bad">destructive</span>`
                            : nothing}
                          ${t.annotations?.idempotentHint
                            ? html`<span class="badge">idempotent</span>`
                            : nothing}
                          ${t._meta?.ui?.resourceUri
                            ? html`<span class="badge accent">mcp-app</span>`
                            : nothing}
                        </div>
                      </td>
                      <td class="muted">${t.description ?? ''}</td>
                    </tr>
                  `)}
                </tbody>
              </table>
            </div>`
          : html`<div class="muted">None exposed for this token.</div>`}
      </div>
    `;
    const profileHint =
      this.toolProfile === 'personal'
        ? 'Compact surface AI clients receive via ?profile=personal.'
        : this.toolProfile === 'knowledge'
          ? 'Personal tools plus events, validation, blobs, and SQL queries.'
          : 'Every tool exposed by the active server.';
    return html`
      <div class="tool-profile-bar" role="group" aria-label="Tool profile filter">
        <div class="segmented">
          <button
            type="button"
            class="seg-btn"
            data-tool-profile="personal"
            aria-pressed=${this.toolProfile === 'personal' ? 'true' : 'false'}
            @click=${() => {
              this.toolProfile = 'personal';
            }}
          >
            Personal (Claude/Codex · ${personalTools.length})
          </button>
          <button
            type="button"
            class="seg-btn"
            data-tool-profile="knowledge"
            aria-pressed=${this.toolProfile === 'knowledge' ? 'true' : 'false'}
            @click=${() => {
              this.toolProfile = 'knowledge';
            }}
          >
            Knowledge (${knowledgeTools.length})
          </button>
          <button
            type="button"
            class="seg-btn"
            data-tool-profile="all"
            aria-pressed=${this.toolProfile === 'all' ? 'true' : 'false'}
            @click=${() => {
              this.toolProfile = 'all';
            }}
          >
            All (${this.tools.length})
          </button>
        </div>
        <span class="tool-profile-hint">${profileHint}</span>
      </div>
      ${renderGroup('Agent Scope Tools', agentTools)}
      ${adminTools.length ? renderGroup('Admin Scope Tools', adminTools) : nothing}
    `;
  }

  private renderAgentsTab() {
    const byAgent = new Map(
      (this.agentUsage?.rows ?? []).map((r) => [r.group.agent ?? '', r] as const),
    );
    return html`
      <div class="card">
        <h2>
          <span>Agent Profiles</span>
          <span class="badge">${this.agents.length}</span>
        </h2>
        ${this.agentUsageNotice ? html`<p class="muted">${this.agentUsageNotice}</p>` : nothing}
        ${this.agents.length
          ? html`<div class="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th>Agent</th>
                    <th>Harness / Model</th>
                    <th>Skills</th>
                    <th>30d Runs</th>
                    <th>Cost (USD)</th>
                  </tr>
                </thead>
                <tbody>
                  ${this.agents.map((a) => {
                    const id = String(a.frontmatter.id ?? a.page_id);
                    const harness = String(a.frontmatter.harness ?? 'default');
                    const model = String(a.frontmatter.model ?? '');
                    const skills = Array.isArray(a.frontmatter.skills)
                      ? a.frontmatter.skills.map(String).join(', ')
                      : '';
                    const usage = byAgent.get(`agent:${id}`);
                    return html`
                      <tr>
                        <td class="mono">${id}</td>
                        <td>${[harness, model].filter(Boolean).join(' · ')}</td>
                        <td class="mono">${skills}</td>
                        <td>${usage ? `${usage.runs} runs` : '—'}</td>
                        <td>${usage ? `$${usage.cost_usd.toFixed(2)}` : '—'}</td>
                      </tr>
                    `;
                  })}
                </tbody>
              </table>
            </div>`
          : html`<div class="empty">No agent profiles configured.</div>`}
      </div>
    `;
  }

  private renderRuntimesTab() {
    return html`
      <div class="card">
        <h2>
          <span>Registered Runtimes</span>
          <button
            type="button"
            class="action secondary"
            @click=${() => void this.loadTab('runtimes', true)}
          >
            Refresh
          </button>
        </h2>
        ${this.runtimes.length
          ? html`<div class="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th>Runner</th>
                    <th>Status</th>
                    <th>Harnesses</th>
                    <th>Labels</th>
                    <th>Active Runs</th>
                    ${this.caps?.isAdmin ? html`<th>Version</th>` : nothing}
                  </tr>
                </thead>
                <tbody>
                  ${this.runtimes.map((r) => {
                    const statusCls =
                      r.status === 'online' ? 'ok' : r.status === 'stale' ? 'warn' : 'bad';
                    return html`
                      <tr>
                        <td class="mono">${r.runner_id}</td>
                        <td><span class="badge ${statusCls}">${r.status}</span></td>
                        <td>
                          <div class="badge-row">
                            ${r.harnesses.map(
                              (h) => html`<span class="badge ${h.available === false ? 'bad' : ''}"
                                >${h.name}${h.version ? ` ${h.version}` : ''}${h.available === false
                                  ? ' (unavailable)'
                                  : ''}</span
                              >`,
                            )}
                          </div>
                        </td>
                        <td class="mono">${r.labels.join(', ')}</td>
                        <td>${r.live_runs}${r.max_concurrent ? ` / ${r.max_concurrent}` : ''}</td>
                        ${this.caps?.isAdmin
                          ? html`<td class="mono">${r.version ?? '—'}</td>`
                          : nothing}
                      </tr>
                    `;
                  })}
                </tbody>
              </table>
            </div>`
          : html`<div class="empty">No runtimes reporting yet.</div>`}
      </div>
    `;
  }

  private renderBackendsTab() {
    const epProbeMap = new Map(this.endpointProbes.map((p) => [p.name, p]));
    const rows = this.queryResult?.rows ?? [];
    const displayRows = rows.slice(0, MAX_QUERY_DISPLAY_ROWS);
    const columns: string[] =
      this.queryResult?.schema?.map((c) => c.name) ??
      (displayRows[0] ? Object.keys(displayRows[0]) : []);

    return html`
      <div class="grid-two">
        <div class="card">
          <h3>
            <span>Credentials (names only)</span>
            <span class="badge admin">admin</span>
          </h3>
          ${this.credentials.length
            ? html`<table>
                <thead><tr><th>Name</th><th>Connector</th><th>Created By</th></tr></thead>
                <tbody>
                  ${this.credentials.map(
                    (c) => html`<tr>
                      <td class="mono">${c.name}</td>
                      <td><span class="badge">${c.connector}</span></td>
                      <td class="muted">${c.created_by ?? '—'}</td>
                    </tr>`,
                  )}
                </tbody>
              </table>`
            : html`<div class="muted">No credentials registered.</div>`}
        </div>

        <div class="card">
          <h3>
            <span>Subscribed Skill Packs</span>
            <span class="badge">${this.packs.length}</span>
          </h3>
          ${this.packs.length
            ? html`<table>
                <thead><tr><th>Pack</th><th>Version</th><th>Hash</th></tr></thead>
                <tbody>
                  ${this.packs.map(
                    (p) => html`<tr>
                      <td class="mono">${p.pack_id}</td>
                      <td>${p.version}</td>
                      <td class="mono muted">${p.content_hash ?? '—'}</td>
                    </tr>`,
                  )}
                </tbody>
              </table>`
            : html`<div class="muted">No packs subscribed.</div>`}
        </div>
      </div>

      <div class="card">
        <h3>
          <span>Remote OpenAPI / MCP Endpoints</span>
          <button
            type="button"
            class="action secondary"
            data-action="probe-endpoints"
            ?disabled=${this.probingEndpoints}
            @click=${() => void this.runEndpointProbe()}
          >
            ${this.probingEndpoints ? 'Probing…' : 'Probe endpoints'}
          </button>
        </h3>
        ${this.endpoints.length
          ? html`<div class="table-wrap">
              <table>
                <thead><tr><th>Name</th><th>Kind</th><th>Base URL</th><th>Auth</th><th>Probe</th></tr></thead>
                <tbody>
                  ${this.endpoints.map((ep) => {
                    const probe = epProbeMap.get(ep.name);
                    return html`<tr>
                      <td class="mono">${ep.name}</td>
                      <td><span class="badge">${ep.kind}</span></td>
                      <td class="mono">${ep.base_url}</td>
                      <td>${ep.auth_scheme}${ep.secret_kind ? ` (${ep.secret_kind})` : ''}</td>
                      <td>
                        ${probe
                          ? html`<span class="badge ${probe.status === 'ok' ? 'ok' : 'bad'}"
                              >${probe.status}${probe.detail ? ` · ${probe.detail}` : ''}</span
                            >`
                          : html`<span class="muted">not probed</span>`}
                      </td>
                    </tr>`;
                  })}
                </tbody>
              </table>
            </div>`
          : html`<div class="muted">No remote endpoints registered.</div>`}
      </div>

      <div class="card">
        <h3>
          <span>SQL View Binding Drift</span>
          <button
            type="button"
            class="action secondary"
            data-action="probe-bindings"
            ?disabled=${this.probingBindings}
            @click=${() => void this.runBindingProbe()}
          >
            ${this.probingBindings ? 'Checking…' : 'Validate bindings'}
          </button>
        </h3>
        ${this.bindingProbes.length
          ? html`<div class="table-wrap">
              <table>
                <thead><tr><th>Page</th><th>View</th><th>Status</th><th>Detail</th></tr></thead>
                <tbody>
                  ${this.bindingProbes.map(
                    (b) => html`<tr>
                      <td class="mono">${b.page_id}</td>
                      <td class="mono">${b.view}</td>
                      <td><span class="badge ${b.status === 'ok' ? 'ok' : 'warn'}">${b.status}</span></td>
                      <td class="muted">${b.detail ?? ''}</td>
                    </tr>`,
                  )}
                </tbody>
              </table>
            </div>`
          : html`<div class="muted">Click "Validate bindings" to check SQL view schema health.</div>`}
      </div>

      <div class="card">
        <h3><span>Query Instance Runner</span><span class="badge">max ${MAX_QUERY_DISPLAY_ROWS} rows</span></h3>
        <div class="query-form">
          <input
            class="field mono"
            aria-label="Query reference"
            placeholder="query reference"
            .value=${this.queryRef}
            @input=${(e: Event) => {
              this.queryRef = (e.target as HTMLInputElement).value;
            }}
          />
          <input
            class="field mono"
            aria-label="Query parameters JSON"
            placeholder="{}"
            .value=${this.queryParamsText}
            @input=${(e: Event) => {
              this.queryParamsText = (e.target as HTMLInputElement).value;
            }}
          />
          <button
            type="button"
            class="action"
            data-action="run-query"
            ?disabled=${this.runningQuery}
            @click=${() => void this.runQueryInstance()}
          >
            ${this.runningQuery ? 'Running…' : 'Run query'}
          </button>
        </div>
        ${this.queryError ? html`<div class="error-box">${this.queryError}</div>` : nothing}
        ${this.queryResult
          ? html`<div class="table-wrap">
              <table>
                <thead>
                  <tr>
                    ${columns.map((c) => html`<th class="mono">${c}</th>`)}
                  </tr>
                </thead>
                <tbody>
                  ${displayRows.map(
                    (row) => html`<tr>
                      ${columns.map((col) => html`<td class="mono">${String(row[col] ?? '')}</td>`)}
                    </tr>`,
                  )}
                </tbody>
              </table>
              ${rows.length > MAX_QUERY_DISPLAY_ROWS || this.queryResult.truncated
                ? html`<div class="muted">
                    Showing ${displayRows.length} of ${rows.length} rows (truncated for display).
                  </div>`
                : nothing}
            </div>`
          : nothing}
      </div>
    `;
  }

  private renderWebhooksTab() {
    return html`
      <div class="card">
        <h2>
          <span>Outbound Webhook Deliveries</span>
          <span class="badge ${this.webhookConfigured ? 'ok' : 'warn'}"
            >${this.webhookConfigured ? 'configured' : 'not configured'}</span
          >
        </h2>
        ${this.webhookDeliveries.length
          ? html`<div class="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th>Event ID</th>
                    <th>Timestamp</th>
                    <th>Status</th>
                    <th>HTTP</th>
                    <th>Detail</th>
                  </tr>
                </thead>
                <tbody>
                  ${this.webhookDeliveries.map(
                    (d) => html`<tr>
                      <td class="mono">${d.event_id}</td>
                      <td class="mono muted">${formatIsoAge(d.at_ms)}</td>
                      <td><span class="badge ${d.ok ? 'ok' : 'bad'}">${d.ok ? 'ok' : 'failed'}</span></td>
                      <td class="mono">${d.http_status ?? '—'}</td>
                      <td class="muted">${d.error ?? ''}</td>
                    </tr>`,
                  )}
                </tbody>
              </table>
            </div>`
          : html`<div class="empty">No webhook deliveries recorded yet.</div>`}
      </div>
      <div class="card">
        <h3><span>Shadow & Remote Backend Metadata</span><span class="badge">read-only</span></h3>
        <dl class="kv-list">
          <dt>Subject</dt>
          <dd class="mono">${this.caps?.subject ?? 'local'}</dd>
          <dt>Tenant</dt>
          <dd class="mono">${this.caps?.tenant ?? 'default'}</dd>
          <dt>Admin</dt>
          <dd>${this.caps?.isAdmin ? 'yes' : 'no'}</dd>
          <dt>Available Tools</dt>
          <dd>${this.caps?.availableTools.length ?? 0}</dd>
        </dl>
      </div>
    `;
  }

  override render() {
    const tabs = this.visibleTabs();
    const current = tabs.some((t) => t.id === this.activeTab) ? this.activeTab : 'markdown';
    return html`
      <header class="shell-header">
        <div class="brand">
          <span>Escurel Inspector</span>
          ${this.caps?.isAdmin
            ? html`<span class="badge admin">admin</span>`
            : html`<span class="badge">solo</span>`}
        </div>
        <div class="meta" title=${[this.caps?.subject ?? 'offline', this.caps?.tenant].filter(Boolean).join(' · ')}>
          <span class="meta-subject mono">${this.caps?.subject ?? 'offline'}</span>
          ${this.caps?.tenant ? html`<span class="meta-tenant">· ${this.caps.tenant}</span>` : nothing}
        </div>
      </header>
      <nav class="tabs" role="tablist" aria-label="Inspector views">
        ${tabs.map(
          (t) => html`<button
            type="button"
            role="tab"
            class="tab"
            data-tab=${t.id}
            aria-selected=${current === t.id ? 'true' : 'false'}
            @click=${() => this.selectTab(t.id)}
          >
            ${t.label}
          </button>`,
        )}
      </nav>
      <main class="shell-body">
        ${this.error ? html`<div class="error-box">${this.error}</div>` : nothing}
        ${this.loading && !this.caps
          ? html`<div class="empty">Loading capabilities…</div>`
          : current === 'markdown'
            ? this.renderMarkdownTab()
            : current === 'tools'
              ? this.renderToolsTab()
              : current === 'agents'
                ? this.renderAgentsTab()
                : current === 'runtimes'
                  ? this.renderRuntimesTab()
                  : current === 'backends'
                    ? this.renderBackendsTab()
                    : this.renderWebhooksTab()}
      </main>
    `;
  }
}

if (!customElements.get('escurel-inspector-shell')) {
  customElements.define('escurel-inspector-shell', EscurelInspectorShell);
}
