import { css, type CSSResultGroup } from 'lit';
import { theme } from '../../theme/theme.css';
import { confirmStyles } from '../shared/confirm';
import { markdownStyles } from '../shared/markdown-view';

const styles = css`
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
`;

export const inboxPanelStyles: CSSResultGroup = [theme, confirmStyles, markdownStyles, styles];
