// Pure constants, safe DOM/SVG builders, formatting, error humanization,
// theme preference management, and Shadow-DOM-aware keyboard guards.
// Zero module imports (DAG Layer 0) and zero innerHTML/eval usage.

export const SVG_NS = "http://www.w3.org/2000/svg";
export const TRAY_HINT_STORAGE_KEY = "escurel_tray_hint_shown";
export const DEV_INSPECTOR_STORAGE_KEY = "escurel_dev_inspector";
export const THEME_STORAGE_KEY = "escurel_theme";
export const POLL_INTERVAL_MS = 10000;
export const POLL_INTERVAL_CONNECTED_MS = 60000;
export const PUSH_DEBOUNCE_MS = 250;
export const MAX_ACTIVITY_ITEMS = 15;

export const VIEW_META = {
  overview: { title: "Overview", subtitle: null },
  explore: { title: "Explore", subtitle: null },
  inbox: { title: "Inbox & Events", subtitle: null },
  skills: { title: "Skills", subtitle: null },
  runs: { title: "Runs & Harnesses", subtitle: null },
  chat: { title: "Chat", subtitle: null },
  inspector: { title: "Inspector", subtitle: null },
  ingest: { title: "Ingest", subtitle: "Add documents and folders to your knowledge base" },
  clients: { title: "AI Clients", subtitle: "One-click MCP setup for local assistants" },
  search: { title: "Search & Models", subtitle: "Choose offline keyword or hybrid semantic search" },
  health: { title: "Backups & Health", subtitle: "Diagnostics, recovery archives, and conflict checks" },
  settings: { title: "Settings", subtitle: "Startup, local runner, storage paths, updates, and maintenance" },
  runtime: { title: "Runtime Details", subtitle: "Running processes, storage, MCP tools, and structured logs" },
};

export const MOBILE_ALLOWED_VIEWS = new Set(["inbox", "explore", "skills"]);
export const MOBILE_REMOVED_VIEW_IDS = Object.keys(VIEW_META).filter(
  (id) => !MOBILE_ALLOWED_VIEWS.has(id)
);
export const ASSISTANT_NOT_RUNNING_MSG =
  "The assistant isn't running on your computer. Start it on your computer to continue.";

export const KNOWN_HARNESSES = ["claude", "codex", "gemini", "agy", "pi", "echo"];
/** Harnesses the runner accepts as its default; any other default makes it exit. */
export const DEFAULT_HARNESSES = ["claude", "codex", "gemini", "agy", "echo"];
export const RUNNER_MODEL_PRESETS = Object.freeze({
  claude: ["sonnet", "opus", "haiku"],
  codex: ["gpt-5.4", "gpt-5.4-mini", "o3"],
  gemini: ["gemini-2.5-pro", "gemini-2.5-flash", "gemini-3-flash-preview"],
  agy: ["gemini-2.5-pro", "gemini-2.5-flash", "claude-sonnet-4-6"],
  echo: [],
});
export const THINKING_SUPPORTED_HARNESSES = new Set([
  "claude",
  "codex",
  "agy",
  "gemini",
  "gemini-vertex",
  "alibaba",
  "hetzner",
  "openai-compatible",
]);
export const RUNNER_THINKING_LEVELS = new Set(["", "low", "medium", "high", "max"]);
export const MAX_RUNNER_LABEL_LEN = 64;
export const MAX_RUNNER_MODEL_LEN = 128;
export const NO_RUN_YET = "Waiting for a runner to pick up this event.";

export const PACK_LABELS = Object.freeze({
  "personal-kb": "Personal Knowledge Base",
  "project-memory": "Project Memory",
});

export const FULLBLEED_VIEWS = new Set(["explore", "inbox", "runs", "chat", "inspector", "runtime"]);

export const VIEW_SHORTCUTS = ["overview", "explore", "inbox", "runs", "ingest", "clients", "search", "health"];
export const SIDEBAR_COLLAPSED_STORAGE_KEY = "escurel.sidebar.collapsed";

