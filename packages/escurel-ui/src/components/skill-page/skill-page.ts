import { LitElement, css, html, nothing } from 'lit';
import { property } from 'lit/decorators.js';
import type { SkillPageModel, SkillPageToHost } from '../../shared/skillPage';
import { formatAge } from '../../shared/time';
import { lockIcon } from '../shared/icons';
import { hostCan, type HostCapabilities } from '../../shared/hostCapabilities';
import { theme } from '../../theme/theme.css';

/**
 * The readable page of a skill: what it is for, its fields, what it can start, the instances it has and
 * its recent runs. The Markdown file stays one click away (Show Markdown): it is the source, not the page
 * a person reads. Talks to the host only through `escurel-message` events that main.ts forwards.
 */
export class EscurelSkillPage extends LitElement {
  static properties = {
    model: { attribute: false },
    error: { type: String },
    hostCapabilities: { attribute: false },
  };

  @property({ attribute: false }) model: SkillPageModel | undefined;
  @property() error: string | undefined;
  /** Message types the host acts on; anything else is not offered. Absent: the host handles all. */
  @property({ attribute: false }) hostCapabilities: HostCapabilities | undefined;

  static styles = [
    theme,
    css`
      :host {
        padding: 12px 20px 40px;
      }
      .title-row {
        display: flex;
        align-items: baseline;
        gap: 12px;
        flex-wrap: wrap;
      }
      .title-row .show-markdown {
        font-size: 0.85em;
        color: var(--escurel-muted);
      }
      .nothing-yet {
        margin-top: 18px;
      }
      h1 {
        font-size: 1.5em;
        margin: 8px 0 2px;
      }
      h2 {
        font-size: 1em;
        margin: 0 0 6px;
        display: flex;
        gap: 8px;
        align-items: baseline;
      }
      section {
        margin-top: 18px;
      }
      .kind {
        color: var(--escurel-skill);
        font-weight: 600;
      }
      .lede {
        margin: 2px 0 0;
      }
      .stale-badge {
        border: 1px solid var(--vscode-editorWarning-foreground);
        color: var(--vscode-editorWarning-foreground);
        border-radius: 3px;
        padding: 0 5px;
        margin-right: 6px;
        font-weight: 600;
      }
      .provenance {
        color: var(--escurel-muted);
        font-size: 0.85em;
        margin-top: 4px;
      }
      dl.facts {
        display: grid;
        grid-template-columns: max-content 1fr;
        gap: 2px 14px;
        margin: 0;
      }
      dl.facts dt {
        color: var(--escurel-muted);
      }
      dl.facts dd {
        margin: 0;
      }
      table {
        border-collapse: collapse;
        width: 100%;
      }
      th,
      td {
        text-align: left;
        padding: 3px 12px 3px 0;
        vertical-align: top;
        border-bottom: 1px solid var(--escurel-border);
      }
      th {
        color: var(--escurel-muted);
        font-weight: 600;
      }
      ul.rows {
        list-style: none;
        padding: 0;
        margin: 0;
      }
      ul.rows li {
        display: flex;
        gap: 10px;
        align-items: baseline;
        padding: 2px 0;
      }
      .link {
        color: var(--vscode-textLink-foreground);
        text-decoration: underline;
        padding: 0;
        border: none;
      }
      .state {
        font-size: 0.85em;
        border: 1px solid var(--escurel-border);
        border-radius: 9px;
        padding: 0 6px;
      }
      .state.waiting {
        color: var(--escurel-event);
      }
      .state.done {
        color: var(--escurel-run);
      }
      .actions {
        display: flex;
        gap: 8px;
        flex-wrap: wrap;
      }
      .actions button {
        border-color: var(--escurel-skill);
      }
      details.schema-disclosure {
        margin-top: 18px;
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        padding: 8px 12px;
      }
      details.schema-disclosure > summary {
        cursor: pointer;
        font-weight: 600;
        font-size: 0.92em;
        color: var(--escurel-muted);
      }
      .status.error {
        color: var(--vscode-errorForeground);
      }
    `,
  ];

  private can(action: SkillPageToHost['type']): boolean {
    return hostCan(this.hostCapabilities, action);
  }

  private send(message: SkillPageToHost): void {
    this.dispatchEvent(
      new CustomEvent<SkillPageToHost>('escurel-message', {
        detail: message,
        bubbles: true,
        composed: true,
      }),
    );
  }

