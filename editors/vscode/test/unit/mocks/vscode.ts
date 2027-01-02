// Minimal `vscode` module stand-in for vitest: only what src/ imports at
// module load. Tests that need behaviour extend it explicitly.
export const workspace = {
  getConfiguration: () => ({ get: () => undefined }),
  onDidChangeConfiguration: () => ({ dispose() {} }),
  onDidOpenTextDocument: () => ({ dispose() {} }),
};
/** A QuickPick the test can drive: it records handlers and lets the test fire them. */
export class FakeQuickPick {
  placeholder = '';
  matchOnDescription = false;
  matchOnDetail = false;
  busy = false;
  items: unknown[] = [];
  selectedItems: unknown[] = [];
  disposed = false;
  private handlers: Record<string, ((...a: unknown[]) => void)[]> = {};
  private on(name: string) {
    return (h: (...a: unknown[]) => void) => {
      (this.handlers[name] ??= []).push(h);
      return { dispose() {} };
    };
  }
  onDidChangeValue = this.on('value');
  onDidAccept = this.on('accept');
  onDidHide = this.on('hide');
  show() {}
  dispose() {
    this.disposed = true;
  }
  fire(name: 'value' | 'accept' | 'hide', ...args: unknown[]) {
    for (const h of this.handlers[name] ?? []) h(...args);
  }
}
export enum ColorThemeKind {
  Light = 1,
  Dark = 2,
  HighContrast = 3,
  HighContrastLight = 4,
}

export enum ViewColumn {
  Active = -1,
  Beside = -2,
  One = 1,
  Two = 2,
}

export const quickPicks: FakeQuickPick[] = [];
let windowStateListener: ((e: { focused: boolean }) => void) | undefined;
const colorThemeListeners = new Set<(e: { kind: ColorThemeKind }) => void>();
export const window = {
  activeColorTheme: { kind: ColorThemeKind.Light },
  createOutputChannel: () => ({ info() {}, warn() {}, error() {}, debug() {}, trace() {} }),
  createWebviewPanel: () => {
    let onMessage: ((m: unknown) => void) | undefined;
    let onDispose: (() => void) | undefined;
    return {
      webview: {
        options: {},
        html: '',
        cspSource: 'vscode-webview:',
        asWebviewUri: (u: Uri) => u,
        postMessage: () => Promise.resolve(true),
        onDidReceiveMessage: (listener: (m: unknown) => void) => {
          onMessage = listener;
          return { dispose() {} };
        },
        _fireMessage: (m: unknown) => onMessage?.(m),
      },
      title: '',
      reveal() {},
      dispose: () => onDispose?.(),
      onDidDispose: (listener: () => void) => {
        onDispose = listener;
        return { dispose() {} };
      },
    };
  },
  setStatusBarMessage: () => ({ dispose() {} }),
  showInformationMessage: () => Promise.resolve(undefined),
  showWarningMessage: () => Promise.resolve(undefined),
  showErrorMessage: () => Promise.resolve(undefined),
  showInputBox: () => Promise.resolve(undefined),
  showQuickPick: () => Promise.resolve(undefined),
  createQuickPick: () => {
    const qp = new FakeQuickPick();
    quickPicks.push(qp);
    return qp;
  },
  onDidChangeActiveColorTheme: (listener: (e: { kind: ColorThemeKind }) => void) => {
    colorThemeListeners.add(listener);
    return {
      dispose() {
        colorThemeListeners.delete(listener);
      },
    };
  },
  _simulateColorThemeChange: (kind: ColorThemeKind) => {
    window.activeColorTheme = { kind };
    for (const listener of [...colorThemeListeners]) listener({ kind });
  },
  _colorThemeListenerCount: () => colorThemeListeners.size,
  onDidChangeWindowState: (listener: (e: { focused: boolean }) => void) => {
    windowStateListener = listener;
    return {
      dispose() {
        if (windowStateListener === listener) windowStateListener = undefined;
      },
    };
  },
  _simulateWindowStateChange: (e: { focused: boolean }) => {
    windowStateListener?.(e);
  },
};
export const commands = {
  registerCommand: () => ({ dispose() {} }),
  executeCommand: () => Promise.resolve(undefined),
};
export class Disposable {
  static from() {
    return new Disposable();
  }
  dispose() {}
}

export class Position {
  constructor(
    readonly line: number,
    readonly character: number,
  ) {}
}

export class Range {
  readonly start: Position;
  readonly end: Position;

  constructor(startLine: number, startCharacter: number, endLine: number, endCharacter: number) {
    this.start = new Position(startLine, startCharacter);
    this.end = new Position(endLine, endCharacter);
  }
}

export class Uri {
  readonly scheme: string;
  readonly authority: string;
  readonly path: string;
  readonly query: string;
  readonly fragment: string;

  constructor(scheme: string, authority: string, path: string, query: string, fragment: string) {
    this.scheme = scheme;
    this.authority = authority;
    this.path = path;
    this.query = query;
    this.fragment = fragment;
  }

  get fsPath(): string {
    return this.path;
  }

