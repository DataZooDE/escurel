import * as vscode from 'vscode';
import { newNonce } from '../editors/nonce';

/**
 * The shell every Escurel webview loads: one bundle from `dist/webview/`, a nonce-gated
 * script and nothing else the CSP allows — no network, no inline script, styles only from
 * the webview's own origin or the one nonced block here. The webview never gets a token or a URL to fetch; it talks to
 * the host over typed postMessage (SPEC §5).
 */
export function webviewHtml(
  webview: vscode.Webview,
  extensionUri: vscode.Uri,
  bundle: string,
  tag: string,
  extraHead = '',
  shell: { htmlAttrs?: string; fontSrc?: string; fontCss?: string; titleTag?: string } = {},
): string {
  const script = webview.asWebviewUri(
    vscode.Uri.joinPath(extensionUri, 'dist', 'webview', `${bundle}.js`),
  );
  const nonce = newNonce();
  return `<!doctype html><html${shell.htmlAttrs ?? ''}><head><meta charset="utf-8" />${shell.titleTag ?? ''}
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src ${webview.cspSource} 'nonce-${nonce}'; img-src data:; ${shell.fontSrc ?? ''}script-src 'nonce-${nonce}';" />
<style nonce="${nonce}">${shell.fontCss ?? ''}${extraHead}html,body{margin:0;height:100%}</style></head>
<body><${tag}></${tag}><script type="module" nonce="${nonce}" src="${script}"></script></body></html>`;
}

export function webviewOptions(extensionUri: vscode.Uri): vscode.WebviewOptions {
  return {
    enableScripts: true,
    localResourceRoots: [vscode.Uri.joinPath(extensionUri, 'dist', 'webview')],
  };
}
