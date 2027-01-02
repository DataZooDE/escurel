/**
 * Standalone Nidorel Light & Dark `:root` token stylesheet for non-VS Code hosts (Tauri Desktop, MCP Apps).
 * Inside VS Code, VS Code itself injects `--vscode-*` variables and this file is NOT loaded.
 * Exported symbol names `NIDOREL_LIGHT_TOKENS` and `NIDOREL_LIGHT_CSS` are preserved for compatibility.
 */
export const NIDOREL_LIGHT_TOKENS: Readonly<Record<string, string>> = Object.freeze({
  '--vscode-font-family': '"Lato", "Roboto", system-ui, sans-serif',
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
  '--vscode-focusBorder': '#0B5D56',
  '--vscode-button-background': '#0B5D56',
  '--vscode-button-foreground': '#FFFFFF',
  '--vscode-button-hoverBackground': '#094A44',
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
  '--vscode-editorWarning-foreground': '#92400E',
  '--vscode-editorInfo-foreground': '#0B4F4A',
  '--vscode-widget-shadow': 'rgba(15, 23, 42, 0.08)',
  '--escurel-danger-solid-bg': '#B91C1C',
  '--escurel-danger-solid-fg': '#FFFFFF',
});

export const NIDOREL_DARK_TOKENS: Readonly<Record<string, string>> = Object.freeze({
  '--vscode-editor-background': '#0F172A',
  '--vscode-sideBar-background': '#0B1220',
  '--vscode-editorWidget-background': '#162033',
  '--vscode-menu-background': '#162033',
  '--vscode-menu-foreground': '#E2E8F0',
  '--vscode-menu-border': '#293548',
  '--vscode-menu-selectionBackground': '#1E293B',
  '--vscode-menu-selectionForeground': '#F8FAFC',
  '--vscode-foreground': '#E2E8F0',
  '--vscode-descriptionForeground': '#94A3B8',
  '--vscode-widget-border': '#293548',
  '--vscode-panel-border': '#293548',
  '--vscode-focusBorder': '#2DD4BF',
  '--vscode-button-background': '#2DD4BF',
  '--vscode-button-foreground': '#042F2E',
  '--vscode-button-hoverBackground': '#14B8A6',
  '--vscode-button-secondaryBackground': '#1E293B',
  '--vscode-button-secondaryForeground': '#E2E8F0',
  '--vscode-button-secondaryHoverBackground': '#293548',
  '--vscode-badge-background': '#1E293B',
  '--vscode-badge-foreground': '#E2E8F0',
  '--vscode-input-background': '#0B1220',
  '--vscode-input-foreground': '#E2E8F0',
  '--vscode-input-border': '#334155',
  '--vscode-list-hoverBackground': '#1E293B',
  '--vscode-editor-inactiveSelectionBackground': '#293548',
  '--vscode-textLink-foreground': '#5EEAD4',
  '--vscode-textLink-activeForeground': '#99F6E4',
  '--vscode-textBlockQuote-background': '#162033',
  '--vscode-textCodeBlock-background': '#162033',
  '--vscode-charts-purple': '#A78BFA',
  '--vscode-charts-blue': '#5EEAD4',
  '--vscode-charts-orange': '#FBBF24',
  '--vscode-charts-green': '#34D399',
  '--vscode-errorForeground': '#F87171',
  '--vscode-editorWarning-foreground': '#FBBF24',
  '--vscode-editorInfo-foreground': '#5EEAD4',
  '--vscode-widget-shadow': 'rgba(2, 6, 23, 0.45)',
  '--escurel-danger-solid-bg': '#DC2626',
  '--escurel-danger-solid-fg': '#FFFFFF',
});

function formatTokens(tokens: Readonly<Record<string, string>>): string {
  return Object.entries(tokens)
    .map(([k, v]) => `  ${k}: ${v};`)
    .join('\n');
}

export const NIDOREL_LIGHT_CSS = `:root {
  color-scheme: light;
${formatTokens(NIDOREL_LIGHT_TOKENS)}
}

@media (prefers-color-scheme: dark) {
  :root:not([data-theme="light"]) {
    color-scheme: dark;
${formatTokens(NIDOREL_DARK_TOKENS)
  .split('\n')
  .map((l) => `  ${l}`)
  .join('\n')}
  }
}

:root[data-theme="light"],
[data-theme="light"] {
  color-scheme: light;
${formatTokens(NIDOREL_LIGHT_TOKENS)}
}

:root[data-theme="dark"],
[data-theme="dark"] {
  color-scheme: dark;
${formatTokens(NIDOREL_DARK_TOKENS)}
}`;