export const CLIENTS = [
  {
    id: "claude-desktop",
    name: "Claude Desktop",
    desc: "Updates claude_desktop_config.json",
  },
  {
    id: "claude-code",
    name: "Claude Code",
    desc: "Registers user-scoped MCP server",
  },
  {
    id: "antigravity-desktop",
    name: "Antigravity Desktop",
    desc: "Updates ~/.gemini/config/mcp_config.json",
  },
  {
    id: "agy-cli",
    name: "AGY CLI",
    desc: "Registers agy MCP server & escurel-kb skill",
  },
  {
    id: "chatgpt-desktop",
    name: "ChatGPT Desktop",
    desc: "Wires OpenAI local config.toml & STDIO snippet",
  },
  {
    id: "codex",
    name: "Codex",
    desc: "Wires Codex CLI MCP configuration",
  },
  {
    id: "vscode",
    name: "VS Code",
    desc: "Installs extension and MCP settings",
  },
];

export const PROVIDER_MODEL_PLACEHOLDERS = {
  gemini: "gemini-embedding-001 (default)",
  openai: "text-embedding-3-small (default)",
  openrouter: "openai/text-embedding-3-small (default)",
};

export const PROVIDER_LABELS = {
  local: "Local",
  local_folder: "Local",
  onedrive: "OneDrive",
  google_drive: "Google Drive",
  gdrive: "Google Drive",
  icloud: "iCloud",
  dropbox: "Dropbox",
  obsidian: "Obsidian",
};

export const DOCTOR_CHECK_TITLES = {
  config: "Knowledge Base Configuration",
  listen: "Loopback Listener",
  local_token: "Local Access Token",
  token: "Local Access Token",
  server_binary: "CLI & Server Binary",
  binary: "CLI & Server Binary",
  server_status: "Background Daemon",
  daemon: "Background Daemon",
};

export const ALLOWED_QR_TAGS = new Set([
  "svg",
  "rect",
  "path",
  "circle",
  "ellipse",
  "line",
  "polyline",
  "polygon",
  "g",
  "title",
  "desc",
]);

export const ALLOWED_QR_ATTRS = new Set([
  "xmlns",
  "viewbox",
  "width",
  "height",
  "fill",
  "stroke",
  "stroke-width",
  "stroke-linecap",
  "stroke-linejoin",
  "d",
  "x",
  "y",
  "rx",
  "ry",
  "cx",
  "cy",
  "r",
  "x1",
  "y1",
  "x2",
  "y2",
  "points",
  "shape-rendering",
  "role",
  "aria-label",
]);

export const $ = (id) => document.getElementById(id);

// =========================================================
// Safe DOM & SVG Builders (zero innerHTML usage)
// =========================================================
export function el(tag, attrs, children) {
  const node = document.createElement(tag);
  if (attrs) {
    for (const [key, value] of Object.entries(attrs)) {
      if (value == null || value === false) continue;
      if (key === "class") {
        node.className = value;
      } else if (key === "text") {
        node.textContent = String(value);
      } else if (key === "disabled" || key === "checked" || key === "selected") {
        node[key] = Boolean(value);
      } else if (key.startsWith("on") && typeof value === "function") {
        node.addEventListener(key.slice(2).toLowerCase(), value);
      } else {
        node.setAttribute(key, value === true ? "" : String(value));
      }
    }
  }
  if (Array.isArray(children)) {
    for (const child of children) {
      if (child == null || child === false) continue;
      if (typeof child === "string" || typeof child === "number") {
        node.appendChild(document.createTextNode(String(child)));
      } else {
        node.appendChild(child);
      }
    }
  }
  return node;
}

export function svgEl(tag, attrs, children) {
  const node = document.createElementNS(SVG_NS, tag);
  if (attrs) {
    for (const [k, v] of Object.entries(attrs)) {
      if (v != null) node.setAttribute(k, String(v));
    }
  }
  if (Array.isArray(children)) {
    for (const child of children) {
      if (child) node.appendChild(child);
    }
  }
  return node;
}

