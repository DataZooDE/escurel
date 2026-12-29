import { css, html, nothing, type TemplateResult } from 'lit';
import { hostOf, labelClaimsOtherSite } from '../../shared/links';
import {
  chartKey,
  isVizLang,
  parseMarkdown,
  parseVizFence,
  type AlertVariant,
  type Block,
  type Inline,
  type VizFenceMeta,
} from '../../shared/markdown';
import type { RenderedVizBlock } from '../../shared/types';
import { warnIcon } from './icons';

const ALERT_LABELS: Record<AlertVariant, string> = {
  note: 'Note',
  tip: 'Tip',
  important: 'Important',
  warning: 'Warning',
  caution: 'Caution',
};

const VIZ_ERROR_LABELS: Record<string, string> = {
  timeout: 'Timed out',
  sql_error: 'SQL error',
  sandbox_blocked: 'Blocked by sandbox',
  safety_rejected: 'Safety check failed',
  setup_failed: 'Setup failed',
};

const VIZ_KIND_LABELS: Record<string, string> = {
  chart: 'Chart',
  table: 'Table',
  kpi: 'KPI',
  map: 'Map',
  diagram: 'Diagram',
  dashboard: 'Dashboard',
};

/** Optional host settings passed into `renderMarkdown`. */
export interface RenderMarkdownOptions {
  /** Show a keyboard-operable Retry button on failed visualization blocks when the host supports refresh. */
  canRetry?: boolean;
}

/** A chart the host has fetched and checked: a `data:` image and its text description. */
export interface ChartImage {
  src: string;
  alt: string;
}

/**
 * Charts the host resolved for this body, by `chartKey`. The webview draws only what is in here and
 * cannot ask for more: a reference the host did not resolve is shown as its alt text.
 */
export type ChartImages = ReadonlyMap<string, ChartImage>;

// Set for the duration of one (synchronous) render; the templates it builds close over nothing else.
let charts: ChartImages | undefined;
let vizBlocks: readonly RenderedVizBlock[] | undefined;
let vizOptions: RenderMarkdownOptions | undefined;
let vizCursor = 0;

/** Only drawing-only base64 SVG data URIs emitted by the server are accepted for `<img src>`. */
const SAFE_SVG_DATA_URI = /^data:image\/svg\+xml;base64,[A-Za-z0-9+/=]+$/;

function vizAltText(meta: VizFenceMeta, match: RenderedVizBlock, caption?: string): string {
  const directiveAlt = meta.alt?.trim();
  if (directiveAlt) return directiveAlt;
  const serverAlt = match.alt?.trim();
  if (serverAlt) return serverAlt;
  const kindLabel = VIZ_KIND_LABELS[match.kind] ?? 'Visualization';
  const isOpaqueLabel =
    !match.label || /^viz-\d+$/i.test(match.label);
  const title = caption?.trim() || (!isOpaqueLabel ? match.label : undefined);
  const summary = match.text_summary?.trim();
  if (title && summary) return `${kindLabel}: ${title} — ${summary}`;
  if (title) return `${kindLabel}: ${title}`;
  if (summary) return `${kindLabel}: ${summary}`;
  return `${kindLabel} visualization`;
}

function vizErrorBadge(errorCode?: string): string {
  if (!errorCode) return 'Render error';
  return VIZ_ERROR_LABELS[errorCode] ?? 'Render error';
}

/**
 * Markdown as elements. The tree comes from `parseMarkdown`, which already refuses everything
 * dangerous (raw HTML is text, images are their alt text, a link needs an http(s) or mailto
 * target), and this only builds Lit templates from it: no `unsafeHTML`, no `innerHTML`, so no
 * path from page content to markup.
 */
export function renderMarkdown(
  src: string,
  resolved?: ChartImages,
  renderedViz?: readonly RenderedVizBlock[],
  options?: RenderMarkdownOptions,
): TemplateResult {
  charts = resolved;
  vizBlocks = renderedViz;
  vizOptions = options;
  vizCursor = 0;
  try {
    return html`${parseMarkdown(src).map(block)}`;
  } finally {
    charts = undefined;
    vizBlocks = undefined;
    vizOptions = undefined;
    vizCursor = 0;
  }
}

function plainText(nodes: Inline[]): string {
  return nodes
    .map((n) => {
      switch (n.t) {
        case 'text':
        case 'code':
          return n.v;
        case 'wikilink':
          return n.label ?? n.target;
        case 'chart':
          return n.alt;
        case 'br':
          return '\n';
        default:
          return plainText(n.c);
      }
    })
    .join('');
}

