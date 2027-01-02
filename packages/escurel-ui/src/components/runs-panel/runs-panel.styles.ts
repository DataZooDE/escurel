import { css, type CSSResultGroup } from 'lit';
import { theme } from '../../theme/theme.css';

const styles = css`
  :host {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    container-type: inline-size;
    background: var(--vscode-editor-background);
    color: var(--vscode-foreground);
    font-family: var(--vscode-font-family);
  }

  header.runs-header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 10px 14px;
    background: var(--vscode-sideBar-background);
    border-bottom: 1px solid var(--escurel-border);
  }

  .title {
    font-weight: 600;
    margin-right: auto;
  }

  nav.recent-runs {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    padding: 6px 14px;
    background: var(--vscode-sideBar-background);
    border-bottom: 1px solid var(--escurel-border);
  }

  .recent-label {
    font-size: 0.85em;
    color: var(--escurel-muted);
  }

  input.run-input {
    min-width: 240px;
    font-family: var(--vscode-editor-font-family);
    padding: 4px 8px;
    border-radius: 6px;
    border: 1px solid var(--vscode-input-border);
    background: var(--vscode-input-background);
    color: var(--vscode-input-foreground);
  }

  button {
    font: inherit;
    padding: 4px 10px;
    border-radius: 6px;
    border: 1px solid var(--escurel-border);
    background: var(--vscode-button-secondaryBackground);
    color: var(--vscode-button-secondaryForeground);
    cursor: pointer;
  }

  button.primary {
    background: var(--vscode-button-background);
    color: var(--vscode-button-foreground);
    border-color: transparent;
  }

  button[aria-pressed='true'] {
    border-color: var(--vscode-focusBorder);
    color: var(--vscode-textLink-foreground);
    font-weight: 600;
  }

  main.runs-body {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 12px 20px;
    display: flex;
    flex-direction: column;
  }

  .runs-detail-measure {
    width: 100%;
    max-width: 980px;
    margin-inline: auto;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
  }

  .runs-detail-measure escurel-run-detail {
    padding: 12px 0 40px;
  }

  escurel-thread-canvas {
    flex: 1;
    min-height: 360px;
  }

  .error-box {
    padding: 8px 10px;
    border: 1px solid var(--vscode-errorForeground);
    color: var(--vscode-errorForeground);
    border-radius: 6px;
    margin-bottom: 10px;
  }

  .runner-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 7px 14px;
    background: var(--vscode-editor-background);
    border-bottom: 1px solid var(--escurel-border);
    font-size: 0.88em;
  }

  .runner-bar .spacer {
    margin-right: auto;
  }

  .toolbar-segmented {
    display: inline-flex;
    border: 1px solid var(--escurel-border);
    border-radius: 6px;
    overflow: hidden;
  }

  .toolbar-segmented button {
    border: none;
    border-radius: 0;
    padding: 4px 10px;
    background: transparent;
    color: var(--escurel-muted);
  }

  .toolbar-segmented button + button {
    border-left: 1px solid var(--escurel-border);
  }

  .toolbar-segmented button[aria-pressed='true'] {
    background: var(--vscode-editor-background);
    color: var(--vscode-foreground);
    font-weight: 600;
  }

  .subtab-count {
    margin-left: 5px;
    font-size: 0.85em;
    color: var(--escurel-muted);
    font-variant-numeric: tabular-nums;
  }

  .run-log-strip {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    padding: 9px 12px;
    margin-bottom: 10px;
    border: 1px solid var(--escurel-border);
    border-radius: 8px;
    background: var(--vscode-sideBar-background);
    font-size: 0.9em;
  }

  .run-log-strip-info {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 6px 10px;
    margin-right: auto;
  }

  .run-log-strip-title {
    font-weight: 600;
  }

  .run-log-strip-meta {
    color: var(--escurel-muted);
    font-size: 0.92em;
    font-variant-numeric: tabular-nums;
  }

  .run-log-strip-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .log-pane-header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    padding: 10px 14px;
    margin-bottom: 12px;
    border: 1px solid var(--escurel-border);
    border-radius: 8px;
    background: var(--vscode-sideBar-background);
  }

  .log-pane-heading {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin-right: auto;
  }

  .log-pane-heading h2 {
    margin: 0;
    font-size: 1.05em;
    font-weight: 600;
  }

  .log-pane-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  details.runner-info {
    position: relative;
  }

  details.runner-info > summary {
    list-style: none;
    cursor: pointer;
  }

  details.runner-info > summary::-webkit-details-marker {
    display: none;
  }

  .runner-popover {
    position: absolute;
    top: calc(100% + 6px);
    left: 0;
    z-index: 30;
    min-width: 280px;
    max-width: 360px;
    padding: 10px 12px;
    border-radius: 8px;
    border: 1px solid var(--escurel-border);
    background: var(--vscode-editor-background);
    box-shadow: 0 8px 24px rgba(15, 23, 42, 0.14);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .runner-popover-entry {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding-top: 8px;
    border-top: 1px solid var(--escurel-border);
  }

  .runner-popover-entry:first-child {
    padding-top: 0;
    border-top: none;
  }

  .runner-popover-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }

  .runner-popover-name {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .runner-popover-slots {
    font-size: 0.85em;
    color: var(--escurel-muted);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .runner-popover-defaults {
    font-size: 0.85em;
    color: var(--escurel-muted);
  }

  .runner-popover-harnesses {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  .runner-tag {
    display: inline-flex;
    align-items: center;
    padding: 1px 6px;
    border-radius: 999px;
    font-size: 0.78em;
    border: 1px solid var(--escurel-border);
    color: var(--escurel-muted);
    background: var(--vscode-sideBar-background);
  }

  .runner-tag.exclusive {
    color: var(--vscode-charts-orange, var(--vscode-editorWarning-foreground));
    border-color: color-mix(in srgb, currentColor 35%, transparent);
    background: color-mix(in srgb, currentColor 10%, transparent);
    font-weight: 600;
  }

  .run-list-empty {
    padding: 6px 4px;
    font-size: 0.86em;
  }

  .runs-layout {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 270px minmax(0, 1fr);
  }

  .runs-sidebar {
    border-right: 1px solid var(--escurel-border);
    background: var(--vscode-sideBar-background);
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    overflow: auto;
    min-width: 0;
  }

  .runs-sidebar .run-input {
    width: 100%;
    min-width: 0;
    box-sizing: border-box;
    font-family: var(--vscode-font-family);
  }

  .run-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .run-list-item {
    width: 100%;
    text-align: left;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 7px 9px;
    border-radius: 6px;
    border: 1px solid transparent;
    background: transparent;
  }

  .run-list-item:hover {
    background: var(--vscode-list-hoverBackground, #F1F5F9);
  }

  .run-list-item[aria-pressed='true'] {
    background: var(--vscode-editor-inactiveSelectionBackground, #E2E8F0);
    border-color: var(--escurel-border);
    color: var(--vscode-foreground);
  }

  .run-list-item-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    width: 100%;
  }

  .run-list-title {
    font-weight: 600;
    font-size: 0.9em;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .run-list-meta {
    font-size: 0.78em;
    color: var(--escurel-muted);
  }

  .lineage-strip {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    padding: 8px 12px;
    margin-bottom: 10px;
    border: 1px solid var(--escurel-border);
    border-radius: 8px;
    background: var(--vscode-sideBar-background);
    font-size: 0.86em;
  }

  .lineage-strip-label {
    font-weight: 600;
    color: var(--escurel-muted);
    margin-right: 4px;
  }

  .lineage-node {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 8px;
    border-radius: 999px;
    border: 1px solid var(--escurel-border);
    background: var(--vscode-editor-background);
    color: inherit;
    font: inherit;
    font-size: 0.94em;
    cursor: pointer;
  }

  .lineage-node:hover {
    border-color: var(--vscode-focusBorder);
  }

  .lineage-node strong {
    font-weight: 600;
  }

  .lineage-node.done,
  .lineage-node.processed,
  .lineage-node.approved,
  .lineage-node.promoted {
    border-color: color-mix(in srgb, var(--vscode-charts-green) 45%, transparent);
  }

  .lineage-node.failed,
  .lineage-node.dead_letter {
    border-color: color-mix(in srgb, var(--vscode-errorForeground) 45%, transparent);
  }

  .thread-pane {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .thread-action-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 8px 12px;
    margin-top: 8px;
    border: 1px solid var(--escurel-border);
    border-radius: 8px;
    background: var(--vscode-sideBar-background);
    font-size: 0.88em;
  }

  .thread-action-bar .spacer {
    margin-right: auto;
  }

  .thread-action-kind {
    text-transform: uppercase;
    letter-spacing: 0.05em;
    font-size: 0.78em;
    font-weight: 600;
    color: var(--escurel-muted);
  }

  @container (max-width: 760px) {
    .runs-layout {
      grid-template-columns: 1fr;
    }
    .runs-sidebar {
      border-right: none;
      border-bottom: 1px solid var(--escurel-border);
      max-height: 180px;
    }
  }

  .badge {
    display: inline-flex;
    align-items: center;
    padding: 2px 8px;
    border-radius: 999px;
    font-size: 0.84em;
    font-weight: 600;
    border: 1px solid var(--escurel-border);
  }

  .badge.ok,
  .badge.warn,
  .badge.bad,
  .badge.accent {
    background: color-mix(in srgb, currentColor 12%, transparent);
    border-color: color-mix(in srgb, currentColor 35%, transparent);
  }

  .badge.ok {
    color: var(--vscode-charts-green);
  }
  .badge.warn {
    color: var(--vscode-charts-orange, var(--vscode-editorWarning-foreground));
  }
  .badge.bad {
    color: var(--vscode-errorForeground);
  }
  .badge.accent {
    color: var(--vscode-textLink-foreground);
  }

  .control-banner {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 8px 10px;
    border-radius: 6px;
    border: 1px solid var(--escurel-border);
    margin-bottom: 10px;
    font-size: 0.9em;
  }

  .control-banner.ok {
    color: var(--vscode-charts-green);
    background: color-mix(in srgb, currentColor 12%, transparent);
    border-color: color-mix(in srgb, currentColor 35%, transparent);
  }

  .control-banner.warn {
    color: var(--vscode-charts-orange, var(--vscode-editorWarning-foreground));
    background: color-mix(in srgb, currentColor 12%, transparent);
    border-color: color-mix(in srgb, currentColor 35%, transparent);
  }

  .control-banner.error {
    color: var(--vscode-errorForeground);
    background: color-mix(in srgb, currentColor 12%, transparent);
    border-color: color-mix(in srgb, currentColor 35%, transparent);
  }

  .link-btn {
    background: none;
    border: none;
    padding: 0;
    color: var(--vscode-textLink-foreground);
    text-decoration: underline;
  }

  .empty-state {
    padding: 28px 16px;
    text-align: center;
    color: var(--escurel-muted);
    border: 1px dashed var(--escurel-border);
    border-radius: 8px;
    margin: 12px 0;
  }

  .muted {
    color: var(--escurel-muted);
  }

  @container (max-width: 720px) {
    header.runs-header {
      padding: 8px 10px;
    }
  }
`;

export const runsPanelStyles: CSSResultGroup = [theme, styles];