export function makeIcon(kind, size = 14) {
  const base = {
    width: size,
    height: size,
    viewBox: "0 0 24 24",
    fill: "none",
    stroke: "currentColor",
    "stroke-width": 2,
    "stroke-linecap": "round",
    "stroke-linejoin": "round",
    "aria-hidden": "true",
  };
  if (kind === "check") {
    return svgEl("svg", base, [svgEl("path", { d: "m5 12 5 5L20 7" })]);
  }
  if (kind === "alert") {
    return svgEl("svg", base, [
      svgEl("path", { d: "M12 8v5" }),
      svgEl("path", { d: "M12 17h.01" }),
    ]);
  }
  if (kind === "x") {
    return svgEl("svg", base, [
      svgEl("path", { d: "M18 6 6 18" }),
      svgEl("path", { d: "m6 6 12 12" }),
    ]);
  }
  if (kind === "copy") {
    return svgEl("svg", { ...base, "stroke-width": 1.75 }, [
      svgEl("rect", { x: 9, y: 9, width: 13, height: 13, rx: 2 }),
      svgEl("path", { d: "M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" }),
    ]);
  }
  return svgEl("svg", base, []);
}

export function makeClientMark(clientId, size = 18) {
  const base = {
    width: size,
    height: size,
    viewBox: "0 0 24 24",
    fill: "none",
    stroke: "currentColor",
    "stroke-width": 1.75,
    "stroke-linecap": "round",
    "stroke-linejoin": "round",
    "aria-hidden": "true",
  };
  if (clientId === "claude-desktop") {
    return svgEl("svg", base, [
      svgEl("rect", { x: 3, y: 4, width: 18, height: 13, rx: 2 }),
      svgEl("path", { d: "M8 21h8" }),
      svgEl("path", { d: "M12 17v4" }),
      svgEl("path", { d: "m12 8 1 2.5L15.5 11 13 12l-1 2.5L11 12l-2.5-1L11 10.5z" }),
    ]);
  }
  if (clientId === "claude-code") {
    return svgEl("svg", base, [
      svgEl("rect", { x: 3, y: 4, width: 18, height: 16, rx: 2.5 }),
      svgEl("path", { d: "m8 10 3 2.5L8 15" }),
      svgEl("path", { d: "M13.5 15H16.5" }),
    ]);
  }
  if (clientId === "antigravity-desktop") {
    return svgEl("svg", base, [
      svgEl("circle", { cx: 12, cy: 12, r: 8.5 }),
      svgEl("path", { d: "m12 6.5 3.5 8-3.5-2-3.5 2z" }),
    ]);
  }
  if (clientId === "agy-cli") {
    return svgEl("svg", base, [
      svgEl("rect", { x: 3, y: 4, width: 18, height: 16, rx: 2.5 }),
      svgEl("path", { d: "m7.5 14 2.5-5.5 2.5 5.5" }),
      svgEl("path", { d: "M8.3 12.4h3.4" }),
      svgEl("path", { d: "M14.5 14.5h3" }),
    ]);
  }
  if (clientId === "chatgpt-desktop") {
    return svgEl("svg", base, [
      svgEl("circle", { cx: 12, cy: 12, r: 8.5 }),
      svgEl("path", { d: "M12 7.5a3 3 0 0 1 2.6 4.5" }),
      svgEl("path", { d: "M15.9 14.2a3 3 0 0 1-5.2 0" }),
      svgEl("path", { d: "M8.1 14.2a3 3 0 0 1 2.6-4.5" }),
    ]);
  }
  if (clientId === "codex") {
    return svgEl("svg", base, [
      svgEl("path", { d: "M12 3 20 7.5v9L12 21 4 16.5v-9z" }),
      svgEl("path", { d: "m9.5 10-2 2 2 2" }),
      svgEl("path", { d: "m14.5 10 2 2-2 2" }),
    ]);
  }
  return svgEl("svg", base, [
    svgEl("path", { d: "m16.5 3.5-9.5 8.5 9.5 8.5 4-2V5.5z" }),
    svgEl("path", { d: "M3.5 8.5 10 12l-6.5 3.5" }),
  ]);
}