  with(change: {
    scheme?: string;
    authority?: string;
    path?: string;
    query?: string;
    fragment?: string;
  }): Uri {
    return new Uri(
      change.scheme ?? this.scheme,
      change.authority ?? this.authority,
      change.path ?? this.path,
      change.query ?? this.query,
      change.fragment ?? this.fragment,
    );
  }

  toString(): string {
    const auth = this.authority ? `//${this.authority}` : '';
    const q = this.query ? `?${this.query}` : '';
    const f = this.fragment ? `#${this.fragment}` : '';
    return `${this.scheme}:${auth}${this.path}${q}${f}`;
  }

  static joinPath(base: Uri, ...parts: string[]): Uri {
    return new Uri(base.scheme, base.authority, [base.path, ...parts].join('/'), '', '');
  }

  static file(path: string): Uri {
    return new Uri('file', '', path, '', '');
  }

  static parse(value: string): Uri {
    try {
      const u = new URL(value);
      return new Uri(
        u.protocol.replace(/:$/, ''),
        u.host,
        u.pathname,
        u.search.replace(/^\?/, ''),
        u.hash.replace(/^#/, ''),
      );
    } catch {
      const idx = value.indexOf(':');
      const scheme = idx >= 0 ? value.slice(0, idx) : '';
      const rest = idx >= 0 ? value.slice(idx + 1) : value;
      return new Uri(scheme, '', rest, '', '');
    }
  }

  static from(components: {
    scheme: string;
    authority?: string;
    path?: string;
    query?: string;
    fragment?: string;
  }): Uri {
    return new Uri(
      components.scheme,
      components.authority ?? '',
      components.path ?? '',
      components.query ?? '',
      components.fragment ?? '',
    );
  }
}

export enum TreeItemCollapsibleState {
  None = 0,
  Collapsed = 1,
  Expanded = 2,
}

export enum FileChangeType {
  Changed = 1,
  Created = 2,
  Deleted = 3,
}

export class TreeItem {
  description?: string;
  tooltip?: string;
  iconPath?: unknown;
  contextValue?: string;
  resourceUri?: unknown;
  command?: unknown;
  constructor(
    readonly label: string,
    readonly collapsibleState?: TreeItemCollapsibleState,
  ) {}
}

export class ThemeIcon {
  constructor(
    readonly id: string,
    readonly color?: ThemeColor,
  ) {}
}

export class ThemeColor {
  constructor(readonly id: string) {}
}

export class EventEmitter<T> {
  private readonly listeners: ((e: T) => void)[] = [];

  readonly event = (listener: (e: T) => void): Disposable => {
    this.listeners.push(listener);
    return new Disposable();
  };

  fire(data: T): void {
    for (const l of this.listeners) l(data);
  }
}

export enum CommentMode {
  Preview = 0,
  Editing = 1,
}

export enum CommentThreadCollapsibleState {
  Collapsed = 0,
  Expanded = 1,
}

export class MarkdownString {
  isTrusted?: boolean | { enabledCommands: string[] };
  constructor(public value: string = '') {}
  appendText(text: string): this {
    this.value += text.replace(/[\\`*_{}[\]()#+.!-]/g, '\\$&');
    return this;
  }
  appendMarkdown(markdown: string): this {
    this.value += markdown;
    return this;
  }
}

export interface CommentAuthorInformation {
  name: string;
  iconPath?: Uri;
}

export interface Comment {
  author: CommentAuthorInformation;
  body: MarkdownString | string;
  mode?: CommentMode;
  timestamp?: Date;
}

export interface CommentReply {
  thread: CommentThread;
  text: string;
}

export class CommentThread {
  collapsibleState: CommentThreadCollapsibleState = CommentThreadCollapsibleState.Expanded;
  canReply: boolean = true;
  disposed: boolean = false;

  constructor(
    readonly uri: Uri,
    public range: Range,
    public comments: readonly Comment[],
    private readonly onDispose?: (thread: CommentThread) => void,
  ) {}

  dispose(): void {
    this.disposed = true;
    this.onDispose?.(this);
  }
}

export class CommentController {
  commentingRangeProvider?: {
    provideCommentingRanges: (document: unknown) => Range[];
  };
  /**
   * The real `CommentController` keeps its threads private; this registry exists
   * only so a test can count what the extension created. Disposal mirrors the
   * real API, which drops a thread from the controller when the thread is disposed.
   */
  readonly threads: CommentThread[] = [];

  constructor(
    readonly id: string,
    readonly label: string,
  ) {}

  createCommentThread(uri: Uri, range: Range, comments: readonly Comment[]): CommentThread {
    const thread = new CommentThread(uri, range, comments, (t) => {
      const idx = this.threads.indexOf(t);
      if (idx >= 0) {
        this.threads.splice(idx, 1);
      }
    });
    this.threads.push(thread);
    return thread;
  }

  dispose(): void {
    for (const t of [...this.threads]) {
      t.dispose();
    }
    this.threads.length = 0;
  }
}

export const comments = {
  createCommentController: (id: string, label: string): CommentController => {
    return new CommentController(id, label);
  },
};
export const ConfigurationTarget = { Global: 1, Workspace: 2, WorkspaceFolder: 3 } as const;
