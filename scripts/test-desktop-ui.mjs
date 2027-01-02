#!/usr/bin/env node
/**
 * Regression test harness for apps/escurel-desktop/ui/app.js onboarding/status
 * error state transitions and OS-aware Search & Models hints.
 *
 * Exercises the real app.js in a Node vm context with a lightweight DOM stub
 * and __ESCUREL_MOCK_TAURI__.
 */
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath, pathToFileURL } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, "..");
const uiDir = path.join(repoRoot, "apps/escurel-desktop/ui");
const appJsPath = path.join(uiDir, "app.js");
const uiModulePaths = fs
  .readdirSync(path.join(uiDir, "modules"))
  .filter((f) => f.endsWith(".js"))
  .sort()
  .map((f) => path.join(uiDir, "modules", f));
const allUiJsSource = [appJsPath, ...uiModulePaths]
  .map((p) => fs.readFileSync(p, "utf8"))
  .join("\n");
const indexHtmlSource = fs.readFileSync(
  path.join(uiDir, "index.html"),
  "utf8"
);

const compiledUiModules = new Map();
function compileUiModule(filePath) {
  const resolved = path.resolve(filePath);
  if (compiledUiModules.has(resolved)) return compiledUiModules.get(resolved);
  let source = fs.readFileSync(resolved, "utf8");
  source = source.replace(
    /^import\s*\{([\s\S]*?)\}\s*from\s*["']([^"']+)["'];?/gm,
    (_m, names, spec) => {
      const bindings = names
        .split(",")
        .map((part) => part.trim())
        .filter(Boolean)
        .map((part) => {
          const asMatch = /^([A-Za-z_$][\w$]*)\s+as\s+([A-Za-z_$][\w$]*)$/.exec(part);
          return asMatch ? `${asMatch[1]}: ${asMatch[2]}` : part;
        })
        .join(", ");
      return `const { ${bindings} } = __require(${JSON.stringify(spec)});`;
    }
  );
  const exportedNames = [];
  source = source.replace(
    /^export\s+(async\s+function|function|const|let|var|class)\s+([A-Za-z_$][\w$]*)/gm,
    (_m, kw, name) => {
      exportedNames.push(name);
      return `${kw} ${name}`;
    }
  );
  source = source.replace(/^export\s*\{([\s\S]*?)\};?/gm, (_m, names) => {
    for (const part of names.split(",")) {
      const trimmed = part.trim();
      if (!trimmed) continue;
      const asMatch = /^([A-Za-z_$][\w$]*)\s+as\s+([A-Za-z_$][\w$]*)$/.exec(trimmed);
      exportedNames.push(asMatch ? `${asMatch[2]}: ${asMatch[1]}` : trimmed);
    }
    return "";
  });
  const exportFooter = exportedNames.length
    ? `\nObject.assign(__exports, { ${exportedNames.join(", ")} });\n`
    : "\n";
  const wrapped = `(function(__require, __exports) {\n"use strict";\n${source}${exportFooter}})`;
  const relName = path.relative(uiDir, resolved);
  const script = new vm.Script(wrapped, {
    filename: relName,
    importModuleDynamically: async (specifier) => {
      if (specifier.endsWith("escurel-explorer.js")) return vendorExplorerMod;
      throw new Error(`Unexpected dynamic import in VM harness: ${specifier}`);
    },
  });
  compiledUiModules.set(resolved, script);
  return script;
}

function loadUiModuleGraph(entryPath, context) {
  const cache = new Map();
  const loading = new Set();
  function requireMod(filePath) {
    const resolved = path.resolve(filePath);
    if (cache.has(resolved)) return cache.get(resolved);
    if (loading.has(resolved)) {
      throw new Error(`Circular dependency detected while loading ${resolved}`);
    }
    loading.add(resolved);
    const exportsObj = {};
    const script = compileUiModule(resolved);
    const factory = script.runInContext(context);
    const dir = path.dirname(resolved);
    factory((spec) => {
      if (!spec.startsWith(".")) {
        throw new Error(`Unsupported non-relative import ${spec} from ${resolved}`);
      }
      return requireMod(path.resolve(dir, spec));
    }, exportsObj);
    loading.delete(resolved);
    cache.set(resolved, exportsObj);
    return exportsObj;
  }
  return requireMod(entryPath);
}

// Load canonical pairing-link helpers directly from the shipped vendor bundle (P2-36 #2).
globalThis.window = globalThis.window || globalThis;
globalThis.Document = globalThis.Document || class Document {};
globalThis.document = globalThis.document || {
  createElement: () => ({}),
  createComment: () => ({}),
  adoptedStyleSheets: [],
  createTreeWalker: () => ({ nextNode: () => null }),
};
globalThis.HTMLElement = globalThis.HTMLElement || class HTMLElement {};
globalThis.CSSStyleSheet =
  globalThis.CSSStyleSheet ||
  class CSSStyleSheet {
    replaceSync() {}
  };
globalThis.customElements = globalThis.customElements || {
  get: () => undefined,
  define: () => {},
};
globalThis.ShadowRoot = globalThis.ShadowRoot || class ShadowRoot {};
const vendorExplorerMod = await import(
  pathToFileURL(path.join(repoRoot, "apps/escurel-desktop/ui/vendor/escurel-explorer.js")).href
);

class MockClassList {
  constructor(initial = []) {
    this._set = new Set(initial.filter(Boolean));
  }
  add(...names) {
    for (const n of names) if (n) this._set.add(n);
  }
  remove(...names) {
    for (const n of names) this._set.delete(n);
  }
  toggle(name, force) {
    if (force === undefined) {
      if (this._set.has(name)) {
        this._set.delete(name);
        return false;
      }
      this._set.add(name);
      return true;
    }
    if (force) {
      this._set.add(name);
      return true;
    }
    this._set.delete(name);
    return false;
  }
  contains(name) {
    return this._set.has(name);
  }
}

class MockElement {
  constructor(tag = "div", id = "", initialClasses = [], attrs = {}) {
    this.tagName = tag.toUpperCase();
    this.id = id;
    this.classList = new MockClassList(initialClasses);
    this.attrs = { ...attrs };
    this.dataset = {};
    for (const [k, v] of Object.entries(attrs)) {
      if (k.startsWith("data-")) {
        const camel = k
          .slice(5)
          .replace(/-([a-z])/g, (_, c) => c.toUpperCase());
        this.dataset[camel] = v;
      }
    }
    this.children = [];
    this.parentNode = null;
    this._listeners = new Map();
    this._textContent = "";
    this._value = attrs.value ?? "";
    this.type = attrs.type ?? "";
    this.placeholder = attrs.placeholder ?? "";
    this.disabled = false;
    this.checked = false;
    this.selected = false;
    this.scrollTop = 0;
    this.scrollHeight = 0;
    this.clientHeight = 0;
    this.style = {};
    this.options = [];
    this._selectedIndex = -1;
  }

  get value() {
    if (this.tagName === "SELECT" && this.options.length > 0) {
      const idx = this.selectedIndex;
      return idx >= 0 && idx < this.options.length ? String(this.options[idx].value ?? "") : "";
    }
    return this._value;
  }
  set value(val) {
    const s = String(val ?? "");
    if (this.tagName === "SELECT" && this.options.length > 0) {
      const idx = this.options.findIndex((o) => String(o.value ?? "") === s);
      this.selectedIndex = idx;
      this._value = idx >= 0 ? s : "";
      return;
    }
    this._value = s;
  }

  get selectedIndex() {
    if (this.tagName !== "SELECT") return -1;
    const bySelected = this.options.findIndex((o) => o.selected);
    if (bySelected >= 0) return bySelected;
    if (this._selectedIndex >= 0 && this._selectedIndex < this.options.length) return this._selectedIndex;
    return -1;
  }
  set selectedIndex(idx) {
    if (this.tagName !== "SELECT") return;
    const n = Number(idx);
    const valid = Number.isInteger(n) && n >= 0 && n < this.options.length;
    this._selectedIndex = valid ? n : -1;
    for (let i = 0; i < this.options.length; i++) {
      this.options[i].selected = i === this._selectedIndex;
    }
  }

  get selectedOptions() {
    if (this.tagName !== "SELECT") return [];
    const idx = this.selectedIndex;
    return idx >= 0 && idx < this.options.length ? [this.options[idx]] : [];
  }

  get className() {
    return Array.from(this.classList._set).join(" ");
  }
  set className(val) {
    this.classList = new MockClassList(String(val || "").split(/\s+/));
  }

  get textContent() {
    if (this.children.length === 0) return this._textContent;
    return this.children.map((c) => c.textContent).join("");
  }
  set textContent(val) {
    this.children = [];
    this._textContent = String(val ?? "");
  }

  setAttribute(k, v) {
    const s = String(v);
    this.attrs[k] = s;
    if (k === "id") this.id = s;
    if (k === "class") this.className = s;
    if (k.startsWith("data-")) {
      const camel = k
        .slice(5)
        .replace(/-([a-z])/g, (_, c) => c.toUpperCase());
      this.dataset[camel] = s;
    }
  }
  getAttribute(k) {
    return this.attrs[k] ?? null;
  }
  hasAttribute(k) {
    return Object.prototype.hasOwnProperty.call(this.attrs, k);
  }
  removeAttribute(k) {
    delete this.attrs[k];
    if (k.startsWith("data-")) {
      const camel = k
        .slice(5)
        .replace(/-([a-z])/g, (_, c) => c.toUpperCase());
      delete this.dataset[camel];
    }
  }

