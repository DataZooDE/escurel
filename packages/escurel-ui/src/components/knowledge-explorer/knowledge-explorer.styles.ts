import { css, type CSSResultGroup } from 'lit';
import { theme } from '../../theme/theme.css';
import { confirmStyles } from '../shared/confirm';

const styles = css`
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
`;

export const knowledgeExplorerStyles: CSSResultGroup = [theme, confirmStyles, styles];
