import { css } from 'lit';

// Every colour in a webview resolves a VS Code theme token first, with a Nidorel Light fallback so:
//   - Inside VS Code: Light / Dark / High Contrast / Calm themes take 100% precedence.
//   - Outside VS Code (Tauri Desktop, MCP Apps): renders in crisp Nidorel Light.
export const theme = css`
  :host {
    --escurel-skill: var(--vscode-charts-purple, #6D28D9);
    --escurel-instance: var(--vscode-charts-blue, #0B4F4A);
    --escurel-event: var(--vscode-charts-orange, #B45309);
    --escurel-run: var(--vscode-charts-green, #047857);
    --escurel-run-failed: var(--vscode-errorForeground, #B91C1C);
    /* One colour for every rule: in high contrast that is contrastBorder, otherwise rules alternated
       between it and the widget border. Outer leaf falls back to Nidorel Light border. */
    --escurel-border: var(
      --vscode-contrastBorder,
      var(--vscode-widget-border, var(--vscode-panel-border, #E2E8F0))
    );
    --escurel-muted: var(--vscode-descriptionForeground, #475569);
    color: var(--vscode-foreground, #0F172A);
    font-family: var(--vscode-font-family, "Lato", "Roboto", system-ui, -apple-system, sans-serif);
    font-size: var(--vscode-font-size, 13px);
    background: var(--vscode-editor-background, #FFFFFF);
    display: block;
  }
  button {
    font: inherit;
    color: inherit;
    background: none;
    /* High-contrast themes paint buttons black on black and rely on this border to
       show where one is; VS Code sets both tokens only there, so light and dark
       stay borderless. A transparent border here made every button in every
       webview indistinguishable from text in high contrast. */
    border: 1px solid var(--vscode-button-border, var(--vscode-contrastBorder, transparent));
    border-radius: 2px;
    padding: 2px 8px;
    cursor: pointer;
  }
  button:focus-visible {
    outline: 1px solid var(--vscode-focusBorder, #0B4F4A);
    outline-offset: 1px;
  }
  /* The one thing to do on a page: the filled button of the VS Code theme (Nidorel teal outside VS Code). */
  button.primary {
    background: var(--vscode-button-background, #0B4F4A);
    color: var(--vscode-button-foreground, #FFFFFF);
  }
  button.primary:hover {
    background: var(--vscode-button-hoverBackground, #093E3A);
  }
  input::placeholder,
  textarea::placeholder {
    color: var(--escurel-muted);
    opacity: 1;
  }
  .chip {
    display: inline-block;
    padding: 0 6px;
    border-radius: 9px;
    font-size: 0.85em;
    line-height: 1.6;
    background: var(--vscode-badge-background, #F8FAFC);
    color: var(--vscode-badge-foreground, #0F172A);
    /* High contrast drops the fill; the outline keeps it a chip. Transparent elsewhere. */
    border: 1px solid var(--vscode-contrastBorder, transparent);
  }
  .muted {
    color: var(--escurel-muted);
  }
  @keyframes escurel-spin {
    to {
      transform: rotate(360deg);
    }
  }
  @keyframes escurel-progress-slide {
    0% {
      transform: translateX(-100%);
    }
    100% {
      transform: translateX(320%);
    }
  }
  .escurel-spinner {
    display: inline-block;
    width: 12px;
    height: 12px;
    border: 1.75px solid currentColor;
    border-right-color: transparent;
    border-radius: 50%;
    vertical-align: -2px;
    margin-right: 6px;
    flex-shrink: 0;
    animation: escurel-spin 0.7s linear infinite;
  }
  .escurel-progress-bar {
    position: sticky;
    top: 0;
    left: 0;
    right: 0;
    z-index: 20;
    height: 2px;
    width: 100%;
    overflow: hidden;
    background: color-mix(in srgb, var(--vscode-button-background, #0B4F4A) 15%, transparent);
    pointer-events: none;
    flex-shrink: 0;
  }
  .escurel-progress-bar::after {
    content: '';
    display: block;
    height: 100%;
    width: 32%;
    border-radius: 999px;
    background: var(--vscode-button-background, #0B4F4A);
    animation: escurel-progress-slide 1.15s cubic-bezier(0.4, 0, 0.2, 1) infinite;
  }
  button.btn-busy {
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }
  /* For people who ask the system for less motion. */
  @media (prefers-reduced-motion: reduce) {
    *,
    *::before,
    *::after {
      animation: none !important;
      transition: none !important;
      scroll-behavior: auto !important;
    }
  }
  /* When the system forces colours, state must not rest on fills: keep every chip, badge and button
     outlined, in the system's own colours. */
  @media (forced-colors: active) {
    .chip,
    .badge,
    button {
      border: 1px solid ButtonText;
      forced-color-adjust: auto;
    }
  }
`;

