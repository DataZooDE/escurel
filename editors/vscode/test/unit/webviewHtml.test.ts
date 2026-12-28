import { describe, expect, it } from 'vitest';
import * as vscode from 'vscode';
import { webviewHtml } from '../../src/shared/webviewHtml';

function extractCsp(html: string): string {
  const match = html.match(/http-equiv="Content-Security-Policy"\s+content="([^"]+)"/);
  if (!match?.[1]) throw new Error('CSP meta tag not found');
  return match[1];
}

function makeWebview(): vscode.Webview {
  return {
    cspSource: 'vscode-webview://test-source',
    asWebviewUri: (u: vscode.Uri) => u,
  } as unknown as vscode.Webview;
}

describe('webviewHtml CSP', () => {
  it('allows img-src data: while keeping default-src none and strict nonce-only script-src', () => {
    const html = webviewHtml(makeWebview(), vscode.Uri.file('/ext/escurel'), 'inspector', 'escurel-inspector');
    const csp = extractCsp(html);
    const directives = csp
      .split(';')
      .map((d) => d.trim())
      .filter(Boolean);

    expect(directives).toContain("default-src 'none'");
    expect(directives).toContain('img-src data:');

    const scriptSrc = directives.find((d) => d.startsWith('script-src '));
    expect(scriptSrc).toMatch(/^script-src 'nonce-[^']+'$/);
    expect(scriptSrc).not.toContain('unsafe-inline');
    expect(scriptSrc).not.toMatch(/https?:/i);

    const imgSrc = directives.find((d) => d.startsWith('img-src '));
    expect(imgSrc).toBe('img-src data:');
    expect(csp).not.toMatch(/https?:/i);
    expect(csp).not.toContain('connect-src');
    expect(csp).not.toContain('unsafe-inline');
  });

  it('preserves img-src data: when optional fontSrc is supplied', () => {
    const html = webviewHtml(
      makeWebview(),
      vscode.Uri.file('/ext/escurel'),
      'overview',
      'escurel-overview',
      '',
      { fontSrc: 'font-src vscode-webview://test-source; ' },
    );
    const csp = extractCsp(html);
    expect(csp).toContain("default-src 'none'");
    expect(csp).toContain('img-src data:;');
    expect(csp).toContain('font-src vscode-webview://test-source;');
    expect(csp).toMatch(/script-src 'nonce-[^']+';?$/);
    expect(csp).not.toContain('unsafe-inline');
  });
});