/** A path whose folder part may shorten while the file name always stays readable. */
export function pathValue(path) {
  const text = String(path || "");
  const cut = Math.max(text.lastIndexOf("/"), text.lastIndexOf("\\")) + 1;
  return el("span", { class: "path-value", title: text }, [
    el("span", { class: "path-dir", text: text.slice(0, cut) }),
    el("span", { class: "path-base", text: text.slice(cut) }),
  ]);
}

export function sanitizeQrSvg(rawSvg) {
  if (typeof rawSvg !== "string" || !rawSvg.trim()) return null;
  try {
    const parser = new DOMParser();
    const doc = parser.parseFromString(rawSvg, "image/svg+xml");
    const root = doc.documentElement;
    if (!root || root.localName.toLowerCase() !== "svg") return null;
    if (doc.querySelector("parsererror")) return null;

    const cleanNode = (node) => {
      if (node.nodeType === Node.TEXT_NODE) {
        return document.createTextNode(node.textContent || "");
      }
      if (node.nodeType !== Node.ELEMENT_NODE) return null;
      const tag = node.localName.toLowerCase();
      if (!ALLOWED_QR_TAGS.has(tag)) return null;
      const out = document.createElementNS(SVG_NS, tag);
      for (const attr of Array.from(node.attributes)) {
        const name = attr.name.toLowerCase();
        if (name.startsWith("on") || !ALLOWED_QR_ATTRS.has(name)) continue;
        out.setAttribute(attr.name, attr.value);
      }
      for (const child of Array.from(node.childNodes)) {
        const cleaned = cleanNode(child);
        if (cleaned) out.appendChild(cleaned);
      }
      return out;
    };
    return cleanNode(root);
  } catch {
    return null;
  }
}

export function setButtonLoading(btn, isLoading, loadingText, idleText) {
  if (!btn) return;
  btn.classList.toggle("is-loading", Boolean(isLoading));
  if (isLoading) {
    if (typeof btn.setAttribute === "function") btn.setAttribute("aria-busy", "true");
    if (typeof loadingText === "string") btn.textContent = loadingText;
  } else {
    if (typeof btn.removeAttribute === "function") btn.removeAttribute("aria-busy");
    if (typeof idleText === "string") btn.textContent = idleText;
  }
}

// =========================================================
// Error Sanitization, Humanization & Formatting Helpers
// =========================================================
export function formatPackLabel(slug) {
  const key = String(slug || "").trim();
  return PACK_LABELS[key] || key;
}

export function getStarterPrompts(wsName) {
  const label = wsName || "my knowledge base";
  return [
    `Save a decision note in ${label} about our next milestone.`,
    `Search ${label} for recent notes and open questions.`,
    `Ingest this PDF into ${label} and summarize the key findings.`,
  ];
}

export function stripAnsi(text) {
  // eslint-disable-next-line no-control-regex
  return String(text ?? "").replace(/\u001b(?:\[[0-?]*[ -/]*[@-~]|\][^\u0007\u001b]*(?:\u0007|\u001b\\)?|.)/g, "");
}

/** Text of a rejected command: a string, an Error, or `{ message, code }`. */
export function errorText(err) {
  return stripAnsi(typeof err?.message === "string" ? err.message : err);
}

export function sanitizeToastText(raw, maxLen = 280) {
  const cleaned = stripAnsi(String(raw ?? ""))
    .replace(/\s+/g, " ")
    .trim();
  if (!cleaned) return "";
  if (cleaned.startsWith("{") && cleaned.endsWith("}")) {
    try {
      const parsed = JSON.parse(cleaned);
      if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
        const picked = parsed.error || parsed.message || parsed.summary;
        if (typeof picked === "string" && picked.trim()) {
          return sanitizeToastText(picked, maxLen);
        }
      }
    } catch {
      // Keep cleaned text if not valid JSON.
    }
  }
  return cleaned.length > maxLen ? `${cleaned.slice(0, maxLen - 1)}…` : cleaned;
}

