/**
 * Standalone Nidorel Light `:root` token stylesheet for non-VS Code hosts (Tauri Desktop, MCP Apps).
 * Inside VS Code, VS Code itself injects `--vscode-*` variables and this file is NOT loaded.
 */
export const NIDOREL_LIGHT_TOKENS: Readonly<Record<string, string>> = Object.freeze({
  '--vscode-font-family': 'system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif',
  '--vscode-font-size': '13px',
  '--vscode-editor-font-family': 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
  '--vscode-editor-background': '#FFFFFF',
  '--vscode-sideBar-background': '#F8FAFC',
  '--vscode-editorWidget-background': '#F8FAFC',
  '--vscode-menu-background': '#FFFFFF',
  '--vscode-menu-foreground': '#0F172A',
  '--vscode-menu-border': '#E2E8F0',
  '--vscode-menu-selectionBackground': '#F1F5F9',
  '--vscode-menu-selectionForeground': '#0F172A',
  '--vscode-foreground': '#0F172A',
  '--vscode-descriptionForeground': '#475569',
  '--vscode-widget-border': '#E2E8F0',
  '--vscode-panel-border': '#E2E8F0',
  '--vscode-focusBorder': '#0B4F4A',
  '--vscode-button-background': '#0B4F4A',
  '--vscode-button-foreground': '#FFFFFF',
  '--vscode-button-hoverBackground': '#093E3A',
  '--vscode-button-secondaryBackground': '#F8FAFC',
  '--vscode-button-secondaryForeground': '#0F172A',
  '--vscode-button-secondaryHoverBackground': '#E2E8F0',
  '--vscode-badge-background': '#F1F5F9',
  '--vscode-badge-foreground': '#0F172A',
  '--vscode-input-background': '#FFFFFF',
  '--vscode-input-foreground': '#0F172A',
  '--vscode-input-border': '#CBD5E1',
  '--vscode-list-hoverBackground': '#F1F5F9',
  '--vscode-editor-inactiveSelectionBackground': '#E2E8F0',
  '--vscode-textLink-foreground': '#0B4F4A',
  '--vscode-textLink-activeForeground': '#093E3A',
  '--vscode-textBlockQuote-background': '#F8FAFC',
  '--vscode-textCodeBlock-background': '#F8FAFC',
  '--vscode-charts-purple': '#6D28D9',
  '--vscode-charts-blue': '#0B4F4A',
  '--vscode-charts-orange': '#B45309',
  '--vscode-charts-green': '#047857',
  '--vscode-errorForeground': '#B91C1C',
  '--vscode-editorWarning-foreground': '#B45309',
  '--vscode-editorInfo-foreground': '#0B4F4A',
  '--vscode-widget-shadow': 'rgba(15, 23, 42, 0.08)',
});

export const NIDOREL_LIGHT_CSS = `:root {\n${Object.entries(NIDOREL_LIGHT_TOKENS)
  .map(([k, v]) => `  ${k}: ${v};`)
  .join('\n')}\n}`;
