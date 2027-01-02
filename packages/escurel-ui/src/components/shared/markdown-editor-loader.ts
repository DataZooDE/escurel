export type MarkdownEditorLoader = () => Promise<void>;

let registeredLoader: MarkdownEditorLoader | null = null;
let inFlightLoad: Promise<boolean> | null = null;

/**
 * Registers a lazy chunk loader for `<escurel-markdown-editor>` (used by the
 * code-split Desktop bundle so CodeMirror 6 is fetched only when Edit mode or
 * the Markdown Inspector opens, while keeping single-file MCP App HTML bundles lean).
 */
export function registerMarkdownEditorLoader(loader: MarkdownEditorLoader): void {
  registeredLoader = loader;
}

/**
 * Ensures `<escurel-markdown-editor>` is registered if a lazy loader has been
 * configured. Returns `true` when the custom element is defined, or `false` when
 * no loader is registered (fallback `<textarea>`) or the chunk load failed.
 */
export function ensureMarkdownEditor(): Promise<boolean> {
  if (typeof customElements !== 'undefined' && customElements.get('escurel-markdown-editor')) {
    return Promise.resolve(true);
  }
  if (!registeredLoader) {
    return Promise.resolve(false);
  }
  if (!inFlightLoad) {
    const loader = registeredLoader;
    inFlightLoad = Promise.resolve()
      .then(() => loader())
      .then(() => Boolean(typeof customElements !== 'undefined' && customElements.get('escurel-markdown-editor')))
      .catch(() => {
        // Clear cached promise so a subsequent Edit click can retry after transient failure.
        inFlightLoad = null;
        return false;
      });
  }
  return inFlightLoad;
}