/** Plain-English humanizer for transport, TLS, auth, proxy, and OS errors shown in the UI. */
export function humanizeDesktopError(err, fallback = "Something went wrong. Please try again.") {
  const raw = sanitizeToastText(errorText(err), 280);
  if (!raw) return fallback;
  const stripped = raw
    .replace(/^(?:Error|TypeError|RangeError|RuntimeError):\s*/i, "")
    .replace(/^reqwest::Error(?:\s*\([^)]*\))?:\s*/i, "")
    .replace(/^error sending request for url\s*\([^)]*\):\s*/i, "")
    .trim();
  const lower = stripped.toLowerCase();
  if (/econnrefused|connection refused/.test(lower)) {
    return "Could not connect to the server. Check the address and verify the service is running.";
  }
  if (/dns error|failed to lookup address|enotfound|name or service not known|no such host/.test(lower)) {
    return "Could not find that server address. Check your internet connection and the address spelling.";
  }
  if (/timed out|etimedout|timeout/.test(lower)) {
    return "The connection timed out. Check your internet or proxy settings and try again.";
  }
  if (/certificate|tls|ssl|x509|self[- ]signed|unknown issuer|pkcs/.test(lower)) {
    return "Secure connection could not be verified. If your network inspects HTTPS traffic, add its root certificate in Network settings.";
  }
  if (/\b401\b|unauthorized|invalid[_ ]token|expired[_ ]token/.test(lower)) {
    return "Sign-in expired or credentials were rejected. Please sign in again.";
  }
  if (/\b403\b|forbidden/.test(lower)) {
    return "Access was denied by the server. Check your account permissions.";
  }
  if (/\b407\b|proxy authentication/.test(lower)) {
    return "Your proxy requires a username and password. Enable sign-in in Network settings and try again.";
  }
  if (/\b503\b|node_offline/.test(lower)) {
    return "Your computer is not reachable right now. It will reconnect automatically when online.";
  }
  if (/\b502\b|\b504\b|bad gateway|gateway timeout/.test(lower)) {
    return "The gateway could not reach your computer right now. Try again in a moment.";
  }
  if (/no such file|enoent|not found on disk/.test(lower)) {
    return "The selected file could not be found.";
  }
  if (/permission denied|eacces|eperm/.test(lower)) {
    return "Permission was denied while accessing that file or setting.";
  }
  if (/revocation_seq|hpke|tofu|ciphertext/.test(lower)) {
    return "Pairing security check failed. Try unpairing and pairing again.";
  }
  return stripped || fallback;
}

/** Plain-English humanizer for mobile & desktop OAuth sign-in errors. */
export function humanizeOAuthError(err) {
  const raw = sanitizeToastText(errorText(err), 280);
  if (!raw) return "Sign-in failed. Please try again.";
  const lower = raw.toLowerCase();
  if (/access_denied|cancelled|canceled|user_cancelled/.test(lower)) {
    return "Sign-in was cancelled. Tap Sign in to try again.";
  }
  if (/timed out waiting for oauth|timeout/.test(lower)) {
    return "Sign-in timed out. Tap Sign in to try again.";
  }
  if (/state mismatch|csrf/.test(lower)) {
    return "Sign-in could not be verified. Please try again.";
  }
  if (/registration rejected|invalid_client/.test(lower)) {
    return "Could not start sign-in with this gateway. Check the gateway address and try again.";
  }
  if (/token exchange|invalid_grant|missing authorization code/.test(lower)) {
    return "Sign-in expired before completing. Tap Sign in to try again.";
  }
  return humanizeDesktopError(raw, "Sign-in failed. Please try again.");
}

export function formatRetrievalMode(mode) {
  if (mode === "hybrid") return "Hybrid semantic";
  if (mode === "fts_only") return "Offline keyword";
  return "Offline keyword";
}

export function revealButtonLabel(os) {
  if (os === "windows") return "Show in Explorer";
  if (os === "linux") return "Show in Files";
  return "Reveal in Finder";
}

