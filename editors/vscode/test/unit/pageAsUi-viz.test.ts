import { beforeEach, describe, expect, it } from 'vitest';
import * as vscode from 'vscode';
import { PageAsUiEditor } from '../../src/editors/pageAsUi';
import type { ExpandRequest } from '../../src/client/types';

type MockWindow = typeof vscode.window & {
  activeColorTheme: { kind: vscode.ColorThemeKind };
  _simulateColorThemeChange: (kind: vscode.ColorThemeKind) => void;
  _colorThemeListenerCount: () => number;
};

const mockWindow = vscode.window as MockWindow;

const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

function makeHarness(initialTheme: vscode.ColorThemeKind) {
  mockWindow.activeColorTheme = { kind: initialTheme };
  const changed = new vscode.EventEmitter<void>();
  const expandCalls: ExpandRequest[] = [];
  const disposeHandlers: (() => void)[] = [];
  let messageHandler: ((m: unknown) => void) | undefined;

  const client = {
    expand: async (req: ExpandRequest) => {
      expandCalls.push(req);
      if (req.page_id.startsWith('markdown/skills/')) {
        return { page: null, frontmatter: {}, body: '', blocks: [], wikilinks_out: [] };
      }
      return {
        page: {
          page_id: req.page_id,
          slug: 'q3',
          skill: 'report',
          page_kind: 'instance',
        },
        frontmatter: { title: 'Q3 Report' },
        body: '# Q3',
        blocks: [],
        wikilinks_out: [],
      };
    },
    listSkills: async () => [
      {
        id: 'report',
        description: 'Report skill',
        required_frontmatter: [],
        optional_frontmatter: [],
        is_event_typed: false,
        visibility: 'public',
        owner_field: null,
        backend: { kind: 'markdown' },
        capabilities: { writable: false, granularity: 'page', search: 'fts', supports_crdt: false },
        layer: 'overlay',
      },
    ],
    listEvents: async () => ({ events: [] }),
  };

  const panel = {
    webview: {
      options: {},
      html: '',
      cspSource: 'vscode-webview://test',
      asWebviewUri: (u: unknown) => u,
      postMessage: async () => true,
      onDidReceiveMessage: (h: (m: unknown) => void) => {
        messageHandler = h;
        return { dispose() {} };
      },
    },
    title: '',
    onDidDispose: (h: () => void) => {
      disposeHandlers.push(h);
      return { dispose() {} };
    },
    onDidChangeViewState: () => ({ dispose() {} }),
  } as unknown as vscode.WebviewPanel;

  const editor = new PageAsUiEditor(
    { extensionUri: vscode.Uri.file('/ext/escurel'), subscriptions: [] } as never,
    () => client as never,
    changed.event,
  );
  const doc = { uri: vscode.Uri.file('/instances/report/q3.md'), dispose() {} };

  return {
    open: () => editor.resolveCustomEditor(doc, panel),
    sendReady: () => messageHandler?.({ type: 'ready' }),
    dispose: () => disposeHandlers.forEach((h) => h()),
    expandCalls,
  };
}

describe('PageAsUiEditor viz theme & width', () => {
  beforeEach(() => {
    mockWindow.activeColorTheme = { kind: vscode.ColorThemeKind.Light };
  });

  it.each([
    [vscode.ColorThemeKind.Dark, 'dark'],
    [vscode.ColorThemeKind.HighContrast, 'dark'],
    [vscode.ColorThemeKind.Light, 'light'],
    [vscode.ColorThemeKind.HighContrastLight, 'light'],
  ])('maps ColorThemeKind %s to viz_theme %s and sends clamped viz_width', async (kind, expected) => {
    const h = makeHarness(kind);
    await h.open();
    h.sendReady();
    await flush();

    const pageCall = h.expandCalls.find((c) => c.render_viz === true);
    expect(pageCall).toBeDefined();
    expect(pageCall?.viz_theme).toBe(expected);
    expect(typeof pageCall?.viz_width).toBe('number');
    expect(pageCall!.viz_width!).toBeGreaterThanOrEqual(240);
    expect(pageCall!.viz_width!).toBeLessThanOrEqual(1600);

    h.dispose();
  });

  it('reloads with updated viz_theme on active color theme change and disposes listener', async () => {
    const listenersBefore = mockWindow._colorThemeListenerCount();
    const h = makeHarness(vscode.ColorThemeKind.Light);
    await h.open();
    expect(mockWindow._colorThemeListenerCount()).toBe(listenersBefore + 1);

    h.sendReady();
    await flush();
    expect(h.expandCalls.filter((c) => c.render_viz).map((c) => c.viz_theme)).toEqual(['light']);

    // Switching to Dark reloads with dark theme.
    mockWindow._simulateColorThemeChange(vscode.ColorThemeKind.Dark);
    await flush();
    expect(h.expandCalls.filter((c) => c.render_viz).map((c) => c.viz_theme)).toEqual([
      'light',
      'dark',
    ]);

    // Switching HighContrast stays dark (no redundant reload).
    mockWindow._simulateColorThemeChange(vscode.ColorThemeKind.HighContrast);
    await flush();
    expect(h.expandCalls.filter((c) => c.render_viz).map((c) => c.viz_theme)).toEqual([
      'light',
      'dark',
    ]);

    // Switching back to HighContrastLight reloads with light theme.
    mockWindow._simulateColorThemeChange(vscode.ColorThemeKind.HighContrastLight);
    await flush();
    expect(h.expandCalls.filter((c) => c.render_viz).map((c) => c.viz_theme)).toEqual([
      'light',
      'dark',
      'light',
    ]);

    h.dispose();
    expect(mockWindow._colorThemeListenerCount()).toBe(listenersBefore);

    // No further reloads after dispose.
    mockWindow._simulateColorThemeChange(vscode.ColorThemeKind.Dark);
    await flush();
    expect(h.expandCalls.filter((c) => c.render_viz)).toHaveLength(3);
  });
});