  override render() {
    if (this.error) return html`<div class="status error">${this.error}</div>`;
    const m = this.model;
    if (!m) return html`<div class="status">Loading…</div>`;
    const empty = [
      m.fields.length ? '' : 'no fields declared',
      m.instances.items.length ? '' : 'no records yet',
      m.runs.length ? '' : 'no runs yet',
    ].filter(Boolean);
    return html`
      <span class="kind">Skill</span>
      <div class="title-row">
        <h1>${m.title}</h1>
        ${this.can('show-raw')
          ? html`<button
              class="show-markdown"
              title="Open the skill's Markdown source"
              @click=${() => this.send({ type: 'show-raw' })}
            >
              Show Markdown
            </button>`
          : nothing}
      </div>
      <p class="lede">${m.summary ?? m.description}</p>
      ${
        m.facts.some((f) => f.label === 'Role' && f.value === 'report')
          ? html`<p class="muted report-note">
              This skill is a report: it draws the data of a record (for example a chart). It is
              never run, so it has no threads. Open a record that uses it to see it.
            </p>`
          : nothing
      }
      ${m.summary && m.description !== m.summary ? html`<p class="muted">${m.description}</p>` : nothing}
      ${
        m.provenance.length
          ? html`<div class="provenance">
              ${m.stale ? html`<span class="stale-badge">Stale</span>` : nothing}
              ${m.provenance.filter((f) => f !== 'stale').join(' · ')}
            </div>`
          : nothing
      }

      ${
        m.instances.items.length
          ? html`<section class="instances">
              <h2>
                Records
                <span class="muted"
                  >${m.instances.items.length}${m.instances.more ? '+' : ''}</span
                >
              </h2>
              <ul class="rows">
                ${m.instances.items.map(
                  (i) =>
                    html`<li>
                      ${this.can('open-page')
                        ? html`<button
                            class="link"
                            @click=${() => this.send({ type: 'open-page', pageId: i.pageId })}
                          >
                            ${i.title}
                          </button>`
                        : i.title}
                    </li>`,
                )}
              </ul>
            </section>`
          : nothing
      }
      ${
        m.actions.length || m.declaredActions?.length
          ? html`<section class="follow-ups">
              <h2>
                Actions <span class="muted">declared by this skill</span>
              </h2>
              ${m.actions.length && this.can('start-skill')
                ? html`<div class="actions">
                    ${m.actions.map(
                      (a, i) =>
                        html`<button
                          class=${i === 0 ? 'primary' : ''}
                          title=${`Starts skill ${a.skill}; you pick the record it works on`}
                          @click=${() => this.send({ type: 'start-skill', skill: a.skill, mode: 'run' })}
                        >
                          ${a.label} → ${a.skill}
                        </button>`,
                    )}
                  </div>`
                : nothing}
              ${(() => {
                const extras = (m.declaredActions ?? []).filter(
                  (da) =>
                    !this.can('start-skill') ||
                    !m.actions.some((a) => a.label === da.label && a.skill === da.event),
                );
                if (!extras.length) return nothing;
                return html`<ul class="rows">
                  ${extras.map(
                    (da) =>
                      html`<li>
                        <span class="chip">${da.kind}</span>
                        <strong>${da.label}</strong>
                        <span class="muted">${da.event ? `→ ${da.event}` : da.prompt ?? da.name}</span>
                      </li>`,
                  )}
                </ul>`;
              })()}
            </section>`
          : nothing
      }
      ${
        m.runs.length
          ? html`<section class="runs">
              <h2>Recent runs <span class="muted">latest events for this skill</span></h2>
              <ul class="rows">
                ${m.runs.map(
                  (r) =>
                    html`<li>
                      <span class="state ${r.state}">${r.state}</span>
                      ${this.can('open-thread')
                        ? html`<button
                            class="link"
                            @click=${() =>
                              this.send({ type: 'open-thread', rootEventId: r.rootEventId })}
                          >
                            ${r.title}
                          </button>`
                        : r.title}
                      ${
                        r.runId && this.can('open-run')
                          ? html`<button
                              class="link open-run"
                              @click=${() => this.send({ type: 'open-run', runId: r.runId! })}
                            >
                              Open run
                            </button>`
                          : nothing
                      }
                      <span class="muted">${formatAge(r.at)}</span>
                    </li>`,
                )}
              </ul>
            </section>`
          : nothing
      }
      <details class="schema-disclosure">
        <summary>
          Schema &amp; fields${m.fields.length ? ` (${m.fields.length})` : ''}
        </summary>
        <section class="about">
          <h2>
            About ${m.readOnly ? html`<span class="chip">${lockIcon()} read-only</span>` : nothing}
          </h2>
          <dl class="facts">
            ${m.facts.map(
              (f) =>
                html`<dt title=${f.hint ?? nothing}>${f.label}</dt>
                  <dd>${f.value}</dd>`,
            )}
          </dl>
        </section>
        ${
          m.fields.length
            ? html`<section class="fields">
                <h2>Fields <span class="muted">what each ${m.id} record holds</span></h2>
                <table>
                  <thead>
                    <tr>
                      <th>Field</th>
                      <th>Needed</th>
                      <th>Holds</th>
                    </tr>
                  </thead>
                  <tbody>
                    ${m.fields.map(
                      (f) =>
                        html`<tr>
                          <td>
                            ${f.label}${f.description ? html`<div class="muted">${f.description}</div>` : nothing}
                          </td>
                          <td>${f.required ? 'required' : 'optional'}</td>
                          <td>${f.detail}</td>
                        </tr>`,
                    )}
                  </tbody>
                </table>
              </section>`
            : nothing
        }
      </details>
      ${empty.length ? html`<p class="muted nothing-yet">${sentence(empty)}.</p>` : nothing}
    `;
  }
}

/** "No fields declared, no records yet and no runs yet." */
function sentence(parts: string[]): string {
  const text =
    parts.length > 1 ? `${parts.slice(0, -1).join(', ')} and ${parts.at(-1)}` : (parts[0] ?? '');
  return text.charAt(0).toUpperCase() + text.slice(1);
}

customElements.define('escurel-skill-page', EscurelSkillPage);