export function osExamplePath(platformOs) {
  if (platformOs === "windows") return "C:\\Users\\you\\Escurel\\personal";
  if (platformOs === "macos") return "/Users/you/Escurel/personal";
  return "/home/you/Escurel/personal";
}

export function joinLocalPath(base, ...segments) {
  const raw = String(base || "");
  const sep = raw.includes("\\") || /^[A-Za-z]:/.test(raw) ? "\\" : "/";
  const trimmed = raw.replace(/[\\/]+$/, "");
  const cleanSegs = segments
    .map((s) => String(s || "").replace(/^[\\/]+|[\\/]+$/g, ""))
    .filter(Boolean);
  if (!trimmed) return cleanSegs.join(sep);
  return [trimmed, ...cleanSegs].join(sep);
}

export function basenameOf(path) {
  if (!path) return "";
  const parts = String(path).replace(/[\\/]+$/, "").split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

export function formatSyncBadge(ws) {
  if (!ws) return "Local";
  const kind = String(ws.sync_kind || "").toLowerCase();
  if (kind && kind !== "local_folder" && PROVIDER_LABELS[kind]) {
    return PROVIDER_LABELS[kind];
  }
  const p = String(ws.sync_path || ws.sync_health?.target || "").toLowerCase();
  if (p.includes("onedrive")) return "OneDrive";
  if (p.includes("google drive") || p.includes("googledrive") || p.includes("my drive")) {
    return "Google Drive";
  }
  if (p.includes("icloud") || p.includes("mobile documents")) return "iCloud";
  if (p.includes("dropbox")) return "Dropbox";
  if (p.includes("obsidian")) return "Obsidian";
  if (kind === "local_folder") return "Folder";
  return "Local";
}

export function isAbsolutePath(p) {
  return (
    p.startsWith("/") ||
    p.startsWith("~/") ||
    p.startsWith("~\\") ||
    /^[A-Za-z]:[\\/]/.test(p)
  );
}

export function formatBytes(bytes) {
  const n = Number(bytes) || 0;
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  if (n < 1024 * 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(2)} MB`;
  return `${(n / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

export function formatCheckTitle(name) {
  if (!name) return "Check";
  if (DOCTOR_CHECK_TITLES[name]) return DOCTOR_CHECK_TITLES[name];
  if (name.startsWith("workspace:")) {
    return `Knowledge Base: ${name.slice("workspace:".length)}`;
  }
  return name.replace(/[_-]+/g, " ").replace(/\b\w/g, (ch) => ch.toUpperCase());
}

export function summarizeCheckDetail(check) {
  const d = check?.detail;
  if (d == null) return { detailText: "", fixHint: check?.fix_hint || "" };
  if (typeof d === "string") return { detailText: d, fixHint: check?.fix_hint || "" };
  if (typeof d === "object") {
    const parts = [];
    if (d.workspace_dir) parts.push(d.workspace_dir);
    if (d.sync_kind) parts.push(`sync: ${d.sync_kind}`);
    if (d.sync_dir_exists === false) parts.push("sync folder missing");
    if (d.embedding_degraded === true) parts.push("embeddings degraded");
    if (d.sync_error) parts.push(String(d.sync_error));
    return {
      detailText: parts.join(" · "),
      fixHint: d.fix_hint || check?.fix_hint || "",
    };
  }
  return { detailText: String(d), fixHint: check?.fix_hint || "" };
}

export function formatIngestResult(res) {
  if (res && typeof res === "object") {
    if (typeof res.indexed === "number") {
      const skipped = typeof res.skipped === "number" ? res.skipped : 0;
      const failed = typeof res.failed === "number" ? res.failed : 0;
      const parts = [`Indexed ${res.indexed}`];
      if (skipped > 0) parts.push(`${skipped} skipped`);
      if (failed > 0) parts.push(`${failed} failed`);
      return {
        kind: failed > 0 ? "err" : "ok",
        indexed: res.indexed,
        skipped,
        failed,
        text: parts.join(" · "),
      };
    }
    if (typeof res.ingested === "number") {
      const failed = typeof res.failed === "number" ? res.failed : 0;
      return {
        kind: failed > 0 ? "err" : "ok",
        indexed: res.ingested,
        skipped: 0,
        failed,
        text: failed > 0 ? `Indexed ${res.ingested} · ${failed} failed` : `Indexed ${res.ingested}`,
      };
    }
    if (typeof res.count === "number") {
      return {
        kind: "ok",
        indexed: res.count,
        skipped: 0,
        failed: 0,
        text: `Indexed ${res.count}`,
      };
    }
    if (typeof res.page_id === "string" || typeof res.id === "string") {
      return { kind: "ok", indexed: 1, skipped: 0, failed: 0, text: "Indexed 1" };
    }
  }
  return { kind: "ok", indexed: 0, skipped: 0, failed: 0, text: "Ingest completed" };
}

export function formatStdioCommand(manualSetup) {
  if (!manualSetup || !manualSetup.command) return "";
  const quote = (s) => {
    const str = String(s);
    return /\s/.test(str) ? JSON.stringify(str) : str;
  };
  const args = Array.isArray(manualSetup.args) ? manualSetup.args : [];
  return [manualSetup.command, ...args].map(quote).join(" ");
}

export async function copyText(text) {
  if (navigator.clipboard?.writeText) {
    await navigator.clipboard.writeText(text);
    return;
  }
  const ta = el("textarea", { class: "sr-copy-buffer", "aria-hidden": "true" });
  ta.value = text;
  document.body.appendChild(ta);
  ta.select();
  document.execCommand("copy");
  document.body.removeChild(ta);
}

export function arrayBufferToBase64(buffer) {
  const bytes = new Uint8Array(buffer);
  const chunkSize = 0x8000;
  const parts = [];
  for (let i = 0; i < bytes.length; i += chunkSize) {
    parts.push(String.fromCharCode(...bytes.subarray(i, i + chunkSize)));
  }
  return btoa(parts.join(""));
}

export function formatFileSizeShort(bytes) {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function formatMaxLimitShort(maxBytes) {
  const mib = 1024 * 1024;
  if (maxBytes >= mib && maxBytes % mib === 0) {
    return `${maxBytes / mib} MB`;
  }
  return formatFileSizeShort(maxBytes);
}

export function unwrapMcpResponse(raw) {
  if (!raw || typeof raw !== "object") return raw;
  if (raw.isError) return null;
  if (raw.structuredContent !== undefined) return raw.structuredContent;
  if (Array.isArray(raw.content)) {
    const textItem = raw.content.find((c) => c && typeof c.text === "string");
    if (textItem) {
      try {
        return JSON.parse(textItem.text);
      } catch {
        return textItem.text;
      }
    }
  }
  return raw;
}

// =========================================================
// Theme Helpers (Light / Dark / System + Android SystemBarStyle)
// =========================================================
export function applyInitialThemeBeforePaint() {
  let saved = "system";
  try {
    saved = localStorage.getItem(THEME_STORAGE_KEY) || "system";
  } catch {
    saved = "system";
  }
  const mode = saved === "light" || saved === "dark" ? saved : "system";
  if (typeof document !== "undefined" && document.documentElement) {
    if (mode === "system") {
      document.documentElement.removeAttribute("data-theme");
    } else {
      document.documentElement.dataset.theme = mode;
    }
  }
}

export function getSavedThemePreference() {
  let saved = "system";
  try {
    saved = localStorage.getItem(THEME_STORAGE_KEY) || "system";
  } catch {
    saved = "system";
  }
  return saved === "light" || saved === "dark" ? saved : "system";
}

export function resolveEffectiveIsDark(mode) {
  if (mode === "dark") return true;
  if (mode === "light") return false;
  try {
    return Boolean(
      typeof window !== "undefined" &&
        typeof window.matchMedia === "function" &&
        window.matchMedia("(prefers-color-scheme: dark)").matches
    );
  } catch {
    return false;
  }
}

export function syncNativeSystemUiTheme(mode) {
  const isDark = resolveEffectiveIsDark(mode);
  try {
    if (
      typeof window !== "undefined" &&
      window.EscurelSystemUi &&
      typeof window.EscurelSystemUi.setTheme === "function"
    ) {
      window.EscurelSystemUi.setTheme(isDark);
    }
  } catch {
    // Optional Android native SystemBarStyle bridge
  }
  return isDark;
}

export function applyThemePreference(choice) {
  const mode = choice === "light" || choice === "dark" ? choice : "system";
  try {
    localStorage.setItem(THEME_STORAGE_KEY, mode);
  } catch {
    // Optional storage
  }
  if (mode === "system") {
    document.documentElement.removeAttribute("data-theme");
  } else {
    document.documentElement.dataset.theme = mode;
  }
  document.querySelectorAll("#mobile-theme-group .mobile-theme-btn").forEach((btn) => {
    const selected = btn.dataset.themeChoice === mode;
    btn.setAttribute("aria-checked", selected ? "true" : "false");
    btn.setAttribute("tabindex", selected ? "0" : "-1");
  });
  document.querySelectorAll("#desktop-theme-group [data-theme-choice]").forEach((btn) => {
    const selected = btn.dataset.themeChoice === mode;
    btn.classList.toggle("active", selected);
    btn.setAttribute("aria-checked", selected ? "true" : "false");
    btn.setAttribute("tabindex", selected ? "0" : "-1");
  });
  syncNativeSystemUiTheme(mode);
}

let themeMediaListenerBound = false;

export function bindSystemThemeMediaListener() {
  if (themeMediaListenerBound) return;
  themeMediaListenerBound = true;
  try {
    if (typeof window === "undefined" || typeof window.matchMedia !== "function") return;
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const onChange = () => {
      if (getSavedThemePreference() === "system") {
        syncNativeSystemUiTheme("system");
      }
    };
    if (typeof mq.addEventListener === "function") {
      mq.addEventListener("change", onChange);
    } else if (typeof mq.addListener === "function") {
      mq.addListener(onChange);
    }
  } catch {
    // Ignore environments without matchMedia listener support
  }
}

export function bindThemeRadiogroup(selector) {
  const btns = Array.from(document.querySelectorAll(selector));
  btns.forEach((btn, idx) => {
    btn.addEventListener("click", () => applyThemePreference(btn.dataset.themeChoice));
    btn.addEventListener("keydown", (e) => {
      const isNext = e.key === "ArrowRight" || e.key === "ArrowDown";
      const isPrev = e.key === "ArrowLeft" || e.key === "ArrowUp";
      if (!isNext && !isPrev) return;
      e.preventDefault();
      const nextIdx = (idx + (isNext ? 1 : btns.length - 1)) % btns.length;
      const nextBtn = btns[nextIdx];
      if (nextBtn) {
        applyThemePreference(nextBtn.dataset.themeChoice);
        nextBtn.focus();
      }
    });
  });
}

export function initThemePreference() {
  applyThemePreference(getSavedThemePreference());
  bindSystemThemeMediaListener();
}

// =========================================================
// Shadow-DOM-Aware Keyboard Guards
// =========================================================
export function isEditableElement(node) {
  if (!node || typeof node !== "object" || node.nodeType !== 1) return false;
  if (node.closest?.(".hidden")) return false;
  const tag = node.tagName;
  if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return true;
  if (node.isContentEditable) return true;
  const role = node.getAttribute?.("role");
  if (role === "textbox" || role === "combobox" || role === "searchbox") return true;
  if (node.classList?.contains?.("cm-content") || node.classList?.contains?.("cm-editor")) return true;
  return false;
}

export function isEditableKeyboardEvent(e) {
  if (typeof e.composedPath === "function") {
    for (const node of e.composedPath()) {
      if (isEditableElement(node)) return true;
    }
  }
  let active = document.activeElement;
  while (active) {
    if (isEditableElement(active)) return true;
    active = active.shadowRoot?.activeElement || null;
  }
  return false;
}