/** A split button: a primary segment plus a chevron opening a menu; coloured per noun. */
export const splitButton = css`
  .split {
    position: relative;
    display: inline-flex;
    vertical-align: middle;
  }
  .split .primary,
  .split .chevron {
    border: 1px solid var(--vscode-button-border, var(--vscode-contrastBorder, transparent));
    padding: 2px 10px;
    color: var(--vscode-button-foreground, #FFFFFF);
  }
  .split .primary {
    border-radius: 2px 0 0 2px;
  }
  .split .chevron {
    border-radius: 0 2px 2px 0;
    padding: 2px 6px;
    border-left: 1px solid var(--vscode-editor-background, #FFFFFF);
  }
  .skill-button .primary,
  .skill-button .chevron {
    /* Dark and high-contrast themes define charts.purple as a LIGHT purple, which made the white
       label about 3:1. Mixing in black keeps the hue and the label above 4.5:1 in every theme. */
    background: color-mix(in srgb, var(--escurel-skill) 62%, black);
  }
  .instance-button .primary {
    background: var(--vscode-button-secondaryBackground, #F8FAFC);
    color: var(--escurel-instance);
    font-weight: 600;
  }
  .instance-button .chevron {
    background: var(--vscode-button-secondaryBackground, #F8FAFC);
    color: var(--escurel-skill);
  }
  .split [role='menu'] {
    position: absolute;
    top: calc(100% + 4px);
    left: 0;
    z-index: 5;
    min-width: 240px;
    margin: 0;
    padding: 4px 0;
    list-style: none;
    background: var(--vscode-menu-background, var(--vscode-editorWidget-background, #FFFFFF));
    color: var(--vscode-menu-foreground, var(--vscode-foreground, #0F172A));
    border: 1px solid var(--vscode-menu-border, var(--escurel-border));
    box-shadow: 0 2px 8px var(--vscode-widget-shadow, rgba(15, 23, 42, 0.12));
  }
  .split [role='menu'].up {
    top: auto;
    bottom: calc(100% + 4px);
  }
  .split [role='menuitem'] {
    display: block;
    width: 100%;
    text-align: left;
    padding: 4px 12px;
    border: 0;
    border-radius: 0;
    color: inherit;
  }
  .split [role='menuitem']:hover,
  .split [role='menuitem']:focus-visible {
    background: var(--vscode-menu-selectionBackground, var(--vscode-list-hoverBackground, #F8FAFC));
    color: var(--vscode-menu-selectionForeground, inherit);
    outline: 1px solid var(--vscode-focusBorder, #0B4F4A);
    outline-offset: -1px;
  }
  .split .menu-header {
    padding: 2px 12px 6px;
    font-size: 0.85em;
    color: var(--escurel-muted);
  }
`;

/** The typed field rows of page-as-UI (light DOM, styled by the page). */
export const fieldRows = css`
  escurel-field {
    display: contents;
  }
  .field {
    display: grid;
    grid-template-columns: minmax(120px, 180px) 1fr;
    gap: 4px 12px;
    align-items: center;
    padding: 4px 0;
    border-bottom: 1px solid var(--escurel-border);
  }
  .name {
    color: var(--escurel-muted);
  }
  .required {
    color: var(--vscode-editorWarning-foreground, #B45309);
  }
  .badge {
    border: 1px solid var(--escurel-border);
    border-radius: 9px;
    padding: 0 8px;
  }
  .links {
    display: inline-flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .markdown {
    white-space: pre-wrap;
    font-family: var(--vscode-editor-font-family, ui-monospace, SFMono-Regular, monospace);
  }
  input,
  textarea {
    font: inherit;
    color: var(--vscode-input-foreground, #0F172A);
    background: var(--vscode-input-background, #FFFFFF);
    border: 1px solid var(--vscode-input-border, var(--escurel-border));
    border-radius: 2px;
    padding: 2px 6px;
  }
  input:disabled,
  textarea:disabled {
    opacity: 0.8;
  }
`;