function inline(nodes: Inline[]): TemplateResult[] {
  return nodes.map((n) => {
    switch (n.t) {
      case 'text':
        return html`${n.v}`;
      case 'strong':
        return html`<strong>${inline(n.c)}</strong>`;
      case 'em':
        return html`<em>${inline(n.c)}</em>`;
      case 'del':
        return html`<del>${inline(n.c)}</del>`;
      case 'code':
        return html`<code>${n.v}</code>`;
      case 'br':
        return html`<br />`;
      case 'link':
        // A webview hands a click on an http(s) link to the system browser. The tooltip says where it
        // REALLY goes, and a label that reads as a different address is marked.
        return html`<a
          href=${n.href}
          rel="noopener noreferrer"
          class=${labelClaimsOtherSite(plainText(n.c), n.href) ? 'link-mismatch' : ''}
          title=${`Opens ${hostOf(n.href) || n.href}`}
          >${inline(n.c)}</a
        >`;
      case 'chart': {
        const image = charts?.get(chartKey(n.comparison, n.chart));
        // Unresolved (no Evolve, not signed in, failed a check): the description is still there.
        if (!image) return html`${n.alt}`;
        return html`<figure class="chart"><img src=${image.src} alt=${image.alt} /></figure>`;
      }
      case 'wikilink':
        // The webview cannot resolve `[[skill::id]]` (that needs the gateway, and guessing a page id
        // would open the wrong page in a nested corpus), so it says which link was chosen and the
        // host resolves it. A button, so it is reachable and operable from the keyboard.
        return html`<button
          type="button"
          class="wikilink"
          title=${n.target}
          @click=${(e: Event) =>
            (e.currentTarget as HTMLElement).dispatchEvent(
              new CustomEvent<string>('escurel-wikilink', {
                detail: `[[${n.target}]]`,
                bubbles: true,
                composed: true,
              }),
            )}
        >
          ${n.label ?? n.target}
        </button>`;
    }
  });
}

function listItem(
  item: Inline[],
  checked: boolean | undefined,
  sub: Block[] | undefined,
): TemplateResult {
  const children = sub?.length ? sub.map(block) : nothing;
  if (checked !== undefined) {
    const labelText = plainText(item).trim();
    const ariaLabel = labelText
      ? `${checked ? 'Completed' : 'Incomplete'}: ${labelText}`
      : checked
        ? 'Completed task'
        : 'Incomplete task';
    return html`<li class="task-item">
      <div class="task-row">
        <input
          type="checkbox"
          class="task-checkbox"
          disabled
          ?checked=${checked}
          aria-label=${ariaLabel}
        />
        <span class="task-label">${inline(item)}</span>
      </div>
      ${children}
    </li>`;
  }
  return html`<li>${inline(item)}${children}</li>`;
}