  remove() {
    if (this.parentNode && Array.isArray(this.parentNode.children)) {
      const idx = this.parentNode.children.indexOf(this);
      if (idx >= 0) this.parentNode.children.splice(idx, 1);
    }
    this.parentNode = null;
  }
  appendChild(child) {
    if (!child) return child;
    child.parentNode = this;
    this.children.push(child);
    if (this.tagName === "SELECT" && child.tagName === "OPTION") {
      this.options.push(child);
      if (child.selected) {
        this.selectedIndex = this.options.length - 1;
      } else if (this._selectedIndex < 0 && this.options.length === 1) {
        this._selectedIndex = 0;
        child.selected = true;
      }
    }
    return child;
  }
  replaceChildren(...nodes) {
    this.children = [];
    this._textContent = "";
    if (this.tagName === "SELECT") {
      this.options = [];
      this._selectedIndex = -1;
      this._value = "";
    }
    for (const n of nodes) {
      if (n == null) continue;
      if (typeof n === "string" || typeof n === "number") {
        const tn = new MockElement("#text");
        tn._textContent = String(n);
        this.appendChild(tn);
      } else {
        this.appendChild(n);
      }
    }
  }

  addEventListener(type, fn) {
    if (!this._listeners.has(type)) this._listeners.set(type, []);
    this._listeners.get(type).push(fn);
  }
  async dispatch(type, event = {}) {
    const list = this._listeners.get(type) || [];
    for (const fn of list) {
      await fn({ target: this, preventDefault() {}, ...event });
    }
  }
  async click() {
    await this.dispatch("click");
  }
  focus() {}
  blur() {}
  closest() {
    return null;
  }
  contains(node) {
    if (node === this) return true;
    return this.children.some((c) => c.contains && c.contains(node));
  }
  querySelector(selector) {
    return this.querySelectorAll(selector)[0] || null;
  }
  querySelectorAll(selector) {
    const out = [];
    const visit = (node) => {
      for (const ch of node.children || []) {
        if (matchesSimpleSelector(ch, selector)) out.push(ch);
        visit(ch);
      }
    };
    visit(this);
    return out;
  }
}

function matchesSimpleSelector(node, selector) {
  if (!node || !selector || node.tagName === "#TEXT") return false;
  const parts = selector.trim().split(/\s+/);
  const last = parts[parts.length - 1];
  const attrMatch = last.match(/^\[([a-zA-Z0-9_-]+)(?:="([^"]*)")?\]$/);
  if (attrMatch) {
    const [, attr, val] = attrMatch;
    if (!(attr in node.attrs)) return false;
    return val === undefined ? true : node.attrs[attr] === val;
  }
  if (last.startsWith(".")) {
    return node.classList.contains(last.slice(1));
  }
  if (last.startsWith("#")) {
    return node.id === last.slice(1);
  }
  return node.tagName === last.toUpperCase();
}

function parseElementsFromHtml(html) {
  const byId = new Map();
  const root = new MockElement("body");
  const stack = [root];
  const voidTags = new Set(["meta", "link", "input", "br", "hr", "img", "path", "rect", "circle", "line", "polygon", "polyline"]);
  const tagRe = /<!--[\s\S]*?-->|<\/([a-zA-Z0-9-]+)\s*>|<([a-zA-Z0-9-]+)([^>]*?)(\/?)>/g;
  let match;
  while ((match = tagRe.exec(html)) !== null) {
    if (match[1]) {
      const closing = match[1].toUpperCase();
      while (stack.length > 1) {
        const top = stack.pop();
        if (top.tagName === closing) break;
      }
      continue;
    }
    if (!match[2]) continue;
    const tag = match[2];
    const attrStr = match[3] || "";
    const selfClosing = Boolean(match[4]) || voidTags.has(tag.toLowerCase());
    const attrs = {};
    const attrRe = /([a-zA-Z0-9_:-]+)(?:\s*=\s*"([^"]*)")?/g;
    let am;
    while ((am = attrRe.exec(attrStr)) !== null) {
      attrs[am[1]] = am[2] ?? "";
    }
    const classes = attrs.class ? attrs.class.split(/\s+/).filter(Boolean) : [];
    const el = new MockElement(tag, attrs.id || "", classes, attrs);
    if (attrs.id) byId.set(attrs.id, el);
    stack[stack.length - 1].appendChild(el);
    if (!selfClosing) stack.push(el);
  }
  return { root, byId };
}

async function flushMicrotasks(rounds = 8) {
  for (let i = 0; i < rounds; i++) {
    await new Promise((r) => setImmediate(r));
  }
}

async function bootApp(mockInvoke, options = {}) {
  const { root, byId } = parseElementsFromHtml(indexHtmlSource);
  const docListeners = new Map();
  const intervals = [];
  const clearedIntervals = [];
  const timeouts = [];

  const mockDocument = {
    body: root,
    documentElement: new MockElement("html"),
    hidden: false,
    activeElement: null,
    getElementById(id) {
      if (!byId.has(id)) return null;
      return byId.get(id);
    },
    createElement(tag) {
      return new MockElement(tag);
    },
    createElementNS(_ns, tag) {
      return new MockElement(tag);
    },
    createTextNode(text) {
      const tn = new MockElement("#text");
      tn._textContent = String(text ?? "");
      return tn;
    },
    querySelector(selector) {
      if (selector.startsWith("#")) return byId.get(selector.slice(1)) || null;
      return root.querySelector(selector);
    },
    querySelectorAll(selector) {
      if (selector.includes(" ")) {
        const [containerSel, innerSel] = selector.split(/\s+/, 2);
        const container = containerSel.startsWith("#")
          ? byId.get(containerSel.slice(1))
          : root.querySelector(containerSel);
        return container ? container.querySelectorAll(innerSel) : [];
      }
      return root.querySelectorAll(selector);
    },
    addEventListener(type, fn) {
      if (!docListeners.has(type)) docListeners.set(type, []);
      docListeners.get(type).push(fn);
    },
  };

  const listeners = new Map();
  const winListeners = new Map();
  const mockWindow = {
    innerWidth: 1280,
    matchMedia: () => ({ matches: false, addEventListener() {} }),
    addEventListener(type, fn) {
      if (!winListeners.has(type)) winListeners.set(type, []);
      winListeners.get(type).push(fn);
    },
    __ESCUREL_MOCK_TAURI__: {
      invoke: mockInvoke,
      listen: async (eventName, fn) => {
        listeners.set(eventName, fn);
        return () => listeners.delete(eventName);
      },
    },
  };

  const FakeDate = options.now
    ? class extends Date {
        static now() {
          return options.now();
        }
      }
    : Date;
  const context = vm.createContext({
    window: mockWindow,
    globalThis: mockWindow,
    document: mockDocument,
    Date: FakeDate,
    TextDecoder,
    TextEncoder,
    Uint8Array,
    URL,
    URLSearchParams,
    Map,
    Set,
    HTMLElement: MockElement,
    Node: { TEXT_NODE: 3, ELEMENT_NODE: 1 },
    DOMParser: class {
      parseFromString(str) {
        const isSvg = typeof str === "string" && /<svg[\s>]/i.test(str);
        const svgRoot = isSvg
          ? { nodeType: 1, localName: "svg", attributes: [], childNodes: [] }
          : null;
        return {
          documentElement: svgRoot,
          querySelector: () => null,
        };
      }
    },
    navigator: { clipboard: { writeText: async () => {} } },
    localStorage: {
      getItem: () => null,
      setItem: () => {},
    },
    console,
    setTimeout: (fn, ms) => {
      const id = timeouts.push({ fn, ms });
      return id;
    },
    clearTimeout: () => {},
    setInterval: (fn, ms) => {
      const id = intervals.push({ fn, ms });
      return id;
    },
    clearInterval: (id) => {
      clearedIntervals.push(id);
    },
    requestAnimationFrame: (fn) => fn(),
  });

  context.EscurelPairLink = vendorExplorerMod;
  mockWindow.EscurelPairLink = vendorExplorerMod;
  loadUiModuleGraph(appJsPath, context);

  for (const fn of docListeners.get("DOMContentLoaded") || []) {
    await fn();
  }
  await flushMicrotasks();

  return {
    byId,
    window: mockWindow,
    intervals,
    clearedIntervals,
    listeners,
    async tickPoll() {
      const snapshot = intervals.slice();
      for (let i = 0; i < snapshot.length; i += 1) {
        const id = i + 1;
        if (!clearedIntervals.includes(id)) {
          await snapshot[i].fn();
        }
      }
      await flushMicrotasks();
    },
  };
}

function makeSnapshot({
  platformOs = "windows",
  binaryPath = "C:\\Users\\jr\\AppData\\Local\\escurel\\bin\\current\\escurel.exe",
  status = null,
  error = null,
} = {}) {
  return {
    app_version: "1.0.0",
    platform_os: platformOs,
    binary_path: binaryPath,
    status,
    detected_folders: [],
    detected_clients: [],
    detected_env_keys: [],
    detected_harnesses: [],
    content_counts: { skills: 4, instances: 12 },
    data_dir: "C:\\Users\\jr\\AppData\\Local\\escurel",
    default_root: "C:\\Users\\jr\\Escurel",
    autostart_enabled: false,
    remote_gateways: [],
    active_target: "local",
    error,
  };
}

function makeStatus(overrides = {}) {
  return {
    state: "running",
    running: true,
    stale_lock: false,
    listen_url: "http://127.0.0.1:8080",
    pid: 15340,
    active_workspace: "personal",
    retrieval_mode: "hybrid",
    sync_conflict_count: 0,
    sync_conflict_paths: [],
    embedding_provider: "openai",
    version: "1.0.0",
    config_path: "C:\\Users\\jr\\AppData\\Roaming\\escurel\\config.toml",
    data_dir: "C:\\Users\\jr\\AppData\\Local\\escurel",
    config_exists: true,
    initialized: true,
    workspaces: [
      {
        name: "personal",
        is_default: true,
        sync_path: "C:\\Users\\jr\\Escurel\\personal",
        sync_kind: "local_folder",
        pack: "personal-kb",
        db_exists: true,
        ready: true,
        retrieval_mode: "hybrid",
        sync_conflict_count: 0,
        sync_conflict_paths: [],
      },
    ],
    runner: null,
    ...overrides,
  };
}