function block(b: Block): TemplateResult {
  switch (b.t) {
    case 'h':
      return heading(b.level, inline(b.c));
    case 'p':
      return html`<p>${inline(b.c)}</p>`;
    case 'ul':
      return html`<ul class=${b.checked ? 'has-tasks' : ''}>
        ${b.items.map((item, idx) => listItem(item, b.checked?.[idx], b.sub?.[idx]))}
      </ul>`;
    case 'ol':
      return html`<ol
        class=${b.checked ? 'has-tasks' : ''}
        start=${b.start !== undefined && b.start !== 1 ? b.start : nothing}
      >
        ${b.items.map((item, idx) => listItem(item, b.checked?.[idx], b.sub?.[idx]))}
      </ol>`;
    case 'code': {
      if (isVizLang(b.lang)) {
        const meta = parseVizFence(b.v);
        if (!meta.include) return html``;
        const idx = vizCursor;
        vizCursor += 1;
        const match =
          vizBlocks?.find((v) => meta.label && v.label === meta.label) ??
          vizBlocks?.find((v) => v.index === idx);
        const caption = meta.caption ?? match?.caption;
        if (match?.src && SAFE_SVG_DATA_URI.test(match.src)) {
          const alt = vizAltText(meta, match, caption);
          return html`<figure
            class="anofox-viz"
            data-viz-kind=${match.kind}
            data-viz-label=${match.label ?? nothing}
          >
            ${match.active_filters?.length
              ? html`<div
                  class="viz-active-filters"
                  role="region"
                  aria-label="Default filter values"
                >
                  <span class="viz-filters-label">Defaults:</span>
                  ${match.active_filters.map(
                    (f) => html`<span class="viz-filter-pill">
                      <span class="viz-filter-name">${f.name}</span> =
                      <span class="viz-filter-value">${f.value}</span>
                    </span>`,
                  )}
                  <span class="viz-filters-note">Static view uses declared defaults</span>
                </div>`
              : nothing}
            <img src=${match.src} alt=${alt} />
            <div class="viz-footer">
              ${caption ? html`<figcaption>${caption}</figcaption>` : html`<span></span>`}
              <div class="viz-footer-meta">
                ${match.truncated
                  ? html`<span class="viz-badge viz-truncated-badge">Data truncated</span>`
                  : nothing}
                <details class="viz-sql">
                  <summary>SQL</summary>
                  <pre><code>${meta.sql}</code></pre>
                </details>
              </div>
            </div>
            ${match.text_summary
              ? html`<details class="viz-a11y-summary">
                  <summary>Data &amp; description</summary>
                  <div class="viz-a11y-body">${match.text_summary}</div>
                </details>`
              : nothing}
          </figure>`;
        }
        if (match?.error) {
          const badge = vizErrorBadge(match.error_code);
          const showRetry = Boolean(vizOptions?.canRetry);
          return html`<figure
            class="anofox-viz anofox-viz-error"
            role="alert"
            data-viz-label=${match.label ?? nothing}
            data-viz-error-code=${match.error_code ?? nothing}
          >
            <div class="viz-error-head">
              <span class="viz-error-icon" aria-hidden="true">${warnIcon()}</span>
              <span class="viz-badge viz-error-badge">${badge}</span>
              ${showRetry
                ? html`<button
                    type="button"
                    class="viz-retry-btn"
                    @click=${(e: Event) =>
                      (e.currentTarget as HTMLElement).dispatchEvent(
                        new CustomEvent<{ label?: string; index: number }>('escurel-viz-retry', {
                          detail: {
                            ...(match.label ? { label: match.label } : {}),
                            index: match.index,
                          },
                          bubbles: true,
                          composed: true,
                        }),
                      )}
                  >
                    Retry
                  </button>`
                : nothing}
            </div>
            <div class="viz-error-msg">${match.error}</div>
            ${caption ? html`<figcaption>${caption}</figcaption>` : nothing}
            <details class="viz-sql">
              <summary>SQL</summary>
              <pre><code>${meta.sql}</code></pre>
            </details>
          </figure>`;
        }
        return html`<figure
          class="anofox-viz anofox-viz-pending"
          role="status"
          aria-busy="true"
        >
          <div class="viz-pending-msg">
            ${caption ? `${caption} — ` : ''}Anofox visualization
          </div>
          <details class="viz-sql">
            <summary>SQL</summary>
            <pre><code>${meta.sql}</code></pre>
          </details>
        </figure>`;
      }
      const lang = b.lang?.trim();
      return lang
        ? html`<pre class="has-lang" data-lang=${lang}><span class="code-lang">${lang}</span><code>${b.v}</code></pre>`
        : html`<pre><code>${b.v}</code></pre>`;
    }
    case 'quote':
      return html`<blockquote>${b.c.map(block)}</blockquote>`;
    case 'alert':
      return html`<div class=${`md-alert md-alert-${b.variant}`} role="note">
        <div class="md-alert-title">${ALERT_LABELS[b.variant]}</div>
        <div class="md-alert-body">${b.c.map(block)}</div>
      </div>`;
    case 'hr':
      return html`<hr />`;
    case 'table':
      return html`<div class="md-table-wrap table-wrap">
        <table>
          <thead>
            <tr>
              ${b.head.map(
                (c, i) => html`<th class=${cellClass(b.align[i])} scope="col">${inline(c)}</th>`,
              )}
            </tr>
          </thead>
          <tbody>
            ${b.rows.map(
              (row) =>
                html`<tr>
                  ${row.map((c, i) => html`<td class=${cellClass(b.align[i])}>${inline(c)}</td>`)}
                </tr>`,
            )}
          </tbody>
        </table>
      </div>`;
  }
}

function cellClass(align: 'left' | 'right' | 'center' | null | undefined): string {
  return align ? `align-${align}` : '';
}

function heading(level: number, content: TemplateResult[]): TemplateResult {
  switch (level) {
    case 1:
      return html`<h1>${content}</h1>`;
    case 2:
      return html`<h2>${content}</h2>`;
    case 3:
      return html`<h3>${content}</h3>`;
    case 4:
      return html`<h4>${content}</h4>`;
    case 5:
      return html`<h5>${content}</h5>`;
    default:
      return html`<h6>${content}</h6>`;
  }
}

/** Only `--vscode-*` tokens and the shared `--escurel-*` ones; no colour of its own. */
export const markdownStyles = css`
  .md > :first-child {
    margin-top: 0;
  }
  .md > :last-child {
    margin-bottom: 0;
  }
  .md h1,
  .md h2,
  .md h3,
  .md h4,
  .md h5,
  .md h6 {
    font-weight: 600;
    line-height: 1.3;
    margin: 1.1em 0 0.4em;
  }
  .md h1 {
    font-size: 1.35em;
  }
  .md h2 {
    font-size: 1.15em;
  }
  .md h3,
  .md h4,
  .md h5,
  .md h6 {
    font-size: 1em;
  }
  .md p,
  .md ul,
  .md ol,
  .md pre,
  .md blockquote {
    margin: 0.5em 0;
  }
  .md ul,
  .md ol {
    padding-left: 1.6em;
  }
  .md li > ul,
  .md li > ol {
    margin: 0.25em 0;
  }
  .md ul.has-tasks,
  .md ol.has-tasks {
    list-style: none;
    padding-left: 0.4em;
  }
  .md li.task-item > .task-row {
    display: flex;
    align-items: flex-start;
    gap: 6px;
  }
  .md li.task-item > .task-row > input.task-checkbox {
    margin: 0.22em 0 0;
    flex: none;
    cursor: default;
  }
  .md li.task-item > ul,
  .md li.task-item > ol {
    margin-left: 1.4em;
  }
  .md del {
    color: var(--escurel-muted);
    text-decoration: line-through;
  }
  .md code {
    font-family: var(--vscode-editor-font-family);
    font-size: 0.95em;
    background: var(--vscode-textCodeBlock-background);
    padding: 0 0.3em;
    border-radius: 2px;
  }
  .md pre {
    background: var(--vscode-textCodeBlock-background);
    padding: 8px 12px;
    border-radius: 4px;
    overflow-x: auto;
  }
  .md pre.has-lang {
    padding: 0;
    border: 1px solid var(--escurel-border);
    overflow: hidden;
  }
  .md pre.has-lang .code-lang {
    display: flex;
    align-items: center;
    font-family: var(--vscode-font-family, system-ui, -apple-system, sans-serif);
    font-size: 0.72em;
    font-weight: 600;
    letter-spacing: 0.03em;
    text-transform: uppercase;
    color: var(--escurel-muted);
    padding: 3px 10px;
    border-bottom: 1px solid var(--escurel-border);
    background: color-mix(in srgb, var(--vscode-editorWidget-background, #F8FAFC) 75%, transparent);
    user-select: none;
  }
  .md pre code {
    background: none;
    padding: 0;
  }
  .md pre.has-lang code {
    display: block;
    padding: 8px 12px;
    overflow-x: auto;
  }
  .md blockquote {
    border-left: 3px solid var(--escurel-border);
    padding-left: 12px;
    color: var(--escurel-muted);
  }
  .md .md-alert {
    --md-alert-color: var(--vscode-editorInfo-foreground, #2563EB);
    margin: 0.75em 0;
    padding: 8px 12px;
    border: 1px solid color-mix(in srgb, var(--md-alert-color) 28%, var(--escurel-border));
    border-left: 3px solid var(--md-alert-color);
    border-radius: 4px;
    background: color-mix(in srgb, var(--md-alert-color) 6%, transparent);
    max-width: 72ch;
  }
  .md .md-alert-note {
    --md-alert-color: var(--vscode-editorInfo-foreground, #2563EB);
  }
  .md .md-alert-tip {
    --md-alert-color: var(--vscode-charts-green, #047857);
  }
  .md .md-alert-important {
    --md-alert-color: var(--vscode-charts-purple, #6D28D9);
  }
  .md .md-alert-warning {
    --md-alert-color: var(--vscode-editorWarning-foreground, #B45309);
  }
  .md .md-alert-caution {
    --md-alert-color: var(--vscode-errorForeground, #B91C1C);
  }
  .md .md-alert-title {
    font-size: 0.78em;
    font-weight: 600;
    letter-spacing: 0.03em;
    text-transform: uppercase;
    color: color-mix(in srgb, var(--md-alert-color) 80%, var(--vscode-foreground, #0F172A));
    margin-bottom: 4px;
  }
  .md .md-alert-body > :first-child {
    margin-top: 0;
  }
  .md .md-alert-body > :last-child {
    margin-bottom: 0;
  }
  .md hr {
    border: 0;
    border-top: 1px solid var(--escurel-border);
  }
  .md a {
    color: var(--vscode-textLink-foreground);
  }
  .md a:hover {
    color: var(--vscode-textLink-activeForeground);
  }
  .md a.link-mismatch {
    outline: 1px dashed var(--vscode-editorWarning-foreground);
    outline-offset: 2px;
  }
  .md a:focus-visible {
    outline: 1px solid var(--vscode-focusBorder);
  }
  .md .wikilink {
    all: unset;
    cursor: pointer;
    color: var(--vscode-textLink-foreground);
    border-bottom: 1px dotted currentColor;
  }
  .md .wikilink:hover {
    color: var(--vscode-textLink-activeForeground);
  }
  .md .wikilink:focus-visible {
    outline: 1px solid var(--vscode-focusBorder);
    outline-offset: 1px;
  }
  /* The one colour of its own: Evolve's SVG draws dark text on a transparent background, which is
     unreadable on a dark theme, so the chart sits on a light panel. */
  .md figure.chart {
    margin: 0.6em 0;
  }
  .md figure.chart img {
    display: block;
    max-width: 100%;
    height: auto;
    background: white;
    padding: 6px;
    border: 1px solid var(--escurel-border);
    border-radius: 3px;
  }
  .md p,
  .md li,
  .md blockquote {
    max-width: 72ch;
  }
  .md figure.anofox-viz {
    margin: 1em 0;
    padding: 12px 14px 10px;
    border: 1px solid var(--escurel-border);
    border-radius: 8px;
    max-width: 920px;
    background: var(--vscode-editorWidget-background, var(--vscode-editor-background));
  }
  .md figure.anofox-viz img {
    display: block;
    width: 100%;
    max-width: 100%;
    height: auto;
    margin-inline: auto;
    border-radius: 4px;
  }
  .md figure.anofox-viz .viz-active-filters {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin-bottom: 8px;
    padding: 6px 8px;
    border: 1px solid var(--escurel-border);
    border-radius: 6px;
    background: var(--vscode-editor-background);
    font-size: 0.8em;
    color: var(--escurel-muted);
  }
  .md figure.anofox-viz .viz-filters-label {
    font-weight: 600;
    color: var(--vscode-foreground);
  }
  .md figure.anofox-viz .viz-filter-pill {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 1px 7px;
    border-radius: 999px;
    border: 1px solid var(--escurel-border);
    background: var(--vscode-badge-background, var(--vscode-editorWidget-background));
    color: var(--vscode-badge-foreground, var(--vscode-foreground));
  }
  .md figure.anofox-viz .viz-filter-name {
    font-weight: 600;
  }
  .md figure.anofox-viz .viz-filters-note {
    margin-left: auto;
    font-size: 0.92em;
    color: var(--escurel-muted);
  }
  .md figure.anofox-viz .viz-footer {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px 14px;
    margin-top: 8px;
    padding-top: 6px;
    border-top: 1px solid var(--escurel-border);
  }
  .md figure.anofox-viz .viz-footer-meta {
    display: inline-flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    margin-left: auto;
  }
  .md figure.anofox-viz figcaption {
    flex: 1 1 220px;
    margin: 0;
    font-size: 0.85em;
    color: var(--escurel-muted);
    line-height: 1.4;
  }
  .md .viz-badge {
    display: inline-flex;
    align-items: center;
    padding: 1px 7px;
    border-radius: 999px;
    border: 1px solid var(--escurel-border);
    font-size: 0.78em;
    font-weight: 600;
    letter-spacing: 0.01em;
    background: var(--vscode-badge-background, var(--vscode-editorWidget-background));
    color: var(--vscode-badge-foreground, var(--vscode-foreground));
  }
  .md .viz-truncated-badge {
    border-color: var(--vscode-editorWarning-foreground);
    color: color-mix(in srgb, var(--vscode-editorWarning-foreground) 75%, var(--vscode-foreground));
  }
  .md figure.anofox-viz details.viz-sql,
  .md figure.anofox-viz details.viz-a11y-summary {
    margin: 0;
    font-size: 0.8em;
    color: var(--escurel-muted);
  }
  .md figure.anofox-viz details.viz-sql[open] {
    flex: 1 0 100%;
  }
  .md figure.anofox-viz details.viz-a11y-summary {
    margin-top: 6px;
    padding-top: 6px;
    border-top: 1px dashed var(--escurel-border);
  }
  .md figure.anofox-viz details.viz-sql summary,
  .md figure.anofox-viz details.viz-a11y-summary summary {
    cursor: pointer;
    user-select: none;
    border-radius: 3px;
  }
  .md figure.anofox-viz details.viz-sql summary {
    text-align: right;
  }
  .md figure.anofox-viz details.viz-sql summary:focus-visible,
  .md figure.anofox-viz details.viz-a11y-summary summary:focus-visible,
  .md figure.anofox-viz .viz-retry-btn:focus-visible {
    outline: 2px solid var(--vscode-focusBorder);
    outline-offset: 2px;
  }
  .md figure.anofox-viz .viz-a11y-body {
    margin-top: 5px;
    color: var(--vscode-foreground);
    line-height: 1.45;
    white-space: pre-wrap;
  }
  .md figure.anofox-viz details.viz-sql pre {
    margin: 6px 0 0;
    font-size: 0.92em;
  }
  .md figure.anofox-viz-error {
    border-color: var(--vscode-errorForeground);
    border-left-width: 3px;
  }
  .md .viz-error-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 8px;
    margin-bottom: 6px;
  }
  .md .viz-error-icon {
    display: inline-flex;
    color: var(--vscode-errorForeground);
  }
  .md .viz-error-badge {
    border-color: var(--vscode-errorForeground);
    color: var(--vscode-errorForeground);
  }
  .md .viz-retry-btn {
    margin-left: auto;
    font: inherit;
    font-size: 0.8em;
    font-weight: 600;
    padding: 2px 9px;
    border-radius: 5px;
    border: 1px solid var(--escurel-border);
    background: var(--vscode-button-secondaryBackground);
    color: var(--vscode-button-secondaryForeground);
    cursor: pointer;
  }
  .md .viz-error-msg {
    color: var(--vscode-errorForeground);
    font-size: 0.9em;
  }
  .md .viz-pending-msg {
    color: var(--escurel-muted);
    font-size: 0.9em;
  }
  @media print {
    .md figure.anofox-viz {
      break-inside: avoid;
      page-break-inside: avoid;
      background: #FFFFFF;
      border-color: #CBD5E1;
      box-shadow: none;
    }
    .md figure.anofox-viz[data-viz-kind="dashboard"],
    .md figure.anofox-viz[data-viz-kind="table"] {
      break-inside: auto;
      page-break-inside: auto;
    }
    .md .viz-retry-btn {
      display: none;
    }
  }
  .md .md-table-wrap,
  .md .table-wrap {
    overflow-x: auto;
    margin: 0.75em 0;
    border: 1px solid var(--escurel-border);
    border-radius: 6px;
  }
  .md table {
    border-collapse: collapse;
    width: 100%;
    min-width: 40%;
    font-size: 0.94em;
  }
  .md th,
  .md td {
    border-bottom: 1px solid var(--escurel-border);
    border-right: 1px solid color-mix(in srgb, var(--escurel-border) 55%, transparent);
    padding: 7px 12px;
    text-align: left;
    vertical-align: top;
  }
  .md th:last-child,
  .md td:last-child {
    border-right: 0;
  }
  .md tbody tr:last-child td {
    border-bottom: 0;
  }
  .md th {
    font-weight: 600;
    color: var(--vscode-foreground, #0F172A);
    background: var(--vscode-editorWidget-background, #F8FAFC);
    white-space: nowrap;
  }
  .md tbody tr:nth-child(even) td {
    background: color-mix(in srgb, var(--vscode-editorWidget-background, #F8FAFC) 45%, transparent);
  }
  .md th strong,
  .md td strong {
    font-weight: 600;
    color: var(--vscode-foreground, #0F172A);
  }
  .md .align-right {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .md .align-center {
    text-align: center;
  }
`;