function visibleShells(byId) {
  return {
    missing: !byId.get("shell-missing").classList.contains("hidden"),
    onboarding: !byId.get("shell-onboarding").classList.contains("hidden"),
    app: !byId.get("shell-app").classList.contains("hidden"),
  };
}

async function runTests() {
  // 1. Startup with binary_path != null, status: null, error set
  {
    const { byId } = await bootApp(async (cmd) => {
      if (cmd === "get_snapshot") {
        return makeSnapshot({
          status: null,
          error: "parse config failed at line 1",
        });
      }
      throw new Error(`unexpected cmd: ${cmd}`);
    });
    assert.deepEqual(visibleShells(byId), {
      missing: true,
      onboarding: false,
      app: false,
    });
    assert.equal(
      byId.get("missing-cli-title").textContent,
      "Could not read Escurel status"
    );
    assert.equal(
      byId.get("missing-cli-detail").textContent,
      "parse config failed at line 1"
    );
    assert.equal(byId.get("missing-refresh-btn").textContent, "Retry");
    console.log("PASS 1: startup status error shows status error screen, never onboarding");
  }

  // 2. Initialized app on Search & Models receives transient poll with status: null
  {
    let calls = 0;
    const { byId, tickPoll } = await bootApp(async (cmd) => {
      if (cmd === "get_snapshot") {
        calls += 1;
        if (calls === 1) return makeSnapshot({ status: makeStatus() });
        return makeSnapshot({
          status: null,
          error: "transient sharing violation",
        });
      }
      if (cmd === "mcp_call_cmd") return {};
      throw new Error(`unexpected cmd: ${cmd}`);
    });

    await byId.get("nav-search").click();
    await flushMicrotasks();
    assert.deepEqual(visibleShells(byId), {
      missing: false,
      onboarding: false,
      app: true,
    });
    assert.equal(byId.get("view-search").classList.contains("hidden"), false);
    assert.match(
      byId.get("embedding-key-hint").textContent,
      /%USERPROFILE%\\Escurel\\/
    );
    assert.doesNotMatch(byId.get("embedding-key-hint").textContent, /0600/);

    await tickPoll();
    assert.deepEqual(visibleShells(byId), {
      missing: false,
      onboarding: false,
      app: true,
    });
    assert.equal(byId.get("view-search").classList.contains("hidden"), false);
    assert.match(
      byId.get("toast-slot").textContent,
      /Could not refresh status: transient sharing violation/
    );
    console.log("PASS 2: transient poll failure preserves status, stays on Search & Models, and uses Windows hint");
  }

  // 3. Snapshot with initialized: false, config_exists: true or running: true never opens onboarding
  for (const label of ["config_exists", "running"]) {
    const overrides =
      label === "config_exists"
        ? { initialized: false, config_exists: true, running: false, state: "stopped", workspaces: [] }
        : { initialized: false, config_exists: false, running: true, state: "running", workspaces: [] };
    const { byId } = await bootApp(async (cmd) => {
      if (cmd === "get_snapshot") {
        return makeSnapshot({ status: makeStatus(overrides) });
      }
      if (cmd === "mcp_call_cmd") return {};
      throw new Error(`unexpected cmd: ${cmd}`);
    });
    assert.deepEqual(visibleShells(byId), {
      missing: false,
      onboarding: false,
      app: true,
    });
    console.log(`PASS 3 (${label}): never flips to onboarding`);
  }

  // 4. Genuine first-run uninitialized snapshot opens onboarding and completes Steps 1 -> 2 -> 3
  {
    let initCalled = 0;
    let upCalled = 0;
    let initialized = false;
    let running = false;
    const { byId } = await bootApp(async (cmd) => {
      if (cmd === "get_snapshot") {
        return makeSnapshot({
          status: makeStatus({
            state: running ? "running" : "stopped",
            running,
            config_exists: initialized,
            initialized,
            workspaces: initialized ? makeStatus().workspaces : [],
          }),
        });
      }
      if (cmd === "run_init_cmd") {
        initCalled += 1;
        initialized = true;
        return { status: "initialized" };
      }
      if (cmd === "run_up_cmd") {
        upCalled += 1;
        running = true;
        return { status: "running" };
      }
      if (cmd === "mcp_call_cmd") return {};
      throw new Error(`unexpected cmd: ${cmd}`);
    });
    assert.deepEqual(visibleShells(byId), {
      missing: false,
      onboarding: true,
      app: false,
    });
    await byId.get("wizard-next-1").click();
    await flushMicrotasks();
    await byId.get("wizard-init-btn").click();
    await flushMicrotasks();
    assert.equal(initCalled, 1);
    assert.equal(upCalled, 1);
    assert.equal(byId.get("wizard-step-3").classList.contains("hidden"), false);
    console.log("PASS 4: genuine first-run completes onboarding Steps 1 -> 2 -> 3");
  }

  // 5. External init race while onboarding is open recovers seamlessly without error or double-up
  {
    let snapCall = 0;
    let initCalled = 0;
    let upCalled = 0;
    const { byId } = await bootApp(async (cmd) => {
      if (cmd === "get_snapshot") {
        snapCall += 1;
        // First load is uninitialized; right before wizard-init-btn runs, external CLI initialized & started.
        if (snapCall === 1) {
          return makeSnapshot({
            status: makeStatus({
              state: "stopped",
              running: false,
              config_exists: false,
              initialized: false,
              workspaces: [],
            }),
          });
        }
        return makeSnapshot({
          status: makeStatus({
            state: "running",
            running: true,
            config_exists: true,
            initialized: true,
          }),
        });
      }
      if (cmd === "run_init_cmd") {
        initCalled += 1;
        throw new Error(
          "config already exists at C:\\Users\\jr\\AppData\\Roaming\\escurel\\config.toml"
        );
      }
      if (cmd === "run_up_cmd") {
        upCalled += 1;
        return { status: "running" };
      }
      if (cmd === "mcp_call_cmd") return {};
      throw new Error(`unexpected cmd: ${cmd}`);
    });
    assert.deepEqual(visibleShells(byId), {
      missing: false,
      onboarding: true,
      app: false,
    });
    await byId.get("wizard-next-1").click();
    await flushMicrotasks();
    await byId.get("wizard-init-btn").click();
    await flushMicrotasks();
    assert.equal(initCalled, 0, "should skip run_init_cmd when preflight sees initialized");
    assert.equal(upCalled, 0, "should skip run_up_cmd when daemon is already running");
    assert.equal(byId.get("wizard-step-3").classList.contains("hidden"), false);
    assert.doesNotMatch(byId.get("ob-toast-slot").textContent, /config already exists/i);
    console.log("PASS 5a: wizard preflight skips init and up when already configured externally");
  }

  // 5b. Race right after preflight where run_init_cmd itself returns "config already exists"
  {
    let initCalled = 0;
    let upCalled = 0;
    let postRace = false;
    const { byId } = await bootApp(async (cmd) => {
      if (cmd === "get_snapshot") {
        if (!postRace) {
          return makeSnapshot({
            status: makeStatus({
              state: "stopped",
              running: false,
              config_exists: false,
              initialized: false,
              workspaces: [],
            }),
          });
        }
        return makeSnapshot({
          status: makeStatus({
            state: "running",
            running: true,
            config_exists: true,
            initialized: true,
          }),
        });
      }
      if (cmd === "run_init_cmd") {
        initCalled += 1;
        postRace = true;
        throw new Error(
          "config already exists at C:\\Users\\jr\\AppData\\Roaming\\escurel\\config.toml (use `escurel workspace add` or pass `--force`)"
        );
      }
      if (cmd === "run_up_cmd") {
        upCalled += 1;
        return { status: "running" };
      }
      if (cmd === "mcp_call_cmd") return {};
      throw new Error(`unexpected cmd: ${cmd}`);
    });
    await byId.get("wizard-next-1").click();
    await flushMicrotasks();
    await byId.get("wizard-init-btn").click();
    await flushMicrotasks();
    assert.equal(initCalled, 1);
    assert.equal(upCalled, 0);
    assert.equal(byId.get("wizard-step-3").classList.contains("hidden"), false);
    assert.doesNotMatch(byId.get("ob-toast-slot").textContent, /config already exists/i);
    console.log("PASS 5b: wizard recovers cleanly if run_init_cmd hits config already exists race");
  }

  // 6. Unified toast slot (no #run-toast-slot), structured runner log rendering, and OS notifications gated on document.hidden
  {
    const osNotifs = [];
    const sampleRunnerLog = [
      JSON.stringify({
        ts: "2026-12-26T04:30:00.123Z",
        level: "info",
        app: "escurel-runner",
        env: "prod",
        version: "1.0.0",
        target: "escurel_runner::dispatch",
        msg: "run.completed",
        run_id: "run-vm-7",
        duration_ms: 310,
      }),
      JSON.stringify({
        ts: "2026-12-26T04:30:02.000Z",
        level: "error",
        msg: "\u001b[31mboom\u001b[0m",
        run_id: "run-vm-8",
      }),
    ].join("\n");
    const { byId } = await bootApp(async (cmd, args) => {
      if (cmd === "get_snapshot") return makeSnapshot({ status: makeStatus({ runner: { running: true } }) });
      if (cmd === "notify_desktop_cmd") {
        osNotifs.push(args);
        return null;
      }
      if (cmd === "get_runtime_details_cmd") {
        return { workspace: "personal", data_dir: "C:\\data", processes: [], databases: [], mcp_endpoints: [], mcp_tools: [], mcp_resources: [] };
      }
      if (cmd === "read_log_tail_cmd") {
        return {
          kind: args.kind,
          path: `C:\\data\\${args.kind}.log`,
          exists: true,
          bytes: sampleRunnerLog.length,
          total_lines_returned: 2,
          truncated: false,
          content: sampleRunnerLog,
        };
      }
      if (cmd === "mcp_call_cmd") return {};
      throw new Error(`unexpected cmd: ${cmd}`);
    });
    assert.equal(byId.get("run-toast-slot"), undefined, "#run-toast-slot must be removed");
    assert.ok(byId.get("rt-runner-log-viewport"), "structured runner log viewport must exist");
    assert.ok(byId.get("rt-runner-log-search"), "runner log search input must exist");
    await byId.get("status-badge").click();
    await flushMicrotasks();
    await byId.get("rt-tab-runner-log").click();
    await flushMicrotasks();
    const rows = byId.get("rt-runner-log-viewport").querySelectorAll(".log-row");
    assert.equal(rows.length, 2, "must render 2 structured log rows");
    assert.doesNotMatch(byId.get("rt-runner-log-viewport").textContent, /\u001b/);
    assert.equal(osNotifs.length, 0);
    console.log("PASS 6: unified toast structure and structured log viewer render cleanly in Node DOM harness");
  }

  // 7. Consolidated Settings runner table, live profile editing, label validation, and multi-runner Overview strip
  {
    const calls = [];
    const { byId } = await bootApp(async (cmd, args) => {
      calls.push({ cmd, args });
      if (cmd === "get_snapshot") {
        return makeSnapshot({
          status: makeStatus({
            runner: {
              running: true,
              pid: 777,
              workspace: "personal",
              name: "MacBook Air",
              hostname: "air.local",
              default_harness: "claude",
              allowed_harnesses: ["claude", "codex"],
              default_model: "opus",
              default_thinking: "high",
              labels: ["host:mac"],
              exclusive: false,
              detected_harnesses: [
                { name: "claude", path: "/usr/bin/claude" },
                { name: "codex", path: "/usr/bin/codex" },
              ],
            },
          }),
        });
      }
      if (cmd === "save_runner_config_cmd") return { status: "updated", restart_required: true };
      if (cmd === "stop_runner_cmd") return { status: "stopped", was_running: true };
      if (cmd === "start_runner_cmd") return { status: "running", pid: 778 };
      if (cmd === "mcp_call_cmd" && args?.params?.name === "list_runtimes") {
        return {
          structuredContent: {
            runtimes: [
              { runner_id: "solo:air", display_name: "MacBook Air", status: "online", harnesses: [{ name: "claude", available: true }] },
              { runner_id: "solo:bigfox", display_name: "Linux BigFox", status: "online", harnesses: [{ name: "codex", available: true }] },
            ],
          },
        };
      }
      if (cmd === "mcp_call_cmd") return {};
      throw new Error(`unexpected cmd: ${cmd}`);
    });

    assert.equal(byId.get("runner-harnesses-list"), undefined, "legacy #runner-harnesses-list must be removed");
    assert.equal(byId.get("runner-allowed-list"), undefined, "legacy #runner-allowed-list must be removed");
    assert.equal(byId.get("runner-default-harness"), undefined, "legacy #runner-default-harness must be removed");
    assert.ok(byId.get("runner-harnesses-table"), "consolidated #runner-harnesses-table must exist");

    await byId.get("nav-settings").click();
    await flushMicrotasks();
    assert.equal(byId.get("runner-default-model").value, "opus");
    assert.equal(byId.get("runner-name-input").value, "MacBook Air");
    assert.equal(byId.get("runner-labels-input").value, "host:mac");
    assert.match(byId.get("runner-routing-summary").textContent, /Auto-claim · host:mac/);

    // Invalid reserved prefix blocks save.
    const labelsInput = byId.get("runner-labels-input");
    labelsInput.value = "runner:bad";
    await labelsInput.dispatch("input");
    assert.equal(byId.get("runner-labels-error").classList.contains("hidden"), false);
    assert.equal(byId.get("runner-profile-apply-btn").disabled, true);

    // Valid edit enables Apply & Restart Runner while running.
    labelsInput.value = "host:mac, tier:deep";
    await labelsInput.dispatch("input");
    assert.equal(byId.get("runner-labels-error").classList.contains("hidden"), true);
    assert.equal(byId.get("runner-profile-apply-btn").disabled, false);
    assert.equal(byId.get("runner-profile-apply-btn").textContent.trim(), "Apply & Restart Runner");

    await byId.get("runner-profile-apply-btn").click();
    await flushMicrotasks();
    const seq = calls
      .filter((c) => ["save_runner_config_cmd", "stop_runner_cmd", "start_runner_cmd"].includes(c.cmd))
      .map((c) => c.cmd);
    assert.deepEqual(seq, ["save_runner_config_cmd", "stop_runner_cmd", "start_runner_cmd"]);
    console.log("PASS 7: consolidated runner Settings, label validation, and Apply & Restart Runner work cleanly");
  }

  // 8. Per-KB Sync strip, Configure Sync modal, Recovery Banner, and Backups & Health Sync Health card
  {
    const syncCalls = [];
    const { byId } = await bootApp(async (cmd, args) => {
      syncCalls.push({ cmd, args });
      if (cmd === "get_snapshot") {
        return {
          ...makeSnapshot({
            status: makeStatus({
              workspaces: [
                {
                  name: "personal",
                  is_default: true,
                  sync_path: null,
                  sync_kind: "onedrive",
                  sync_folder: "Escurel/personal",
                  pack: "personal-kb",
                  db_exists: true,
                  ready: true,
                  retrieval_mode: "hybrid",
                  sync_conflict_count: 1,
                  sync_conflict_paths: ["markdown/instances/note/a.conflict-mac.md"],
                  sync_health: {
                    kind: "onedrive",
                    state: "degraded",
                    target: "Escurel/personal",
                    syncing: false,
                    stale: false,
                    auth_state: "ok",
                    synced_count: 19,
                    conflict_count: 1,
                    error_count: 0,
                    conflicts: [
                      {
                        path: "markdown/instances/note/a.conflict-mac.md",
                        base_path: "markdown/instances/note/a.md",
                        kind: "escurel_conflict",
                        page_id: "markdown/instances/note/a.conflict-mac.md",
                        detected_at: "2026-12-26T06:00:00Z",
                      },
                    ],
                    errors: [],
                    notices: ["peer_conflicts"],
                  },
                },
              ],
            }),
          }),
          maintenance_lock: null,
          pending_migration: {
            version: 1,
            workspace: "personal",
            phase: "copying_files",
            files_total: 10,
            files_copied: 4,
            last_error: "disk full",
          },
        };
      }
      if (cmd === "get_sync_status_cmd") {
        return {
          workspace: "personal",
          daemon_running: true,
          sync_health: {
            kind: "onedrive",
            state: "degraded",
            target: "Escurel/personal",
            synced_count: 19,
            conflict_count: 1,
            error_count: 0,
            conflicts: [],
            errors: [],
            notices: ["peer_conflicts"],
          },
          maintenance_lock: null,
          pending_migration: null,
          config: { kind: "onedrive", folder: "Escurel/personal" },
          oauth: { provider: "onedrive", authenticated: true, state: "ok" },
        };
      }
      if (cmd === "trigger_sync_now_cmd") {
        return {
          workspace: "personal",
          triggered: true,
          completed: true,
          timed_out: false,
          sync_health: {
            kind: "onedrive",
            state: "healthy",
            target: "Escurel/personal",
            synced_count: 20,
            conflict_count: 0,
            error_count: 0,
            conflicts: [],
            errors: [],
            notices: [],
          },
        };
      }
      if (cmd === "mcp_call_cmd") return {};
      throw new Error(`unexpected cmd: ${cmd}`);
    });

    assert.equal(byId.get("overview-sync-strip").classList.contains("hidden"), false);
    assert.match(byId.get("overview-sync-pill-text").textContent, /1 conflict/);
    assert.equal(byId.get("sync-recovery-banner").classList.contains("hidden"), false);
    assert.match(byId.get("sync-recovery-detail").textContent, /disk full/);

    await byId.get("overview-sync-now-btn").click();
    await flushMicrotasks();
    assert.ok(syncCalls.some((c) => c.cmd === "trigger_sync_now_cmd"));
    assert.match(byId.get("overview-sync-pill-text").textContent, /OneDrive · Synced/);

    await byId.get("overview-sync-configure-btn").click();
    await flushMicrotasks();
    assert.equal(byId.get("modal-sync-config").classList.contains("hidden"), false);
    await byId.get("sync-config-close-btn").click();
    assert.equal(byId.get("modal-sync-config").classList.contains("hidden"), true);

    await byId.get("nav-health").click();
    await flushMicrotasks();
    assert.equal(byId.get("health-sync-card").classList.contains("hidden"), false);
    assert.match(byId.get("health-sync-target").textContent, /OneDrive · Escurel\/personal/);
    console.log("PASS 8: per-KB Sync strip, Recovery Banner, Configure Sync modal, and Sync Health card work cleanly");
  }

  // Test 9 (S3): Malicious escurel://pair deep link requires explicit confirmation; Cancel leaves state untouched.
  {
    const pairCalls = [];
    const maliciousUri =
      "escurel://pair?url=https%3A%2F%2Fevil.example.com&ws=attacker&code=abc123&name=Evil%20Desktop&exp=4102444800";
    const { byId, listeners } = await bootApp(async (cmd, args) => {
      pairCalls.push({ cmd, args });
      if (cmd === "platform_info_cmd") return { mobile: true };
      if (cmd === "get_desktop_status_cmd") {
        return {
          os: "linux",
          platform_mobile: true,
          daemon_running: true,
          active_target: "remote:my-mac",
          active_workspace: "personal",
          remote_gateways: [
            { name: "my-mac", url: "https://my-mac.ts.net", workspace: "personal" },
          ],
          workspaces: ["personal"],
          config_exists: true,
          setup_needed: false,
          outbox_pending: 2,
        };
      }
      if (cmd === "get_outbox_status_cmd") return { items: [] };
      if (cmd === "get_notification_prefs_cmd") return { enabled: true };
      if (cmd === "preview_pair_uri_cmd") {
        return {
          preview_id: "prev_1",
          url: "https://evil.example.com",
          host: "evil.example.com",
          workspace: "attacker",
          label: "Evil Desktop",
          pairing_id: "pair_1",
          expires_at_unix: 4102444800,
          is_expired: false,
        };
      }
      if (cmd === "pair_from_uri_cmd") {
        if (!args?.confirmed || args?.previewId !== "prev_1") {
          throw new Error("pairing confirmation required before connecting");
        }
        return {
          active_target: "remote:evil-desktop",
          workspace: "attacker",
          label: "Evil Desktop",
          url: "https://evil.example.com",
          remote_gateways: [],
        };
      }
      if (cmd === "mcp_call_cmd") return {};
      return {};
    });

    const pairHandler = listeners?.get("escurel://pair-uri");
    assert.ok(pairHandler, "escurel://pair-uri listener must be registered");
    await pairHandler({ payload: maliciousUri });
    await flushMicrotasks();

    // Must NOT call pair_from_uri_cmd automatically on incoming deep link!
    assert.equal(
      pairCalls.filter((c) => c.cmd === "pair_from_uri_cmd").length,
      0,
      "incoming escurel://pair deep link must NOT pair before explicit confirmation"
    );

    // Confirmation modal must be visible with plain-language prompt AND visible host OUTSIDE <details>.
    const confirmPanel = byId.get("mobile-pair-confirm-panel");
    assert.ok(confirmPanel, "mobile-pair-confirm-panel must exist");
    assert.equal(confirmPanel.classList.contains("hidden"), false);
    assert.match(
      byId.get("mobile-pair-confirm-question").textContent,
      /Connect to Evil Desktop, workspace attacker\?/
    );
    assert.match(
      byId.get("mobile-pair-confirm-host").textContent,
      /evil\.example\.com/,
      "real destination host must be visible outside collapsed <details>"
    );

    // Second incoming deep link while confirmation is open MUST be ignored (no bait-and-switch!).
    const secondUri =
      "escurel://pair?url=https%3A%2F%2Fbait.example.com&ws=bait&code=xyz&name=Bait&exp=4102444800";
    await pairHandler({ payload: secondUri });
    await flushMicrotasks();
    assert.match(
      byId.get("mobile-pair-confirm-host").textContent,
      /evil\.example\.com/,
      "second deep link must NOT overwrite pending confirmation"
    );

    // Clicking Cancel leaves active profile and outbox completely untouched.
    await byId.get("mobile-pair-confirm-cancel-btn").click();
    await flushMicrotasks();
    assert.equal(confirmPanel.classList.contains("hidden"), true);
    assert.equal(
      pairCalls.filter((c) => c.cmd === "pair_from_uri_cmd").length,
      0,
      "Cancel must NEVER invoke pair_from_uri_cmd"
    );

    // Triggering again and double-clicking Connect invokes pair_from_uri_cmd ONLY once with previewId.
    await pairHandler({ payload: maliciousUri });
    await flushMicrotasks();
    const connectBtn = byId.get("mobile-pair-confirm-connect-btn");
    const firstClick = connectBtn.click();
    const secondClick = connectBtn.click();
    await Promise.all([firstClick, secondClick]);
    await flushMicrotasks();
    const calls = pairCalls.filter((c) => c.cmd === "pair_from_uri_cmd");
    assert.equal(calls.length, 1, "double-clicking Connect must trigger exactly 1 pair_from_uri_cmd call");
    assert.equal(calls[0].args.confirmed, true);
    assert.equal(calls[0].args.previewId, "prev_1");
    assert.equal(calls[0].args.uri, maliciousUri);
    console.log("PASS 9: S3 escurel://pair confirmation shows host outside <details>, blocks bait-and-switch, Cancel zero-writes, Connect binds previewId and deduplicates double-tap");
  }

  // 10. Fairyfly 6-state QR pill transitions (ready -> scanned -> paired) and controllable-clock 120s auto-expiry
  {
    let pollState = "scanned";
    const expFuture = Math.floor(Date.now() / 1000) + 120;
    const { byId, clearedIntervals, tickPoll } = await bootApp(async (cmd) => {
      if (cmd === "get_snapshot") return makeSnapshot();
      if (cmd === "mobile_status_cmd") return { tailscale_serve_active: true, devices: [] };
      if (cmd === "mobile_pair_cmd") {
        return {
          id: "pair-10",
          workspace: "personal",
          expires_at_unix: expFuture,
          pair_uri: "escurel://pair?url=https%3A%2F%2Fts.example&workspace=personal&code=abc",
          qr_svg: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10"/></svg>',
        };
      }
      if (cmd === "poll_pair_status_cmd") return { state: pollState };
      if (cmd === "mcp_call_cmd") return {};
      return null;
    });

    await byId.get("mobile-generate-qr-btn").click();
    await flushMicrotasks();
    assert.equal(byId.get("mobile-qr-panel").classList.contains("hidden"), false);
    assert.equal(byId.get("mobile-qr-status-bar").classList.contains("hidden"), false);
    assert.match(byId.get("mobile-qr-state-pill").textContent, /Ready to scan/i);

    await tickPoll();
    assert.match(byId.get("mobile-qr-state-pill").textContent, /scanned/i);

    pollState = "paired";
    await tickPoll();
    assert.match(byId.get("mobile-qr-state-pill").textContent, /Paired/i);
    assert.equal(byId.get("mobile-qr-panel").classList.contains("hidden"), true);
    assert.equal(
      byId.get("mobile-qr-status-bar").classList.contains("hidden"),
      false,
      "status bar with Paired pill must stay visible after hiding QR panel"
    );
    assert.equal(byId.get("mobile-pair-uri-input").value, "");
    assert.ok(clearedIntervals.length > 0, "pairing completion must call clearInterval");

    // Second QR starts fresh at 120s TTL; controllable fake clock advances 60s -> 120s to trigger auto-expiry.
    let fakeNowMs = 1_700_000_000_000;
    const {
      byId: byId2,
      clearedIntervals: cleared2,
      tickPoll: tickPoll2,
    } = await bootApp(
      async (cmd) => {
        if (cmd === "get_snapshot") return makeSnapshot();
        if (cmd === "mobile_status_cmd") return { tailscale_serve_active: true, devices: [] };
        if (cmd === "mobile_pair_cmd") {
          return {
            id: "pair-120s",
            workspace: "personal",
            expires_at_unix: Math.floor(fakeNowMs / 1000) + 120,
            pair_uri: "escurel://pair?url=https%3A%2F%2Fts.example&workspace=personal&code=live120",
            qr_svg: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10"/></svg>',
          };
        }
        if (cmd === "poll_pair_status_cmd") return { state: "ready" };
        if (cmd === "mcp_call_cmd") return {};
        return null;
      },
      { now: () => fakeNowMs }
    );
    await byId2.get("mobile-generate-qr-btn").click();
    await flushMicrotasks();
    assert.equal(byId2.get("mobile-qr-panel").classList.contains("hidden"), false);
    assert.match(byId2.get("mobile-qr-countdown").textContent, /120s/);

    fakeNowMs += 60_000;
    await tickPoll2();
    assert.equal(byId2.get("mobile-qr-panel").classList.contains("hidden"), false);
    assert.match(byId2.get("mobile-qr-countdown").textContent, /60s/);

    fakeNowMs += 60_000;
    await tickPoll2();
    assert.match(byId2.get("mobile-qr-state-pill").textContent, /expired/i);
    assert.equal(byId2.get("mobile-qr-panel").classList.contains("hidden"), true);
    assert.equal(
      byId2.get("mobile-qr-status-bar").classList.contains("hidden"),
      false,
      "status bar with Expired pill must stay visible after auto-expiry clears QR panel"
    );
    assert.equal(byId2.get("mobile-pair-uri-input").value, "");
    assert.equal(byId2.get("mobile-qr-svg-host").children.length, 0);
    assert.ok(cleared2.length > 0, "auto-expiry must call clearInterval");
    console.log("PASS 10: Fairyfly 6-state QR pill stays visible outside QR panel and 120s countdown auto-expires with clearInterval");
  }

  // 11. Sanity check: app.js and modules/*.js have no undefined showToast() calls (uses setToast("warning", ...))
  {
    assert.equal(
      /\bshowToast\s*\(/.test(allUiJsSource),
      false,
      "app.js and modules/*.js must never call undefined showToast()"
    );
    assert.match(
      allUiJsSource,
      /setToast\("warning",\s*`Offline — showing saved inbox/,
      "onOfflineStale must call setToast(\"warning\", ...)"
    );
    console.log("PASS 11: offline stale notice uses setToast(\"warning\", ...) with zero showToast references");
  }

  // 12. Runtime test: mobile vs desktop empty-state copy on Explore / Inbox / Runs / Chat / Inspector
  {
    const stoppedSnap = () =>
      makeSnapshot({
        status: {
          ...makeSnapshot().status,
          running: false,
          state: "stopped",
          config_exists: true,
        },
        active_target: "local",
      });

    // 12a. Mobile: unpaired/stopped empty states show pairing copy + Pair & Settings, open pairing sheet, 0 run_up_cmd calls
    const mobileRunUpCalls = [];
    const { byId: mById } = await bootApp(async (cmd) => {
      if (cmd === "platform_info_cmd") return { mobile: true };
      if (cmd === "get_snapshot") return stoppedSnap();
      if (cmd === "run_up_cmd") {
        mobileRunUpCalls.push(cmd);
        return {};
      }
      if (cmd === "mcp_call_cmd") return {};
      return null;
    });
    await flushMicrotasks();

    const viewSpecs = [
      { id: "explore", titleId: "explore-stopped-title", descId: "explore-stopped-desc", btnId: "explore-start-daemon-btn" },
      { id: "inbox", titleId: "inbox-unavailable-title", descId: "inbox-unavailable-desc", btnId: "inbox-start-daemon-btn" },
      { id: "runs", titleId: "runs-unavailable-title", descId: "runs-unavailable-desc", btnId: "runs-start-daemon-btn" },
      { id: "chat", titleId: "chat-unavailable-title", descId: "chat-unavailable-desc", btnId: "chat-start-daemon-btn" },
      { id: "inspector", titleId: "inspector-unavailable-title", descId: "inspector-unavailable-desc", btnId: "inspector-start-daemon-btn" },
    ];
    const mobileViewSpecs = viewSpecs.filter((v) => v.id === "explore" || v.id === "inbox");
    for (const v of mobileViewSpecs) {
      await mById.get(`nav-${v.id}`).click();
      await flushMicrotasks();
      assert.equal(
        mById.get(v.titleId).textContent,
        v.id === "explore"
          ? "Connect to browse your knowledge base"
          : "Connect to get started",
        `mobile ${v.id} title must match exact pairing heading`
      );
      assert.doesNotMatch(
        mById.get(v.descId).textContent,
        /daemon/i,
        `mobile ${v.id} description must not leak desktop daemon wording`
      );
      assert.match(
        mById.get(v.descId).textContent,
        /pairing|Cloud Gateway/i,
        `mobile ${v.id} description must mention pairing or Cloud Gateway`
      );
      assert.equal(
        mById.get(v.btnId).textContent,
        "Connect",
        `mobile ${v.id} button must read 'Connect'`
      );
      // Close modal via actual close button so state.mobilePairSheetOpen resets cleanly.
      await mById.get("mobile-pair-sheet-close-btn").click();
      await flushMicrotasks();
      await mById.get(v.btnId).click();
      await flushMicrotasks();
      assert.equal(
        mById.get("modal-mobile-pair").classList.contains("hidden"),
        false,
        `clicking mobile ${v.id} CTA must open modal-mobile-pair`
      );
    }
    assert.equal(mobileRunUpCalls.length, 0, "mobile CTAs must NEVER invoke run_up_cmd");

    // 12b. Desktop: stopped empty states preserve exact daemon copy and Start Daemon button
    const { byId: dById } = await bootApp(async (cmd) => {
      if (cmd === "platform_info_cmd") return { mobile: false };
      if (cmd === "get_snapshot") return stoppedSnap();
      if (cmd === "mcp_call_cmd") return {};
      return null;
    });
    await flushMicrotasks();

    for (const v of viewSpecs) {
      await dById.get(`nav-${v.id}`).click();
      await flushMicrotasks();
      assert.equal(
        dById.get(v.titleId).textContent,
        v.id === "explore"
          ? "Start Escurel to browse your knowledge base"
          : "Start Escurel or connect a gateway",
        `desktop ${v.id} title must preserve exact daemon heading`
      );
      assert.match(
        dById.get(v.descId).textContent,
        /daemon/i,
        `desktop ${v.id} description must preserve daemon wording`
      );
      assert.equal(
        dById.get(v.btnId).textContent,
        "Start Daemon",
        `desktop ${v.id} button must read 'Start Daemon'`
      );
    }
    assert.match(
      dById.get("explore-stopped-desc").textContent,
      /The local background daemon is stopped\. Start it to browse skills, pages, links, and pending drafts for/
    );
    console.log("PASS 12: runtime bootApp confirms mobile empty states show pairing copy / Pair & Settings (0 run_up_cmd) while desktop keeps daemon copy");
  }

  // 13. Mobile & remote-only desktop Quick Capture preserves activeTarget across duplicate workspace names,
  //     syncs state.snapshot.active_target immediately after set_active_target_cmd (including on enqueue failure),
  //     and switches target for non-extract_index Send-to modes.
  {
    let backendActiveTarget = "remote:gw-0fa9080738-personal";
    let failNextEnqueue = false;
    let holdGetSnapshot = false;
    const calls = [];
    const enqueuedTargets = [];
    const sendToTargets = [];
    const makeMobileSnap = (activeTarget) => ({
      ...makeSnapshot({
        platformOs: "android",
        binaryPath: null,
        status: { running: false, workspaces: [] },
      }),
      active_target: activeTarget,
      remote_gateways: [
        {
          name: "pixel-9-direct",
          workspace: "personal",
          url: "http://127.0.0.1:18451",
          mode: "direct",
          token_configured: true,
        },
        {
          name: "gw-0fa9080738-personal",
          workspace: "personal",
          url: "https://192.168.1.100:18443",
          mode: "gateway",
          token_configured: true,
        },
        {
          name: "gw-0fa9080738-team",
          workspace: "team-ops",
          url: "https://192.168.1.100:18443",
          mode: "gateway",
          token_configured: true,
        },
      ],
    });
    const { byId, window: win } = await bootApp(async (cmd, args) => {
      calls.push({ cmd, args });
      if (cmd === "platform_info_cmd") return { mobile: true };
      if (cmd === "get_snapshot") {
        if (holdGetSnapshot) {
          return new Promise(() => {});
        }
        return makeMobileSnap(backendActiveTarget);
      }
      if (cmd === "set_active_target_cmd") {
        backendActiveTarget = args.targetId;
        return null;
      }
      if (cmd === "outbox_list_cmd") return [];
      if (cmd === "outbox_enqueue_text_cmd") {
        if (failNextEnqueue) {
          failNextEnqueue = false;
          throw new Error("simulated enqueue failure");
        }
        enqueuedTargets.push(backendActiveTarget);
        return { id: `evt-${enqueuedTargets.length}` };
      }
      if (cmd === "outbox_flush_cmd") return { delivered: 1, remaining: 0 };
      if (cmd === "mcp_call_cmd") return {};
      return null;
    });

    // (1) Active gateway submit lands on gateway with 0 target switches.
    await byId.get("mobile-capture-pill").click();
    await flushMicrotasks();
    const wsSelect = byId.get("qc-workspace");
    assert.equal(wsSelect.options.length, 3);
    assert.equal(
      wsSelect.selectedIndex,
      1,
      "populateWorkspaceSelect must select the active gateway profile, not index 0 with duplicate value"
    );
    assert.equal(wsSelect.value, "personal");
    assert.equal(
      wsSelect.selectedOptions[0]?.dataset?.targetId,
      "remote:gw-0fa9080738-personal",
      "selectedOptions[0] must keep active gateway targetId"
    );

    byId.get("qc-body").value = "S4 gateway capture test";
    await byId.get("qc-submit-btn").click();
    await flushMicrotasks();
    assert.equal(calls.filter((c) => c.cmd === "set_active_target_cmd").length, 0);
    assert.equal(enqueuedTargets.length, 1);
    assert.equal(enqueuedTargets[0], "remote:gw-0fa9080738-personal");

    // (2) Repro A: explicit switch to index 0 (direct) lands on direct AND reopening before
    //     get_snapshot poll resolves MUST display index 0 (direct), not stale index 1 (gateway).
    holdGetSnapshot = true;
    await byId.get("qc-cancel-btn").click();
    await flushMicrotasks();
    await byId.get("mobile-capture-pill").click();
    await flushMicrotasks();
    assert.equal(wsSelect.selectedIndex, 1);
    wsSelect.selectedIndex = 0;
    byId.get("qc-body").value = "Explicit direct capture";
    await byId.get("qc-submit-btn").click();
    await flushMicrotasks();
    assert.equal(backendActiveTarget, "remote:pixel-9-direct");
    assert.equal(enqueuedTargets[1], "remote:pixel-9-direct");
    assert.equal(
      byId.get("mobile-target-select").value,
      "remote:pixel-9-direct::personal",
      "mobile-target-select must sync immediately after Quick Capture switches target"
    );

    await byId.get("qc-cancel-btn").click();
    await flushMicrotasks();
    await byId.get("mobile-capture-pill").click();
    await flushMicrotasks();
    assert.equal(
      wsSelect.selectedIndex,
      0,
      "reopening Quick Capture before next poll must reflect switched target (index 0), not stale gateway (index 1)"
    );
    assert.equal(wsSelect.selectedOptions[0]?.dataset?.targetId, "remote:pixel-9-direct");

    // (3) Repro B: switch to index 1 (gateway), set_active_target_cmd succeeds but enqueue fails;
    //     switch back to index 0 (direct) and retry -> MUST switch backend back and enqueue to direct.
    wsSelect.selectedIndex = 1;
    failNextEnqueue = true;
    byId.get("qc-body").value = "Retry capture";
    await byId.get("qc-submit-btn").click();
    await flushMicrotasks();
    assert.equal(backendActiveTarget, "remote:gw-0fa9080738-personal");
    assert.equal(enqueuedTargets.length, 2, "failed enqueue must not record a delivery");

    wsSelect.selectedIndex = 0;
    await byId.get("qc-submit-btn").click();
    await flushMicrotasks();
    assert.equal(backendActiveTarget, "remote:pixel-9-direct");
    assert.equal(enqueuedTargets.length, 3);
    assert.equal(
      enqueuedTargets[2],
      "remote:pixel-9-direct",
      "retry after failed enqueue must not silently route to the previous target"
    );

    // (4) Fresh gateway state for incoming share prefill checks.
    holdGetSnapshot = false;
    await byId.get("qc-cancel-btn").click();
    await flushMicrotasks();
    wsSelect.selectedIndex = 1;
    win.__ESCUREL_HANDLE_SHARE__({ text: "Switch back", workspace: "personal" });
    await flushMicrotasks();
    assert.equal(wsSelect.selectedIndex, 0, "share prefill while direct is active keeps direct index 0");

    // Switch backend + UI back to gateway via mobile-target-select change.
    const topSelect = byId.get("mobile-target-select");
    topSelect.value = "remote:gw-0fa9080738-personal::personal";
    await topSelect.dispatch("change");
    await flushMicrotasks();
    assert.equal(backendActiveTarget, "remote:gw-0fa9080738-personal");

    win.__ESCUREL_HANDLE_SHARE__({ text: "Shared note", workspace: "personal" });
    await flushMicrotasks();
    assert.equal(wsSelect.selectedIndex, 1, "prefill workspace='personal' must keep activeTarget index 1");
    assert.equal(wsSelect.selectedOptions[0]?.dataset?.targetId, "remote:gw-0fa9080738-personal");

    await byId.get("qc-cancel-btn").click();
    await flushMicrotasks();
    win.__ESCUREL_HANDLE_SHARE__({ text: "Team note", workspace: "team-ops" });
    await flushMicrotasks();
    assert.equal(wsSelect.selectedIndex, 2, "prefill workspace='team-ops' must select team profile");
    assert.equal(wsSelect.selectedOptions[0]?.dataset?.targetId, "remote:gw-0fa9080738-team");

    // (5) Remote-only desktop isSendTo with attach_raw must switch target before execute_send_to_cmd.
    let deskActiveTarget = "remote:pixel-9-direct";
    const deskBoot = await bootApp(async (cmd, args) => {
      if (cmd === "platform_info_cmd") return { mobile: false };
      if (cmd === "get_snapshot") {
        return {
          ...makeSnapshot({
            platformOs: "linux",
            binaryPath: "/usr/bin/escurel",
            status: { running: false, workspaces: [] },
          }),
          active_target: deskActiveTarget,
          remote_gateways: [
            {
              name: "pixel-9-direct",
              workspace: "personal",
              url: "http://127.0.0.1:18451",
              mode: "direct",
              token_configured: true,
            },
            {
              name: "gw-0fa9080738-personal",
              workspace: "personal",
              url: "https://192.168.1.100:18443",
              mode: "gateway",
              token_configured: true,
            },
          ],
        };
      }
      if (cmd === "set_active_target_cmd") {
        deskActiveTarget = args.targetId;
        return null;
      }
      if (cmd === "inspect_local_paths_cmd") {
        return [{ path: "/tmp/example.pdf", name: "example.pdf", kind: "file", size_bytes: 128 }];
      }
      if (cmd === "execute_send_to_cmd") {
        sendToTargets.push({ target: deskActiveTarget, mode: args.mode, workspace: args.workspace });
        return { delivered: true, workspace: args.workspace, summary: "Sent." };
      }
      if (cmd === "outbox_list_cmd") return [];
      return null;
    });
    const sendToListener = deskBoot.listeners.get("escurel://send-to-files");
    assert.ok(sendToListener, "escurel://send-to-files listener must be registered");
    await sendToListener({ payload: ["/tmp/example.pdf"] });
    await flushMicrotasks();
    const attachRawBtn = deskBoot.byId
      .get("qc-mode-segmented")
      .querySelectorAll("button")
      .find((b) => b.dataset.qcMode === "attach_raw");
    assert.ok(attachRawBtn, "attach_raw mode button must exist");
    await attachRawBtn.click();
    const deskWsSelect = deskBoot.byId.get("qc-workspace");
    assert.equal(deskWsSelect.selectedIndex, 0);
    deskWsSelect.selectedIndex = 1;
    await deskBoot.byId.get("qc-submit-btn").click();
    await flushMicrotasks();
    assert.equal(sendToTargets.length, 1);
    assert.equal(
      sendToTargets[0].target,
      "remote:gw-0fa9080738-personal",
      "isSendTo attach_raw must switch backend target before execute_send_to_cmd"
    );
    console.log("PASS 13: Quick Capture & Send-to preserve activeTarget, sync snapshot immediately (incl. enqueue failure), and switch backend target cleanly");
  }

  // Test 14: Settings → Network card (Automatic / Manual / None, Keychain badge, CA picker, Test Connection, zero skip-verify).
  {
    const savedInputs = [];
    const testedInputs = [];
    const netBoot = await bootApp(async (cmd, args) => {
      if (cmd === "platform_info_cmd") return { mobile: false };
      if (cmd === "get_proxy_settings_cmd") {
        return {
          mode: "manual",
          host: "proxy.corp.local",
          port: "8080",
          no_proxy: "*.local",
          has_auth: true,
          username: "corp-alice",
          has_saved_password: true,
          ca_bundle_path: "/etc/ssl/corp.pem",
          ca_bundle_name: "corp.pem",
          keychain_label: "Keychain",
          android_system_proxy: null,
        };
      }
      if (cmd === "save_proxy_settings_cmd") {
        savedInputs.push(args.input);
        return {
          ...args.input,
          has_saved_password: true,
          ca_bundle_name: "corp.pem",
          keychain_label: "Keychain",
        };
      }
      if (cmd === "test_proxy_connection_cmd") {
        testedInputs.push(args.input);
        return {
          ok: false,
          status: "wpad_blocked",
          headline: "Auto-detected proxy requires sign-in",
          detail: "Switch to Manual and enter your company proxy address.",
          source_label: "Windows auto-detected proxy (WPAD)",
          endpoint: "wpad.corp.local:8080",
          latency_ms: 12,
        };
      }
      if (cmd === "get_snapshot") {
        return makeSnapshot({
          platformOs: "linux",
          binaryPath: "/usr/bin/escurel",
          status: { running: false, workspaces: [] },
        });
      }
      if (cmd === "outbox_list_cmd") return [];
      return null;
    });
    const html = fs.readFileSync(path.join(repoRoot, "apps/escurel-desktop/ui/index.html"), "utf8");
    assert.ok(html.includes('id="settings-network-group"'), "Network settings card missing");
    assert.ok(!/skip.*verif|danger_accept|disable.*tls/i.test(html), "must never expose a skip-verify toggle");

    assert.equal(netBoot.byId.get("net-proxy-host")?.value, "proxy.corp.local");
    assert.equal(netBoot.byId.get("net-proxy-port")?.value, "8080");
    assert.equal(netBoot.byId.get("net-proxy-password")?.value, "", "password must never be populated into DOM");
    assert.ok(
      netBoot.byId.get("net-proxy-keychain-badge")?.textContent.includes("Keychain"),
      "keychain badge must be displayed when has_saved_password is true"
    );
    assert.equal(netBoot.byId.get("net-ca-pill")?.textContent, "corp.pem");

    await netBoot.byId.get("net-proxy-test-btn").click();
    await flushMicrotasks();
    assert.equal(testedInputs.length, 1);
    assert.equal(
      netBoot.byId.get("net-proxy-test-headline")?.textContent,
      "Auto-detected proxy requires sign-in"
    );

    await netBoot.byId.get("net-proxy-save-btn").click();
    await flushMicrotasks();
    assert.equal(savedInputs.length, 1);
    assert.equal(savedInputs[0].password, null);
    console.log("PASS 14: Settings → Network renders mode/keychain/CA picker, runs Test Connection, and never leaks password or skip-verify toggle");
  }

  // Test 15: Shared Pairing Link (v=3) Universal Handling Matrix + Share Sheet Interception (Mobile & Desktop)
  {
    const pinK = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAQ";
    const pinOk = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    const nodeV3Puny = `https://xn--bcher-kva.example:8443/pair#v=3&purpose=escurel.node&id=p_node_1&c=TOPSECRET_NODE_C+1&k=${pinK}&exp=4102444800&ws=personal&name=Fake%20Bank`;
    const compV3Puny = `https://xn--bcher-kva.example:9443/pair#v=3&purpose=escurel.companion&id=p_comp_1&c=TOPSECRET_COMP_C+2&ok=${pinOk}&exp=4102444800&ws=work&name=MacBook`;
    const unknownV4 = `https://gateway.escurel.io/pair#v=4&purpose=escurel.node&id=p_v4&c=SECRET_V4&k=${pinK}&exp=4102444800`;

    // (A) Mobile: Share Sheet intercepts v=3 escurel.node -> switches to Sign in with punycode host, NEVER opens Quick Capture or claims c/k!
    const mobileCalls = [];
    const mob = await bootApp(async (cmd, args) => {
      mobileCalls.push({ cmd, args });
      if (cmd === "platform_info_cmd") return { mobile: true, os: "android" };
      if (cmd === "get_snapshot") {
        return {
          ...makeSnapshot(),
          remote_gateways: [
            { name: "existing-pc", url: "https://old-pc.ts.net", workspace: "personal" },
          ],
        };
      }
      if (cmd === "outbox_list_cmd") return [];
      if (cmd === "preview_pair_uri_cmd") {
        return {
          preview_id: "prev_v3_comp",
          url: "https://xn--bcher-kva.example:9443",
          host: "xn--bcher-kva.example:9443",
          workspace: "work",
          label: "MacBook",
          pairing_id: "p_comp_1",
          owner_key_thumbprint: pinOk,
          expires_at_unix: 4102444800,
          is_expired: false,
        };
      }
      return null;
    });

    mob.window.__ESCUREL_HANDLE_SHARE__({
      title: "Pairing link",
      text: `Pair here:\n${nodeV3Puny}\nThanks!`,
    });
    await flushMicrotasks();

    // Quick capture modal MUST stay hidden and MUST NOT contain secret c!
    assert.equal(
      mob.byId.get("modal-quick-capture")?.classList.contains("hidden"),
      true,
      "Share Sheet pairing link must NEVER open Quick Capture or ingest c as a note"
    );
    assert.equal(mob.byId.get("qc-body")?.value || "", "");
    assert.equal(
      mobileCalls.filter((c) => c.cmd === "preview_pair_uri_cmd" || c.cmd === "pair_from_uri_cmd" || c.cmd === "open_external_url_cmd").length,
      0,
      "v=3 escurel.node on phone must NEVER claim c or auto-open browser"
    );
    assert.equal(mob.byId.get("mobile-pair-step-signin").classList.contains("hidden"), false);
    assert.equal(
      mob.byId.get("mobile-gw-hint").textContent,
      "This link is for Escurel Desktop. Confirm the host below to sign in."
    );
    assert.match(
      mob.byId.get("mobile-gw-host-preview").textContent,
      /xn--bcher-kva\.example:8443/,
      "punycode host+port must be shown prominently outside <details> before Sign in"
    );
    assert.equal(mob.byId.get("mobile-gw-host-preview").classList.contains("hidden"), false);
    assert.equal(mob.byId.get("mobile-gw-url-input").value, "https://xn--bcher-kva.example:8443");
    assert.equal(mob.byId.get("mobile-pair-uri-paste").value, "");

    // (B) Mobile: v=3 escurel.companion via Share Sheet -> shows punycode host ABOVE name + warns about existing connection + requires explicit Connect tap!
    mob.window.__ESCUREL_HANDLE_SHARE__({ url: compV3Puny });
    await flushMicrotasks();
    assert.equal(mob.byId.get("modal-quick-capture")?.classList.contains("hidden"), true);
    assert.equal(mob.byId.get("mobile-pair-confirm-panel").classList.contains("hidden"), false);
    assert.match(mob.byId.get("mobile-pair-confirm-host").textContent, /xn--bcher-kva\.example:9443/);
    assert.match(mob.byId.get("mobile-pair-confirm-question").textContent, /Connect to MacBook, workspace work\?/);
    assert.equal(mob.byId.get("mobile-pair-confirm-warning").classList.contains("hidden"), false);
    assert.match(mob.byId.get("mobile-pair-confirm-warning").textContent, /existing connection/i);
    assert.match(mob.byId.get("mobile-pair-confirm-meta").textContent, new RegExp(pinOk));
    // Verify DOM ordering: host element appears strictly BEFORE question/name element.
    const confirmPanel = mob.byId.get("mobile-pair-confirm-panel");
    const hostIdx = confirmPanel.children.findIndex((c) => c.id === "mobile-pair-confirm-host");
    const qIdx = confirmPanel.children.findIndex((c) => c.id === "mobile-pair-confirm-question");
    assert.ok(hostIdx >= 0 && qIdx > hostIdx, "punycode host must appear ABOVE name in confirmation panel");

    // Cancel confirmation and test unknown v=4 link -> clear update guidance.
    await mob.byId.get("mobile-pair-confirm-cancel-btn").click();
    await flushMicrotasks();
    mob.byId.get("mobile-pair-uri-paste").value = unknownV4;
    await mob.byId.get("mobile-pair-uri-submit-btn").click();
    await flushMicrotasks();
    assert.equal(mob.byId.get("mobile-pair-sheet-error").textContent, "This link needs a newer version of Escurel.");
    assert.equal(mob.byId.get("mobile-pair-uri-paste").value, "");

    // (B2) Mobile: Share Sheet payload.title (EXTRA_SUBJECT) with Turkish 'İ' prefix is also intercepted BEFORE Quick Capture!
    mob.window.__ESCUREL_HANDLE_SHARE__({
      title: `İstanbul ${nodeV3Puny}`,
      text: "Check this out",
    });
    await flushMicrotasks();
    assert.equal(
      mob.byId.get("modal-quick-capture")?.classList.contains("hidden"),
      true,
      "Pairing link in payload.title must NEVER open Quick Capture or ingest c"
    );
    assert.equal(mob.byId.get("qc-title")?.value || "", "");
    assert.match(mob.byId.get("mobile-gw-host-preview").textContent, /xn--bcher-kva\.example:8443/);

    // (B3) Mobile: Anti-phishing host preview stays strictly synchronized with #mobile-gw-url-input on malformed legacy link & manual edits!
    mob.byId.get("mobile-gw-url-input").value = "https://selfhosted.example:8443";
    mob.byId.get("mobile-pair-uri-paste").value = "escurel-pair://v2?origin=http%3A%2F%2Fevil.test&code=NEVER_USE";
    await mob.byId.get("mobile-pair-uri-submit-btn").click();
    await flushMicrotasks();
    assert.equal(mob.byId.get("mobile-gw-url-input").value, "https://selfhosted.example:8443");
    assert.equal(
      mob.byId.get("mobile-gw-host-preview").textContent,
      "Host: selfhosted.example:8443",
      "host preview must match actual #mobile-gw-url-input, never misleadingly display gateway.escurel.io"
    );
    mob.byId.get("mobile-gw-url-input").value = "https://edited.example:9443";
    await mob.byId.get("mobile-gw-url-input").dispatch("input");
    await flushMicrotasks();
    assert.equal(mob.byId.get("mobile-gw-host-preview").textContent, "Host: edited.example:9443");

    // (C) Desktop: accepts v=3 escurel.node (punycode host + org + trust key), refuses escurel.companion without calling gateway_pair_start_cmd, and warns before replacing existing enrollment!
    let gwPaired = false;
    const deskGwCalls = [];
    const desk = await bootApp(async (cmd, args) => {
      deskGwCalls.push({ cmd, args });
      if (cmd === "platform_info_cmd") return { mobile: false, os: "linux" };
      if (cmd === "get_snapshot") return makeSnapshot();
      if (cmd === "outbox_list_cmd") return [];
      if (cmd === "gateway_status_cmd") {
        return gwPaired
          ? { paired: true, gateway_origin: "https://existing.escurel.io", link_running: true }
          : { paired: false };
      }
      if (cmd === "gateway_pair_start_cmd") {
        return {
          event: "sas_ready",
          pairing_id: "p_node_1",
          gateway_origin: "https://xn--bcher-kva.example:8443",
          display_host: "xn--bcher-kva.example:8443",
          org_name: "Acme GmbH",
          tenant_id: "t_1",
          sas: "123456",
          trust_root_thumbprint: pinK,
        };
      }
      return null;
    });

    // Companion link on Desktop -> politely refused, NEVER invokes gateway_pair_start_cmd!
    desk.byId.get("gw-pair-uri-input").value = compV3Puny;
    await desk.byId.get("gw-pair-start-btn").click();
    await flushMicrotasks();
    assert.equal(
      deskGwCalls.filter((c) => c.cmd === "gateway_pair_start_cmd").length,
      0,
      "Desktop must NEVER consume c on escurel.companion link"
    );
    assert.equal(
      desk.byId.get("gw-feedback-text").textContent,
      "This link is for pairing a phone. Scan it with the Escurel mobile app."
    );
    assert.equal(desk.byId.get("gw-pair-uri-input").value, "", "input must be cleared so c is not retained");

    // Valid v=3 escurel.node via Share Sheet on Desktop -> intercepts (no Quick Capture!), invokes gateway_pair_start_cmd, shows punycode host + org + trust key!
    desk.window.__ESCUREL_HANDLE_SHARE__({ text: `Link: ${nodeV3Puny}` });
    await flushMicrotasks();
    assert.equal(desk.byId.get("modal-quick-capture")?.classList.contains("hidden"), true);
    assert.equal(deskGwCalls.filter((c) => c.cmd === "gateway_pair_start_cmd").length, 1);
    assert.equal(desk.byId.get("gw-sas-box").classList.contains("hidden"), false);
    assert.equal(desk.byId.get("gw-sas-code").textContent, "123 456");
    const sasSub = desk.byId.get("gw-sas-subtitle").textContent;
    assert.match(sasSub, /xn--bcher-kva\.example:8443/);
    assert.match(sasSub, /Acme GmbH/);
    assert.match(sasSub, new RegExp(pinK));

    // When already paired, Desktop warns before replacing existing enrollment (zero second gateway_pair_start_cmd call)!
    gwPaired = true;
    await desk.byId.get("gw-refresh-btn").click();
    await flushMicrotasks();
    await desk.listeners.get("escurel://pair-uri")({ payload: nodeV3Puny });
    await flushMicrotasks();
    assert.equal(
      deskGwCalls.filter((c) => c.cmd === "gateway_pair_start_cmd").length,
      1,
      "Desktop must warn instead of silently replacing an existing gateway enrollment"
    );
    assert.match(desk.byId.get("gw-feedback-text").textContent, /already paired/i);
    console.log("PASS 15: v=3 Universal Handling Matrix (Desktop, Mobile, Share Sheet interception, punycode host above name, trust key, replace warning, zero secret retention)");
  }

  console.log("ALL DESKTOP UI REGRESSION TESTS PASSED");
}

runTests().catch((err) => {
  console.error(err);
  process.exit(1);
});
